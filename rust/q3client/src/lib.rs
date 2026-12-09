//! The quake3 client's Rust code in one static library. Its dependencies'
//! `#[no_mangle]` functions are what the C links against.
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(non_upper_case_globals)]
use std::ffi::{c_char, c_int};

pub use q3shared;
pub use q3vk;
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

/// What qcommon calls upward in quake3: the client and the server
static HOST: qcommon::host::Host = qcommon::host::Host {
    platform: &qcommon::host::LINKED,
    client: &q3cl::host::CLIENT,
    server: &q3sv::host::SERVER,
    devices: &qcommon::host::LINKED,
    renderer: None,
};
pub use q3sdl;
pub use q3botlib;
pub use q3cl;
pub use q3sv;
pub use q3renderer;

/// common.c's `#ifdef DEDICATED`, decided at run time: this is the client.
#[no_mangle]
pub static Q3_DEDICATED_BUILD: c_int = 0;

/// The CD key (common.c): 32 spaces on the client.
#[no_mangle]
pub static mut cl_cdkey: [c_char; 34] = {
    let mut k = [b' ' as c_char; 34];
    k[32] = 0;
    k[33] = 0;
    k
};
