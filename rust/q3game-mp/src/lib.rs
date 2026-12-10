//! qagame for missionpack (Team Arena): the source of q3game, built with
//! `cfg(missionpack)` (the C's MISSIONPACK).
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, static_mut_refs)]
#![allow(unused_imports, unused_unsafe, clippy::all)]

#[macro_use]
extern crate q3shared;

// private, so the dead-code lint sees the whole module
#[path = "../../q3game/src/game/mod.rs"]
mod game;
// The entry points: the engine links the module and calls these (qcommon's
// VM_Create, a static module per game; no C symbols, so every module links
// into one executable).
pub use game::{g_main::vmMain, g_syscalls::dllEntry};
