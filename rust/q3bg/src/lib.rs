//! code/game's bg_*.c and bg_public.h: what the game, cgame and ui modules
//! share. The missionpack variant is the crate q3bg-mp, the same source
//! built with `cfg(missionpack)` (the baseq3 and Team Arena modules link
//! into one executable, so a cargo feature cannot pick it).
#![forbid(unsafe_code)]
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, unused_assignments)]

mod bg;
pub use bg::*;
