//! q3ded's Rust code in one static library: main(), and the host it
//! installs for qcommon (q3host's traits): the Unix platform layer, q3sv's
//! server, and q3null's client and devices (code/null), whose client
//! makes this the dedicated server (`DEDICATED` in the C); and the game
//! modules it links (q3game, q3game-mp).
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use std::ffi::{c_char, c_int};

use qcommon::host::Host;

/// unix_main.c's main() (q3platform's sys_main): the executable's entry
/// point (the bin is `#![no_main]`). Here
/// rather than in q3platform, so that a test binary that links q3platform
/// (and gets a main from the test harness) never has two.
#[no_mangle]
pub unsafe extern "C" fn main(argc: c_int, argv: *mut *mut c_char) -> c_int {
    qcommon::host::install(&HOST);
    qcommon::host::install_modules(&MODULES);
    q3platform::unix_main::sys_main(argc, argv)
}

/// The game modules VM_Create runs for `vm_game 0`: linked in, where id
/// dlopened baseq3/ and missionpack/qagamex86_64.so
static MODULES: [q3platform::modules::NativeModule; 2] = [
    q3platform::native_module!("qagame", "baseq3", q3game),
    q3platform::native_module!("qagame", "missionpack", q3game_mp),
];

/// What qcommon and the server call upward in q3ded
static HOST: Host = Host {
    platform: &q3platform::host::PLATFORM,
    client: &q3null::NULL_CLIENT,
    server: &q3sv::host::SERVER,
    devices: &q3null::NULL_DEVICES,
    renderer: None,
};
