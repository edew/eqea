//! g_local.h: generated from code/game/g_local.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's; rust/q3ref-game checks
//! them against the C. C enums are `c_int` constants. Functions are
//! `extern "C"` until their C file is ported: a port removes its functions
//! from the extern block. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const GAMEVERSION: &[u8; 7] = b"baseq3\0";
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
pub const SP_PODIUM_MODEL: &[u8; 37] = b"models/mapobjects/podium/podium4.md3\0";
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
/// this structure is cleared on each ClientSpawn(),
/// except for 'client->pers' and 'client->sess'
pub type gclient_t = gclient_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct gentity_s {
    /// communicated by server to clients
    pub s: entityState_t,
    /// shared by both the server system and game
    pub r: entityShared_t,
    /// NULL if not a client
    pub client: *mut gclient_s,
    pub inuse: qboolean,
    /// set in QuakeEd
    pub classname: *mut c_char,
    /// set in QuakeEd
    pub spawnflags: c_int,
    /// if true, FreeEntity will only unlink
    pub neverFree: qboolean,
    /// FL_* variables
    pub flags: c_int,
    pub model: *mut c_char,
    pub model2: *mut c_char,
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
    pub parent: *mut gentity_t,
    pub nextTrain: *mut gentity_t,
    pub prevTrain: *mut gentity_t,
    pub pos1: vec3_t,
    pub pos2: vec3_t,
    pub message: *mut c_char,
    /// body queue sinking, etc
    pub timestamp: c_int,
    /// set in editor, -1 = up, -2 = down
    pub angle: f32,
    pub target: *mut c_char,
    pub targetname: *mut c_char,
    pub team: *mut c_char,
    pub targetShaderName: *mut c_char,
    pub targetShaderNewName: *mut c_char,
    pub target_ent: *mut gentity_t,
    pub speed: f32,
    pub movedir: vec3_t,
    pub nextthink: c_int,
    pub think: Option<unsafe extern "C" fn(self_: *mut gentity_t)>,
    /// movers call this when hitting endpoint
    pub reached: Option<unsafe extern "C" fn(self_: *mut gentity_t)>,
    pub blocked:
        Option<unsafe extern "C" fn(self_: *mut gentity_t, other: *mut gentity_t)>,
    pub touch: Option<
        unsafe extern "C" fn(self_: *mut gentity_t, other: *mut gentity_t, trace: *mut trace_t),
    >,
    pub use_: Option<
        unsafe extern "C" fn(
            self_: *mut gentity_t,
            other: *mut gentity_t,
            activator: *mut gentity_t,
        ),
    >,
    pub pain: Option<
        unsafe extern "C" fn(
            self_: *mut gentity_t,
            attacker: *mut gentity_t,
            damage: c_int,
        ),
    >,
    pub die: Option<
        unsafe extern "C" fn(
            self_: *mut gentity_t,
            inflictor: *mut gentity_t,
            attacker: *mut gentity_t,
            damage: c_int,
            mod_: c_int,
        ),
    >,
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
    pub chain: *mut gentity_t,
    pub enemy: *mut gentity_t,
    pub activator: *mut gentity_t,
    /// next entity in team
    pub teamchain: *mut gentity_t,
    /// master of the team
    pub teammaster: *mut gentity_t,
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
    /// for bonus items
    pub item: *mut gitem_t,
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
    pub hook: *mut gentity_t,
    /// time the player switched teams
    pub switchTeamTime: c_int,
    /// timeResidual is used to handle events that happen every second
    /// like health / armor countdowns and regeneration
    pub timeResidual: c_int,
    #[cfg(missionpack)]
    pub persistantPowerup: *mut gentity_t,
    #[cfg(missionpack)]
    pub portalID: c_int,
    #[cfg(missionpack)]
    pub ammoTimes: [c_int; 14usize],
    #[cfg(missionpack)]
    pub invulnerabilityTime: c_int,
    pub areabits: *mut c_char,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct level_locals_t {
    /// [maxclients]
    pub clients: *mut gclient_s,
    pub gentities: *mut gentity_s,
    pub gentitySize: c_int,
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
    /// key / value pairs
    pub spawnVars: [[*mut c_char; 2usize]; 64usize],
    pub numSpawnVarChars: c_int,
    pub spawnVarChars: [c_char; 4096usize],
    /// intermission was qualified, but
    pub intermissionQueued: c_int,
    /// time the intermission was started
    pub intermissiontime: c_int,
    pub changemap: *mut c_char,
    /// at least one client wants to exit
    pub readyToExit: qboolean,
    pub exitTime: c_int,
    /// also used for spectator spawns
    pub intermission_origin: vec3_t,
    pub intermission_angle: vec3_t,
    /// target_locations get linked
    pub locationLinked: qboolean,
    /// head of the location list
    pub locationHead: *mut gentity_t,
    /// dead bodies
    pub bodyQueIndex: c_int,
    pub bodyQue: [*mut gentity_t; 8usize],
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
unsafe extern "C" {
    ///
    /// g_spawn.c
    ///
    pub fn G_SpawnString(
        key: *const c_char,
        defaultString: *const c_char,
        out: *mut *mut c_char,
    ) -> qboolean;
    /// spawn string returns a temporary reference, you must CopyString() if you want to keep it
    pub fn G_SpawnFloat(
        key: *const c_char,
        defaultString: *const c_char,
        out: *mut f32,
    ) -> qboolean;
    pub fn G_SpawnInt(
        key: *const c_char,
        defaultString: *const c_char,
        out: *mut c_int,
    ) -> qboolean;
    pub fn G_SpawnVector(
        key: *const c_char,
        defaultString: *const c_char,
        out: *mut f32,
    ) -> qboolean;
    pub fn G_SpawnEntitiesFromString();
    pub fn G_NewString(string: *const c_char) -> *mut c_char;
    ///
    /// g_cmds.c
    ///
    pub fn Cmd_Score_f(ent: *mut gentity_t);
    pub fn StopFollowing(ent: *mut gentity_t);
    pub fn BroadcastTeamChange(client: *mut gclient_t, oldTeam: c_int);
    pub fn SetTeam(ent: *mut gentity_t, s: *mut c_char);
    pub fn Cmd_FollowCycle_f(ent: *mut gentity_t, dir: c_int);
    ///
    /// g_items.c
    ///
    pub fn G_CheckTeamItems();
    pub fn G_RunItem(ent: *mut gentity_t);
    pub fn RespawnItem(ent: *mut gentity_t);
    pub fn UseHoldableItem(ent: *mut gentity_t);
    pub fn PrecacheItem(it: *mut gitem_t);
    pub fn Drop_Item(ent: *mut gentity_t, item: *mut gitem_t, angle: f32) -> *mut gentity_t;
    pub fn LaunchItem(
        item: *mut gitem_t,
        origin: *mut vec_t,
        velocity: *mut vec_t,
    ) -> *mut gentity_t;
    pub fn SetRespawn(ent: *mut gentity_t, delay: f32);
    pub fn G_SpawnItem(ent: *mut gentity_t, item: *mut gitem_t);
    pub fn FinishSpawningItem(ent: *mut gentity_t);
    pub fn Think_Weapon(ent: *mut gentity_t);
    pub fn ArmorIndex(ent: *mut gentity_t) -> c_int;
    pub fn Add_Ammo(ent: *mut gentity_t, weapon: c_int, count: c_int);
    pub fn Touch_Item(ent: *mut gentity_t, other: *mut gentity_t, trace: *mut trace_t);
    pub fn ClearRegisteredItems();
    pub fn RegisterItem(item: *mut gitem_t);
    pub fn SaveRegisteredItems();
    ///
    /// g_utils.c
    ///
    pub fn G_ModelIndex(name: *mut c_char) -> c_int;
    pub fn G_SoundIndex(name: *mut c_char) -> c_int;
    pub fn G_TeamCommand(team: team_t, cmd: *mut c_char);
    pub fn G_KillBox(ent: *mut gentity_t);
    pub fn G_Find(
        from: *mut gentity_t,
        fieldofs: c_int,
        match_: *const c_char,
    ) -> *mut gentity_t;
    pub fn G_PickTarget(targetname: *mut c_char) -> *mut gentity_t;
    pub fn G_UseTargets(ent: *mut gentity_t, activator: *mut gentity_t);
    pub fn G_SetMovedir(angles: *mut vec_t, movedir: *mut vec_t);
    pub fn G_InitGentity(e: *mut gentity_t);
    pub fn G_Spawn() -> *mut gentity_t;
    pub fn G_TempEntity(origin: *mut vec_t, event: c_int) -> *mut gentity_t;
    pub fn G_Sound(ent: *mut gentity_t, channel: c_int, soundIndex: c_int);
    pub fn G_FreeEntity(e: *mut gentity_t);
    pub fn G_EntitiesFree() -> qboolean;
    pub fn G_TouchTriggers(ent: *mut gentity_t);
    pub fn G_TouchSolids(ent: *mut gentity_t);
    pub fn tv(x: f32, y: f32, z: f32) -> *mut f32;
    pub fn vtos(v: *const vec_t) -> *mut c_char;
    pub fn vectoyaw(vec: *const vec_t) -> f32;
    pub fn G_AddPredictableEvent(
        ent: *mut gentity_t,
        event: c_int,
        eventParm: c_int,
    );
    pub fn G_AddEvent(ent: *mut gentity_t, event: c_int, eventParm: c_int);
    pub fn G_SetOrigin(ent: *mut gentity_t, origin: *mut vec_t);
    pub fn AddRemap(
        oldShader: *const c_char,
        newShader: *const c_char,
        timeOffset: f32,
    );
    pub fn BuildShaderStateConfig() -> *const c_char;
    ///
    /// g_combat.c
    ///
    pub fn CanDamage(targ: *mut gentity_t, origin: *mut vec_t) -> qboolean;
    pub fn G_Damage(
        targ: *mut gentity_t,
        inflictor: *mut gentity_t,
        attacker: *mut gentity_t,
        dir: *mut vec_t,
        point: *mut vec_t,
        damage: c_int,
        dflags: c_int,
        mod_: c_int,
    );
    pub fn G_RadiusDamage(
        origin: *mut vec_t,
        attacker: *mut gentity_t,
        damage: f32,
        radius: f32,
        ignore: *mut gentity_t,
        mod_: c_int,
    ) -> qboolean;
    pub fn G_InvulnerabilityEffect(
        targ: *mut gentity_t,
        dir: *mut vec_t,
        point: *mut vec_t,
        impactpoint: *mut vec_t,
        bouncedir: *mut vec_t,
    ) -> c_int;
    pub fn body_die(
        self_: *mut gentity_t,
        inflictor: *mut gentity_t,
        attacker: *mut gentity_t,
        damage: c_int,
        meansOfDeath: c_int,
    );
    pub fn TossClientItems(self_: *mut gentity_t);
    #[cfg(missionpack)]
    pub fn TossClientPersistantPowerups(self_: *mut gentity_t);
    pub fn TossClientCubes(self_: *mut gentity_t);
    ///
    /// g_missile.c
    ///
    pub fn G_RunMissile(ent: *mut gentity_t);
    pub fn fire_blaster(
        self_: *mut gentity_t,
        start: *mut vec_t,
        aimdir: *mut vec_t,
    ) -> *mut gentity_t;
    pub fn fire_plasma(
        self_: *mut gentity_t,
        start: *mut vec_t,
        aimdir: *mut vec_t,
    ) -> *mut gentity_t;
    pub fn fire_grenade(
        self_: *mut gentity_t,
        start: *mut vec_t,
        aimdir: *mut vec_t,
    ) -> *mut gentity_t;
    pub fn fire_rocket(self_: *mut gentity_t, start: *mut vec_t, dir: *mut vec_t)
        -> *mut gentity_t;
    pub fn fire_bfg(self_: *mut gentity_t, start: *mut vec_t, dir: *mut vec_t) -> *mut gentity_t;
    pub fn fire_grapple(
        self_: *mut gentity_t,
        start: *mut vec_t,
        dir: *mut vec_t,
    ) -> *mut gentity_t;
    #[cfg(missionpack)]
    pub fn fire_nail(
        self_: *mut gentity_t,
        start: *mut vec_t,
        forward: *mut vec_t,
        right: *mut vec_t,
        up: *mut vec_t,
    ) -> *mut gentity_t;
    #[cfg(missionpack)]
    pub fn fire_prox(
        self_: *mut gentity_t,
        start: *mut vec_t,
        aimdir: *mut vec_t,
    ) -> *mut gentity_t;
    ///
    /// g_mover.c
    ///
    pub fn G_RunMover(ent: *mut gentity_t);
    pub fn Touch_DoorTrigger(ent: *mut gentity_t, other: *mut gentity_t, trace: *mut trace_t);
    ///
    /// g_trigger.c
    ///
    pub fn trigger_teleporter_touch(
        self_: *mut gentity_t,
        other: *mut gentity_t,
        trace: *mut trace_t,
    );
    ///
    /// g_misc.c
    ///
    pub fn TeleportPlayer(player: *mut gentity_t, origin: *mut vec_t, angles: *mut vec_t);
    #[cfg(missionpack)]
    pub fn DropPortalSource(ent: *mut gentity_t);
    #[cfg(missionpack)]
    pub fn DropPortalDestination(ent: *mut gentity_t);
    ///
    /// g_weapon.c
    ///
    pub fn LogAccuracyHit(target: *mut gentity_t, attacker: *mut gentity_t) -> qboolean;
    pub fn CalcMuzzlePoint(
        ent: *mut gentity_t,
        forward: *mut vec_t,
        right: *mut vec_t,
        up: *mut vec_t,
        muzzlePoint: *mut vec_t,
    );
    pub fn SnapVectorTowards(v: *mut vec_t, to: *mut vec_t);
    pub fn CheckGauntletAttack(ent: *mut gentity_t) -> qboolean;
    pub fn Weapon_HookFree(ent: *mut gentity_t);
    pub fn Weapon_HookThink(ent: *mut gentity_t);
    ///
    /// g_client.c
    ///
    pub fn TeamCount(ignoreClientNum: c_int, team: c_int) -> team_t;
    pub fn TeamLeader(team: c_int) -> c_int;
    pub fn PickTeam(ignoreClientNum: c_int) -> team_t;
    pub fn SetClientViewAngle(ent: *mut gentity_t, angle: *mut vec_t);
    pub fn SelectSpawnPoint(
        avoidPoint: *mut vec_t,
        origin: *mut vec_t,
        angles: *mut vec_t,
    ) -> *mut gentity_t;
    pub fn CopyToBodyQue(ent: *mut gentity_t);
    pub fn respawn(ent: *mut gentity_t);
    pub fn BeginIntermission();
    pub fn InitClientPersistant(client: *mut gclient_t);
    pub fn InitClientResp(client: *mut gclient_t);
    pub fn InitBodyQue();
    pub fn ClientSpawn(ent: *mut gentity_t);
    pub fn player_die(
        self_: *mut gentity_t,
        inflictor: *mut gentity_t,
        attacker: *mut gentity_t,
        damage: c_int,
        mod_: c_int,
    );
    pub fn AddScore(ent: *mut gentity_t, origin: *mut vec_t, score: c_int);
    pub fn CalculateRanks();
    pub fn SpotWouldTelefrag(spot: *mut gentity_t) -> qboolean;
    ///
    /// g_svcmds.c
    ///
    pub fn ConsoleCommand() -> qboolean;
    pub fn G_ProcessIPBans();
    pub fn G_FilterPacket(from: *mut c_char) -> qboolean;
    ///
    /// g_weapon.c
    ///
    pub fn FireWeapon(ent: *mut gentity_t);
    #[cfg(missionpack)]
    pub fn G_StartKamikaze(ent: *mut gentity_t);
    ///
    /// p_hud.c
    ///
    pub fn MoveClientToIntermission(client: *mut gentity_t);
    pub fn G_SetStats(ent: *mut gentity_t);
    pub fn DeathmatchScoreboardMessage(client: *mut gentity_t);
    ///
    /// g_main.c
    ///
    pub fn FindIntermissionPoint();
    pub fn SetLeader(team: c_int, client: c_int);
    pub fn CheckTeamLeader(team: c_int);
    pub fn G_RunThink(ent: *mut gentity_t);
    pub fn G_LogPrintf(fmt: *const c_char, ...);
    pub fn SendScoreboardMessageToAllClients();
    pub fn G_Printf(fmt: *const c_char, ...);
    pub fn G_Error(fmt: *const c_char, ...);
    ///
    /// g_client.c
    ///
    pub fn ClientConnect(
        clientNum: c_int,
        firstTime: qboolean,
        isBot: qboolean,
    ) -> *mut c_char;
    pub fn ClientUserinfoChanged(clientNum: c_int);
    pub fn ClientDisconnect(clientNum: c_int);
    pub fn ClientBegin(clientNum: c_int);
    pub fn ClientCommand(clientNum: c_int);
    ///
    /// g_active.c
    ///
    pub fn ClientThink(clientNum: c_int);
    pub fn ClientEndFrame(ent: *mut gentity_t);
    pub fn G_RunClient(ent: *mut gentity_t);
    ///
    /// g_team.c
    ///
    pub fn OnSameTeam(ent1: *mut gentity_t, ent2: *mut gentity_t) -> qboolean;
    pub fn Team_CheckDroppedItem(dropped: *mut gentity_t);
    pub fn CheckObeliskAttack(obelisk: *mut gentity_t, attacker: *mut gentity_t) -> qboolean;
    ///
    /// g_mem.c
    ///
    pub fn G_Alloc(size: c_int) -> *mut c_void;
    pub fn G_InitMemory();
    pub fn Svcmd_GameMem_f();
    ///
    /// g_session.c
    ///
    pub fn G_ReadSessionData(client: *mut gclient_t);
    pub fn G_InitSessionData(client: *mut gclient_t, userinfo: *mut c_char);
    pub fn G_InitWorldSession();
    pub fn G_WriteSessionData();
    ///
    /// g_arenas.c
    ///
    pub fn UpdateTournamentInfo();
    pub fn SpawnModelsOnVictoryPads();
    pub fn Svcmd_AbortPodium_f();
    ///
    /// g_bot.c
    ///
    pub fn G_InitBots(restart: qboolean);
    pub fn G_GetBotInfoByNumber(num: c_int) -> *mut c_char;
    pub fn G_GetBotInfoByName(name: *const c_char) -> *mut c_char;
    pub fn G_CheckBotSpawn();
    pub fn G_RemoveQueuedBotBegin(clientNum: c_int);
    pub fn G_BotConnect(clientNum: c_int, restart: qboolean) -> qboolean;
    pub fn Svcmd_AddBot_f();
    pub fn Svcmd_BotList_f();
    pub fn BotInterbreedEndMatch();
    pub fn BotAISetup(restart: c_int) -> c_int;
    pub fn BotAIShutdown(restart: c_int) -> c_int;
    pub fn BotAILoadMap(restart: c_int) -> c_int;
    pub fn BotAISetupClient(
        client: c_int,
        settings: *mut bot_settings_s,
        restart: qboolean,
    ) -> c_int;
    pub fn BotAIShutdownClient(client: c_int, restart: qboolean) -> c_int;
    pub fn BotAIStartFrame(time: c_int) -> c_int;
    pub fn BotTestAAS(origin: *mut vec_t);
    pub static mut level: level_locals_t;
    pub static mut g_entities: [gentity_t; 1024usize];
    pub static mut g_gametype: vmCvar_t;
    pub static mut g_dedicated: vmCvar_t;
    pub static mut g_cheats: vmCvar_t;
    /// allow this many total, including spectators
    pub static mut g_maxclients: vmCvar_t;
    /// allow this many active
    pub static mut g_maxGameClients: vmCvar_t;
    pub static mut g_restarted: vmCvar_t;
    pub static mut g_dmflags: vmCvar_t;
    pub static mut g_fraglimit: vmCvar_t;
    pub static mut g_timelimit: vmCvar_t;
    pub static mut g_capturelimit: vmCvar_t;
    pub static mut g_friendlyFire: vmCvar_t;
    pub static mut g_password: vmCvar_t;
    pub static mut g_needpass: vmCvar_t;
    pub static mut g_gravity: vmCvar_t;
    pub static mut g_speed: vmCvar_t;
    pub static mut g_knockback: vmCvar_t;
    pub static mut g_quadfactor: vmCvar_t;
    pub static mut g_forcerespawn: vmCvar_t;
    pub static mut g_inactivity: vmCvar_t;
    pub static mut g_debugMove: vmCvar_t;
    pub static mut g_debugAlloc: vmCvar_t;
    pub static mut g_debugDamage: vmCvar_t;
    pub static mut g_weaponRespawn: vmCvar_t;
    pub static mut g_weaponTeamRespawn: vmCvar_t;
    pub static mut g_synchronousClients: vmCvar_t;
    pub static mut g_motd: vmCvar_t;
    pub static mut g_warmup: vmCvar_t;
    pub static mut g_doWarmup: vmCvar_t;
    pub static mut g_blood: vmCvar_t;
    pub static mut g_allowVote: vmCvar_t;
    pub static mut g_teamAutoJoin: vmCvar_t;
    pub static mut g_teamForceBalance: vmCvar_t;
    pub static mut g_banIPs: vmCvar_t;
    pub static mut g_filterBan: vmCvar_t;
    pub static mut g_obeliskHealth: vmCvar_t;
    pub static mut g_obeliskRegenPeriod: vmCvar_t;
    pub static mut g_obeliskRegenAmount: vmCvar_t;
    pub static mut g_obeliskRespawnDelay: vmCvar_t;
    pub static mut g_cubeTimeout: vmCvar_t;
    pub static mut g_redteam: vmCvar_t;
    pub static mut g_blueteam: vmCvar_t;
    pub static mut g_smoothClients: vmCvar_t;
    pub static mut pmove_fixed: vmCvar_t;
    pub static mut pmove_msec: vmCvar_t;
    pub static mut g_rankings: vmCvar_t;
    pub static mut g_enableDust: vmCvar_t;
    pub static mut g_enableBreath: vmCvar_t;
    pub static mut g_singlePlayer: vmCvar_t;
    pub static mut g_proxMineTimeout: vmCvar_t;
}
