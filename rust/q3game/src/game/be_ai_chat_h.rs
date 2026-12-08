//! be_ai_chat.h: generated from code/game/be_ai_chat.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's; rust/q3ref-game checks
//! them against the C. C enums are `c_int` constants. Functions are
//! `extern "C"` until their C file is ported: a port removes its functions
//! from the extern block. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const MAX_MESSAGE_SIZE: i32 = 256;
pub const MAX_CHATTYPE_NAME: i32 = 32;
pub const MAX_MATCHVARIABLES: i32 = 8;
pub const CHAT_GENDERLESS: i32 = 0;
pub const CHAT_GENDERFEMALE: i32 = 1;
pub const CHAT_GENDERMALE: i32 = 2;
pub const CHAT_ALL: i32 = 0;
pub const CHAT_TEAM: i32 = 1;
pub const CHAT_TELL: i32 = 2;
///a console message
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bot_consolemessage_s {
    pub handle: c_int,
    ///message time
    pub time: f32,
    ///message type
    pub type_: c_int,
    ///message
    pub message: [c_char; 256usize],
    ///prev and next in list
    pub prev: *mut bot_consolemessage_s,
    ///prev and next in list
    pub next: *mut bot_consolemessage_s,
}
///a console message
pub type bot_consolemessage_t = bot_consolemessage_s;
///match variable
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bot_matchvariable_s {
    pub offset: c_char,
    pub length: c_int,
}
///match variable
pub type bot_matchvariable_t = bot_matchvariable_s;
///returned to AI when a match is found
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bot_match_s {
    pub string: [c_char; 256usize],
    pub type_: c_int,
    pub subtype: c_int,
    pub variables: [bot_matchvariable_t; 8usize],
}
///returned to AI when a match is found
pub type bot_match_t = bot_match_s;
