//! Every `repr(C)` type, constant and enum that crosses a crate boundary,
//! from id's headers as this fork has them (upstream/code with
//! upstream-patches/), generated once by `cargo xtask gen-types` and checked
//! in: no crate runs bindgen at build time. One module per header (or group
//! of headers); everything is also re-exported here.
//!
//! bg_public.h is not here: it differs between baseq3 and Team Arena
//! (MISSIONPACK), so its types stay in q3bg.
//!
//! Generated: do not edit. Change rust/xtask/src/gen_types.rs and rerun
//! `cargo xtask gen-types`; `cargo xtask gen-types --check` (and this
//! crate's tests) fail when the files are not what the generator writes.
//! tests/layout.rs checks every struct's size and alignment and its fields'
//! offsets and sizes against the C compiler.
#![no_std]
#![allow(
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    dead_code,
    unused_imports
)]
#![allow(clippy::all)]

pub mod aasfile;
pub mod botlib;
pub mod cg_public;
pub mod client;
pub mod cm;
pub mod g_public;
pub mod keycodes;
pub mod q_shared;
pub mod qcommon;
pub mod qfiles;
pub mod renderer;
pub mod server;
pub mod surfaceflags;
pub mod tr_public;
pub mod tr_types;
pub mod ui_public;
pub mod unzip;
pub mod vm;

pub use aasfile::*;
pub use botlib::*;
pub use cg_public::*;
pub use client::*;
pub use cm::*;
pub use g_public::*;
pub use keycodes::*;
pub use q_shared::*;
pub use qcommon::*;
pub use qfiles::*;
pub use renderer::*;
pub use server::*;
pub use surfaceflags::*;
pub use tr_public::*;
pub use tr_types::*;
pub use ui_public::*;
pub use unzip::*;
pub use vm::*;
