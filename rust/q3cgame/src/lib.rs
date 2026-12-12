//! cgame for baseq3: the client game module, linked into quake3 and run
//! with `vm_cgame 0` (id's cgamex86_64.so). The source is in src/cgame, shared with
//! q3cgame-mp (missionpack).
#![forbid(unsafe_code)]
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals)]
#![allow(unused_imports, clippy::all)]

#[macro_use]
extern crate q3shared;

// private, so the dead-code lint sees the whole module
mod cgame;
// The entry points: the engine links the module and calls these (qcommon's
// VM_Create, a static module per game; no C symbols, so every module links
// into one executable).
pub use cgame::cg_main::ENTRY;
pub use cgame::cg_state::reset;
