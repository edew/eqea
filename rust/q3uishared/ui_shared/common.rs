// Helpers the parts share (not in the C).

unsafe extern "C" {
    #[link_name = "raise"]
    fn ui_shared_raise(sig: c_int) -> c_int;
}

/// C `int` division: raises SIGFPE where x86 idiv would trap (a zero
/// divisor, INT_MIN / -1), so the port never panics where the C traps.
#[inline]
fn c_div(a: c_int, b: c_int) -> c_int {
    if b == 0 || (a == c_int::MIN && b == -1) {
        unsafe { ui_shared_raise(8 /* SIGFPE */) };
    }
    a.wrapping_div(b)
}

/// C `int` remainder, faulting as `c_div` does.
#[inline]
fn c_rem(a: c_int, b: c_int) -> c_int {
    if b == 0 || (a == c_int::MIN && b == -1) {
        unsafe { ui_shared_raise(8 /* SIGFPE */) };
    }
    a.wrapping_rem(b)
}
