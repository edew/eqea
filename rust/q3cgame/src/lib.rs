//! cgame for baseq3: the client game module, linked into quake3 and run
//! with `vm_cgame 0` (id's cgamex86_64.so). The source is in src/cgame, shared with
//! q3cgame-mp (missionpack).
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, static_mut_refs)]
#![allow(unused_imports, unused_unsafe, clippy::all)]

#[macro_use]
extern crate q3shared;

// private, so the dead-code lint sees the whole module
mod cgame;
// The entry points: the engine links the module and calls these (qcommon's
// VM_Create, a static module per game; no C symbols, so every module links
// into one executable).
pub use cgame::{cg_main::vmMain, cg_syscalls::dllEntry};
/// How the engine enters the module (q3platform's native_module!)
pub const ENTRY: q3shared::modules::ModuleEntry =
    q3shared::modules::ModuleEntry::Syscalls { dll_entry: dllEntry, vm_main: vmMain };
