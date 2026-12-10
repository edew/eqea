//! the types and constants of `qcommon/vm_local.h` (under code/).
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;

pub const VM_OFFSET_PROGRAM_STACK: i32 = 0;
pub const VM_OFFSET_SYSTEM_CALL: i32 = 4;
pub const MAX_VMSYSCALL_ARGS: i32 = 16;
pub const MAX_VMMAIN_ARGS: i32 = 13;
pub const OP_UNDEF: opcode_t = 0;
pub const OP_IGNORE: opcode_t = 1;
pub const OP_BREAK: opcode_t = 2;
pub const OP_ENTER: opcode_t = 3;
pub const OP_LEAVE: opcode_t = 4;
pub const OP_CALL: opcode_t = 5;
pub const OP_PUSH: opcode_t = 6;
pub const OP_POP: opcode_t = 7;
pub const OP_CONST: opcode_t = 8;
pub const OP_LOCAL: opcode_t = 9;
pub const OP_JUMP: opcode_t = 10;
pub const OP_EQ: opcode_t = 11;
pub const OP_NE: opcode_t = 12;
pub const OP_LTI: opcode_t = 13;
pub const OP_LEI: opcode_t = 14;
pub const OP_GTI: opcode_t = 15;
pub const OP_GEI: opcode_t = 16;
pub const OP_LTU: opcode_t = 17;
pub const OP_LEU: opcode_t = 18;
pub const OP_GTU: opcode_t = 19;
pub const OP_GEU: opcode_t = 20;
pub const OP_EQF: opcode_t = 21;
pub const OP_NEF: opcode_t = 22;
pub const OP_LTF: opcode_t = 23;
pub const OP_LEF: opcode_t = 24;
pub const OP_GTF: opcode_t = 25;
pub const OP_GEF: opcode_t = 26;
pub const OP_LOAD1: opcode_t = 27;
pub const OP_LOAD2: opcode_t = 28;
pub const OP_LOAD4: opcode_t = 29;
pub const OP_STORE1: opcode_t = 30;
pub const OP_STORE2: opcode_t = 31;
pub const OP_STORE4: opcode_t = 32;
pub const OP_ARG: opcode_t = 33;
pub const OP_BLOCK_COPY: opcode_t = 34;
pub const OP_SEX8: opcode_t = 35;
pub const OP_SEX16: opcode_t = 36;
pub const OP_NEGI: opcode_t = 37;
pub const OP_ADD: opcode_t = 38;
pub const OP_SUB: opcode_t = 39;
pub const OP_DIVI: opcode_t = 40;
pub const OP_DIVU: opcode_t = 41;
pub const OP_MODI: opcode_t = 42;
pub const OP_MODU: opcode_t = 43;
pub const OP_MULI: opcode_t = 44;
pub const OP_MULU: opcode_t = 45;
pub const OP_BAND: opcode_t = 46;
pub const OP_BOR: opcode_t = 47;
pub const OP_BXOR: opcode_t = 48;
pub const OP_BCOM: opcode_t = 49;
pub const OP_LSH: opcode_t = 50;
pub const OP_RSHI: opcode_t = 51;
pub const OP_RSHU: opcode_t = 52;
pub const OP_NEGF: opcode_t = 53;
pub const OP_ADDF: opcode_t = 54;
pub const OP_SUBF: opcode_t = 55;
pub const OP_DIVF: opcode_t = 56;
pub const OP_MULF: opcode_t = 57;
pub const OP_CVIF: opcode_t = 58;
pub const OP_CVFI: opcode_t = 59;
pub type opcode_t = ::core::ffi::c_uint;
pub type vmptr_t = ::core::ffi::c_int;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct vmSymbol_s {
    pub next: *mut vmSymbol_s,
    pub symValue: ::core::ffi::c_int,
    pub profileCount: ::core::ffi::c_int,
    pub symName: [::core::ffi::c_char; 1usize],
}
impl Default for vmSymbol_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type vmSymbol_t = vmSymbol_s;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct vm_s {
    pub programStack: ::core::ffi::c_int,
    pub systemCall: ::core::option::Option<unsafe extern "C-unwind" fn(parms: *mut isize) -> isize>,
    pub name: [::core::ffi::c_char; 64usize],
    pub dllHandle: *mut ::core::ffi::c_void,
    pub entryPoint: ::core::option::Option<unsafe extern "C-unwind" fn(callNum: ::core::ffi::c_int, ...) -> isize>,
    pub currentlyInterpreting: qboolean,
    pub compiled: qboolean,
    pub codeBase: *mut byte,
    pub codeLength: ::core::ffi::c_int,
    pub instructionPointers: *mut ::core::ffi::c_int,
    pub instructionPointersLength: ::core::ffi::c_int,
    pub dataBase: *mut byte,
    pub dataMask: ::core::ffi::c_int,
    pub stackBottom: ::core::ffi::c_int,
    pub numSymbols: ::core::ffi::c_int,
    pub symbols: *mut vmSymbol_s,
    pub callLevel: ::core::ffi::c_int,
    pub breakFunction: ::core::ffi::c_int,
    pub breakCount: ::core::ffi::c_int,
    pub fqpath: [::core::ffi::c_char; 65usize],
}
impl Default for vm_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
