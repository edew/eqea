//! The syscall dispatchers' checked arguments (vm.rs: Vm::arg_block,
//! arg_string, arg_count) on a real data segment with a canary after it:
//! inside the segment they are VM_ArgPtr; a block, a string read or an
//! output count that would cross its end is stopped there (ERR_DROP, or the
//! count cut); a native module's pointers and NULL pass unchecked.
//!
//! The ERR_DROP is caught through VM_BoundsHook, except in `error_message`,
//! which lets Com_Error run in a child process (it aborts there) and reads
//! its message.

#![allow(static_mut_refs)]

extern crate q3ref;

use std::ffi::{c_char, c_int, c_void};
use std::ptr::{addr_of, addr_of_mut, null_mut};

use qcommon::abortframe::{call_with_abortframe, longjmp_abortframe, JmpBuf};
use qcommon::vm::{currentVM, SyscallArgs, Syscalls, Vm, VM_BoundsHook};

const SEG: usize = 4096;
const CANARY: usize = 64;
const CALL: isize = 100;

static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

unsafe fn no_calls(_: &Vm, _: &SyscallArgs) -> isize {
    0
}

/// A syscall's argument array.
fn mk(v: &[isize]) -> SyscallArgs {
    let mut a = [0isize; 16];
    a[..v.len()].copy_from_slice(v);
    a
}

/// A bytecode VM named qagame whose data segment is the first SEG bytes of
/// `mem`; the CANARY bytes after it are 0xcc. (currentVM, which
/// explicit_arg_string wants set, as after a vm_call.)
struct Seg {
    mem: Vec<u8>,
    vm: Box<Vm>,
}

impl Seg {
    fn new() -> Seg {
        let mut mem = vec![0u8; SEG + CANARY];
        mem[SEG..].fill(0xcc);
        let image = std::ptr::slice_from_raw_parts_mut(mem.as_mut_ptr(), SEG);
        let vm = Box::new(unsafe { Vm::interpreted(c"qagame", Syscalls::Rust(no_calls), image, &[]) });
        let mut s = Seg { mem, vm };
        unsafe { currentVM = &mut *s.vm };
        s
    }
    fn at(&mut self, off: usize) -> *mut c_void {
        unsafe { self.mem.as_mut_ptr().add(off) as *mut c_void }
    }
    fn canary_intact(&self) -> bool {
        self.mem[SEG..].iter().all(|&b| b == 0xcc)
    }
}

impl Drop for Seg {
    fn drop(&mut self) {
        unsafe { currentVM = null_mut() };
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

/// Runs f; the (syscall, argument) of the out-of-bounds error it ended in.
fn caught(mut f: impl FnMut()) -> Option<(isize, usize)> {
    unsafe {
        CAUGHT = None;
        VM_BoundsHook = Some(hook);
        let mut d: &mut dyn FnMut() = &mut f;
        call_with_abortframe(addr_of_mut!(FRAME), trampoline, &mut d as *mut &mut dyn FnMut() as *mut c_void);
        VM_BoundsHook = None;
        CAUGHT
    }
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[test]
fn block() {
    let _g = lock();
    let mut s = Seg::new();
    let mut r = null_mut();
    // the last 16 bytes; a pointer with bits above the mask is masked first
    for p in [SEG - 16, 3 * SEG + SEG - 16] {
        let args = mk(&[CALL, p as isize]);
        assert_eq!(caught(|| r = unsafe { s.vm.arg_block(&args, 1, 16) }), None);
        assert_eq!(r, s.at(SEG - 16));
    }
    // one byte more: stopped
    let args = mk(&[CALL, 0, (SEG - 16) as isize]);
    assert_eq!(caught(|| unsafe { (s.vm.arg_block(&args, 2, 17) as *mut u8).write_bytes(1, 17) }), Some((CALL, 2)));
    // a negative pointer (the VM's 32-bit int, sign-extended) masks to the end
    let args = mk(&[CALL, -8]);
    assert_eq!(caught(|| r = unsafe { s.vm.arg_block(&args, 1, 8) }), None);
    assert_eq!(r, s.at(SEG - 8));
    assert_eq!(caught(|| unsafe { (s.vm.arg_block(&args, 1, 9) as *mut u8).write_bytes(1, 9) }), Some((CALL, 1)));
    // NULL passes (VM_ArgPtr's NULL), whatever the length
    let args = mk(&[CALL, 0]);
    assert_eq!(caught(|| r = unsafe { s.vm.arg_block(&args, 1, 1 << 40) }), None);
    assert!(r.is_null());
    assert!(s.canary_intact());
}

#[test]
fn native_unchecked() {
    let _g = lock();
    let mut s = Seg::new();
    unsafe extern "C" fn entry(
        _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int, _: c_int,
        _: c_int, _: c_int,
    ) -> isize {
        0
    }
    *s.vm = Vm::native(c"qagame", Syscalls::Rust(no_calls), entry);
    let args = mk(&[CALL, 0x1234_5678]);
    let mut r = null_mut();
    assert_eq!(caught(|| r = unsafe { s.vm.arg_block(&args, 1, 1 << 40) }), None);
    assert_eq!(r as usize, 0x1234_5678);
    assert_eq!(s.vm.arg_count(&args, 1, 1 << 30, 4), 1 << 30);
}

#[test]
fn count() {
    let _g = lock();
    let s = Seg::new();
    let n = |p: isize, count: c_int, size: usize| { s.vm.arg_count(&mk(&[CALL, p]), 1, count, size) };
    let p = (SEG - 10) as isize;
    assert_eq!(n(p, 100, 1), 10);
    assert_eq!(n(p, 10, 1), 10);
    assert_eq!(n(p, 9, 1), 9);
    assert_eq!(n(p, 100, 4), 2);
    assert_eq!(n(p, 100, 12), 0);
    assert_eq!(n(p, 0, 1), 0);
    assert_eq!(n(p, -5, 1), -5);
    assert_eq!(n(0, 100, 1), 100);
    assert_eq!(n(16, 100, 1), 100);
}

#[test]
fn string() {
    let _g = lock();
    let mut s = Seg::new();
    s.mem[SEG - 4..SEG].copy_from_slice(b"abc\0");
    let mut r: *mut c_char = null_mut();
    let args = mk(&[CALL, (SEG - 4) as isize]);
    assert_eq!(caught(|| r = unsafe { s.vm.arg_string(&args, 1, usize::MAX) }), None);
    assert_eq!(r as *mut c_void, s.at(SEG - 4));
    // no NUL before the end: stopped, unless at most what is left is read
    s.mem[SEG - 1] = b'd';
    assert_eq!(caught(|| r = unsafe { s.vm.arg_string(&args, 1, usize::MAX) }), Some((CALL, 1)));
    assert_eq!(caught(|| r = unsafe { s.vm.arg_string(&args, 1, 5) }), Some((CALL, 1)));
    assert_eq!(caught(|| r = unsafe { s.vm.arg_string(&args, 1, 4) }), None);
}

#[test]
fn explicit_string() {
    let _g = lock();
    let mut s = Seg::new();
    let vm: *const Vm = &*s.vm;
    s.mem[SEG - 4..SEG].copy_from_slice(b"abc\0");
    let mut r: *mut c_char = null_mut();
    assert_eq!(caught(|| r = unsafe { (*vm).explicit_arg_string((SEG - 4) as isize) }), None);
    assert_eq!(r as *mut c_void, s.at(SEG - 4));
    // a negative return (vmMain's int, sign-extended) masks the same way
    assert_eq!(caught(|| r = unsafe { (*vm).explicit_arg_string(-4) }), None);
    assert_eq!(r as *mut c_void, s.at(SEG - 4));
    s.mem[SEG - 1] = b'd';
    assert_eq!(caught(|| r = unsafe { (*vm).explicit_arg_string((SEG - 4) as isize) }), Some((-1, 0)));
    // NULL: allowed (the client is let in)
    assert_eq!(caught(|| r = unsafe { (*vm).explicit_arg_string(0) }), None);
    assert!(r.is_null());
}

// ---------------------------------------------------------------------------
// Without the hook: Com_Error(ERR_DROP), which aborts in a test process.

#[test]
#[ignore]
fn error_child() {
    if std::env::var_os("VM_BOUNDS_CHILD").is_none() {
        return;
    }
    let s = Seg::new();
    let args = mk(&[CALL, 0, 0, (SEG - 4) as isize]);
    unsafe { s.vm.arg_block(&args, 3, 5) };
    eprintln!("returned");
}

#[test]
fn error_message() {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["error_child", "--exact", "--ignored", "--nocapture", "--test-threads=1"])
        .env("VM_BOUNDS_CHILD", "1")
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{err}");
    assert!(err.contains("qagame system call 100: argument 3 out of bounds"), "{err}");
    assert!(!err.contains("returned"), "{err}");
}
