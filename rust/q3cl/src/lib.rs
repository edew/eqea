//! Quake III Arena's client and sound code (code/client), ported from C one
//! file at a time. Each module replaces one C file and exports the same
//! functions and globals under the same names, so the remaining C (the
//! renderer) and the QVMs (through the syscall tables) work unchanged.
//!
//! Part of the GPL Quake III Arena source port: GNU General Public License,
//! version 2 or later. The C it replaces is Copyright (C) 1999-2005 Id
//! Software, Inc., except snd_adpcm.c's coder (see that module).
#![allow(
    non_snake_case,
    non_upper_case_globals,
    non_camel_case_types,
    clippy::missing_safety_doc,
    static_mut_refs,
    reason = "a faithful port: the C's names, and its globals shared with C and QVMs"
)]

pub mod shared;
pub mod types;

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
pub mod snd_adpcm;
pub mod snd_dma;
pub mod snd_mem;
pub mod snd_mix;
pub mod snd_wavelet;
