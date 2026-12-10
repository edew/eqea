//! Quake III Arena's client and sound code (code/client), ported from C one
//! file at a time, under the C's names. The engine calls the client through
//! q3host's Client, which [`host`] implements, and the client calls the
//! platform layer, the sound device, the server and the renderer through
//! q3host's traits too (shared.rs). What keeps its C name (`#[no_mangle]`)
//! is the globals: q3sdl reads `cls` and `dma` by name, and the tests share
//! the others with the C oracle.
//!
//! Part of the GPL Quake III Arena source port: GNU General Public License,
//! version 2 or later. The C it replaces is Copyright (C) 1999-2005 Id
//! Software, Inc.
#![allow(
    non_snake_case,
    non_upper_case_globals,
    non_camel_case_types,
    clippy::missing_safety_doc,
    static_mut_refs,
    reason = "a faithful port: the C's names, and its globals shared with C and QVMs"
)]

#[macro_use]
extern crate qcommon;

#[macro_use]
extern crate q3shared;

pub mod shared;
pub mod types;

pub mod host;

pub mod cl_cgame;
pub mod cl_cin;
pub mod cl_console;
pub mod cl_input;
pub mod cl_keys;
pub mod cl_main;
pub mod cl_net_chan;
pub mod cl_parse;
pub mod cl_scrn;
pub mod cl_ui;
pub mod snd_dma;
pub mod snd_mem;
pub mod snd_mix;
