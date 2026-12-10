//! match.h: generated from code/game/match.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's. C enums are `c_int` constants. The functions it declares are defined by
//! the module's own ports of the C files. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
// A C header's vocabulary (numbers the data files and protocol use):
// kept whole, used or not.
#![allow(dead_code)]

use super::*;

pub const EC: &[u8; 2] = b"\x19\0";
pub const MTCONTEXT_MISC: i32 = 2;
pub const MTCONTEXT_INITIALTEAMCHAT: i32 = 4;
pub const MTCONTEXT_TIME: i32 = 8;
pub const MTCONTEXT_TEAMMATE: i32 = 16;
pub const MTCONTEXT_ADDRESSEE: i32 = 32;
pub const MTCONTEXT_PATROLKEYAREA: i32 = 64;
pub const MTCONTEXT_REPLYCHAT: i32 = 128;
pub const MTCONTEXT_CTF: i32 = 256;
pub const MSG_NEWLEADER: i32 = 1;
pub const MSG_ENTERGAME: i32 = 2;
pub const MSG_HELP: i32 = 3;
pub const MSG_ACCOMPANY: i32 = 4;
pub const MSG_DEFENDKEYAREA: i32 = 5;
pub const MSG_RUSHBASE: i32 = 6;
pub const MSG_GETFLAG: i32 = 7;
pub const MSG_STARTTEAMLEADERSHIP: i32 = 8;
pub const MSG_STOPTEAMLEADERSHIP: i32 = 9;
pub const MSG_WHOISTEAMLAEDER: i32 = 10;
pub const MSG_WAIT: i32 = 11;
pub const MSG_WHATAREYOUDOING: i32 = 12;
pub const MSG_JOINSUBTEAM: i32 = 13;
pub const MSG_LEAVESUBTEAM: i32 = 14;
pub const MSG_CREATENEWFORMATION: i32 = 15;
pub const MSG_FORMATIONPOSITION: i32 = 16;
pub const MSG_FORMATIONSPACE: i32 = 17;
pub const MSG_DOFORMATION: i32 = 18;
pub const MSG_DISMISS: i32 = 19;
pub const MSG_CAMP: i32 = 20;
pub const MSG_CHECKPOINT: i32 = 21;
pub const MSG_PATROL: i32 = 22;
pub const MSG_LEADTHEWAY: i32 = 23;
pub const MSG_GETITEM: i32 = 24;
pub const MSG_KILL: i32 = 25;
pub const MSG_WHEREAREYOU: i32 = 26;
pub const MSG_RETURNFLAG: i32 = 27;
pub const MSG_WHATISMYCOMMAND: i32 = 28;
pub const MSG_WHICHTEAM: i32 = 29;
pub const MSG_TASKPREFERENCE: i32 = 30;
pub const MSG_ATTACKENEMYBASE: i32 = 31;
pub const MSG_HARVEST: i32 = 32;
pub const MSG_SUICIDE: i32 = 33;
pub const MSG_ME: i32 = 100;
pub const MSG_EVERYONE: i32 = 101;
pub const MSG_MULTIPLENAMES: i32 = 102;
pub const MSG_NAME: i32 = 103;
pub const MSG_PATROLKEYAREA: i32 = 104;
pub const MSG_MINUTES: i32 = 105;
pub const MSG_SECONDS: i32 = 106;
pub const MSG_FOREVER: i32 = 107;
pub const MSG_FORALONGTIME: i32 = 108;
pub const MSG_FORAWHILE: i32 = 109;
pub const MSG_CHATALL: i32 = 200;
pub const MSG_CHATTEAM: i32 = 201;
pub const MSG_CHATTELL: i32 = 202;
pub const MSG_CTF: i32 = 300;
pub const ST_SOMEWHERE: i32 = 0;
pub const ST_NEARITEM: i32 = 1;
pub const ST_ADDRESSED: i32 = 2;
pub const ST_METER: i32 = 4;
pub const ST_FEET: i32 = 8;
pub const ST_TIME: i32 = 16;
pub const ST_HERE: i32 = 32;
pub const ST_THERE: i32 = 64;
pub const ST_I: i32 = 128;
pub const ST_MORE: i32 = 256;
pub const ST_BACK: i32 = 512;
pub const ST_REVERSE: i32 = 1024;
pub const ST_SOMEONE: i32 = 2048;
pub const ST_GOTFLAG: i32 = 4096;
pub const ST_CAPTUREDFLAG: i32 = 8192;
pub const ST_RETURNEDFLAG: i32 = 16384;
pub const ST_TEAM: i32 = 32768;
pub const ST_1FCTFGOTFLAG: i32 = 65535;
pub const ST_DEFENDER: i32 = 1;
pub const ST_ATTACKER: i32 = 2;
pub const ST_ROAMER: i32 = 4;
pub const THE_ENEMY: i32 = 7;
pub const THE_TEAM: i32 = 7;
pub const NETNAME: i32 = 0;
pub const PLACE: i32 = 1;
pub const FLAG: i32 = 1;
pub const MESSAGE: i32 = 2;
pub const ADDRESSEE: i32 = 2;
pub const ITEM: i32 = 3;
pub const TEAMMATE: i32 = 4;
pub const TEAMNAME: i32 = 4;
pub const ENEMY: i32 = 4;
pub const KEYAREA: i32 = 5;
pub const FORMATION: i32 = 5;
pub const POSITION: i32 = 5;
pub const NUMBER: i32 = 5;
pub const TIME: i32 = 6;
pub const NAME: i32 = 6;
pub const MORE: i32 = 6;
