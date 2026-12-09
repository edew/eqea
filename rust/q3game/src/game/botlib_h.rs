//! botlib.h: generated from code/game/botlib.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's; rust/q3ref-game checks
//! them against the C. C enums are `c_int` constants. The functions it declares are defined by
//! the module's own ports of the C files. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const BOTLIB_API_VERSION: i32 = 2;
pub const BOTFILESBASEFOLDER: &[u8; 9] = b"botfiles\0";
pub const LINECOLOR_NONE: i32 = -1;
pub const LINECOLOR_RED: i32 = 1;
pub const LINECOLOR_GREEN: i32 = 2;
pub const LINECOLOR_BLUE: i32 = 3;
pub const LINECOLOR_YELLOW: i32 = 4;
pub const LINECOLOR_ORANGE: i32 = 5;
pub const PRT_MESSAGE: i32 = 1;
pub const PRT_WARNING: i32 = 2;
pub const PRT_ERROR: i32 = 3;
pub const PRT_FATAL: i32 = 4;
pub const PRT_EXIT: i32 = 5;
pub const CMS_NORMAL: i32 = 0;
pub const CMS_CHAT: i32 = 1;
pub const BLERR_NOERROR: i32 = 0;
pub const BLERR_LIBRARYNOTSETUP: i32 = 1;
pub const BLERR_INVALIDENTITYNUMBER: i32 = 2;
pub const BLERR_NOAASFILE: i32 = 3;
pub const BLERR_CANNOTOPENAASFILE: i32 = 4;
pub const BLERR_WRONGAASFILEID: i32 = 5;
pub const BLERR_WRONGAASFILEVERSION: i32 = 6;
pub const BLERR_CANNOTREADAASLUMP: i32 = 7;
pub const BLERR_CANNOTLOADICHAT: i32 = 8;
pub const BLERR_CANNOTLOADITEMWEIGHTS: i32 = 9;
pub const BLERR_CANNOTLOADITEMCONFIG: i32 = 10;
pub const BLERR_CANNOTLOADWEAPONWEIGHTS: i32 = 11;
pub const BLERR_CANNOTLOADWEAPONCONFIG: i32 = 12;
pub const ACTION_ATTACK: i32 = 1;
pub const ACTION_USE: i32 = 2;
pub const ACTION_RESPAWN: i32 = 8;
pub const ACTION_JUMP: i32 = 16;
pub const ACTION_MOVEUP: i32 = 32;
pub const ACTION_CROUCH: i32 = 128;
pub const ACTION_MOVEDOWN: i32 = 256;
pub const ACTION_MOVEFORWARD: i32 = 512;
pub const ACTION_MOVEBACK: i32 = 2048;
pub const ACTION_MOVELEFT: i32 = 4096;
pub const ACTION_MOVERIGHT: i32 = 8192;
pub const ACTION_DELAYEDJUMP: i32 = 32768;
pub const ACTION_TALK: i32 = 65536;
pub const ACTION_GESTURE: i32 = 131072;
pub const ACTION_WALK: i32 = 524288;
pub const ACTION_AFFIRMATIVE: i32 = 1048576;
pub const ACTION_NEGATIVE: i32 = 2097152;
pub const ACTION_GETFLAG: i32 = 8388608;
pub const ACTION_GUARDBASE: i32 = 16777216;
pub const ACTION_PATROL: i32 = 33554432;
pub const ACTION_FOLLOWME: i32 = 134217728;
///the bot input, will be converted to an usercmd_t
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bot_input_s {
    ///time since last output (in seconds)
    pub thinktime: f32,
    ///movement direction
    pub dir: vec3_t,
    ///speed in the range [0, 400]
    pub speed: f32,
    ///the view angles
    pub viewangles: vec3_t,
    ///one of the ACTION_? flags
    pub actionflags: c_int,
    ///weapon to use
    pub weapon: c_int,
}
///the bot input, will be converted to an usercmd_t
pub type bot_input_t = bot_input_s;
///bsp_trace_t hit surface
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bsp_surface_s {
    pub name: [c_char; 16usize],
    pub flags: c_int,
    pub value: c_int,
}
///bsp_trace_t hit surface
pub type bsp_surface_t = bsp_surface_s;
///remove the bsp_trace_s structure definition l8r on
///a trace is returned when a box is swept through the world
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bsp_trace_s {
    /// if true, plane is not valid
    pub allsolid: qboolean,
    /// if true, the initial point was in a solid area
    pub startsolid: qboolean,
    /// time completed, 1.0 = didn't hit anything
    pub fraction: f32,
    /// final position
    pub endpos: vec3_t,
    /// surface normal at impact
    pub plane: cplane_t,
    /// expanded plane distance
    pub exp_dist: f32,
    /// number of the brush side hit
    pub sidenum: c_int,
    /// the hit point surface
    pub surface: bsp_surface_t,
    /// contents on other side of surface hit
    pub contents: c_int,
    /// number of entity hit
    pub ent: c_int,
}
///remove the bsp_trace_s structure definition l8r on
///a trace is returned when a box is swept through the world
pub type bsp_trace_t = bsp_trace_s;
///entity state
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bot_entitystate_s {
    /// entity type
    pub type_: c_int,
    /// entity flags
    pub flags: c_int,
    /// origin of the entity
    pub origin: vec3_t,
    /// angles of the model
    pub angles: vec3_t,
    /// for lerping
    pub old_origin: vec3_t,
    /// bounding box minimums
    pub mins: vec3_t,
    /// bounding box maximums
    pub maxs: vec3_t,
    /// ground entity
    pub groundent: c_int,
    /// solid type
    pub solid: c_int,
    /// model used
    pub modelindex: c_int,
    /// weapons, CTF flags, etc
    pub modelindex2: c_int,
    /// model frame number
    pub frame: c_int,
    /// impulse events -- muzzle flashes, footsteps, etc
    pub event: c_int,
    /// even parameter
    pub eventParm: c_int,
    /// bit flags
    pub powerups: c_int,
    /// determines weapon and flash model, etc
    pub weapon: c_int,
    /// mask off ANIM_TOGGLEBIT
    pub legsAnim: c_int,
    /// mask off ANIM_TOGGLEBIT
    pub torsoAnim: c_int,
}
///entity state
pub type bot_entitystate_t = bot_entitystate_s;
