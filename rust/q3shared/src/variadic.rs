//! C variadic functions defined in Rust.
//!
//! Stable Rust can call a C variadic function but cannot define one, and the
//! engine's C (and, later, the game modules' syscall ABI) calls Rust
//! functions such as `Com_Printf(fmt, ...)`. `variadic!` defines one as a
//! small naked x86-64 System V entry point: it spills the argument
//! registers into a register save area, builds a `va_list` over them and
//! the caller's stack arguments exactly as `va_start` would, and calls a
//! Rust function with the named arguments followed by that `va_list`. The
//! Rust side hands the `va_list` to libc (`vsnprintf`) or reads it with
//! [`VaListRaw::arg_i64`] and friends.
//!
//! The entry point is a plain call frame: whatever the Rust function
//! returns (rax/xmm0) goes back to the caller unchanged.

use std::ffi::c_void;

/// The System V x86-64 `va_list` (`__va_list_tag`). A C `va_list`
/// parameter is a pointer to one of these.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VaListRaw {
    pub gp_offset: u32,
    pub fp_offset: u32,
    pub overflow_arg_area: *mut c_void,
    pub reg_save_area: *mut c_void,
}

/// What a C function declared with a `va_list` parameter receives.
pub type VaList = *mut VaListRaw;

impl VaListRaw {
    /// `va_arg(ap, long)` (and any integer or pointer type: they are passed
    /// widened to 64 bits in a general register or an 8-byte stack slot).
    ///
    /// # Safety
    /// The caller must have passed another integer-class argument.
    pub unsafe fn arg_i64(&mut self) -> i64 {
        if self.gp_offset < 48 {
            let v = *((self.reg_save_area as *const u8).add(self.gp_offset as usize) as *const i64);
            self.gp_offset += 8;
            v
        } else {
            let v = *(self.overflow_arg_area as *const i64);
            self.overflow_arg_area = (self.overflow_arg_area as *mut u8).add(8) as *mut c_void;
            v
        }
    }

    /// `va_arg(ap, double)`: floats are promoted to double by the caller.
    ///
    /// # Safety
    /// The caller must have passed another floating-point argument.
    pub unsafe fn arg_f64(&mut self) -> f64 {
        if self.fp_offset < 176 {
            let v = *((self.reg_save_area as *const u8).add(self.fp_offset as usize) as *const f64);
            self.fp_offset += 16;
            v
        } else {
            let v = *(self.overflow_arg_area as *const f64);
            self.overflow_arg_area = (self.overflow_arg_area as *mut u8).add(8) as *mut c_void;
            v
        }
    }
}

/// Defines `#[no_mangle] extern "C" fn NAME(a0, .., aN-1, ...)` that calls
/// `TARGET(a0, .., aN-1, ap: VaList)`. The N named arguments must all be
/// integers or pointers (general-register class), N from 0 to 5.
///
/// ```ignore
/// variadic!(Com_Printf / 1 => com_printf_v);
/// extern "C" fn com_printf_v(fmt: *const c_char, ap: VaList) { .. }
/// ```
///
/// The `const` form defines the same entry point without a C symbol, as a
/// constant of its C function pointer type, for Rust callers only (a game
/// module's G_Printf, which every module linked into one executable has):
///
/// ```ignore
/// variadic!(pub const G_Printf / 1 => g_printf: unsafe extern "C" fn(*const c_char, ...));
/// ```
#[macro_export]
macro_rules! variadic {
    ($vis:vis const $name:ident / $n:tt => $target:path : $ty:ty) => {
        $vis const $name: $ty = {
            $crate::variadic!(@local $name / $n => $target);
            // SAFETY: the entry point takes the C arguments $ty names
            unsafe { ::core::mem::transmute::<unsafe extern "C" fn(), $ty>($name) }
        };
    };
    (@local $name:ident / 0 => $target:path) => { $crate::variadic!(@emit [] $name, "0", "rdi", $target); };
    (@local $name:ident / 1 => $target:path) => { $crate::variadic!(@emit [] $name, "8", "rsi", $target); };
    (@local $name:ident / 2 => $target:path) => { $crate::variadic!(@emit [] $name, "16", "rdx", $target); };
    (@local $name:ident / 3 => $target:path) => { $crate::variadic!(@emit [] $name, "24", "rcx", $target); };
    (@local $name:ident / 4 => $target:path) => { $crate::variadic!(@emit [] $name, "32", "r8", $target); };
    (@local $name:ident / 5 => $target:path) => { $crate::variadic!(@emit [] $name, "40", "r9", $target); };
    ($name:ident / 0 => $target:path) => { $crate::variadic!(@emit [#[no_mangle]] $name, "0", "rdi", $target); };
    ($name:ident / 1 => $target:path) => { $crate::variadic!(@emit [#[no_mangle]] $name, "8", "rsi", $target); };
    ($name:ident / 2 => $target:path) => { $crate::variadic!(@emit [#[no_mangle]] $name, "16", "rdx", $target); };
    ($name:ident / 3 => $target:path) => { $crate::variadic!(@emit [#[no_mangle]] $name, "24", "rcx", $target); };
    ($name:ident / 4 => $target:path) => { $crate::variadic!(@emit [#[no_mangle]] $name, "32", "r8", $target); };
    ($name:ident / 5 => $target:path) => { $crate::variadic!(@emit [#[no_mangle]] $name, "40", "r9", $target); };
    // N named general-register arguments plus one struct passed in memory
    // (on the stack, e.g. netadr_t by value), whose size rounded up to 8 is
    // MEM: TARGET gets the named arguments, a pointer to the struct, then
    // the va_list.
    ($name:ident / 2 + mem 24 => $target:path) => {
        $crate::variadic!(@emit_mem $name, "16", "rdx", "rcx", "40", $target);
    };
    (@emit_mem $name:ident, $gp:literal, $memreg:literal, $apreg:literal, $ovf:literal, $target:path) => {
        #[no_mangle]
        #[unsafe(naked)]
        pub unsafe extern "C" fn $name() {
            ::core::arch::naked_asm!(
                "push rbp",
                "mov rbp, rsp",
                "sub rsp, 208",
                "mov [rsp], rdi",
                "mov [rsp + 8], rsi",
                "mov [rsp + 16], rdx",
                "mov [rsp + 24], rcx",
                "mov [rsp + 32], r8",
                "mov [rsp + 40], r9",
                "test al, al",
                "je 2f",
                "movaps [rsp + 48], xmm0",
                "movaps [rsp + 64], xmm1",
                "movaps [rsp + 80], xmm2",
                "movaps [rsp + 96], xmm3",
                "movaps [rsp + 112], xmm4",
                "movaps [rsp + 128], xmm5",
                "movaps [rsp + 144], xmm6",
                "movaps [rsp + 160], xmm7",
                "2:",
                "lea r10, [rsp + 176]",
                concat!("mov dword ptr [r10], ", $gp),
                "mov dword ptr [r10 + 4], 48",
                concat!("lea rax, [rbp + ", $ovf, "]"),
                "mov [r10 + 8], rax",
                "mov [r10 + 16], rsp",
                concat!("lea ", $memreg, ", [rbp + 16]"),
                concat!("mov ", $apreg, ", r10"),
                "call {t}",
                "leave",
                "ret",
                t = sym $target,
            )
        }
    };
    (@emit [$($attr:tt)*] $name:ident, $gp:literal, $reg:literal, $target:path) => {
        $($attr)*
        #[unsafe(naked)]
        pub unsafe extern "C" fn $name() {
            // Frame: [rsp, rsp+48) general registers, [rsp+48, rsp+176)
            // xmm0-7 (the register save area va_start describes), then the
            // 24-byte va_list. 208 keeps rsp 16-byte aligned for movaps and
            // for the call.
            ::core::arch::naked_asm!(
                "push rbp",
                "mov rbp, rsp",
                "sub rsp, 208",
                "mov [rsp], rdi",
                "mov [rsp + 8], rsi",
                "mov [rsp + 16], rdx",
                "mov [rsp + 24], rcx",
                "mov [rsp + 32], r8",
                "mov [rsp + 40], r9",
                // al holds an upper bound on the vector registers used
                "test al, al",
                "je 2f",
                "movaps [rsp + 48], xmm0",
                "movaps [rsp + 64], xmm1",
                "movaps [rsp + 80], xmm2",
                "movaps [rsp + 96], xmm3",
                "movaps [rsp + 112], xmm4",
                "movaps [rsp + 128], xmm5",
                "movaps [rsp + 144], xmm6",
                "movaps [rsp + 160], xmm7",
                "2:",
                "lea r10, [rsp + 176]",
                concat!("mov dword ptr [r10], ", $gp),
                "mov dword ptr [r10 + 4], 48",
                "lea rax, [rbp + 16]",
                "mov [r10 + 8], rax",
                "mov [r10 + 16], rsp",
                concat!("mov ", $reg, ", r10"),
                "call {t}",
                "leave",
                "ret",
                t = sym $target,
            )
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::{c_char, c_int, CStr};

    mod def {
        use super::*;
        variadic!(pub const LOCAL_V1 / 1 => fmt1: unsafe extern "C" fn(*const c_char, ...) -> c_int);
        variadic!(q3shared_test_v1 / 1 => fmt1);
        variadic!(q3shared_test_v3 / 3 => fmt3);
        variadic!(q3shared_test_sum / 1 => sum);
        variadic!(q3shared_test_mem / 2 + mem 24 => mem);
    }

    pub(super) static mut OUT: [c_char; 512] = [0; 512];

    pub(super) unsafe extern "C" fn fmt1(fmt: *const c_char, ap: VaList) -> c_int {
        crate::libc::vsnprintf(std::ptr::addr_of_mut!(OUT) as *mut c_char, 512, fmt, ap)
    }

    pub(super) unsafe extern "C" fn fmt3(dest: *mut c_char, size: c_int, fmt: *const c_char, ap: VaList) -> c_int {
        crate::libc::vsnprintf(dest, size as usize, fmt, ap)
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Big {
        pub a: u32,
        pub b: [u8; 14],
        pub c: u16,
    }

    pub(super) unsafe extern "C" fn mem(x: c_int, fmt: *const c_char, big: *const Big, ap: VaList) -> c_int {
        let big = *big;
        let n = crate::libc::vsnprintf(std::ptr::addr_of_mut!(OUT) as *mut c_char, 512, fmt, ap);
        x + big.a as c_int + big.b[13] as c_int + big.c as c_int + 1000 * n
    }

    /// n pairs of (int, double)
    pub(super) unsafe extern "C" fn sum(n: c_int, ap: VaList) -> f64 {
        let ap = &mut *ap;
        let mut s = 0.0;
        for _ in 0..n {
            s += ap.arg_i64() as c_int as f64;
            s += ap.arg_f64();
        }
        s
    }

    mod ext {
        use std::ffi::{c_char, c_int};
        extern "C" {
            pub fn q3shared_test_v1(fmt: *const c_char, ...) -> c_int;
            pub fn q3shared_test_v3(dest: *mut c_char, size: c_int, fmt: *const c_char, ...) -> c_int;
            pub fn q3shared_test_sum(n: c_int, ...) -> f64;
            pub fn q3shared_test_mem(x: c_int, big: super::Big, fmt: *const c_char, ...) -> c_int;
        }
    }
    use ext::*;

    #[test]
    fn formats_registers_and_stack() {
        unsafe {
            // 1 named + 9 integer (5 in registers, 4 on the stack) + 10
            // doubles (8 in registers, 2 on the stack)
            let n = q3shared_test_v1(
                c"%d %d %d %d %d %d %d %d %d|%g %g %g %g %g %g %g %g %g %g|%s".as_ptr(),
                1, 2, 3, 4, 5, 6, 7, 8, 9,
                0.5f64, 1.5f64, 2.5f64, 3.5f64, 4.5f64, 5.5f64, 6.5f64, 7.5f64, 8.5f64, 9.5f64,
                c"end".as_ptr(),
            );
            let s = CStr::from_ptr(std::ptr::addr_of!(OUT) as *const c_char).to_str().unwrap();
            assert_eq!(s, "1 2 3 4 5 6 7 8 9|0.5 1.5 2.5 3.5 4.5 5.5 6.5 7.5 8.5 9.5|end");
            assert_eq!(n as usize, s.len());

            let mut buf = [0 as c_char; 8];
            let n = q3shared_test_v3(buf.as_mut_ptr(), 8, c"%s-%i".as_ptr(), c"abcdef".as_ptr(), 42);
            assert_eq!(n, 9);
            assert_eq!(CStr::from_ptr(buf.as_ptr()).to_str().unwrap(), "abcdef-");

            let s = q3shared_test_sum(7, 1, 0.25f64, 2, 0.25f64, 3, 0.25f64, 4, 0.25f64, 5, 0.25f64, 6, 0.25f64, 7, 0.25f64);
            assert_eq!(s, 28.0 + 7.0 * 0.25);
            let big = Big { a: 5, b: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13], c: 7 };
            let r = q3shared_test_mem(1, big, c"%d %s %d %d %d %d %g".as_ptr(), 10, c"x".as_ptr(), 11, 12, 13, 14, 1.5f64);
            let s = CStr::from_ptr(std::ptr::addr_of!(OUT) as *const c_char).to_str().unwrap();
            assert_eq!(s, "10 x 11 12 13 14 1.5");
            assert_eq!(r, 1 + 5 + 13 + 7 + 1000 * s.len() as c_int);
            // no vector arguments at all (al = 0)
            let n = q3shared_test_v1(c"%s".as_ptr(), c"x".as_ptr());
            assert_eq!(n, 1);
            // the const form: the same entry point, no C symbol
            let n = def::LOCAL_V1(c"%d %s %g|%d %d %d %d %d %d".as_ptr(), 7, c"y".as_ptr(), 2.5f64, 1, 2, 3, 4, 5, 6);
            let s = CStr::from_ptr(std::ptr::addr_of!(OUT) as *const c_char).to_str().unwrap();
            assert_eq!(s, "7 y 2.5|1 2 3 4 5 6");
            assert_eq!(n as usize, s.len());
        }
    }
}
