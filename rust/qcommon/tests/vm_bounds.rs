//! The syscall dispatchers' checked arguments (vm.rs: Vm::arg_block,
//! arg_string, arg_count) on a real data segment with a canary after it:
//! inside the segment they are VM_ArgPtr; a block, a string read or an
//! output count that would cross its end is stopped there (ERR_DROP, or the
//! count cut); a native module's pointers and NULL pass unchecked.
//!
//! The ERR_DROP comes back as the Err of a ComResult.

#![allow(static_mut_refs)]

extern crate q3platform;

use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, c_void};
use std::ptr::null_mut;

use qcommon::vm::{currentVM, SyscallArgs, Vm};
use std::sync::atomic::Ordering::Relaxed;

const SEG: usize = 4096;
const CANARY: usize = 64;
const CALL: isize = 100;

static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

unsafe fn no_calls(_: &Vm, _: &SyscallArgs) -> ComResult<isize> {
    Ok(0)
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
        let vm = Box::new(unsafe { Vm::interpreted(c"qagame", no_calls, image, &[]).unwrap() });
        let mut s = Seg { mem, vm };
        currentVM.store(&mut *s.vm, Relaxed);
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
        currentVM.store(null_mut(), Relaxed);
    }
}

/// Runs f; the (syscall, argument) of the out-of-bounds error it returned
/// ((-1, 0) for explicit_arg_string's).
fn caught(f: impl FnOnce() -> ComResult<()>) -> Option<(isize, usize)> {
    let e = f().err()?;
    let m = e.message.to_str().unwrap();
    if m.ends_with("a string the module returned is out of bounds") {
        return Some((-1, 0));
    }
    // "<vm> system call <call>: argument <i> out of bounds"
    let rest = &m[m.find("system call ").unwrap() + 12..];
    let (call, rest) = rest.split_once(": argument ").unwrap();
    let arg = rest.strip_suffix(" out of bounds").unwrap();
    Some((call.parse().unwrap(), arg.parse().unwrap()))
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
        assert_eq!(
            caught(|| {
                r = s.vm.arg_block(&args, 1, 16)?;
                Ok(())
            }),
            None
        );
        assert_eq!(r, s.at(SEG - 16));
    }
    // one byte more: stopped
    let args = mk(&[CALL, 0, (SEG - 16) as isize]);
    assert_eq!(
        caught(|| unsafe {
            (s.vm.arg_block(&args, 2, 17)? as *mut u8).write_bytes(1, 17);
            Ok(())
        }),
        Some((CALL, 2))
    );
    // a negative pointer (the VM's 32-bit int, sign-extended) masks to the end
    let args = mk(&[CALL, -8]);
    assert_eq!(
        caught(|| {
            r = s.vm.arg_block(&args, 1, 8)?;
            Ok(())
        }),
        None
    );
    assert_eq!(r, s.at(SEG - 8));
    assert_eq!(
        caught(|| unsafe {
            (s.vm.arg_block(&args, 1, 9)? as *mut u8).write_bytes(1, 9);
            Ok(())
        }),
        Some((CALL, 1))
    );
    // NULL passes (VM_ArgPtr's NULL), whatever the length
    let args = mk(&[CALL, 0]);
    assert_eq!(
        caught(|| {
            r = s.vm.arg_block(&args, 1, 1 << 40)?;
            Ok(())
        }),
        None
    );
    assert!(r.is_null());
    assert!(s.canary_intact());
}

#[test]
fn native_unchecked() {
    let _g = lock();
    let mut s = Seg::new();
    unsafe extern "C-unwind" fn entry(
        _: c_int,
        _: c_int,
        _: c_int,
        _: c_int,
        _: c_int,
        _: c_int,
        _: c_int,
        _: c_int,
        _: c_int,
        _: c_int,
        _: c_int,
        _: c_int,
        _: c_int,
    ) -> isize {
        0
    }
    *s.vm = Vm::native(c"qagame", no_calls, entry);
    let args = mk(&[CALL, 0x1234_5678]);
    let mut r = null_mut();
    assert_eq!(
        caught(|| {
            r = s.vm.arg_block(&args, 1, 1 << 40)?;
            Ok(())
        }),
        None
    );
    assert_eq!(r as usize, 0x1234_5678);
    assert_eq!(s.vm.arg_count(&args, 1, 1 << 30, 4), 1 << 30);
}

#[test]
fn count() {
    let _g = lock();
    let s = Seg::new();
    let n = |p: isize, count: c_int, size: usize| s.vm.arg_count(&mk(&[CALL, p]), 1, count, size);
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
    assert_eq!(
        caught(|| {
            r = unsafe { s.vm.arg_string(&args, 1, usize::MAX) }?;
            Ok(())
        }),
        None
    );
    assert_eq!(r as *mut c_void, s.at(SEG - 4));
    // no NUL before the end: stopped, unless at most what is left is read
    s.mem[SEG - 1] = b'd';
    assert_eq!(
        caught(|| {
            r = unsafe { s.vm.arg_string(&args, 1, usize::MAX) }?;
            Ok(())
        }),
        Some((CALL, 1))
    );
    assert_eq!(
        caught(|| {
            r = unsafe { s.vm.arg_string(&args, 1, 5) }?;
            Ok(())
        }),
        Some((CALL, 1))
    );
    assert_eq!(
        caught(|| {
            r = unsafe { s.vm.arg_string(&args, 1, 4) }?;
            Ok(())
        }),
        None
    );
}

#[test]
fn explicit_string() {
    let _g = lock();
    let mut s = Seg::new();
    let vm: *const Vm = &*s.vm;
    s.mem[SEG - 4..SEG].copy_from_slice(b"abc\0");
    let mut r: *mut c_char = null_mut();
    assert_eq!(
        caught(|| {
            r = unsafe { (*vm).explicit_arg_string((SEG - 4) as isize) }?;
            Ok(())
        }),
        None
    );
    assert_eq!(r as *mut c_void, s.at(SEG - 4));
    // a negative return (vmMain's int, sign-extended) masks the same way
    assert_eq!(
        caught(|| {
            r = unsafe { (*vm).explicit_arg_string(-4) }?;
            Ok(())
        }),
        None
    );
    assert_eq!(r as *mut c_void, s.at(SEG - 4));
    s.mem[SEG - 1] = b'd';
    assert_eq!(
        caught(|| {
            r = unsafe { (*vm).explicit_arg_string((SEG - 4) as isize) }?;
            Ok(())
        }),
        Some((-1, 0))
    );
    // NULL: allowed (the client is let in)
    assert_eq!(
        caught(|| {
            r = unsafe { (*vm).explicit_arg_string(0) }?;
            Ok(())
        }),
        None
    );
    assert!(r.is_null());
}
