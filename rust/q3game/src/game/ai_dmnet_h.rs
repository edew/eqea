//! ai_dmnet.h: generated from code/game/ai_dmnet.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's; rust/q3ref-game checks
//! them against the C. C enums are `c_int` constants. Functions are
//! `extern "C"` until their C file is ported: a port removes its functions
//! from the extern block. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const MAX_NODESWITCHES: i32 = 50;
unsafe extern "C" {
    pub fn AIEnter_Intermission(bs: *mut bot_state_t, s: *mut c_char);
    pub fn AIEnter_Observer(bs: *mut bot_state_t, s: *mut c_char);
    pub fn AIEnter_Respawn(bs: *mut bot_state_t, s: *mut c_char);
    pub fn AIEnter_Stand(bs: *mut bot_state_t, s: *mut c_char);
    pub fn AIEnter_Seek_ActivateEntity(bs: *mut bot_state_t, s: *mut c_char);
    pub fn AIEnter_Seek_NBG(bs: *mut bot_state_t, s: *mut c_char);
    pub fn AIEnter_Seek_LTG(bs: *mut bot_state_t, s: *mut c_char);
    pub fn AIEnter_Seek_Camp(bs: *mut bot_state_t, s: *mut c_char);
    pub fn AIEnter_Battle_Fight(bs: *mut bot_state_t, s: *mut c_char);
    pub fn AIEnter_Battle_Chase(bs: *mut bot_state_t, s: *mut c_char);
    pub fn AIEnter_Battle_Retreat(bs: *mut bot_state_t, s: *mut c_char);
    pub fn AIEnter_Battle_NBG(bs: *mut bot_state_t, s: *mut c_char);
    pub fn AINode_Intermission(bs: *mut bot_state_t) -> c_int;
    pub fn AINode_Observer(bs: *mut bot_state_t) -> c_int;
    pub fn AINode_Respawn(bs: *mut bot_state_t) -> c_int;
    pub fn AINode_Stand(bs: *mut bot_state_t) -> c_int;
    pub fn AINode_Seek_ActivateEntity(bs: *mut bot_state_t) -> c_int;
    pub fn AINode_Seek_NBG(bs: *mut bot_state_t) -> c_int;
    pub fn AINode_Seek_LTG(bs: *mut bot_state_t) -> c_int;
    pub fn AINode_Battle_Fight(bs: *mut bot_state_t) -> c_int;
    pub fn AINode_Battle_Chase(bs: *mut bot_state_t) -> c_int;
    pub fn AINode_Battle_Retreat(bs: *mut bot_state_t) -> c_int;
    pub fn AINode_Battle_NBG(bs: *mut bot_state_t) -> c_int;
    pub fn BotResetNodeSwitches();
    pub fn BotDumpNodeSwitches(bs: *mut bot_state_t);
}
