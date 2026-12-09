//! cgame for missionpack (Team Arena): the source of q3cgame, built with
//! `cfg(missionpack)` (the C's MISSIONPACK), plus code/ui/ui_shared.c (the
//! menu code the missionpack HUD is drawn with).
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, static_mut_refs)]
#![allow(unused_imports, unused_unsafe, clippy::all)]

// every module by path for the tests (feature test-api); private
// otherwise, so the dead-code lint sees the whole module
#[cfg(feature = "test-api")]
#[path = "../../q3cgame/src/cgame/mod.rs"]
pub mod cgame;
#[cfg(not(feature = "test-api"))]
#[path = "../../q3cgame/src/cgame/mod.rs"]
mod cgame;
// The header modules, for the layout tests (rust/q3ref-cgame); the rest
// is the module's own, reached by the engine through vmMain and dllEntry.
pub use cgame::{
    bg_local_h::*, bg_public_h::*, cg_local_h::*, cg_public_h::*, keycodes_h::*, menudef_h::*, q_shared_h::*,
    surfaceflags_h::*, tr_types_h::*, ui_shared_h::*,
};
