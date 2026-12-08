//! be_ai_move.h: generated from code/game/be_ai_move.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's; rust/q3ref-game checks
//! them against the C. C enums are `c_int` constants. Functions are
//! `extern "C"` until their C file is ported: a port removes its functions
//! from the extern block. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const MOVE_WALK: i32 = 1;
pub const MOVE_CROUCH: i32 = 2;
pub const MOVE_JUMP: i32 = 4;
pub const MOVE_GRAPPLE: i32 = 8;
pub const MOVE_ROCKETJUMP: i32 = 16;
pub const MOVE_BFGJUMP: i32 = 32;
pub const MFL_BARRIERJUMP: i32 = 1;
pub const MFL_ONGROUND: i32 = 2;
pub const MFL_SWIMMING: i32 = 4;
pub const MFL_AGAINSTLADDER: i32 = 8;
pub const MFL_WATERJUMP: i32 = 16;
pub const MFL_TELEPORTED: i32 = 32;
pub const MFL_GRAPPLEPULL: i32 = 64;
pub const MFL_ACTIVEGRAPPLE: i32 = 128;
pub const MFL_GRAPPLERESET: i32 = 256;
pub const MFL_WALK: i32 = 512;
pub const MOVERESULT_MOVEMENTVIEW: i32 = 1;
pub const MOVERESULT_SWIMVIEW: i32 = 2;
pub const MOVERESULT_WAITING: i32 = 4;
pub const MOVERESULT_MOVEMENTVIEWSET: i32 = 8;
pub const MOVERESULT_MOVEMENTWEAPON: i32 = 16;
pub const MOVERESULT_ONTOPOFOBSTACLE: i32 = 32;
pub const MOVERESULT_ONTOPOF_FUNCBOB: i32 = 64;
pub const MOVERESULT_ONTOPOF_ELEVATOR: i32 = 128;
pub const MOVERESULT_BLOCKEDBYAVOIDSPOT: i32 = 256;
pub const MAX_AVOIDREACH: i32 = 1;
pub const MAX_AVOIDSPOTS: i32 = 32;
pub const AVOID_CLEAR: i32 = 0;
pub const AVOID_ALWAYS: i32 = 1;
pub const AVOID_DONTBLOCK: i32 = 2;
pub const RESULTTYPE_ELEVATORUP: i32 = 1;
pub const RESULTTYPE_WAITFORFUNCBOBBING: i32 = 2;
pub const RESULTTYPE_BADGRAPPLEPATH: i32 = 4;
pub const RESULTTYPE_INSOLIDAREA: i32 = 8;
///structure used to initialize the movement state
///the or_moveflags MFL_ONGROUND, MFL_TELEPORTED and MFL_WATERJUMP come from the playerstate
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bot_initmove_s {
    ///origin of the bot
    pub origin: vec3_t,
    ///velocity of the bot
    pub velocity: vec3_t,
    ///view offset
    pub viewoffset: vec3_t,
    ///entity number of the bot
    pub entitynum: c_int,
    ///client number of the bot
    pub client: c_int,
    ///time the bot thinks
    pub thinktime: f32,
    ///presencetype of the bot
    pub presencetype: c_int,
    ///view angles of the bot
    pub viewangles: vec3_t,
    ///values ored to the movement flags
    pub or_moveflags: c_int,
}
///structure used to initialize the movement state
///the or_moveflags MFL_ONGROUND, MFL_TELEPORTED and MFL_WATERJUMP come from the playerstate
pub type bot_initmove_t = bot_initmove_s;
///NOTE: the ideal_viewangles are only valid if MFL_MOVEMENTVIEW is set
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bot_moveresult_s {
    ///true if movement failed all together
    pub failure: c_int,
    ///failure or blocked type
    pub type_: c_int,
    ///true if blocked by an entity
    pub blocked: c_int,
    ///entity blocking the bot
    pub blockentity: c_int,
    ///last executed travel type
    pub traveltype: c_int,
    ///result flags
    pub flags: c_int,
    ///weapon used for movement
    pub weapon: c_int,
    ///movement direction
    pub movedir: vec3_t,
    ///ideal viewangles for the movement
    pub ideal_viewangles: vec3_t,
}
///NOTE: the ideal_viewangles are only valid if MFL_MOVEMENTVIEW is set
pub type bot_moveresult_t = bot_moveresult_s;
/// bk001204: from code/botlib/be_ai_move.c
/// TTimo 04/12/2001 was moved here to avoid dup defines
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bot_avoidspot_s {
    pub origin: vec3_t,
    pub radius: f32,
    pub type_: c_int,
}
/// bk001204: from code/botlib/be_ai_move.c
/// TTimo 04/12/2001 was moved here to avoid dup defines
pub type bot_avoidspot_t = bot_avoidspot_s;
