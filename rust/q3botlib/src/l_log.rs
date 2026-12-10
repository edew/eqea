//! l_log.c: the botlib's log file (libvar "log"), written with stdio.
//!
//! Found in the C: `Log_Open` copies the name with `strncpy` into a
//! 1024-byte buffer, which a longer name leaves unterminated for the
//! "Opened log %s" message. The port cuts the name at 1023 bytes.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int};

use crate::l_libvar::LibVarValue;
use crate::shared::*;

const MAX_LOGFILENAMESIZE: usize = 1024;

#[repr(C)]
struct LogFile {
    filename: [c_char; MAX_LOGFILENAMESIZE],
    fp: *mut FILE,
    numwrites: c_int,
}

/// l_log.c's globals: the subsystem's state, taken from
/// [`LOG`] by its entry points and passed down as the last parameter.
pub struct LogState {
    logfile: LogFile,
}

impl LogState {
    pub const fn new() -> Self {
        LogState {
            logfile: LogFile { filename: [0; MAX_LOGFILENAMESIZE], fp: null_mut(), numwrites: 0 },
        }
    }
}

pub static LOG: q3shared::global::Global<LogState> = q3shared::global::Global::new(LogState::new());


pub(crate) unsafe fn log_open(filename: *mut c_char, log: &mut LogState) {
    if LibVarValue(cs!("log"), cs!("0")) == 0.0 {
        return;
    }
    if filename.is_null() || strlen(filename) == 0 {
        bprint!(PRT_MESSAGE, "openlog <filename>\n");
        return;
    }
    if !log.logfile.fp.is_null() {
        bprint!(PRT_ERROR, "log file %s is already opened\n", log.logfile.filename.as_ptr());
        return;
    }
    log.logfile.fp = fopen(filename, c"wb".as_ptr());
    if log.logfile.fp.is_null() {
        bprint!(PRT_ERROR, "can't open the log file %s\n", filename);
        return;
    }
    strncpy(log.logfile.filename.as_mut_ptr(), filename, MAX_LOGFILENAMESIZE);
    log.logfile.filename[MAX_LOGFILENAMESIZE - 1] = 0;
    bprint!(PRT_MESSAGE, "Opened log %s\n", log.logfile.filename.as_ptr());
}

/// `log_open` with the state from the Global: an entry to the subsystem
pub unsafe fn Log_Open(filename: *mut c_char) {
    log_open(filename, unsafe { crate::l_log::LOG.get() })
}

pub(crate) unsafe fn log_close(log: &mut LogState) {
    if log.logfile.fp.is_null() {
        return;
    }
    if fclose(log.logfile.fp) != 0 {
        bprint!(PRT_ERROR, "can't close log file %s\n", log.logfile.filename.as_ptr());
        return;
    }
    log.logfile.fp = null_mut();
    bprint!(PRT_MESSAGE, "Closed log %s\n", log.logfile.filename.as_ptr());
}

/// `log_close` with the state from the Global: an entry to the subsystem
pub unsafe fn Log_Close() {
    log_close(unsafe { crate::l_log::LOG.get() })
}

pub(crate) unsafe fn log_shutdown(log: &mut LogState) {
    if !log.logfile.fp.is_null() {
        log_close(log);
    }
}

/// `log_shutdown` with the state from the Global: an entry to the subsystem
pub unsafe fn Log_Shutdown() {
    log_shutdown(unsafe { crate::l_log::LOG.get() })
}

/// The open log file or null, for `Log_Write!`.
#[doc(hidden)]
pub(crate) unsafe fn log_fp_in(log: &mut LogState) -> *mut FILE {
    log.logfile.fp
}

/// `log_fp_in` with the state from the Global: an entry to the subsystem
pub unsafe fn log_fp() -> *mut FILE {
    log_fp_in(unsafe { crate::l_log::LOG.get() })
}
