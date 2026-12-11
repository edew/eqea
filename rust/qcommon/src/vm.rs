//! vm.c: loading and calling the game modules (native modules linked into
//! the executable, or a .qvm run by vm_interpreted), their symbol maps, and
//! the vmprofile/vminfo commands.
//!
//! x64 has no bytecode compiler (NO_VM_COMPILED), so a .qvm is always
//! interpreted. id's vm_t is a [`Vm`] here: a native or an interpreted
//! module ([`VmKind`]), the interpreter's prepared code a field of it, the
//! data image a slice. The system call handlers get the calling [`Vm`] and
//! decode their pointer arguments through its bounds-checked accessors
//! ([`Vm::arg_ptr`], [`Vm::arg_string`] ...).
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
//! A native module's dllEntry gets a Rust system call function (q3host's SyscallFn,
//! the arguments as an array) where id's got the C variadic VM_DllSyscall.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
// a Vm is opaque behind the `extern "C"` entries' pointers (id's vm_t *)
#![allow(non_snake_case, non_upper_case_globals, improper_ctypes_definitions, clippy::missing_safety_doc)]

use q3shared::error::{catch, ComResult, OrRaise};
use std::ffi::{c_char, c_int, c_void, CStr, CString};

use std::ptr::null_mut;
use std::sync::atomic::AtomicPtr;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

use q3shared::global::Global;
use q3shared::libc::*;
use q3shared::q_shared::{COM_Parse, COM_StripExtension, Q_stricmp, Q_strncpyz};
use q3shared::{c, c_dtoi};

use crate::cmd::cmd_add_command;
use crate::common::{com_developer, Hunk_Alloc, Hunk_MemoryRemaining, ERR_DROP, ERR_FATAL};
use crate::cvar::{Cvar_Get, Cvar_VariableString, Cvar_VariableValue};
use crate::files::{FS_FreeFile, FS_ReadFile};
use crate::host::{ModuleEntry, ModuleImports, ModuleMainFn};
use crate::sys::{h_high, vmHeader_t, vmSymbol_s};
use crate::vm_interpreted::{Prepared, VM_CallInterpreted};
use q3shared::modules::{CgameExports, GameExports};

const MAX_QPATH: usize = 64;
const VM_MAGIC: c_int = 0x12721444;
const CVAR_ARCHIVE: c_int = 1;

pub use crate::sys::{vmInterpret_t, VMI_BYTECODE, VMI_COMPILED, VMI_NATIVE};

/// The most arguments a syscall takes (including the call number) and the
/// most vmMain takes (likewise).
pub const MAX_VMSYSCALL_ARGS: usize = crate::host::MAX_VMSYSCALL_ARGS;
const MAX_VMMAIN_ARGS: usize = 13;

/// A system call's arguments: the call number, then its arguments, each a
/// 32-bit VM word sign-extended (a bytecode module) or an intptr_t (a native
/// one); the ones the call does not take are garbage.
pub type SyscallArgs = [isize; MAX_VMSYSCALL_ARGS];

/// A module's syscall handler (vm.c's `systemCalls`): the calling VM, for
/// its pointer arguments, and the arguments.
pub type SystemCalls = unsafe fn(&Vm, &SyscallArgs) -> ComResult<isize>;

/// A symbol of a module's .map: a code offset and its name.
struct Symbol {
    profile_count: c_int,
    name: CString,
}

/// An interpreted module's state: the data image (mask + 1 bytes, a power
/// of two) and the prepared code.
pub(crate) struct Interp {
    pub(crate) image: *mut [u8],
    pub(crate) prepared: Arc<Prepared>,
    /// the header's codeLength (bytes of bytecode)
    code_length: c_int,
}

/// A native module's exports.
#[derive(Clone, Copy)]
pub(crate) enum Native {
    /// the game module's trait
    Game(&'static dyn GameExports),
    /// the cgame module's trait
    Cgame(&'static dyn CgameExports),
    /// id's integer interface: vmMain
    Syscalls(ModuleMainFn),
}

pub(crate) enum VmKind {
    /// a free slot (the C's zeroed vm_t)
    Free,
    /// a module linked into the executable
    Native(Native),
    Interpreted(Interp),
}

/// id's vm_t: a loaded game module.
pub struct Vm {
    name: [c_char; MAX_QPATH],
    syscalls: Option<SystemCalls>,
    /// what a native module gets in place of the syscalls, if it takes a trait
    imports: ModuleImports,
    pub(crate) kind: VmKind,
    symbols: Vec<Symbol>,
    // the interpreter's registers between calls, as the C keeps them
    pub program_stack: c_int,
    pub call_level: c_int,
}

/// The VM vm_call is in (its syscalls are this VM's), and the last one it
/// entered (vmprofile's). Atomics, so that no `static mut` is needed: the
/// engine's thread sets them, and the tests' threads (vm_bounds.rs) too.
pub static currentVM: AtomicPtr<Vm> = AtomicPtr::new(null_mut()); // bk001212
pub static lastVM: AtomicPtr<Vm> = AtomicPtr::new(null_mut()); // bk001212

const MAX_VM: usize = 3;

/// vm.c's state (but currentVM and lastVM, which tests set).
struct VmState {
    /// the modules; the client and server hold pointers to their Vm
    table: [Vm; MAX_VM],
    /// vm_debugLevel
    debug_level: c_int,
}

static VMS: Global<VmState> = Global::new(VmState { table: [Vm::EMPTY; MAX_VM], debug_level: 0 });

/// The state, for one step: a module call can come back into vm.c (a
/// syscall that calls another module), so no borrow lasts across one.
#[inline(always)]
fn st() -> &'static mut VmState {
    // SAFETY: see above; the engine's thread only
    unsafe { VMS.get() }
}

#[inline]
fn table(i: usize) -> *mut Vm {
    // from the array's start: the Vms stay where they are
    st().table.as_mut_ptr().wrapping_add(i)
}

impl Vm {
    /// A free slot.
    pub const EMPTY: Vm = Vm {
        name: [0; MAX_QPATH],
        syscalls: None,
        imports: ModuleImports::Syscalls,
        kind: VmKind::Free,
        symbols: Vec::new(),
        program_stack: 0,
        call_level: 0,
    };

    fn named(name: &CStr, syscalls: SystemCalls, imports: ModuleImports) -> Vm {
        let mut vm = Vm::EMPTY;
        for (d, &s) in vm.name[..MAX_QPATH - 1].iter_mut().zip(name.to_bytes()) {
            *d = s as c_char;
        }
        vm.syscalls = Some(syscalls);
        vm.imports = imports;
        vm
    }

    /// A native module: vmMain is `entry`.
    pub fn native(name: &CStr, syscalls: SystemCalls, entry: ModuleMainFn) -> Vm {
        Vm { kind: VmKind::Native(Native::Syscalls(entry)), ..Vm::named(name, syscalls, ModuleImports::Syscalls) }
    }

    /// An interpreted module running the code of the .qvm `file` with the
    /// data image `image` (the caller's, a power of two in size, alive as
    /// long as the VM; nothing is copied into it). The program stack starts
    /// at its top. A malformed `file` is ERR_FATAL, as VM_Create.
    pub unsafe fn interpreted(name: &CStr, syscalls: SystemCalls, image: *mut [u8], file: &[u8]) -> ComResult<Vm> {
        assert!(image.len().is_power_of_two() && image.len() <= 1 << 30, "the image must be a power of two");
        let prepared = Arc::new(Prepared::new(file)?);
        let code_length = header(file).codeLength;
        let mut vm = Vm {
            kind: VmKind::Interpreted(Interp { image, prepared, code_length }),
            ..Vm::named(name, syscalls, ModuleImports::Syscalls)
        };
        vm.program_stack = image.len() as c_int;
        Ok(vm)
    }

    /// The module's name (C string).
    pub fn name(&self) -> *const c_char {
        self.name.as_ptr()
    }

    pub fn is_native(&self) -> bool {
        matches!(self.kind, VmKind::Native(_))
    }

    /// An interpreted module's data image.
    pub fn image(&self) -> Option<*mut [u8]> {
        match &self.kind {
            VmKind::Interpreted(i) => Some(i.image),
            _ => None,
        }
    }

    /// An interpreted module's data mask (the image's size less one).
    fn mask(&self) -> Option<usize> {
        self.image().map(|i| i.len() - 1)
    }

    /// An interpreted module's prepared code: the translated code (an int
    /// per code byte) and the jump table. For tests' state comparisons.
    pub fn prepared_code(&self) -> Option<(&[c_int], &[c_int])> {
        match &self.kind {
            VmKind::Interpreted(i) => Some((i.prepared.code(), i.prepared.targets())),
            _ => None,
        }
    }

    /// The header's codeLength of an interpreted module (0 for others).
    pub fn code_length(&self) -> c_int {
        match &self.kind {
            VmKind::Interpreted(i) => i.code_length,
            _ => 0,
        }
    }

    pub(crate) unsafe fn syscall(&self, args: &mut SyscallArgs) -> ComResult<isize> {
        match self.syscalls {
            Some(s) => s(self, args),
            None => com_err!(ERR_DROP, c!("%s"), c!("VM has no systemCall")),
        }
    }

    // ---------------------------------------------------------------
    // The syscall handlers' arguments. A bytecode module's pointer is an
    // offset into its image, masked as the C's VM_ArgPtr does; the engine
    // then reads or writes as many bytes there as the call says, which in
    // the C can run past the image's end (1.32's hole; ioq3 added
    // VM_CheckBlock). These take the syscall's whole argument array, so an
    // error can name the call and the argument, and stop at the image's
    // end. A native module's pointers, and NULL, are passed on unchecked:
    // there is no image to check them against.

    /// VM_ArgPtr: the pointer the module passed as `v`, masked into a
    /// bytecode module's image, unchecked; NULL for 0.
    pub fn arg_raw(&self, v: isize) -> *mut c_void {
        if v == 0 {
            return null_mut();
        }
        match &self.kind {
            VmKind::Interpreted(i) => {
                (i.image as *mut u8).wrapping_add(v as usize & (i.image.len() - 1)) as *mut c_void
            }
            VmKind::Native(_) => v as *mut c_void,
            VmKind::Free => null_mut(),
        }
    }

    /// The bytes from the pointer `v` to the end of a bytecode module's
    /// image; None when there is no bound (a native module, or NULL).
    fn room(&self, v: isize) -> Option<usize> {
        let mask = self.mask()?;
        if v == 0 {
            return None;
        }
        Some(mask + 1 - (v as usize & mask))
    }

    /// The bytes from argument i to the end of a bytecode module's image;
    /// None when it is not checked (a native module, or NULL).
    pub fn arg_room(&self, args: &SyscallArgs, i: usize) -> Option<usize> {
        self.room(args[i])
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

    /// Argument i as `len` bytes the engine reads or writes: past the end of
    /// a bytecode module's image is ERR_DROP.
    pub fn arg_block(&self, args: &SyscallArgs, i: usize, len: usize) -> ComResult<*mut c_void> {
        if let Some(room) = self.room(args[i]) {
            if len > room {
                return self.out_of_bounds(args, i);
            }
        }
        Ok(self.arg_raw(args[i]))
    }

    /// Argument i as a `T` the engine reads or writes (bounds-checked as
    /// arg_block); NULL for 0.
    pub fn arg_ptr<T>(&self, args: &SyscallArgs, i: usize) -> ComResult<*mut T> {
        Ok(self.arg_block(args, i, size_of::<T>())? as *mut T)
    }

    /// Argument i as a C string the engine reads up to its NUL, but at most
    /// `max` bytes (strncpy's source): a read that would run past the end
    /// of a bytecode module's image is ERR_DROP.
    pub unsafe fn arg_string(&self, args: &SyscallArgs, i: usize, max: usize) -> ComResult<*mut c_char> {
        let s = self.arg_raw(args[i]) as *mut c_char;
        if let Some(room) = self.room(args[i]) {
            if max > room && !std::slice::from_raw_parts(s as *const u8, room).contains(&0) {
                return self.out_of_bounds(args, i);
            }
        }
        Ok(s)
    }

    /// `count` elements of `size` bytes at argument i, cut to those that fit
    /// before the end of a bytecode module's image (an output buffer and its
    /// size: the engine writes less). A count of 0 or less is passed on.
    pub fn arg_count(&self, args: &SyscallArgs, i: usize, count: c_int, size: usize) -> c_int {
        match self.room(args[i]) {
            Some(room) if count > 0 && count as usize > room / size => (room / size) as c_int,
            _ => count,
        }
    }

    /// VM_ExplicitArgString: `v` (a string a vmMain call returned, such as
    /// GAME_CLIENT_CONNECT's denial message) as a C string the engine
    /// reads: in a bytecode module its NUL must come before the image's
    /// end, or ERR_DROP. NULL
    /// for 0, and while no VM has been called (the C's VM_ExplicitArgPtr).
    pub unsafe fn explicit_arg_string(&self, v: isize) -> ComResult<*mut c_char> {
        if currentVM.load(Relaxed).is_null() {
            return Ok(null_mut());
        }
        let s = self.arg_raw(v) as *mut c_char;
        if let Some(room) = self.room(v) {
            if !std::slice::from_raw_parts(s as *const u8, room).contains(&0) {
                return com_err!(ERR_DROP, c!("%s: a string the module returned is out of bounds"), self.name());
            }
        }
        Ok(s)
    }
}

pub unsafe extern "C-unwind" fn VM_Debug(level: c_int) {
    st().debug_level = level;
}

pub unsafe fn VM_Init() -> ComResult<()> {
    Cvar_Get(c!("vm_cgame"), c!("2"), CVAR_ARCHIVE)?; // !@# SHIP WITH SET TO 2
    Cvar_Get(c!("vm_game"), c!("2"), CVAR_ARCHIVE)?; // !@# SHIP WITH SET TO 2
    Cvar_Get(c!("vm_ui"), c!("2"), CVAR_ARCHIVE)?; // !@# SHIP WITH SET TO 2

    cmd_add_command(c!("vmprofile"), Some(VM_VmProfile_f));
    cmd_add_command(c!("vminfo"), Some(VM_VmInfo_f));

    for i in 0..MAX_VM {
        *table(i) = Vm::EMPTY;
    }
    Ok(())
}

pub unsafe fn ParseHex(mut text: *const c_char) -> c_int {
    let mut value: c_int = 0;
    loop {
        let c = *text as c_int;
        text = text.add(1);
        if c == 0 {
            break;
        }
        if (b'0' as c_int..=b'9' as c_int).contains(&c) {
            value = value.wrapping_mul(16).wrapping_add(c - b'0' as c_int);
            continue;
        }
        if (b'a' as c_int..=b'f' as c_int).contains(&c) {
            value = value.wrapping_mul(16).wrapping_add(10 + c - b'a' as c_int);
            continue;
        }
        if (b'A' as c_int..=b'F' as c_int).contains(&c) {
            value = value.wrapping_mul(16).wrapping_add(10 + c - b'A' as c_int);
            continue;
        }
    }
    value
}

unsafe fn VM_LoadSymbols(vm: &mut Vm) -> ComResult<()> {
    let mut name = [0 as c_char; MAX_QPATH];
    let mut symbols = [0 as c_char; MAX_QPATH];
    let mut mapfile: *mut c_char = null_mut();

    // don't load symbols if not developer
    if com_developer.get().integer() == 0 {
        return Ok(());
    }

    COM_StripExtension(vm.name.as_ptr(), name.as_mut_ptr());
    com_sprintf!(symbols.as_mut_ptr(), MAX_QPATH as c_int, c!("vm/%s.map"), name.as_ptr());
    let _len = FS_ReadFile(symbols.as_ptr(), &mut mapfile as *mut *mut c_char as *mut *mut c_void)?;
    if mapfile.is_null() {
        com_printf!(c!("Couldn't load symbol file: %s\n"), symbols.as_ptr());
        return Ok(());
    }

    // parse the symbols
    let mut text_p = mapfile;
    loop {
        let mut token = COM_Parse(&mut text_p);
        if *token == 0 {
            break;
        }
        let segment = ParseHex(token);
        if segment != 0 {
            COM_Parse(&mut text_p);
            COM_Parse(&mut text_p);
            continue; // only load code segment values
        }

        token = COM_Parse(&mut text_p);
        if *token == 0 {
            com_printf!(c!("WARNING: incomplete line at end of file\n"));
            break;
        }
        // the symbol's value (an instruction number) is not kept

        token = COM_Parse(&mut text_p);
        if *token == 0 {
            com_printf!(c!("WARNING: incomplete line at end of file\n"));
            break;
        }
        // the C's vmSymbol_t on the hunk: allocated for the same hunk use
        let chars = strlen(token) as c_int;
        Hunk_Alloc(size_of::<vmSymbol_s>() as c_int + chars, h_high)?;

        vm.symbols.push(Symbol { profile_count: 0, name: CStr::from_ptr(token).to_owned() });
    }

    com_printf!(c!("%i symbols parsed from %s\n"), vm.symbols.len() as c_int, symbols.as_ptr());
    FS_FreeFile(mapfile as *mut c_void)?;
    Ok(())
}

/// VM_DllSyscall: the system call function native modules get from
/// dllEntry (q3host's SyscallFn), where id's was a C variadic collecting
/// MAX_VMSYSCALL_ARGS arguments with stdarg. The calling VM is the one
/// vm_call entered (currentVM). A native module cannot return the
/// syscall's error: it is raised, and vm_call catches it.
unsafe fn vm_dll_syscall(args: &SyscallArgs) -> isize {
    let mut args = *args;
    (*currentVM.load(Relaxed)).syscall(&mut args).or_raise()
}

/// VM_Call: vmMain(callnum, args...), the arguments past `args` 0. A raw
/// pointer, because a call can enter the same VM again through its handle
/// (gvm, cgvm, uivm) from a syscall; NULL is the C's ERR_FATAL.
pub unsafe fn vm_call(vm: *mut Vm, callnum: c_int, args: &[c_int]) -> ComResult<isize> {
    let mut a = [0 as c_int; MAX_VMMAIN_ARGS]; // callnum, then its arguments

    if vm.is_null() {
        return com_err!(ERR_FATAL, c!("VM_Call with NULL vm"));
    }

    let old_vm = currentVM.swap(vm, Relaxed);
    lastVM.store(vm, Relaxed);

    if st().debug_level != 0 {
        com_printf!(c!("VM_Call( %i )\n"), callnum);
    }

    a[0] = callnum;
    let n = args.len().min(MAX_VMMAIN_ARGS - 1);
    a[1..=n].copy_from_slice(&args[..n]);

    // if we have a dll loaded, call it directly; what a native module
    // raises (its own errors, its syscalls') comes back here
    let r = match (*vm).kind {
        VmKind::Native(Native::Game(_) | Native::Cgame(_)) => {
            com_err!(ERR_FATAL, c!("VM_Call on a native module with a trait: call the trait"))
        }
        VmKind::Native(Native::Syscalls(entry)) => {
            catch(|| entry(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], a[12]))
        }
        VmKind::Interpreted(_) => VM_CallInterpreted(vm, &a).map(|r| r as isize),
        VmKind::Free => com_err!(ERR_FATAL, c!("VM_Call on a free vm")),
    };

    if !old_vm.is_null() {
        // bk001220 - assert(currentVM!=NULL) for oldVM==NULL
        currentVM.store(old_vm, Relaxed);
    }
    r
}

/// The native game module's exports, if `vm` is one (else the engine
/// calls the QVM through vm_call)
pub unsafe fn game_exports(vm: *mut Vm) -> Option<&'static dyn GameExports> {
    match vm.as_ref()?.kind {
        VmKind::Native(Native::Game(g)) => Some(g),
        _ => None,
    }
}

/// The native cgame module's exports, if `vm` is one
pub unsafe fn cgame_exports(vm: *mut Vm) -> Option<&'static dyn CgameExports> {
    match vm.as_ref()?.kind {
        VmKind::Native(Native::Cgame(g)) => Some(g),
        _ => None,
    }
}

/// A call into native module `vm` through its trait, `f`: what vm_call does
/// around vmMain. `vm` is the current VM during the call, and what the
/// module raises (its own errors, its imports') comes back as the Err.
pub unsafe fn vm_call_native<R>(vm: *mut Vm, f: impl FnOnce() -> R) -> ComResult<R> {
    let old_vm = currentVM.swap(vm, Relaxed);
    lastVM.store(vm, Relaxed);
    let r = catch(f);
    if !old_vm.is_null() {
        currentVM.store(old_vm, Relaxed);
    }
    r
}

/// The header at the start of a .qvm (read unaligned: it is plain ints).
pub(crate) fn header(file: &[u8]) -> vmHeader_t {
    let mut h: vmHeader_t = unsafe { std::mem::zeroed() };
    let n = file.len().min(size_of::<vmHeader_t>());
    // SAFETY: n bytes of each, and vmHeader_t is plain ints
    unsafe { std::ptr::copy_nonoverlapping(file.as_ptr(), &mut h as *mut vmHeader_t as *mut u8, n) };
    h
}

/// Byte swap the header (LittleLong is the identity on x86) and validate
/// it. Returns the power-of-two data size, or None for a bad header.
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

/// A .qvm read through the file system; None if there is none.
unsafe fn read_qvm(filename: *const c_char) -> ComResult<Option<(*mut c_void, &'static [u8])>> {
    let mut buf: *mut c_void = null_mut();
    let length = FS_ReadFile(filename, &mut buf)?;
    if buf.is_null() {
        return Ok(None);
    }
    Ok(Some((buf, std::slice::from_raw_parts(buf as *const u8, length.max(0) as usize))))
}

/// Reload the data, but leave everything else in place. This allows a
/// server to do a map_restart without changing memory allocation.
pub unsafe fn vm_restart(mut vm: *mut Vm) -> ComResult<*mut Vm> {
    let mut filename = [0 as c_char; MAX_QPATH];

    // DLL's can't be restarted in place
    if (*vm).is_native() {
        let mut name = [0 as c_char; MAX_QPATH];
        let syscalls = (*vm).syscalls.expect("VM_Restart: a vm without its syscalls");
        let imports = (*vm).imports;
        Q_strncpyz(name.as_mut_ptr(), (*vm).name.as_ptr(), MAX_QPATH as c_int);

        VM_Free(vm);

        vm = vm_create(name.as_ptr(), syscalls, imports, VMI_NATIVE)?;
        return Ok(vm);
    }

    // load the image
    com_printf!(c!("VM_Restart()\n"), filename.as_ptr());
    com_sprintf!(filename.as_mut_ptr(), MAX_QPATH as c_int, c!("vm/%s.qvm"), (*vm).name.as_ptr());
    com_printf!(c!("Loading vm file %s.\n"), filename.as_ptr());
    let Some((buf, file)) = read_qvm(filename.as_ptr())? else {
        return com_err!(ERR_DROP, c!("VM_Restart failed.\n"));
    };

    // validate
    let image = match ((*vm).image(), check_header(file)) {
        (Some(image), Some(n)) if n as usize <= image.len() => &mut (&mut *image)[..n as usize],
        _ => {
            VM_Free(vm);
            FS_FreeFile(buf)?;
            return com_err!(ERR_FATAL, c!("%s has bad header"), filename.as_ptr());
        }
    };

    // clear the data, and copy the intialized data
    image.fill(0);
    let init = init_data(file);
    image[..init.len()].copy_from_slice(init);

    // byte swap the longs (LittleLong is the identity)

    // free the original file
    FS_FreeFile(buf)?;

    Ok(vm)
}

/// If image ends in .qvm it will be interpreted, otherwise it will attempt
/// to load as a system dll
pub unsafe fn vm_create(
    module: *const c_char,
    syscalls: SystemCalls,
    imports: ModuleImports,
    mut interpret: vmInterpret_t,
) -> ComResult<*mut Vm> {
    let mut filename = [0 as c_char; MAX_QPATH];

    if module.is_null() || *module == 0 {
        return com_err!(ERR_FATAL, c!("VM_Create: bad parms"));
    }

    let remaining = Hunk_MemoryRemaining();

    // see if we already have the VM
    for i in 0..MAX_VM {
        if Q_stricmp((*table(i)).name.as_ptr(), module) == 0 {
            return Ok(table(i));
        }
    }

    // find a free vm
    let Some(i) = (0..MAX_VM).find(|&i| (*table(i)).name[0] == 0) else {
        return com_err!(ERR_FATAL, c!("VM_Create: no free vm_t"));
    };

    let vm = table(i);
    *vm = Vm::named(CStr::from_ptr(module), syscalls, imports);

    // never allow dll loading with a demo
    if interpret == VMI_NATIVE && Cvar_VariableValue(c!("fs_restrict")) != 0.0 {
        interpret = VMI_BYTECODE;
    }

    if interpret == VMI_NATIVE {
        // try to load as a system dll
        com_printf!(c!("Loading dll file %s.\n"), (*vm).name.as_ptr());
        if load_native(&mut *vm, module) {
            return Ok(vm);
        }

        com_printf!(c!("Failed to load dll, looking for qvm.\n"));
    }

    // load the image
    com_sprintf!(filename.as_mut_ptr(), MAX_QPATH as c_int, c!("vm/%s.qvm"), (*vm).name.as_ptr());
    com_printf!(c!("Loading vm file %s.\n"), filename.as_ptr());
    let Some((buf, file)) = read_qvm(filename.as_ptr())? else {
        com_printf!(c!("Failed.\n"));
        VM_Free(vm);
        return Ok(null_mut());
    };

    // validate
    let Some(data_length) = check_header(file) else {
        VM_Free(vm);
        FS_FreeFile(buf)?;
        return com_err!(ERR_FATAL, c!("%s has bad header"), filename.as_ptr());
    };
    let h = header(file);

    // allocate zero filled space for initialized and uninitialized data
    let image = std::slice::from_raw_parts_mut(Hunk_Alloc(data_length, h_high)? as *mut u8, data_length as usize);

    // copy the intialized data
    let init = init_data(file);
    image[..init.len()].copy_from_slice(init);

    // byte swap the longs (LittleLong is the identity)

    // the C's jump table and translated code on the hunk: the prepared code
    // holds them, but they are allocated for the same hunk use
    Hunk_Alloc(h.instructionCount.wrapping_mul(4), h_high)?;
    Hunk_Alloc(h.codeLength.wrapping_mul(4), h_high)?;

    // no bytecode compiler on x64: always interpreted
    let prepared = Prepared::new(file);

    // free the original file
    FS_FreeFile(buf)?;

    let prepared = Arc::new(prepared?);
    (*vm).kind = VmKind::Interpreted(Interp { image, prepared, code_length: h.codeLength });

    // load the map file
    VM_LoadSymbols(&mut *vm)?;

    // the stack is implicitly at the end of the image
    (*vm).program_stack = data_length;

    com_printf!(c!("%s loaded in %d bytes on the hunk\n"), module, remaining - Hunk_MemoryRemaining());

    Ok(vm)
}

/// vm_create's native module: the one the executable links for `module`
/// in the game directory id's Sys_LoadDll looked for `<module>x86_64.so`
/// in (fs_game's, else fs_gamedir: baseq3, or fs_basegame), so baseq3's or
/// missionpack's; none for any other mod, which then runs its QVM, as with
/// no .so. Its globals start over (id dlopened the .so afresh), and
/// dllEntry gets the system calls.
unsafe fn load_native(vm: &mut Vm, module: *const c_char) -> bool {
    let fs_game = Cvar_VariableString(c!("fs_game"));
    let dir = if *fs_game != 0 { fs_game as *const c_char } else { crate::files::game_dir() };
    let found = match (CStr::from_ptr(module).to_str(), CStr::from_ptr(dir).to_str()) {
        (Ok(name), Ok(game)) => crate::host::native_module(name, game),
        _ => None,
    };
    // (no message: VM_Create's "Failed to load dll, looking for qvm." follows)
    let Some(m) = found else {
        return false;
    };
    (m.reset)();
    vm.kind = VmKind::Native(match (&m.entry, vm.imports) {
        (ModuleEntry::Game { set_imports, exports }, ModuleImports::Game(imports)) => {
            set_imports(imports);
            Native::Game(*exports)
        }
        (ModuleEntry::Cgame { set_imports, exports }, ModuleImports::Cgame(imports)) => {
            set_imports(imports);
            Native::Cgame(*exports)
        }
        (ModuleEntry::Syscalls { dll_entry, vm_main }, _) => {
            dll_entry(vm_dll_syscall);
            Native::Syscalls(*vm_main)
        }
        _ => panic!("VM_Create: the module's entry does not take the engine's imports"),
    });
    let mut fqpath = [0 as c_char; MAX_QPATH];
    com_sprintf!(fqpath.as_mut_ptr(), MAX_QPATH as c_int, c!("%s/%s"), dir, module);
    com_printf!(c!("VM_Create(%s): native module %s linked in\n"), module, fqpath.as_ptr());
    true
}

/// Empties vm's slot. (A native module stays linked in: nothing to
/// unload.)
pub unsafe fn vm_free(vm: *mut Vm) {
    *vm = Vm::EMPTY;

    currentVM.store(null_mut(), Relaxed);
    lastVM.store(null_mut(), Relaxed);
}

pub unsafe fn VM_Clear() {
    for i in 0..MAX_VM {
        *table(i) = Vm::EMPTY;
    }
    currentVM.store(null_mut(), Relaxed);
    lastVM.store(null_mut(), Relaxed);
}

// ---------------------------------------------------------------------
// vm.c's entries

pub unsafe extern "C-unwind" fn VM_Free(vm: *mut Vm) {
    vm_free(vm)
}

//=================================================================

unsafe extern "C-unwind" fn VM_ProfileSort(a: *const c_void, b: *const c_void) -> c_int {
    let sa = &**(a as *const *const Symbol);
    let sb = &**(b as *const *const Symbol);
    sa.profile_count.cmp(&sb.profile_count) as c_int
}

extern "C-unwind" {
    fn qsort(
        base: *mut c_void,
        n: usize,
        size: usize,
        cmp: unsafe extern "C-unwind" fn(*const c_void, *const c_void) -> c_int,
    );
}

pub unsafe fn VM_VmProfile_f() -> ComResult<()> {
    let vm = lastVM.load(Relaxed);
    if vm.is_null() {
        return Ok(());
    }

    let vm = &mut *vm;

    if vm.symbols.is_empty() {
        return Ok(());
    }

    let total: f64 = vm.symbols.iter().map(|s| s.profile_count as f64).sum();
    // qsort, as the C: its order of equal counts is glibc's
    let mut sorted: Vec<*mut Symbol> = vm.symbols.iter_mut().map(|s| s as *mut Symbol).collect();
    qsort(sorted.as_mut_ptr() as *mut c_void, sorted.len(), size_of::<*mut Symbol>(), VM_ProfileSort);

    for &sym in &sorted {
        let sym = &mut *sym;
        let perc = c_dtoi((100.0f32 * sym.profile_count as f32) as f64 / total);
        com_printf!(c!("%2i%% %9i %s\n"), perc, sym.profile_count, sym.name.as_ptr());
        sym.profile_count = 0;
    }

    com_printf!(c!("    %9.0f total\n"), total);
    Ok(())
}

pub unsafe fn VM_VmInfo_f() -> ComResult<()> {
    com_printf!(c!("Registered virtual machines:\n"));
    for i in 0..MAX_VM {
        let vm = &*table(i);
        if vm.name[0] == 0 {
            break;
        }
        com_printf!(c!("%s : "), vm.name.as_ptr());
        let Some(image) = vm.image() else {
            com_printf!(c!("native\n"));
            continue;
        };
        com_printf!(c!("interpreted\n"));
        com_printf!(c!("    code length : %7i\n"), vm.code_length());
        com_printf!(c!("    table length: %7i\n"), vm.prepared_code().map_or(0, |(_, t)| t.len() as c_int * 4));
        com_printf!(c!("    data length : %7i\n"), image.len() as c_int);
    }
    Ok(())
}
