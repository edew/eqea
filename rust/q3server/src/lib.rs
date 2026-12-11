//! q3ded, the dedicated server: [`run`], which installs the host for
//! qcommon (q3host's traits): the Unix platform layer, q3sv's
//! server, and the null client and devices ([`null`], code/null), whose client
//! makes this the dedicated server (`DEDICATED` in the C); and the game
//! modules it links (q3game, q3game-mp).
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![deny(unused_must_use)]

use std::ffi::{c_char, c_int};

pub mod null;

use qcommon::host::Host;

/// Runs the game with the process's arguments: installs this executable's
/// host and modules, then unix_main.c's main() (q3platform's sys_main).
pub fn run() -> i32 {
    // sys_main keeps argv for the life of the process
    let args: Vec<_> = std::env::args_os()
        .map(|a| std::ffi::CString::new(std::os::unix::ffi::OsStringExt::into_vec(a)).unwrap().into_raw())
        .chain(std::iter::once(std::ptr::null_mut()))
        .collect();
    let argc = (args.len() - 1) as c_int;
    let argv: &mut [*mut c_char] = args.leak();
    qcommon::host::install(&HOST);
    qcommon::host::install_modules(&MODULES);
    unsafe { q3platform::unix_main::sys_main(argc, argv.as_mut_ptr()) }
}

/// The game modules VM_Create runs for `vm_game 0`: linked in, where id
/// dlopened baseq3/ and missionpack/qagamex86_64.so
static MODULES: [q3platform::modules::NativeModule; 2] = [
    q3platform::native_module!("qagame", "baseq3", q3game),
    q3platform::native_module!("qagame", "missionpack", q3game_mp),
];

/// What qcommon and the server call upward in q3ded
static HOST: Host = Host {
    engine: &qcommon::host::ENGINE,
    platform: &q3platform::host::PLATFORM,
    client: &null::NULL_CLIENT,
    server: &q3sv::host::SERVER,
    devices: &null::NULL_DEVICES,
    renderer: None,
};
