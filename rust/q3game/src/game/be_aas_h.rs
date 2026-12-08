//! be_aas.h: generated from code/game/be_aas.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's; rust/q3ref-game checks
//! them against the C. C enums are `c_int` constants. Functions are
//! `extern "C"` until their C file is ported: a port removes its functions
//! from the extern block. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const MAX_STRINGFIELD: i32 = 80;
pub const TFL_INVALID: i32 = 1;
pub const TFL_WALK: i32 = 2;
pub const TFL_CROUCH: i32 = 4;
pub const TFL_BARRIERJUMP: i32 = 8;
pub const TFL_JUMP: i32 = 16;
pub const TFL_LADDER: i32 = 32;
pub const TFL_WALKOFFLEDGE: i32 = 128;
pub const TFL_SWIM: i32 = 256;
pub const TFL_WATERJUMP: i32 = 512;
pub const TFL_TELEPORT: i32 = 1024;
pub const TFL_ELEVATOR: i32 = 2048;
pub const TFL_ROCKETJUMP: i32 = 4096;
pub const TFL_BFGJUMP: i32 = 8192;
pub const TFL_GRAPPLEHOOK: i32 = 16384;
pub const TFL_DOUBLEJUMP: i32 = 32768;
pub const TFL_RAMPJUMP: i32 = 65536;
pub const TFL_STRAFEJUMP: i32 = 131072;
pub const TFL_JUMPPAD: i32 = 262144;
pub const TFL_AIR: i32 = 524288;
pub const TFL_WATER: i32 = 1048576;
pub const TFL_SLIME: i32 = 2097152;
pub const TFL_LAVA: i32 = 4194304;
pub const TFL_DONOTENTER: i32 = 8388608;
pub const TFL_FUNCBOB: i32 = 16777216;
pub const TFL_FLIGHT: i32 = 33554432;
pub const TFL_BRIDGE: i32 = 67108864;
pub const TFL_NOTTEAM1: i32 = 134217728;
pub const TFL_NOTTEAM2: i32 = 268435456;
pub const TFL_DEFAULT: i32 = 18616254;
pub const SE_NONE: i32 = 0;
pub const SE_HITGROUND: i32 = 1;
pub const SE_LEAVEGROUND: i32 = 2;
pub const SE_ENTERWATER: i32 = 4;
pub const SE_ENTERSLIME: i32 = 8;
pub const SE_ENTERLAVA: i32 = 16;
pub const SE_HITGROUNDDAMAGE: i32 = 32;
pub const SE_GAP: i32 = 64;
pub const SE_TOUCHJUMPPAD: i32 = 128;
pub const SE_TOUCHTELEPORTER: i32 = 256;
pub const SE_ENTERAREA: i32 = 512;
pub const SE_HITGROUNDAREA: i32 = 1024;
pub const SE_HITBOUNDINGBOX: i32 = 2048;
pub const SE_TOUCHCLUSTERPORTAL: i32 = 4096;
pub const ALTROUTEGOAL_ALL: i32 = 1;
pub const ALTROUTEGOAL_CLUSTERPORTALS: i32 = 2;
pub const ALTROUTEGOAL_VIEWPORTALS: i32 = 4;
pub const RSE_NONE: i32 = 0;
pub const RSE_NOROUTE: i32 = 1;
pub const RSE_USETRAVELTYPE: i32 = 2;
pub const RSE_ENTERCONTENTS: i32 = 4;
pub const RSE_ENTERAREA: i32 = 8;
/// no interaction with other objects
pub const SOLID_NOT: solid_t = 0;
/// only touch when inside, after moving
pub const SOLID_TRIGGER: solid_t = 1;
/// touch on edge
pub const SOLID_BBOX: solid_t = 2;
/// bsp clip, touch on edge
pub const SOLID_BSP: solid_t = 3;
pub type solid_t = c_int;
///a trace is returned when a box is swept through the AAS world
#[repr(C)]
#[derive(Copy, Clone)]
pub struct aas_trace_s {
    /// if true, the initial point was in a solid area
    pub startsolid: qboolean,
    /// time completed, 1.0 = didn't hit anything
    pub fraction: f32,
    /// final position
    pub endpos: vec3_t,
    /// entity blocking the trace
    pub ent: c_int,
    /// last area the trace was in (zero if none)
    pub lastarea: c_int,
    /// area blocking the trace (zero if none)
    pub area: c_int,
    /// number of the plane that was hit
    pub planenum: c_int,
}
///a trace is returned when a box is swept through the AAS world
pub type aas_trace_t = aas_trace_s;
///entity info
#[repr(C)]
#[derive(Copy, Clone)]
pub struct aas_entityinfo_s {
    /// true if updated this frame
    pub valid: c_int,
    /// entity type
    pub type_: c_int,
    /// entity flags
    pub flags: c_int,
    /// local time
    pub ltime: f32,
    /// time between last and current update
    pub update_time: f32,
    /// number of the entity
    pub number: c_int,
    /// origin of the entity
    pub origin: vec3_t,
    /// angles of the model
    pub angles: vec3_t,
    /// for lerping
    pub old_origin: vec3_t,
    /// last visible origin
    pub lastvisorigin: vec3_t,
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
///entity info
pub type aas_entityinfo_t = aas_entityinfo_s;
/// area info
#[repr(C)]
#[derive(Copy, Clone)]
pub struct aas_areainfo_s {
    pub contents: c_int,
    pub flags: c_int,
    pub presencetype: c_int,
    pub cluster: c_int,
    pub mins: vec3_t,
    pub maxs: vec3_t,
    pub center: vec3_t,
}
/// area info
pub type aas_areainfo_t = aas_areainfo_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct aas_clientmove_s {
    ///position at the end of movement prediction
    pub endpos: vec3_t,
    ///area at end of movement prediction
    pub endarea: c_int,
    ///velocity at the end of movement prediction
    pub velocity: vec3_t,
    ///last trace
    pub trace: aas_trace_t,
    ///presence type at end of movement prediction
    pub presencetype: c_int,
    ///event that made the prediction stop
    pub stopevent: c_int,
    ///contents at the end of movement prediction
    pub endcontents: c_int,
    ///time predicted ahead
    pub time: f32,
    ///number of frames predicted ahead
    pub frames: c_int,
}
pub type aas_clientmove_t = aas_clientmove_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct aas_altroutegoal_s {
    pub origin: vec3_t,
    pub areanum: c_int,
    pub starttraveltime: c_ushort,
    pub goaltraveltime: c_ushort,
    pub extratraveltime: c_ushort,
}
pub type aas_altroutegoal_t = aas_altroutegoal_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct aas_predictroute_s {
    ///position at the end of movement prediction
    pub endpos: vec3_t,
    ///area at end of movement prediction
    pub endarea: c_int,
    ///event that made the prediction stop
    pub stopevent: c_int,
    ///contents at the end of movement prediction
    pub endcontents: c_int,
    ///end travel flags
    pub endtravelflags: c_int,
    ///number of areas predicted ahead
    pub numareas: c_int,
    ///time predicted ahead (in hundreth of a sec)
    pub time: c_int,
}
pub type aas_predictroute_t = aas_predictroute_s;
