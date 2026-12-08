//! g_team.h: generated from code/game/g_team.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's; rust/q3ref-game checks
//! them against the C. C enums are `c_int` constants. Functions are
//! `extern "C"` until their C file is ported: a port removes its functions
//! from the extern block. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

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
unsafe extern "C" {
    /// Prototypes
    pub fn OtherTeam(team: c_int) -> c_int;
    pub fn TeamName(team: c_int) -> *const c_char;
    pub fn OtherTeamName(team: c_int) -> *const c_char;
    pub fn TeamColorString(team: c_int) -> *const c_char;
    pub fn AddTeamScore(origin: *mut vec_t, team: c_int, score: c_int);
    pub fn Team_DroppedFlagThink(ent: *mut gentity_t);
    pub fn Team_FragBonuses(
        targ: *mut gentity_t,
        inflictor: *mut gentity_t,
        attacker: *mut gentity_t,
    );
    pub fn Team_CheckHurtCarrier(targ: *mut gentity_t, attacker: *mut gentity_t);
    pub fn Team_InitGame();
    pub fn Team_ReturnFlag(team: c_int);
    pub fn Team_FreeEntity(ent: *mut gentity_t);
    pub fn SelectCTFSpawnPoint(
        team: team_t,
        teamstate: c_int,
        origin: *mut vec_t,
        angles: *mut vec_t,
    ) -> *mut gentity_t;
    pub fn Team_GetLocation(ent: *mut gentity_t) -> *mut gentity_t;
    pub fn Team_GetLocationMsg(
        ent: *mut gentity_t,
        loc: *mut c_char,
        loclen: c_int,
    ) -> qboolean;
    pub fn TeamplayInfoMessage(ent: *mut gentity_t);
    pub fn CheckTeamStatus();
    pub fn Pickup_Team(ent: *mut gentity_t, other: *mut gentity_t) -> c_int;
}
