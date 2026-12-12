//! The native game modules linked into the executable (q3host's
//! NativeModule): what id dlopened as `<name>x86_64.so` from the game
//! directory, now one rlib per module and game (q3game, q3game-mp, q3cgame,
//! q3cgame-mp, q3ui, q3ui-mp).
//!
//! A module's globals start over at every VM_Create, as they did when id
//! dlclosed the .so (VM_Free) and dlopened it again: the linker script
//! modules.ld (each executable's build script passes it) gathers each
//! module crate's writable data and bss into ranges of their own, and
//! [`native_module!`]'s reset puts them back (q3core::modreset).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

pub use q3host::NativeModule;

#[doc(hidden)]
pub use q3core;

/// The path of the linker script, for the executables' build scripts
pub const LINKER_SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/modules.ld");

/// `native_module!("qagame", "baseq3", q3game)`: the q3host NativeModule of
/// module crate `q3game` (its root's ENTRY) as VM_Create's
/// `qagame` for game directory `baseq3`, with its globals' reset
/// (modules.ld's `q3mod_q3game_*` ranges). The executable links the crate.
#[macro_export]
macro_rules! native_module {
    ($name:literal, $game:literal, $krate:ident) => {
        $crate::modules::NativeModule {
            name: $name,
            game: $game,
            entry: $krate::ENTRY,
            reset: $crate::modules::q3core::module_reset!($krate),
        }
    };
}
