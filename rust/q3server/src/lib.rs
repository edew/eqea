//! q3ded, the dedicated server: [`run`], which installs the host for
//! qcommon (q3host's traits): the Unix platform layer, q3sv's
//! server, and the null client and devices ([`null`], code/null), whose client
//! makes this the dedicated server (`DEDICATED` in the C); and the game
//! modules it links (q3game, q3game-mp).
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![forbid(unsafe_code)]
#![deny(unused_must_use)]

pub mod null;

use q3host::Host;

/// Runs the game with the process's arguments: installs this executable's
/// host and modules, then unix_main.c's main() (q3platform's sys_main).
pub fn run() -> ! {
    q3host::install(&HOST);
    q3host::install_modules(&MODULES);
    // the engine's state is this value's, lent to the thread for the run
    q3core::engine::Engine::new().run(|| q3platform::unix_main::sys_main())
}

/// The game modules VM_Create runs for `vm_game 0`: linked in, where id
/// dlopened baseq3/ and missionpack/qagamex86_64.so
static MODULES: [q3host::NativeModule; 2] = [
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
