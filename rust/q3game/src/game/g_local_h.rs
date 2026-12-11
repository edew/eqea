//! g_local.h: generated from code/game/g_local.h with bindgen 0.73 (once, then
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

pub const GAMEVERSION: &CStr = c"baseq3";
pub const BODY_QUEUE_SIZE: i32 = 8;
pub const INFINITE: i32 = 1000000;
pub const FRAMETIME: i32 = 100;
pub const CARNAGE_REWARD_TIME: i32 = 3000;
pub const REWARD_SPRITE_TIME: i32 = 2000;
pub const INTERMISSION_DELAY_TIME: i32 = 1000;
pub const SP_INTERMISSION_DELAY_TIME: i32 = 5000;
pub const FL_GODMODE: i32 = 16;
pub const FL_NOTARGET: i32 = 32;
pub const FL_TEAMSLAVE: i32 = 1024;
pub const FL_NO_KNOCKBACK: i32 = 2048;
pub const FL_DROPPED_ITEM: i32 = 4096;
pub const FL_NO_BOTS: i32 = 8192;
pub const FL_NO_HUMANS: i32 = 16384;
pub const FL_FORCE_GESTURE: i32 = 32768;
pub const SP_PODIUM_MODEL: &CStr = c"models/mapobjects/podium/podium4.md3";
pub const FOLLOW_ACTIVE1: i32 = -1;
pub const FOLLOW_ACTIVE2: i32 = -2;
pub const MAX_NETNAME: i32 = 36;
pub const MAX_VOTE_COUNT: i32 = 3;
pub const MAX_SPAWN_VARS: i32 = 64;
pub const MAX_SPAWN_VARS_CHARS: i32 = 4096;
pub const DAMAGE_RADIUS: i32 = 1;
pub const DAMAGE_NO_ARMOR: i32 = 2;
pub const DAMAGE_NO_KNOCKBACK: i32 = 4;
pub const DAMAGE_NO_PROTECTION: i32 = 8;
#[cfg(missionpack)]
pub const DAMAGE_NO_TEAM_PROTECTION: i32 = 16;
pub const MAX_FILEPATH: i32 = 144;
pub const MOVER_POS1: moverState_t = 0;
pub const MOVER_POS2: moverState_t = 1;
pub const MOVER_1TO2: moverState_t = 2;
pub const MOVER_2TO1: moverState_t = 3;
/// movers are things like doors, plats, buttons, etc
pub type moverState_t = c_int;
///============================================================================
pub type gentity_t = gentity_s;

/// An entity: its index in `g.ents` (g_entities), == its `s.number`; a C
/// `gentity_t *` parameter or return. NULL is `Option<EntNum>`'s None.
pub type EntNum = usize;

/// A nullable link stored in a struct (entity, client or item: the C's
/// pointers): 0 is none (so a cleared struct links to none), n + 1 is n.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub struct EntIdx(u32);

/// gentity_t.client: an index in `g.clients`, nullable
pub type ClientIdx = EntIdx;
/// gentity_t.item: an index in bg_itemlist, nullable
pub type ItemIdx = EntIdx;

impl EntIdx {
    pub const NONE: EntIdx = EntIdx(0);

    /// The link to `n`
    #[inline(always)]
    pub const fn some(n: usize) -> EntIdx {
        EntIdx(n as u32 + 1)
    }

    /// The link to `n`, or none
    #[inline(always)]
    pub const fn of(n: Option<usize>) -> EntIdx {
        match n {
            Some(n) => EntIdx::some(n),
            None => EntIdx::NONE,
        }
    }

    /// What it links to (None for NULL)
    #[inline(always)]
    pub const fn get(self) -> Option<usize> {
        if self.0 == 0 {
            None
        } else {
            Some(self.0 as usize - 1)
        }
    }

    /// What it links to; panics on none (where the C dereferenced it)
    #[inline(always)]
    #[track_caller]
    pub fn n(self) -> usize {
        self.get().expect("NULL entity/client link")
    }

    #[inline(always)]
    pub const fn is_none(self) -> bool {
        self.0 == 0
    }

    #[inline(always)]
    pub const fn is_some(self) -> bool {
        self.0 != 0
    }
}

impl From<Option<usize>> for EntIdx {
    fn from(n: Option<usize>) -> EntIdx {
        EntIdx::of(n)
    }
}

/// this structure is cleared on each ClientSpawn(),
/// except for 'client->pers' and 'client->sess'
pub type gclient_t = gclient_s;
/// The server reads the sharedEntity_t prefix (s, r) through the pointer
/// trap_LocateGameData gives it: #[repr(C)], s and r first.
#[repr(C)]
#[derive(Copy, Clone)]
pub struct gentity_s {
    /// communicated by server to clients
    pub s: entityState_t,
    /// shared by both the server system and game
    pub r: entityShared_t,
    /// NULL if not a client
    pub client: ClientIdx,
    pub inuse: qboolean,
    /// set in QuakeEd
    pub classname: Option<&'static CStr>,
    /// set in QuakeEd
    pub spawnflags: c_int,
    /// if true, FreeEntity will only unlink
    pub neverFree: qboolean,
    /// FL_* variables
    pub flags: c_int,
    pub model: Option<&'static CStr>,
    pub model2: Option<&'static CStr>,
    /// level.time when the object was freed
    pub freetime: c_int,
    /// events will be cleared EVENT_VALID_MSEC after set
    pub eventTime: c_int,
    pub freeAfterEvent: qboolean,
    pub unlinkAfterEvent: qboolean,
    /// if true, it can be pushed by movers and fall off edges
    pub physicsObject: qboolean,
    /// 1.0 = continuous bounce, 0.0 = no bounce
    pub physicsBounce: f32,
    /// brushes with this content value will be collided against
    pub clipmask: c_int,
    /// movers
    pub moverState: moverState_t,
    pub soundPos1: c_int,
    pub sound1to2: c_int,
    pub sound2to1: c_int,
    pub soundPos2: c_int,
    pub soundLoop: c_int,
    pub parent: EntIdx,
    pub nextTrain: EntIdx,
    pub prevTrain: EntIdx,
    pub pos1: vec3_t,
    pub pos2: vec3_t,
    pub message: Option<&'static CStr>,
    /// body queue sinking, etc
    pub timestamp: c_int,
    /// set in editor, -1 = up, -2 = down
    pub angle: f32,
    pub target: Option<&'static CStr>,
    pub targetname: Option<&'static CStr>,
    pub team: Option<&'static CStr>,
    pub targetShaderName: Option<&'static CStr>,
    pub targetShaderNewName: Option<&'static CStr>,
    pub target_ent: EntIdx,
    pub speed: f32,
    pub movedir: vec3_t,
    pub nextthink: c_int,
    // The callbacks: entities by number. A NULL the C passes is None
    // (touch's trace, use's activator); inflictor/attacker are never NULL.
    pub think: Option<fn(self_: EntNum, g: &mut Game)>,
    /// movers call this when hitting endpoint
    pub reached: Option<fn(self_: EntNum, g: &mut Game)>,
    pub blocked: Option<fn(self_: EntNum, other: EntNum, g: &mut Game)>,
    pub touch: Option<fn(self_: EntNum, other: EntNum, trace: Option<&trace_t>, g: &mut Game)>,
    pub use_: Option<fn(self_: EntNum, other: EntNum, activator: Option<EntNum>, g: &mut Game)>,
    pub pain: Option<fn(self_: EntNum, attacker: EntNum, damage: c_int, g: &mut Game)>,
    pub die: Option<fn(self_: EntNum, inflictor: EntNum, attacker: EntNum, damage: c_int, mod_: c_int, g: &mut Game)>,
    pub pain_debounce_time: c_int,
    /// wind tunnel
    pub fly_sound_debounce_time: c_int,
    pub last_move_time: c_int,
    pub health: c_int,
    pub takedamage: qboolean,
    pub damage: c_int,
    /// quad will increase this without increasing radius
    pub splashDamage: c_int,
    pub splashRadius: c_int,
    pub methodOfDeath: c_int,
    pub splashMethodOfDeath: c_int,
    pub count: c_int,
    pub chain: EntIdx,
    pub enemy: EntIdx,
    pub activator: EntIdx,
    /// next entity in team
    pub teamchain: EntIdx,
    /// master of the team
    pub teammaster: EntIdx,
    #[cfg(missionpack)]
    pub kamikazeTime: c_int,
    #[cfg(missionpack)]
    pub kamikazeShockTime: c_int,
    pub watertype: c_int,
    pub waterlevel: c_int,
    pub noise_index: c_int,
    /// timing variables
    pub wait: f32,
    pub random: f32,
    /// for bonus items: an index in bg_itemlist
    pub item: ItemIdx,
}
pub const CON_DISCONNECTED: clientConnected_t = 0;
pub const CON_CONNECTING: clientConnected_t = 1;
pub const CON_CONNECTED: clientConnected_t = 2;
pub type clientConnected_t = c_int;
pub const SPECTATOR_NOT: spectatorState_t = 0;
pub const SPECTATOR_FREE: spectatorState_t = 1;
pub const SPECTATOR_FOLLOW: spectatorState_t = 2;
pub const SPECTATOR_SCOREBOARD: spectatorState_t = 3;
pub type spectatorState_t = c_int;
/// Beginning a team game, spawn at base
pub const TEAM_BEGIN: playerTeamStateState_t = 0;
/// Now actively playing
pub const TEAM_ACTIVE: playerTeamStateState_t = 1;
pub type playerTeamStateState_t = c_int;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct playerTeamState_t {
    pub state: playerTeamStateState_t,
    pub location: c_int,
    pub captures: c_int,
    pub basedefense: c_int,
    pub carrierdefense: c_int,
    pub flagrecovery: c_int,
    pub fragcarrier: c_int,
    pub assists: c_int,
    pub lasthurtcarrier: f32,
    pub lastreturnedflag: f32,
    pub flagsince: f32,
    pub lastfraggedcarrier: f32,
}
/// client data that stays across multiple levels or tournament restarts
/// this is achieved by writing all the data to cvar strings at game shutdown
/// time and reading them back at connection time.  Anything added here
/// MUST be dealt with in G_InitSessionData() / G_ReadSessionData() / G_WriteSessionData()
#[repr(C)]
#[derive(Copy, Clone)]
pub struct clientSession_t {
    pub sessionTeam: team_t,
    /// for determining next-in-line to play
    pub spectatorTime: c_int,
    pub spectatorState: spectatorState_t,
    /// for chasecam and follow mode
    pub spectatorClient: c_int,
    /// tournament stats
    pub wins: c_int,
    /// tournament stats
    pub losses: c_int,
    /// true when this client is a team leader
    pub teamLeader: qboolean,
}
/// client data that stays across multiple respawns, but is cleared
/// on each level change or team change at ClientBegin()
#[repr(C)]
#[derive(Copy, Clone)]
pub struct clientPersistant_t {
    pub connected: clientConnected_t,
    /// we would lose angles if not persistant
    pub cmd: usercmd_t,
    /// true if "ip" info key is "localhost"
    pub localClient: qboolean,
    /// the first spawn should be at a cool location
    pub initialSpawn: qboolean,
    /// based on cg_predictItems userinfo
    pub predictItemPickup: qboolean,
    pub pmoveFixed: qboolean,
    pub netname: [c_char; 36usize],
    /// for handicapping
    pub maxHealth: c_int,
    /// level.time the client entered the game
    pub enterTime: c_int,
    /// status in teamplay games
    pub teamState: playerTeamState_t,
    /// to prevent people from constantly calling votes
    pub voteCount: c_int,
    /// to prevent people from constantly calling votes
    pub teamVoteCount: c_int,
    /// send team overlay updates?
    pub teamInfo: qboolean,
}
/// this structure is cleared on each ClientSpawn(),
/// except for 'client->pers' and 'client->sess'
/// The server reads `ps` through trap_LocateGameData's pointer: first.
#[repr(C)]
#[derive(Copy, Clone)]
pub struct gclient_s {
    /// communicated by server to clients
    pub ps: playerState_t,
    /// the rest of the structure is private to game
    pub pers: clientPersistant_t,
    pub sess: clientSession_t,
    /// wishes to leave the intermission
    pub readyToExit: qboolean,
    pub noclip: qboolean,
    /// level.time of last usercmd_t, for EF_CONNECTION
    pub lastCmdTime: c_int,
    /// we can't just use pers.lastCommand.time, because
    /// of the g_sycronousclients case
    pub buttons: c_int,
    pub oldbuttons: c_int,
    pub latched_buttons: c_int,
    pub oldOrigin: vec3_t,
    /// damage absorbed by armor
    pub damage_armor: c_int,
    /// damage taken out of health
    pub damage_blood: c_int,
    /// impact damage
    pub damage_knockback: c_int,
    /// origin for vector calculation
    pub damage_from: vec3_t,
    /// if true, don't use the damage_from vector
    pub damage_fromWorld: qboolean,
    /// for "impressive" reward sound
    pub accurateCount: c_int,
    /// total number of shots
    pub accuracy_shots: c_int,
    /// total number of hits
    pub accuracy_hits: c_int,
    /// last client that this client killed
    pub lastkilled_client: c_int,
    /// last client that damaged this client
    pub lasthurt_client: c_int,
    /// type of damage the client did
    pub lasthurt_mod: c_int,
    /// can respawn when time > this, force after g_forcerespwan
    pub respawnTime: c_int,
    /// kick players when time > this
    pub inactivityTime: c_int,
    /// qtrue if the five seoond warning has been given
    pub inactivityWarning: qboolean,
    /// clear the EF_AWARD_IMPRESSIVE, etc when time > this
    pub rewardTime: c_int,
    pub airOutTime: c_int,
    /// for multiple kill rewards
    pub lastKillTime: c_int,
    /// used for hook
    pub fireHeld: qboolean,
    /// grapple hook if out
    pub hook: EntIdx,
    /// time the player switched teams
    pub switchTeamTime: c_int,
    /// timeResidual is used to handle events that happen every second
    /// like health / armor countdowns and regeneration
    pub timeResidual: c_int,
    #[cfg(missionpack)]
    pub persistantPowerup: EntIdx,
    #[cfg(missionpack)]
    pub portalID: c_int,
    #[cfg(missionpack)]
    pub ammoTimes: [c_int; 14usize],
    #[cfg(missionpack)]
    pub invulnerabilityTime: c_int,
}
#[derive(Copy, Clone)]
pub struct level_locals_t {
    // level.clients and level.gentities are g.clients and g.ents
    /// current number, <= MAX_GENTITIES
    pub num_entities: c_int,
    /// restart match at this time
    pub warmupTime: c_int,
    pub logFile: fileHandle_t,
    /// store latched cvars here that we want to get at often
    pub maxclients: c_int,
    pub framenum: c_int,
    /// in msec
    pub time: c_int,
    /// so movers can back up when blocked
    pub previousTime: c_int,
    /// level.time the map was started
    pub startTime: c_int,
    pub teamScores: [c_int; 4usize],
    /// last time of client team location update
    pub lastTeamLocationTime: c_int,
    /// don't use any old session data, because
    pub newSession: qboolean,
    /// waiting for a map_restart to fire
    pub restarted: qboolean,
    pub numConnectedClients: c_int,
    /// includes connecting clients
    pub numNonSpectatorClients: c_int,
    /// connected, non-spectators
    pub numPlayingClients: c_int,
    /// sorted by score
    pub sortedClients: [c_int; 64usize],
    /// clientNums for auto-follow spectators
    pub follow1: c_int,
    /// clientNums for auto-follow spectators
    pub follow2: c_int,
    /// sound index for standing in lava
    pub snd_fry: c_int,
    /// for detecting if g_warmup is changed
    pub warmupModificationCount: c_int,
    /// voting state
    pub voteString: [c_char; 1024usize],
    pub voteDisplayString: [c_char; 1024usize],
    /// level.time vote was called
    pub voteTime: c_int,
    /// time the vote is executed
    pub voteExecuteTime: c_int,
    pub voteYes: c_int,
    pub voteNo: c_int,
    /// set by CalculateRanks
    pub numVotingClients: c_int,
    /// team voting state
    pub teamVoteString: [[c_char; 1024usize]; 2usize],
    /// level.time vote was called
    pub teamVoteTime: [c_int; 2usize],
    pub teamVoteYes: [c_int; 2usize],
    pub teamVoteNo: [c_int; 2usize],
    /// set by CalculateRanks
    pub numteamVotingClients: [c_int; 2usize],
    /// the G_Spawn*() functions are valid
    pub spawning: qboolean,
    pub numSpawnVars: c_int,
    /// key / value pairs: offsets of the strings in spawnVarChars
    pub spawnVars: [[usize; 2usize]; 64usize],
    pub numSpawnVarChars: c_int,
    pub spawnVarChars: [c_char; 4096usize],
    /// intermission was qualified, but
    pub intermissionQueued: c_int,
    /// time the intermission was started
    pub intermissiontime: c_int,
    /// at least one client wants to exit
    pub readyToExit: qboolean,
    pub exitTime: c_int,
    /// also used for spectator spawns
    pub intermission_origin: vec3_t,
    pub intermission_angle: vec3_t,
    /// target_locations get linked
    pub locationLinked: qboolean,
    /// head of the location list
    pub locationHead: EntIdx,
    /// dead bodies
    pub bodyQueIndex: c_int,
    pub bodyQue: [EntIdx; 8usize],
    #[cfg(missionpack)]
    pub portalSequence: c_int,
}
///bot settings
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bot_settings_s {
    pub characterfile: [c_char; 144usize],
    pub skill: f32,
    pub team: [c_char; 144usize],
}
///bot settings
pub type bot_settings_t = bot_settings_s;

// all-zero is a valid (cleared) value: the C's memset(0)
q3zero::zeroable!(gentity_s);
q3zero::zeroable!(gclient_s);
q3zero::zeroable!(level_locals_t);
q3zero::zeroable!(playerTeamState_t);
q3zero::zeroable!(clientSession_t);
q3zero::zeroable!(clientPersistant_t);
q3zero::zeroable!(bot_settings_s);
// gentity_t begins with sharedEntity_t's fields (the server's view of it)
q3core::layout::prefix!(gentity_s: sharedEntity_t { s, r } client);
