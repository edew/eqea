//! `gametype_t` and `CS_[A-Z_]+` only, from `game/bg_public.h`, the same with and without MISSIONPACK.
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;

pub const CS_MUSIC: i32 = 2;
pub const CS_MESSAGE: i32 = 3;
pub const CS_MOTD: i32 = 4;
pub const CS_WARMUP: i32 = 5;
pub const CS_VOTE_TIME: i32 = 8;
pub const CS_VOTE_STRING: i32 = 9;
pub const CS_VOTE_YES: i32 = 10;
pub const CS_VOTE_NO: i32 = 11;
pub const CS_TEAMVOTE_TIME: i32 = 12;
pub const CS_TEAMVOTE_STRING: i32 = 14;
pub const CS_TEAMVOTE_YES: i32 = 16;
pub const CS_TEAMVOTE_NO: i32 = 18;
pub const CS_GAME_VERSION: i32 = 20;
pub const CS_LEVEL_START_TIME: i32 = 21;
pub const CS_INTERMISSION: i32 = 22;
pub const CS_FLAGSTATUS: i32 = 23;
pub const CS_SHADERSTATE: i32 = 24;
pub const CS_BOTINFO: i32 = 25;
pub const CS_ITEMS: i32 = 27;
pub const CS_MODELS: i32 = 32;
pub const CS_SOUNDS: i32 = 288;
pub const CS_PLAYERS: i32 = 544;
pub const CS_LOCATIONS: i32 = 608;
pub const CS_PARTICLES: i32 = 672;
pub const CS_MAX: i32 = 736;
pub const GT_FFA: gametype_t = 0;
pub const GT_TOURNAMENT: gametype_t = 1;
pub const GT_SINGLE_PLAYER: gametype_t = 2;
pub const GT_TEAM: gametype_t = 3;
pub const GT_CTF: gametype_t = 4;
pub const GT_1FCTF: gametype_t = 5;
pub const GT_OBELISK: gametype_t = 6;
pub const GT_HARVESTER: gametype_t = 7;
pub const GT_MAX_GAME_TYPE: gametype_t = 8;
pub type gametype_t = ::core::ffi::c_uint;
