//! cgame for missionpack (Team Arena): the source of q3cgame, built with
//! `cfg(missionpack)` (the C's MISSIONPACK), plus code/ui/ui_shared.c (the
//! menu code the missionpack HUD is drawn with).
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, static_mut_refs)]
#![allow(dead_code, unused_imports, unused_unsafe, clippy::all)]

#[path = "../../q3cgame/src/cgame/mod.rs"]
mod cgame;
pub use cgame::*;
