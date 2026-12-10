//! g_team.h: generated from code/game/g_team.h with bindgen 0.73 (once, then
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

#[cfg(not(missionpack))]
pub const CTF_CAPTURE_BONUS: i32 = 5;
#[cfg(not(missionpack))]
pub const CTF_TEAM_BONUS: i32 = 0;
#[cfg(not(missionpack))]
pub const CTF_RECOVERY_BONUS: i32 = 1;
#[cfg(not(missionpack))]
pub const CTF_FLAG_BONUS: i32 = 0;
#[cfg(not(missionpack))]
pub const CTF_FRAG_CARRIER_BONUS: i32 = 2;
#[cfg(missionpack)]
pub const CTF_CAPTURE_BONUS: i32 = 100;
#[cfg(missionpack)]
pub const CTF_TEAM_BONUS: i32 = 25;
#[cfg(missionpack)]
pub const CTF_RECOVERY_BONUS: i32 = 10;
#[cfg(missionpack)]
pub const CTF_FLAG_BONUS: i32 = 10;
#[cfg(missionpack)]
pub const CTF_FRAG_CARRIER_BONUS: i32 = 20;
pub const CTF_FLAG_RETURN_TIME: i32 = 40000;
#[cfg(not(missionpack))]
pub const CTF_CARRIER_DANGER_PROTECT_BONUS: i32 = 2;
#[cfg(not(missionpack))]
pub const CTF_CARRIER_PROTECT_BONUS: i32 = 1;
#[cfg(not(missionpack))]
pub const CTF_FLAG_DEFENSE_BONUS: i32 = 1;
#[cfg(not(missionpack))]
pub const CTF_RETURN_FLAG_ASSIST_BONUS: i32 = 1;
#[cfg(not(missionpack))]
pub const CTF_FRAG_CARRIER_ASSIST_BONUS: i32 = 2;
#[cfg(missionpack)]
pub const CTF_CARRIER_DANGER_PROTECT_BONUS: i32 = 5;
#[cfg(missionpack)]
pub const CTF_CARRIER_PROTECT_BONUS: i32 = 2;
#[cfg(missionpack)]
pub const CTF_FLAG_DEFENSE_BONUS: i32 = 10;
#[cfg(missionpack)]
pub const CTF_RETURN_FLAG_ASSIST_BONUS: i32 = 10;
#[cfg(missionpack)]
pub const CTF_FRAG_CARRIER_ASSIST_BONUS: i32 = 10;
pub const CTF_TARGET_PROTECT_RADIUS: i32 = 1000;
pub const CTF_ATTACKER_PROTECT_RADIUS: i32 = 1000;
pub const CTF_CARRIER_DANGER_PROTECT_TIMEOUT: i32 = 8000;
pub const CTF_FRAG_CARRIER_ASSIST_TIMEOUT: i32 = 10000;
pub const CTF_RETURN_FLAG_ASSIST_TIMEOUT: i32 = 10000;
pub const CTF_GRAPPLE_SPEED: i32 = 750;
pub const CTF_GRAPPLE_PULL_SPEED: i32 = 750;
pub const OVERLOAD_ATTACK_BASE_SOUND_TIME: i32 = 20000;
