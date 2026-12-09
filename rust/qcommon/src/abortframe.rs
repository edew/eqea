//! common.c's `abortframe`: `setjmp(abortframe)` in Com_Init and Com_Frame,
//! `longjmp(abortframe, -1)` in Com_Error.
//!
//! A Rust function cannot call `setjmp` (it returns twice), so the frame to
//! return to is a call: `call_with_abortframe(buf, f, arg)` saves the
//! callee-saved registers and the stack pointer, calls `f(arg)` and returns
//! 0; `longjmp_abortframe(buf)` restores them and makes that call return 1.
//! The frames in between (C or Rust) are discarded without running any
//! destructors, exactly as with the C's longjmp, which is why the ports hold
//! no locks or heap values across a call that can reach `Com_Error` (the
//! QVM interpreter's runs keep theirs in a list that the jump clears).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_int, c_void};

/// rbx, rbp, r12, r13, r14, r15, the caller's rsp, the return address
#[repr(C)]
pub struct JmpBuf {
    regs: [u64; 8],
}

impl JmpBuf {
    pub const fn new() -> JmpBuf {
        JmpBuf { regs: [0; 8] }
    }
}

impl Default for JmpBuf {
    fn default() -> Self {
        Self::new()
    }
}

/// Calls `f(arg)`; returns 0 when it returns, 1 when `longjmp_abortframe`
/// is called on `buf` while it runs.
///
/// # Safety
/// `buf` must stay valid while `f` runs, and nothing between this call and
/// the longjmp may need its destructors run.
#[unsafe(naked)]
pub unsafe extern "C" fn call_with_abortframe(
    buf: *mut JmpBuf,
    f: unsafe extern "C" fn(*mut c_void),
    arg: *mut c_void,
) -> c_int {
    core::arch::naked_asm!(
        "mov [rdi], rbx",
        "mov [rdi + 8], rbp",
        "mov [rdi + 16], r12",
        "mov [rdi + 24], r13",
        "mov [rdi + 32], r14",
        "mov [rdi + 40], r15",
        // the caller's stack pointer once this call has returned
        "lea rax, [rsp + 8]",
        "mov [rdi + 48], rax",
        "mov rax, [rsp]",
        "mov [rdi + 56], rax",
        // rsp is 8 mod 16 here; align it for the call
        "sub rsp, 8",
        "mov rax, rsi",
        "mov rdi, rdx",
        "call rax",
        "add rsp, 8",
        "xor eax, eax",
        "ret",
    )
}

/// Returns from the `call_with_abortframe` that filled `buf`, with 1.
/// What the QVM interpreter runs it skips held is dropped first.
///
/// # Safety
/// That call must still be running.
pub unsafe fn longjmp_abortframe(buf: *const JmpBuf) -> ! {
    // the stack pointer the jump restores: every frame below it goes
    crate::vm_interpreted::forget_runs_below((*buf).regs[6] as usize);
    jump(buf)
}

#[unsafe(naked)]
unsafe extern "C" fn jump(buf: *const JmpBuf) -> ! {
    core::arch::naked_asm!(
        "mov rbx, [rdi]",
        "mov rbp, [rdi + 8]",
        "mov r12, [rdi + 16]",
        "mov r13, [rdi + 24]",
        "mov r14, [rdi + 32]",
        "mov r15, [rdi + 40]",
        "mov rsp, [rdi + 48]",
        "mov eax, 1",
        "jmp qword ptr [rdi + 56]",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::addr_of_mut;

    static mut BUF: JmpBuf = JmpBuf::new();
    static mut DEPTH: c_int = 0;

    unsafe extern "C" fn deep(arg: *mut c_void) {
        let n = arg as usize;
        DEPTH += 1;
        if n == 0 {
            longjmp_abortframe(addr_of_mut!(BUF));
        }
        // some stack and callee-saved register use on the way down
        let mut v = [n as u64; 16];
        std::hint::black_box(&mut v);
        deep((n - 1) as *mut c_void);
        unreachable!();
    }

    unsafe extern "C" fn normal(arg: *mut c_void) {
        *(arg as *mut c_int) = 7;
    }

    #[test]
    fn returns_once_each_way() {
        unsafe {
            let mut x = 0;
            let keep = std::hint::black_box(0x1234_5678u64);
            assert_eq!(call_with_abortframe(addr_of_mut!(BUF), normal, &mut x as *mut c_int as *mut c_void), 0);
            assert_eq!(x, 7);
            for _ in 0..3 {
                DEPTH = 0;
                assert_eq!(call_with_abortframe(addr_of_mut!(BUF), deep, 20 as *mut c_void), 1);
                assert_eq!({ DEPTH }, 21);
            }
            assert_eq!(std::hint::black_box(keep), 0x1234_5678);
        }
    }
}
