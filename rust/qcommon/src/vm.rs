//! vm.c: loading and calling the game modules (native .so or .qvm run by
//! vm_interpreted), their symbol maps, and the vmprofile/vminfo commands.
//!
//! Ported line for line. x64 has no bytecode compiler (NO_VM_COMPILED), so
//! a .qvm is always interpreted and vm->compiled is always qfalse.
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
//! VM_DllSyscall and VM_Call are C variadics: see q3shared::variadic!.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int, c_void};
use std::ptr::{addr_of_mut, null_mut};

use q3shared::libc::*;
use q3shared::q_shared::{com_sprintf, COM_Parse, COM_StripExtension, Q_stricmp, Q_strncpyz};
use q3shared::{c, c_dtoi, VaList};

use crate::common::{
    com_developer, Com_Error, Com_Printf, Hunk_Alloc, Hunk_MemoryRemaining, Z_Free, Z_Malloc, ERR_DROP, ERR_FATAL,
};
use crate::cvar::{Cvar_Get, Cvar_VariableValue};
use crate::engine::Cmd_AddCommand;
use crate::files::{FS_FreeFile, FS_ReadFile};
use crate::sys::{vmHeader_t, vmSymbol_s, vm_t};
use crate::vm_interpreted::{VM_CallInterpreted, VM_PrepareInterpreter};

type vmSymbol_t = vmSymbol_s;

const MAX_QPATH: usize = 64;
const MAX_TOKEN_CHARS: usize = 1024;
const VM_MAGIC: c_int = 0x12721444;
const CVAR_ARCHIVE: c_int = 1;
const h_high: c_int = 0;

pub const VMI_NATIVE: c_int = 0;
pub const VMI_BYTECODE: c_int = 1;
pub const VMI_COMPILED: c_int = 2;

/// The most arguments a syscall takes (including the call number) and the
/// most vmMain takes (likewise).
const MAX_VMSYSCALL_ARGS: usize = 16;
const MAX_VMMAIN_ARGS: usize = 13;

type EntryPoint = Option<unsafe extern "C" fn(c_int, ...) -> isize>;
type SystemCalls = Option<unsafe extern "C" fn(*mut isize) -> isize>;

extern "C" {
    fn Sys_LoadDll(
        name: *const c_char,
        fqpath: *mut c_char,
        entryPoint: *mut EntryPoint,
        systemcalls: unsafe extern "C" fn(),
    ) -> *mut c_void;
    fn Sys_UnloadDll(dllHandle: *mut c_void);
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut c_void;
    fn fprintf(f: *mut c_void, fmt: *const c_char, ...) -> c_int;
    fn qsort(base: *mut c_void, n: usize, size: usize, cmp: unsafe extern "C" fn(*const c_void, *const c_void) -> c_int);
}

#[no_mangle]
pub static mut currentVM: *mut vm_t = null_mut(); // bk001212
#[no_mangle]
pub static mut lastVM: *mut vm_t = null_mut(); // bk001212
#[no_mangle]
pub static mut vm_debugLevel: c_int = 0;

const MAX_VM: usize = 3;
#[no_mangle]
pub static mut vmTable: [vm_t; MAX_VM] = unsafe { std::mem::zeroed() };

#[inline]
unsafe fn table(i: usize) -> *mut vm_t {
    (addr_of_mut!(vmTable) as *mut vm_t).add(i)
}

/// converts a VM pointer to a C pointer and checks to make sure that the
/// range is acceptable
#[no_mangle]
pub extern "C" fn VM_VM2C(p: c_int, _length: c_int) -> *mut c_void {
    p as isize as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn VM_Debug(level: c_int) {
    vm_debugLevel = level;
}

#[no_mangle]
pub unsafe extern "C" fn VM_Init() {
    Cvar_Get(c!("vm_cgame"), c!("2"), CVAR_ARCHIVE); // !@# SHIP WITH SET TO 2
    Cvar_Get(c!("vm_game"), c!("2"), CVAR_ARCHIVE); // !@# SHIP WITH SET TO 2
    Cvar_Get(c!("vm_ui"), c!("2"), CVAR_ARCHIVE); // !@# SHIP WITH SET TO 2

    Cmd_AddCommand(c!("vmprofile"), Some(VM_VmProfile_f));
    Cmd_AddCommand(c!("vminfo"), Some(VM_VmInfo_f));

    memset(addr_of_mut!(vmTable) as *mut c_void, 0, std::mem::size_of::<[vm_t; MAX_VM]>());
}

static mut value_to_symbol_text: [c_char; MAX_TOKEN_CHARS] = [0; MAX_TOKEN_CHARS];

/// Assumes a program counter value
#[no_mangle]
pub unsafe extern "C" fn VM_ValueToSymbol(vm: *mut vm_t, value: c_int) -> *const c_char {
    let mut sym = (*vm).symbols;
    if sym.is_null() {
        return c!("NO SYMBOLS");
    }

    // find the symbol
    while !(*sym).next.is_null() && (*(*sym).next).symValue <= value {
        sym = (*sym).next;
    }

    if value == (*sym).symValue {
        return (*sym).symName.as_ptr();
    }

    let text = addr_of_mut!(value_to_symbol_text) as *mut c_char;
    com_sprintf(
        text,
        MAX_TOKEN_CHARS as c_int,
        c!("%s+%i"),
        (*sym).symName.as_ptr(),
        value.wrapping_sub((*sym).symValue),
    );

    text
}

static mut nullSym: vmSymbol_t = unsafe { std::mem::zeroed() };

/// For profiling, find the symbol behind this value
#[no_mangle]
pub unsafe extern "C" fn VM_ValueToFunctionSymbol(vm: *mut vm_t, value: c_int) -> *mut vmSymbol_t {
    let mut sym = (*vm).symbols;
    if sym.is_null() {
        return addr_of_mut!(nullSym);
    }

    while !(*sym).next.is_null() && (*(*sym).next).symValue <= value {
        sym = (*sym).next;
    }

    sym
}

#[no_mangle]
pub unsafe extern "C" fn VM_SymbolToValue(vm: *mut vm_t, symbol: *const c_char) -> c_int {
    let mut sym = (*vm).symbols;
    while !sym.is_null() {
        if strcmp(symbol, (*sym).symName.as_ptr()) == 0 {
            return (*sym).symValue;
        }
        sym = (*sym).next;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn VM_SymbolForCompiledPointer(vm: *mut vm_t, code: *mut c_void) -> *const c_char {
    let vm_ = &*vm;
    if (code as usize) < (vm_.codeBase as usize) {
        return c!("Before code block");
    }
    if (code as usize) >= (vm_.codeBase as usize).wrapping_add(vm_.codeLength as usize) {
        return c!("After code block");
    }

    // find which original instruction it is after
    let mut i: c_int = 0;
    while i < vm_.codeLength {
        if (*vm_.instructionPointers.add(i as usize) as isize as usize) > code as usize {
            break;
        }
        i += 1;
    }
    i -= 1;

    // now look up the bytecode instruction pointer
    VM_ValueToSymbol(vm, i)
}

#[no_mangle]
pub unsafe extern "C" fn ParseHex(mut text: *const c_char) -> c_int {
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

#[no_mangle]
pub unsafe extern "C" fn VM_LoadSymbols(vm: *mut vm_t) {
    let mut name = [0 as c_char; MAX_QPATH];
    let mut symbols = [0 as c_char; MAX_QPATH];
    let mut mapfile: *mut c_char = null_mut();

    // don't load symbols if not developer
    if (*com_developer).integer == 0 {
        return;
    }

    COM_StripExtension((*vm).name.as_ptr(), name.as_mut_ptr());
    com_sprintf(symbols.as_mut_ptr(), MAX_QPATH as c_int, c!("vm/%s.map"), name.as_ptr());
    let _len = FS_ReadFile(symbols.as_ptr(), &mut mapfile as *mut *mut c_char as *mut *mut c_void);
    if mapfile.is_null() {
        Com_Printf(c!("Couldn't load symbol file: %s\n"), symbols.as_ptr());
        return;
    }

    let num_instructions = (*vm).instructionPointersLength >> 2;

    // parse the symbols
    let mut text_p = mapfile;
    let mut prev: *mut *mut vmSymbol_t = &mut (*vm).symbols;
    let mut count = 0;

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
            Com_Printf(c!("WARNING: incomplete line at end of file\n"));
            break;
        }
        let mut value = ParseHex(token);

        token = COM_Parse(&mut text_p);
        if *token == 0 {
            Com_Printf(c!("WARNING: incomplete line at end of file\n"));
            break;
        }
        let chars = strlen(token) as c_int;
        let sym = Hunk_Alloc(std::mem::size_of::<vmSymbol_t>() as c_int + chars, h_high) as *mut vmSymbol_t;
        *prev = sym;
        prev = &mut (*sym).next;
        (*sym).next = null_mut();

        // convert value from an instruction number to a code offset
        if value >= 0 && value < num_instructions {
            value = *(*vm).instructionPointers.add(value as usize);
        }

        (*sym).symValue = value;
        Q_strncpyz((*sym).symName.as_mut_ptr(), token, chars + 1);

        count += 1;
    }

    (*vm).numSymbols = count;
    Com_Printf(c!("%i symbols parsed from %s\n"), count, symbols.as_ptr());
    FS_FreeFile(mapfile as *mut c_void);
}

/// Dlls will call this directly. Collects MAX_VMSYSCALL_ARGS arguments with
/// stdarg (on x64 they are in registers, and pointers do not fit in an
/// int); any extra beyond what the syscall takes are thrown away.
unsafe extern "C" fn vm_dll_syscall_v(arg: isize, ap: VaList) -> isize {
    let mut args = [0isize; MAX_VMSYSCALL_ARGS];
    args[0] = arg;
    let ap = &mut *ap;
    for a in args.iter_mut().skip(1) {
        *a = ap.arg_i64() as isize;
    }
    ((*currentVM).systemCall.unwrap_unchecked())(args.as_mut_ptr())
}

/// VM_Call: every vmMain argument is an int, collected with stdarg.
unsafe extern "C" fn vm_call_v(vm: *mut vm_t, callnum: c_int, ap: VaList) -> isize {
    let mut args = [0 as c_int; MAX_VMMAIN_ARGS]; // callnum, then its arguments

    if vm.is_null() {
        Com_Error(ERR_FATAL, c!("VM_Call with NULL vm"));
    }

    let old_vm = currentVM;
    currentVM = vm;
    lastVM = vm;

    if vm_debugLevel != 0 {
        Com_Printf(c!("VM_Call( %i )\n"), callnum);
    }

    args[0] = callnum;
    let ap = &mut *ap;
    for a in args.iter_mut().skip(1) {
        *a = ap.arg_i64() as c_int;
    }

    // if we have a dll loaded, call it directly
    let r = if let Some(entry) = (*vm).entryPoint {
        entry(
            args[0], args[1], args[2], args[3], args[4], args[5], args[6], args[7], args[8], args[9], args[10],
            args[11], args[12],
        )
    } else {
        VM_CallInterpreted(vm, args.as_mut_ptr()) as isize
    };

    if !old_vm.is_null() {
        // bk001220 - assert(currentVM!=NULL) for oldVM==NULL
        currentVM = old_vm;
    }
    r
}

mod entry {
    q3shared::variadic!(VM_DllSyscall / 1 => super::vm_dll_syscall_v);
    q3shared::variadic!(VM_Call / 2 => super::vm_call_v);
}

extern "C" {
    pub fn VM_DllSyscall(arg: isize, ...) -> isize;
    pub fn VM_Call(vm: *mut vm_t, callnum: c_int, ...) -> isize;
}

/// Byte swap the header (LittleLong is the identity on x86) and validate
/// it. Returns the power-of-two data size, or None for a bad header.
unsafe fn check_header(header: *mut vmHeader_t, length: c_int) -> Option<c_int> {
    let h = &*header;
    if h.vmMagic != VM_MAGIC || h.bssLength < 0 || h.dataLength < 0 || h.litLength < 0 || h.codeLength <= 0 {
        return None;
    }
    // past the C: the initialised data must be inside the file, and the
    // image size must leave the power-of-two loop defined
    let init = h.dataLength as i64 + h.litLength as i64;
    if h.dataOffset < 0 || h.dataOffset as i64 + init > length as i64 || h.instructionCount < 0 {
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

/// Reload the data, but leave everything else in place. This allows a
/// server to do a map_restart without changing memory allocation.
#[no_mangle]
pub unsafe extern "C" fn VM_Restart(mut vm: *mut vm_t) -> *mut vm_t {
    let mut filename = [0 as c_char; MAX_QPATH];
    let mut header: *mut vmHeader_t = null_mut();

    // DLL's can't be restarted in place
    if !(*vm).dllHandle.is_null() {
        let mut name = [0 as c_char; MAX_QPATH];
        let system_call = (*vm).systemCall;
        Q_strncpyz(name.as_mut_ptr(), (*vm).name.as_ptr(), MAX_QPATH as c_int);

        VM_Free(vm);

        vm = VM_Create(name.as_ptr(), system_call, VMI_NATIVE);
        return vm;
    }

    // load the image
    Com_Printf(c!("VM_Restart()\n"), filename.as_ptr());
    com_sprintf(filename.as_mut_ptr(), MAX_QPATH as c_int, c!("vm/%s.qvm"), (*vm).name.as_ptr());
    Com_Printf(c!("Loading vm file %s.\n"), filename.as_ptr());
    let length = FS_ReadFile(filename.as_ptr(), &mut header as *mut *mut vmHeader_t as *mut *mut c_void);
    if header.is_null() {
        Com_Error(ERR_DROP, c!("VM_Restart failed.\n"));
    }

    // validate
    let data_length = match check_header(header, length) {
        Some(n) if n <= (*vm).dataMask + 1 => n,
        _ => {
            VM_Free(vm);
            Com_Error(ERR_FATAL, c!("%s has bad header"), filename.as_ptr());
        }
    };
    let h = &*header;

    // clear the data
    memset((*vm).dataBase as *mut c_void, 0, data_length as usize);

    // copy the intialized data
    memcpy(
        (*vm).dataBase as *mut c_void,
        (header as *const u8).add(h.dataOffset as usize) as *const c_void,
        (h.dataLength + h.litLength) as usize,
    );

    // byte swap the longs (LittleLong is the identity)

    // free the original file
    FS_FreeFile(header as *mut c_void);

    vm
}

const STACK_SIZE: c_int = 0x20000;

/// If image ends in .qvm it will be interpreted, otherwise it will attempt
/// to load as a system dll
#[no_mangle]
pub unsafe extern "C" fn VM_Create(module: *const c_char, systemCalls: SystemCalls, mut interpret: c_int) -> *mut vm_t {
    let mut filename = [0 as c_char; MAX_QPATH];
    let mut header: *mut vmHeader_t = null_mut();

    if module.is_null() || *module == 0 || systemCalls.is_none() {
        Com_Error(ERR_FATAL, c!("VM_Create: bad parms"));
    }

    let remaining = Hunk_MemoryRemaining();

    // see if we already have the VM
    for i in 0..MAX_VM {
        if Q_stricmp((*table(i)).name.as_ptr(), module) == 0 {
            return table(i);
        }
    }

    // find a free vm
    let mut i = 0;
    while i < MAX_VM {
        if (*table(i)).name[0] == 0 {
            break;
        }
        i += 1;
    }

    if i == MAX_VM {
        Com_Error(ERR_FATAL, c!("VM_Create: no free vm_t"));
    }

    let vm = table(i);

    Q_strncpyz((*vm).name.as_mut_ptr(), module, MAX_QPATH as c_int);
    (*vm).systemCall = systemCalls;

    // never allow dll loading with a demo
    if interpret == VMI_NATIVE && Cvar_VariableValue(c!("fs_restrict")) != 0.0 {
        interpret = VMI_COMPILED;
    }

    if interpret == VMI_NATIVE {
        // try to load as a system dll
        Com_Printf(c!("Loading dll file %s.\n"), (*vm).name.as_ptr());
        (*vm).dllHandle = Sys_LoadDll(module, (*vm).fqpath.as_mut_ptr(), &mut (*vm).entryPoint, VM_DllSyscall_entry());
        if !(*vm).dllHandle.is_null() {
            return vm;
        }

        Com_Printf(c!("Failed to load dll, looking for qvm.\n"));
    }

    // load the image
    com_sprintf(filename.as_mut_ptr(), MAX_QPATH as c_int, c!("vm/%s.qvm"), (*vm).name.as_ptr());
    Com_Printf(c!("Loading vm file %s.\n"), filename.as_ptr());
    let length = FS_ReadFile(filename.as_ptr(), &mut header as *mut *mut vmHeader_t as *mut *mut c_void);
    if header.is_null() {
        Com_Printf(c!("Failed.\n"));
        VM_Free(vm);
        return null_mut();
    }

    // validate
    let data_length = match check_header(header, length) {
        Some(n) => n,
        None => {
            VM_Free(vm);
            Com_Error(ERR_FATAL, c!("%s has bad header"), filename.as_ptr());
        }
    };
    let h = &*header;

    // allocate zero filled space for initialized and uninitialized data
    (*vm).dataBase = Hunk_Alloc(data_length, h_high) as *mut u8;
    (*vm).dataMask = data_length - 1;

    // copy the intialized data
    memcpy(
        (*vm).dataBase as *mut c_void,
        (header as *const u8).add(h.dataOffset as usize) as *const c_void,
        (h.dataLength + h.litLength) as usize,
    );

    // byte swap the longs (LittleLong is the identity)

    // allocate space for the jump targets, which will be filled in by the
    // compile/prep functions
    (*vm).instructionPointersLength = h.instructionCount.wrapping_mul(4);
    (*vm).instructionPointers = Hunk_Alloc((*vm).instructionPointersLength, h_high) as *mut c_int;

    // copy or compile the instructions
    (*vm).codeLength = h.codeLength;

    // NO_VM_COMPILED: always interpreted
    (*vm).compiled = 0;
    VM_PrepareInterpreter(vm, header);

    // free the original file
    FS_FreeFile(header as *mut c_void);

    // load the map file
    VM_LoadSymbols(vm);

    // the stack is implicitly at the end of the image
    (*vm).programStack = (*vm).dataMask + 1;
    (*vm).stackBottom = (*vm).programStack - STACK_SIZE;

    Com_Printf(c!("%s loaded in %d bytes on the hunk\n"), module, remaining - Hunk_MemoryRemaining());

    vm
}

/// VM_DllSyscall as the function pointer Sys_LoadDll hands the module.
fn VM_DllSyscall_entry() -> unsafe extern "C" fn() {
    entry::VM_DllSyscall
}

#[no_mangle]
pub unsafe extern "C" fn VM_Free(vm: *mut vm_t) {
    if !(*vm).dllHandle.is_null() {
        Sys_UnloadDll((*vm).dllHandle);
        memset(vm as *mut c_void, 0, std::mem::size_of::<vm_t>());
    }
    memset(vm as *mut c_void, 0, std::mem::size_of::<vm_t>());

    currentVM = null_mut();
    lastVM = null_mut();
}

#[no_mangle]
pub unsafe extern "C" fn VM_Clear() {
    for i in 0..MAX_VM {
        let vm = table(i);
        if !(*vm).dllHandle.is_null() {
            Sys_UnloadDll((*vm).dllHandle);
        }
        memset(vm as *mut c_void, 0, std::mem::size_of::<vm_t>());
    }
    currentVM = null_mut();
    lastVM = null_mut();
}

#[no_mangle]
pub unsafe extern "C" fn VM_ArgPtr(intValue: isize) -> *mut c_void {
    if intValue == 0 {
        return null_mut();
    }
    // bk001220 - currentVM is missing on reconnect
    if currentVM.is_null() {
        return null_mut();
    }

    if (*currentVM).entryPoint.is_some() {
        (*currentVM).dataBase.wrapping_offset(intValue) as *mut c_void
    } else {
        (*currentVM).dataBase.wrapping_offset(intValue & (*currentVM).dataMask as isize) as *mut c_void
    }
}

#[no_mangle]
pub unsafe extern "C" fn VM_ExplicitArgPtr(vm: *mut vm_t, intValue: isize) -> *mut c_void {
    if intValue == 0 {
        return null_mut();
    }

    // bk010124 - currentVM is missing on reconnect here as well?
    if currentVM.is_null() {
        return null_mut();
    }

    if (*vm).entryPoint.is_some() {
        (*vm).dataBase.wrapping_offset(intValue) as *mut c_void
    } else {
        (*vm).dataBase.wrapping_offset(intValue & (*vm).dataMask as isize) as *mut c_void
    }
}

//=================================================================

unsafe extern "C" fn VM_ProfileSort(a: *const c_void, b: *const c_void) -> c_int {
    let sa = *(a as *const *mut vmSymbol_t);
    let sb = *(b as *const *mut vmSymbol_t);

    if (*sa).profileCount < (*sb).profileCount {
        return -1;
    }
    if (*sa).profileCount > (*sb).profileCount {
        return 1;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn VM_VmProfile_f() {
    if lastVM.is_null() {
        return;
    }

    let vm = lastVM;

    if (*vm).numSymbols == 0 {
        return;
    }

    let n = (*vm).numSymbols as usize;
    let sorted = Z_Malloc((n * std::mem::size_of::<*mut vmSymbol_t>()) as c_int) as *mut *mut vmSymbol_t;
    *sorted = (*vm).symbols;
    let mut total = (**sorted).profileCount as f64;
    for i in 1..n {
        *sorted.add(i) = (**sorted.add(i - 1)).next;
        total += (**sorted.add(i)).profileCount as f64;
    }

    qsort(sorted as *mut c_void, n, std::mem::size_of::<*mut vmSymbol_t>(), VM_ProfileSort);

    for i in 0..n {
        let sym = *sorted.add(i);

        let perc = c_dtoi((100.0f32 * (*sym).profileCount as f32) as f64 / total);
        Com_Printf(c!("%2i%% %9i %s\n"), perc, (*sym).profileCount, (*sym).symName.as_ptr());
        (*sym).profileCount = 0;
    }

    Com_Printf(c!("    %9.0f total\n"), total);

    Z_Free(sorted as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn VM_VmInfo_f() {
    Com_Printf(c!("Registered virtual machines:\n"));
    for i in 0..MAX_VM {
        let vm = &*table(i);
        if vm.name[0] == 0 {
            break;
        }
        Com_Printf(c!("%s : "), vm.name.as_ptr());
        if !vm.dllHandle.is_null() {
            Com_Printf(c!("native\n"));
            continue;
        }
        if vm.compiled != 0 {
            Com_Printf(c!("compiled on load\n"));
        } else {
            Com_Printf(c!("interpreted\n"));
        }
        Com_Printf(c!("    code length : %7i\n"), vm.codeLength);
        Com_Printf(c!("    table length: %7i\n"), vm.instructionPointersLength);
        Com_Printf(c!("    data length : %7i\n"), vm.dataMask + 1);
    }
}

static mut log_callnum: c_int = 0;
static mut log_f: *mut c_void = null_mut();

/// Insert calls to this while debugging the vm compiler
#[no_mangle]
pub unsafe extern "C" fn VM_LogSyscalls(args: *mut c_int) {
    if log_f.is_null() {
        log_f = fopen(c!("syscalls.log"), c!("w"));
    }
    log_callnum += 1;
    fprintf(
        log_f,
        c!("%i: %i (%i) = %i %i %i %i\n"),
        log_callnum,
        ((args as isize - (*currentVM).dataBase as isize) / 4) as c_int,
        *args,
        *args.add(1),
        *args.add(2),
        *args.add(3),
        *args.add(4),
    );
}
