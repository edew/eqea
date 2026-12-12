//! syn.h: generated from code/game/syn.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's. C enums are `c_int` constants. The functions it declares are defined by
//! the module's own ports of the C files. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
// A C header's vocabulary (numbers the data files and protocol use):
// kept whole, used or not.

use super::*;

pub const CONTEXT_NORMAL: i32 = 1;
pub const CONTEXT_NEARBYITEM: i32 = 2;
pub const CONTEXT_CTFREDTEAM: i32 = 4;
pub const CONTEXT_CTFBLUETEAM: i32 = 8;
pub const CONTEXT_REPLY: i32 = 16;
#[cfg(missionpack)]
pub const CONTEXT_OBELISKREDTEAM: i32 = 32;
#[cfg(missionpack)]
pub const CONTEXT_OBELISKBLUETEAM: i32 = 64;
#[cfg(missionpack)]
pub const CONTEXT_HARVESTERREDTEAM: i32 = 128;
#[cfg(missionpack)]
pub const CONTEXT_HARVESTERBLUETEAM: i32 = 256;
pub const CONTEXT_NAMES: i32 = 1024;
