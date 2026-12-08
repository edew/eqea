//! ai_dmq3.h: generated from code/game/ai_dmq3.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's; rust/q3ref-game checks
//! them against the C. C enums are `c_int` constants. Functions are
//! `extern "C"` until their C file is ported: a port removes its functions
//! from the extern block. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const CTF_FLAG_NONE: i32 = 0;
pub const CTF_FLAG_RED: i32 = 1;
pub const CTF_FLAG_BLUE: i32 = 2;
pub const CTF_SKIN_REDTEAM: &[u8; 4] = b"red\0";
pub const CTF_SKIN_BLUETEAM: &[u8; 5] = b"blue\0";
