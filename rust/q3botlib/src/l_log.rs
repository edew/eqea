//! l_log.c: the botlib's log file (libvar "log"), written with stdio.
//!
//! Found in the C: `Log_Open` copies the name with `strncpy` into a
//! 1024-byte buffer, which a longer name leaves unterminated for the
//! "Opened log %s" message. The port cuts the name at 1023 bytes.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, CStr};
use std::fs::File;
use std::io::Write;

use crate::l_libvar::LibVarValue;
use crate::shared::*;

const MAX_LOGFILENAMESIZE: usize = 1024;

struct LogFile {
    filename: [c_char; MAX_LOGFILENAMESIZE],
    fp: Option<File>,
    numwrites: i32,
}

impl Clone for LogFile {
    /// A copy of the engine has no log file open: it has no effects of its own
    fn clone(&self) -> LogFile {
        LogFile { filename: self.filename, fp: None, numwrites: self.numwrites }
    }
}

// l_log.c's `logfile`: a leaf (it calls nothing back into the botlib while
// locked), so a safe static that `Log_Write!` reaches from anywhere.
q3shared::global!(static LOG: LogFile = LogFile { filename: [0; MAX_LOGFILENAMESIZE], fp: None, numwrites: 0 };);

fn log() -> q3shared::global::Entered<'static, LogFile> {
    LOG.enter()
}

pub fn Log_Open(filename: &CStr) {
    if LibVarValue(c"log", c"0") == 0.0 {
        return;
    }
    if filename.is_empty() {
        bprint!(PRT_MESSAGE, c"openlog <filename>\n");
        return;
    }
    let mut log = log();
    if log.fp.is_some() {
        bprint!(PRT_ERROR, c"log file %s is already opened\n", log.filename);
        return;
    }
    let path = std::ffi::OsStr::new(std::str::from_utf8(filename.to_bytes()).unwrap_or(""));
    log.fp = File::create(path).ok();
    if log.fp.is_none() {
        bprint!(PRT_ERROR, c"can't open the log file %s\n", filename);
        return;
    }
    let n = filename.to_bytes().len().min(MAX_LOGFILENAMESIZE - 1);
    log.filename = [0; MAX_LOGFILENAMESIZE];
    log.filename[..n].copy_from_slice(&chars(filename)[..n]);
    bprint!(PRT_MESSAGE, c"Opened log %s\n", log.filename);
}

fn log_close(log: &mut LogFile) {
    let Some(mut fp) = log.fp.take() else { return };
    if fp.flush().is_err() {
        bprint!(PRT_ERROR, c"can't close log file %s\n", log.filename);
        return;
    }
    drop(fp);
    bprint!(PRT_MESSAGE, c"Closed log %s\n", log.filename);
}

pub fn Log_Shutdown() {
    let mut log = log();
    if log.fp.is_some() {
        log_close(&mut log);
    }
}

/// `Log_Write`'s output (see the macro): the text to the open log, flushed
#[doc(hidden)]
pub fn log_write(text: &[u8]) {
    let mut log = log();
    if let Some(fp) = log.fp.as_mut() {
        let _ = fp.write_all(text);
        let _ = fp.flush();
        log.numwrites += 1;
    }
}
