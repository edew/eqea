//! ai_cmd.h: generated from code/game/ai_cmd.h with bindgen 0.73 (once, then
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
    /// name:		ai_cmd.h
    ///
    /// desc:		Quake3 bot AI
    ///
    /// $Archive: /source/code/botai/ai_chat.c $
    ///
    pub static mut notleader: [c_int; 64usize];
    pub fn BotMatchMessage(
        bs: *mut bot_state_t,
        message: *mut c_char,
    ) -> c_int;
    pub fn BotPrintTeamGoal(bs: *mut bot_state_t);
}
