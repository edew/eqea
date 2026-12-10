//! The cgame's and the ui's system calls on a bytecode VM's real data
//! segment, with a canary after it: a (pointer, length) that runs past the
//! segment's end no longer touches what follows. CG_/UI_MEMSET, MEMCPY,
//! STRNCPY, the struct writes (glconfig ...) and the PC_SourceFileAndLine
//! name end in an out-of-bounds error (ERR_DROP; caught here through
//! qcommon's VM_BoundsHook, as these tests have no abort frame); the
//! (buffer, size) outputs (ARGV, the cvar buffer, the cd key) write what
//! fits, cut and terminated at the end. Inside the segment, up to its last
//! byte, the calls are as before.
//!
//! Port only: compare_cgame_ui runs the modules as native ones, whose
//! pointers are the tests' own and unchecked.
#![allow(static_mut_refs)]

mod common;

use std::ffi::{c_char, c_void};
use std::ptr::{addr_of, addr_of_mut};

use common::*;
use q3cl::cl_cgame::CL_CgameSystemCalls;
use q3cl::cl_ui::CL_UISystemCalls;
use qcommon::vm::{SystemCalls, Syscalls, Vm};
use qcommon::abortframe::{call_with_abortframe, longjmp_abortframe, JmpBuf};

const SEG: usize = 1 << 16;
const CANARY: usize = 4096;
const END: isize = (SEG - 8) as isize;

extern "C" {
    fn Cmd_TokenizeString(text: *const c_char);
}

/// A bytecode VM as currentVM, its data segment the first SEG bytes of
/// `mem`, the CANARY bytes after it 0xcc.
struct Seg {
    mem: Vec<u8>,
    vm: Box<Vm>,
    old: *mut Vm,
}

impl Seg {
    fn new(name: &str) -> Seg {
        let mut mem = vec![0u8; SEG + CANARY];
        mem[SEG..].fill(0xcc);
        let image = std::ptr::slice_from_raw_parts_mut(mem.as_mut_ptr(), SEG);
        let name = std::ffi::CString::new(name).unwrap();
        let vm = Box::new(unsafe { Vm::interpreted(&name, Syscalls::Rust(CL_UISystemCalls), image, &[]) });
        let old = unsafe { qcommon::vm::currentVM };
        let mut s = Seg { mem, vm, old };
        unsafe { qcommon::vm::currentVM = &mut *s.vm };
        s
    }
    fn put(&mut self, off: usize, b: &[u8]) {
        self.mem[off..off + b.len()].copy_from_slice(b);
    }
    fn canary_intact(&self) -> bool {
        self.mem[SEG..].iter().all(|&b| b == 0xcc)
    }
}

impl Drop for Seg {
    fn drop(&mut self) {
        unsafe { qcommon::vm::currentVM = self.old };
    }
}

static mut FRAME: JmpBuf = JmpBuf::new();
static mut CAUGHT: Option<(isize, usize)> = None;

unsafe fn hook(call: isize, arg: usize) -> ! {
    CAUGHT = Some((call, arg));
    longjmp_abortframe(addr_of!(FRAME))
}

unsafe extern "C" fn trampoline(f: *mut c_void) {
    (*(f as *mut &mut dyn FnMut()))();
}

/// Runs a system call through `calls`; the (call, argument) of the
/// out-of-bounds error it ended in, if any.
fn call(calls: SystemCalls, args: &[isize]) -> Option<(isize, usize)> {
    let mut a = [0isize; 16];
    a[..args.len()].copy_from_slice(args);
    let mut f = || unsafe {
        calls(&*qcommon::vm::currentVM, &a);
    };
    unsafe {
        CAUGHT = None;
        qcommon::vm::VM_BoundsHook = Some(hook);
        let mut d: &mut dyn FnMut() = &mut f;
        call_with_abortframe(addr_of_mut!(FRAME), trampoline, &mut d as *mut &mut dyn FnMut() as *mut c_void);
        qcommon::vm::VM_BoundsHook = None;
        take_log();
        CAUGHT
    }
}

#[test]
fn cgame() {
    let _g = setup();
    let mut s = Seg::new("cgame");
    let cg: SystemCalls = CL_CgameSystemCalls;
    s.put(0x100, b"a string\0");
    for (what, args, arg) in [
        ("CG_MEMSET", vec![CG_MEMSET as isize, END, 0x55, 64], 1),
        ("CG_MEMCPY", vec![CG_MEMCPY as isize, END, 0x200, 64], 1),
        ("CG_MEMCPY source", vec![CG_MEMCPY as isize, 0x200, END, 64], 2),
        ("CG_STRNCPY", vec![CG_STRNCPY as isize, END, 0x100, 64], 1),
        ("CG_GETGLCONFIG", vec![CG_GETGLCONFIG as isize, END], 1),
        ("CG_PC_SOURCE_FILE_AND_LINE", vec![CG_PC_SOURCE_FILE_AND_LINE as isize, 1, END, 0x300], 2),
        // fixed-size inputs read: a vec3 with 8 bytes left
        ("CG_CM_POINTCONTENTS", vec![CG_CM_POINTCONTENTS as isize, END, 0], 1),
        ("CG_S_UPDATEENTITYPOSITION", vec![CG_S_UPDATEENTITYPOSITION as isize, 0, END], 2),
    ] {
        let before = s.mem[0x200..0x240].to_vec();
        assert_eq!(call(cg, &args), Some((args[0], arg)), "{what}");
        assert!(s.canary_intact(), "{what}: wrote past the segment");
        assert_eq!(s.mem[0x200..0x240], before[..], "{what}");
    }
    // up to the last byte: as before
    assert_eq!(call(cg, &[CG_MEMSET as isize, END, 0x55, 8]), None);
    assert_eq!(s.mem[SEG - 8..SEG], [0x55; 8]);
    assert_eq!(call(cg, &[CG_PC_SOURCE_FILE_AND_LINE as isize, 1, END - 8, END - 16]), None);
    assert_eq!(&s.mem[SEG - 16..SEG - 6], b"file.menu\0");
    assert_eq!(s.mem[SEG - 24..SEG - 20], 42i32.to_le_bytes());

    let t = std::ffi::CString::new("averyveryverylongargument second").unwrap();
    unsafe { Cmd_TokenizeString(t.as_ptr()) };
    assert_eq!(call(cg, &[CG_ARGV as isize, 0, END, 64]), None);
    assert_eq!(&s.mem[SEG - 8..SEG], b"averyve\0");
    assert_eq!(call(cg, &[CG_ARGS as isize, END, 64]), None);
    assert_eq!(&s.mem[SEG - 8..SEG], b"second\0\0");
    assert_eq!(call(cg, &[CG_ARGV as isize, 0, 0x400, 64]), None);
    assert_eq!(&s.mem[0x400..0x41a], b"averyveryverylongargument\0");
    assert!(s.canary_intact());
}

#[test]
fn ui() {
    let _g = setup();
    let mut s = Seg::new("ui");
    let ui: SystemCalls = CL_UISystemCalls;
    s.put(0x100, b"a string\0");
    for (what, args, arg) in [
        ("UI_MEMSET", vec![UI_MEMSET as isize, END, 0x55, 64], 1),
        ("UI_MEMCPY", vec![UI_MEMCPY as isize, END, 0x200, 64], 1),
        ("UI_STRNCPY", vec![UI_STRNCPY as isize, END, 0x100, 64], 1),
        ("UI_GETGLCONFIG", vec![UI_GETGLCONFIG as isize, END], 1),
        ("UI_GETCLIENTSTATE", vec![UI_GETCLIENTSTATE as isize, END], 1),
    ] {
        assert_eq!(call(ui, &args), Some((args[0], arg)), "{what}");
        assert!(s.canary_intact(), "{what}: wrote past the segment");
    }

    set_cvar("vmb_long", "a long cvar value, longer than eight");
    s.put(0x200, b"vmb_long\0");
    assert_eq!(call(ui, &[UI_CVAR_VARIABLESTRINGBUFFER as isize, 0x200, END, 1024]), None);
    assert_eq!(&s.mem[SEG - 8..SEG], b"a long \0");
    // the cd key: 16 bytes and a NUL, cut to the 8 left
    assert_eq!(call(ui, &[UI_GET_CDKEY as isize, END, 17]), None);
    assert_eq!(s.mem[SEG - 1], 0);
    assert_eq!(call(ui, &[UI_GET_CDKEY as isize, 0x300, 17]), None);
    assert_eq!(s.mem[0x310], 0);
    assert_eq!(s.mem[0x300..0x307], s.mem[SEG - 8..SEG - 1]);
    assert!(s.canary_intact());
}
