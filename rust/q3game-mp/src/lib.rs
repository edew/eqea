//! qagame for missionpack (Team Arena): the source of q3game, built with
//! `cfg(missionpack)` (the C's MISSIONPACK).
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, static_mut_refs)]
#![allow(dead_code, unused_imports, unused_unsafe, clippy::all)]

#[path = "../../q3game/src/game/mod.rs"]
mod game;
pub use game::*;
