//! qagame for baseq3: the game module, loaded by the engine with
//! `vm_game 0` as qagamex86_64.so. The source is in src/game, shared with
//! q3game-mp (missionpack).
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, static_mut_refs)]
#![allow(dead_code, unused_imports, unused_unsafe, clippy::all)]

mod game;
pub use game::*;
