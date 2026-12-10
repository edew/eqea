//! linux_signals.c: InitSig and its handler.
//!
//! Two kinds of signal, handled differently (upstream-patches/platform/
//! 11-unix-linux_signals.c.patch gives the C reference the same change):
//!
//! - A request to stop (SIGHUP, SIGQUIT, SIGTERM): as id's handler, print,
//!   shut the window down (GLimp_Shutdown, in the client only:
//!   `!q3host::is_dedicated()` here, `#ifndef DEDICATED` in the C) and
//!   exit 0. The
//!   print goes through the C library's printf (and its stdout buffer): with
//!   Sys_Exit's `_exit` in a release build, what is still in that buffer is
//!   not written.
//! - A crash (SIGILL, SIGTRAP, SIGABRT, SIGBUS, SIGFPE, SIGSEGV; a Rust
//!   panic is `abort()` with `panic = "abort"`): id's handler exited 0, so
//!   nothing could tell a crash from a quit. Now it writes the message to
//!   stderr, puts the terminal back, restores the default action and
//!   re-raises, so the process dies of the signal (status 128+sig in a
//!   shell, a core dump where enabled). Only async-signal-safe calls
//!   (write, tcsetattr, signal, raise): no stdio, and no Vulkan/SDL teardown
//!   in a process whose state may be corrupt.

use std::ffi::c_int;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use crate::unix_main::{Sys_ConsoleInputRestore, Sys_Exit};

/// Set by the first signal (an atomic: the handlers set and read it).
pub static signalcaught: AtomicBool = AtomicBool::new(false);

fn is_crash(sig: c_int) -> bool {
    matches!(sig, libc::SIGILL | libc::SIGTRAP | libc::SIGABRT | libc::SIGBUS | libc::SIGFPE | libc::SIGSEGV)
}

/// write(2) of `prefix`, the decimal `sig` and `suffix`, with no allocation
unsafe fn write_signal(fd: c_int, prefix: &[u8], sig: c_int, suffix: &[u8]) {
    let mut buf = [0u8; 96];
    let mut n = 0;
    for &b in prefix {
        buf[n] = b;
        n += 1;
    }
    let mut digits = [0u8; 12];
    let mut d = 0;
    let mut v = sig.unsigned_abs();
    loop {
        digits[d] = b'0' + (v % 10) as u8;
        d += 1;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    if sig < 0 {
        buf[n] = b'-';
        n += 1;
    }
    while d > 0 {
        d -= 1;
        buf[n] = digits[d];
        n += 1;
    }
    for &b in suffix {
        buf[n] = b;
        n += 1;
    }
    libc::write(fd, buf.as_ptr() as *const libc::c_void, n);
}

/// A crash signal: report it and die of it.
unsafe fn crash(sig: c_int) {
    let prefix: &[u8] =
        if signalcaught.swap(true, Relaxed) { b"DOUBLE SIGNAL FAULT: Received signal " } else { b"Received signal " };
    write_signal(2, prefix, sig, b", crashing...\n");
    Sys_ConsoleInputRestore();
    // The signal is blocked while its handler runs: the raised one is
    // delivered, to the default action, when the handler returns (and a
    // hardware fault re-executes the faulting instruction, which faults again).
    libc::signal(sig, libc::SIG_DFL);
    libc::raise(sig);
}

pub unsafe extern "C" fn signal_handler(sig: c_int) {
    if is_crash(sig) {
        crash(sig);
        return;
    }
    // bk010104 - replace this... (NOTE TTimo huh?)
    if signalcaught.load(Relaxed) {
        libc::printf(c"DOUBLE SIGNAL FAULT: Received signal %d, exiting...\n".as_ptr(), sig);
        Sys_Exit(1); // bk010104 - abstraction
    }

    signalcaught.store(true, Relaxed);
    libc::printf(c"Received signal %d, exiting...\n".as_ptr(), sig);
    if !q3host::is_dedicated() {
        q3host::devices().glimp_shutdown(); // bk010104 - shouldn't this be CL_Shutdown
    }
    Sys_Exit(0); // bk010104 - abstraction NOTE TTimo send a 0 to avoid DOUBLE SIGNAL FAULT
}

pub unsafe fn InitSig() {
    let h = signal_handler as unsafe extern "C" fn(c_int) as libc::sighandler_t;
    libc::signal(libc::SIGHUP, h);
    libc::signal(libc::SIGQUIT, h);
    libc::signal(libc::SIGILL, h);
    libc::signal(libc::SIGTRAP, h);
    libc::signal(libc::SIGABRT, h); // SIGIOT
    libc::signal(libc::SIGBUS, h);
    libc::signal(libc::SIGFPE, h);
    libc::signal(libc::SIGSEGV, h);
    libc::signal(libc::SIGTERM, h);
}
