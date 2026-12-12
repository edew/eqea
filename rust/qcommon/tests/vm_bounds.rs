//! The syscall dispatchers' checked arguments (vm.rs: Vm::arg_read,
//! arg_write, arg_string, arg_count) on a real data segment: inside the
//! segment they are VM_ArgPtr's masked offset; a block, a string read or an
//! output count that would cross its end is stopped there (ERR_DROP, or the
//! count cut).
//!
//! The ERR_DROP comes back as the Err of a ComResult.

use q3shared::error::ComResult;
use std::ffi::c_int;

use qcommon::vm::{SyscallArgs, Vm};

const SEG: usize = 4096;
const CALL: isize = 100;

fn no_calls(_: &Vm, _: &SyscallArgs) -> ComResult<isize> {
    Ok(0)
}

/// A syscall's argument array.
fn mk(v: &[isize]) -> SyscallArgs {
    let mut a = [0isize; 16];
    a[..v.len()].copy_from_slice(v);
    a
}

/// A bytecode VM named qagame with a SEG-byte data segment.
fn seg() -> Vm {
    Vm::interpreted(c"qagame", no_calls, vec![0u8; SEG], &[]).unwrap()
}

/// The (syscall, argument) of the out-of-bounds error of `r`, if it is one.
fn caught<T>(r: ComResult<T>) -> Option<(isize, usize)> {
    let e = r.err()?;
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

#[test]
fn block() {
    let vm = seg();
    // the last 16 bytes; a pointer with bits above the mask is masked first
    for p in [SEG - 16, 3 * SEG + SEG - 16] {
        let args = mk(&[CALL, p as isize]);
        vm.arg_write(&args, 1, &[7u8; 16]).unwrap();
        assert_eq!(vm.arg_read(&args, 1, 16).unwrap(), [7u8; 16]);
        assert_eq!(vm.image_copy().unwrap()[SEG - 16..], [7u8; 16]);
    }
    // one byte more: stopped
    let args = mk(&[CALL, 0, (SEG - 16) as isize]);
    assert_eq!(caught(vm.arg_write(&args, 2, &[1u8; 17])), Some((CALL, 2)));
    assert_eq!(caught(vm.arg_read(&args, 2, 17)), Some((CALL, 2)));
    // a negative pointer (the VM's 32-bit int, sign-extended) masks to the end
    let args = mk(&[CALL, -8]);
    assert_eq!(caught(vm.arg_read(&args, 1, 8)), None);
    assert_eq!(caught(vm.arg_read(&args, 1, 9)), Some((CALL, 1)));
    // NULL: nothing to read, whatever the length
    let args = mk(&[CALL, 0]);
    assert!(vm.arg_is_null(&args, 1));
    assert_eq!(caught(vm.arg_read(&args, 1, 1 << 40)), Some((CALL, 1)));
    assert_eq!(caught(vm.arg_read(&args, 1, 0)), None);
}

#[test]
fn count() {
    let vm = seg();
    let n = |p: isize, count: c_int, size: usize| vm.arg_count(&mk(&[CALL, p]), 1, count, size);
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
    let vm = seg();
    vm.arg_write(&mk(&[CALL, (SEG - 4) as isize]), 1, b"abc\0").unwrap();
    let args = mk(&[CALL, (SEG - 4) as isize]);
    assert_eq!(vm.arg_string(&args, 1, usize::MAX).unwrap().as_bytes(), b"abc");
    // no NUL before the end: stopped, unless at most what is left is read
    vm.arg_write(&args, 1, b"abcd").unwrap();
    assert_eq!(caught(vm.arg_string(&args, 1, usize::MAX)), Some((CALL, 1)));
    assert_eq!(caught(vm.arg_string(&args, 1, 5)), Some((CALL, 1)));
    assert_eq!(vm.arg_string(&args, 1, 4).unwrap().as_bytes(), b"abcd");
    assert_eq!(vm.arg_string(&args, 1, 2).unwrap().as_bytes(), b"ab");
}

#[test]
fn explicit_string() {
    let vm = seg();
    vm.arg_write(&mk(&[CALL, (SEG - 4) as isize]), 1, b"abc\0").unwrap();
    assert_eq!(vm.explicit_arg_string((SEG - 4) as isize).unwrap().unwrap().as_bytes(), b"abc");
    // a negative return (vmMain's int, sign-extended) masks the same way
    assert_eq!(vm.explicit_arg_string(-4).unwrap().unwrap().as_bytes(), b"abc");
    vm.arg_write(&mk(&[CALL, (SEG - 1) as isize]), 1, b"d").unwrap();
    assert_eq!(caught(vm.explicit_arg_string((SEG - 4) as isize)), Some((-1, 0)));
    // NULL: allowed (the client is let in)
    assert_eq!(vm.explicit_arg_string(0).unwrap(), None);
}
