//! syn.h: generated from code/game/syn.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's; rust/q3ref-game checks
//! them against the C. C enums are `c_int` constants. Functions are
//! `extern "C"` until their C file is ported: a port removes its functions
//! from the extern block. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const CONTEXT_ALL: i64 = 4294967295;
pub const CONTEXT_NORMAL: i32 = 1;
pub const CONTEXT_NEARBYITEM: i32 = 2;
pub const CONTEXT_CTFREDTEAM: i32 = 4;
pub const CONTEXT_CTFBLUETEAM: i32 = 8;
pub const CONTEXT_REPLY: i32 = 16;
pub const CONTEXT_OBELISKREDTEAM: i32 = 32;
pub const CONTEXT_OBELISKBLUETEAM: i32 = 64;
pub const CONTEXT_HARVESTERREDTEAM: i32 = 128;
pub const CONTEXT_HARVESTERBLUETEAM: i32 = 256;
pub const CONTEXT_NAMES: i32 = 1024;
