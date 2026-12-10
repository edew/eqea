//! qagame for missionpack (Team Arena): the source of q3game, built with
//! `cfg(missionpack)` (the C's MISSIONPACK).
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, static_mut_refs)]
#![allow(unused_imports, unused_unsafe, clippy::all)]

#[macro_use]
extern crate q3shared;

// every module by path for the tests (feature test-api); private
// otherwise, so the dead-code lint sees the whole module
#[cfg(feature = "test-api")]
#[path = "../../q3game/src/game/mod.rs"]
pub mod game;
#[cfg(not(feature = "test-api"))]
#[path = "../../q3game/src/game/mod.rs"]
mod game;
// The entry points: the engine links the module and calls these (qcommon's
// VM_Create, a static module per game; no C symbols, so every module links
// into one executable).
pub use game::{g_main::vmMain, g_syscalls::dllEntry};
// The header modules (and g_mover.c's pushed_t), for the layout and unit
// tests (rust/q3ref-game); the rest is the module's own, reached by the
// engine through vmMain and dllEntry.
pub use game::{
    ai_dmnet_h::*, ai_dmq3_h::*, ai_main_h::*, bg_local_h::*, bg_public_h::*, botlib_h::*, chars_h::*, g_local_h::*,
    g_mover::pushed_t, g_public_h::*, g_team_h::*, inv_h::*, match_h::*, q_shared_h::*, surfaceflags_h::*, syn_h::*,
};
