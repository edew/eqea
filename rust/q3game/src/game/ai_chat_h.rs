//! ai_chat.h: generated from code/game/ai_chat.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's; rust/q3ref-game checks
//! them against the C. C enums are `c_int` constants. Functions are
//! `extern "C"` until their C file is ported: a port removes its functions
//! from the extern block. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

unsafe extern "C" {
    pub fn BotChat_EnterGame(bs: *mut bot_state_t) -> c_int;
    pub fn BotChat_ExitGame(bs: *mut bot_state_t) -> c_int;
    pub fn BotChat_StartLevel(bs: *mut bot_state_t) -> c_int;
    pub fn BotChat_EndLevel(bs: *mut bot_state_t) -> c_int;
    pub fn BotChat_HitTalking(bs: *mut bot_state_t) -> c_int;
    pub fn BotChat_HitNoDeath(bs: *mut bot_state_t) -> c_int;
    pub fn BotChat_HitNoKill(bs: *mut bot_state_t) -> c_int;
    pub fn BotChat_Death(bs: *mut bot_state_t) -> c_int;
    pub fn BotChat_Kill(bs: *mut bot_state_t) -> c_int;
    pub fn BotChat_EnemySuicide(bs: *mut bot_state_t) -> c_int;
    pub fn BotChat_Random(bs: *mut bot_state_t) -> c_int;
    /// time the selected chat takes to type in
    pub fn BotChatTime(bs: *mut bot_state_t) -> f32;
    /// returns true if the bot can chat at the current position
    pub fn BotValidChatPosition(bs: *mut bot_state_t) -> c_int;
    /// test the initial bot chats
    pub fn BotChatTest(bs: *mut bot_state_t);
}
