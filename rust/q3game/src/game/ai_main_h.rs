//! ai_main.h: generated from code/game/ai_main.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's; rust/q3ref-game checks
//! them against the C. C enums are `c_int` constants. Functions are
//! `extern "C"` until their C file is ported: a port removes its functions
//! from the extern block. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const BFL_STRAFERIGHT: i32 = 1;
pub const BFL_ATTACKED: i32 = 2;
pub const BFL_ATTACKJUMPED: i32 = 4;
pub const BFL_AIMATENEMY: i32 = 8;
pub const BFL_AVOIDRIGHT: i32 = 16;
pub const BFL_IDEALVIEWSET: i32 = 32;
pub const BFL_FIGHTSUICIDAL: i32 = 64;
pub const LTG_TEAMHELP: i32 = 1;
pub const LTG_TEAMACCOMPANY: i32 = 2;
pub const LTG_DEFENDKEYAREA: i32 = 3;
pub const LTG_GETFLAG: i32 = 4;
pub const LTG_RUSHBASE: i32 = 5;
pub const LTG_RETURNFLAG: i32 = 6;
pub const LTG_CAMP: i32 = 7;
pub const LTG_CAMPORDER: i32 = 8;
pub const LTG_PATROL: i32 = 9;
pub const LTG_GETITEM: i32 = 10;
pub const LTG_KILL: i32 = 11;
pub const LTG_HARVEST: i32 = 12;
pub const LTG_ATTACKENEMYBASE: i32 = 13;
pub const LTG_MAKELOVE_UNDER: i32 = 14;
pub const LTG_MAKELOVE_ONTOP: i32 = 15;
pub const TEAM_HELP_TIME: i32 = 60;
pub const TEAM_ACCOMPANY_TIME: i32 = 600;
pub const TEAM_DEFENDKEYAREA_TIME: i32 = 600;
pub const TEAM_CAMP_TIME: i32 = 600;
pub const TEAM_PATROL_TIME: i32 = 600;
pub const TEAM_LEAD_TIME: i32 = 600;
pub const TEAM_GETITEM_TIME: i32 = 60;
pub const TEAM_KILL_SOMEONE: i32 = 180;
pub const TEAM_ATTACKENEMYBASE_TIME: i32 = 600;
pub const TEAM_HARVEST_TIME: i32 = 120;
pub const CTF_GETFLAG_TIME: i32 = 600;
pub const CTF_RUSHBASE_TIME: i32 = 120;
pub const CTF_RETURNFLAG_TIME: i32 = 180;
pub const CTF_ROAM_TIME: i32 = 60;
pub const PATROL_LOOP: i32 = 1;
pub const PATROL_REVERSE: i32 = 2;
pub const PATROL_BACK: i32 = 4;
pub const TEAMTP_DEFENDER: i32 = 1;
pub const TEAMTP_ATTACKER: i32 = 2;
pub const CTFS_AGRESSIVE: i32 = 1;
pub const PRESENCE_NONE: i32 = 1;
pub const PRESENCE_NORMAL: i32 = 2;
pub const PRESENCE_CROUCH: i32 = 4;
pub const MAX_PROXMINES: i32 = 64;
pub const MAX_ACTIVATESTACK: i32 = 8;
pub const MAX_ACTIVATEAREAS: i32 = 32;
///check points
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bot_waypoint_s {
    pub inuse: c_int,
    pub name: [c_char; 32usize],
    pub goal: bot_goal_t,
    pub next: *mut bot_waypoint_s,
    pub prev: *mut bot_waypoint_s,
}
///check points
pub type bot_waypoint_t = bot_waypoint_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bot_activategoal_s {
    pub inuse: c_int,
    ///goal to activate (buttons etc.)
    pub goal: bot_goal_t,
    ///time to activate something
    pub time: f32,
    ///time starting to activate something
    pub start_time: f32,
    ///time the goal was used
    pub justused_time: f32,
    ///true if bot has to shoot to activate
    pub shoot: c_int,
    ///weapon to be used for activation
    pub weapon: c_int,
    ///target to shoot at to activate something
    pub target: vec3_t,
    ///origin of the blocking entity to activate
    pub origin: vec3_t,
    ///routing areas disabled by blocking entity
    pub areas: [c_int; 32usize],
    ///number of disabled routing areas
    pub numareas: c_int,
    ///true if the areas are disabled for the routing
    pub areasdisabled: c_int,
    ///next activate goal on stack
    pub next: *mut bot_activategoal_s,
}
pub type bot_activategoal_t = bot_activategoal_s;
///bot state
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bot_state_s {
    ///true if this state is used by a bot client
    pub inuse: c_int,
    ///residual for the bot thinks
    pub botthink_residual: c_int,
    ///client number of the bot
    pub client: c_int,
    ///entity number of the bot
    pub entitynum: c_int,
    ///current player state
    pub cur_ps: playerState_t,
    ///last ps flags
    pub last_eFlags: c_int,
    ///usercmd from last frame
    pub lastucmd: usercmd_t,
    ///last entity event time
    pub entityeventTime: [c_int; 1024usize],
    ///several bot settings
    pub settings: bot_settings_t,
    ///current AI node
    pub ainode:
        Option<unsafe extern "C" fn(bs: *mut bot_state_s) -> c_int>,
    ///time the bot thinks this frame
    pub thinktime: f32,
    ///origin of the bot
    pub origin: vec3_t,
    ///velocity of the bot
    pub velocity: vec3_t,
    ///presence type of the bot
    pub presencetype: c_int,
    ///eye coordinates of the bot
    pub eye: vec3_t,
    ///the number of the area the bot is in
    pub areanum: c_int,
    ///string with items amounts the bot has
    pub inventory: [c_int; 256usize],
    ///the travel flags the bot uses
    pub tfl: c_int,
    ///several flags
    pub flags: c_int,
    ///wait until respawned
    pub respawn_wait: c_int,
    ///health value previous frame
    pub lasthealth: c_int,
    ///last killed player
    pub lastkilledplayer: c_int,
    ///player that last killed this bot
    pub lastkilledby: c_int,
    ///the death type of the bot
    pub botdeathtype: c_int,
    ///the death type of the enemy
    pub enemydeathtype: c_int,
    ///true when the bot suicides
    pub botsuicide: c_int,
    ///true when the enemy of the bot suicides
    pub enemysuicide: c_int,
    ///true when the bot has just been setup
    pub setupcount: c_int,
    ///true when the map is being restarted
    pub map_restart: c_int,
    ///true when the bot used an enter game chat
    pub entergamechat: c_int,
    ///number of time this bot died
    pub num_deaths: c_int,
    ///number of kills of this bot
    pub num_kills: c_int,
    ///the revenge enemy
    pub revenge_enemy: c_int,
    ///number of kills the enemy made
    pub revenge_kills: c_int,
    ///health value the last frame
    pub lastframe_health: c_int,
    ///number of hits last frame
    pub lasthitcount: c_int,
    ///chat to all or team
    pub chatto: c_int,
    ///walker charactertic
    pub walker: f32,
    ///local bot time
    pub ltime: f32,
    ///time the bot entered the game
    pub entergame_time: f32,
    ///long term goal time
    pub ltg_time: f32,
    ///nearby goal time
    pub nbg_time: f32,
    ///time the bot takes to respawn
    pub respawn_time: f32,
    ///time the bot started a chat during respawn
    pub respawnchat_time: f32,
    ///time the bot will chase the enemy
    pub chase_time: f32,
    ///time the enemy was last visible
    pub enemyvisible_time: f32,
    ///time to check for nearby items
    pub check_time: f32,
    ///time the bot is standing still
    pub stand_time: f32,
    ///time the bot last selected a chat
    pub lastchat_time: f32,
    ///time to check for kamikaze usage
    pub kamikaze_time: f32,
    ///time to check for invulnerability usage
    pub invulnerability_time: f32,
    ///time to find enemy while standing
    pub standfindenemy_time: f32,
    ///time the bot is strafing in one dir
    pub attackstrafe_time: f32,
    ///time the bot will stop crouching
    pub attackcrouch_time: f32,
    ///time the bot chases during actual attack
    pub attackchase_time: f32,
    ///time the bot jumped during attack
    pub attackjump_time: f32,
    ///time before reacting to enemy
    pub enemysight_time: f32,
    ///time the enemy died
    pub enemydeath_time: f32,
    ///time the position and velocity of the enemy were stored
    pub enemyposition_time: f32,
    ///time away while defending
    pub defendaway_time: f32,
    ///max travel time away from defend area
    pub defendaway_range: f32,
    ///time away from rushing to the base
    pub rushbaseaway_time: f32,
    ///time away from attacking the enemy base
    pub attackaway_time: f32,
    ///time away from harvesting
    pub harvestaway_time: f32,
    ///time the bot is roaming in ctf
    pub ctfroam_time: f32,
    ///time the bot killed the enemy
    pub killedenemy_time: f32,
    ///time arrived (at companion)
    pub arrive_time: f32,
    ///last time the bot had air
    pub lastair_time: f32,
    ///last time the bot teleported
    pub teleport_time: f32,
    ///last time camped
    pub camp_time: f32,
    ///camp range
    pub camp_range: f32,
    ///time the bot started changing weapons
    pub weaponchange_time: f32,
    ///amount of time to wait
    pub firethrottlewait_time: f32,
    ///amount of time to shoot
    pub firethrottleshoot_time: f32,
    ///last time the bot was not blocked
    pub notblocked_time: f32,
    ///time blocked by an avoid spot
    pub blockedbyavoidspot_time: f32,
    ///last time the bot predicted obstacles
    pub predictobstacles_time: f32,
    ///last goal areanum the bot predicted obstacles for
    pub predictobstacles_goalareanum: c_int,
    pub aimtarget: vec3_t,
    ///enemy velocity 0.5 secs ago during battle
    pub enemyvelocity: vec3_t,
    ///enemy origin 0.5 secs ago during battle
    pub enemyorigin: vec3_t,
    ///kamikaze body
    pub kamikazebody: c_int,
    pub proxmines: [c_int; 64usize],
    pub numproxmines: c_int,
    ///the bot character
    pub character: c_int,
    ///move state of the bot
    pub ms: c_int,
    ///goal state of the bot
    pub gs: c_int,
    ///chat state of the bot
    pub cs: c_int,
    ///weapon state of the bot
    pub ws: c_int,
    ///enemy entity number
    pub enemy: c_int,
    ///last reachability area the enemy was in
    pub lastenemyareanum: c_int,
    ///last origin of the enemy in the reachability area
    pub lastenemyorigin: vec3_t,
    ///current weapon number
    pub weaponnum: c_int,
    ///current view angles
    pub viewangles: vec3_t,
    ///ideal view angles
    pub ideal_viewangles: vec3_t,
    pub viewanglespeed: vec3_t,
    ///long term goal type
    pub ltgtype: c_int,
    ///team mate involved in this team goal
    pub teammate: c_int,
    ///player who decided to go for this goal
    pub decisionmaker: c_int,
    ///true if ordered to do something
    pub ordered: c_int,
    ///time ordered to do something
    pub order_time: f32,
    ///time the bot made it's own decision
    pub owndecision_time: c_int,
    ///the team goal
    pub teamgoal: bot_goal_t,
    ///alternative route goal
    pub altroutegoal: bot_goal_t,
    ///time the bot reached the alt route goal
    pub reachedaltroutegoal_time: f32,
    ///time to message team mates what the bot is doing
    pub teammessage_time: f32,
    ///time to stop helping team mate
    pub teamgoal_time: f32,
    ///last time the team mate was NOT visible
    pub teammatevisible_time: f32,
    ///team task preference
    pub teamtaskpreference: c_int,
    /// last ordered team goal
    pub lastgoal_decisionmaker: c_int,
    pub lastgoal_ltgtype: c_int,
    pub lastgoal_teammate: c_int,
    pub lastgoal_teamgoal: bot_goal_t,
    ///team mate the bot is leading
    pub lead_teammate: c_int,
    ///team goal while leading
    pub lead_teamgoal: bot_goal_t,
    ///time leading someone
    pub lead_time: f32,
    ///last time the team mate was visible
    pub leadvisible_time: f32,
    ///last time a messaged was sent to the team mate
    pub leadmessage_time: f32,
    ///time backing up towards team mate
    pub leadbackup_time: f32,
    ///netname of the team leader
    pub teamleader: [c_char; 32usize],
    ///time asked for team leader
    pub askteamleader_time: f32,
    ///time the bot will become the team leader
    pub becometeamleader_time: f32,
    ///time to give team orders
    pub teamgiveorders_time: f32,
    ///last time a flag was captured
    pub lastflagcapture_time: f32,
    ///number of team mates
    pub numteammates: c_int,
    ///0 = at base, 1 = not at base
    pub redflagstatus: c_int,
    ///0 = at base, 1 = not at base
    pub blueflagstatus: c_int,
    ///0 = at base, 1 = our team has flag, 2 = enemy team has flag, 3 = enemy team dropped the flag
    pub neutralflagstatus: c_int,
    ///flag status changed
    pub flagstatuschanged: c_int,
    ///true if forced to give orders
    pub forceorders: c_int,
    ///team mate carrying the enemy flag
    pub flagcarrier: c_int,
    ///ctf strategy
    pub ctfstrategy: c_int,
    ///sub team name
    pub subteam: [c_char; 32usize],
    ///formation team mate intervening space
    pub formation_dist: f32,
    ///netname of the team mate the bot uses for relative positioning
    pub formation_teammate: [c_char; 16usize],
    ///angle relative to the formation team mate
    pub formation_angle: f32,
    ///the direction the formation is moving in
    pub formation_dir: vec3_t,
    ///origin the bot uses for relative positioning
    pub formation_origin: vec3_t,
    ///formation goal
    pub formation_goal: bot_goal_t,
    ///first activate goal on the stack
    pub activatestack: *mut bot_activategoal_t,
    ///activate goal heap
    pub activategoalheap: [bot_activategoal_t; 8usize],
    ///check points
    pub checkpoints: *mut bot_waypoint_t,
    ///patrol points
    pub patrolpoints: *mut bot_waypoint_t,
    ///current patrol point the bot is going for
    pub curpatrolpoint: *mut bot_waypoint_t,
    ///patrol flags
    pub patrolflags: c_int,
}
///bot state
pub type bot_state_t = bot_state_s;
unsafe extern "C" {
    ///resets the whole bot state
    pub fn BotResetState(bs: *mut bot_state_t);
    ///returns the number of bots in the game
    pub fn NumBots() -> c_int;
    ///returns info about the entity
    pub fn BotEntityInfo(entnum: c_int, info: *mut aas_entityinfo_t);
    pub static mut floattime: f32;
    /// from the game source
    pub fn BotAI_Print(type_: c_int, fmt: *mut c_char, ...);
    pub fn BotAI_BotInitialChat(bs: *mut bot_state_t, type_: *mut c_char, ...);
    pub fn BotAI_Trace(
        bsptrace: *mut bsp_trace_t,
        start: *mut vec_t,
        mins: *mut vec_t,
        maxs: *mut vec_t,
        end: *mut vec_t,
        passent: c_int,
        contentmask: c_int,
    );
    pub fn BotAI_GetClientState(
        clientNum: c_int,
        state: *mut playerState_t,
    ) -> c_int;
    pub fn BotAI_GetEntityState(
        entityNum: c_int,
        state: *mut entityState_t,
    ) -> c_int;
    pub fn BotAI_GetSnapshotEntity(
        clientNum: c_int,
        sequence: c_int,
        state: *mut entityState_t,
    ) -> c_int;
    pub fn BotTeamLeader(bs: *mut bot_state_t) -> c_int;
}
