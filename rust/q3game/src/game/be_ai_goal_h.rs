//! be_ai_goal.h: generated from code/game/be_ai_goal.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's; rust/q3ref-game checks
//! them against the C. C enums are `c_int` constants. Functions are
//! `extern "C"` until their C file is ported: a port removes its functions
//! from the extern block. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const MAX_AVOIDGOALS: i32 = 256;
pub const MAX_GOALSTACK: i32 = 8;
pub const GFL_NONE: i32 = 0;
pub const GFL_ITEM: i32 = 1;
pub const GFL_ROAM: i32 = 2;
pub const GFL_DROPPED: i32 = 4;
///a bot goal
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bot_goal_s {
    ///origin of the goal
    pub origin: vec3_t,
    ///area number of the goal
    pub areanum: c_int,
    ///mins and maxs of the goal
    pub mins: vec3_t,
    ///mins and maxs of the goal
    pub maxs: vec3_t,
    ///number of the goal entity
    pub entitynum: c_int,
    ///goal number
    pub number: c_int,
    ///goal flags
    pub flags: c_int,
    ///item information
    pub iteminfo: c_int,
}
///a bot goal
pub type bot_goal_t = bot_goal_s;
