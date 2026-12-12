//! chars.h: generated from code/game/chars.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's. C enums are `c_int` constants. The functions it declares are defined by
//! the module's own ports of the C files. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
// A C header's vocabulary (numbers the data files and protocol use):
// kept whole, used or not.

use super::*;

pub const CHARACTERISTIC_GENDER: i32 = 1;
pub const CHARACTERISTIC_ATTACK_SKILL: i32 = 2;
pub const CHARACTERISTIC_WEAPONWEIGHTS: i32 = 3;
pub const CHARACTERISTIC_VIEW_FACTOR: i32 = 4;
pub const CHARACTERISTIC_VIEW_MAXCHANGE: i32 = 5;
pub const CHARACTERISTIC_REACTIONTIME: i32 = 6;
pub const CHARACTERISTIC_AIM_ACCURACY: i32 = 7;
pub const CHARACTERISTIC_AIM_ACCURACY_MACHINEGUN: i32 = 8;
pub const CHARACTERISTIC_AIM_ACCURACY_SHOTGUN: i32 = 9;
pub const CHARACTERISTIC_AIM_ACCURACY_ROCKETLAUNCHER: i32 = 10;
pub const CHARACTERISTIC_AIM_ACCURACY_GRENADELAUNCHER: i32 = 11;
pub const CHARACTERISTIC_AIM_ACCURACY_LIGHTNING: i32 = 12;
pub const CHARACTERISTIC_AIM_ACCURACY_PLASMAGUN: i32 = 13;
pub const CHARACTERISTIC_AIM_ACCURACY_RAILGUN: i32 = 14;
pub const CHARACTERISTIC_AIM_ACCURACY_BFG10K: i32 = 15;
pub const CHARACTERISTIC_AIM_SKILL: i32 = 16;
pub const CHARACTERISTIC_AIM_SKILL_ROCKETLAUNCHER: i32 = 17;
pub const CHARACTERISTIC_AIM_SKILL_GRENADELAUNCHER: i32 = 18;
pub const CHARACTERISTIC_AIM_SKILL_PLASMAGUN: i32 = 19;
pub const CHARACTERISTIC_AIM_SKILL_BFG10K: i32 = 20;
pub const CHARACTERISTIC_CHAT_FILE: i32 = 21;
pub const CHARACTERISTIC_CHAT_NAME: i32 = 22;
pub const CHARACTERISTIC_CHAT_CPM: i32 = 23;
pub const CHARACTERISTIC_CHAT_INSULT: i32 = 24;
pub const CHARACTERISTIC_CHAT_MISC: i32 = 25;
pub const CHARACTERISTIC_CHAT_STARTENDLEVEL: i32 = 26;
pub const CHARACTERISTIC_CHAT_ENTEREXITGAME: i32 = 27;
pub const CHARACTERISTIC_CHAT_KILL: i32 = 28;
pub const CHARACTERISTIC_CHAT_DEATH: i32 = 29;
pub const CHARACTERISTIC_CHAT_HITTALKING: i32 = 31;
pub const CHARACTERISTIC_CHAT_HITNODEATH: i32 = 32;
pub const CHARACTERISTIC_CHAT_HITNOKILL: i32 = 33;
pub const CHARACTERISTIC_CHAT_RANDOM: i32 = 34;
pub const CHARACTERISTIC_CHAT_REPLY: i32 = 35;
pub const CHARACTERISTIC_CROUCHER: i32 = 36;
pub const CHARACTERISTIC_JUMPER: i32 = 37;
pub const CHARACTERISTIC_WALKER: i32 = 48;
pub const CHARACTERISTIC_WEAPONJUMPING: i32 = 38;
pub const CHARACTERISTIC_ITEMWEIGHTS: i32 = 40;
pub const CHARACTERISTIC_CAMPER: i32 = 44;
pub const CHARACTERISTIC_EASY_FRAGGER: i32 = 45;
pub const CHARACTERISTIC_ALERTNESS: i32 = 46;
pub const CHARACTERISTIC_FIRETHROTTLE: i32 = 47;
