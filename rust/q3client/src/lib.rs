//! The quake3 client: [`run`], which installs q3sdl's platform (the Unix
//! platform layer, SDL's devices and q3renderer) for qcommon, and the game
//! modules it links (q3game, q3cgame, q3ui and their missionpack crates).
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![forbid(unsafe_code)]
#![deny(unused_must_use)]

use qcommon::host::NativeModule;

/// Runs the game with the process's arguments: installs this executable's
/// platform and modules, then unix_main.c's main() (q3platform's sys_main).
pub fn run() -> ! {
    qcommon::host::install(&q3sdl::host::PLATFORM);
    qcommon::host::install_modules(&MODULES);
    // the engine's state is this value's, lent to the thread for the run
    q3core::engine::Engine::new().run(|| {
        q3platform::unix_main::sys_main(false, |c| q3engine::Com_Init(c, false), q3engine::Com_Frame)
    })
}

/// The game modules VM_Create runs for `vm_game`, `vm_cgame`, `vm_ui` 0:
/// linked in, where id dlopened baseq3/ and missionpack/*x86_64.so
static MODULES: [NativeModule; 6] = [
    q3platform::native_module!("qagame", "baseq3", q3game),
    q3platform::native_module!("qagame", "missionpack", q3game_mp),
    q3platform::native_module!("cgame", "baseq3", q3cgame),
    q3platform::native_module!("cgame", "missionpack", q3cgame_mp),
    q3platform::native_module!("ui", "baseq3", q3ui),
    q3platform::native_module!("ui", "missionpack", q3ui_mp),
];
