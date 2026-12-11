//! ui_shared.c, the missionpack (Team Arena) menu framework, with its
//! headers ui_shared.h and menudef.h: one crate, used by the missionpack ui
//! (q3ui-mp) and cgame (q3cgame-mp; the baseq3 cgame uses the headers).
//!
//! The host module owns the state, a `UiShared` (the C's statics), and
//! implements `UiHost` (the C's displayContextDef_t callbacks and the trap_*
//! calls ui_shared.c makes); every function that touches the state takes the
//! host as `dc: &mut dyn UiHost` and reaches the state through `dc.sh()`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
#![forbid(unsafe_code)]
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals)]
#![allow(clippy::all)]

#[macro_use]
extern crate q3shared;

pub use q3shared::index::Idx;
pub use q3types::*;
pub use std::ffi::{c_char, c_int, c_long, c_uint, c_void, CStr, CString};

pub mod menudef_h;
pub use menudef_h::*;
pub mod ui_shared_h;
pub use ui_shared_h::*;

// bg_lib.c's atof/atoi, as the QVMs parse numbers
#[allow(dead_code)]
#[path = "../../q3bg/bg_lib.rs"]
mod bg_lib;
use bg_lib::{atof, atoi};
// sin/cos as the QVMs call them (the engine's traps)
use q3shared::q_math::qvm::{cos, sin};

pub mod ui_shared;
