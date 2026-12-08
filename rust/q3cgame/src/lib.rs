//! cgame for baseq3: the client game module, loaded by the engine with
//! `vm_cgame 0` as cgamex86_64.so. The source is in src/cgame, shared with
//! q3cgame-mp (missionpack).
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, static_mut_refs)]
#![allow(dead_code, unused_imports, unused_unsafe, clippy::all)]

mod cgame;
pub use cgame::*;
