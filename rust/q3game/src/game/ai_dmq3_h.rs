//! ai_dmq3.h: generated from code/game/ai_dmq3.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's; rust/q3ref-game checks
//! them against the C. C enums are `c_int` constants. Functions are
//! `extern "C"` until their C file is ported: a port removes its functions
//! from the extern block. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const CTF_FLAG_NONE: i32 = 0;
pub const CTF_FLAG_RED: i32 = 1;
pub const CTF_FLAG_BLUE: i32 = 2;
pub const CTF_SKIN_REDTEAM: &[u8; 4] = b"red\0";
pub const CTF_SKIN_BLUETEAM: &[u8; 5] = b"blue\0";
unsafe extern "C" {
    ///setup the deathmatch AI
    pub fn BotSetupDeathmatchAI();
    ///shutdown the deathmatch AI
    pub fn BotShutdownDeathmatchAI();
    ///let the bot live within it's deathmatch AI net
    pub fn BotDeathmatchAI(bs: *mut bot_state_t, thinktime: f32);
    ///free waypoints
    pub fn BotFreeWaypoints(wp: *mut bot_waypoint_t);
    ///choose a weapon
    pub fn BotChooseWeapon(bs: *mut bot_state_t);
    ///setup movement stuff
    pub fn BotSetupForMovement(bs: *mut bot_state_t);
    ///update the inventory
    pub fn BotUpdateInventory(bs: *mut bot_state_t);
    ///update the inventory during battle
    pub fn BotUpdateBattleInventory(bs: *mut bot_state_t, enemy: c_int);
    ///use holdable items during battle
    pub fn BotBattleUseItems(bs: *mut bot_state_t);
    ///return true if the bot is dead
    pub fn BotIsDead(bs: *mut bot_state_t) -> qboolean;
    ///returns true if the bot is in observer mode
    pub fn BotIsObserver(bs: *mut bot_state_t) -> qboolean;
    ///returns true if the bot is in the intermission
    pub fn BotIntermission(bs: *mut bot_state_t) -> qboolean;
    ///returns true if the bot is in lava or slime
    pub fn BotInLavaOrSlime(bs: *mut bot_state_t) -> qboolean;
    ///returns true if the entity is dead
    pub fn EntityIsDead(entinfo: *mut aas_entityinfo_t) -> qboolean;
    ///returns true if the entity is invisible
    pub fn EntityIsInvisible(entinfo: *mut aas_entityinfo_t) -> qboolean;
    ///returns true if the entity is shooting
    pub fn EntityIsShooting(entinfo: *mut aas_entityinfo_t) -> qboolean;
    ///returns true if this entity has the kamikaze
    #[cfg(missionpack)]
    pub fn EntityHasKamikaze(entinfo: *mut aas_entityinfo_t) -> qboolean;
    /// set a user info key/value pair
    pub fn BotSetUserInfo(
        bs: *mut bot_state_t,
        key: *mut c_char,
        value: *mut c_char,
    );
    /// set the team status (offense, defense etc.)
    pub fn BotSetTeamStatus(bs: *mut bot_state_t);
    ///returns the name of the client
    pub fn ClientName(
        client: c_int,
        name: *mut c_char,
        size: c_int,
    ) -> *mut c_char;
    ///returns an simplyfied client name
    pub fn EasyClientName(
        client: c_int,
        name: *mut c_char,
        size: c_int,
    ) -> *mut c_char;
    ///returns the skin used by the client
    pub fn ClientSkin(
        client: c_int,
        skin: *mut c_char,
        size: c_int,
    ) -> *mut c_char;
    /// returns the appropriate synonym context for the current game type and situation
    pub fn BotSynonymContext(bs: *mut bot_state_t) -> c_int;
    /// set last ordered task
    pub fn BotSetLastOrderedTask(bs: *mut bot_state_t) -> c_int;
    /// selection of goals for teamplay
    pub fn BotTeamGoals(bs: *mut bot_state_t, retreat: c_int);
    ///returns the aggression of the bot in the range [0, 100]
    pub fn BotAggression(bs: *mut bot_state_t) -> f32;
    ///returns how bad the bot feels
    pub fn BotFeelingBad(bs: *mut bot_state_t) -> f32;
    ///returns true if the bot wants to retreat
    pub fn BotWantsToRetreat(bs: *mut bot_state_t) -> c_int;
    ///returns true if the bot wants to chase
    pub fn BotWantsToChase(bs: *mut bot_state_t) -> c_int;
    ///returns true if the bot wants to help
    pub fn BotWantsToHelp(bs: *mut bot_state_t) -> c_int;
    ///returns true if the bot can and wants to rocketjump
    pub fn BotCanAndWantsToRocketJump(bs: *mut bot_state_t) -> c_int;
    /// returns true if the bot has a persistant powerup and a weapon
    pub fn BotHasPersistantPowerupAndWeapon(bs: *mut bot_state_t) -> c_int;
    ///returns true if the bot wants to and goes camping
    pub fn BotWantsToCamp(bs: *mut bot_state_t) -> c_int;
    ///the bot will perform attack movements
    pub fn BotAttackMove(bs: *mut bot_state_t, tfl: c_int) -> bot_moveresult_t;
    ///returns true if the bot and the entity are in the same team
    pub fn BotSameTeam(bs: *mut bot_state_t, entnum: c_int) -> c_int;
    ///returns true if teamplay is on
    pub fn TeamPlayIsOn() -> c_int;
    /// returns the client number of the team mate flag carrier (-1 if none)
    pub fn BotTeamFlagCarrier(bs: *mut bot_state_t) -> c_int;
    ///returns visible team mate flag carrier if available
    pub fn BotTeamFlagCarrierVisible(bs: *mut bot_state_t) -> c_int;
    ///returns visible enemy flag carrier if available
    pub fn BotEnemyFlagCarrierVisible(bs: *mut bot_state_t) -> c_int;
    ///get the number of visible teammates and enemies
    pub fn BotVisibleTeamMatesAndEnemies(
        bs: *mut bot_state_t,
        teammates: *mut c_int,
        enemies: *mut c_int,
        range: f32,
    );
    ///returns true if within the field of vision for the given angles
    pub fn InFieldOfVision(viewangles: *mut vec_t, fov: f32, angles: *mut vec_t) -> qboolean;
    ///returns true and sets the .enemy field when an enemy is found
    pub fn BotFindEnemy(bs: *mut bot_state_t, curenemy: c_int) -> c_int;
    ///returns a roam goal
    pub fn BotRoamGoal(bs: *mut bot_state_t, goal: *mut vec_t);
    ///returns entity visibility in the range [0, 1]
    pub fn BotEntityVisible(
        viewer: c_int,
        eye: *mut vec_t,
        viewangles: *mut vec_t,
        fov: f32,
        ent: c_int,
    ) -> f32;
    ///the bot will aim at the current enemy
    pub fn BotAimAtEnemy(bs: *mut bot_state_t);
    ///check if the bot should attack
    pub fn BotCheckAttack(bs: *mut bot_state_t);
    ///AI when the bot is blocked
    pub fn BotAIBlocked(
        bs: *mut bot_state_t,
        moveresult: *mut bot_moveresult_t,
        activate: c_int,
    );
    ///AI to predict obstacles
    pub fn BotAIPredictObstacles(bs: *mut bot_state_t, goal: *mut bot_goal_t) -> c_int;
    ///enable or disable the areas the blocking entity is in
    pub fn BotEnableActivateGoalAreas(
        activategoal: *mut bot_activategoal_t,
        enable: c_int,
    );
    ///pop an activate goal from the stack
    pub fn BotPopFromActivateGoalStack(bs: *mut bot_state_t) -> c_int;
    ///clear the activate goal stack
    pub fn BotClearActivateGoalStack(bs: *mut bot_state_t);
    ///returns the team the bot is in
    pub fn BotTeam(bs: *mut bot_state_t) -> c_int;
    ///retuns the opposite team of the bot
    pub fn BotOppositeTeam(bs: *mut bot_state_t) -> c_int;
    ///returns the flag the bot is carrying (CTFFLAG_?)
    pub fn BotCTFCarryingFlag(bs: *mut bot_state_t) -> c_int;
    ///remember the last ordered task
    pub fn BotRememberLastOrderedTask(bs: *mut bot_state_t);
    ///set ctf goals (defend base, get enemy flag) during seek
    pub fn BotCTFSeekGoals(bs: *mut bot_state_t);
    ///set ctf goals (defend base, get enemy flag) during retreat
    pub fn BotCTFRetreatGoals(bs: *mut bot_state_t);
    #[cfg(missionpack)]
    pub fn Bot1FCTFCarryingFlag(bs: *mut bot_state_t) -> c_int;
    #[cfg(missionpack)]
    pub fn BotHarvesterCarryingCubes(bs: *mut bot_state_t) -> c_int;
    #[cfg(missionpack)]
    pub fn Bot1FCTFSeekGoals(bs: *mut bot_state_t);
    #[cfg(missionpack)]
    pub fn Bot1FCTFRetreatGoals(bs: *mut bot_state_t);
    #[cfg(missionpack)]
    pub fn BotObeliskSeekGoals(bs: *mut bot_state_t);
    #[cfg(missionpack)]
    pub fn BotObeliskRetreatGoals(bs: *mut bot_state_t);
    #[cfg(missionpack)]
    pub fn BotGoHarvest(bs: *mut bot_state_t);
    #[cfg(missionpack)]
    pub fn BotHarvesterSeekGoals(bs: *mut bot_state_t);
    #[cfg(missionpack)]
    pub fn BotHarvesterRetreatGoals(bs: *mut bot_state_t);
    #[cfg(missionpack)]
    pub fn BotTeamCubeCarrierVisible(bs: *mut bot_state_t) -> c_int;
    #[cfg(missionpack)]
    pub fn BotEnemyCubeCarrierVisible(bs: *mut bot_state_t) -> c_int;
    ///get a random alternate route goal towards the given base
    pub fn BotGetAlternateRouteGoal(
        bs: *mut bot_state_t,
        base: c_int,
    ) -> c_int;
    ///returns either the alternate route goal or the given goal
    pub fn BotAlternateRoute(bs: *mut bot_state_t, goal: *mut bot_goal_t) -> *mut bot_goal_t;
    ///create a new waypoint
    pub fn BotCreateWayPoint(
        name: *mut c_char,
        origin: *mut vec_t,
        areanum: c_int,
    ) -> *mut bot_waypoint_t;
    ///find a waypoint with the given name
    pub fn BotFindWayPoint(
        waypoints: *mut bot_waypoint_t,
        name: *mut c_char,
    ) -> *mut bot_waypoint_t;
    ///strstr but case insensitive
    pub fn stristr(
        str_: *mut c_char,
        charset: *mut c_char,
    ) -> *mut c_char;
    ///returns the number of the client with the given name
    pub fn ClientFromName(name: *mut c_char) -> c_int;
    pub fn ClientOnSameTeamFromName(
        bs: *mut bot_state_t,
        name: *mut c_char,
    ) -> c_int;
    pub fn BotPointAreaNum(origin: *mut vec_t) -> c_int;
    pub fn BotMapScripts(bs: *mut bot_state_t);
    ///game type
    pub static mut gametype: c_int;
    ///maximum number of clients
    pub static mut maxclients: c_int;
    pub static mut bot_grapple: vmCvar_t;
    pub static mut bot_rocketjump: vmCvar_t;
    pub static mut bot_fastchat: vmCvar_t;
    pub static mut bot_nochat: vmCvar_t;
    pub static mut bot_testrchat: vmCvar_t;
    pub static mut bot_challenge: vmCvar_t;
    pub static mut ctf_redflag: bot_goal_t;
    pub static mut ctf_blueflag: bot_goal_t;
    #[cfg(missionpack)]
    pub static mut ctf_neutralflag: bot_goal_t;
    #[cfg(missionpack)]
    pub static mut redobelisk: bot_goal_t;
    #[cfg(missionpack)]
    pub static mut blueobelisk: bot_goal_t;
    #[cfg(missionpack)]
    pub static mut neutralobelisk: bot_goal_t;
}
