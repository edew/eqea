//! The q3ded executable, the dedicated server: installs q3platform's Unix
//! platform for qcommon (no devices: no client, `dedicated`, `DEDICATED` in
//! the C) and the game modules it links (q3game, q3game-mp), then runs
//! unix_main.c's main() (q3platform's sys_main).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![forbid(unsafe_code)]
#![deny(unused_must_use)]

use qcommon::host::NativeModule;

fn main() -> ! {
    qcommon::host::install(&q3platform::host::PLATFORM);
    qcommon::host::install_modules(&MODULES);
    // the engine's state is this value's, lent to the thread for the run
    q3core::engine::Engine::new().run(|| {
        q3platform::unix_main::sys_main(true, |c| q3engine::Com_Init(c, true), q3engine::Com_Frame)
    })
}

/// The game modules VM_Create runs for `vm_game 0`: linked in, where id
/// dlopened baseq3/ and missionpack/qagamex86_64.so
static MODULES: [NativeModule; 2] = [
    q3platform::native_module!("qagame", "baseq3", q3game),
    q3platform::native_module!("qagame", "missionpack", q3game_mp),
];
