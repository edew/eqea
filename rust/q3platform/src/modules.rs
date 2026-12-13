//! The native game modules linked into the executable (qcommon::host's
//! NativeModule): what id dlopened as `<name>x86_64.so` from the game
//! directory, now one rlib per module and game (q3game, q3game-mp, q3cgame,
//! q3cgame-mp, q3ui, q3ui-mp).
//!
//! A module's globals start over at every VM_Create, as they did when id
//! dlclosed the .so (VM_Free) and dlopened it again: each module crate keeps
//! its state in `Global`s and exports `reset`, which [`native_module!`]
//! names as the NativeModule's reset.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

pub use qcommon::host::NativeModule;

/// `native_module!("qagame", "baseq3", q3game)`: the qcommon::host NativeModule of
/// module crate `q3game` (its root's ENTRY) as VM_Create's
/// `qagame` for game directory `baseq3`, with its globals' reset
/// (`q3game::reset`). The executable links the crate.
#[macro_export]
macro_rules! native_module {
    ($name:literal, $game:literal, $krate:ident) => {
        $crate::modules::NativeModule {
            name: $name,
            game: $game,
            entry: $krate::ENTRY,
            reset: $krate::reset,
        }
    };
}
