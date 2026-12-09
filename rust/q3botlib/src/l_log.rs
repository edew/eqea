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
use q3shared::VaList;

const MAX_LOGFILENAMESIZE: usize = 1024;

#[repr(C)]
struct LogFile {
    filename: [c_char; MAX_LOGFILENAMESIZE],
    fp: *mut FILE,
    numwrites: c_int,
}

static mut logfile: LogFile = LogFile { filename: [0; MAX_LOGFILENAMESIZE], fp: null_mut(), numwrites: 0 };

#[no_mangle]
pub unsafe extern "C" fn Log_Open(filename: *mut c_char) {
    if LibVarValue(cs!("log"), cs!("0")) == 0.0 {
        return;
    }
    if filename.is_null() || strlen(filename) == 0 {
        bprint!(PRT_MESSAGE, "openlog <filename>\n");
        return;
    }
    if !logfile.fp.is_null() {
        bprint!(PRT_ERROR, "log file %s is already opened\n", logfile.filename.as_ptr());
        return;
    }
    logfile.fp = fopen(filename, c"wb".as_ptr());
    if logfile.fp.is_null() {
        bprint!(PRT_ERROR, "can't open the log file %s\n", filename);
        return;
    }
    strncpy(logfile.filename.as_mut_ptr(), filename, MAX_LOGFILENAMESIZE);
    logfile.filename[MAX_LOGFILENAMESIZE - 1] = 0;
    bprint!(PRT_MESSAGE, "Opened log %s\n", logfile.filename.as_ptr());
}

#[no_mangle]
pub unsafe extern "C" fn Log_Close() {
    if logfile.fp.is_null() {
        return;
    }
    if fclose(logfile.fp) != 0 {
        bprint!(PRT_ERROR, "can't close log file %s\n", logfile.filename.as_ptr());
        return;
    }
    logfile.fp = null_mut();
    bprint!(PRT_MESSAGE, "Closed log %s\n", logfile.filename.as_ptr());
}

#[no_mangle]
pub unsafe extern "C" fn Log_Shutdown() {
    if !logfile.fp.is_null() {
        Log_Close();
    }
}

unsafe extern "C" fn log_write_v(fmt: *mut c_char, ap: VaList) {
    if logfile.fp.is_null() {
        return;
    }
    vfprintf(logfile.fp, fmt, ap);
    fflush(logfile.fp);
}
q3shared::variadic!(Log_Write / 1 => log_write_v);

extern "C" {
    /// The variadic entry point above, for Rust callers.
    #[link_name = "Log_Write"]
    pub fn log_write(fmt: *const c_char, ...);
}
