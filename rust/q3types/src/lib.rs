//! Every `repr(C)` type, constant and enum that crosses a crate boundary,
//! from id's headers (generated from them once; this is now the source of
//! truth, edited by hand). `sizes` pins the sizes of the file, network and
//! QVM structs at compile time. One module per header (or group
//! of headers), named after it (`q_shared_h`); everything is also
//! re-exported here.
//!
//! bg_public.h is not here: it differs between baseq3 and Team Arena
//! (MISSIONPACK), so its types stay in q3bg.
#![no_std]
#![forbid(unsafe_code)]
#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code, unused_imports)]
#![allow(clippy::all)]

pub(crate) use q3zero::zeroed_default;

extern crate alloc;
// owned buffers (msg_t, netchan_t, sysEvent_t), seen by the modules' `use crate::*`
pub(crate) use alloc::{vec, vec::Vec};

pub mod aasfile_h;
pub mod bg_public_h;
pub mod botlib_h;
pub mod cg_public_h;
pub mod client_h;
pub mod cm_local_h;
pub mod g_public_h;
pub mod keycodes_h;
pub mod q_shared_h;
pub mod qcommon_h;
pub mod qfiles_h;
pub mod server_h;
pub mod surfaceflags_h;
pub mod tr_public_h;
pub mod tr_types_h;
pub mod ui_public_h;
pub mod vm_local_h;

pub use aasfile_h::*;
pub use bg_public_h::*;
pub use botlib_h::*;
pub use cg_public_h::*;
pub use client_h::*;
pub use cm_local_h::*;
pub use g_public_h::*;
pub use keycodes_h::*;
pub use q_shared_h::*;
pub use qcommon_h::*;
pub use qfiles_h::*;
pub use server_h::*;
pub use surfaceflags_h::*;
pub use tr_public_h::*;
pub use tr_types_h::*;
pub use ui_public_h::*;
pub use vm_local_h::*;

mod sizes;

/// stdio.h's `FILE`, opaque
pub type FILE = ::core::ffi::c_void;
