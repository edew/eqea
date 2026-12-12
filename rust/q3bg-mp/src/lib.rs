//! bg_*.c for missionpack (Team Arena): the source of q3bg, built with
//! `cfg(missionpack)` (the C's MISSIONPACK).
#![forbid(unsafe_code)]
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, unused_assignments)]

#[path = "../../q3bg/src/bg/mod.rs"]
mod bg;
pub use bg::*;
