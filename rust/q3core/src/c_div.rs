//! C `int` division as x86-64 does it, for the ui modules:
//! one copy, used by q3ui and q3ui-mp (an audited primitive: it raises SIGFPE).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::c_int;

extern "C-unwind" {
    fn raise(sig: c_int) -> c_int;
}

/// `a / b` for C ints: a zero divisor, or INT_MIN / -1, faults (SIGFPE) as
/// x86-64's idiv does in the C module, where Rust would panic.
#[inline]
pub fn c_div(a: c_int, b: c_int) -> c_int {
    if b == 0 || (a == c_int::MIN && b == -1) {
        unsafe {
            raise(8 /* SIGFPE */)
        };
    }
    a.wrapping_div(b)
}

/// `a % b` for C ints, faulting as `c_div` does.
#[inline]
pub fn c_rem(a: c_int, b: c_int) -> c_int {
    if b == 0 || (a == c_int::MIN && b == -1) {
        unsafe {
            raise(8 /* SIGFPE */)
        };
    }
    a.wrapping_rem(b)
}
