//! qagame for baseq3: the game module, loaded by the engine with
//! `vm_game 0` as qagamex86_64.so. The source is in src/game, shared with
//! q3game-mp (missionpack).
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, static_mut_refs)]
#![allow(unused_imports, unused_unsafe, clippy::all)]

// every module by path for the tests (feature test-api); private
// otherwise, so the dead-code lint sees the whole module
#[cfg(feature = "test-api")]
pub mod game;
#[cfg(not(feature = "test-api"))]
mod game;
// The header modules (and g_mover.c's pushed_t), for the layout and unit
// tests (rust/q3ref-game); the rest is the module's own, reached by the
// engine through vmMain and dllEntry.
pub use game::{
    ai_dmnet_h::*, ai_dmq3_h::*, ai_main_h::*, bg_local_h::*, bg_public_h::*, botlib_h::*, chars_h::*, g_local_h::*,
    g_mover::pushed_t, g_public_h::*, g_team_h::*, inv_h::*, match_h::*, q_shared_h::*, surfaceflags_h::*, syn_h::*,
};
