//! q3ded's Rust code in one static library. Its dependencies'
//! `#[no_mangle]` functions are what the C links against.
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(non_upper_case_globals, non_snake_case)]
use std::ffi::{c_char, c_int};

pub use q3shared;
pub use qcommon;
pub use q3platform;

/// unix_main.c's main() (q3platform's sys_main): the executable's entry
/// point (the bin is `#![no_main]`). Here
/// rather than in q3platform, so that a test binary that links q3platform
/// (and gets a main from the test harness) never has two.
#[no_mangle]
pub unsafe extern "C" fn main(argc: c_int, argv: *mut *mut c_char) -> c_int {
    qcommon::host::install(&HOST);
    q3platform::unix_main::sys_main(argc, argv)
}

/// What qcommon calls upward in q3ded: the server, and null_client.c
static HOST: qcommon::host::Host = qcommon::host::Host {
    platform: &qcommon::host::LINKED,
    client: &qcommon::host::LINKED,
    server: &q3sv::host::SERVER,
    devices: &qcommon::host::LINKED,
    renderer: None,
};
pub use q3null;
pub use q3botlib;
pub use q3sv;

/// common.c's `#ifdef DEDICATED`, decided at run time: this is q3ded.
#[no_mangle]
pub static Q3_DEDICATED_BUILD: c_int = 1;

/// The CD key (common.c): "123456789" in the dedicated server.
#[no_mangle]
pub static mut cl_cdkey: [c_char; 34] = {
    let mut k = [0 as c_char; 34];
    let s = b"123456789";
    let mut i = 0;
    while i < s.len() {
        k[i] = s[i] as c_char;
        i += 1;
    }
    k
};

// Client functions common.c calls only when Q3_DEDICATED_BUILD is 0, which
// null_client.c does not provide.
#[no_mangle]
pub extern "C" fn CL_ShutdownCGame() {}
#[no_mangle]
pub extern "C" fn CL_ShutdownUI() {}
#[no_mangle]
pub extern "C" fn CIN_CloseAllVideos() {}
#[no_mangle]
pub extern "C" fn UI_usesUniqueCDKey() -> c_int {
    0
}
