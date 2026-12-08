//! bg_public.h: definitions shared by the game and cgame modules: items, weapons, events, Pmove.
//!
//! Generated from the C header with bindgen 0.73 (once, then kept here as
//! source), so the layouts are the C's; rust/q3ref-game checks them
//! against the C. C enums are `c_int` constants. The functions it declares
//! are `extern "C"` until their C file is ported: a port removes its
//! functions from the extern block. Where baseq3 and missionpack differ,
//! the items carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const GAME_VERSION: &[u8; 9] = b"baseq3-1\0";
pub const DEFAULT_GRAVITY: i32 = 800;
pub const GIB_HEALTH: i32 = -40;
pub const ARMOR_PROTECTION: f64 = 0.66;
pub const MAX_ITEMS: i32 = 256;
pub const RANK_TIED_FLAG: i32 = 16384;
pub const DEFAULT_SHOTGUN_SPREAD: i32 = 700;
pub const DEFAULT_SHOTGUN_COUNT: i32 = 11;
pub const ITEM_RADIUS: i32 = 15;
pub const LIGHTNING_RANGE: i32 = 768;
pub const SCORE_NOT_PRESENT: i32 = -9999;
pub const VOTE_TIME: i32 = 30000;
pub const MINS_Z: i32 = -24;
pub const DEFAULT_VIEWHEIGHT: i32 = 26;
pub const CROUCH_VIEWHEIGHT: i32 = 12;
pub const DEAD_VIEWHEIGHT: i32 = -16;
pub const CS_MUSIC: i32 = 2;
pub const CS_MESSAGE: i32 = 3;
pub const CS_MOTD: i32 = 4;
pub const CS_WARMUP: i32 = 5;
pub const CS_SCORES1: i32 = 6;
pub const CS_SCORES2: i32 = 7;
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
pub const PMF_DUCKED: i32 = 1;
pub const PMF_JUMP_HELD: i32 = 2;
pub const PMF_BACKWARDS_JUMP: i32 = 8;
pub const PMF_BACKWARDS_RUN: i32 = 16;
pub const PMF_TIME_LAND: i32 = 32;
pub const PMF_TIME_KNOCKBACK: i32 = 64;
pub const PMF_TIME_WATERJUMP: i32 = 256;
pub const PMF_RESPAWNED: i32 = 512;
pub const PMF_USE_ITEM_HELD: i32 = 1024;
pub const PMF_GRAPPLE_PULL: i32 = 2048;
pub const PMF_FOLLOW: i32 = 4096;
pub const PMF_SCOREBOARD: i32 = 8192;
pub const PMF_INVULEXPAND: i32 = 16384;
pub const PMF_ALL_TIMES: i32 = 352;
pub const MAXTOUCH: i32 = 32;
pub const EF_DEAD: i32 = 1;
#[cfg(missionpack)]
pub const EF_TICKING: i32 = 2;
pub const EF_TELEPORT_BIT: i32 = 4;
pub const EF_AWARD_EXCELLENT: i32 = 8;
pub const EF_PLAYER_EVENT: i32 = 16;
pub const EF_BOUNCE: i32 = 16;
pub const EF_BOUNCE_HALF: i32 = 32;
pub const EF_AWARD_GAUNTLET: i32 = 64;
pub const EF_NODRAW: i32 = 128;
pub const EF_FIRING: i32 = 256;
pub const EF_KAMIKAZE: i32 = 512;
pub const EF_MOVER_STOP: i32 = 1024;
pub const EF_AWARD_CAP: i32 = 2048;
pub const EF_TALK: i32 = 4096;
pub const EF_CONNECTION: i32 = 8192;
pub const EF_VOTED: i32 = 16384;
pub const EF_AWARD_IMPRESSIVE: i32 = 32768;
pub const EF_AWARD_DEFEND: i32 = 65536;
pub const EF_AWARD_ASSIST: i32 = 131072;
pub const EF_AWARD_DENIED: i32 = 262144;
pub const EF_TEAMVOTED: i32 = 524288;
pub const PLAYEREVENT_DENIEDREWARD: i32 = 1;
pub const PLAYEREVENT_GAUNTLETREWARD: i32 = 2;
pub const PLAYEREVENT_HOLYSHIT: i32 = 4;
pub const EV_EVENT_BIT1: i32 = 256;
pub const EV_EVENT_BIT2: i32 = 512;
pub const EV_EVENT_BITS: i32 = 768;
pub const EVENT_VALID_MSEC: i32 = 300;
pub const ANIM_TOGGLEBIT: i32 = 128;
pub const TEAM_LOCATION_UPDATE_TIME: i32 = 1000;
pub const TEAM_MAXOVERLAY: i32 = 32;
pub const MAX_ITEM_MODELS: i32 = 4;
pub const DF_NO_FALLING: i32 = 8;
pub const DF_FIXED_FOV: i32 = 16;
pub const DF_NO_FOOTSTEPS: i32 = 32;
pub const MASK_ALL: i32 = -1;
pub const MASK_SOLID: i32 = 1;
pub const MASK_PLAYERSOLID: i32 = 33619969;
pub const MASK_DEADSOLID: i32 = 65537;
pub const MASK_WATER: i32 = 56;
pub const MASK_OPAQUE: i32 = 25;
pub const MASK_SHOT: i32 = 100663297;
pub const ARENAS_PER_TIER: i32 = 4;
pub const MAX_ARENAS: i32 = 1024;
pub const MAX_ARENAS_TEXT: i32 = 8192;
pub const MAX_BOTS: i32 = 1024;
pub const MAX_BOTS_TEXT: i32 = 8192;
pub const KAMI_SHOCKWAVE_STARTTIME: i32 = 0;
pub const KAMI_SHOCKWAVEFADE_STARTTIME: i32 = 1500;
pub const KAMI_SHOCKWAVE_ENDTIME: i32 = 2000;
pub const KAMI_EXPLODE_STARTTIME: i32 = 250;
pub const KAMI_IMPLODE_STARTTIME: i32 = 2000;
pub const KAMI_IMPLODE_ENDTIME: i32 = 2250;
pub const KAMI_SHOCKWAVE2_STARTTIME: i32 = 2000;
pub const KAMI_SHOCKWAVE2FADE_STARTTIME: i32 = 2500;
pub const KAMI_SHOCKWAVE2_ENDTIME: i32 = 3000;
pub const KAMI_SHOCKWAVEMODEL_RADIUS: i32 = 88;
pub const KAMI_BOOMSPHEREMODEL_RADIUS: i32 = 72;
pub const KAMI_SHOCKWAVE_MAXRADIUS: i32 = 1320;
pub const KAMI_BOOMSPHERE_MAXRADIUS: i32 = 720;
pub const KAMI_SHOCKWAVE2_MAXRADIUS: i32 = 704;
/// free for all
pub const GT_FFA: gametype_t = 0;
/// one on one tournament
pub const GT_TOURNAMENT: gametype_t = 1;
/// single player ffa
pub const GT_SINGLE_PLAYER: gametype_t = 2;
/// team deathmatch
pub const GT_TEAM: gametype_t = 3;
/// capture the flag
pub const GT_CTF: gametype_t = 4;
pub const GT_1FCTF: gametype_t = 5;
pub const GT_OBELISK: gametype_t = 6;
pub const GT_HARVESTER: gametype_t = 7;
pub const GT_MAX_GAME_TYPE: gametype_t = 8;
pub type gametype_t = c_int;
pub const GENDER_MALE: gender_t = 0;
pub const GENDER_FEMALE: gender_t = 1;
pub const GENDER_NEUTER: gender_t = 2;
pub type gender_t = c_int;
/// can accelerate and turn
pub const PM_NORMAL: pmtype_t = 0;
/// noclip movement
pub const PM_NOCLIP: pmtype_t = 1;
/// still run into walls
pub const PM_SPECTATOR: pmtype_t = 2;
/// no acceleration or turning, but free falling
pub const PM_DEAD: pmtype_t = 3;
/// stuck in place with no control
pub const PM_FREEZE: pmtype_t = 4;
/// no movement or status bar
pub const PM_INTERMISSION: pmtype_t = 5;
/// no movement or status bar
pub const PM_SPINTERMISSION: pmtype_t = 6;
///===================================================================================
///
///PMOVE MODULE
///
///The pmove code takes a player_state_t and a usercmd_t and generates a new player_state_t
///and some other output data.  Used for local prediction on the client game and true
///movement on the server game.
///===================================================================================
pub type pmtype_t = c_int;
pub const WEAPON_READY: weaponstate_t = 0;
pub const WEAPON_RAISING: weaponstate_t = 1;
pub const WEAPON_DROPPING: weaponstate_t = 2;
pub const WEAPON_FIRING: weaponstate_t = 3;
pub type weaponstate_t = c_int;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct pmove_t {
    /// state (in / out)
    pub ps: *mut playerState_t,
    /// command (in)
    pub cmd: usercmd_t,
    /// collide against these types of surfaces
    pub tracemask: c_int,
    /// if set, diagnostic output will be printed
    pub debugLevel: c_int,
    /// if the game is setup for no footsteps by the server
    pub noFootsteps: qboolean,
    /// true if a gauntlet attack would actually hit something
    pub gauntletHit: qboolean,
    pub framecount: c_int,
    /// results (out)
    pub numtouch: c_int,
    pub touchents: [c_int; 32usize],
    /// bounding box size
    pub mins: vec3_t,
    /// bounding box size
    pub maxs: vec3_t,
    pub watertype: c_int,
    pub waterlevel: c_int,
    pub xyspeed: f32,
    /// for fixed msec Pmove
    pub pmove_fixed: c_int,
    pub pmove_msec: c_int,
    /// callbacks to test the world
    /// these will be different functions during game and cgame
    pub trace: Option<
        unsafe extern "C" fn(
            results: *mut trace_t,
            start: *const vec_t,
            mins: *const vec_t,
            maxs: *const vec_t,
            end: *const vec_t,
            passEntityNum: c_int,
            contentMask: c_int,
        ),
    >,
    pub pointcontents: Option<
        unsafe extern "C" fn(
            point: *const vec_t,
            passEntityNum: c_int,
        ) -> c_int,
    >,
}
pub const STAT_HEALTH: statIndex_t = 0;
pub const STAT_HOLDABLE_ITEM: statIndex_t = 1;
#[cfg(missionpack)]
pub const STAT_PERSISTANT_POWERUP: statIndex_t = 2;
/// 16 bit fields
#[cfg(not(missionpack))]
pub const STAT_WEAPONS: statIndex_t = 2;
#[cfg(not(missionpack))]
pub const STAT_ARMOR: statIndex_t = 3;
#[cfg(missionpack)]
pub const STAT_WEAPONS: statIndex_t = 3;
#[cfg(missionpack)]
pub const STAT_ARMOR: statIndex_t = 4;
/// look this direction when dead (FIXME: get rid of?)
#[cfg(not(missionpack))]
pub const STAT_DEAD_YAW: statIndex_t = 4;
#[cfg(missionpack)]
pub const STAT_DEAD_YAW: statIndex_t = 5;
/// bit mask of clients wishing to exit the intermission (FIXME: configstring?)
#[cfg(not(missionpack))]
pub const STAT_CLIENTS_READY: statIndex_t = 5;
#[cfg(missionpack)]
pub const STAT_CLIENTS_READY: statIndex_t = 6;
/// health / armor limit, changable by handicap
#[cfg(not(missionpack))]
pub const STAT_MAX_HEALTH: statIndex_t = 6;
#[cfg(missionpack)]
pub const STAT_MAX_HEALTH: statIndex_t = 7;
/// player_state->stats[] indexes
/// NOTE: may not have more than 16
pub type statIndex_t = c_int;
/// !!! MUST NOT CHANGE, SERVER AND GAME BOTH REFERENCE !!!
pub const PERS_SCORE: persEnum_t = 0;
/// total points damage inflicted so damage beeps can sound on change
pub const PERS_HITS: persEnum_t = 1;
/// player rank or team rank
pub const PERS_RANK: persEnum_t = 2;
/// player team
pub const PERS_TEAM: persEnum_t = 3;
/// incremented every respawn
pub const PERS_SPAWN_COUNT: persEnum_t = 4;
/// 16 bits that can be flipped for events
pub const PERS_PLAYEREVENTS: persEnum_t = 5;
/// clientnum of last damage inflicter
pub const PERS_ATTACKER: persEnum_t = 6;
/// health/armor of last person we attacked
pub const PERS_ATTACKEE_ARMOR: persEnum_t = 7;
/// count of the number of times you died
pub const PERS_KILLED: persEnum_t = 8;
/// two railgun hits in a row
pub const PERS_IMPRESSIVE_COUNT: persEnum_t = 9;
/// two successive kills in a short amount of time
pub const PERS_EXCELLENT_COUNT: persEnum_t = 10;
/// defend awards
pub const PERS_DEFEND_COUNT: persEnum_t = 11;
/// assist awards
pub const PERS_ASSIST_COUNT: persEnum_t = 12;
/// kills with the guantlet
pub const PERS_GAUNTLET_FRAG_COUNT: persEnum_t = 13;
/// captures
pub const PERS_CAPTURES: persEnum_t = 14;
/// player_state->persistant[] indexes
/// these fields are the only part of player_state that isn't
/// cleared on respawn
/// NOTE: may not have more than 16
pub type persEnum_t = c_int;
pub const PW_NONE: powerup_t = 0;
pub const PW_QUAD: powerup_t = 1;
pub const PW_BATTLESUIT: powerup_t = 2;
pub const PW_HASTE: powerup_t = 3;
pub const PW_INVIS: powerup_t = 4;
pub const PW_REGEN: powerup_t = 5;
pub const PW_FLIGHT: powerup_t = 6;
pub const PW_REDFLAG: powerup_t = 7;
pub const PW_BLUEFLAG: powerup_t = 8;
pub const PW_NEUTRALFLAG: powerup_t = 9;
pub const PW_SCOUT: powerup_t = 10;
pub const PW_GUARD: powerup_t = 11;
pub const PW_DOUBLER: powerup_t = 12;
pub const PW_AMMOREGEN: powerup_t = 13;
pub const PW_INVULNERABILITY: powerup_t = 14;
pub const PW_NUM_POWERUPS: powerup_t = 15;
/// NOTE: may not have more than 16
pub type powerup_t = c_int;
pub const HI_NONE: holdable_t = 0;
pub const HI_TELEPORTER: holdable_t = 1;
pub const HI_MEDKIT: holdable_t = 2;
pub const HI_KAMIKAZE: holdable_t = 3;
pub const HI_PORTAL: holdable_t = 4;
pub const HI_INVULNERABILITY: holdable_t = 5;
pub const HI_NUM_HOLDABLE: holdable_t = 6;
pub type holdable_t = c_int;
pub const WP_NONE: weapon_t = 0;
pub const WP_GAUNTLET: weapon_t = 1;
pub const WP_MACHINEGUN: weapon_t = 2;
pub const WP_SHOTGUN: weapon_t = 3;
pub const WP_GRENADE_LAUNCHER: weapon_t = 4;
pub const WP_ROCKET_LAUNCHER: weapon_t = 5;
pub const WP_LIGHTNING: weapon_t = 6;
pub const WP_RAILGUN: weapon_t = 7;
pub const WP_PLASMAGUN: weapon_t = 8;
pub const WP_BFG: weapon_t = 9;
pub const WP_GRAPPLING_HOOK: weapon_t = 10;
#[cfg(not(missionpack))]
pub const WP_NUM_WEAPONS: weapon_t = 11;
#[cfg(missionpack)]
pub const WP_NAILGUN: weapon_t = 11;
#[cfg(missionpack)]
pub const WP_PROX_LAUNCHER: weapon_t = 12;
#[cfg(missionpack)]
pub const WP_CHAINGUN: weapon_t = 13;
#[cfg(missionpack)]
pub const WP_NUM_WEAPONS: weapon_t = 14;
pub type weapon_t = c_int;
pub const EV_NONE: entity_event_t = 0;
pub const EV_FOOTSTEP: entity_event_t = 1;
pub const EV_FOOTSTEP_METAL: entity_event_t = 2;
pub const EV_FOOTSPLASH: entity_event_t = 3;
pub const EV_FOOTWADE: entity_event_t = 4;
pub const EV_SWIM: entity_event_t = 5;
pub const EV_STEP_4: entity_event_t = 6;
pub const EV_STEP_8: entity_event_t = 7;
pub const EV_STEP_12: entity_event_t = 8;
pub const EV_STEP_16: entity_event_t = 9;
pub const EV_FALL_SHORT: entity_event_t = 10;
pub const EV_FALL_MEDIUM: entity_event_t = 11;
pub const EV_FALL_FAR: entity_event_t = 12;
/// boing sound at origin, jump sound on player
pub const EV_JUMP_PAD: entity_event_t = 13;
pub const EV_JUMP: entity_event_t = 14;
/// foot touches
pub const EV_WATER_TOUCH: entity_event_t = 15;
/// foot leaves
pub const EV_WATER_LEAVE: entity_event_t = 16;
/// head touches
pub const EV_WATER_UNDER: entity_event_t = 17;
/// head leaves
pub const EV_WATER_CLEAR: entity_event_t = 18;
/// normal item pickups are predictable
pub const EV_ITEM_PICKUP: entity_event_t = 19;
/// powerup / team sounds are broadcast to everyone
pub const EV_GLOBAL_ITEM_PICKUP: entity_event_t = 20;
pub const EV_NOAMMO: entity_event_t = 21;
pub const EV_CHANGE_WEAPON: entity_event_t = 22;
pub const EV_FIRE_WEAPON: entity_event_t = 23;
pub const EV_USE_ITEM0: entity_event_t = 24;
pub const EV_USE_ITEM1: entity_event_t = 25;
pub const EV_USE_ITEM2: entity_event_t = 26;
pub const EV_USE_ITEM3: entity_event_t = 27;
pub const EV_USE_ITEM4: entity_event_t = 28;
pub const EV_USE_ITEM5: entity_event_t = 29;
pub const EV_USE_ITEM6: entity_event_t = 30;
pub const EV_USE_ITEM7: entity_event_t = 31;
pub const EV_USE_ITEM8: entity_event_t = 32;
pub const EV_USE_ITEM9: entity_event_t = 33;
pub const EV_USE_ITEM10: entity_event_t = 34;
pub const EV_USE_ITEM11: entity_event_t = 35;
pub const EV_USE_ITEM12: entity_event_t = 36;
pub const EV_USE_ITEM13: entity_event_t = 37;
pub const EV_USE_ITEM14: entity_event_t = 38;
pub const EV_USE_ITEM15: entity_event_t = 39;
pub const EV_ITEM_RESPAWN: entity_event_t = 40;
pub const EV_ITEM_POP: entity_event_t = 41;
pub const EV_PLAYER_TELEPORT_IN: entity_event_t = 42;
pub const EV_PLAYER_TELEPORT_OUT: entity_event_t = 43;
/// eventParm will be the soundindex
pub const EV_GRENADE_BOUNCE: entity_event_t = 44;
pub const EV_GENERAL_SOUND: entity_event_t = 45;
/// no attenuation
pub const EV_GLOBAL_SOUND: entity_event_t = 46;
pub const EV_GLOBAL_TEAM_SOUND: entity_event_t = 47;
pub const EV_BULLET_HIT_FLESH: entity_event_t = 48;
pub const EV_BULLET_HIT_WALL: entity_event_t = 49;
pub const EV_MISSILE_HIT: entity_event_t = 50;
pub const EV_MISSILE_MISS: entity_event_t = 51;
pub const EV_MISSILE_MISS_METAL: entity_event_t = 52;
pub const EV_RAILTRAIL: entity_event_t = 53;
pub const EV_SHOTGUN: entity_event_t = 54;
/// otherEntity is the shooter
pub const EV_BULLET: entity_event_t = 55;
pub const EV_PAIN: entity_event_t = 56;
pub const EV_DEATH1: entity_event_t = 57;
pub const EV_DEATH2: entity_event_t = 58;
pub const EV_DEATH3: entity_event_t = 59;
pub const EV_OBITUARY: entity_event_t = 60;
pub const EV_POWERUP_QUAD: entity_event_t = 61;
pub const EV_POWERUP_BATTLESUIT: entity_event_t = 62;
pub const EV_POWERUP_REGEN: entity_event_t = 63;
/// gib a previously living player
pub const EV_GIB_PLAYER: entity_event_t = 64;
/// score plum
pub const EV_SCOREPLUM: entity_event_t = 65;
///#ifdef MISSIONPACK
pub const EV_PROXIMITY_MINE_STICK: entity_event_t = 66;
///#ifdef MISSIONPACK
pub const EV_PROXIMITY_MINE_TRIGGER: entity_event_t = 67;
/// kamikaze explodes
pub const EV_KAMIKAZE: entity_event_t = 68;
/// obelisk explodes
pub const EV_OBELISKEXPLODE: entity_event_t = 69;
/// obelisk is in pain
pub const EV_OBELISKPAIN: entity_event_t = 70;
/// invulnerability sphere impact
pub const EV_INVUL_IMPACT: entity_event_t = 71;
/// invulnerability juiced effect
pub const EV_JUICED: entity_event_t = 72;
/// lightning bolt bounced of invulnerability sphere
pub const EV_LIGHTNINGBOLT: entity_event_t = 73;
///#endif
pub const EV_DEBUG_LINE: entity_event_t = 74;
///#endif
pub const EV_STOPLOOPINGSOUND: entity_event_t = 75;
///#endif
pub const EV_TAUNT: entity_event_t = 76;
///#endif
pub const EV_TAUNT_YES: entity_event_t = 77;
///#endif
pub const EV_TAUNT_NO: entity_event_t = 78;
///#endif
pub const EV_TAUNT_FOLLOWME: entity_event_t = 79;
///#endif
pub const EV_TAUNT_GETFLAG: entity_event_t = 80;
///#endif
pub const EV_TAUNT_GUARDBASE: entity_event_t = 81;
///#endif
pub const EV_TAUNT_PATROL: entity_event_t = 82;
pub type entity_event_t = c_int;
pub const GTS_RED_CAPTURE: global_team_sound_t = 0;
pub const GTS_BLUE_CAPTURE: global_team_sound_t = 1;
pub const GTS_RED_RETURN: global_team_sound_t = 2;
pub const GTS_BLUE_RETURN: global_team_sound_t = 3;
pub const GTS_RED_TAKEN: global_team_sound_t = 4;
pub const GTS_BLUE_TAKEN: global_team_sound_t = 5;
pub const GTS_REDOBELISK_ATTACKED: global_team_sound_t = 6;
pub const GTS_BLUEOBELISK_ATTACKED: global_team_sound_t = 7;
pub const GTS_REDTEAM_SCORED: global_team_sound_t = 8;
pub const GTS_BLUETEAM_SCORED: global_team_sound_t = 9;
pub const GTS_REDTEAM_TOOK_LEAD: global_team_sound_t = 10;
pub const GTS_BLUETEAM_TOOK_LEAD: global_team_sound_t = 11;
pub const GTS_TEAMS_ARE_TIED: global_team_sound_t = 12;
pub const GTS_KAMIKAZE: global_team_sound_t = 13;
pub type global_team_sound_t = c_int;
pub const BOTH_DEATH1: animNumber_t = 0;
pub const BOTH_DEAD1: animNumber_t = 1;
pub const BOTH_DEATH2: animNumber_t = 2;
pub const BOTH_DEAD2: animNumber_t = 3;
pub const BOTH_DEATH3: animNumber_t = 4;
pub const BOTH_DEAD3: animNumber_t = 5;
pub const TORSO_GESTURE: animNumber_t = 6;
pub const TORSO_ATTACK: animNumber_t = 7;
pub const TORSO_ATTACK2: animNumber_t = 8;
pub const TORSO_DROP: animNumber_t = 9;
pub const TORSO_RAISE: animNumber_t = 10;
pub const TORSO_STAND: animNumber_t = 11;
pub const TORSO_STAND2: animNumber_t = 12;
pub const LEGS_WALKCR: animNumber_t = 13;
pub const LEGS_WALK: animNumber_t = 14;
pub const LEGS_RUN: animNumber_t = 15;
pub const LEGS_BACK: animNumber_t = 16;
pub const LEGS_SWIM: animNumber_t = 17;
pub const LEGS_JUMP: animNumber_t = 18;
pub const LEGS_LAND: animNumber_t = 19;
pub const LEGS_JUMPB: animNumber_t = 20;
pub const LEGS_LANDB: animNumber_t = 21;
pub const LEGS_IDLE: animNumber_t = 22;
pub const LEGS_IDLECR: animNumber_t = 23;
pub const LEGS_TURN: animNumber_t = 24;
pub const TORSO_GETFLAG: animNumber_t = 25;
pub const TORSO_GUARDBASE: animNumber_t = 26;
pub const TORSO_PATROL: animNumber_t = 27;
pub const TORSO_FOLLOWME: animNumber_t = 28;
pub const TORSO_AFFIRMATIVE: animNumber_t = 29;
pub const TORSO_NEGATIVE: animNumber_t = 30;
pub const MAX_ANIMATIONS: animNumber_t = 31;
pub const LEGS_BACKCR: animNumber_t = 32;
pub const LEGS_BACKWALK: animNumber_t = 33;
pub const FLAG_RUN: animNumber_t = 34;
pub const FLAG_STAND: animNumber_t = 35;
pub const FLAG_STAND2RUN: animNumber_t = 36;
pub const MAX_TOTALANIMATIONS: animNumber_t = 37;
/// animations
pub type animNumber_t = c_int;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct animation_s {
    pub firstFrame: c_int,
    pub numFrames: c_int,
    /// 0 to numFrames
    pub loopFrames: c_int,
    /// msec between frames
    pub frameLerp: c_int,
    /// msec to get to first frame
    pub initialLerp: c_int,
    /// true if animation is reversed
    pub reversed: c_int,
    /// true if animation should flipflop back to base
    pub flipflop: c_int,
}
pub type animation_t = animation_s;
pub const TEAM_FREE: team_t = 0;
pub const TEAM_RED: team_t = 1;
pub const TEAM_BLUE: team_t = 2;
pub const TEAM_SPECTATOR: team_t = 3;
pub const TEAM_NUM_TEAMS: team_t = 4;
pub type team_t = c_int;
pub const TEAMTASK_NONE: teamtask_t = 0;
pub const TEAMTASK_OFFENSE: teamtask_t = 1;
pub const TEAMTASK_DEFENSE: teamtask_t = 2;
pub const TEAMTASK_PATROL: teamtask_t = 3;
pub const TEAMTASK_FOLLOW: teamtask_t = 4;
pub const TEAMTASK_RETRIEVE: teamtask_t = 5;
pub const TEAMTASK_ESCORT: teamtask_t = 6;
pub const TEAMTASK_CAMP: teamtask_t = 7;
///team task
pub type teamtask_t = c_int;
pub const MOD_UNKNOWN: meansOfDeath_t = 0;
pub const MOD_SHOTGUN: meansOfDeath_t = 1;
pub const MOD_GAUNTLET: meansOfDeath_t = 2;
pub const MOD_MACHINEGUN: meansOfDeath_t = 3;
pub const MOD_GRENADE: meansOfDeath_t = 4;
pub const MOD_GRENADE_SPLASH: meansOfDeath_t = 5;
pub const MOD_ROCKET: meansOfDeath_t = 6;
pub const MOD_ROCKET_SPLASH: meansOfDeath_t = 7;
pub const MOD_PLASMA: meansOfDeath_t = 8;
pub const MOD_PLASMA_SPLASH: meansOfDeath_t = 9;
pub const MOD_RAILGUN: meansOfDeath_t = 10;
pub const MOD_LIGHTNING: meansOfDeath_t = 11;
pub const MOD_BFG: meansOfDeath_t = 12;
pub const MOD_BFG_SPLASH: meansOfDeath_t = 13;
pub const MOD_WATER: meansOfDeath_t = 14;
pub const MOD_SLIME: meansOfDeath_t = 15;
pub const MOD_LAVA: meansOfDeath_t = 16;
pub const MOD_CRUSH: meansOfDeath_t = 17;
pub const MOD_TELEFRAG: meansOfDeath_t = 18;
pub const MOD_FALLING: meansOfDeath_t = 19;
pub const MOD_SUICIDE: meansOfDeath_t = 20;
pub const MOD_TARGET_LASER: meansOfDeath_t = 21;
pub const MOD_TRIGGER_HURT: meansOfDeath_t = 22;
#[cfg(not(missionpack))]
pub const MOD_GRAPPLE: meansOfDeath_t = 23;
#[cfg(missionpack)]
pub const MOD_NAIL: meansOfDeath_t = 23;
#[cfg(missionpack)]
pub const MOD_CHAINGUN: meansOfDeath_t = 24;
#[cfg(missionpack)]
pub const MOD_PROXIMITY_MINE: meansOfDeath_t = 25;
#[cfg(missionpack)]
pub const MOD_KAMIKAZE: meansOfDeath_t = 26;
#[cfg(missionpack)]
pub const MOD_JUICED: meansOfDeath_t = 27;
#[cfg(missionpack)]
pub const MOD_GRAPPLE: meansOfDeath_t = 28;
/// means of death
pub type meansOfDeath_t = c_int;
pub const IT_BAD: itemType_t = 0;
/// EFX: rotate + upscale + minlight
pub const IT_WEAPON: itemType_t = 1;
/// EFX: rotate
pub const IT_AMMO: itemType_t = 2;
/// EFX: rotate + minlight
pub const IT_ARMOR: itemType_t = 3;
/// EFX: static external sphere + rotating internal
pub const IT_HEALTH: itemType_t = 4;
/// instant on, timer based
pub const IT_POWERUP: itemType_t = 5;
/// single use, holdable item
pub const IT_HOLDABLE: itemType_t = 6;
/// EFX: rotate + bob
pub const IT_PERSISTANT_POWERUP: itemType_t = 7;
/// EFX: rotate + bob
pub const IT_TEAM: itemType_t = 8;
/// gitem_t->type
pub type itemType_t = c_int;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct gitem_s {
    /// spawning name
    pub classname: *mut c_char,
    pub pickup_sound: *mut c_char,
    pub world_model: [*mut c_char; 4usize],
    pub icon: *mut c_char,
    /// for printing on pickup
    pub pickup_name: *mut c_char,
    /// for ammo how much, or duration of powerup
    pub quantity: c_int,
    /// IT_* flags
    pub giType: itemType_t,
    pub giTag: c_int,
    /// string of all models and images this item will use
    pub precaches: *mut c_char,
    /// string of all sounds this item will use
    pub sounds: *mut c_char,
}
pub type gitem_t = gitem_s;
pub const ET_GENERAL: entityType_t = 0;
pub const ET_PLAYER: entityType_t = 1;
pub const ET_ITEM: entityType_t = 2;
pub const ET_MISSILE: entityType_t = 3;
pub const ET_MOVER: entityType_t = 4;
pub const ET_BEAM: entityType_t = 5;
pub const ET_PORTAL: entityType_t = 6;
pub const ET_SPEAKER: entityType_t = 7;
pub const ET_PUSH_TRIGGER: entityType_t = 8;
pub const ET_TELEPORT_TRIGGER: entityType_t = 9;
pub const ET_INVISIBLE: entityType_t = 10;
/// grapple hooked on wall
pub const ET_GRAPPLE: entityType_t = 11;
pub const ET_TEAM: entityType_t = 12;
/// any of the EV_* events can be added freestanding
pub const ET_EVENTS: entityType_t = 13;
///
/// entityState_t->eType
///
pub type entityType_t = c_int;
unsafe extern "C" {
    /// if a full pmove isn't done on the client, you can just update the angles
    pub fn PM_UpdateViewAngles(ps: *mut playerState_t, cmd: *const usercmd_t);
    pub fn Pmove(pmove: *mut pmove_t);
    /// included in both the game dll and the client
    pub static mut bg_itemlist: [gitem_t; 0usize];
    pub static mut bg_numItems: c_int;
    pub fn BG_FindItem(pickupName: *const c_char) -> *mut gitem_t;
    pub fn BG_FindItemForWeapon(weapon: weapon_t) -> *mut gitem_t;
    pub fn BG_FindItemForPowerup(pw: powerup_t) -> *mut gitem_t;
    pub fn BG_FindItemForHoldable(pw: holdable_t) -> *mut gitem_t;
    pub fn BG_CanItemBeGrabbed(
        gametype: c_int,
        ent: *const entityState_t,
        ps: *const playerState_t,
    ) -> qboolean;
    pub fn BG_EvaluateTrajectory(
        tr: *const trajectory_t,
        atTime: c_int,
        result: *mut vec_t,
    );
    pub fn BG_EvaluateTrajectoryDelta(
        tr: *const trajectory_t,
        atTime: c_int,
        result: *mut vec_t,
    );
    pub fn BG_AddPredictableEventToPlayerstate(
        newEvent: c_int,
        eventParm: c_int,
        ps: *mut playerState_t,
    );
    pub fn BG_TouchJumpPad(ps: *mut playerState_t, jumppad: *mut entityState_t);
    pub fn BG_PlayerStateToEntityState(
        ps: *mut playerState_t,
        s: *mut entityState_t,
        snap: qboolean,
    );
    pub fn BG_PlayerStateToEntityStateExtraPolate(
        ps: *mut playerState_t,
        s: *mut entityState_t,
        time: c_int,
        snap: qboolean,
    );
    pub fn BG_PlayerTouchesItem(
        ps: *mut playerState_t,
        item: *mut entityState_t,
        atTime: c_int,
    ) -> qboolean;
}
