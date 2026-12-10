//! What the platform comparison tests share: a lock (both sides are global
//! state, and so is the shim's output), string helpers, and child
//! processes for what exits, reads stdin or installs signal handlers.
#![allow(dead_code)]

use std::ffi::{c_char, CStr, CString};
use std::process::Command;
use std::sync::{Mutex, MutexGuard};

pub use q3ref_platform as cref;

static LOCK: Mutex<()> = Mutex::new(());

/// Takes the lock and clears the output.
pub fn lock() -> MutexGuard<'static, ()> {
    let g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    cref::take_output();
    g
}

/// Everything printed or logged since the last call.
pub fn out() -> String {
    cref::take_output()
}

pub fn cs(s: &str) -> CString {
    CString::new(s).unwrap()
}

pub unsafe fn cstr(p: *const c_char) -> String {
    if p.is_null() {
        return "(NULL)".into();
    }
    String::from_utf8_lossy(CStr::from_ptr(p).to_bytes()).into_owned()
}

/// The bytes of a C string, without the NUL
pub unsafe fn cbytes(p: *const c_char) -> Vec<u8> {
    if p.is_null() {
        return b"(NULL)".to_vec();
    }
    CStr::from_ptr(p).to_bytes().to_vec()
}

/// What a child process did.
#[derive(Debug, PartialEq, Eq)]
pub struct Child {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub status: Option<i32>,
    pub signal: Option<i32>,
}

impl Child {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }
}

/// The marker a child writes to fd 1 before the scenario runs: what the
/// test harness printed before it is dropped.
pub const MARK: &[u8] = b"<<<child>>>\n";

/// Runs this test binary again, only its `child_entry` test, with
/// Q3PLT_CHILD set to `scenario` and Q3PLT_SIDE to `side` ("c" or "rust").
pub fn child(scenario: &str, side: &str, env: &[(&str, &str)]) -> Child {
    let exe = std::env::current_exe().unwrap();
    let mut cmd = Command::new(exe);
    cmd.args(["--exact", "child_entry", "--nocapture", "--test-threads=1"])
        .env("Q3PLT_CHILD", scenario)
        .env("Q3PLT_SIDE", side)
        .env("RUST_BACKTRACE", "0");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let o = cmd.output().unwrap();
    use std::os::unix::process::ExitStatusExt;
    let stdout = match o.stdout.windows(MARK.len()).position(|w| w == MARK) {
        Some(i) => o.stdout[i + MARK.len()..].to_vec(),
        None => o.stdout.clone(),
    };
    let stderr = match o.stderr.windows(MARK.len()).position(|w| w == MARK) {
        Some(i) => o.stderr[i + MARK.len()..].to_vec(),
        None => o.stderr.clone(),
    };
    Child { stdout, stderr, status: o.status.code(), signal: o.status.signal() }
}

/// In a child: write the marker to fd 1 and fd 2. The child is made not
/// dumpable first: the crash scenarios then die of their signal without a
/// core dump, so the system's crash reporter (apport, systemd-coredump),
/// which took about a second per crash, never runs.
pub fn child_start() {
    unsafe {
        libc::prctl(libc::PR_SET_DUMPABLE, 0);
        libc::write(1, MARK.as_ptr() as *const _, MARK.len());
        libc::write(2, MARK.as_ptr() as *const _, MARK.len());
    }
}

/// In a child: write the shim's output to fd 1 and exit 0.
pub fn child_end() -> ! {
    unsafe {
        cref::plt_flush_output();
        libc::_exit(0);
    }
}

pub fn side_is_c() -> bool {
    std::env::var("Q3PLT_SIDE").map(|s| s == "c").unwrap_or(false)
}

/// A fresh scratch directory under the target directory.
pub fn scratch(name: &str) -> std::path::PathBuf {
    let base = std::env::current_exe().unwrap().parent().unwrap().join("q3platform-scratch");
    let d = base.join(format!("{name}-{}", std::process::id()));
    if d.exists() {
        std::fs::remove_dir_all(&d).unwrap();
    }
    std::fs::create_dir_all(&d).unwrap();
    d
}
