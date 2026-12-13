//! vm.c: loading and calling the game modules (native modules linked into
//! the executable, or a .qvm run by vm_interpreted), their symbol maps, and
//! the vmprofile/vminfo commands.
//!
//! x64 has no bytecode compiler (NO_VM_COMPILED), so a .qvm is always
//! interpreted. id's vm_t is a [`Vm`] here: a native or an interpreted
//! module, the interpreter's prepared code and the data segment (a
//! `Vec<u8>`, a power of two in size) owned by it. The engine names a loaded
//! module by its [`VmHandle`] (a slot of the table of three). The system
//! call handlers get the calling [`Vm`] and decode their pointer arguments
//! through its bounds-checked accessors ([`Vm::arg_read`],
//! [`Vm::arg_string`] ...), which copy in and out of the data segment and
//! never touch a byte outside it; none of them holds a borrow of it
//! across a call, so a handler may call [`vm_call`] (trap_DropClient).
//!
//! Where the C goes outside an object for a malformed .qvm, the port stops
//! at the bound instead, with the C's own "%s has bad header" (ERR_FATAL):
//! - the initialised data (dataOffset, dataLength + litLength) must lie
//!   inside the file (the C copies from past its end);
//! - dataLength + litLength + bssLength must not overflow or exceed 1 GB
//!   (the C's power-of-two loop shifts past 31 bits), and instructionCount
//!   must not be negative;
//! - in VM_Restart, the new image must fit the data the VM was created
//!   with (the C clears and copies past the hunk block).
//!
//! A native module is entered through its Rust trait (q3shared::modules),
//! and calls the engine's in place of making system calls.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
// a Vm is opaque behind the `extern "C"` entries' pointers (id's vm_t *)
#![allow(non_snake_case, non_upper_case_globals)]

use q3shared::error::{catch, ComResult};
use std::cell::{Cell, RefCell};
use std::ffi::{c_int, CStr, CString};
use std::rc::Rc;

use q3shared::global::{Entered, Global};
use q3shared::q_shared::{COM_Parse, COM_StripExtension, Q_stricmp};
use q3shared::q_shared::com_printf;
use q3shared::{c, c_dtoi, com_err};

use crate::cmd::Cmd_AddCommand;
use crate::common::{com_developer, ERR_DROP, ERR_FATAL};
use crate::cvar::{Cvar_Get, Cvar_VariableString, Cvar_VariableValue};
use crate::files::{FS_FCloseFile, FS_FOpenFileRead, FS_ReadFile};
use crate::host::{ModuleEntry, ModuleImports};
use crate::vm_interpreted::{Prepared, VM_CallInterpreted};
use q3shared::modules::{CgameExports, GameExports, UiExports};

const MAX_QPATH: usize = 64;
const VM_MAGIC: c_int = 0x12721444;
const CVAR_ARCHIVE: c_int = 1;

pub use crate::sys::{vmInterpret_t, VMI_BYTECODE, VMI_COMPILED, VMI_NATIVE};

/// The most arguments a syscall takes (including the call number) and the
/// most vmMain takes (likewise).
pub const MAX_VMSYSCALL_ARGS: usize = crate::host::MAX_VMSYSCALL_ARGS;
const MAX_VMMAIN_ARGS: usize = 13;

/// A system call's arguments: the call number, then its arguments, each a
/// 32-bit VM word sign-extended; the ones the call does not take are garbage.
pub type SyscallArgs = [isize; MAX_VMSYSCALL_ARGS];

/// A module's syscall handler (vm.c's `systemCalls`): the calling VM, for
/// its pointer arguments, and the arguments. It may call [`vm_call`].
pub type SystemCalls = fn(&Vm, &SyscallArgs) -> ComResult<isize>;

/// A loaded module's slot in the VM table: id's `vm_t *`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VmHandle(usize);

/// A symbol of a module's .map: a name and its profile count.
#[derive(Clone)]
struct Symbol {
    profile_count: c_int,
    name: CString,
}

/// An interpreted module's state: the data segment (mask + 1 bytes, a power
/// of two) and the prepared code.
#[derive(Clone)]
pub(crate) struct Interp {
    pub(crate) mem: RefCell<Vec<u8>>,
    /// never changes once made: a copy of the module shares it
    pub(crate) prepared: Rc<Prepared>,
    /// the header's codeLength (bytes of bytecode)
    code_length: c_int,
}

/// A native module's exports.
#[derive(Clone, Copy)]
enum Native {
    /// the game module's trait
    Game(&'static dyn GameExports),
    /// the cgame module's trait
    Cgame(&'static dyn CgameExports),
    /// the ui module's trait
    Ui(&'static dyn UiExports),
}

#[derive(Clone)]
enum Kind {
    /// a module linked into the executable
    Native(Native),
    Interpreted(Interp),
}

#[derive(Clone)]
struct Shared {
    name: CString,
    syscalls: SystemCalls,
    /// what a native module gets in place of the syscalls
    imports: Option<ModuleImports>,
    kind: Kind,
    symbols: RefCell<Vec<Symbol>>,
    // the interpreter's registers between calls, as the C keeps them
    program_stack: Cell<c_int>,
    call_level: Cell<c_int>,
}

/// id's vm_t: a loaded game module. A cheap handle: clones share the
/// module, which lives on while a call is in it even if its slot is freed.
#[derive(Clone)]
pub struct Vm {
    shared: Rc<Shared>,
}

impl Vm {
    /// A module of its own with the state of this one: its data segment,
    /// registers and profile counts (what [`Clone`] shares, a copy of the
    /// engine must not)
    fn duplicate(&self) -> Vm {
        Vm { shared: Rc::new(Shared::clone(&self.shared)) }
    }
}

const MAX_VM: usize = 3;

/// vm.c's state.
struct VmState {
    table: [Option<Vm>; MAX_VM],
    /// vm_debugLevel
    debug_level: c_int,
    /// the VM vm_call is in, and the last one it entered (vmprofile's)
    current: Option<VmHandle>,
    last: Option<VmHandle>,
}

impl Clone for VmState {
    /// Each loaded module is copied, not shared: the copy runs on its own memory
    fn clone(&self) -> VmState {
        VmState {
            table: [0, 1, 2].map(|i| self.table[i].as_ref().map(Vm::duplicate)),
            debug_level: self.debug_level,
            current: self.current,
            last: self.last,
        }
    }
}

q3shared::global!(static VMS: VmState = VmState { table: [None, None, None], debug_level: 0, current: None, last: None };);

/// The state, for one step: a module call can come back into vm.c (a
/// syscall that calls another module), so no guard lasts across one.
fn st() -> Entered<'static, VmState> {
    VMS.enter()
}

/// The VM vm_call is in (its syscalls are this VM's), if any.
pub fn current_vm() -> Option<VmHandle> {
    st().current
}

/// The VM last entered.
pub fn last_vm() -> Option<VmHandle> {
    st().last
}

/// The module in a slot.
pub fn vm_get(h: VmHandle) -> Option<Vm> {
    st().table.get(h.0).and_then(|v| v.clone())
}

/// A message to the console.
fn print(s: String) {
    com_printf(&CString::new(s).unwrap_or_default());
}

/// The header at the start of a .qvm (zero past a short file).
#[derive(Clone, Copy, Default)]
pub(crate) struct Header {
    pub vmMagic: c_int,
    pub instructionCount: c_int,
    pub codeOffset: c_int,
    pub codeLength: c_int,
    pub dataOffset: c_int,
    pub dataLength: c_int,
    pub litLength: c_int,
    pub bssLength: c_int,
}

pub(crate) fn header(file: &[u8]) -> Header {
    let w = |i: usize| {
        let mut b = [0u8; 4];
        for (k, d) in b.iter_mut().enumerate() {
            *d = file.get(4 * i + k).copied().unwrap_or(0);
        }
        c_int::from_le_bytes(b)
    };
    Header {
        vmMagic: w(0),
        instructionCount: w(1),
        codeOffset: w(2),
        codeLength: w(3),
        dataOffset: w(4),
        dataLength: w(5),
        litLength: w(6),
        bssLength: w(7),
    }
}

impl Vm {
    fn new(name: &CStr, syscalls: SystemCalls, imports: Option<ModuleImports>, kind: Kind) -> Vm {
        let bytes = name.to_bytes();
        let name = CString::new(&bytes[..bytes.len().min(MAX_QPATH - 1)]).unwrap_or_default();
        Vm {
            shared: Rc::new(Shared {
                name,
                syscalls,
                imports,
                kind,
                symbols: RefCell::new(Vec::new()),
                program_stack: Cell::new(0),
                call_level: Cell::new(0),
            }),
        }
    }

    /// An interpreted module running the code of the .qvm `file` with the
    /// data segment `image` (a power of two in size; nothing is copied into
    /// it). The program stack starts at its top. A malformed `file` is
    /// ERR_FATAL, as VM_Create.
    pub fn interpreted(name: &CStr, syscalls: SystemCalls, image: Vec<u8>, file: &[u8]) -> ComResult<Vm> {
        Vm::interpreted_with(name, syscalls, None, image, file)
    }

    fn interpreted_with(
        name: &CStr,
        syscalls: SystemCalls,
        imports: Option<ModuleImports>,
        image: Vec<u8>,
        file: &[u8],
    ) -> ComResult<Vm> {
        assert!(image.len().is_power_of_two() && image.len() <= 1 << 30, "the image must be a power of two");
        let prepared = Prepared::new(file)?;
        let code_length = header(file).codeLength;
        let size = image.len() as c_int;
        let interp = Interp { mem: RefCell::new(image), prepared: Rc::new(prepared), code_length };
        let vm = Vm::new(name, syscalls, imports, Kind::Interpreted(interp));
        vm.shared.program_stack.set(size);
        Ok(vm)
    }

    /// The module's name.
    pub fn name(&self) -> &CStr {
        &self.shared.name
    }

    pub fn is_native(&self) -> bool {
        matches!(self.shared.kind, Kind::Native(_))
    }

    pub(crate) fn interp(&self) -> Option<&Interp> {
        match &self.shared.kind {
            Kind::Interpreted(i) => Some(i),
            Kind::Native(_) => None,
        }
    }

    pub(crate) fn program_stack(&self) -> c_int {
        self.shared.program_stack.get()
    }

    pub(crate) fn set_program_stack(&self, v: c_int) {
        self.shared.program_stack.set(v)
    }

    pub(crate) fn call_level(&self) -> c_int {
        self.shared.call_level.get()
    }

    pub(crate) fn set_call_level(&self, v: c_int) {
        self.shared.call_level.set(v)
    }

    /// An interpreted module's data segment size (its mask + 1).
    pub fn image_len(&self) -> Option<usize> {
        self.interp().map(|i| i.mem.borrow().len())
    }

    /// A copy of an interpreted module's data segment.
    pub fn image_copy(&self) -> Option<Vec<u8>> {
        self.interp().map(|i| i.mem.borrow().clone())
    }

    /// An interpreted module's prepared code: the translated code (an int
    /// per code byte) and the jump table. For tests' state comparisons.
    pub fn prepared_code(&self) -> Option<(&[c_int], &[c_int])> {
        self.interp().map(|i| (i.prepared.code(), i.prepared.targets()))
    }

    /// The header's codeLength of an interpreted module (0 for others).
    pub fn code_length(&self) -> c_int {
        self.interp().map_or(0, |i| i.code_length)
    }

    pub(crate) fn syscall(&self, args: &SyscallArgs) -> ComResult<isize> {
        (self.shared.syscalls)(self, args)
    }

    // ---------------------------------------------------------------
    // The syscall handlers' arguments. A bytecode module's pointer is an
    // offset into its data segment, masked as the C's VM_ArgPtr does; the
    // engine then reads or writes as many bytes there as the call says,
    // which in the C can run past the segment's end (1.32's hole; ioq3
    // added VM_CheckBlock). These take the syscall's whole argument array,
    // so an error can name the call and the argument, and stop at the
    // segment's end. Reads copy out of the segment, writes copy into it.

    /// Argument v's offset in the data segment (masked as VM_ArgPtr) and the
    /// bytes from there to the segment's end; None for NULL, and for a
    /// native module.
    fn locate(&self, v: isize) -> Option<(usize, usize)> {
        let interp = self.interp()?;
        if v == 0 {
            return None;
        }
        let size = interp.mem.borrow().len();
        let off = v as usize & (size - 1);
        Some((off, size - off))
    }

    /// ERR_DROP for argument i of the syscall in args.
    fn out_of_bounds<T>(&self, args: &SyscallArgs, i: usize) -> ComResult<T> {
        com_err!(
            ERR_DROP,
            c!("%s system call %i: argument %i out of bounds"),
            self.name(),
            args[0] as c_int,
            i as c_int
        )
    }

    /// Whether argument i is NULL (0).
    pub fn arg_is_null(&self, args: &SyscallArgs, i: usize) -> bool {
        args[i] == 0
    }

    /// The bytes from argument i to the end of a bytecode module's data
    /// segment; None when it is not a pointer into one (a native module, or
    /// NULL).
    pub fn arg_room(&self, args: &SyscallArgs, i: usize) -> Option<usize> {
        self.locate(args[i]).map(|(_, room)| room)
    }

    /// `len` bytes at argument i the engine reads: past the end of the data
    /// segment is ERR_DROP (so is NULL, for a length over 0).
    pub fn arg_read(&self, args: &SyscallArgs, i: usize, len: usize) -> ComResult<Vec<u8>> {
        if len == 0 {
            return Ok(Vec::new());
        }
        match (self.locate(args[i]), self.interp()) {
            (Some((off, room)), Some(interp)) if len <= room => Ok(interp.mem.borrow()[off..off + len].to_vec()),
            _ => self.out_of_bounds(args, i),
        }
    }

    /// [`arg_read`](Self::arg_read) without the copy: `f` sees the `len` bytes in place
    /// (it must not call back into the module).
    pub fn with_arg_bytes<R>(&self, args: &SyscallArgs, i: usize, len: usize, f: impl FnOnce(&[u8]) -> R) -> ComResult<R> {
        if len == 0 {
            return Ok(f(&[]));
        }
        match (self.locate(args[i]), self.interp()) {
            (Some((off, room)), Some(interp)) if len <= room => Ok(f(&interp.mem.borrow()[off..off + len])),
            _ => self.out_of_bounds(args, i),
        }
    }

    /// [`arg_write`](Self::arg_write) without the copy: `f` fills the `len` bytes in place
    /// (it must not call back into the module).
    pub fn with_arg_bytes_mut<R>(
        &self,
        args: &SyscallArgs,
        i: usize,
        len: usize,
        f: impl FnOnce(&mut [u8]) -> R,
    ) -> ComResult<R> {
        if len == 0 {
            return Ok(f(&mut []));
        }
        match (self.locate(args[i]), self.interp()) {
            (Some((off, room)), Some(interp)) if len <= room => Ok(f(&mut interp.mem.borrow_mut()[off..off + len])),
            _ => self.out_of_bounds(args, i),
        }
    }

    /// Writes `data` at argument i: past the end of the data segment is
    /// ERR_DROP (so is NULL, for data over 0 bytes).
    pub fn arg_write(&self, args: &SyscallArgs, i: usize, data: &[u8]) -> ComResult<()> {
        if data.is_empty() {
            return Ok(());
        }
        match (self.locate(args[i]), self.interp()) {
            (Some((off, room)), Some(interp)) if data.len() <= room => {
                interp.mem.borrow_mut()[off..off + data.len()].copy_from_slice(data);
                Ok(())
            }
            _ => self.out_of_bounds(args, i),
        }
    }

    /// `len` bytes of a bytecode module's data segment at `addr` (masked as
    /// VM_ArgPtr); None for a native module, NULL, or past the segment's end.
    pub fn mem_read(&self, addr: isize, len: usize) -> Option<Vec<u8>> {
        let (off, room) = self.locate(addr)?;
        let interp = self.interp()?;
        (len <= room).then(|| interp.mem.borrow()[off..off + len].to_vec())
    }

    /// Writes `data` at `addr` of a bytecode module's data segment; false
    /// (nothing written) for a native module, NULL, or past the segment's end.
    pub fn mem_write(&self, addr: isize, data: &[u8]) -> bool {
        let Some((off, room)) = self.locate(addr) else { return false };
        let Some(interp) = self.interp() else { return false };
        if data.len() > room {
            return false;
        }
        interp.mem.borrow_mut()[off..off + data.len()].copy_from_slice(data);
        true
    }

    /// `n` ints (little-endian words) at argument i.
    pub fn arg_ints(&self, args: &SyscallArgs, i: usize, n: usize) -> ComResult<Vec<c_int>> {
        self.with_arg_bytes(args, i, n.saturating_mul(4), |b| {
            b.chunks_exact(4).map(|w| c_int::from_le_bytes([w[0], w[1], w[2], w[3]])).collect()
        })
    }

    /// `n` floats at argument i.
    pub fn arg_floats(&self, args: &SyscallArgs, i: usize, n: usize) -> ComResult<Vec<f32>> {
        self.with_arg_bytes(args, i, n.saturating_mul(4), |b| {
            b.chunks_exact(4).map(|w| f32::from_le_bytes([w[0], w[1], w[2], w[3]])).collect()
        })
    }

    /// Writes ints at argument i.
    pub fn arg_write_ints(&self, args: &SyscallArgs, i: usize, v: &[c_int]) -> ComResult<()> {
        self.with_arg_bytes_mut(args, i, v.len() * 4, |b| {
            for (d, w) in b.chunks_exact_mut(4).zip(v) {
                d.copy_from_slice(&w.to_le_bytes());
            }
        })
    }

    /// Writes floats at argument i.
    pub fn arg_write_floats(&self, args: &SyscallArgs, i: usize, v: &[f32]) -> ComResult<()> {
        self.with_arg_bytes_mut(args, i, v.len() * 4, |b| {
            for (d, w) in b.chunks_exact_mut(4).zip(v) {
                d.copy_from_slice(&w.to_le_bytes());
            }
        })
    }

    /// Argument i as a C string the engine reads up to its NUL, but at most
    /// `max` bytes (strncpy's source): a read that would run past the end
    /// of the data segment without meeting a NUL is ERR_DROP. NULL is the
    /// empty string (the C would fault).
    pub fn arg_string(&self, args: &SyscallArgs, i: usize, max: usize) -> ComResult<CString> {
        let Some((off, room)) = self.locate(args[i]) else {
            return Ok(CString::default());
        };
        let mem = self.interp().map(|i| i.mem.borrow());
        let Some(mem) = mem else { return self.out_of_bounds(args, i) };
        let s = &mem[off..off + room.min(max)];
        match s.iter().position(|&b| b == 0) {
            Some(n) => Ok(CString::new(&s[..n]).unwrap_or_default()),
            None if max > room => self.out_of_bounds(args, i),
            None => Ok(CString::new(s).unwrap_or_default()),
        }
    }

    /// `count` elements of `size` bytes at argument i, cut to those that fit
    /// before the end of the data segment (an output buffer and its size:
    /// the engine writes less). A count of 0 or less is passed on.
    pub fn arg_count(&self, args: &SyscallArgs, i: usize, count: c_int, size: usize) -> c_int {
        match self.arg_room(args, i) {
            Some(room) if count > 0 && count as usize > room / size => (room / size) as c_int,
            _ => count,
        }
    }

    /// VM_ExplicitArgString: `v` (a string a vmMain call returned, such as
    /// GAME_CLIENT_CONNECT's denial message) as a C string the engine
    /// reads: its NUL must come before the segment's end, or ERR_DROP.
    /// None for 0 (the C's VM_ExplicitArgPtr).
    pub fn explicit_arg_string(&self, v: isize) -> ComResult<Option<CString>> {
        let Some((off, room)) = self.locate(v) else {
            return Ok(None);
        };
        let Some(interp) = self.interp() else { return Ok(None) };
        let mem = interp.mem.borrow();
        match mem[off..off + room].iter().position(|&b| b == 0) {
            Some(n) => Ok(Some(CString::new(&mem[off..off + n]).unwrap_or_default())),
            None => com_err!(ERR_DROP, c!("%s: a string the module returned is out of bounds"), self.name()),
        }
    }
}


pub fn VM_Debug(level: c_int) {
    st().debug_level = level;
}

pub fn VM_Init() -> ComResult<()> {
    Cvar_Get(c"vm_cgame", c"2", CVAR_ARCHIVE)?; // !@# SHIP WITH SET TO 2
    Cvar_Get(c"vm_game", c"2", CVAR_ARCHIVE)?; // !@# SHIP WITH SET TO 2
    Cvar_Get(c"vm_ui", c"2", CVAR_ARCHIVE)?; // !@# SHIP WITH SET TO 2

    Cmd_AddCommand(c"vmprofile", VM_VmProfile_f);
    Cmd_AddCommand(c"vminfo", VM_VmInfo_f);

    VM_Clear();
    Ok(())
}

pub fn ParseHex(text: &CStr) -> c_int {
    let mut value: c_int = 0;
    for &b in text.to_bytes() {
        let c = b as c_int;
        if (b'0' as c_int..=b'9' as c_int).contains(&c) {
            value = value.wrapping_mul(16).wrapping_add(c - b'0' as c_int);
        } else if (b'a' as c_int..=b'f' as c_int).contains(&c) {
            value = value.wrapping_mul(16).wrapping_add(10 + c - b'a' as c_int);
        } else if (b'A' as c_int..=b'F' as c_int).contains(&c) {
            value = value.wrapping_mul(16).wrapping_add(10 + c - b'A' as c_int);
        }
    }
    value
}

/// The path of a module's file in the vm directory.
fn vm_path(name: &CStr, ext: &str) -> CString {
    let mut s = format!("vm/{}.{}", name.to_string_lossy(), ext).into_bytes();
    s.truncate(MAX_QPATH - 1);
    CString::new(s).unwrap_or_default()
}

fn VM_LoadSymbols(vm: &Vm) -> ComResult<()> {
    // don't load symbols if not developer
    if com_developer.get().integer() == 0 {
        return Ok(());
    }

    let mut stripped = [0 as std::ffi::c_char; MAX_QPATH];
    COM_StripExtension(vm.name(), &mut stripped);
    let stripped: Vec<u8> = stripped.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
    let symbols = vm_path(&CString::new(stripped).unwrap_or_default(), "map");
    let Some(mapfile) = FS_ReadFile(&symbols)? else {
        com_printf(&CString::new(format!("Couldn't load symbol file: {}\n", symbols.to_string_lossy())).unwrap_or_default());
        return Ok(());
    };

    // parse the symbols
    let text: Vec<std::ffi::c_char> = mapfile.iter().map(|&b| b as std::ffi::c_char).chain([0]).collect();
    let mut text_p = Some(&text[..]);
    let mut list = vm.shared.symbols.borrow_mut();
    loop {
        let mut token = COM_Parse(&mut text_p);
        if token.as_bytes().is_empty() {
            break;
        }
        let segment = ParseHex(&token);
        if segment != 0 {
            COM_Parse(&mut text_p);
            COM_Parse(&mut text_p);
            continue; // only load code segment values
        }

        token = COM_Parse(&mut text_p);
        if token.as_bytes().is_empty() {
            com_printf(c"WARNING: incomplete line at end of file\n");
            break;
        }
        // the symbol's value (an instruction number) is not kept

        token = COM_Parse(&mut text_p);
        if token.as_bytes().is_empty() {
            com_printf(c"WARNING: incomplete line at end of file\n");
            break;
        }

        list.push(Symbol { profile_count: 0, name: token });
    }

    print(format!("{} symbols parsed from {}\n", list.len(), symbols.to_string_lossy()));
    Ok(())
}

/// VM_Call: vmMain(callnum, args...), the arguments past `args` 0. A syscall
/// can enter the same VM again through its handle (gvm, cgvm, uivm): no
/// borrow of the table or of the VM's memory is held while the module runs.
/// A free slot is the C's ERR_FATAL for a NULL vm.
pub fn vm_call(h: VmHandle, callnum: c_int, args: &[c_int]) -> ComResult<isize> {
    let mut a = [0 as c_int; MAX_VMMAIN_ARGS]; // callnum, then its arguments

    let Some(vm) = vm_get(h) else {
        return com_err!(ERR_FATAL, c!("VM_Call with NULL vm"));
    };

    let (old_vm, debug) = {
        let mut s = st();
        let old = s.current.replace(h);
        s.last = Some(h);
        (old, s.debug_level)
    };

    if debug != 0 {
        print(format!("VM_Call( {} )\n", callnum));
    }

    a[0] = callnum;
    let n = args.len().min(MAX_VMMAIN_ARGS - 1);
    a[1..=n].copy_from_slice(&args[..n]);

    let r = if vm.is_native() {
        com_err!(ERR_FATAL, c!("VM_Call on a native module: call its trait"))
    } else {
        VM_CallInterpreted(&vm, &a).map(|r| r as isize)
    };

    if old_vm.is_some() {
        // bk001220 - assert(currentVM!=NULL) for oldVM==NULL
        st().current = old_vm;
    }
    r
}

/// The native game module's exports, if the slot is one (else the engine
/// calls the QVM through vm_call)
pub fn game_exports(h: VmHandle) -> Option<&'static dyn GameExports> {
    match vm_get(h)?.shared.kind {
        Kind::Native(Native::Game(g)) => Some(g),
        _ => None,
    }
}

/// The native cgame module's exports, if the slot is one
pub fn cgame_exports(h: VmHandle) -> Option<&'static dyn CgameExports> {
    match vm_get(h)?.shared.kind {
        Kind::Native(Native::Cgame(g)) => Some(g),
        _ => None,
    }
}

/// The native ui module's exports, if the slot is one
pub fn ui_exports(h: VmHandle) -> Option<&'static dyn UiExports> {
    match vm_get(h)?.shared.kind {
        Kind::Native(Native::Ui(g)) => Some(g),
        _ => None,
    }
}

/// A call into native module `h` through its trait, `f`: what vm_call does
/// around vmMain. The module is the current VM during the call, and what it
/// raises (its own errors, its imports') comes back as the Err.
pub fn vm_call_native<R>(h: VmHandle, f: impl FnOnce() -> R) -> ComResult<R> {
    let old_vm = {
        let mut s = st();
        let old = s.current.replace(h);
        s.last = Some(h);
        old
    };
    let r = catch(f);
    if old_vm.is_some() {
        st().current = old_vm;
    }
    r
}

/// Validate a .qvm's header (LittleLong is the identity on x86). Returns
/// the power-of-two data size, or None for a bad header.
fn check_header(file: &[u8]) -> Option<c_int> {
    let h = header(file);
    if h.vmMagic != VM_MAGIC || h.bssLength < 0 || h.dataLength < 0 || h.litLength < 0 || h.codeLength <= 0 {
        return None;
    }
    // past the C: the initialised data must be inside the file, and the
    // image size must leave the power-of-two loop defined
    let init = h.dataLength as i64 + h.litLength as i64;
    if h.dataOffset < 0 || h.dataOffset as i64 + init > file.len() as i64 || h.instructionCount < 0 {
        return None;
    }
    let total = init + h.bssLength as i64;
    if total > 1 << 30 {
        return None;
    }

    // round up to next power of 2 so all data operations can be mask
    // protected
    let data_length = total as c_int;
    let mut i = 0;
    while data_length > (1 << i) {
        i += 1;
    }
    Some(1 << i)
}

/// The initialised data of a checked .qvm `file`.
fn init_data(file: &[u8]) -> &[u8] {
    let h = header(file);
    &file[h.dataOffset as usize..][..(h.dataLength + h.litLength) as usize]
}

/// Reload the data, but leave everything else in place. This allows a
/// server to do a map_restart without changing memory allocation.
pub fn vm_restart(h: VmHandle) -> ComResult<VmHandle> {
    let Some(vm) = vm_get(h) else {
        return com_err!(ERR_DROP, c!("%s"), c!("VM_Restart failed.\n"));
    };

    // DLL's can't be restarted in place
    if vm.is_native() {
        let name = vm.name().to_owned();
        let syscalls = vm.shared.syscalls;
        let imports = vm.shared.imports.expect("VM_Restart: a native vm without its imports");

        vm_free(h);

        return match vm_create(&name, syscalls, imports, VMI_NATIVE)? {
            Some(h) => Ok(h),
            None => com_err!(ERR_DROP, c!("%s"), c!("VM_Restart failed.\n")),
        };
    }

    // load the image
    com_printf(c"VM_Restart()\n");
    let filename = vm_path(vm.name(), "qvm");
    print(format!("Loading vm file {}.\n", filename.to_string_lossy()));
    let Some(file) = FS_ReadFile(&filename)? else {
        return com_err!(ERR_DROP, c!("VM_Restart failed.\n"));
    };

    // validate
    let Some(interp) = vm.interp() else { unreachable!("not native") };
    let n = match check_header(&file) {
        Some(n) if n as usize <= interp.mem.borrow().len() => n as usize,
        _ => {
            vm_free(h);
            return com_err!(ERR_FATAL, c!("%s has bad header"), filename);
        }
    };

    // clear the data, and copy the intialized data
    let mut mem = interp.mem.borrow_mut();
    mem[..n].fill(0);
    let init = init_data(&file);
    mem[..init.len()].copy_from_slice(init);

    // byte swap the longs (LittleLong is the identity)
    Ok(h)
}

/// If image ends in .qvm it will be interpreted, otherwise it will attempt
/// to load as a system dll. None if neither was found.
pub fn vm_create(
    module: &CStr,
    syscalls: SystemCalls,
    imports: ModuleImports,
    mut interpret: vmInterpret_t,
) -> ComResult<Option<VmHandle>> {
    if module.to_bytes().is_empty() {
        return com_err!(ERR_FATAL, c!("VM_Create: bad parms"));
    }

    // see if we already have the VM
    {
        let s = st();
        for (i, slot) in s.table.iter().enumerate() {
            if slot.as_ref().is_some_and(|v| Q_stricmp(v.name(), module) == 0) {
                return Ok(Some(VmHandle(i)));
            }
        }
    }

    // find a free vm
    let Some(i) = (0..MAX_VM).find(|&i| st().table[i].is_none()) else {
        return com_err!(ERR_FATAL, c!("VM_Create: no free vm_t"));
    };

    // never allow dll loading with a demo
    if interpret == VMI_NATIVE && Cvar_VariableValue(c"fs_restrict") != 0.0 {
        interpret = VMI_BYTECODE;
    }

    if interpret == VMI_NATIVE {
        // try to load as a system dll
        print(format!("Loading dll file {}.\n", module.to_string_lossy()));
        if let Some(vm) = load_native(module, syscalls, imports) {
            // opening the QVM marks its pak referenced (a pure server's
            // checksum list, `cp`, and the downloads see it): the module
            // is the QVM's stand-in, so it does the same
            let (len, f) = FS_FOpenFileRead(&vm_path(module, "qvm"), 0)?;
            if len >= 0 {
                FS_FCloseFile(f)?;
            }
            st().table[i] = Some(vm);
            return Ok(Some(VmHandle(i)));
        }

        com_printf(c"Failed to load dll, looking for qvm.\n");
    }

    // load the image
    let filename = vm_path(module, "qvm");
    print(format!("Loading vm file {}.\n", filename.to_string_lossy()));
    let Some(file) = FS_ReadFile(&filename)? else {
        com_printf(c"Failed.\n");
        return Ok(None);
    };

    // validate
    let Some(data_length) = check_header(&file) else {
        return com_err!(ERR_FATAL, c!("%s has bad header"), filename);
    };

    // zero filled space for initialized and uninitialized data, and the
    // intialized data copied in
    let mut image = vec![0u8; data_length as usize];
    let init = init_data(&file);
    image[..init.len()].copy_from_slice(init);

    // byte swap the longs (LittleLong is the identity)

    // no bytecode compiler on x64: always interpreted
    let vm = Vm::interpreted_with(module, syscalls, Some(imports), image, &file)?;

    // load the map file
    VM_LoadSymbols(&vm)?;

    // the stack is implicitly at the end of the image
    vm.set_program_stack(data_length);

    st().table[i] = Some(vm);
    Ok(Some(VmHandle(i)))
}

/// vm_create's native module: the one the executable links for `module`
/// in the game directory id's Sys_LoadDll looked for `<module>x86_64.so`
/// in (fs_game's, else fs_gamedir: baseq3, or fs_basegame), so baseq3's or
/// missionpack's; none for any other mod, which then runs its QVM, as with
/// no .so. Its globals start over (id dlopened the .so afresh), and
/// dllEntry gets the system calls.
fn load_native(module: &CStr, syscalls: SystemCalls, imports: ModuleImports) -> Option<Vm> {
    let fs_game = Cvar_VariableString(c"fs_game");
    let dir = if !fs_game.as_bytes().is_empty() { fs_game.to_string_lossy().into_owned() } else { crate::files::game_dir().to_string_lossy().into_owned() };
    let name = module.to_str().ok()?;
    // (no message: VM_Create's "Failed to load dll, looking for qvm." follows)
    let m = crate::host::native_module(name, &dir)?;
    (m.reset)();
    let native = match (&m.entry, imports) {
        (ModuleEntry::Game { set_imports, exports }, ModuleImports::Game(imports)) => {
            set_imports(imports);
            Native::Game(*exports)
        }
        (ModuleEntry::Cgame { set_imports, exports }, ModuleImports::Cgame(imports)) => {
            set_imports(imports);
            Native::Cgame(*exports)
        }
        (ModuleEntry::Ui { set_imports, exports }, ModuleImports::Ui(imports)) => {
            set_imports(imports);
            Native::Ui(*exports)
        }
        _ => panic!("VM_Create: the module's entry does not take the engine's imports"),
    };
    print(format!("VM_Create({}): native module {}/{} linked in\n", name, dir, name));
    Some(Vm::new(module, syscalls, Some(imports), Kind::Native(native)))
}

/// Empties a slot. (A native module stays linked in: nothing to unload.)
/// A call in the module goes on running with its own handle on it.
pub fn vm_free(h: VmHandle) {
    let mut s = st();
    if let Some(slot) = s.table.get_mut(h.0) {
        *slot = None;
    }
    s.current = None;
    s.last = None;
}

pub fn VM_Clear() {
    // the modules are dropped after the guard is, whatever their drop does
    let old = {
        let mut s = st();
        s.current = None;
        s.last = None;
        std::mem::take(&mut s.table)
    };
    drop(old);
}

// ---------------------------------------------------------------------
// vm.c's entries


//=================================================================

pub fn VM_VmProfile_f() -> ComResult<()> {
    let Some(h) = last_vm() else {
        return Ok(());
    };
    let Some(vm) = vm_get(h) else {
        return Ok(());
    };

    let mut symbols = vm.shared.symbols.borrow_mut();
    if symbols.is_empty() {
        return Ok(());
    }

    let total: f64 = symbols.iter().map(|s| s.profile_count as f64).sum();
    // sorted by count (qsort of the C: glibc's merge sort, stable)
    let mut sorted: Vec<&mut Symbol> = symbols.iter_mut().collect();
    sorted.sort_by_key(|s| s.profile_count);

    for sym in sorted {
        let perc = c_dtoi((100.0f32 * sym.profile_count as f32) as f64 / total);
        print(format!("{:>2}% {:>9} {}\n", perc, sym.profile_count, sym.name.to_string_lossy()));
        sym.profile_count = 0;
    }

    print(format!("    {:>9.0} total\n", total));
    Ok(())
}

pub fn VM_VmInfo_f() -> ComResult<()> {
    com_printf(c"Registered virtual machines:\n");
    let vms: Vec<Option<Vm>> = st().table.to_vec();
    for vm in vms {
        let Some(vm) = vm else {
            break;
        };
        print(format!("{} : ", vm.name().to_string_lossy()));
        let Some(len) = vm.image_len() else {
            com_printf(c"native\n");
            continue;
        };
        com_printf(c"interpreted\n");
        print(format!("    code length : {:>7}\n", vm.code_length()));
        print(format!("    table length: {:>7}\n", vm.prepared_code().map_or(0, |(_, t)| t.len() as c_int * 4)));
        print(format!("    data length : {:>7}\n", len));
    }
    Ok(())
}
