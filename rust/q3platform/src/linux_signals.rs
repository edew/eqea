//! linux_signals.c: InitSig and its handler, which prints and exits.
//!
//! The handler shuts the window down (GLimp_Shutdown) in the client only:
//! `#ifndef DEDICATED` in the C, `Q3_DEDICATED_BUILD == 0` here. q3ded links
//! q3null, whose GLimp_Shutdown is never called.
//!
//! The prints go through the C library's printf (and its stdout buffer), as
//! the C's do: with Sys_Exit's `_exit` in a release build, what is still in
//! that buffer is not written, as in the C.

use std::ffi::c_int;

use crate::engine::{GLimp_Shutdown, Q3_DEDICATED_BUILD};
use crate::unix_main::Sys_Exit;

pub static mut signalcaught: c_int = 0;

pub unsafe extern "C" fn signal_handler(sig: c_int) {
    // bk010104 - replace this... (NOTE TTimo huh?)
    if signalcaught != 0 {
        libc::printf(c"DOUBLE SIGNAL FAULT: Received signal %d, exiting...\n".as_ptr(), sig);
        Sys_Exit(1); // bk010104 - abstraction
    }

    signalcaught = 1;
    libc::printf(c"Received signal %d, exiting...\n".as_ptr(), sig);
    if Q3_DEDICATED_BUILD == 0 {
        GLimp_Shutdown(); // bk010104 - shouldn't this be CL_Shutdown
    }
    Sys_Exit(0); // bk010104 - abstraction NOTE TTimo send a 0 to avoid DOUBLE SIGNAL FAULT
}

#[no_mangle]
pub unsafe extern "C" fn InitSig() {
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
