//! ai_dmq3.c: the deathmatch bot brain (Quake3 bot AI). Setting up the
//! deathmatch AI (the bot cvars, the CTF flag and obelisk goals, the
//! highest BSP model index, the waypoint heap), the per-frame
//! BotDeathmatchAI (inventory, snapshot events, console messages, team AI,
//! the AI node loop), the team goals of CTF (and, in missionpack, one flag
//! CTF, obelisk and harvester), enemy selection and visibility, aiming and
//! the decision to fire, weapon choice, item pickup and holdable item use,
//! attack movement, camping and roaming, and the obstacle handling: the
//! activate goals for buttons, doors and triggers found through the BSP
//! entities, the activate goal stack, and the dynamic avoidance when
//! blocked.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
//!
//! Found in the C:
//! (The oracle's ub-patches 03, 06, 11 and 13 in rust/q3ref-game/ub-patches make
//! id's C do what the port does at the undefined reads and writes below.)
//! - EntityIsDead: when BotAI_GetClientState fails (the entity is not in
//!   use or has no client) the C reads its uninitialised playerState_t;
//!   here it is zeroed (pm_type PM_NORMAL, so "not dead").
//! - EasyClientName: `strcpy(name, ClientName(client, name, sizeof(name)))`
//!   copies the buffer onto itself (overlapping strcpy); the copy is
//!   skipped when ClientName returns the buffer.
//! - BotAttackMove and BotAimAtEnemy: the chase / prediction goal handed to
//!   trap_BotMoveToGoal and trap_BotPredictVisiblePosition has its
//!   iteminfo, number and flags uninitialised; zeroed here.
//! - BotAttackMove's moveresult is uninitialised in the C on the
//!   attack-chase path (before its memset), where trap_BotMoveToGoal sets
//!   it only in part and it is returned; zeroed here (ub-patch 11).
//! - BotWantsToCamp: trap_BotGetNextCampSpotGoal sets only the area,
//!   origin, entity number and bounds of the camp spot goal, so its
//!   number, flags and iteminfo are uninitialised in the C, and BotGoCamp
//!   copies them into bs->teamgoal (handed to trap_BotMoveToGoal); zeroed
//!   here (ub-patch 13).
//! - BotGetActivateGoal: at the tenth level of the target_relay /
//!   target_delay tree (i == 9) the C reads the relay's targetname into
//!   targetname[10] and stores the next entity in cur_entities[10], past
//!   both arrays (a cycle of relays gets there); here the name goes to a
//!   scratch buffer, the entity is not stored, and the loop ends as in the
//!   C (i == 10, returns 0).
//! - BotCheckConsoleMessages: `match.variables[MESSAGE].offset` is a
//!   (signed) char, so an offset of 128 or more points before the message;
//!   it is taken as unsigned here.
//! - BotDeathmatchAI: a NULL ainode would be called (a jump to address 0);
//!   it is a G_Error here (AIEnter_Seek_LTG sets one just before, so it
//!   cannot happen unless a node clears it).
//! - Kept as in the C: `if (!classname)` in BotGetActivateGoal tests an
//!   array (never true); the obelisk checks `bs->enemy !=
//!   redobelisk.entitynum || bs->enemy != blueobelisk.entitynum` in
//!   BotWantsToRetreat / BotWantsToChase are true unless both obelisks
//!   have the same entity number;
//!   BotSetEntityNumForGoal picks the entities whose classname does NOT
//!   match (inverted Q_stricmp); BotWantsToCamp indexes
//!   `inventory[INVENTORY_ROCKETS < 10]`, that is inventory[0];
//!   AREACONTENTS_MODELNUM is negative (0xFF << 24), so the model number
//!   shift is arithmetic as in the C; g_spSkill is defined here and only
//!   registered by BotSetupDeathmatchAI.

// The C's #ifdef MISSIONPACK leaves some variables and parameters unused
// or never reassigned in baseq3.
#![cfg_attr(not(missionpack), allow(unused_mut, unused_variables, unused_assignments))]

use super::*;

// bot_developer is ai_main.c's
extern "C" {
    static mut bot_developer: vmCvar_t;
}

/// `FloatTime()`: ai_main.h's macro for floattime
#[inline(always)]
unsafe fn FloatTime() -> f32 {
    floattime
}

/// `bs->ainode == node`
#[inline(always)]
unsafe fn ainode_is(bs: *mut bot_state_t, node: unsafe extern "C" fn(*mut bot_state_t) -> c_int) -> bool {
    match (*bs).ainode {
        Some(f) => f as usize == node as usize,
        None => false,
    }
}

// for the voice chats (ui/menudef.h)
const VOICECHAT_NO: *const c_char = c!("no"); // no, negative, etc.
const VOICECHAT_ONFOLLOW: *const c_char = c!("onfollow"); // I'm following
const VOICECHAT_IHAVEFLAG: *const c_char = c!("ihaveflag"); // I have the flag
#[cfg(missionpack)]
const VOICECHAT_WANTONDEFENSE: *const c_char = c!("wantondefense"); // I want to be on defense
#[cfg(missionpack)]
const VOICECHAT_WANTONOFFENSE: *const c_char = c!("wantonoffense"); // I want to be on offense

// from aasfile.h
const AREACONTENTS_MOVER: c_int = 1024;
const AREACONTENTS_MODELNUMSHIFT: c_int = 24;
const AREACONTENTS_MAXMODELNUM: c_int = 0xFF;
const AREACONTENTS_MODELNUM: c_int = AREACONTENTS_MAXMODELNUM << AREACONTENTS_MODELNUMSHIFT;

const IDEAL_ATTACKDIST: c_int = 140;

const MAX_WAYPOINTS: usize = 128;
//
#[no_mangle]
pub static mut botai_waypoints: [bot_waypoint_t; MAX_WAYPOINTS] = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut botai_freewaypoints: *mut bot_waypoint_t = null_mut();

//NOTE: not using a cvars which can be updated because the game should be reloaded anyway
#[no_mangle]
pub static mut gametype: c_int = 0; //game type
#[no_mangle]
pub static mut maxclients: c_int = 0; //maximum number of clients

#[no_mangle]
pub static mut bot_grapple: vmCvar_t = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut bot_rocketjump: vmCvar_t = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut bot_fastchat: vmCvar_t = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut bot_nochat: vmCvar_t = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut bot_testrchat: vmCvar_t = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut bot_challenge: vmCvar_t = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut bot_predictobstacles: vmCvar_t = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut g_spSkill: vmCvar_t = unsafe { core::mem::zeroed() };

#[no_mangle]
pub static mut lastteleport_origin: vec3_t = [0.0; 3]; //last teleport event origin
#[no_mangle]
pub static mut lastteleport_time: f32 = 0.0; //last teleport event time
#[no_mangle]
pub static mut max_bspmodelindex: c_int = 0; //maximum BSP model index

//CTF flag goals
#[no_mangle]
pub static mut ctf_redflag: bot_goal_t = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut ctf_blueflag: bot_goal_t = unsafe { core::mem::zeroed() };
#[cfg(missionpack)]
#[no_mangle]
pub static mut ctf_neutralflag: bot_goal_t = unsafe { core::mem::zeroed() };
#[cfg(missionpack)]
#[no_mangle]
pub static mut redobelisk: bot_goal_t = unsafe { core::mem::zeroed() };
#[cfg(missionpack)]
#[no_mangle]
pub static mut blueobelisk: bot_goal_t = unsafe { core::mem::zeroed() };
#[cfg(missionpack)]
#[no_mangle]
pub static mut neutralobelisk: bot_goal_t = unsafe { core::mem::zeroed() };

const MAX_ALTROUTEGOALS: usize = 32;

#[no_mangle]
pub static mut altroutegoals_setup: c_int = 0;
#[no_mangle]
pub static mut red_altroutegoals: [aas_altroutegoal_t; MAX_ALTROUTEGOALS] = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut red_numaltroutegoals: c_int = 0;
#[no_mangle]
pub static mut blue_altroutegoals: [aas_altroutegoal_t; MAX_ALTROUTEGOALS] = unsafe { core::mem::zeroed() };
#[no_mangle]
pub static mut blue_numaltroutegoals: c_int = 0;

/*
==================
BotSetUserInfo
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotSetUserInfo(bs: *mut bot_state_t, key: *mut c_char, value: *mut c_char) {
    let mut userinfo: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];

    trap_GetUserinfo((*bs).client, userinfo.as_mut_ptr(), size_of_val(&userinfo) as c_int);
    Info_SetValueForKey(userinfo.as_mut_ptr(), key, value);
    trap_SetUserinfo((*bs).client, userinfo.as_ptr());
    ClientUserinfoChanged((*bs).client);
}

/*
==================
BotCTFCarryingFlag
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotCTFCarryingFlag(bs: *mut bot_state_t) -> c_int {
    if gametype != GT_CTF {
        return CTF_FLAG_NONE;
    }

    if (*bs).inventory[INVENTORY_REDFLAG as usize] > 0 {
        return CTF_FLAG_RED;
    } else if (*bs).inventory[INVENTORY_BLUEFLAG as usize] > 0 {
        return CTF_FLAG_BLUE;
    }
    CTF_FLAG_NONE
}

/*
==================
BotTeam
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotTeam(bs: *mut bot_state_t) -> c_int {
    let mut info: [c_char; 1024] = [0; 1024];

    if (*bs).client < 0 || (*bs).client >= MAX_CLIENTS {
        //BotAI_Print(PRT_ERROR, "BotCTFTeam: client out of range\n");
        return qfalse;
    }
    trap_GetConfigstring(CS_PLAYERS + (*bs).client, info.as_mut_ptr(), size_of_val(&info) as c_int);
    //
    if atoi(Info_ValueForKey(info.as_ptr(), c!("t"))) == TEAM_RED {
        return TEAM_RED;
    } else if atoi(Info_ValueForKey(info.as_ptr(), c!("t"))) == TEAM_BLUE {
        return TEAM_BLUE;
    }
    TEAM_FREE
}

/*
==================
BotOppositeTeam
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotOppositeTeam(bs: *mut bot_state_t) -> c_int {
    match BotTeam(bs) {
        TEAM_RED => TEAM_BLUE,
        TEAM_BLUE => TEAM_RED,
        _ => TEAM_FREE,
    }
}

/*
==================
BotEnemyFlag
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotEnemyFlag(bs: *mut bot_state_t) -> *mut bot_goal_t {
    if BotTeam(bs) == TEAM_RED {
        addr_of_mut!(ctf_blueflag)
    } else {
        addr_of_mut!(ctf_redflag)
    }
}

/*
==================
BotTeamFlag
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotTeamFlag(bs: *mut bot_state_t) -> *mut bot_goal_t {
    if BotTeam(bs) == TEAM_RED {
        addr_of_mut!(ctf_redflag)
    } else {
        addr_of_mut!(ctf_blueflag)
    }
}

/*
==================
EntityIsDead
==================
*/
#[no_mangle]
pub unsafe extern "C" fn EntityIsDead(entinfo: *mut aas_entityinfo_t) -> qboolean {
    // found in the C: ps is left uninitialised when the client is not in
    // use; here it reads as zeros (PM_NORMAL)
    let mut ps: playerState_t = core::mem::zeroed();

    if (*entinfo).number >= 0 && (*entinfo).number < MAX_CLIENTS {
        //retrieve the current client state
        BotAI_GetClientState((*entinfo).number, &mut ps);
        if ps.pm_type != PM_NORMAL {
            return qtrue;
        }
    }
    qfalse
}

/*
==================
EntityCarriesFlag
==================
*/
#[no_mangle]
pub unsafe extern "C" fn EntityCarriesFlag(entinfo: *mut aas_entityinfo_t) -> qboolean {
    if (*entinfo).powerups & (1 << PW_REDFLAG) != 0 {
        return qtrue;
    }
    if (*entinfo).powerups & (1 << PW_BLUEFLAG) != 0 {
        return qtrue;
    }
    #[cfg(missionpack)]
    if (*entinfo).powerups & (1 << PW_NEUTRALFLAG) != 0 {
        return qtrue;
    }
    qfalse
}

/*
==================
EntityIsInvisible
==================
*/
#[no_mangle]
pub unsafe extern "C" fn EntityIsInvisible(entinfo: *mut aas_entityinfo_t) -> qboolean {
    // the flag is always visible
    if EntityCarriesFlag(entinfo) != 0 {
        return qfalse;
    }
    if (*entinfo).powerups & (1 << PW_INVIS) != 0 {
        return qtrue;
    }
    qfalse
}

/*
==================
EntityIsShooting
==================
*/
#[no_mangle]
pub unsafe extern "C" fn EntityIsShooting(entinfo: *mut aas_entityinfo_t) -> qboolean {
    if (*entinfo).flags & EF_FIRING != 0 {
        return qtrue;
    }
    qfalse
}

/*
==================
EntityIsChatting
==================
*/
#[no_mangle]
pub unsafe extern "C" fn EntityIsChatting(entinfo: *mut aas_entityinfo_t) -> qboolean {
    if (*entinfo).flags & EF_TALK != 0 {
        return qtrue;
    }
    qfalse
}

/*
==================
EntityHasQuad
==================
*/
#[no_mangle]
pub unsafe extern "C" fn EntityHasQuad(entinfo: *mut aas_entityinfo_t) -> qboolean {
    if (*entinfo).powerups & (1 << PW_QUAD) != 0 {
        return qtrue;
    }
    qfalse
}

/*
==================
EntityHasKamikze
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn EntityHasKamikaze(entinfo: *mut aas_entityinfo_t) -> qboolean {
    if (*entinfo).flags & EF_KAMIKAZE != 0 {
        return qtrue;
    }
    qfalse
}

/*
==================
EntityCarriesCubes
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn EntityCarriesCubes(entinfo: *mut aas_entityinfo_t) -> qboolean {
    let mut state: entityState_t = core::mem::zeroed();

    if gametype != GT_HARVESTER {
        return qfalse;
    }
    //FIXME: get this info from the aas_entityinfo_t ?
    BotAI_GetEntityState((*entinfo).number, &mut state);
    if state.generic1 > 0 {
        return qtrue;
    }
    qfalse
}

/*
==================
Bot1FCTFCarryingFlag
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn Bot1FCTFCarryingFlag(bs: *mut bot_state_t) -> c_int {
    if gametype != GT_1FCTF {
        return qfalse;
    }

    if (*bs).inventory[INVENTORY_NEUTRALFLAG as usize] > 0 {
        return qtrue;
    }
    qfalse
}

/*
==================
BotHarvesterCarryingCubes
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn BotHarvesterCarryingCubes(bs: *mut bot_state_t) -> c_int {
    if gametype != GT_HARVESTER {
        return qfalse;
    }

    if (*bs).inventory[INVENTORY_REDCUBE as usize] > 0 {
        return qtrue;
    }
    if (*bs).inventory[INVENTORY_BLUECUBE as usize] > 0 {
        return qtrue;
    }
    qfalse
}

/*
==================
BotRememberLastOrderedTask
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotRememberLastOrderedTask(bs: *mut bot_state_t) {
    if (*bs).ordered == 0 {
        return;
    }
    (*bs).lastgoal_decisionmaker = (*bs).decisionmaker;
    (*bs).lastgoal_ltgtype = (*bs).ltgtype;
    (*bs).lastgoal_teamgoal = (*bs).teamgoal;
    (*bs).lastgoal_teammate = (*bs).teammate;
}

/*
==================
BotSetTeamStatus
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotSetTeamStatus(bs: *mut bot_state_t) {
    #[cfg(missionpack)]
    {
        let mut teamtask: c_int;
        let mut entinfo: aas_entityinfo_t = core::mem::zeroed();

        teamtask = TEAMTASK_PATROL;

        match (*bs).ltgtype {
            LTG_TEAMHELP => {}
            LTG_TEAMACCOMPANY => {
                BotEntityInfo((*bs).teammate, &mut entinfo);
                if ((gametype == GT_CTF || gametype == GT_1FCTF) && EntityCarriesFlag(&mut entinfo) != 0)
                    || (gametype == GT_HARVESTER && EntityCarriesCubes(&mut entinfo) != 0)
                {
                    teamtask = TEAMTASK_ESCORT;
                } else {
                    teamtask = TEAMTASK_FOLLOW;
                }
            }
            LTG_DEFENDKEYAREA => {
                teamtask = TEAMTASK_DEFENSE;
            }
            LTG_GETFLAG => {
                teamtask = TEAMTASK_OFFENSE;
            }
            LTG_RUSHBASE => {
                teamtask = TEAMTASK_DEFENSE;
            }
            LTG_RETURNFLAG => {
                teamtask = TEAMTASK_RETRIEVE;
            }
            LTG_CAMP | LTG_CAMPORDER => {
                teamtask = TEAMTASK_CAMP;
            }
            LTG_PATROL => {
                teamtask = TEAMTASK_PATROL;
            }
            LTG_GETITEM => {
                teamtask = TEAMTASK_PATROL;
            }
            LTG_KILL => {
                teamtask = TEAMTASK_PATROL;
            }
            LTG_HARVEST => {
                teamtask = TEAMTASK_OFFENSE;
            }
            LTG_ATTACKENEMYBASE => {
                teamtask = TEAMTASK_OFFENSE;
            }
            _ => {
                teamtask = TEAMTASK_PATROL;
            }
        }
        BotSetUserInfo(bs, c!("teamtask") as *mut c_char, va(c!("%d"), teamtask));
    }
}

/*
==================
BotSetLastOrderedTask
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotSetLastOrderedTask(bs: *mut bot_state_t) -> c_int {
    if gametype == GT_CTF {
        // don't go back to returning the flag if it's at the base
        if (*bs).lastgoal_ltgtype == LTG_RETURNFLAG {
            if BotTeam(bs) == TEAM_RED {
                if (*bs).redflagstatus == 0 {
                    (*bs).lastgoal_ltgtype = 0;
                }
            } else if (*bs).blueflagstatus == 0 {
                (*bs).lastgoal_ltgtype = 0;
            }
        }
    }

    if (*bs).lastgoal_ltgtype != 0 {
        (*bs).decisionmaker = (*bs).lastgoal_decisionmaker;
        (*bs).ordered = qtrue;
        (*bs).ltgtype = (*bs).lastgoal_ltgtype;
        (*bs).teamgoal = (*bs).lastgoal_teamgoal;
        (*bs).teammate = (*bs).lastgoal_teammate;
        (*bs).teamgoal_time = FloatTime() + 300.0;
        BotSetTeamStatus(bs);
        //
        if gametype == GT_CTF {
            if (*bs).ltgtype == LTG_GETFLAG {
                let tb: *mut bot_goal_t;
                let eb: *mut bot_goal_t;
                let tt: c_int;
                let et: c_int;

                tb = BotTeamFlag(bs);
                eb = BotEnemyFlag(bs);
                tt = trap_AAS_AreaTravelTimeToGoalArea((*bs).areanum, (*bs).origin.as_mut_ptr(), (*tb).areanum, TFL_DEFAULT);
                et = trap_AAS_AreaTravelTimeToGoalArea((*bs).areanum, (*bs).origin.as_mut_ptr(), (*eb).areanum, TFL_DEFAULT);
                // if the travel time towards the enemy base is larger than towards our base
                if et > tt {
                    //get an alternative route goal towards the enemy base
                    BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs));
                }
            }
        }
        return qtrue;
    }
    qfalse
}

/*
==================
BotRefuseOrder
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotRefuseOrder(bs: *mut bot_state_t) {
    if (*bs).ordered == 0 {
        return;
    }
    // if the bot was ordered to do something
    if (*bs).order_time != 0.0 && (*bs).order_time > FloatTime() - 10.0 {
        trap_EA_Action((*bs).client, ACTION_NEGATIVE);
        BotVoiceChat(bs, (*bs).decisionmaker, VOICECHAT_NO as *mut c_char);
        (*bs).order_time = 0.0;
    }
}

/// `bs->owndecision_time = FloatTime() + 5;` (an int)
#[inline(always)]
unsafe fn set_owndecision(bs: *mut bot_state_t) {
    (*bs).owndecision_time = c_ftoi(FloatTime() + 5.0);
}

/*
==================
BotCTFSeekGoals
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotCTFSeekGoals(bs: *mut bot_state_t) {
    let rnd: f32;
    let l1: f32;
    let l2: f32;
    let flagstatus: c_int;
    let c: c_int;
    let mut dir: vec3_t = [0.0; 3];
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();

    //when carrying a flag in ctf the bot should rush to the base
    if BotCTFCarryingFlag(bs) != 0 {
        //if not already rushing to the base
        if (*bs).ltgtype != LTG_RUSHBASE {
            BotRefuseOrder(bs);
            (*bs).ltgtype = LTG_RUSHBASE;
            (*bs).teamgoal_time = FloatTime() + CTF_RUSHBASE_TIME as f32;
            (*bs).rushbaseaway_time = 0.0;
            (*bs).decisionmaker = (*bs).client;
            (*bs).ordered = qfalse;
            //
            match BotTeam(bs) {
                TEAM_RED => VectorSubtract((*bs).origin.as_ptr(), ctf_blueflag.origin.as_ptr(), dir.as_mut_ptr()),
                TEAM_BLUE => VectorSubtract((*bs).origin.as_ptr(), ctf_redflag.origin.as_ptr(), dir.as_mut_ptr()),
                _ => VectorSet(dir.as_mut_ptr(), 999.0, 999.0, 999.0),
            }
            // if the bot picked up the flag very close to the enemy base
            if VectorLength(dir.as_ptr()) < 128.0 {
                // get an alternative route goal through the enemy base
                BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs));
            } else {
                // don't use any alt route goal, just get the hell out of the base
                (*bs).altroutegoal.areanum = 0;
            }
            BotSetUserInfo(bs, c!("teamtask") as *mut c_char, va(c!("%d"), TEAMTASK_OFFENSE));
            BotVoiceChat(bs, -1, VOICECHAT_IHAVEFLAG as *mut c_char);
        } else if (*bs).rushbaseaway_time > FloatTime() {
            let flagstatus = if BotTeam(bs) == TEAM_RED { (*bs).redflagstatus } else { (*bs).blueflagstatus };
            //if the flag is back
            if flagstatus == 0 {
                (*bs).rushbaseaway_time = 0.0;
            }
        }
        return;
    }
    // if the bot decided to follow someone
    if (*bs).ltgtype == LTG_TEAMACCOMPANY && (*bs).ordered == 0 {
        // if the team mate being accompanied no longer carries the flag
        BotEntityInfo((*bs).teammate, &mut entinfo);
        if EntityCarriesFlag(&mut entinfo) == 0 {
            (*bs).ltgtype = 0;
        }
    }
    //
    if BotTeam(bs) == TEAM_RED {
        flagstatus = (*bs).redflagstatus.wrapping_mul(2).wrapping_add((*bs).blueflagstatus);
    } else {
        flagstatus = (*bs).blueflagstatus.wrapping_mul(2).wrapping_add((*bs).redflagstatus);
    }
    //if our team has the enemy flag and our flag is at the base
    if flagstatus == 1 {
        //
        if ((*bs).owndecision_time as f32) < FloatTime() {
            //if Not defending the base already
            if !((*bs).ltgtype == LTG_DEFENDKEYAREA
                && ((*bs).teamgoal.number == ctf_redflag.number || (*bs).teamgoal.number == ctf_blueflag.number))
            {
                //if there is a visible team mate flag carrier
                c = BotTeamFlagCarrierVisible(bs);
                if c >= 0 &&
                    // and not already following the team mate flag carrier
                    ((*bs).ltgtype != LTG_TEAMACCOMPANY || (*bs).teammate != c)
                {
                    //
                    BotRefuseOrder(bs);
                    //follow the flag carrier
                    (*bs).decisionmaker = (*bs).client;
                    (*bs).ordered = qfalse;
                    //the team mate
                    (*bs).teammate = c;
                    //last time the team mate was visible
                    (*bs).teammatevisible_time = FloatTime();
                    //no message
                    (*bs).teammessage_time = 0.0;
                    //no arrive message
                    (*bs).arrive_time = 1.0;
                    //
                    BotVoiceChat(bs, (*bs).teammate, VOICECHAT_ONFOLLOW as *mut c_char);
                    //get the team goal time
                    (*bs).teamgoal_time = FloatTime() + TEAM_ACCOMPANY_TIME as f32;
                    (*bs).ltgtype = LTG_TEAMACCOMPANY;
                    (*bs).formation_dist = (3.5 * 32.0) as f32; //3.5 meter
                    BotSetTeamStatus(bs);
                    set_owndecision(bs);
                }
            }
        }
        return;
    }
    //if the enemy has our flag
    else if flagstatus == 2 {
        //
        if ((*bs).owndecision_time as f32) < FloatTime() {
            //if enemy flag carrier is visible
            c = BotEnemyFlagCarrierVisible(bs);
            if c >= 0 {
                //FIXME: fight enemy flag carrier
            }
            //if not already doing something important
            if (*bs).ltgtype != LTG_GETFLAG
                && (*bs).ltgtype != LTG_RETURNFLAG
                && (*bs).ltgtype != LTG_TEAMHELP
                && (*bs).ltgtype != LTG_TEAMACCOMPANY
                && (*bs).ltgtype != LTG_CAMPORDER
                && (*bs).ltgtype != LTG_PATROL
                && (*bs).ltgtype != LTG_GETITEM
            {
                BotRefuseOrder(bs);
                (*bs).decisionmaker = (*bs).client;
                (*bs).ordered = qfalse;
                //
                if (random() as f64) < 0.5 {
                    //go for the enemy flag
                    (*bs).ltgtype = LTG_GETFLAG;
                } else {
                    (*bs).ltgtype = LTG_RETURNFLAG;
                }
                //no team message
                (*bs).teammessage_time = 0.0;
                //set the time the bot will stop getting the flag
                (*bs).teamgoal_time = FloatTime() + CTF_GETFLAG_TIME as f32;
                //get an alternative route goal towards the enemy base
                BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs));
                //
                BotSetTeamStatus(bs);
                set_owndecision(bs);
            }
        }
        return;
    }
    //if both flags Not at their bases
    else if flagstatus == 3 {
        //
        if ((*bs).owndecision_time as f32) < FloatTime() {
            // if not trying to return the flag and not following the team flag carrier
            if (*bs).ltgtype != LTG_RETURNFLAG && (*bs).ltgtype != LTG_TEAMACCOMPANY {
                //
                c = BotTeamFlagCarrierVisible(bs);
                // if there is a visible team mate flag carrier
                if c >= 0 {
                    BotRefuseOrder(bs);
                    //follow the flag carrier
                    (*bs).decisionmaker = (*bs).client;
                    (*bs).ordered = qfalse;
                    //the team mate
                    (*bs).teammate = c;
                    //last time the team mate was visible
                    (*bs).teammatevisible_time = FloatTime();
                    //no message
                    (*bs).teammessage_time = 0.0;
                    //no arrive message
                    (*bs).arrive_time = 1.0;
                    //
                    BotVoiceChat(bs, (*bs).teammate, VOICECHAT_ONFOLLOW as *mut c_char);
                    //get the team goal time
                    (*bs).teamgoal_time = FloatTime() + TEAM_ACCOMPANY_TIME as f32;
                    (*bs).ltgtype = LTG_TEAMACCOMPANY;
                    (*bs).formation_dist = (3.5 * 32.0) as f32; //3.5 meter
                    //
                    BotSetTeamStatus(bs);
                    set_owndecision(bs);
                } else {
                    BotRefuseOrder(bs);
                    (*bs).decisionmaker = (*bs).client;
                    (*bs).ordered = qfalse;
                    //get the enemy flag
                    (*bs).teammessage_time = FloatTime() + 2.0 * random();
                    //get the flag
                    (*bs).ltgtype = LTG_RETURNFLAG;
                    //set the time the bot will stop getting the flag
                    (*bs).teamgoal_time = FloatTime() + CTF_RETURNFLAG_TIME as f32;
                    //get an alternative route goal towards the enemy base
                    BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs));
                    //
                    BotSetTeamStatus(bs);
                    set_owndecision(bs);
                }
            }
        }
        return;
    }
    // don't just do something wait for the bot team leader to give orders
    if BotTeamLeader(bs) != 0 {
        return;
    }
    // if the bot is ordered to do something
    if (*bs).lastgoal_ltgtype != 0 {
        (*bs).teamgoal_time += 60.0;
    }
    // if the bot decided to do something on it's own and has a last ordered goal
    if (*bs).ordered == 0 && (*bs).lastgoal_ltgtype != 0 {
        (*bs).ltgtype = 0;
    }
    //if already a CTF or team goal
    if (*bs).ltgtype == LTG_TEAMHELP
        || (*bs).ltgtype == LTG_TEAMACCOMPANY
        || (*bs).ltgtype == LTG_DEFENDKEYAREA
        || (*bs).ltgtype == LTG_GETFLAG
        || (*bs).ltgtype == LTG_RUSHBASE
        || (*bs).ltgtype == LTG_RETURNFLAG
        || (*bs).ltgtype == LTG_CAMPORDER
        || (*bs).ltgtype == LTG_PATROL
        || (*bs).ltgtype == LTG_GETITEM
        || (*bs).ltgtype == LTG_MAKELOVE_UNDER
        || (*bs).ltgtype == LTG_MAKELOVE_ONTOP
    {
        return;
    }
    //
    if BotSetLastOrderedTask(bs) != 0 {
        return;
    }
    //
    if ((*bs).owndecision_time as f32) > FloatTime() {
        return;
    }
    //if the bot is roaming
    if (*bs).ctfroam_time > FloatTime() {
        return;
    }
    //if the bot has anough aggression to decide what to do
    if BotAggression(bs) < 50.0 {
        return;
    }
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime() + 2.0 * random();
    //
    if (*bs).teamtaskpreference & (TEAMTP_ATTACKER | TEAMTP_DEFENDER) != 0 {
        if (*bs).teamtaskpreference & TEAMTP_ATTACKER != 0 {
            l1 = 0.7f32;
        } else {
            l1 = 0.2f32;
        }
        l2 = 0.9f32;
    } else {
        l1 = 0.4f32;
        l2 = 0.7f32;
    }
    //get the flag or defend the base
    rnd = random();
    if rnd < l1 && ctf_redflag.areanum != 0 && ctf_blueflag.areanum != 0 {
        (*bs).decisionmaker = (*bs).client;
        (*bs).ordered = qfalse;
        (*bs).ltgtype = LTG_GETFLAG;
        //set the time the bot will stop getting the flag
        (*bs).teamgoal_time = FloatTime() + CTF_GETFLAG_TIME as f32;
        //get an alternative route goal towards the enemy base
        BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs));
        BotSetTeamStatus(bs);
    } else if rnd < l2 && ctf_redflag.areanum != 0 && ctf_blueflag.areanum != 0 {
        (*bs).decisionmaker = (*bs).client;
        (*bs).ordered = qfalse;
        //
        if BotTeam(bs) == TEAM_RED {
            (*bs).teamgoal = ctf_redflag;
        } else {
            (*bs).teamgoal = ctf_blueflag;
        }
        //set the ltg type
        (*bs).ltgtype = LTG_DEFENDKEYAREA;
        //set the time the bot stops defending the base
        (*bs).teamgoal_time = FloatTime() + TEAM_DEFENDKEYAREA_TIME as f32;
        (*bs).defendaway_time = 0.0;
        BotSetTeamStatus(bs);
    } else {
        (*bs).ltgtype = 0;
        //set the time the bot will stop roaming
        (*bs).ctfroam_time = FloatTime() + CTF_ROAM_TIME as f32;
        BotSetTeamStatus(bs);
    }
    set_owndecision(bs);
}

/*
==================
BotCTFRetreatGoals
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotCTFRetreatGoals(bs: *mut bot_state_t) {
    //when carrying a flag in ctf the bot should rush to the base
    if BotCTFCarryingFlag(bs) != 0 {
        //if not already rushing to the base
        if (*bs).ltgtype != LTG_RUSHBASE {
            BotRefuseOrder(bs);
            (*bs).ltgtype = LTG_RUSHBASE;
            (*bs).teamgoal_time = FloatTime() + CTF_RUSHBASE_TIME as f32;
            (*bs).rushbaseaway_time = 0.0;
            (*bs).decisionmaker = (*bs).client;
            (*bs).ordered = qfalse;
            BotSetTeamStatus(bs);
        }
    }
}

/*
==================
Bot1FCTFSeekGoals
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn Bot1FCTFSeekGoals(bs: *mut bot_state_t) {
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let rnd: f32;
    let l1: f32;
    let l2: f32;
    let c: c_int;

    //when carrying a flag in ctf the bot should rush to the base
    if Bot1FCTFCarryingFlag(bs) != 0 {
        //if not already rushing to the base
        if (*bs).ltgtype != LTG_RUSHBASE {
            BotRefuseOrder(bs);
            (*bs).ltgtype = LTG_RUSHBASE;
            (*bs).teamgoal_time = FloatTime() + CTF_RUSHBASE_TIME as f32;
            (*bs).rushbaseaway_time = 0.0;
            (*bs).decisionmaker = (*bs).client;
            (*bs).ordered = qfalse;
            //get an alternative route goal towards the enemy base
            BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs));
            //
            BotSetTeamStatus(bs);
            BotVoiceChat(bs, -1, VOICECHAT_IHAVEFLAG as *mut c_char);
        }
        return;
    }
    // if the bot decided to follow someone
    if (*bs).ltgtype == LTG_TEAMACCOMPANY && (*bs).ordered == 0 {
        // if the team mate being accompanied no longer carries the flag
        BotEntityInfo((*bs).teammate, &mut entinfo);
        if EntityCarriesFlag(&mut entinfo) == 0 {
            (*bs).ltgtype = 0;
        }
    }
    //our team has the flag
    if (*bs).neutralflagstatus == 1 {
        if ((*bs).owndecision_time as f32) < FloatTime() {
            // if not already following someone
            if (*bs).ltgtype != LTG_TEAMACCOMPANY {
                //if there is a visible team mate flag carrier
                c = BotTeamFlagCarrierVisible(bs);
                if c >= 0 {
                    BotRefuseOrder(bs);
                    //follow the flag carrier
                    (*bs).decisionmaker = (*bs).client;
                    (*bs).ordered = qfalse;
                    //the team mate
                    (*bs).teammate = c;
                    //last time the team mate was visible
                    (*bs).teammatevisible_time = FloatTime();
                    //no message
                    (*bs).teammessage_time = 0.0;
                    //no arrive message
                    (*bs).arrive_time = 1.0;
                    //
                    BotVoiceChat(bs, (*bs).teammate, VOICECHAT_ONFOLLOW as *mut c_char);
                    //get the team goal time
                    (*bs).teamgoal_time = FloatTime() + TEAM_ACCOMPANY_TIME as f32;
                    (*bs).ltgtype = LTG_TEAMACCOMPANY;
                    (*bs).formation_dist = (3.5 * 32.0) as f32; //3.5 meter
                    BotSetTeamStatus(bs);
                    set_owndecision(bs);
                    return;
                }
            }
            //if already a CTF or team goal
            if (*bs).ltgtype == LTG_TEAMHELP
                || (*bs).ltgtype == LTG_TEAMACCOMPANY
                || (*bs).ltgtype == LTG_DEFENDKEYAREA
                || (*bs).ltgtype == LTG_GETFLAG
                || (*bs).ltgtype == LTG_RUSHBASE
                || (*bs).ltgtype == LTG_CAMPORDER
                || (*bs).ltgtype == LTG_PATROL
                || (*bs).ltgtype == LTG_ATTACKENEMYBASE
                || (*bs).ltgtype == LTG_GETITEM
                || (*bs).ltgtype == LTG_MAKELOVE_UNDER
                || (*bs).ltgtype == LTG_MAKELOVE_ONTOP
            {
                return;
            }
            //if not already attacking the enemy base
            if (*bs).ltgtype != LTG_ATTACKENEMYBASE {
                BotRefuseOrder(bs);
                (*bs).decisionmaker = (*bs).client;
                (*bs).ordered = qfalse;
                //
                if BotTeam(bs) == TEAM_RED {
                    (*bs).teamgoal = ctf_blueflag;
                } else {
                    (*bs).teamgoal = ctf_redflag;
                }
                //set the ltg type
                (*bs).ltgtype = LTG_ATTACKENEMYBASE;
                //set the time the bot will stop getting the flag
                (*bs).teamgoal_time = FloatTime() + TEAM_ATTACKENEMYBASE_TIME as f32;
                BotSetTeamStatus(bs);
                set_owndecision(bs);
            }
        }
        return;
    }
    //enemy team has the flag
    else if (*bs).neutralflagstatus == 2 {
        if ((*bs).owndecision_time as f32) < FloatTime() {
            c = BotEnemyFlagCarrierVisible(bs);
            if c >= 0 {
                //FIXME: attack enemy flag carrier
            }
            //if already a CTF or team goal
            if (*bs).ltgtype == LTG_TEAMHELP
                || (*bs).ltgtype == LTG_TEAMACCOMPANY
                || (*bs).ltgtype == LTG_CAMPORDER
                || (*bs).ltgtype == LTG_PATROL
                || (*bs).ltgtype == LTG_GETITEM
            {
                return;
            }
            // if not already defending the base
            if (*bs).ltgtype != LTG_DEFENDKEYAREA {
                BotRefuseOrder(bs);
                (*bs).decisionmaker = (*bs).client;
                (*bs).ordered = qfalse;
                //
                if BotTeam(bs) == TEAM_RED {
                    (*bs).teamgoal = ctf_redflag;
                } else {
                    (*bs).teamgoal = ctf_blueflag;
                }
                //set the ltg type
                (*bs).ltgtype = LTG_DEFENDKEYAREA;
                //set the time the bot stops defending the base
                (*bs).teamgoal_time = FloatTime() + TEAM_DEFENDKEYAREA_TIME as f32;
                (*bs).defendaway_time = 0.0;
                BotSetTeamStatus(bs);
                set_owndecision(bs);
            }
        }
        return;
    }
    // don't just do something wait for the bot team leader to give orders
    if BotTeamLeader(bs) != 0 {
        return;
    }
    // if the bot is ordered to do something
    if (*bs).lastgoal_ltgtype != 0 {
        (*bs).teamgoal_time += 60.0;
    }
    // if the bot decided to do something on it's own and has a last ordered goal
    if (*bs).ordered == 0 && (*bs).lastgoal_ltgtype != 0 {
        (*bs).ltgtype = 0;
    }
    //if already a CTF or team goal
    if (*bs).ltgtype == LTG_TEAMHELP
        || (*bs).ltgtype == LTG_TEAMACCOMPANY
        || (*bs).ltgtype == LTG_DEFENDKEYAREA
        || (*bs).ltgtype == LTG_GETFLAG
        || (*bs).ltgtype == LTG_RUSHBASE
        || (*bs).ltgtype == LTG_RETURNFLAG
        || (*bs).ltgtype == LTG_CAMPORDER
        || (*bs).ltgtype == LTG_PATROL
        || (*bs).ltgtype == LTG_ATTACKENEMYBASE
        || (*bs).ltgtype == LTG_GETITEM
        || (*bs).ltgtype == LTG_MAKELOVE_UNDER
        || (*bs).ltgtype == LTG_MAKELOVE_ONTOP
    {
        return;
    }
    //
    if BotSetLastOrderedTask(bs) != 0 {
        return;
    }
    //
    if ((*bs).owndecision_time as f32) > FloatTime() {
        return;
    }
    //if the bot is roaming
    if (*bs).ctfroam_time > FloatTime() {
        return;
    }
    //if the bot has anough aggression to decide what to do
    if BotAggression(bs) < 50.0 {
        return;
    }
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime() + 2.0 * random();
    //
    if (*bs).teamtaskpreference & (TEAMTP_ATTACKER | TEAMTP_DEFENDER) != 0 {
        if (*bs).teamtaskpreference & TEAMTP_ATTACKER != 0 {
            l1 = 0.7f32;
        } else {
            l1 = 0.2f32;
        }
        l2 = 0.9f32;
    } else {
        l1 = 0.4f32;
        l2 = 0.7f32;
    }
    //get the flag or defend the base
    rnd = random();
    if rnd < l1 && ctf_neutralflag.areanum != 0 {
        (*bs).decisionmaker = (*bs).client;
        (*bs).ordered = qfalse;
        (*bs).ltgtype = LTG_GETFLAG;
        //set the time the bot will stop getting the flag
        (*bs).teamgoal_time = FloatTime() + CTF_GETFLAG_TIME as f32;
        BotSetTeamStatus(bs);
    } else if rnd < l2 && ctf_redflag.areanum != 0 && ctf_blueflag.areanum != 0 {
        (*bs).decisionmaker = (*bs).client;
        (*bs).ordered = qfalse;
        //
        if BotTeam(bs) == TEAM_RED {
            (*bs).teamgoal = ctf_redflag;
        } else {
            (*bs).teamgoal = ctf_blueflag;
        }
        //set the ltg type
        (*bs).ltgtype = LTG_DEFENDKEYAREA;
        //set the time the bot stops defending the base
        (*bs).teamgoal_time = FloatTime() + TEAM_DEFENDKEYAREA_TIME as f32;
        (*bs).defendaway_time = 0.0;
        BotSetTeamStatus(bs);
    } else {
        (*bs).ltgtype = 0;
        //set the time the bot will stop roaming
        (*bs).ctfroam_time = FloatTime() + CTF_ROAM_TIME as f32;
        BotSetTeamStatus(bs);
    }
    set_owndecision(bs);
}

/*
==================
Bot1FCTFRetreatGoals
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn Bot1FCTFRetreatGoals(bs: *mut bot_state_t) {
    //when carrying a flag in ctf the bot should rush to the enemy base
    if Bot1FCTFCarryingFlag(bs) != 0 {
        //if not already rushing to the base
        if (*bs).ltgtype != LTG_RUSHBASE {
            BotRefuseOrder(bs);
            (*bs).ltgtype = LTG_RUSHBASE;
            (*bs).teamgoal_time = FloatTime() + CTF_RUSHBASE_TIME as f32;
            (*bs).rushbaseaway_time = 0.0;
            (*bs).decisionmaker = (*bs).client;
            (*bs).ordered = qfalse;
            //get an alternative route goal towards the enemy base
            BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs));
            BotSetTeamStatus(bs);
        }
    }
}

/*
==================
BotObeliskSeekGoals
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn BotObeliskSeekGoals(bs: *mut bot_state_t) {
    let rnd: f32;
    let l1: f32;
    let l2: f32;

    // don't just do something wait for the bot team leader to give orders
    if BotTeamLeader(bs) != 0 {
        return;
    }
    // if the bot is ordered to do something
    if (*bs).lastgoal_ltgtype != 0 {
        (*bs).teamgoal_time += 60.0;
    }
    //if already a team goal
    if (*bs).ltgtype == LTG_TEAMHELP
        || (*bs).ltgtype == LTG_TEAMACCOMPANY
        || (*bs).ltgtype == LTG_DEFENDKEYAREA
        || (*bs).ltgtype == LTG_GETFLAG
        || (*bs).ltgtype == LTG_RUSHBASE
        || (*bs).ltgtype == LTG_RETURNFLAG
        || (*bs).ltgtype == LTG_CAMPORDER
        || (*bs).ltgtype == LTG_PATROL
        || (*bs).ltgtype == LTG_ATTACKENEMYBASE
        || (*bs).ltgtype == LTG_GETITEM
        || (*bs).ltgtype == LTG_MAKELOVE_UNDER
        || (*bs).ltgtype == LTG_MAKELOVE_ONTOP
    {
        return;
    }
    //
    if BotSetLastOrderedTask(bs) != 0 {
        return;
    }
    //if the bot is roaming
    if (*bs).ctfroam_time > FloatTime() {
        return;
    }
    //if the bot has anough aggression to decide what to do
    if BotAggression(bs) < 50.0 {
        return;
    }
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime() + 2.0 * random();
    //
    if (*bs).teamtaskpreference & (TEAMTP_ATTACKER | TEAMTP_DEFENDER) != 0 {
        if (*bs).teamtaskpreference & TEAMTP_ATTACKER != 0 {
            l1 = 0.7f32;
        } else {
            l1 = 0.2f32;
        }
        l2 = 0.9f32;
    } else {
        l1 = 0.4f32;
        l2 = 0.7f32;
    }
    //get the flag or defend the base
    rnd = random();
    if rnd < l1 && redobelisk.areanum != 0 && blueobelisk.areanum != 0 {
        (*bs).decisionmaker = (*bs).client;
        (*bs).ordered = qfalse;
        //
        if BotTeam(bs) == TEAM_RED {
            (*bs).teamgoal = blueobelisk;
        } else {
            (*bs).teamgoal = redobelisk;
        }
        //set the ltg type
        (*bs).ltgtype = LTG_ATTACKENEMYBASE;
        //set the time the bot will stop attacking the enemy base
        (*bs).teamgoal_time = FloatTime() + TEAM_ATTACKENEMYBASE_TIME as f32;
        //get an alternate route goal towards the enemy base
        BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs));
        BotSetTeamStatus(bs);
    } else if rnd < l2 && redobelisk.areanum != 0 && blueobelisk.areanum != 0 {
        (*bs).decisionmaker = (*bs).client;
        (*bs).ordered = qfalse;
        //
        if BotTeam(bs) == TEAM_RED {
            (*bs).teamgoal = redobelisk;
        } else {
            (*bs).teamgoal = blueobelisk;
        }
        //set the ltg type
        (*bs).ltgtype = LTG_DEFENDKEYAREA;
        //set the time the bot stops defending the base
        (*bs).teamgoal_time = FloatTime() + TEAM_DEFENDKEYAREA_TIME as f32;
        (*bs).defendaway_time = 0.0;
        BotSetTeamStatus(bs);
    } else {
        (*bs).ltgtype = 0;
        //set the time the bot will stop roaming
        (*bs).ctfroam_time = FloatTime() + CTF_ROAM_TIME as f32;
        BotSetTeamStatus(bs);
    }
}

/*
==================
BotGoHarvest
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn BotGoHarvest(bs: *mut bot_state_t) {
    //
    if BotTeam(bs) == TEAM_RED {
        (*bs).teamgoal = blueobelisk;
    } else {
        (*bs).teamgoal = redobelisk;
    }
    //set the ltg type
    (*bs).ltgtype = LTG_HARVEST;
    //set the time the bot will stop harvesting
    (*bs).teamgoal_time = FloatTime() + TEAM_HARVEST_TIME as f32;
    (*bs).harvestaway_time = 0.0;
    BotSetTeamStatus(bs);
}

/*
==================
BotObeliskRetreatGoals
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn BotObeliskRetreatGoals(_bs: *mut bot_state_t) {
    //nothing special
}

/*
==================
BotHarvesterSeekGoals
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn BotHarvesterSeekGoals(bs: *mut bot_state_t) {
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let rnd: f32;
    let l1: f32;
    let l2: f32;
    let mut c: c_int;

    //when carrying cubes in harvester the bot should rush to the base
    if BotHarvesterCarryingCubes(bs) != 0 {
        //if not already rushing to the base
        if (*bs).ltgtype != LTG_RUSHBASE {
            BotRefuseOrder(bs);
            (*bs).ltgtype = LTG_RUSHBASE;
            (*bs).teamgoal_time = FloatTime() + CTF_RUSHBASE_TIME as f32;
            (*bs).rushbaseaway_time = 0.0;
            (*bs).decisionmaker = (*bs).client;
            (*bs).ordered = qfalse;
            //get an alternative route goal towards the enemy base
            BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs));
            //
            BotSetTeamStatus(bs);
        }
        return;
    }
    // don't just do something wait for the bot team leader to give orders
    if BotTeamLeader(bs) != 0 {
        return;
    }
    // if the bot decided to follow someone
    if (*bs).ltgtype == LTG_TEAMACCOMPANY && (*bs).ordered == 0 {
        // if the team mate being accompanied no longer carries the flag
        BotEntityInfo((*bs).teammate, &mut entinfo);
        if EntityCarriesCubes(&mut entinfo) == 0 {
            (*bs).ltgtype = 0;
        }
    }
    // if the bot is ordered to do something
    if (*bs).lastgoal_ltgtype != 0 {
        (*bs).teamgoal_time += 60.0;
    }
    //if not yet doing something
    if (*bs).ltgtype == LTG_TEAMHELP
        || (*bs).ltgtype == LTG_TEAMACCOMPANY
        || (*bs).ltgtype == LTG_DEFENDKEYAREA
        || (*bs).ltgtype == LTG_GETFLAG
        || (*bs).ltgtype == LTG_CAMPORDER
        || (*bs).ltgtype == LTG_PATROL
        || (*bs).ltgtype == LTG_ATTACKENEMYBASE
        || (*bs).ltgtype == LTG_HARVEST
        || (*bs).ltgtype == LTG_GETITEM
        || (*bs).ltgtype == LTG_MAKELOVE_UNDER
        || (*bs).ltgtype == LTG_MAKELOVE_ONTOP
    {
        return;
    }
    //
    if BotSetLastOrderedTask(bs) != 0 {
        return;
    }
    //if the bot is roaming
    if (*bs).ctfroam_time > FloatTime() {
        return;
    }
    //if the bot has anough aggression to decide what to do
    if BotAggression(bs) < 50.0 {
        return;
    }
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime() + 2.0 * random();
    //
    c = BotEnemyCubeCarrierVisible(bs);
    if c >= 0 {
        //FIXME: attack enemy cube carrier
    }
    if (*bs).ltgtype != LTG_TEAMACCOMPANY {
        //if there is a visible team mate carrying cubes
        c = BotTeamCubeCarrierVisible(bs);
        if c >= 0 {
            //follow the team mate carrying cubes
            (*bs).decisionmaker = (*bs).client;
            (*bs).ordered = qfalse;
            //the team mate
            (*bs).teammate = c;
            //last time the team mate was visible
            (*bs).teammatevisible_time = FloatTime();
            //no message
            (*bs).teammessage_time = 0.0;
            //no arrive message
            (*bs).arrive_time = 1.0;
            //
            BotVoiceChat(bs, (*bs).teammate, VOICECHAT_ONFOLLOW as *mut c_char);
            //get the team goal time
            (*bs).teamgoal_time = FloatTime() + TEAM_ACCOMPANY_TIME as f32;
            (*bs).ltgtype = LTG_TEAMACCOMPANY;
            (*bs).formation_dist = (3.5 * 32.0) as f32; //3.5 meter
            BotSetTeamStatus(bs);
            return;
        }
    }
    //
    if (*bs).teamtaskpreference & (TEAMTP_ATTACKER | TEAMTP_DEFENDER) != 0 {
        if (*bs).teamtaskpreference & TEAMTP_ATTACKER != 0 {
            l1 = 0.7f32;
        } else {
            l1 = 0.2f32;
        }
        l2 = 0.9f32;
    } else {
        l1 = 0.4f32;
        l2 = 0.7f32;
    }
    //
    rnd = random();
    if rnd < l1 && redobelisk.areanum != 0 && blueobelisk.areanum != 0 {
        (*bs).decisionmaker = (*bs).client;
        (*bs).ordered = qfalse;
        BotGoHarvest(bs);
    } else if rnd < l2 && redobelisk.areanum != 0 && blueobelisk.areanum != 0 {
        (*bs).decisionmaker = (*bs).client;
        (*bs).ordered = qfalse;
        //
        if BotTeam(bs) == TEAM_RED {
            (*bs).teamgoal = redobelisk;
        } else {
            (*bs).teamgoal = blueobelisk;
        }
        //set the ltg type
        (*bs).ltgtype = LTG_DEFENDKEYAREA;
        //set the time the bot stops defending the base
        (*bs).teamgoal_time = FloatTime() + TEAM_DEFENDKEYAREA_TIME as f32;
        (*bs).defendaway_time = 0.0;
        BotSetTeamStatus(bs);
    } else {
        (*bs).ltgtype = 0;
        //set the time the bot will stop roaming
        (*bs).ctfroam_time = FloatTime() + CTF_ROAM_TIME as f32;
        BotSetTeamStatus(bs);
    }
}

/*
==================
BotHarvesterRetreatGoals
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn BotHarvesterRetreatGoals(bs: *mut bot_state_t) {
    //when carrying cubes in harvester the bot should rush to the base
    if BotHarvesterCarryingCubes(bs) != 0 {
        //if not already rushing to the base
        if (*bs).ltgtype != LTG_RUSHBASE {
            BotRefuseOrder(bs);
            (*bs).ltgtype = LTG_RUSHBASE;
            (*bs).teamgoal_time = FloatTime() + CTF_RUSHBASE_TIME as f32;
            (*bs).rushbaseaway_time = 0.0;
            (*bs).decisionmaker = (*bs).client;
            (*bs).ordered = qfalse;
            BotSetTeamStatus(bs);
        }
        return;
    }
}

/*
==================
BotTeamGoals
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotTeamGoals(bs: *mut bot_state_t, retreat: c_int) {
    if retreat != 0 {
        if gametype == GT_CTF {
            BotCTFRetreatGoals(bs);
        } else {
            #[cfg(missionpack)]
            if gametype == GT_1FCTF {
                Bot1FCTFRetreatGoals(bs);
            } else if gametype == GT_OBELISK {
                BotObeliskRetreatGoals(bs);
            } else if gametype == GT_HARVESTER {
                BotHarvesterRetreatGoals(bs);
            }
        }
    } else if gametype == GT_CTF {
        //decide what to do in CTF mode
        BotCTFSeekGoals(bs);
    } else {
        #[cfg(missionpack)]
        if gametype == GT_1FCTF {
            Bot1FCTFSeekGoals(bs);
        } else if gametype == GT_OBELISK {
            BotObeliskSeekGoals(bs);
        } else if gametype == GT_HARVESTER {
            BotHarvesterSeekGoals(bs);
        }
    }
    // reset the order time which is used to see if
    // we decided to refuse an order
    (*bs).order_time = 0.0;
}

/*
==================
BotPointAreaNum
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotPointAreaNum(origin: *mut vec_t) -> c_int {
    let areanum: c_int;
    let numareas: c_int;
    let mut areas: [c_int; 10] = [0; 10];
    let mut end: vec3_t = [0.0; 3];

    areanum = trap_AAS_PointAreaNum(origin);
    if areanum != 0 {
        return areanum;
    }
    VectorCopy(origin, end.as_mut_ptr());
    end[2] += 10.0;
    numareas = trap_AAS_TraceAreas(origin, end.as_mut_ptr(), areas.as_mut_ptr(), null_mut(), 10);
    if numareas > 0 {
        return areas[0];
    }
    0
}

/*
==================
ClientName
==================
*/
#[no_mangle]
pub unsafe extern "C" fn ClientName(client: c_int, name: *mut c_char, size: c_int) -> *mut c_char {
    let mut buf: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];

    if client < 0 || client >= MAX_CLIENTS {
        BotAI_Print(PRT_ERROR, c!("ClientName: client out of range\n") as *mut c_char);
        return c!("[client out of range]") as *mut c_char;
    }
    trap_GetConfigstring(CS_PLAYERS + client, buf.as_mut_ptr(), size_of_val(&buf) as c_int);
    strncpy(name, Info_ValueForKey(buf.as_ptr(), c!("n")), (size - 1) as usize);
    *name.offset((size - 1) as isize) = 0;
    Q_CleanStr(name);
    name
}

/*
==================
ClientSkin
==================
*/
#[no_mangle]
pub unsafe extern "C" fn ClientSkin(client: c_int, skin: *mut c_char, size: c_int) -> *mut c_char {
    let mut buf: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];

    if client < 0 || client >= MAX_CLIENTS {
        BotAI_Print(PRT_ERROR, c!("ClientSkin: client out of range\n") as *mut c_char);
        return c!("[client out of range]") as *mut c_char;
    }
    trap_GetConfigstring(CS_PLAYERS + client, buf.as_mut_ptr(), size_of_val(&buf) as c_int);
    strncpy(skin, Info_ValueForKey(buf.as_ptr(), c!("model")), (size - 1) as usize);
    *skin.offset((size - 1) as isize) = 0;
    skin
}

/// ClientFromName's `static int maxclients`
static mut ClientFromName_maxclients: c_int = 0;

/*
==================
ClientFromName
==================
*/
#[no_mangle]
pub unsafe extern "C" fn ClientFromName(name: *mut c_char) -> c_int {
    let mut i: c_int;
    let mut buf: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];

    if ClientFromName_maxclients == 0 {
        ClientFromName_maxclients = trap_Cvar_VariableIntegerValue(c!("sv_maxclients"));
    }
    i = 0;
    while i < ClientFromName_maxclients && i < MAX_CLIENTS {
        trap_GetConfigstring(CS_PLAYERS + i, buf.as_mut_ptr(), size_of_val(&buf) as c_int);
        Q_CleanStr(buf.as_mut_ptr());
        if Q_stricmp(Info_ValueForKey(buf.as_ptr(), c!("n")), name) == 0 {
            return i;
        }
        i += 1;
    }
    -1
}

/// ClientOnSameTeamFromName's `static int maxclients`
static mut ClientOnSameTeamFromName_maxclients: c_int = 0;

/*
==================
ClientOnSameTeamFromName
==================
*/
#[no_mangle]
pub unsafe extern "C" fn ClientOnSameTeamFromName(bs: *mut bot_state_t, name: *mut c_char) -> c_int {
    let mut i: c_int;
    let mut buf: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];

    if ClientOnSameTeamFromName_maxclients == 0 {
        ClientOnSameTeamFromName_maxclients = trap_Cvar_VariableIntegerValue(c!("sv_maxclients"));
    }
    i = 0;
    while i < ClientOnSameTeamFromName_maxclients && i < MAX_CLIENTS {
        if BotSameTeam(bs, i) == 0 {
            i += 1;
            continue;
        }
        trap_GetConfigstring(CS_PLAYERS + i, buf.as_mut_ptr(), size_of_val(&buf) as c_int);
        Q_CleanStr(buf.as_mut_ptr());
        if Q_stricmp(Info_ValueForKey(buf.as_ptr(), c!("n")), name) == 0 {
            return i;
        }
        i += 1;
    }
    -1
}

/*
==================
stristr
==================
*/
#[no_mangle]
pub unsafe extern "C" fn stristr(mut str_: *mut c_char, charset: *mut c_char) -> *mut c_char {
    let mut i: isize;

    while *str_ != 0 {
        i = 0;
        while *charset.offset(i) != 0 && *str_.offset(i) != 0 {
            if toupper(*charset.offset(i) as c_int) != toupper(*str_.offset(i) as c_int) {
                break;
            }
            i += 1;
        }
        if *charset.offset(i) == 0 {
            return str_;
        }
        str_ = str_.add(1);
    }
    null_mut()
}

/*
==================
EasyClientName
==================
*/
#[no_mangle]
pub unsafe extern "C" fn EasyClientName(client: c_int, buf: *mut c_char, size: c_int) -> *mut c_char {
    let mut i: usize;
    let str1: *mut c_char;
    let str2: *mut c_char;
    let mut ptr: *mut c_char;
    let mut c: c_char;
    let mut name: [c_char; 128] = [0; 128];

    // found in the C: strcpy(name, ClientName(client, name, ...)) copies
    // name onto itself when the client is in range; that copy is skipped
    let n = ClientName(client, name.as_mut_ptr(), size_of_val(&name) as c_int);
    if n != name.as_mut_ptr() {
        strcpy(name.as_mut_ptr(), n);
    }
    i = 0;
    while name[i] != 0 {
        name[i] &= 127;
        i += 1;
    }
    //remove all spaces
    ptr = strstr(name.as_ptr(), c!(" "));
    while !ptr.is_null() {
        memmove(ptr as *mut c_void, ptr.add(1) as *const c_void, strlen(ptr.add(1)) + 1);
        ptr = strstr(name.as_ptr(), c!(" "));
    }
    //check for [x] and ]x[ clan names
    str1 = strstr(name.as_ptr(), c!("["));
    str2 = strstr(name.as_ptr(), c!("]"));
    if !str1.is_null() && !str2.is_null() {
        if str2 > str1 {
            memmove(str1 as *mut c_void, str2.add(1) as *const c_void, strlen(str2.add(1)) + 1);
        } else {
            memmove(str2 as *mut c_void, str1.add(1) as *const c_void, strlen(str1.add(1)) + 1);
        }
    }
    //remove Mr prefix
    if (name[0] == b'm' as c_char || name[0] == b'M' as c_char) && (name[1] == b'r' as c_char || name[1] == b'R' as c_char) {
        memmove(name.as_mut_ptr() as *mut c_void, name.as_ptr().add(2) as *const c_void, strlen(name.as_ptr().add(2)) + 1);
    }
    //only allow lower case alphabet characters
    ptr = name.as_mut_ptr();
    while *ptr != 0 {
        c = *ptr;
        if (c >= b'a' as c_char && c <= b'z' as c_char) || (c >= b'0' as c_char && c <= b'9' as c_char) || c == b'_' as c_char {
            ptr = ptr.add(1);
        } else if c >= b'A' as c_char && c <= b'Z' as c_char {
            *ptr += (b'a' - b'A') as c_char;
            ptr = ptr.add(1);
        } else {
            memmove(ptr as *mut c_void, ptr.add(1) as *const c_void, strlen(ptr.add(1)) + 1);
        }
    }
    strncpy(buf, name.as_ptr(), (size - 1) as usize);
    *buf.offset((size - 1) as isize) = 0;
    buf
}

/*
==================
BotSynonymContext
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotSynonymContext(bs: *mut bot_state_t) -> c_int {
    let mut context: c_int;

    context = CONTEXT_NORMAL | CONTEXT_NEARBYITEM | CONTEXT_NAMES;
    //
    #[cfg(not(missionpack))]
    let ctf = gametype == GT_CTF;
    #[cfg(missionpack)]
    let ctf = gametype == GT_CTF || gametype == GT_1FCTF;
    if ctf {
        if BotTeam(bs) == TEAM_RED {
            context |= CONTEXT_CTFREDTEAM;
        } else {
            context |= CONTEXT_CTFBLUETEAM;
        }
    } else {
        #[cfg(missionpack)]
        if gametype == GT_OBELISK {
            if BotTeam(bs) == TEAM_RED {
                context |= CONTEXT_OBELISKREDTEAM;
            } else {
                context |= CONTEXT_OBELISKBLUETEAM;
            }
        } else if gametype == GT_HARVESTER {
            if BotTeam(bs) == TEAM_RED {
                context |= CONTEXT_HARVESTERREDTEAM;
            } else {
                context |= CONTEXT_HARVESTERBLUETEAM;
            }
        }
    }
    context
}

/*
==================
BotChooseWeapon
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotChooseWeapon(bs: *mut bot_state_t) {
    let newweaponnum: c_int;

    if (*bs).cur_ps.weaponstate == WEAPON_RAISING || (*bs).cur_ps.weaponstate == WEAPON_DROPPING {
        trap_EA_SelectWeapon((*bs).client, (*bs).weaponnum);
    } else {
        newweaponnum = trap_BotChooseBestFightWeapon((*bs).ws, (*bs).inventory.as_mut_ptr());
        if (*bs).weaponnum != newweaponnum {
            (*bs).weaponchange_time = FloatTime();
        }
        (*bs).weaponnum = newweaponnum;
        //BotAI_Print(PRT_MESSAGE, "bs->weaponnum = %d\n", bs->weaponnum);
        trap_EA_SelectWeapon((*bs).client, (*bs).weaponnum);
    }
}

/*
==================
BotSetupForMovement
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotSetupForMovement(bs: *mut bot_state_t) {
    let mut initmove: bot_initmove_t = core::mem::zeroed();

    memset(&mut initmove as *mut _ as *mut c_void, 0, size_of::<bot_initmove_t>());
    VectorCopy((*bs).cur_ps.origin.as_ptr(), initmove.origin.as_mut_ptr());
    VectorCopy((*bs).cur_ps.velocity.as_ptr(), initmove.velocity.as_mut_ptr());
    VectorClear(initmove.viewoffset.as_mut_ptr());
    initmove.viewoffset[2] += (*bs).cur_ps.viewheight as f32;
    initmove.entitynum = (*bs).entitynum;
    initmove.client = (*bs).client;
    initmove.thinktime = (*bs).thinktime;
    //set the onground flag
    if (*bs).cur_ps.groundEntityNum != ENTITYNUM_NONE {
        initmove.or_moveflags |= MFL_ONGROUND;
    }
    //set the teleported flag
    if ((*bs).cur_ps.pm_flags & PMF_TIME_KNOCKBACK) != 0 && ((*bs).cur_ps.pm_time > 0) {
        initmove.or_moveflags |= MFL_TELEPORTED;
    }
    //set the waterjump flag
    if ((*bs).cur_ps.pm_flags & PMF_TIME_WATERJUMP) != 0 && ((*bs).cur_ps.pm_time > 0) {
        initmove.or_moveflags |= MFL_WATERJUMP;
    }
    //set presence type
    if (*bs).cur_ps.pm_flags & PMF_DUCKED != 0 {
        initmove.presencetype = PRESENCE_CROUCH;
    } else {
        initmove.presencetype = PRESENCE_NORMAL;
    }
    //
    if (*bs).walker as f64 > 0.5 {
        initmove.or_moveflags |= MFL_WALK;
    }
    //
    VectorCopy((*bs).viewangles.as_ptr(), initmove.viewangles.as_mut_ptr());
    //
    trap_BotInitMoveState((*bs).ms, &mut initmove as *mut _ as *mut c_void);
}

/*
==================
BotCheckItemPickup
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotCheckItemPickup(bs: *mut bot_state_t, oldinventory: *mut c_int) {
    #[cfg(missionpack)]
    {
        let mut offence: c_int;
        let leader: c_int;
        let old = |i: c_int| *oldinventory.offset(i as isize);

        if gametype <= GT_TEAM {
            return;
        }

        offence = -1;
        // go into offence if picked up the kamikaze or invulnerability
        if old(INVENTORY_KAMIKAZE) == 0 && (*bs).inventory[INVENTORY_KAMIKAZE as usize] >= 1 {
            offence = qtrue;
        }
        if old(INVENTORY_INVULNERABILITY) == 0 && (*bs).inventory[INVENTORY_INVULNERABILITY as usize] >= 1 {
            offence = qtrue;
        }
        // if not already wearing the kamikaze or invulnerability
        if (*bs).inventory[INVENTORY_KAMIKAZE as usize] == 0 && (*bs).inventory[INVENTORY_INVULNERABILITY as usize] == 0 {
            if old(INVENTORY_SCOUT) == 0 && (*bs).inventory[INVENTORY_SCOUT as usize] >= 1 {
                offence = qtrue;
            }
            if old(INVENTORY_GUARD) == 0 && (*bs).inventory[INVENTORY_GUARD as usize] >= 1 {
                offence = qtrue;
            }
            if old(INVENTORY_DOUBLER) == 0 && (*bs).inventory[INVENTORY_DOUBLER as usize] >= 1 {
                offence = qfalse;
            }
            if old(INVENTORY_AMMOREGEN) == 0 && (*bs).inventory[INVENTORY_AMMOREGEN as usize] >= 1 {
                offence = qfalse;
            }
        }

        if offence >= 0 {
            leader = ClientFromName((*bs).teamleader.as_mut_ptr());
            if offence != 0 {
                if (*bs).teamtaskpreference & TEAMTP_ATTACKER == 0 {
                    // if we have a bot team leader
                    if BotTeamLeader(bs) != 0 {
                        // tell the leader we want to be on offence
                        BotVoiceChat(bs, leader, VOICECHAT_WANTONOFFENSE as *mut c_char);
                        //BotAI_BotInitialChat(bs, "wantoffence", NULL);
                        //trap_BotEnterChat(bs->cs, leader, CHAT_TELL);
                    } else if g_spSkill.integer <= 3 {
                        if (*bs).ltgtype != LTG_GETFLAG && (*bs).ltgtype != LTG_ATTACKENEMYBASE && (*bs).ltgtype != LTG_HARVEST {
                            //
                            if (gametype != GT_CTF || ((*bs).redflagstatus == 0 && (*bs).blueflagstatus == 0))
                                && (gametype != GT_1FCTF || (*bs).neutralflagstatus == 0)
                            {
                                // tell the leader we want to be on offence
                                BotVoiceChat(bs, leader, VOICECHAT_WANTONOFFENSE as *mut c_char);
                                //BotAI_BotInitialChat(bs, "wantoffence", NULL);
                                //trap_BotEnterChat(bs->cs, leader, CHAT_TELL);
                            }
                        }
                        (*bs).teamtaskpreference |= TEAMTP_ATTACKER;
                    }
                }
                (*bs).teamtaskpreference &= !TEAMTP_DEFENDER;
            } else {
                if (*bs).teamtaskpreference & TEAMTP_DEFENDER == 0 {
                    // if we have a bot team leader
                    if BotTeamLeader(bs) != 0 {
                        // tell the leader we want to be on defense
                        BotVoiceChat(bs, -1, VOICECHAT_WANTONDEFENSE as *mut c_char);
                        //BotAI_BotInitialChat(bs, "wantdefence", NULL);
                        //trap_BotEnterChat(bs->cs, leader, CHAT_TELL);
                    } else if g_spSkill.integer <= 3 {
                        if (*bs).ltgtype != LTG_DEFENDKEYAREA {
                            //
                            if (gametype != GT_CTF || ((*bs).redflagstatus == 0 && (*bs).blueflagstatus == 0))
                                && (gametype != GT_1FCTF || (*bs).neutralflagstatus == 0)
                            {
                                // tell the leader we want to be on defense
                                BotVoiceChat(bs, -1, VOICECHAT_WANTONDEFENSE as *mut c_char);
                                //BotAI_BotInitialChat(bs, "wantdefence", NULL);
                                //trap_BotEnterChat(bs->cs, leader, CHAT_TELL);
                            }
                        }
                    }
                    (*bs).teamtaskpreference |= TEAMTP_DEFENDER;
                }
                (*bs).teamtaskpreference &= !TEAMTP_ATTACKER;
            }
        }
    }
}

/*
==================
BotUpdateInventory
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotUpdateInventory(bs: *mut bot_state_t) {
    let mut oldinventory: [c_int; MAX_ITEMS as usize] = [0; MAX_ITEMS as usize];
    let ps = addr_of_mut!((*bs).cur_ps);
    let inv = addr_of_mut!((*bs).inventory) as *mut c_int;
    let set = |i: c_int, v: c_int| *inv.offset(i as isize) = v;
    let has = |w: c_int| ((*ps).stats[STAT_WEAPONS as usize] & (1 << w) != 0) as c_int;

    memcpy(oldinventory.as_mut_ptr() as *mut c_void, inv as *const c_void, size_of_val(&oldinventory));
    //armor
    set(INVENTORY_ARMOR, (*ps).stats[STAT_ARMOR as usize]);
    //weapons
    set(INVENTORY_GAUNTLET, has(WP_GAUNTLET));
    set(INVENTORY_SHOTGUN, has(WP_SHOTGUN));
    set(INVENTORY_MACHINEGUN, has(WP_MACHINEGUN));
    set(INVENTORY_GRENADELAUNCHER, has(WP_GRENADE_LAUNCHER));
    set(INVENTORY_ROCKETLAUNCHER, has(WP_ROCKET_LAUNCHER));
    set(INVENTORY_LIGHTNING, has(WP_LIGHTNING));
    set(INVENTORY_RAILGUN, has(WP_RAILGUN));
    set(INVENTORY_PLASMAGUN, has(WP_PLASMAGUN));
    set(INVENTORY_BFG10K, has(WP_BFG));
    set(INVENTORY_GRAPPLINGHOOK, has(WP_GRAPPLING_HOOK));
    #[cfg(missionpack)]
    {
        set(INVENTORY_NAILGUN, has(WP_NAILGUN));
        set(INVENTORY_PROXLAUNCHER, has(WP_PROX_LAUNCHER));
        set(INVENTORY_CHAINGUN, has(WP_CHAINGUN));
    }
    //ammo
    set(INVENTORY_SHELLS, (*ps).ammo[WP_SHOTGUN as usize]);
    set(INVENTORY_BULLETS, (*ps).ammo[WP_MACHINEGUN as usize]);
    set(INVENTORY_GRENADES, (*ps).ammo[WP_GRENADE_LAUNCHER as usize]);
    set(INVENTORY_CELLS, (*ps).ammo[WP_PLASMAGUN as usize]);
    set(INVENTORY_LIGHTNINGAMMO, (*ps).ammo[WP_LIGHTNING as usize]);
    set(INVENTORY_ROCKETS, (*ps).ammo[WP_ROCKET_LAUNCHER as usize]);
    set(INVENTORY_SLUGS, (*ps).ammo[WP_RAILGUN as usize]);
    set(INVENTORY_BFGAMMO, (*ps).ammo[WP_BFG as usize]);
    #[cfg(missionpack)]
    {
        set(INVENTORY_NAILS, (*ps).ammo[WP_NAILGUN as usize]);
        set(INVENTORY_MINES, (*ps).ammo[WP_PROX_LAUNCHER as usize]);
        set(INVENTORY_BELT, (*ps).ammo[WP_CHAINGUN as usize]);
    }
    //powerups
    set(INVENTORY_HEALTH, (*ps).stats[STAT_HEALTH as usize]);
    set(INVENTORY_TELEPORTER, ((*ps).stats[STAT_HOLDABLE_ITEM as usize] == MODELINDEX_TELEPORTER) as c_int);
    set(INVENTORY_MEDKIT, ((*ps).stats[STAT_HOLDABLE_ITEM as usize] == MODELINDEX_MEDKIT) as c_int);
    #[cfg(missionpack)]
    {
        set(INVENTORY_KAMIKAZE, ((*ps).stats[STAT_HOLDABLE_ITEM as usize] == MODELINDEX_KAMIKAZE) as c_int);
        set(INVENTORY_PORTAL, ((*ps).stats[STAT_HOLDABLE_ITEM as usize] == MODELINDEX_PORTAL) as c_int);
        set(INVENTORY_INVULNERABILITY, ((*ps).stats[STAT_HOLDABLE_ITEM as usize] == MODELINDEX_INVULNERABILITY) as c_int);
    }
    set(INVENTORY_QUAD, ((*ps).powerups[PW_QUAD as usize] != 0) as c_int);
    set(INVENTORY_ENVIRONMENTSUIT, ((*ps).powerups[PW_BATTLESUIT as usize] != 0) as c_int);
    set(INVENTORY_HASTE, ((*ps).powerups[PW_HASTE as usize] != 0) as c_int);
    set(INVENTORY_INVISIBILITY, ((*ps).powerups[PW_INVIS as usize] != 0) as c_int);
    set(INVENTORY_REGEN, ((*ps).powerups[PW_REGEN as usize] != 0) as c_int);
    set(INVENTORY_FLIGHT, ((*ps).powerups[PW_FLIGHT as usize] != 0) as c_int);
    #[cfg(missionpack)]
    {
        set(INVENTORY_SCOUT, ((*ps).stats[STAT_PERSISTANT_POWERUP as usize] == MODELINDEX_SCOUT) as c_int);
        set(INVENTORY_GUARD, ((*ps).stats[STAT_PERSISTANT_POWERUP as usize] == MODELINDEX_GUARD) as c_int);
        set(INVENTORY_DOUBLER, ((*ps).stats[STAT_PERSISTANT_POWERUP as usize] == MODELINDEX_DOUBLER) as c_int);
        set(INVENTORY_AMMOREGEN, ((*ps).stats[STAT_PERSISTANT_POWERUP as usize] == MODELINDEX_AMMOREGEN) as c_int);
    }
    set(INVENTORY_REDFLAG, ((*ps).powerups[PW_REDFLAG as usize] != 0) as c_int);
    set(INVENTORY_BLUEFLAG, ((*ps).powerups[PW_BLUEFLAG as usize] != 0) as c_int);
    #[cfg(missionpack)]
    {
        set(INVENTORY_NEUTRALFLAG, ((*ps).powerups[PW_NEUTRALFLAG as usize] != 0) as c_int);
        if BotTeam(bs) == TEAM_RED {
            set(INVENTORY_REDCUBE, (*ps).generic1);
            set(INVENTORY_BLUECUBE, 0);
        } else {
            set(INVENTORY_REDCUBE, 0);
            set(INVENTORY_BLUECUBE, (*ps).generic1);
        }
    }
    BotCheckItemPickup(bs, oldinventory.as_mut_ptr());
}

/*
==================
BotUpdateBattleInventory
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotUpdateBattleInventory(bs: *mut bot_state_t, enemy: c_int) {
    let mut dir: vec3_t = [0.0; 3];
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();

    BotEntityInfo(enemy, &mut entinfo);
    VectorSubtract(entinfo.origin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
    (*bs).inventory[ENEMY_HEIGHT as usize] = c_ftoi(dir[2]);
    dir[2] = 0.0;
    (*bs).inventory[ENEMY_HORIZONTAL_DIST as usize] = c_ftoi(VectorLength(dir.as_ptr()));
    //FIXME: add num visible enemies and num visible team mates to the inventory
}

/*
==================
BotUseKamikaze
==================
*/
#[cfg(missionpack)]
const KAMIKAZE_DIST: c_int = 1024;

#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn BotUseKamikaze(bs: *mut bot_state_t) {
    let mut c: c_int;
    let mut teammates: c_int = 0;
    let mut enemies: c_int = 0;
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let mut dir: vec3_t = [0.0; 3];
    let mut target: vec3_t = [0.0; 3];
    let goal: *mut bot_goal_t;
    let mut trace: bsp_trace_t = core::mem::zeroed();
    // Square(KAMIKAZE_DIST), an int
    let sq_dist = (KAMIKAZE_DIST * KAMIKAZE_DIST) as f32;

    //if the bot has no kamikaze
    if (*bs).inventory[INVENTORY_KAMIKAZE as usize] <= 0 {
        return;
    }
    if (*bs).kamikaze_time > FloatTime() {
        return;
    }
    (*bs).kamikaze_time = (FloatTime() as f64 + 0.2) as f32;
    if gametype == GT_CTF {
        //never use kamikaze if the team flag carrier is visible
        if BotCTFCarryingFlag(bs) != 0 {
            return;
        }
        c = BotTeamFlagCarrierVisible(bs);
        if c >= 0 {
            BotEntityInfo(c, &mut entinfo);
            VectorSubtract(entinfo.origin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
            if VectorLengthSquared(dir.as_ptr()) < sq_dist {
                return;
            }
        }
        c = BotEnemyFlagCarrierVisible(bs);
        if c >= 0 {
            BotEntityInfo(c, &mut entinfo);
            VectorSubtract(entinfo.origin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
            if VectorLengthSquared(dir.as_ptr()) < sq_dist {
                trap_EA_Use((*bs).client);
                return;
            }
        }
    } else if gametype == GT_1FCTF {
        //never use kamikaze if the team flag carrier is visible
        if Bot1FCTFCarryingFlag(bs) != 0 {
            return;
        }
        c = BotTeamFlagCarrierVisible(bs);
        if c >= 0 {
            BotEntityInfo(c, &mut entinfo);
            VectorSubtract(entinfo.origin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
            if VectorLengthSquared(dir.as_ptr()) < sq_dist {
                return;
            }
        }
        c = BotEnemyFlagCarrierVisible(bs);
        if c >= 0 {
            BotEntityInfo(c, &mut entinfo);
            VectorSubtract(entinfo.origin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
            if VectorLengthSquared(dir.as_ptr()) < sq_dist {
                trap_EA_Use((*bs).client);
                return;
            }
        }
    } else if gametype == GT_OBELISK {
        goal = match BotTeam(bs) {
            TEAM_RED => addr_of_mut!(blueobelisk),
            _ => addr_of_mut!(redobelisk),
        };
        //if the obelisk is visible
        VectorCopy((*goal).origin.as_ptr(), target.as_mut_ptr());
        target[2] += 1.0;
        VectorSubtract((*bs).origin.as_ptr(), target.as_ptr(), dir.as_mut_ptr());
        // Square(KAMIKAZE_DIST * 0.9), a double
        let d = KAMIKAZE_DIST as f64 * 0.9;
        if (VectorLengthSquared(dir.as_ptr()) as f64) < d * d {
            BotAI_Trace(&mut trace, (*bs).eye.as_mut_ptr(), null_mut(), null_mut(), target.as_mut_ptr(), (*bs).client, CONTENTS_SOLID);
            if trace.fraction >= 1.0 || trace.ent == (*goal).entitynum {
                trap_EA_Use((*bs).client);
                return;
            }
        }
    } else if gametype == GT_HARVESTER {
        //
        if BotHarvesterCarryingCubes(bs) != 0 {
            return;
        }
        //never use kamikaze if a team mate carrying cubes is visible
        c = BotTeamCubeCarrierVisible(bs);
        if c >= 0 {
            BotEntityInfo(c, &mut entinfo);
            VectorSubtract(entinfo.origin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
            if VectorLengthSquared(dir.as_ptr()) < sq_dist {
                return;
            }
        }
        c = BotEnemyCubeCarrierVisible(bs);
        if c >= 0 {
            BotEntityInfo(c, &mut entinfo);
            VectorSubtract(entinfo.origin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
            if VectorLengthSquared(dir.as_ptr()) < sq_dist {
                trap_EA_Use((*bs).client);
                return;
            }
        }
    }
    //
    BotVisibleTeamMatesAndEnemies(bs, &mut teammates, &mut enemies, KAMIKAZE_DIST as f32);
    //
    if enemies > 2 && enemies > teammates.wrapping_add(1) {
        trap_EA_Use((*bs).client);
        return;
    }
}

/// BotUseInvulnerability's repeated "if the goal is near and visible from
/// the eye then use the invulnerability" (range is the C's Square() argument)
#[cfg(missionpack)]
unsafe fn use_if_goal_visible(bs: *mut bot_state_t, goal: *mut bot_goal_t, range: c_int) -> bool {
    let mut dir: vec3_t = [0.0; 3];
    let mut target: vec3_t = [0.0; 3];
    let mut trace: bsp_trace_t = core::mem::zeroed();

    VectorCopy((*goal).origin.as_ptr(), target.as_mut_ptr());
    target[2] += 1.0;
    VectorSubtract((*bs).origin.as_ptr(), target.as_ptr(), dir.as_mut_ptr());
    if VectorLengthSquared(dir.as_ptr()) < (range * range) as f32 {
        BotAI_Trace(&mut trace, (*bs).eye.as_mut_ptr(), null_mut(), null_mut(), target.as_mut_ptr(), (*bs).client, CONTENTS_SOLID);
        if trace.fraction >= 1.0 || trace.ent == (*goal).entitynum {
            trap_EA_Use((*bs).client);
            return true;
        }
    }
    false
}

/*
==================
BotUseInvulnerability
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn BotUseInvulnerability(bs: *mut bot_state_t) {
    let c: c_int;
    let goal: *mut bot_goal_t;

    //if the bot has no invulnerability
    if (*bs).inventory[INVENTORY_INVULNERABILITY as usize] <= 0 {
        return;
    }
    if (*bs).invulnerability_time > FloatTime() {
        return;
    }
    (*bs).invulnerability_time = (FloatTime() as f64 + 0.2) as f32;
    if gametype == GT_CTF {
        //never use kamikaze if the team flag carrier is visible
        if BotCTFCarryingFlag(bs) != 0 {
            return;
        }
        c = BotEnemyFlagCarrierVisible(bs);
        if c >= 0 {
            return;
        }
        //if near enemy flag and the flag is visible
        goal = match BotTeam(bs) {
            TEAM_RED => addr_of_mut!(ctf_blueflag),
            _ => addr_of_mut!(ctf_redflag),
        };
        //if the obelisk is visible
        if use_if_goal_visible(bs, goal, 200) {
            return;
        }
    } else if gametype == GT_1FCTF {
        //never use kamikaze if the team flag carrier is visible
        if Bot1FCTFCarryingFlag(bs) != 0 {
            return;
        }
        c = BotEnemyFlagCarrierVisible(bs);
        if c >= 0 {
            return;
        }
        //if near enemy flag and the flag is visible
        goal = match BotTeam(bs) {
            TEAM_RED => addr_of_mut!(ctf_blueflag),
            _ => addr_of_mut!(ctf_redflag),
        };
        //if the obelisk is visible
        if use_if_goal_visible(bs, goal, 200) {
            return;
        }
    } else if gametype == GT_OBELISK {
        goal = match BotTeam(bs) {
            TEAM_RED => addr_of_mut!(blueobelisk),
            _ => addr_of_mut!(redobelisk),
        };
        //if the obelisk is visible
        if use_if_goal_visible(bs, goal, 300) {
            return;
        }
    } else if gametype == GT_HARVESTER {
        //
        if BotHarvesterCarryingCubes(bs) != 0 {
            return;
        }
        c = BotEnemyCubeCarrierVisible(bs);
        if c >= 0 {
            return;
        }
        //if near enemy base and enemy base is visible
        goal = match BotTeam(bs) {
            TEAM_RED => addr_of_mut!(blueobelisk),
            _ => addr_of_mut!(redobelisk),
        };
        //if the obelisk is visible
        if use_if_goal_visible(bs, goal, 200) {
            return;
        }
    }
}

/*
==================
BotBattleUseItems
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotBattleUseItems(bs: *mut bot_state_t) {
    if (*bs).inventory[INVENTORY_HEALTH as usize] < 40 {
        if (*bs).inventory[INVENTORY_TELEPORTER as usize] > 0 {
            #[cfg(not(missionpack))]
            let carrying = BotCTFCarryingFlag(bs) != 0;
            #[cfg(missionpack)]
            let carrying = BotCTFCarryingFlag(bs) != 0 || Bot1FCTFCarryingFlag(bs) != 0 || BotHarvesterCarryingCubes(bs) != 0;
            if !carrying {
                trap_EA_Use((*bs).client);
            }
        }
    }
    if (*bs).inventory[INVENTORY_HEALTH as usize] < 60 {
        if (*bs).inventory[INVENTORY_MEDKIT as usize] > 0 {
            trap_EA_Use((*bs).client);
        }
    }
    #[cfg(missionpack)]
    {
        BotUseKamikaze(bs);
        BotUseInvulnerability(bs);
    }
}

/*
==================
BotSetTeleportTime
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotSetTeleportTime(bs: *mut bot_state_t) {
    if ((*bs).cur_ps.eFlags ^ (*bs).last_eFlags) & EF_TELEPORT_BIT != 0 {
        (*bs).teleport_time = FloatTime();
    }
    (*bs).last_eFlags = (*bs).cur_ps.eFlags;
}

/*
==================
BotIsDead
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotIsDead(bs: *mut bot_state_t) -> qboolean {
    ((*bs).cur_ps.pm_type == PM_DEAD) as qboolean
}

/*
==================
BotIsObserver
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotIsObserver(bs: *mut bot_state_t) -> qboolean {
    let mut buf: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];
    if (*bs).cur_ps.pm_type == PM_SPECTATOR {
        return qtrue;
    }
    trap_GetConfigstring(CS_PLAYERS + (*bs).client, buf.as_mut_ptr(), size_of_val(&buf) as c_int);
    if atoi(Info_ValueForKey(buf.as_ptr(), c!("t"))) == TEAM_SPECTATOR {
        return qtrue;
    }
    qfalse
}

/*
==================
BotIntermission
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotIntermission(bs: *mut bot_state_t) -> qboolean {
    //NOTE: we shouldn't be looking at the game code...
    if level.intermissiontime != 0 {
        return qtrue;
    }
    ((*bs).cur_ps.pm_type == PM_FREEZE || (*bs).cur_ps.pm_type == PM_INTERMISSION) as qboolean
}

/*
==================
BotInLavaOrSlime
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotInLavaOrSlime(bs: *mut bot_state_t) -> qboolean {
    let mut feet: vec3_t = [0.0; 3];

    VectorCopy((*bs).origin.as_ptr(), feet.as_mut_ptr());
    feet[2] -= 23.0;
    trap_AAS_PointContents(feet.as_mut_ptr()) & (CONTENTS_LAVA | CONTENTS_SLIME)
}

/*
==================
BotCreateWayPoint
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotCreateWayPoint(name: *mut c_char, origin: *mut vec_t, areanum: c_int) -> *mut bot_waypoint_t {
    let wp: *mut bot_waypoint_t;
    let waypointmins: vec3_t = [-8.0, -8.0, -8.0];
    let waypointmaxs: vec3_t = [8.0, 8.0, 8.0];

    wp = botai_freewaypoints;
    if wp.is_null() {
        BotAI_Print(PRT_WARNING, c!("BotCreateWayPoint: Out of waypoints\n") as *mut c_char);
        return null_mut();
    }
    botai_freewaypoints = (*botai_freewaypoints).next;

    Q_strncpyz((*wp).name.as_mut_ptr(), name, size_of_val(&(*wp).name) as c_int);
    VectorCopy(origin, (*wp).goal.origin.as_mut_ptr());
    VectorCopy(waypointmins.as_ptr(), (*wp).goal.mins.as_mut_ptr());
    VectorCopy(waypointmaxs.as_ptr(), (*wp).goal.maxs.as_mut_ptr());
    (*wp).goal.areanum = areanum;
    (*wp).next = null_mut();
    (*wp).prev = null_mut();
    wp
}

/*
==================
BotFindWayPoint
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotFindWayPoint(waypoints: *mut bot_waypoint_t, name: *mut c_char) -> *mut bot_waypoint_t {
    let mut wp: *mut bot_waypoint_t;

    wp = waypoints;
    while !wp.is_null() {
        if Q_stricmp((*wp).name.as_ptr(), name) == 0 {
            return wp;
        }
        wp = (*wp).next;
    }
    null_mut()
}

/*
==================
BotFreeWaypoints
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotFreeWaypoints(mut wp: *mut bot_waypoint_t) {
    let mut nextwp: *mut bot_waypoint_t;

    while !wp.is_null() {
        nextwp = (*wp).next;
        (*wp).next = botai_freewaypoints;
        botai_freewaypoints = wp;
        wp = nextwp;
    }
}

/*
==================
BotInitWaypoints
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotInitWaypoints() {
    let mut i: usize;

    botai_freewaypoints = null_mut();
    i = 0;
    while i < MAX_WAYPOINTS {
        botai_waypoints[i].next = botai_freewaypoints;
        botai_freewaypoints = addr_of_mut!(botai_waypoints[i]);
        i += 1;
    }
}

/*
==================
TeamPlayIsOn
==================
*/
#[no_mangle]
pub unsafe extern "C" fn TeamPlayIsOn() -> c_int {
    (gametype >= GT_TEAM) as c_int
}

/*
==================
BotAggression
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotAggression(bs: *mut bot_state_t) -> f32 {
    let inv = |i: c_int| (*bs).inventory[i as usize];
    //if the bot has quad
    if inv(INVENTORY_QUAD) != 0 {
        //if the bot is not holding the gauntlet or the enemy is really nearby
        if (*bs).weaponnum != WP_GAUNTLET || inv(ENEMY_HORIZONTAL_DIST) < 80 {
            return 70.0;
        }
    }
    //if the enemy is located way higher than the bot
    if inv(ENEMY_HEIGHT) > 200 {
        return 0.0;
    }
    //if the bot is very low on health
    if inv(INVENTORY_HEALTH) < 60 {
        return 0.0;
    }
    //if the bot is low on health
    if inv(INVENTORY_HEALTH) < 80 {
        //if the bot has insufficient armor
        if inv(INVENTORY_ARMOR) < 40 {
            return 0.0;
        }
    }
    //if the bot can use the bfg
    if inv(INVENTORY_BFG10K) > 0 && inv(INVENTORY_BFGAMMO) > 7 {
        return 100.0;
    }
    //if the bot can use the railgun
    if inv(INVENTORY_RAILGUN) > 0 && inv(INVENTORY_SLUGS) > 5 {
        return 95.0;
    }
    //if the bot can use the lightning gun
    if inv(INVENTORY_LIGHTNING) > 0 && inv(INVENTORY_LIGHTNINGAMMO) > 50 {
        return 90.0;
    }
    //if the bot can use the rocketlauncher
    if inv(INVENTORY_ROCKETLAUNCHER) > 0 && inv(INVENTORY_ROCKETS) > 5 {
        return 90.0;
    }
    //if the bot can use the plasmagun
    if inv(INVENTORY_PLASMAGUN) > 0 && inv(INVENTORY_CELLS) > 40 {
        return 85.0;
    }
    //if the bot can use the grenade launcher
    if inv(INVENTORY_GRENADELAUNCHER) > 0 && inv(INVENTORY_GRENADES) > 10 {
        return 80.0;
    }
    //if the bot can use the shotgun
    if inv(INVENTORY_SHOTGUN) > 0 && inv(INVENTORY_SHELLS) > 10 {
        return 50.0;
    }
    //otherwise the bot is not feeling too good
    0.0
}

/*
==================
BotFeelingBad
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotFeelingBad(bs: *mut bot_state_t) -> f32 {
    if (*bs).weaponnum == WP_GAUNTLET {
        return 100.0;
    }
    if (*bs).inventory[INVENTORY_HEALTH as usize] < 40 {
        return 100.0;
    }
    if (*bs).weaponnum == WP_MACHINEGUN {
        return 90.0;
    }
    if (*bs).inventory[INVENTORY_HEALTH as usize] < 60 {
        return 80.0;
    }
    0.0
}

/*
==================
BotWantsToRetreat
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotWantsToRetreat(bs: *mut bot_state_t) -> c_int {
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();

    if gametype == GT_CTF {
        //always retreat when carrying a CTF flag
        if BotCTFCarryingFlag(bs) != 0 {
            return qtrue;
        }
    } else {
        #[cfg(missionpack)]
        if gametype == GT_1FCTF {
            //if carrying the flag then always retreat
            if Bot1FCTFCarryingFlag(bs) != 0 {
                return qtrue;
            }
        } else if gametype == GT_OBELISK {
            //the bots should be dedicated to attacking the enemy obelisk
            if (*bs).ltgtype == LTG_ATTACKENEMYBASE {
                if (*bs).enemy != redobelisk.entitynum || (*bs).enemy != blueobelisk.entitynum {
                    return qtrue;
                }
            }
            if BotFeelingBad(bs) > 50.0 {
                return qtrue;
            }
            return qfalse;
        } else if gametype == GT_HARVESTER {
            //if carrying cubes then always retreat
            if BotHarvesterCarryingCubes(bs) != 0 {
                return qtrue;
            }
        }
    }
    //
    if (*bs).enemy >= 0 {
        //if the enemy is carrying a flag
        BotEntityInfo((*bs).enemy, &mut entinfo);
        if EntityCarriesFlag(&mut entinfo) != 0 {
            return qfalse;
        }
    }
    //if the bot is getting the flag
    if (*bs).ltgtype == LTG_GETFLAG {
        return qtrue;
    }
    //
    if BotAggression(bs) < 50.0 {
        return qtrue;
    }
    qfalse
}

/*
==================
BotWantsToChase
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotWantsToChase(bs: *mut bot_state_t) -> c_int {
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();

    if gametype == GT_CTF {
        //never chase when carrying a CTF flag
        if BotCTFCarryingFlag(bs) != 0 {
            return qfalse;
        }
        //always chase if the enemy is carrying a flag
        BotEntityInfo((*bs).enemy, &mut entinfo);
        if EntityCarriesFlag(&mut entinfo) != 0 {
            return qtrue;
        }
    } else {
        #[cfg(missionpack)]
        if gametype == GT_1FCTF {
            //never chase if carrying the flag
            if Bot1FCTFCarryingFlag(bs) != 0 {
                return qfalse;
            }
            //always chase if the enemy is carrying a flag
            BotEntityInfo((*bs).enemy, &mut entinfo);
            if EntityCarriesFlag(&mut entinfo) != 0 {
                return qtrue;
            }
        } else if gametype == GT_OBELISK {
            //the bots should be dedicated to attacking the enemy obelisk
            if (*bs).ltgtype == LTG_ATTACKENEMYBASE {
                if (*bs).enemy != redobelisk.entitynum || (*bs).enemy != blueobelisk.entitynum {
                    return qfalse;
                }
            }
        } else if gametype == GT_HARVESTER {
            //never chase if carrying cubes
            if BotHarvesterCarryingCubes(bs) != 0 {
                return qfalse;
            }
        }
    }
    //if the bot is getting the flag
    if (*bs).ltgtype == LTG_GETFLAG {
        return qfalse;
    }
    //
    if BotAggression(bs) > 50.0 {
        return qtrue;
    }
    qfalse
}

/*
==================
BotWantsToHelp
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotWantsToHelp(_bs: *mut bot_state_t) -> c_int {
    qtrue
}

/*
==================
BotCanAndWantsToRocketJump
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotCanAndWantsToRocketJump(bs: *mut bot_state_t) -> c_int {
    let rocketjumper: f32;

    //if rocket jumping is disabled
    if bot_rocketjump.integer == 0 {
        return qfalse;
    }
    //if no rocket launcher
    if (*bs).inventory[INVENTORY_ROCKETLAUNCHER as usize] <= 0 {
        return qfalse;
    }
    //if low on rockets
    if (*bs).inventory[INVENTORY_ROCKETS as usize] < 3 {
        return qfalse;
    }
    //never rocket jump with the Quad
    if (*bs).inventory[INVENTORY_QUAD as usize] != 0 {
        return qfalse;
    }
    //if low on health
    if (*bs).inventory[INVENTORY_HEALTH as usize] < 60 {
        return qfalse;
    }
    //if not full health
    if (*bs).inventory[INVENTORY_HEALTH as usize] < 90 {
        //if the bot has insufficient armor
        if (*bs).inventory[INVENTORY_ARMOR as usize] < 40 {
            return qfalse;
        }
    }
    rocketjumper = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_WEAPONJUMPING, 0.0, 1.0);
    if (rocketjumper as f64) < 0.5 {
        return qfalse;
    }
    qtrue
}

/*
==================
BotHasPersistantPowerupAndWeapon
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotHasPersistantPowerupAndWeapon(bs: *mut bot_state_t) -> c_int {
    let inv = |i: c_int| (*bs).inventory[i as usize];
    #[cfg(missionpack)]
    {
        // if the bot does not have a persistant powerup
        if inv(INVENTORY_SCOUT) == 0 && inv(INVENTORY_GUARD) == 0 && inv(INVENTORY_DOUBLER) == 0 && inv(INVENTORY_AMMOREGEN) == 0 {
            return qfalse;
        }
    }
    //if the bot is very low on health
    if inv(INVENTORY_HEALTH) < 60 {
        return qfalse;
    }
    //if the bot is low on health
    if inv(INVENTORY_HEALTH) < 80 {
        //if the bot has insufficient armor
        if inv(INVENTORY_ARMOR) < 40 {
            return qfalse;
        }
    }
    //if the bot can use the bfg
    if inv(INVENTORY_BFG10K) > 0 && inv(INVENTORY_BFGAMMO) > 7 {
        return qtrue;
    }
    //if the bot can use the railgun
    if inv(INVENTORY_RAILGUN) > 0 && inv(INVENTORY_SLUGS) > 5 {
        return qtrue;
    }
    //if the bot can use the lightning gun
    if inv(INVENTORY_LIGHTNING) > 0 && inv(INVENTORY_LIGHTNINGAMMO) > 50 {
        return qtrue;
    }
    //if the bot can use the rocketlauncher
    if inv(INVENTORY_ROCKETLAUNCHER) > 0 && inv(INVENTORY_ROCKETS) > 5 {
        return qtrue;
    }
    //
    if inv(INVENTORY_NAILGUN) > 0 && inv(INVENTORY_NAILS) > 5 {
        return qtrue;
    }
    //
    if inv(INVENTORY_PROXLAUNCHER) > 0 && inv(INVENTORY_MINES) > 5 {
        return qtrue;
    }
    //
    if inv(INVENTORY_CHAINGUN) > 0 && inv(INVENTORY_BELT) > 40 {
        return qtrue;
    }
    //if the bot can use the plasmagun
    if inv(INVENTORY_PLASMAGUN) > 0 && inv(INVENTORY_CELLS) > 20 {
        return qtrue;
    }
    qfalse
}

/*
==================
BotGoCamp
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotGoCamp(bs: *mut bot_state_t, goal: *mut bot_goal_t) {
    let camper: f32;

    (*bs).decisionmaker = (*bs).client;
    //set message time to zero so bot will NOT show any message
    (*bs).teammessage_time = 0.0;
    //set the ltg type
    (*bs).ltgtype = LTG_CAMP;
    //set the team goal
    (*bs).teamgoal = *goal;
    //get the team goal time
    camper = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CAMPER, 0.0, 1.0);
    if camper as f64 > 0.99 {
        (*bs).teamgoal_time = FloatTime() + 99999.0;
    } else {
        (*bs).teamgoal_time = FloatTime() + 120.0 + 180.0 * camper + random() * 15.0;
    }
    //set the last time the bot started camping
    (*bs).camp_time = FloatTime();
    //the teammate that requested the camping
    (*bs).teammate = 0;
    //do NOT type arrive message
    (*bs).arrive_time = 1.0;
}

/*
==================
BotWantsToCamp
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotWantsToCamp(bs: *mut bot_state_t) -> c_int {
    let camper: f32;
    let mut cs: c_int;
    let mut traveltime: c_int;
    let mut besttraveltime: c_int;
    let mut goal: bot_goal_t = core::mem::zeroed();
    let mut bestgoal: bot_goal_t = core::mem::zeroed();

    camper = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CAMPER, 0.0, 1.0);
    if (camper as f64) < 0.1 {
        return qfalse;
    }
    //if the bot has a team goal
    if (*bs).ltgtype == LTG_TEAMHELP
        || (*bs).ltgtype == LTG_TEAMACCOMPANY
        || (*bs).ltgtype == LTG_DEFENDKEYAREA
        || (*bs).ltgtype == LTG_GETFLAG
        || (*bs).ltgtype == LTG_RUSHBASE
        || (*bs).ltgtype == LTG_CAMP
        || (*bs).ltgtype == LTG_CAMPORDER
        || (*bs).ltgtype == LTG_PATROL
    {
        return qfalse;
    }
    //if camped recently
    if (*bs).camp_time > FloatTime() - 60.0 + 300.0 * (1.0 - camper) {
        return qfalse;
    }
    //
    if random() > camper {
        (*bs).camp_time = FloatTime();
        return qfalse;
    }
    //if the bot isn't healthy anough
    if BotAggression(bs) < 50.0 {
        return qfalse;
    }
    //the bot should have at least have the rocket launcher, the railgun or the bfg10k with some ammo
    // (the C indexes the inventory with `INVENTORY_ROCKETS < 10`, which is 0)
    if ((*bs).inventory[INVENTORY_ROCKETLAUNCHER as usize] <= 0 || (*bs).inventory[(INVENTORY_ROCKETS < 10) as usize] != 0)
        && ((*bs).inventory[INVENTORY_RAILGUN as usize] <= 0 || (*bs).inventory[INVENTORY_SLUGS as usize] < 10)
        && ((*bs).inventory[INVENTORY_BFG10K as usize] <= 0 || (*bs).inventory[INVENTORY_BFGAMMO as usize] < 10)
    {
        return qfalse;
    }
    //find the closest camp spot
    besttraveltime = 99999;
    cs = trap_BotGetNextCampSpotGoal(0, &mut goal as *mut _ as *mut c_void);
    while cs != 0 {
        traveltime = trap_AAS_AreaTravelTimeToGoalArea((*bs).areanum, (*bs).origin.as_mut_ptr(), goal.areanum, TFL_DEFAULT);
        if traveltime != 0 && traveltime < besttraveltime {
            besttraveltime = traveltime;
            bestgoal = goal;
        }
        cs = trap_BotGetNextCampSpotGoal(cs, &mut goal as *mut _ as *mut c_void);
    }
    if besttraveltime > 150 {
        return qfalse;
    }
    //ok found a camp spot, go camp there
    BotGoCamp(bs, &mut bestgoal);
    (*bs).ordered = qfalse;
    //
    qtrue
}

/*
==================
BotDontAvoid
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotDontAvoid(bs: *mut bot_state_t, itemname: *mut c_char) {
    let mut goal: bot_goal_t = core::mem::zeroed();
    let mut num: c_int;

    num = trap_BotGetLevelItemGoal(-1, itemname, &mut goal as *mut _ as *mut c_void);
    while num >= 0 {
        trap_BotRemoveFromAvoidGoals((*bs).gs, goal.number);
        num = trap_BotGetLevelItemGoal(num, itemname, &mut goal as *mut _ as *mut c_void);
    }
}

/*
==================
BotGoForPowerups
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotGoForPowerups(bs: *mut bot_state_t) {
    //don't avoid any of the powerups anymore
    BotDontAvoid(bs, c!("Quad Damage") as *mut c_char);
    BotDontAvoid(bs, c!("Regeneration") as *mut c_char);
    BotDontAvoid(bs, c!("Battle Suit") as *mut c_char);
    BotDontAvoid(bs, c!("Speed") as *mut c_char);
    BotDontAvoid(bs, c!("Invisibility") as *mut c_char);
    //BotDontAvoid(bs, "Flight");
    //reset the long term goal time so the bot will go for the powerup
    //NOTE: the long term goal type doesn't change
    (*bs).ltg_time = 0.0;
}

/*
==================
BotRoamGoal
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotRoamGoal(bs: *mut bot_state_t, goal: *mut vec_t) {
    let mut pc: c_int;
    let mut i: c_int;
    let mut len: f32;
    let mut rnd: f32;
    let mut dir: vec3_t = [0.0; 3];
    let mut bestorg: vec3_t = [0.0; 3];
    let mut belowbestorg: vec3_t = [0.0; 3];
    let mut trace: bsp_trace_t = core::mem::zeroed();

    i = 0;
    while i < 10 {
        //start at the bot origin
        VectorCopy((*bs).origin.as_ptr(), bestorg.as_mut_ptr());
        rnd = random();
        if rnd as f64 > 0.25 {
            //add a random value to the x-coordinate
            if (random() as f64) < 0.5 {
                bestorg[0] -= 800.0 * random() + 100.0;
            } else {
                bestorg[0] += 800.0 * random() + 100.0;
            }
        }
        if (rnd as f64) < 0.75 {
            //add a random value to the y-coordinate
            if (random() as f64) < 0.5 {
                bestorg[1] -= 800.0 * random() + 100.0;
            } else {
                bestorg[1] += 800.0 * random() + 100.0;
            }
        }
        //add a random value to the z-coordinate (NOTE: 48 = maxjump?)
        bestorg[2] = (bestorg[2] as f64 + (2 * 48) as f64 * crandom()) as f32;
        //trace a line from the origin to the roam target
        BotAI_Trace(&mut trace, (*bs).origin.as_mut_ptr(), null_mut(), null_mut(), bestorg.as_mut_ptr(), (*bs).entitynum, MASK_SOLID);
        //direction and length towards the roam target
        VectorSubtract(trace.endpos.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
        len = VectorNormalize(dir.as_mut_ptr());
        //if the roam target is far away anough
        if len > 200.0 {
            //the roam target is in the given direction before walls
            VectorScale(dir.as_ptr(), len * trace.fraction - 40.0, dir.as_mut_ptr());
            VectorAdd((*bs).origin.as_ptr(), dir.as_ptr(), bestorg.as_mut_ptr());
            //get the coordinates of the floor below the roam target
            belowbestorg[0] = bestorg[0];
            belowbestorg[1] = bestorg[1];
            belowbestorg[2] = bestorg[2] - 800.0;
            BotAI_Trace(&mut trace, bestorg.as_mut_ptr(), null_mut(), null_mut(), belowbestorg.as_mut_ptr(), (*bs).entitynum, MASK_SOLID);
            //
            if trace.startsolid == 0 {
                trace.endpos[2] += 1.0;
                pc = trap_PointContents(trace.endpos.as_ptr(), (*bs).entitynum);
                if pc & (CONTENTS_LAVA | CONTENTS_SLIME) == 0 {
                    VectorCopy(bestorg.as_ptr(), goal);
                    return;
                }
            }
        }
        i += 1;
    }
    VectorCopy(bestorg.as_ptr(), goal);
}

/*
==================
BotAttackMove
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotAttackMove(bs: *mut bot_state_t, tfl: c_int) -> bot_moveresult_t {
    let mut movetype: c_int;
    let mut i: c_int;
    let attackentity: c_int;
    let attack_skill: f32;
    let jumper: f32;
    let croucher: f32;
    let dist: f32;
    let mut strafechange_time: f32;
    let attack_dist: f32;
    let attack_range: f32;
    let mut forward: vec3_t = [0.0; 3];
    let mut backward: vec3_t = [0.0; 3];
    let mut sideward: vec3_t = [0.0; 3];
    let mut hordir: vec3_t = [0.0; 3];
    let up: vec3_t = [0.0, 0.0, 1.0];
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let mut moveresult: bot_moveresult_t = core::mem::zeroed();
    // found in the C: the chase goal's iteminfo, number and flags are left
    // uninitialised; zeros here
    let mut goal: bot_goal_t = core::mem::zeroed();

    attackentity = (*bs).enemy;
    //
    if (*bs).attackchase_time > FloatTime() {
        //create the chase goal
        goal.entitynum = attackentity;
        goal.areanum = (*bs).lastenemyareanum;
        VectorCopy((*bs).lastenemyorigin.as_ptr(), goal.origin.as_mut_ptr());
        VectorSet(goal.mins.as_mut_ptr(), -8.0, -8.0, -8.0);
        VectorSet(goal.maxs.as_mut_ptr(), 8.0, 8.0, 8.0);
        //initialize the movement state
        BotSetupForMovement(bs);
        //move towards the goal
        trap_BotMoveToGoal(&mut moveresult as *mut _ as *mut c_void, (*bs).ms, &mut goal as *mut _ as *mut c_void, tfl);
        return moveresult;
    }
    //
    memset(&mut moveresult as *mut _ as *mut c_void, 0, size_of::<bot_moveresult_t>());
    //
    attack_skill = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_ATTACK_SKILL, 0.0, 1.0);
    jumper = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_JUMPER, 0.0, 1.0);
    croucher = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CROUCHER, 0.0, 1.0);
    //if the bot is really stupid
    if (attack_skill as f64) < 0.2 {
        return moveresult;
    }
    //initialize the movement state
    BotSetupForMovement(bs);
    //get the enemy entity info
    BotEntityInfo(attackentity, &mut entinfo);
    //direction towards the enemy
    VectorSubtract(entinfo.origin.as_ptr(), (*bs).origin.as_ptr(), forward.as_mut_ptr());
    //the distance towards the enemy
    dist = VectorNormalize(forward.as_mut_ptr());
    VectorNegate(forward.as_ptr(), backward.as_mut_ptr());
    //walk, crouch or jump
    movetype = MOVE_WALK;
    //
    if (*bs).attackcrouch_time < FloatTime() - 1.0 {
        if random() < jumper {
            movetype = MOVE_JUMP;
        }
        //wait at least one second before crouching again
        else if (*bs).attackcrouch_time < FloatTime() - 1.0 && random() < croucher {
            (*bs).attackcrouch_time = FloatTime() + croucher * 5.0;
        }
    }
    if (*bs).attackcrouch_time > FloatTime() {
        movetype = MOVE_CROUCH;
    }
    //if the bot should jump
    if movetype == MOVE_JUMP {
        //if jumped last frame
        if (*bs).attackjump_time > FloatTime() {
            movetype = MOVE_WALK;
        } else {
            (*bs).attackjump_time = FloatTime() + 1.0;
        }
    }
    if (*bs).cur_ps.weapon == WP_GAUNTLET {
        attack_dist = 0.0;
        attack_range = 0.0;
    } else {
        attack_dist = IDEAL_ATTACKDIST as f32;
        attack_range = 40.0;
    }
    //if the bot is stupid
    if attack_skill as f64 <= 0.4 {
        //just walk to or away from the enemy
        if dist > attack_dist + attack_range {
            if trap_BotMoveInDirection((*bs).ms, forward.as_mut_ptr(), 400.0, movetype) != 0 {
                return moveresult;
            }
        }
        if dist < attack_dist - attack_range {
            if trap_BotMoveInDirection((*bs).ms, backward.as_mut_ptr(), 400.0, movetype) != 0 {
                return moveresult;
            }
        }
        return moveresult;
    }
    //increase the strafe time
    (*bs).attackstrafe_time += (*bs).thinktime;
    //get the strafe change time
    strafechange_time = (0.4 + (1.0 - attack_skill) as f64 * 0.2) as f32;
    if attack_skill as f64 > 0.7 {
        strafechange_time = (strafechange_time as f64 + crandom() * 0.2) as f32;
    }
    //if the strafe direction should be changed
    if (*bs).attackstrafe_time > strafechange_time {
        //some magic number :)
        if random() as f64 > 0.935 {
            //flip the strafe direction
            (*bs).flags ^= BFL_STRAFERIGHT;
            (*bs).attackstrafe_time = 0.0;
        }
    }
    //
    i = 0;
    while i < 2 {
        hordir[0] = forward[0];
        hordir[1] = forward[1];
        hordir[2] = 0.0;
        VectorNormalize(hordir.as_mut_ptr());
        //get the sideward vector
        CrossProduct(hordir.as_ptr(), up.as_ptr(), sideward.as_mut_ptr());
        //reverse the vector depending on the strafe direction
        if (*bs).flags & BFL_STRAFERIGHT != 0 {
            VectorNegate(sideward.as_ptr(), sideward.as_mut_ptr());
        }
        //randomly go back a little
        if random() as f64 > 0.9 {
            VectorAdd(sideward.as_ptr(), backward.as_ptr(), sideward.as_mut_ptr());
        } else {
            //walk forward or backward to get at the ideal attack distance
            if dist > attack_dist + attack_range {
                VectorAdd(sideward.as_ptr(), forward.as_ptr(), sideward.as_mut_ptr());
            } else if dist < attack_dist - attack_range {
                VectorAdd(sideward.as_ptr(), backward.as_ptr(), sideward.as_mut_ptr());
            }
        }
        //perform the movement
        if trap_BotMoveInDirection((*bs).ms, sideward.as_mut_ptr(), 400.0, movetype) != 0 {
            return moveresult;
        }
        //movement failed, flip the strafe direction
        (*bs).flags ^= BFL_STRAFERIGHT;
        (*bs).attackstrafe_time = 0.0;
        i += 1;
    }
    //bot couldn't do any usefull movement
    //	bs->attackchase_time = AAS_Time() + 6;
    moveresult
}

/*
==================
BotSameTeam
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotSameTeam(bs: *mut bot_state_t, entnum: c_int) -> c_int {
    let mut info1: [c_char; 1024] = [0; 1024];
    let mut info2: [c_char; 1024] = [0; 1024];

    if (*bs).client < 0 || (*bs).client >= MAX_CLIENTS {
        //BotAI_Print(PRT_ERROR, "BotSameTeam: client out of range\n");
        return qfalse;
    }
    if entnum < 0 || entnum >= MAX_CLIENTS {
        //BotAI_Print(PRT_ERROR, "BotSameTeam: client out of range\n");
        return qfalse;
    }
    if gametype >= GT_TEAM {
        trap_GetConfigstring(CS_PLAYERS + (*bs).client, info1.as_mut_ptr(), size_of_val(&info1) as c_int);
        trap_GetConfigstring(CS_PLAYERS + entnum, info2.as_mut_ptr(), size_of_val(&info2) as c_int);
        //
        if atoi(Info_ValueForKey(info1.as_ptr(), c!("t"))) == atoi(Info_ValueForKey(info2.as_ptr(), c!("t"))) {
            return qtrue;
        }
    }
    qfalse
}

/*
==================
InFieldOfVision
==================
*/
#[no_mangle]
pub unsafe extern "C" fn InFieldOfVision(viewangles: *mut vec_t, fov: f32, angles: *mut vec_t) -> qboolean {
    let mut i: isize;
    let mut diff: f32;
    let mut angle: f32;

    i = 0;
    while i < 2 {
        angle = AngleMod(*viewangles.offset(i));
        *angles.offset(i) = AngleMod(*angles.offset(i));
        diff = *angles.offset(i) - angle;
        if *angles.offset(i) > angle {
            if diff as f64 > 180.0 {
                diff = (diff as f64 - 360.0) as f32;
            }
        } else if (diff as f64) < -180.0 {
            diff = (diff as f64 + 360.0) as f32;
        }
        if diff > 0.0 {
            if diff as f64 > fov as f64 * 0.5 {
                return qfalse;
            }
        } else if (diff as f64) < -fov as f64 * 0.5 {
            return qfalse;
        }
        i += 1;
    }
    qtrue
}

/*
==================
BotEntityVisible

returns visibility in the range [0, 1] taking fog and water surfaces into account
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotEntityVisible(viewer: c_int, eye: *mut vec_t, viewangles: *mut vec_t, fov: f32, ent: c_int) -> f32 {
    let mut i: c_int;
    let mut contents_mask: c_int;
    let mut passent: c_int;
    let mut hitent: c_int;
    let infog: c_int;
    let inwater: c_int;
    let mut otherinfog: c_int;
    let pc: c_int;
    let mut squaredfogdist: f32;
    let mut waterfactor: f32;
    let mut vis: f32;
    let mut bestvis: f32;
    let mut trace: bsp_trace_t = core::mem::zeroed();
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let mut dir: vec3_t = [0.0; 3];
    let mut entangles: vec3_t = [0.0; 3];
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut middle: vec3_t = [0.0; 3];

    //calculate middle of bounding box
    BotEntityInfo(ent, &mut entinfo);
    VectorAdd(entinfo.mins.as_ptr(), entinfo.maxs.as_ptr(), middle.as_mut_ptr());
    // (a double 0.5 in the C: the product is exact either way)
    VectorScale(middle.as_ptr(), 0.5, middle.as_mut_ptr());
    VectorAdd(entinfo.origin.as_ptr(), middle.as_ptr(), middle.as_mut_ptr());
    //check if entity is within field of vision
    VectorSubtract(middle.as_ptr(), eye, dir.as_mut_ptr());
    vectoangles(dir.as_ptr(), entangles.as_mut_ptr());
    if InFieldOfVision(viewangles, fov, entangles.as_mut_ptr()) == 0 {
        return 0.0;
    }
    //
    pc = trap_AAS_PointContents(eye);
    infog = pc & CONTENTS_FOG;
    inwater = pc & (CONTENTS_LAVA | CONTENTS_SLIME | CONTENTS_WATER);
    //
    bestvis = 0.0;
    i = 0;
    while i < 3 {
        //if the point is not in potential visible sight
        //if (!AAS_inPVS(eye, middle)) continue;
        //
        contents_mask = CONTENTS_SOLID | CONTENTS_PLAYERCLIP;
        passent = viewer;
        hitent = ent;
        VectorCopy(eye, start.as_mut_ptr());
        VectorCopy(middle.as_ptr(), end.as_mut_ptr());
        //if the entity is in water, lava or slime
        if trap_AAS_PointContents(middle.as_mut_ptr()) & (CONTENTS_LAVA | CONTENTS_SLIME | CONTENTS_WATER) != 0 {
            contents_mask |= CONTENTS_LAVA | CONTENTS_SLIME | CONTENTS_WATER;
        }
        //if eye is in water, lava or slime
        if inwater != 0 {
            if contents_mask & (CONTENTS_LAVA | CONTENTS_SLIME | CONTENTS_WATER) == 0 {
                passent = ent;
                hitent = viewer;
                VectorCopy(middle.as_ptr(), start.as_mut_ptr());
                VectorCopy(eye, end.as_mut_ptr());
            }
            contents_mask ^= CONTENTS_LAVA | CONTENTS_SLIME | CONTENTS_WATER;
        }
        //trace from start to end
        BotAI_Trace(&mut trace, start.as_mut_ptr(), null_mut(), null_mut(), end.as_mut_ptr(), passent, contents_mask);
        //if water was hit
        waterfactor = 1.0;
        if trace.contents & (CONTENTS_LAVA | CONTENTS_SLIME | CONTENTS_WATER) != 0 {
            //if the water surface is translucent
            {
                //trace through the water
                contents_mask &= !(CONTENTS_LAVA | CONTENTS_SLIME | CONTENTS_WATER);
                let tp: *mut bsp_trace_t = &mut trace;
                BotAI_Trace(tp, (*tp).endpos.as_mut_ptr(), null_mut(), null_mut(), end.as_mut_ptr(), passent, contents_mask);
                waterfactor = 0.5;
            }
        }
        //if a full trace or the hitent was hit
        if trace.fraction >= 1.0 || trace.ent == hitent {
            //check for fog, assuming there's only one fog brush where
            //either the viewer or the entity is in or both are in
            otherinfog = trap_AAS_PointContents(middle.as_mut_ptr()) & CONTENTS_FOG;
            if infog != 0 && otherinfog != 0 {
                VectorSubtract(trace.endpos.as_ptr(), eye, dir.as_mut_ptr());
                squaredfogdist = VectorLengthSquared(dir.as_ptr());
            } else if infog != 0 {
                VectorCopy(trace.endpos.as_ptr(), start.as_mut_ptr());
                BotAI_Trace(&mut trace, start.as_mut_ptr(), null_mut(), null_mut(), eye, viewer, CONTENTS_FOG);
                VectorSubtract(eye, trace.endpos.as_ptr(), dir.as_mut_ptr());
                squaredfogdist = VectorLengthSquared(dir.as_ptr());
            } else if otherinfog != 0 {
                VectorCopy(trace.endpos.as_ptr(), end.as_mut_ptr());
                BotAI_Trace(&mut trace, eye, null_mut(), null_mut(), end.as_mut_ptr(), viewer, CONTENTS_FOG);
                VectorSubtract(end.as_ptr(), trace.endpos.as_ptr(), dir.as_mut_ptr());
                squaredfogdist = VectorLengthSquared(dir.as_ptr());
            } else {
                //if the entity and the viewer are not in fog assume there's no fog in between
                squaredfogdist = 0.0;
            }
            //decrease visibility with the view distance through fog
            let f = squaredfogdist as f64 * 0.001;
            vis = (1.0 / if f < 1.0 { 1.0 } else { f }) as f32;
            //if entering water visibility is reduced
            vis *= waterfactor;
            //
            if vis > bestvis {
                bestvis = vis;
            }
            //if pretty much no fog
            if bestvis as f64 >= 0.95 {
                return bestvis;
            }
        }
        //check bottom and top of bounding box as well
        if i == 0 {
            middle[2] += entinfo.mins[2];
        } else if i == 1 {
            middle[2] += entinfo.maxs[2] - entinfo.mins[2];
        }
        i += 1;
    }
    bestvis
}

/*
==================
BotFindEnemy
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotFindEnemy(bs: *mut bot_state_t, curenemy: c_int) -> c_int {
    let mut i: c_int;
    let healthdecrease: c_int;
    let mut f: f32;
    let alertness: f32;
    let easyfragger: f32;
    let mut vis: f32;
    let mut squaredist: f32;
    let cursquaredist: f32;
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let mut curenemyinfo: aas_entityinfo_t = core::mem::zeroed();
    let mut dir: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];

    alertness = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_ALERTNESS, 0.0, 1.0);
    easyfragger = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_EASY_FRAGGER, 0.0, 1.0);
    //check if the health decreased
    healthdecrease = ((*bs).lasthealth > (*bs).inventory[INVENTORY_HEALTH as usize]) as c_int;
    //remember the current health value
    (*bs).lasthealth = (*bs).inventory[INVENTORY_HEALTH as usize];
    //
    if curenemy >= 0 {
        BotEntityInfo(curenemy, &mut curenemyinfo);
        if EntityCarriesFlag(&mut curenemyinfo) != 0 {
            return qfalse;
        }
        VectorSubtract(curenemyinfo.origin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
        cursquaredist = VectorLengthSquared(dir.as_ptr());
    } else {
        cursquaredist = 0.0;
    }
    #[cfg(missionpack)]
    if gametype == GT_OBELISK {
        let mut target: vec3_t = [0.0; 3];
        let goal: *mut bot_goal_t;
        let mut trace: bsp_trace_t = core::mem::zeroed();

        if BotTeam(bs) == TEAM_RED {
            goal = addr_of_mut!(blueobelisk);
        } else {
            goal = addr_of_mut!(redobelisk);
        }
        //if the obelisk is visible
        VectorCopy((*goal).origin.as_ptr(), target.as_mut_ptr());
        target[2] += 1.0;
        BotAI_Trace(&mut trace, (*bs).eye.as_mut_ptr(), null_mut(), null_mut(), target.as_mut_ptr(), (*bs).client, CONTENTS_SOLID);
        if trace.fraction >= 1.0 || trace.ent == (*goal).entitynum {
            if (*goal).entitynum == (*bs).enemy {
                return qfalse;
            }
            (*bs).enemy = (*goal).entitynum;
            (*bs).enemysight_time = FloatTime();
            (*bs).enemysuicide = qfalse;
            (*bs).enemydeath_time = 0.0;
            (*bs).enemyvisible_time = FloatTime();
            return qtrue;
        }
    }
    //
    i = 0;
    while i < maxclients && i < MAX_CLIENTS {
        // (the C's for loop: continue goes to i++)
        let ii = i;
        i += 1;
        let i = ii;

        if i == (*bs).client {
            continue;
        }
        //if it's the current enemy
        if i == curenemy {
            continue;
        }
        //
        BotEntityInfo(i, &mut entinfo);
        //
        if entinfo.valid == 0 {
            continue;
        }
        //if the enemy isn't dead and the enemy isn't the bot self
        if EntityIsDead(&mut entinfo) != 0 || entinfo.number == (*bs).entitynum {
            continue;
        }
        //if the enemy is invisible and not shooting
        if EntityIsInvisible(&mut entinfo) != 0 && EntityIsShooting(&mut entinfo) == 0 {
            continue;
        }
        //if not an easy fragger don't shoot at chatting players
        if (easyfragger as f64) < 0.5 && EntityIsChatting(&mut entinfo) != 0 {
            continue;
        }
        //
        if lastteleport_time > FloatTime() - 3.0 {
            VectorSubtract(entinfo.origin.as_ptr(), lastteleport_origin.as_ptr(), dir.as_mut_ptr());
            if VectorLengthSquared(dir.as_ptr()) < (70 * 70) as f32 {
                continue;
            }
        }
        //calculate the distance towards the enemy
        VectorSubtract(entinfo.origin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
        squaredist = VectorLengthSquared(dir.as_ptr());
        //if this entity is not carrying a flag
        if EntityCarriesFlag(&mut entinfo) == 0 {
            //if this enemy is further away than the current one
            if curenemy >= 0 && squaredist > cursquaredist {
                continue;
            }
        } //end if
        //if the bot has no
        let maxdist = 900.0 + alertness as f64 * 4000.0;
        if squaredist as f64 > maxdist * maxdist {
            continue;
        }
        //if on the same team
        if BotSameTeam(bs, i) != 0 {
            continue;
        }
        //if the bot's health decreased or the enemy is shooting
        if curenemy < 0 && (healthdecrease != 0 || EntityIsShooting(&mut entinfo) != 0) {
            f = 360.0;
        } else {
            let sq = if squaredist > (810 * 810) as f32 { (810 * 810) as f32 } else { squaredist };
            f = (90 + 90) as f32 - (90.0 - sq / (810 * 9) as f32);
        }
        //check if the enemy is visible
        vis = BotEntityVisible((*bs).entitynum, (*bs).eye.as_mut_ptr(), (*bs).viewangles.as_mut_ptr(), f, i);
        if vis <= 0.0 {
            continue;
        }
        //if the enemy is quite far away, not shooting and the bot is not damaged
        if curenemy < 0 && squaredist > (100 * 100) as f32 && healthdecrease == 0 && EntityIsShooting(&mut entinfo) == 0 {
            //check if we can avoid this enemy
            VectorSubtract((*bs).origin.as_ptr(), entinfo.origin.as_ptr(), dir.as_mut_ptr());
            vectoangles(dir.as_ptr(), angles.as_mut_ptr());
            //if the bot isn't in the fov of the enemy
            if InFieldOfVision(entinfo.angles.as_mut_ptr(), 90.0, angles.as_mut_ptr()) == 0 {
                //update some stuff for this enemy
                BotUpdateBattleInventory(bs, i);
                //if the bot doesn't really want to fight
                if BotWantsToRetreat(bs) != 0 {
                    continue;
                }
            }
        }
        //found an enemy
        (*bs).enemy = entinfo.number;
        if curenemy >= 0 {
            (*bs).enemysight_time = FloatTime() - 2.0;
        } else {
            (*bs).enemysight_time = FloatTime();
        }
        (*bs).enemysuicide = qfalse;
        (*bs).enemydeath_time = 0.0;
        (*bs).enemyvisible_time = FloatTime();
        return qtrue;
    }
    qfalse
}

/*
==================
BotTeamFlagCarrierVisible
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotTeamFlagCarrierVisible(bs: *mut bot_state_t) -> c_int {
    let mut i: c_int;
    let mut vis: f32;
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();

    i = 0;
    while i < maxclients && i < MAX_CLIENTS {
        let ii = i;
        i += 1;
        let i = ii;
        if i == (*bs).client {
            continue;
        }
        //
        BotEntityInfo(i, &mut entinfo);
        //if this player is active
        if entinfo.valid == 0 {
            continue;
        }
        //if this player is carrying a flag
        if EntityCarriesFlag(&mut entinfo) == 0 {
            continue;
        }
        //if the flag carrier is not on the same team
        if BotSameTeam(bs, i) == 0 {
            continue;
        }
        //if the flag carrier is not visible
        vis = BotEntityVisible((*bs).entitynum, (*bs).eye.as_mut_ptr(), (*bs).viewangles.as_mut_ptr(), 360.0, i);
        if vis <= 0.0 {
            continue;
        }
        //
        return i;
    }
    -1
}

/*
==================
BotTeamFlagCarrier
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotTeamFlagCarrier(bs: *mut bot_state_t) -> c_int {
    let mut i: c_int;
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();

    i = 0;
    while i < maxclients && i < MAX_CLIENTS {
        let ii = i;
        i += 1;
        let i = ii;
        if i == (*bs).client {
            continue;
        }
        //
        BotEntityInfo(i, &mut entinfo);
        //if this player is active
        if entinfo.valid == 0 {
            continue;
        }
        //if this player is carrying a flag
        if EntityCarriesFlag(&mut entinfo) == 0 {
            continue;
        }
        //if the flag carrier is not on the same team
        if BotSameTeam(bs, i) == 0 {
            continue;
        }
        //
        return i;
    }
    -1
}

/*
==================
BotEnemyFlagCarrierVisible
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotEnemyFlagCarrierVisible(bs: *mut bot_state_t) -> c_int {
    let mut i: c_int;
    let mut vis: f32;
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();

    i = 0;
    while i < maxclients && i < MAX_CLIENTS {
        let ii = i;
        i += 1;
        let i = ii;
        if i == (*bs).client {
            continue;
        }
        //
        BotEntityInfo(i, &mut entinfo);
        //if this player is active
        if entinfo.valid == 0 {
            continue;
        }
        //if this player is carrying a flag
        if EntityCarriesFlag(&mut entinfo) == 0 {
            continue;
        }
        //if the flag carrier is on the same team
        if BotSameTeam(bs, i) != 0 {
            continue;
        }
        //if the flag carrier is not visible
        vis = BotEntityVisible((*bs).entitynum, (*bs).eye.as_mut_ptr(), (*bs).viewangles.as_mut_ptr(), 360.0, i);
        if vis <= 0.0 {
            continue;
        }
        //
        return i;
    }
    -1
}

/*
==================
BotVisibleTeamMatesAndEnemies
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotVisibleTeamMatesAndEnemies(bs: *mut bot_state_t, teammates: *mut c_int, enemies: *mut c_int, range: f32) {
    let mut i: c_int;
    let mut vis: f32;
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let mut dir: vec3_t = [0.0; 3];

    if !teammates.is_null() {
        *teammates = 0;
    }
    if !enemies.is_null() {
        *enemies = 0;
    }
    i = 0;
    while i < maxclients && i < MAX_CLIENTS {
        let ii = i;
        i += 1;
        let i = ii;
        if i == (*bs).client {
            continue;
        }
        //
        BotEntityInfo(i, &mut entinfo);
        //if this player is active
        if entinfo.valid == 0 {
            continue;
        }
        //if this player is carrying a flag
        if EntityCarriesFlag(&mut entinfo) == 0 {
            continue;
        }
        //if not within range
        VectorSubtract(entinfo.origin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
        if VectorLengthSquared(dir.as_ptr()) > range * range {
            continue;
        }
        //if the flag carrier is not visible
        vis = BotEntityVisible((*bs).entitynum, (*bs).eye.as_mut_ptr(), (*bs).viewangles.as_mut_ptr(), 360.0, i);
        if vis <= 0.0 {
            continue;
        }
        //if the flag carrier is on the same team
        if BotSameTeam(bs, i) != 0 {
            if !teammates.is_null() {
                *teammates = (*teammates).wrapping_add(1);
            }
        } else if !enemies.is_null() {
            *enemies = (*enemies).wrapping_add(1);
        }
    }
}

/*
==================
BotTeamCubeCarrierVisible
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn BotTeamCubeCarrierVisible(bs: *mut bot_state_t) -> c_int {
    let mut i: c_int;
    let mut vis: f32;
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();

    i = 0;
    while i < maxclients && i < MAX_CLIENTS {
        let ii = i;
        i += 1;
        let i = ii;
        if i == (*bs).client {
            continue;
        }
        //
        BotEntityInfo(i, &mut entinfo);
        //if this player is active
        if entinfo.valid == 0 {
            continue;
        }
        //if this player is carrying a flag
        if EntityCarriesCubes(&mut entinfo) == 0 {
            continue;
        }
        //if the flag carrier is not on the same team
        if BotSameTeam(bs, i) == 0 {
            continue;
        }
        //if the flag carrier is not visible
        vis = BotEntityVisible((*bs).entitynum, (*bs).eye.as_mut_ptr(), (*bs).viewangles.as_mut_ptr(), 360.0, i);
        if vis <= 0.0 {
            continue;
        }
        //
        return i;
    }
    -1
}

/*
==================
BotEnemyCubeCarrierVisible
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn BotEnemyCubeCarrierVisible(bs: *mut bot_state_t) -> c_int {
    let mut i: c_int;
    let mut vis: f32;
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();

    i = 0;
    while i < maxclients && i < MAX_CLIENTS {
        let ii = i;
        i += 1;
        let i = ii;
        if i == (*bs).client {
            continue;
        }
        //
        BotEntityInfo(i, &mut entinfo);
        //if this player is active
        if entinfo.valid == 0 {
            continue;
        }
        //if this player is carrying a flag
        if EntityCarriesCubes(&mut entinfo) == 0 {
            continue;
        }
        //if the flag carrier is on the same team
        if BotSameTeam(bs, i) != 0 {
            continue;
        }
        //if the flag carrier is not visible
        vis = BotEntityVisible((*bs).entitynum, (*bs).eye.as_mut_ptr(), (*bs).viewangles.as_mut_ptr(), 360.0, i);
        if vis <= 0.0 {
            continue;
        }
        //
        return i;
    }
    -1
}

/*
==================
BotAimAtEnemy
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotAimAtEnemy(bs: *mut bot_state_t) {
    let mut i: usize;
    let enemyvisible: c_int;
    let mut dist: f32;
    let f: f32;
    let mut aim_skill: f32;
    let mut aim_accuracy: f32;
    let speed: f32;
    let reactiontime: f32;
    let mut dir: vec3_t = [0.0; 3];
    let mut bestorigin: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut start: vec3_t = [0.0; 3];
    let mut groundtarget: vec3_t = [0.0; 3];
    let mut cmdmove: vec3_t = [0.0; 3];
    let mut enemyvelocity: vec3_t = [0.0; 3];
    let mut mins: vec3_t = [-4.0, -4.0, -4.0];
    let mut maxs: vec3_t = [4.0, 4.0, 4.0];
    let mut wi: weaponinfo_t = core::mem::zeroed();
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    // found in the C: the goal's iteminfo, number and flags are left
    // uninitialised; zeros here
    let mut goal: bot_goal_t = core::mem::zeroed();
    let mut trace: bsp_trace_t = core::mem::zeroed();
    let mut target: vec3_t = [0.0; 3];

    //if the bot has no enemy
    if (*bs).enemy < 0 {
        return;
    }
    //get the enemy entity information
    BotEntityInfo((*bs).enemy, &mut entinfo);
    //if this is not a player (should be an obelisk)
    if (*bs).enemy >= MAX_CLIENTS {
        //if the obelisk is visible
        VectorCopy(entinfo.origin.as_ptr(), target.as_mut_ptr());
        // if attacking an obelisk
        #[cfg(missionpack)]
        if (*bs).enemy == redobelisk.entitynum || (*bs).enemy == blueobelisk.entitynum {
            target[2] += 32.0;
        }
        //aim at the obelisk
        VectorSubtract(target.as_ptr(), (*bs).eye.as_ptr(), dir.as_mut_ptr());
        vectoangles(dir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
        //set the aim target before trying to attack
        VectorCopy(target.as_ptr(), (*bs).aimtarget.as_mut_ptr());
        return;
    }
    //
    //BotAI_Print(PRT_MESSAGE, "client %d: aiming at client %d\n", bs->entitynum, bs->enemy);
    //
    aim_skill = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_AIM_SKILL, 0.0, 1.0);
    aim_accuracy = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_AIM_ACCURACY, 0.0, 1.0);
    //
    if aim_skill as f64 > 0.95 {
        //don't aim too early
        reactiontime = (0.5 * trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_REACTIONTIME, 0.0, 1.0) as f64) as f32;
        if (*bs).enemysight_time > FloatTime() - reactiontime {
            return;
        }
        if (*bs).teleport_time > FloatTime() - reactiontime {
            return;
        }
    }

    //get the weapon information
    trap_BotGetWeaponInfo((*bs).ws, (*bs).weaponnum, &mut wi as *mut _ as *mut c_void);
    //get the weapon specific aim accuracy and or aim skill
    if wi.number == WP_MACHINEGUN {
        aim_accuracy = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_AIM_ACCURACY_MACHINEGUN, 0.0, 1.0);
    } else if wi.number == WP_SHOTGUN {
        aim_accuracy = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_AIM_ACCURACY_SHOTGUN, 0.0, 1.0);
    } else if wi.number == WP_GRENADE_LAUNCHER {
        aim_accuracy = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_AIM_ACCURACY_GRENADELAUNCHER, 0.0, 1.0);
        aim_skill = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_AIM_SKILL_GRENADELAUNCHER, 0.0, 1.0);
    } else if wi.number == WP_ROCKET_LAUNCHER {
        aim_accuracy = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_AIM_ACCURACY_ROCKETLAUNCHER, 0.0, 1.0);
        aim_skill = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_AIM_SKILL_ROCKETLAUNCHER, 0.0, 1.0);
    } else if wi.number == WP_LIGHTNING {
        aim_accuracy = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_AIM_ACCURACY_LIGHTNING, 0.0, 1.0);
    } else if wi.number == WP_RAILGUN {
        aim_accuracy = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_AIM_ACCURACY_RAILGUN, 0.0, 1.0);
    } else if wi.number == WP_PLASMAGUN {
        aim_accuracy = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_AIM_ACCURACY_PLASMAGUN, 0.0, 1.0);
        aim_skill = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_AIM_SKILL_PLASMAGUN, 0.0, 1.0);
    } else if wi.number == WP_BFG {
        aim_accuracy = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_AIM_ACCURACY_BFG10K, 0.0, 1.0);
        aim_skill = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_AIM_SKILL_BFG10K, 0.0, 1.0);
    }
    //
    if aim_accuracy <= 0.0 {
        aim_accuracy = 0.0001f32;
    }
    //get the enemy entity information
    BotEntityInfo((*bs).enemy, &mut entinfo);
    //if the enemy is invisible then shoot crappy most of the time
    if EntityIsInvisible(&mut entinfo) != 0 {
        if random() as f64 > 0.1 {
            aim_accuracy *= 0.4f32;
        }
    }
    //
    VectorSubtract(entinfo.origin.as_ptr(), entinfo.lastvisorigin.as_ptr(), enemyvelocity.as_mut_ptr());
    VectorScale(enemyvelocity.as_ptr(), 1.0 / entinfo.update_time, enemyvelocity.as_mut_ptr());
    //enemy origin and velocity is remembered every 0.5 seconds
    if (*bs).enemyposition_time < FloatTime() {
        //
        (*bs).enemyposition_time = (FloatTime() as f64 + 0.5) as f32;
        VectorCopy(enemyvelocity.as_ptr(), (*bs).enemyvelocity.as_mut_ptr());
        VectorCopy(entinfo.origin.as_ptr(), (*bs).enemyorigin.as_mut_ptr());
    }
    //if not extremely skilled
    if (aim_skill as f64) < 0.9 {
        VectorSubtract(entinfo.origin.as_ptr(), (*bs).enemyorigin.as_ptr(), dir.as_mut_ptr());
        //if the enemy moved a bit
        if VectorLengthSquared(dir.as_ptr()) > (48 * 48) as f32 {
            //if the enemy changed direction
            if DotProduct((*bs).enemyvelocity.as_ptr(), enemyvelocity.as_ptr()) < 0.0 {
                //aim accuracy should be worse now
                aim_accuracy *= 0.7f32;
            }
        }
    }
    //check visibility of enemy
    enemyvisible = c_ftoi(BotEntityVisible((*bs).entitynum, (*bs).eye.as_mut_ptr(), (*bs).viewangles.as_mut_ptr(), 360.0, (*bs).enemy));
    //if the enemy is visible
    if enemyvisible != 0 {
        //
        VectorCopy(entinfo.origin.as_ptr(), bestorigin.as_mut_ptr());
        bestorigin[2] += 8.0;
        //get the start point shooting from
        //NOTE: the x and y projectile start offsets are ignored
        VectorCopy((*bs).origin.as_ptr(), start.as_mut_ptr());
        start[2] += (*bs).cur_ps.viewheight as f32;
        start[2] += wi.offset[2];
        //
        BotAI_Trace(&mut trace, start.as_mut_ptr(), mins.as_mut_ptr(), maxs.as_mut_ptr(), bestorigin.as_mut_ptr(), (*bs).entitynum, MASK_SHOT);
        //if the enemy is NOT hit
        if trace.fraction <= 1.0 && trace.ent != entinfo.number {
            bestorigin[2] += 16.0;
        }
        //if it is not an instant hit weapon the bot might want to predict the enemy
        if wi.speed != 0.0 {
            //
            VectorSubtract(bestorigin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
            dist = VectorLength(dir.as_ptr());
            VectorSubtract(entinfo.origin.as_ptr(), (*bs).enemyorigin.as_ptr(), dir.as_mut_ptr());
            //if the enemy is NOT pretty far away and strafing just small steps left and right
            if !(dist > 100.0 && VectorLengthSquared(dir.as_ptr()) < (32 * 32) as f32) {
                //if skilled anough do exact prediction
                if aim_skill as f64 > 0.8 &&
                    //if the weapon is ready to fire
                    (*bs).cur_ps.weaponstate == WEAPON_READY
                {
                    let mut move_: aas_clientmove_t = core::mem::zeroed();
                    let mut origin: vec3_t = [0.0; 3];

                    VectorSubtract(entinfo.origin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
                    //distance towards the enemy
                    dist = VectorLength(dir.as_ptr());
                    //direction the enemy is moving in
                    VectorSubtract(entinfo.origin.as_ptr(), entinfo.lastvisorigin.as_ptr(), dir.as_mut_ptr());
                    //
                    VectorScale(dir.as_ptr(), 1.0 / entinfo.update_time, dir.as_mut_ptr());
                    //
                    VectorCopy(entinfo.origin.as_ptr(), origin.as_mut_ptr());
                    origin[2] += 1.0;
                    //
                    VectorClear(cmdmove.as_mut_ptr());
                    //AAS_ClearShownDebugLines();
                    trap_AAS_PredictClientMovement(
                        &mut move_ as *mut _ as *mut c_void,
                        (*bs).enemy,
                        origin.as_mut_ptr(),
                        PRESENCE_CROUCH,
                        qfalse,
                        dir.as_mut_ptr(),
                        cmdmove.as_mut_ptr(),
                        0,
                        c_ftoi(dist * 10.0 / wi.speed),
                        0.1f32,
                        0,
                        0,
                        qfalse,
                    );
                    VectorCopy(move_.endpos.as_ptr(), bestorigin.as_mut_ptr());
                    //BotAI_Print(PRT_MESSAGE, "%1.1f predicted speed = %f, frames = %f\n", FloatTime(), VectorLength(dir), dist * 10 / wi.speed);
                }
                //if not that skilled do linear prediction
                else if aim_skill as f64 > 0.4 {
                    VectorSubtract(entinfo.origin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
                    //distance towards the enemy
                    dist = VectorLength(dir.as_ptr());
                    //direction the enemy is moving in
                    VectorSubtract(entinfo.origin.as_ptr(), entinfo.lastvisorigin.as_ptr(), dir.as_mut_ptr());
                    dir[2] = 0.0;
                    //
                    speed = VectorNormalize(dir.as_mut_ptr()) / entinfo.update_time;
                    //botimport.Print(PRT_MESSAGE, "speed = %f, wi->speed = %f\n", speed, wi->speed);
                    //best spot to aim at
                    VectorMA(entinfo.origin.as_ptr(), (dist / wi.speed) * speed, dir.as_ptr(), bestorigin.as_mut_ptr());
                }
            }
        }
        //if the projectile does radial damage
        if aim_skill as f64 > 0.6 && wi.proj.damagetype & DAMAGETYPE_RADIAL != 0 {
            //if the enemy isn't standing significantly higher than the bot
            if entinfo.origin[2] < (*bs).origin[2] + 16.0 {
                //try to aim at the ground in front of the enemy
                VectorCopy(entinfo.origin.as_ptr(), end.as_mut_ptr());
                end[2] -= 64.0;
                BotAI_Trace(&mut trace, entinfo.origin.as_mut_ptr(), null_mut(), null_mut(), end.as_mut_ptr(), entinfo.number, MASK_SHOT);
                //
                VectorCopy(bestorigin.as_ptr(), groundtarget.as_mut_ptr());
                if trace.startsolid != 0 {
                    groundtarget[2] = entinfo.origin[2] - 16.0;
                } else {
                    groundtarget[2] = trace.endpos[2] - 8.0;
                }
                //trace a line from projectile start to ground target
                BotAI_Trace(&mut trace, start.as_mut_ptr(), null_mut(), null_mut(), groundtarget.as_mut_ptr(), (*bs).entitynum, MASK_SHOT);
                //if hitpoint is not vertically too far from the ground target
                if ((trace.endpos[2] - groundtarget[2]) as f64).abs() < 50.0 {
                    VectorSubtract(trace.endpos.as_ptr(), groundtarget.as_ptr(), dir.as_mut_ptr());
                    //if the hitpoint is near anough the ground target
                    if VectorLengthSquared(dir.as_ptr()) < (60 * 60) as f32 {
                        VectorSubtract(trace.endpos.as_ptr(), start.as_ptr(), dir.as_mut_ptr());
                        //if the hitpoint is far anough from the bot
                        if VectorLengthSquared(dir.as_ptr()) > (100 * 100) as f32 {
                            //check if the bot is visible from the ground target
                            trace.endpos[2] += 1.0;
                            let tp: *mut bsp_trace_t = &mut trace;
                            BotAI_Trace(tp, (*tp).endpos.as_mut_ptr(), null_mut(), null_mut(), entinfo.origin.as_mut_ptr(), entinfo.number, MASK_SHOT);
                            if trace.fraction >= 1.0 {
                                //botimport.Print(PRT_MESSAGE, "%1.1f aiming at ground\n", AAS_Time());
                                VectorCopy(groundtarget.as_ptr(), bestorigin.as_mut_ptr());
                            }
                        }
                    }
                }
            }
        }
        bestorigin[0] = (bestorigin[0] as f64 + 20.0 * crandom() * (1.0 - aim_accuracy) as f64) as f32;
        bestorigin[1] = (bestorigin[1] as f64 + 20.0 * crandom() * (1.0 - aim_accuracy) as f64) as f32;
        bestorigin[2] = (bestorigin[2] as f64 + 10.0 * crandom() * (1.0 - aim_accuracy) as f64) as f32;
    } else {
        //
        VectorCopy((*bs).lastenemyorigin.as_ptr(), bestorigin.as_mut_ptr());
        bestorigin[2] += 8.0;
        //if the bot is skilled anough
        if aim_skill as f64 > 0.5 {
            //do prediction shots around corners
            if wi.number == WP_BFG || wi.number == WP_ROCKET_LAUNCHER || wi.number == WP_GRENADE_LAUNCHER {
                //create the chase goal
                goal.entitynum = (*bs).client;
                goal.areanum = (*bs).areanum;
                VectorCopy((*bs).eye.as_ptr(), goal.origin.as_mut_ptr());
                VectorSet(goal.mins.as_mut_ptr(), -8.0, -8.0, -8.0);
                VectorSet(goal.maxs.as_mut_ptr(), 8.0, 8.0, 8.0);
                //
                if trap_BotPredictVisiblePosition(
                    (*bs).lastenemyorigin.as_mut_ptr(),
                    (*bs).lastenemyareanum,
                    &mut goal as *mut _ as *mut c_void,
                    TFL_DEFAULT,
                    target.as_mut_ptr(),
                ) != 0
                {
                    VectorSubtract(target.as_ptr(), (*bs).eye.as_ptr(), dir.as_mut_ptr());
                    if VectorLengthSquared(dir.as_ptr()) > (80 * 80) as f32 {
                        VectorCopy(target.as_ptr(), bestorigin.as_mut_ptr());
                        bestorigin[2] -= 20.0;
                    }
                }
                aim_accuracy = 1.0;
            }
        }
    }
    //
    if enemyvisible != 0 {
        BotAI_Trace(&mut trace, (*bs).eye.as_mut_ptr(), null_mut(), null_mut(), bestorigin.as_mut_ptr(), (*bs).entitynum, MASK_SHOT);
        VectorCopy(trace.endpos.as_ptr(), (*bs).aimtarget.as_mut_ptr());
    } else {
        VectorCopy(bestorigin.as_ptr(), (*bs).aimtarget.as_mut_ptr());
    }
    //get aim direction
    VectorSubtract(bestorigin.as_ptr(), (*bs).eye.as_ptr(), dir.as_mut_ptr());
    //
    if wi.number == WP_MACHINEGUN || wi.number == WP_SHOTGUN || wi.number == WP_LIGHTNING || wi.number == WP_RAILGUN {
        //distance towards the enemy
        dist = VectorLength(dir.as_ptr());
        if dist > 150.0 {
            dist = 150.0;
        }
        f = (0.6 + (dist / 150.0) as f64 * 0.4) as f32;
        aim_accuracy *= f;
    }
    //add some random stuff to the aim direction depending on the aim accuracy
    if (aim_accuracy as f64) < 0.8 {
        VectorNormalize(dir.as_mut_ptr());
        i = 0;
        while i < 3 {
            dir[i] = (dir[i] as f64 + 0.3 * crandom() * (1.0 - aim_accuracy) as f64) as f32;
            i += 1;
        }
    }
    //set the ideal view angles
    vectoangles(dir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
    //take the weapon spread into account for lower skilled bots
    (*bs).ideal_viewangles[PITCH] =
        ((*bs).ideal_viewangles[PITCH] as f64 + (6.0 * wi.vspread) as f64 * crandom() * (1.0 - aim_accuracy) as f64) as f32;
    (*bs).ideal_viewangles[PITCH] = AngleMod((*bs).ideal_viewangles[PITCH]);
    (*bs).ideal_viewangles[YAW] =
        ((*bs).ideal_viewangles[YAW] as f64 + (6.0 * wi.hspread) as f64 * crandom() * (1.0 - aim_accuracy) as f64) as f32;
    (*bs).ideal_viewangles[YAW] = AngleMod((*bs).ideal_viewangles[YAW]);
    //if the bots should be really challenging
    if bot_challenge.integer != 0 {
        //if the bot is really accurate and has the enemy in view for some time
        if aim_accuracy as f64 > 0.9 && (*bs).enemysight_time < FloatTime() - 1.0 {
            //set the view angles directly
            if (*bs).ideal_viewangles[PITCH] > 180.0 {
                (*bs).ideal_viewangles[PITCH] -= 360.0;
            }
            VectorCopy((*bs).ideal_viewangles.as_ptr(), (*bs).viewangles.as_mut_ptr());
            trap_EA_View((*bs).client, (*bs).viewangles.as_mut_ptr());
        }
    }
}

/*
==================
BotCheckAttack
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotCheckAttack(bs: *mut bot_state_t) {
    let points: f32;
    let reactiontime: f32;
    let fov: f32;
    let firethrottle: f32;
    let attackentity: c_int;
    let mut bsptrace: bsp_trace_t = core::mem::zeroed();
    //float selfpreservation;
    let mut forward: vec3_t = [0.0; 3];
    let mut right: vec3_t = [0.0; 3];
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    let mut wi: weaponinfo_t = core::mem::zeroed();
    let mut trace: bsp_trace_t = core::mem::zeroed();
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let mut mins: vec3_t = [-8.0, -8.0, -8.0];
    let mut maxs: vec3_t = [8.0, 8.0, 8.0];

    attackentity = (*bs).enemy;
    //
    BotEntityInfo(attackentity, &mut entinfo);
    // if not attacking a player
    if attackentity >= MAX_CLIENTS {
        #[cfg(missionpack)]
        {
            // if attacking an obelisk
            if entinfo.number == redobelisk.entitynum || entinfo.number == blueobelisk.entitynum {
                // if obelisk is respawning return
                let activator = g_entities[entinfo.number as usize].activator;
                if !activator.is_null() && (*activator).s.frame == 2 {
                    return;
                }
            }
        }
    }
    //
    reactiontime = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_REACTIONTIME, 0.0, 1.0);
    if (*bs).enemysight_time > FloatTime() - reactiontime {
        return;
    }
    if (*bs).teleport_time > FloatTime() - reactiontime {
        return;
    }
    //if changing weapons
    if (*bs).weaponchange_time as f64 > FloatTime() as f64 - 0.1 {
        return;
    }
    //check fire throttle characteristic
    if (*bs).firethrottlewait_time > FloatTime() {
        return;
    }
    firethrottle = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_FIRETHROTTLE, 0.0, 1.0);
    if (*bs).firethrottleshoot_time < FloatTime() {
        if random() > firethrottle {
            (*bs).firethrottlewait_time = FloatTime() + firethrottle;
            (*bs).firethrottleshoot_time = 0.0;
        } else {
            (*bs).firethrottleshoot_time = FloatTime() + 1.0 - firethrottle;
            (*bs).firethrottlewait_time = 0.0;
        }
    }
    //
    //
    VectorSubtract((*bs).aimtarget.as_ptr(), (*bs).eye.as_ptr(), dir.as_mut_ptr());
    //
    if (*bs).weaponnum == WP_GAUNTLET {
        if VectorLengthSquared(dir.as_ptr()) > (60 * 60) as f32 {
            return;
        }
    }
    if VectorLengthSquared(dir.as_ptr()) < (100 * 100) as f32 {
        fov = 120.0;
    } else {
        fov = 50.0;
    }
    //
    vectoangles(dir.as_ptr(), angles.as_mut_ptr());
    if InFieldOfVision((*bs).viewangles.as_mut_ptr(), fov, angles.as_mut_ptr()) == 0 {
        return;
    }
    BotAI_Trace(
        &mut bsptrace,
        (*bs).eye.as_mut_ptr(),
        null_mut(),
        null_mut(),
        (*bs).aimtarget.as_mut_ptr(),
        (*bs).client,
        CONTENTS_SOLID | CONTENTS_PLAYERCLIP,
    );
    if bsptrace.fraction < 1.0 && bsptrace.ent != attackentity {
        return;
    }

    //get the weapon info
    trap_BotGetWeaponInfo((*bs).ws, (*bs).weaponnum, &mut wi as *mut _ as *mut c_void);
    //get the start point shooting from
    VectorCopy((*bs).origin.as_ptr(), start.as_mut_ptr());
    start[2] += (*bs).cur_ps.viewheight as f32;
    AngleVectors((*bs).viewangles.as_ptr(), forward.as_mut_ptr(), right.as_mut_ptr(), null_mut());
    start[0] += forward[0] * wi.offset[0] + right[0] * wi.offset[1];
    start[1] += forward[1] * wi.offset[0] + right[1] * wi.offset[1];
    start[2] += forward[2] * wi.offset[0] + right[2] * wi.offset[1] + wi.offset[2];
    //end point aiming at
    VectorMA(start.as_ptr(), 1000.0, forward.as_ptr(), end.as_mut_ptr());
    //a little back to make sure not inside a very close enemy
    VectorMA(start.as_ptr(), -12.0, forward.as_ptr(), start.as_mut_ptr());
    BotAI_Trace(&mut trace, start.as_mut_ptr(), mins.as_mut_ptr(), maxs.as_mut_ptr(), end.as_mut_ptr(), (*bs).entitynum, MASK_SHOT);
    //if the entity is a client
    if trace.ent > 0 && trace.ent <= MAX_CLIENTS {
        if trace.ent != attackentity {
            //if a teammate is hit
            if BotSameTeam(bs, trace.ent) != 0 {
                return;
            }
        }
    }
    //if won't hit the enemy or not attacking a player (obelisk)
    if trace.ent != attackentity || attackentity >= MAX_CLIENTS {
        //if the projectile does radial damage
        if wi.proj.damagetype & DAMAGETYPE_RADIAL != 0 {
            if trace.fraction * 1000.0 < wi.proj.radius {
                points = ((wi.proj.damage as f64 - 0.5 * trace.fraction as f64 * 1000.0) * 0.5) as f32;
                if points > 0.0 {
                    return;
                }
            }
            //FIXME: check if a teammate gets radial damage
        }
    }
    //if fire has to be release to activate weapon
    if wi.flags & WFL_FIRERELEASED != 0 {
        if (*bs).flags & BFL_ATTACKED != 0 {
            trap_EA_Attack((*bs).client);
        }
    } else {
        trap_EA_Attack((*bs).client);
    }
    (*bs).flags ^= BFL_ATTACKED;
}

/*
==================
BotMapScripts
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotMapScripts(bs: *mut bot_state_t) {
    let mut info: [c_char; 1024] = [0; 1024];
    let mut mapname: [c_char; 128] = [0; 128];
    let mut i: c_int;
    let mut shootbutton: c_int;
    let aim_accuracy: f32;
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let mut dir: vec3_t = [0.0; 3];

    trap_GetServerinfo(info.as_mut_ptr(), size_of_val(&info) as c_int);

    strncpy(mapname.as_mut_ptr(), Info_ValueForKey(info.as_ptr(), c!("mapname")), size_of_val(&mapname) - 1);
    mapname[size_of_val(&mapname) - 1] = 0;

    if Q_stricmp(mapname.as_ptr(), c!("q3tourney6")) == 0 {
        let mins: vec3_t = [700.0, 204.0, 672.0];
        let maxs: vec3_t = [964.0, 468.0, 680.0];
        let buttonorg: vec3_t = [304.0, 352.0, 920.0];
        //NOTE: NEVER use the func_bobbing in q3tourney6
        (*bs).tfl &= !TFL_FUNCBOB;
        //if the bot is below the bounding box
        if (*bs).origin[0] > mins[0] && (*bs).origin[0] < maxs[0] {
            if (*bs).origin[1] > mins[1] && (*bs).origin[1] < maxs[1] {
                if (*bs).origin[2] < mins[2] {
                    return;
                }
            }
        }
        shootbutton = qfalse;
        //if an enemy is below this bounding box then shoot the button
        i = 0;
        while i < maxclients && i < MAX_CLIENTS {
            let ii = i;
            i += 1;
            let i = ii;

            if i == (*bs).client {
                continue;
            }
            //
            BotEntityInfo(i, &mut entinfo);
            //
            if entinfo.valid == 0 {
                continue;
            }
            //if the enemy isn't dead and the enemy isn't the bot self
            if EntityIsDead(&mut entinfo) != 0 || entinfo.number == (*bs).entitynum {
                continue;
            }
            //
            if entinfo.origin[0] > mins[0] && entinfo.origin[0] < maxs[0] {
                if entinfo.origin[1] > mins[1] && entinfo.origin[1] < maxs[1] {
                    if entinfo.origin[2] < mins[2] {
                        //if there's a team mate below the crusher
                        if BotSameTeam(bs, i) != 0 {
                            shootbutton = qfalse;
                            break;
                        } else {
                            shootbutton = qtrue;
                        }
                    }
                }
            }
        }
        if shootbutton != 0 {
            (*bs).flags |= BFL_IDEALVIEWSET;
            VectorSubtract(buttonorg.as_ptr(), (*bs).eye.as_ptr(), dir.as_mut_ptr());
            vectoangles(dir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
            aim_accuracy = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_AIM_ACCURACY, 0.0, 1.0);
            (*bs).ideal_viewangles[PITCH] = ((*bs).ideal_viewangles[PITCH] as f64 + 8.0 * crandom() * (1.0 - aim_accuracy) as f64) as f32;
            (*bs).ideal_viewangles[PITCH] = AngleMod((*bs).ideal_viewangles[PITCH]);
            (*bs).ideal_viewangles[YAW] = ((*bs).ideal_viewangles[YAW] as f64 + 8.0 * crandom() * (1.0 - aim_accuracy) as f64) as f32;
            (*bs).ideal_viewangles[YAW] = AngleMod((*bs).ideal_viewangles[YAW]);
            //
            if InFieldOfVision((*bs).viewangles.as_mut_ptr(), 20.0, (*bs).ideal_viewangles.as_mut_ptr()) != 0 {
                trap_EA_Attack((*bs).client);
            }
        }
    } else if Q_stricmp(mapname.as_ptr(), c!("mpq3tourney6")) == 0 {
        //NOTE: NEVER use the func_bobbing in mpq3tourney6
        (*bs).tfl &= !TFL_FUNCBOB;
    }
}

/*
==================
BotSetMovedir
==================
*/
// bk001205 - made these static
static mut VEC_UP: vec3_t = [0.0, -1.0, 0.0];
static mut MOVEDIR_UP: vec3_t = [0.0, 0.0, 1.0];
static mut VEC_DOWN: vec3_t = [0.0, -2.0, 0.0];
static mut MOVEDIR_DOWN: vec3_t = [0.0, 0.0, -1.0];

#[no_mangle]
pub unsafe extern "C" fn BotSetMovedir(angles: *mut vec_t, movedir: *mut vec_t) {
    if VectorCompare(angles, VEC_UP.as_ptr()) != 0 {
        VectorCopy(MOVEDIR_UP.as_ptr(), movedir);
    } else if VectorCompare(angles, VEC_DOWN.as_ptr()) != 0 {
        VectorCopy(MOVEDIR_DOWN.as_ptr(), movedir);
    } else {
        AngleVectors(angles, movedir, null_mut(), null_mut());
    }
}

/*
==================
BotModelMinsMaxs

this is ugly
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotModelMinsMaxs(modelindex: c_int, eType: c_int, contents: c_int, mins: *mut vec_t, maxs: *mut vec_t) -> c_int {
    let mut ent: *mut gentity_t;
    let mut i: c_int;

    ent = addr_of_mut!(g_entities[0]);
    i = 0;
    while i < level.num_entities {
        if (*ent).inuse == 0 {
            i += 1;
            ent = ent.add(1);
            continue;
        }
        if eType != 0 && (*ent).s.eType != eType {
            i += 1;
            ent = ent.add(1);
            continue;
        }
        if contents != 0 && (*ent).r.contents != contents {
            i += 1;
            ent = ent.add(1);
            continue;
        }
        if (*ent).s.modelindex == modelindex {
            if !mins.is_null() {
                VectorAdd((*ent).r.currentOrigin.as_ptr(), (*ent).r.mins.as_ptr(), mins);
            }
            if !maxs.is_null() {
                VectorAdd((*ent).r.currentOrigin.as_ptr(), (*ent).r.maxs.as_ptr(), maxs);
            }
            return i;
        }
        i += 1;
        ent = ent.add(1);
    }
    if !mins.is_null() {
        VectorClear(mins);
    }
    if !maxs.is_null() {
        VectorClear(maxs);
    }
    0
}

/*
==================
BotFuncButtonGoal
==================
*/
#[no_mangle]
// (the C sets lip and never reads it)
#[allow(unused_assignments)]
pub unsafe extern "C" fn BotFuncButtonActivateGoal(bs: *mut bot_state_t, bspent: c_int, activategoal: *mut bot_activategoal_t) -> c_int {
    let mut i: c_int;
    let mut areas: [c_int; 10] = [0; 10];
    let numareas: c_int;
    let modelindex: c_int;
    let entitynum: c_int;
    let mut model: [c_char; 128] = [0; 128];
    let mut lip: f32 = 0.0;
    let mut dist: f32;
    let mut health: f32 = 0.0;
    let mut angle: f32 = 0.0;
    let mut size: vec3_t = [0.0; 3];
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    let mut points: [vec3_t; 10] = [[0.0; 3]; 10];
    let mut movedir: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let mut goalorigin: vec3_t = [0.0; 3];
    let mut bboxmins: vec3_t = [0.0; 3];
    let mut bboxmaxs: vec3_t = [0.0; 3];
    let extramins: vec3_t = [1.0, 1.0, 1.0];
    let extramaxs: vec3_t = [-1.0, -1.0, -1.0];
    let mut bsptrace: bsp_trace_t = core::mem::zeroed();
    let fabs = |x: f32| (x as f64).abs();

    (*activategoal).shoot = qfalse;
    VectorClear((*activategoal).target.as_mut_ptr());
    //create a bot goal towards the button
    trap_AAS_ValueForBSPEpairKey(bspent, c!("model") as *mut c_char, model.as_mut_ptr(), size_of_val(&model) as c_int);
    if model[0] == 0 {
        return qfalse;
    }
    modelindex = atoi(model.as_ptr().add(1));
    if modelindex == 0 {
        return qfalse;
    }
    VectorClear(angles.as_mut_ptr());
    entitynum = BotModelMinsMaxs(modelindex, ET_MOVER, 0, mins.as_mut_ptr(), maxs.as_mut_ptr());
    //get the lip of the button
    trap_AAS_FloatForBSPEpairKey(bspent, c!("lip") as *mut c_char, &mut lip);
    if lip == 0.0 {
        lip = 4.0;
    }
    //get the move direction from the angle
    trap_AAS_FloatForBSPEpairKey(bspent, c!("angle") as *mut c_char, &mut angle);
    VectorSet(angles.as_mut_ptr(), 0.0, angle, 0.0);
    BotSetMovedir(angles.as_mut_ptr(), movedir.as_mut_ptr());
    //button size
    VectorSubtract(maxs.as_ptr(), mins.as_ptr(), size.as_mut_ptr());
    //button origin
    VectorAdd(mins.as_ptr(), maxs.as_ptr(), origin.as_mut_ptr());
    // (a double 0.5 in the C: the product is exact either way)
    VectorScale(origin.as_ptr(), 0.5, origin.as_mut_ptr());
    //touch distance of the button
    dist = (fabs(movedir[0]) * size[0] as f64 + fabs(movedir[1]) * size[1] as f64 + fabs(movedir[2]) * size[2] as f64) as f32;
    dist = (dist as f64 * 0.5) as f32;
    //
    trap_AAS_FloatForBSPEpairKey(bspent, c!("health") as *mut c_char, &mut health);
    //if the button is shootable
    if health != 0.0 {
        //calculate the shoot target
        VectorMA(origin.as_ptr(), -dist, movedir.as_ptr(), goalorigin.as_mut_ptr());
        //
        VectorCopy(goalorigin.as_ptr(), (*activategoal).target.as_mut_ptr());
        (*activategoal).shoot = qtrue;
        //
        BotAI_Trace(&mut bsptrace, (*bs).eye.as_mut_ptr(), null_mut(), null_mut(), goalorigin.as_mut_ptr(), (*bs).entitynum, MASK_SHOT);
        // if the button is visible from the current position
        if bsptrace.fraction as f64 >= 1.0 || bsptrace.ent == entitynum {
            //
            (*activategoal).goal.entitynum = entitynum; //NOTE: this is the entity number of the shootable button
            (*activategoal).goal.number = 0;
            (*activategoal).goal.flags = 0;
            VectorCopy((*bs).origin.as_ptr(), (*activategoal).goal.origin.as_mut_ptr());
            (*activategoal).goal.areanum = (*bs).areanum;
            VectorSet((*activategoal).goal.mins.as_mut_ptr(), -8.0, -8.0, -8.0);
            VectorSet((*activategoal).goal.maxs.as_mut_ptr(), 8.0, 8.0, 8.0);
            //
            return qtrue;
        } else {
            //create a goal from where the button is visible and shoot at the button from there
            //add bounding box size to the dist
            trap_AAS_PresenceTypeBoundingBox(PRESENCE_CROUCH, bboxmins.as_mut_ptr(), bboxmaxs.as_mut_ptr());
            i = 0;
            while i < 3 {
                let k = i as usize;
                if movedir[k] < 0.0 {
                    dist = (dist as f64 + fabs(movedir[k]) * fabs(bboxmaxs[k])) as f32;
                } else {
                    dist = (dist as f64 + fabs(movedir[k]) * fabs(bboxmins[k])) as f32;
                }
                i += 1;
            }
            //calculate the goal origin
            VectorMA(origin.as_ptr(), -dist, movedir.as_ptr(), goalorigin.as_mut_ptr());
            //
            VectorCopy(goalorigin.as_ptr(), start.as_mut_ptr());
            start[2] += 24.0;
            VectorCopy(start.as_ptr(), end.as_mut_ptr());
            end[2] -= 512.0;
            numareas = trap_AAS_TraceAreas(start.as_mut_ptr(), end.as_mut_ptr(), areas.as_mut_ptr(), points.as_mut_ptr(), 10);
            //
            i = numareas - 1;
            while i >= 0 {
                if trap_AAS_AreaReachability(areas[i as usize]) != 0 {
                    break;
                }
                i -= 1;
            }
            if i < 0 {
                // FIXME: trace forward and maybe in other directions to find a valid area
            }
            if i >= 0 {
                //
                VectorCopy(points[i as usize].as_ptr(), (*activategoal).goal.origin.as_mut_ptr());
                (*activategoal).goal.areanum = areas[i as usize];
                VectorSet((*activategoal).goal.mins.as_mut_ptr(), 8.0, 8.0, 8.0);
                VectorSet((*activategoal).goal.maxs.as_mut_ptr(), -8.0, -8.0, -8.0);
                //
                i = 0;
                while i < 3 {
                    let k = i as usize;
                    if movedir[k] < 0.0 {
                        (*activategoal).goal.maxs[k] =
                            ((*activategoal).goal.maxs[k] as f64 + fabs(movedir[k]) * fabs(extramaxs[k])) as f32;
                    } else {
                        (*activategoal).goal.mins[k] =
                            ((*activategoal).goal.mins[k] as f64 + fabs(movedir[k]) * fabs(extramins[k])) as f32;
                    }
                    i += 1;
                } //end for
                //
                (*activategoal).goal.entitynum = entitynum;
                (*activategoal).goal.number = 0;
                (*activategoal).goal.flags = 0;
                return qtrue;
            }
        }
        qfalse
    } else {
        //add bounding box size to the dist
        trap_AAS_PresenceTypeBoundingBox(PRESENCE_CROUCH, bboxmins.as_mut_ptr(), bboxmaxs.as_mut_ptr());
        i = 0;
        while i < 3 {
            let k = i as usize;
            if movedir[k] < 0.0 {
                dist = (dist as f64 + fabs(movedir[k]) * fabs(bboxmaxs[k])) as f32;
            } else {
                dist = (dist as f64 + fabs(movedir[k]) * fabs(bboxmins[k])) as f32;
            }
            i += 1;
        }
        //calculate the goal origin
        VectorMA(origin.as_ptr(), -dist, movedir.as_ptr(), goalorigin.as_mut_ptr());
        //
        VectorCopy(goalorigin.as_ptr(), start.as_mut_ptr());
        start[2] += 24.0;
        VectorCopy(start.as_ptr(), end.as_mut_ptr());
        end[2] -= 100.0;
        numareas = trap_AAS_TraceAreas(start.as_mut_ptr(), end.as_mut_ptr(), areas.as_mut_ptr(), null_mut(), 10);
        //
        i = 0;
        while i < numareas {
            if trap_AAS_AreaReachability(areas[i as usize]) != 0 {
                break;
            }
            i += 1;
        }
        if i < numareas {
            //
            VectorCopy(origin.as_ptr(), (*activategoal).goal.origin.as_mut_ptr());
            (*activategoal).goal.areanum = areas[i as usize];
            VectorSubtract(mins.as_ptr(), origin.as_ptr(), (*activategoal).goal.mins.as_mut_ptr());
            VectorSubtract(maxs.as_ptr(), origin.as_ptr(), (*activategoal).goal.maxs.as_mut_ptr());
            //
            i = 0;
            while i < 3 {
                let k = i as usize;
                if movedir[k] < 0.0 {
                    (*activategoal).goal.maxs[k] = ((*activategoal).goal.maxs[k] as f64 + fabs(movedir[k]) * fabs(extramaxs[k])) as f32;
                } else {
                    (*activategoal).goal.mins[k] = ((*activategoal).goal.mins[k] as f64 + fabs(movedir[k]) * fabs(extramins[k])) as f32;
                }
                i += 1;
            } //end for
            //
            (*activategoal).goal.entitynum = entitynum;
            (*activategoal).goal.number = 0;
            (*activategoal).goal.flags = 0;
            return qtrue;
        }
        qfalse
    }
}

/*
==================
BotFuncDoorGoal
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotFuncDoorActivateGoal(bs: *mut bot_state_t, bspent: c_int, activategoal: *mut bot_activategoal_t) -> c_int {
    let modelindex: c_int;
    let entitynum: c_int;
    let mut model: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];

    //shoot at the shootable door
    trap_AAS_ValueForBSPEpairKey(bspent, c!("model") as *mut c_char, model.as_mut_ptr(), size_of_val(&model) as c_int);
    if model[0] == 0 {
        return qfalse;
    }
    modelindex = atoi(model.as_ptr().add(1));
    if modelindex == 0 {
        return qfalse;
    }
    VectorClear(angles.as_mut_ptr());
    entitynum = BotModelMinsMaxs(modelindex, ET_MOVER, 0, mins.as_mut_ptr(), maxs.as_mut_ptr());
    //door origin
    VectorAdd(mins.as_ptr(), maxs.as_ptr(), origin.as_mut_ptr());
    VectorScale(origin.as_ptr(), 0.5, origin.as_mut_ptr());
    VectorCopy(origin.as_ptr(), (*activategoal).target.as_mut_ptr());
    (*activategoal).shoot = qtrue;
    //
    (*activategoal).goal.entitynum = entitynum; //NOTE: this is the entity number of the shootable door
    (*activategoal).goal.number = 0;
    (*activategoal).goal.flags = 0;
    VectorCopy((*bs).origin.as_ptr(), (*activategoal).goal.origin.as_mut_ptr());
    (*activategoal).goal.areanum = (*bs).areanum;
    VectorSet((*activategoal).goal.mins.as_mut_ptr(), -8.0, -8.0, -8.0);
    VectorSet((*activategoal).goal.maxs.as_mut_ptr(), 8.0, 8.0, 8.0);
    qtrue
}

/*
==================
BotTriggerMultipleGoal
==================
*/
#[no_mangle]
// (the C does not use bs)
#[allow(unused_variables)]
pub unsafe extern "C" fn BotTriggerMultipleActivateGoal(bs: *mut bot_state_t, bspent: c_int, activategoal: *mut bot_activategoal_t) -> c_int {
    let mut i: c_int;
    let mut areas: [c_int; 10] = [0; 10];
    let numareas: c_int;
    let modelindex: c_int;
    let entitynum: c_int;
    let mut model: [c_char; 128] = [0; 128];
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let mut goalorigin: vec3_t = [0.0; 3];

    (*activategoal).shoot = qfalse;
    VectorClear((*activategoal).target.as_mut_ptr());
    //create a bot goal towards the trigger
    trap_AAS_ValueForBSPEpairKey(bspent, c!("model") as *mut c_char, model.as_mut_ptr(), size_of_val(&model) as c_int);
    if model[0] == 0 {
        return qfalse;
    }
    modelindex = atoi(model.as_ptr().add(1));
    if modelindex == 0 {
        return qfalse;
    }
    VectorClear(angles.as_mut_ptr());
    entitynum = BotModelMinsMaxs(modelindex, 0, CONTENTS_TRIGGER, mins.as_mut_ptr(), maxs.as_mut_ptr());
    //trigger origin
    VectorAdd(mins.as_ptr(), maxs.as_ptr(), origin.as_mut_ptr());
    VectorScale(origin.as_ptr(), 0.5, origin.as_mut_ptr());
    VectorCopy(origin.as_ptr(), goalorigin.as_mut_ptr());
    //
    VectorCopy(goalorigin.as_ptr(), start.as_mut_ptr());
    start[2] += 24.0;
    VectorCopy(start.as_ptr(), end.as_mut_ptr());
    end[2] -= 100.0;
    numareas = trap_AAS_TraceAreas(start.as_mut_ptr(), end.as_mut_ptr(), areas.as_mut_ptr(), null_mut(), 10);
    //
    i = 0;
    while i < numareas {
        if trap_AAS_AreaReachability(areas[i as usize]) != 0 {
            break;
        }
        i += 1;
    }
    if i < numareas {
        VectorCopy(origin.as_ptr(), (*activategoal).goal.origin.as_mut_ptr());
        (*activategoal).goal.areanum = areas[i as usize];
        VectorSubtract(mins.as_ptr(), origin.as_ptr(), (*activategoal).goal.mins.as_mut_ptr());
        VectorSubtract(maxs.as_ptr(), origin.as_ptr(), (*activategoal).goal.maxs.as_mut_ptr());
        //
        (*activategoal).goal.entitynum = entitynum;
        (*activategoal).goal.number = 0;
        (*activategoal).goal.flags = 0;
        return qtrue;
    }
    qfalse
}

/*
==================
BotPopFromActivateGoalStack
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotPopFromActivateGoalStack(bs: *mut bot_state_t) -> c_int {
    if (*bs).activatestack.is_null() {
        return qfalse;
    }
    BotEnableActivateGoalAreas((*bs).activatestack, qtrue);
    (*(*bs).activatestack).inuse = qfalse;
    (*(*bs).activatestack).justused_time = FloatTime();
    (*bs).activatestack = (*(*bs).activatestack).next;
    qtrue
}

/*
==================
BotPushOntoActivateGoalStack
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotPushOntoActivateGoalStack(bs: *mut bot_state_t, activategoal: *mut bot_activategoal_t) -> c_int {
    let mut i: usize;
    let mut best: c_int;
    let mut besttime: f32;

    best = -1;
    besttime = FloatTime() + 9999.0;
    //
    i = 0;
    while i < MAX_ACTIVATESTACK as usize {
        if (*bs).activategoalheap[i].inuse == 0 {
            if (*bs).activategoalheap[i].justused_time < besttime {
                besttime = (*bs).activategoalheap[i].justused_time;
                best = i as c_int;
            }
        }
        i += 1;
    }
    if best != -1 {
        let b = best as usize;
        (*bs).activategoalheap[b] = *activategoal;
        (*bs).activategoalheap[b].inuse = qtrue;
        (*bs).activategoalheap[b].next = (*bs).activatestack;
        (*bs).activatestack = addr_of_mut!((*bs).activategoalheap[b]);
        return qtrue;
    }
    qfalse
}

/*
==================
BotClearActivateGoalStack
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotClearActivateGoalStack(bs: *mut bot_state_t) {
    while !(*bs).activatestack.is_null() {
        BotPopFromActivateGoalStack(bs);
    }
}

/*
==================
BotEnableActivateGoalAreas
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotEnableActivateGoalAreas(activategoal: *mut bot_activategoal_t, enable: c_int) {
    let mut i: c_int;

    if (*activategoal).areasdisabled == (enable == 0) as c_int {
        return;
    }
    i = 0;
    while i < (*activategoal).numareas {
        trap_AAS_EnableRoutingArea((*activategoal).areas[i as usize], enable);
        i += 1;
    }
    (*activategoal).areasdisabled = (enable == 0) as c_int;
}

/*
==================
BotIsGoingToActivateEntity
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotIsGoingToActivateEntity(bs: *mut bot_state_t, entitynum: c_int) -> c_int {
    let mut a: *mut bot_activategoal_t;
    let mut i: usize;

    a = (*bs).activatestack;
    while !a.is_null() {
        if (*a).time < FloatTime() {
            a = (*a).next;
            continue;
        }
        if (*a).goal.entitynum == entitynum {
            return qtrue;
        }
        a = (*a).next;
    }
    i = 0;
    while i < MAX_ACTIVATESTACK as usize {
        if (*bs).activategoalheap[i].inuse != 0 {
            i += 1;
            continue;
        }
        //
        if (*bs).activategoalheap[i].goal.entitynum == entitynum {
            // if the bot went for this goal less than 2 seconds ago
            if (*bs).activategoalheap[i].justused_time > FloatTime() - 2.0 {
                return qtrue;
            }
        }
        i += 1;
    }
    qfalse
}

/*
==================
BotGetActivateGoal

  returns the number of the bsp entity to activate
  goal->entitynum will be set to the game entity to activate
==================
*/
//#define OBSTACLEDEBUG

#[no_mangle]
pub unsafe extern "C" fn BotGetActivateGoal(bs: *mut bot_state_t, entitynum: c_int, activategoal: *mut bot_activategoal_t) -> c_int {
    let mut i: c_int;
    let mut ent: c_int;
    let mut cur_entities: [c_int; 10] = [0; 10];
    let mut spawnflags: c_int = 0;
    let modelindex: c_int;
    let mut areas: [c_int; (MAX_ACTIVATEAREAS * 2) as usize] = [0; (MAX_ACTIVATEAREAS * 2) as usize];
    let numareas: c_int;
    let mut t: c_int;
    let mut model: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];
    let mut tmpmodel: [c_char; 128] = [0; 128];
    let mut target: [c_char; 128] = [0; 128];
    let mut classname: [c_char; 128] = [0; 128];
    let mut health: f32 = 0.0;
    let mut targetname: [[c_char; 128]; 10] = [[0; 128]; 10];
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let mut areainfo: aas_areainfo_t = core::mem::zeroed();
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    let mut absmins: vec3_t = [0.0; 3];
    let mut absmaxs: vec3_t = [0.0; 3];

    memset(activategoal as *mut c_void, 0, size_of::<bot_activategoal_t>());
    BotEntityInfo(entitynum, &mut entinfo);
    Com_sprintf(model.as_mut_ptr(), size_of_val(&model) as c_int, c!("*%d"), entinfo.modelindex);
    ent = trap_AAS_NextBSPEntity(0);
    while ent != 0 {
        if trap_AAS_ValueForBSPEpairKey(ent, c!("model") as *mut c_char, tmpmodel.as_mut_ptr(), size_of_val(&tmpmodel) as c_int) == 0 {
            ent = trap_AAS_NextBSPEntity(ent);
            continue;
        }
        if strcmp(model.as_ptr(), tmpmodel.as_ptr()) == 0 {
            break;
        }
        ent = trap_AAS_NextBSPEntity(ent);
    }
    if ent == 0 {
        BotAI_Print(PRT_ERROR, c!("BotGetActivateGoal: no entity found with model %s\n") as *mut c_char, model.as_ptr());
        return 0;
    }
    trap_AAS_ValueForBSPEpairKey(ent, c!("classname") as *mut c_char, classname.as_mut_ptr(), size_of_val(&classname) as c_int);
    // (the C's `if (!classname)` tests an array: never true)
    //if it is a door
    if strcmp(classname.as_ptr(), c!("func_door")) == 0 {
        if trap_AAS_FloatForBSPEpairKey(ent, c!("health") as *mut c_char, &mut health) != 0 {
            //if the door has health then the door must be shot to open
            if health != 0.0 {
                BotFuncDoorActivateGoal(bs, ent, activategoal);
                return ent;
            }
        }
        //
        trap_AAS_IntForBSPEpairKey(ent, c!("spawnflags") as *mut c_char, &mut spawnflags);
        // if the door starts open then just wait for the door to return
        if spawnflags & 1 != 0 {
            return 0;
        }
        //get the door origin
        if trap_AAS_VectorForBSPEpairKey(ent, c!("origin") as *mut c_char, origin.as_mut_ptr()) == 0 {
            VectorClear(origin.as_mut_ptr());
        }
        //if the door is open or opening already
        if VectorCompare(origin.as_ptr(), entinfo.origin.as_ptr()) == 0 {
            return 0;
        }
        // store all the areas the door is in
        trap_AAS_ValueForBSPEpairKey(ent, c!("model") as *mut c_char, model.as_mut_ptr(), size_of_val(&model) as c_int);
        if model[0] != 0 {
            modelindex = atoi(model.as_ptr().add(1));
            if modelindex != 0 {
                VectorClear(angles.as_mut_ptr());
                BotModelMinsMaxs(modelindex, ET_MOVER, 0, absmins.as_mut_ptr(), absmaxs.as_mut_ptr());
                //
                numareas = trap_AAS_BBoxAreas(absmins.as_mut_ptr(), absmaxs.as_mut_ptr(), areas.as_mut_ptr(), MAX_ACTIVATEAREAS * 2);
                // store the areas with reachabilities first
                i = 0;
                while i < numareas {
                    if (*activategoal).numareas >= MAX_ACTIVATEAREAS {
                        break;
                    }
                    if trap_AAS_AreaReachability(areas[i as usize]) == 0 {
                        i += 1;
                        continue;
                    }
                    trap_AAS_AreaInfo(areas[i as usize], &mut areainfo as *mut _ as *mut c_void);
                    if areainfo.contents & AREACONTENTS_MOVER != 0 {
                        (*activategoal).areas[(*activategoal).numareas as usize] = areas[i as usize];
                        (*activategoal).numareas += 1;
                    }
                    i += 1;
                }
                // store any remaining areas
                i = 0;
                while i < numareas {
                    if (*activategoal).numareas >= MAX_ACTIVATEAREAS {
                        break;
                    }
                    if trap_AAS_AreaReachability(areas[i as usize]) != 0 {
                        i += 1;
                        continue;
                    }
                    trap_AAS_AreaInfo(areas[i as usize], &mut areainfo as *mut _ as *mut c_void);
                    if areainfo.contents & AREACONTENTS_MOVER != 0 {
                        (*activategoal).areas[(*activategoal).numareas as usize] = areas[i as usize];
                        (*activategoal).numareas += 1;
                    }
                    i += 1;
                }
            }
        }
    }
    // if the bot is blocked by or standing on top of a button
    if strcmp(classname.as_ptr(), c!("func_button")) == 0 {
        return 0;
    }
    // get the targetname so we can find an entity with a matching target
    if trap_AAS_ValueForBSPEpairKey(ent, c!("targetname") as *mut c_char, targetname[0].as_mut_ptr(), size_of_val(&targetname[0]) as c_int) == 0 {
        if bot_developer.integer != 0 {
            BotAI_Print(PRT_ERROR, c!("BotGetActivateGoal: entity with model \"%s\" has no targetname\n") as *mut c_char, model.as_ptr());
        }
        return 0;
    }
    // allow tree-like activation
    cur_entities[0] = trap_AAS_NextBSPEntity(0);
    i = 0;
    while i >= 0 && i < 10 {
        let k = i as usize;
        ent = cur_entities[k];
        while ent != 0 {
            if trap_AAS_ValueForBSPEpairKey(ent, c!("target") as *mut c_char, target.as_mut_ptr(), size_of_val(&target) as c_int) == 0 {
                ent = trap_AAS_NextBSPEntity(ent);
                continue;
            }
            if strcmp(targetname[k].as_ptr(), target.as_ptr()) == 0 {
                cur_entities[k] = trap_AAS_NextBSPEntity(ent);
                break;
            }
            ent = trap_AAS_NextBSPEntity(ent);
        }
        if ent == 0 {
            if bot_developer.integer != 0 {
                BotAI_Print(PRT_ERROR, c!("BotGetActivateGoal: no entity with target \"%s\"\n") as *mut c_char, targetname[k].as_ptr());
            }
            i -= 1;
            continue;
        }
        if trap_AAS_ValueForBSPEpairKey(ent, c!("classname") as *mut c_char, classname.as_mut_ptr(), size_of_val(&classname) as c_int) == 0 {
            if bot_developer.integer != 0 {
                BotAI_Print(
                    PRT_ERROR,
                    c!("BotGetActivateGoal: entity with target \"%s\" has no classname\n") as *mut c_char,
                    targetname[k].as_ptr(),
                );
            }
            continue;
        }
        // BSP button model
        if strcmp(classname.as_ptr(), c!("func_button")) == 0 {
            //
            if BotFuncButtonActivateGoal(bs, ent, activategoal) == 0 {
                continue;
            }
            // if the bot tries to activate this button already
            if !(*bs).activatestack.is_null()
                && (*(*bs).activatestack).inuse != 0
                && (*(*bs).activatestack).goal.entitynum == (*activategoal).goal.entitynum
                && (*(*bs).activatestack).time > FloatTime()
                && (*(*bs).activatestack).start_time < FloatTime() - 2.0
            {
                continue;
            }
            // if the bot is in a reachability area
            if trap_AAS_AreaReachability((*bs).areanum) != 0 {
                // disable all areas the blocking entity is in
                BotEnableActivateGoalAreas(activategoal, qfalse);
                //
                t = trap_AAS_AreaTravelTimeToGoalArea((*bs).areanum, (*bs).origin.as_mut_ptr(), (*activategoal).goal.areanum, (*bs).tfl);
                // if the button is not reachable
                if t == 0 {
                    continue;
                }
                (*activategoal).time = (FloatTime() as f64 + t as f64 * 0.01 + 5.0) as f32;
            }
            return ent;
        }
        // invisible trigger multiple box
        else if strcmp(classname.as_ptr(), c!("trigger_multiple")) == 0 {
            //
            if BotTriggerMultipleActivateGoal(bs, ent, activategoal) == 0 {
                continue;
            }
            // if the bot tries to activate this trigger already
            if !(*bs).activatestack.is_null()
                && (*(*bs).activatestack).inuse != 0
                && (*(*bs).activatestack).goal.entitynum == (*activategoal).goal.entitynum
                && (*(*bs).activatestack).time > FloatTime()
                && (*(*bs).activatestack).start_time < FloatTime() - 2.0
            {
                continue;
            }
            // if the bot is in a reachability area
            if trap_AAS_AreaReachability((*bs).areanum) != 0 {
                // disable all areas the blocking entity is in
                BotEnableActivateGoalAreas(activategoal, qfalse);
                //
                t = trap_AAS_AreaTravelTimeToGoalArea((*bs).areanum, (*bs).origin.as_mut_ptr(), (*activategoal).goal.areanum, (*bs).tfl);
                // if the trigger is not reachable
                if t == 0 {
                    continue;
                }
                (*activategoal).time = (FloatTime() as f64 + t as f64 * 0.01 + 5.0) as f32;
            }
            return ent;
        } else if strcmp(classname.as_ptr(), c!("func_timer")) == 0 {
            // just skip the func_timer
            continue;
        }
        // the actual button or trigger might be linked through a target_relay or target_delay
        else if strcmp(classname.as_ptr(), c!("target_relay")) == 0 || strcmp(classname.as_ptr(), c!("target_delay")) == 0 {
            // found in the C: at the tenth level (i == 9) the C reads the
            // targetname into targetname[10] and stores the next entity in
            // cur_entities[10], past both arrays, and then leaves the loop;
            // here a scratch buffer takes the targetname and the entity is
            // not stored
            if k + 1 < 10 {
                if trap_AAS_ValueForBSPEpairKey(ent, c!("targetname") as *mut c_char, targetname[k + 1].as_mut_ptr(), size_of_val(&targetname[0]) as c_int)
                    != 0
                {
                    i += 1;
                    cur_entities[i as usize] = trap_AAS_NextBSPEntity(0);
                }
            } else {
                let mut scratch: [c_char; 128] = [0; 128];
                if trap_AAS_ValueForBSPEpairKey(ent, c!("targetname") as *mut c_char, scratch.as_mut_ptr(), size_of_val(&targetname[0]) as c_int) != 0 {
                    i += 1;
                    trap_AAS_NextBSPEntity(0);
                }
            }
        }
    }
    //#ifdef OBSTACLEDEBUG
    //	BotAI_Print(PRT_ERROR, "BotGetActivateGoal: no valid activator for entity with target \"%s\"\n", targetname[0]);
    //#endif
    0
}

/*
==================
BotGoForActivateGoal
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotGoForActivateGoal(bs: *mut bot_state_t, activategoal: *mut bot_activategoal_t) -> c_int {
    let mut activateinfo: aas_entityinfo_t = core::mem::zeroed();

    (*activategoal).inuse = qtrue;
    if (*activategoal).time == 0.0 {
        (*activategoal).time = FloatTime() + 10.0;
    }
    (*activategoal).start_time = FloatTime();
    BotEntityInfo((*activategoal).goal.entitynum, &mut activateinfo);
    VectorCopy(activateinfo.origin.as_ptr(), (*activategoal).origin.as_mut_ptr());
    //
    if BotPushOntoActivateGoalStack(bs, activategoal) != 0 {
        // enter the activate entity AI node
        AIEnter_Seek_ActivateEntity(bs, c!("BotGoForActivateGoal") as *mut c_char);
        qtrue
    } else {
        // enable any routing areas that were disabled
        BotEnableActivateGoalAreas(activategoal, qtrue);
        qfalse
    }
}

/*
==================
BotPrintActivateGoalInfo
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotPrintActivateGoalInfo(bs: *mut bot_state_t, activategoal: *mut bot_activategoal_t, bspent: c_int) {
    let mut netname: [c_char; MAX_NETNAME as usize] = [0; MAX_NETNAME as usize];
    let mut classname: [c_char; 128] = [0; 128];
    let mut buf: [c_char; 128] = [0; 128];

    ClientName((*bs).client, netname.as_mut_ptr(), size_of_val(&netname) as c_int);
    trap_AAS_ValueForBSPEpairKey(bspent, c!("classname") as *mut c_char, classname.as_mut_ptr(), size_of_val(&classname) as c_int);
    if (*activategoal).shoot != 0 {
        Com_sprintf(
            buf.as_mut_ptr(),
            size_of_val(&buf) as c_int,
            c!("%s: I have to shoot at a %s from %1.1f %1.1f %1.1f in area %d\n"),
            netname.as_ptr(),
            classname.as_ptr(),
            (*activategoal).goal.origin[0] as f64,
            (*activategoal).goal.origin[1] as f64,
            (*activategoal).goal.origin[2] as f64,
            (*activategoal).goal.areanum,
        );
    } else {
        Com_sprintf(
            buf.as_mut_ptr(),
            size_of_val(&buf) as c_int,
            c!("%s: I have to activate a %s at %1.1f %1.1f %1.1f in area %d\n"),
            netname.as_ptr(),
            classname.as_ptr(),
            (*activategoal).goal.origin[0] as f64,
            (*activategoal).goal.origin[1] as f64,
            (*activategoal).goal.origin[2] as f64,
            (*activategoal).goal.areanum,
        );
    }
    trap_EA_Say((*bs).client, buf.as_mut_ptr());
}

/*
==================
BotRandomMove
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotRandomMove(bs: *mut bot_state_t, moveresult: *mut bot_moveresult_t) {
    let mut dir: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];

    angles[0] = 0.0;
    angles[1] = random() * 360.0;
    angles[2] = 0.0;
    AngleVectors(angles.as_ptr(), dir.as_mut_ptr(), null_mut(), null_mut());

    trap_BotMoveInDirection((*bs).ms, dir.as_mut_ptr(), 400.0, MOVE_WALK);

    (*moveresult).failure = qfalse;
    VectorCopy(dir.as_ptr(), (*moveresult).movedir.as_mut_ptr());
}

/*
==================
BotAIBlocked

Very basic handling of bots being blocked by other entities.
Check what kind of entity is blocking the bot and try to activate
it. If that's not an option then try to walk around or over the entity.
Before the bot ends in this part of the AI it should predict which doors to
open, which buttons to activate etc.
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotAIBlocked(bs: *mut bot_state_t, moveresult: *mut bot_moveresult_t, activate: c_int) {
    let movetype: c_int;
    let bspent: c_int;
    let mut hordir: vec3_t = [0.0; 3];
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut sideward: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    let up: vec3_t = [0.0, 0.0, 1.0];
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let mut activategoal: bot_activategoal_t = core::mem::zeroed();

    // if the bot is not blocked by anything
    if (*moveresult).blocked == 0 {
        (*bs).notblocked_time = FloatTime();
        return;
    }
    // if stuck in a solid area
    if (*moveresult).type_ == RESULTTYPE_INSOLIDAREA {
        // move in a random direction in the hope to get out
        BotRandomMove(bs, moveresult);
        //
        return;
    }
    // get info for the entity that is blocking the bot
    BotEntityInfo((*moveresult).blockentity, &mut entinfo);
    //#ifdef OBSTACLEDEBUG
    //	ClientName(bs->client, netname, sizeof(netname));
    //	BotAI_Print(PRT_MESSAGE, "%s: I'm blocked by model %d\n", netname, entinfo.modelindex);
    //#endif // OBSTACLEDEBUG
    // if blocked by a bsp model and the bot wants to activate it
    if activate != 0 && entinfo.modelindex > 0 && entinfo.modelindex <= max_bspmodelindex {
        // find the bsp entity which should be activated in order to get the blocking entity out of the way
        bspent = BotGetActivateGoal(bs, entinfo.number, &mut activategoal);
        if bspent != 0 {
            //
            if !(*bs).activatestack.is_null() && (*(*bs).activatestack).inuse == 0 {
                (*bs).activatestack = null_mut();
            }
            // if not already trying to activate this entity
            if BotIsGoingToActivateEntity(bs, activategoal.goal.entitynum) == 0 {
                //
                BotGoForActivateGoal(bs, &mut activategoal);
            }
            // if ontop of an obstacle or
            // if the bot is not in a reachability area it'll still
            // need some dynamic obstacle avoidance, otherwise return
            if (*moveresult).flags & MOVERESULT_ONTOPOFOBSTACLE == 0 && trap_AAS_AreaReachability((*bs).areanum) != 0 {
                return;
            }
        } else {
            // enable any routing areas that were disabled
            BotEnableActivateGoalAreas(&mut activategoal, qtrue);
        }
    }
    // just some basic dynamic obstacle avoidance code
    hordir[0] = (*moveresult).movedir[0];
    hordir[1] = (*moveresult).movedir[1];
    hordir[2] = 0.0;
    // if no direction just take a random direction
    if (VectorNormalize(hordir.as_mut_ptr()) as f64) < 0.1 {
        VectorSet(angles.as_mut_ptr(), 0.0, 360.0 * random(), 0.0);
        AngleVectors(angles.as_ptr(), hordir.as_mut_ptr(), null_mut(), null_mut());
    }
    //
    //if (moveresult->flags & MOVERESULT_ONTOPOFOBSTACLE) movetype = MOVE_JUMP;
    //else
    movetype = MOVE_WALK;
    // if there's an obstacle at the bot's feet and head then
    // the bot might be able to crouch through
    VectorCopy((*bs).origin.as_ptr(), start.as_mut_ptr());
    start[2] += 18.0;
    VectorMA(start.as_ptr(), 5.0, hordir.as_ptr(), end.as_mut_ptr());
    VectorSet(mins.as_mut_ptr(), -16.0, -16.0, -24.0);
    VectorSet(maxs.as_mut_ptr(), 16.0, 16.0, 4.0);
    //
    //bsptrace = AAS_Trace(start, mins, maxs, end, bs->entitynum, MASK_PLAYERSOLID);
    //if (bsptrace.fraction >= 1) movetype = MOVE_CROUCH;
    // get the sideward vector
    CrossProduct(hordir.as_ptr(), up.as_ptr(), sideward.as_mut_ptr());
    //
    if (*bs).flags & BFL_AVOIDRIGHT != 0 {
        VectorNegate(sideward.as_ptr(), sideward.as_mut_ptr());
    }
    // try to crouch straight forward?
    if movetype != MOVE_CROUCH || trap_BotMoveInDirection((*bs).ms, hordir.as_mut_ptr(), 400.0, movetype) == 0 {
        // perform the movement
        if trap_BotMoveInDirection((*bs).ms, sideward.as_mut_ptr(), 400.0, movetype) == 0 {
            // flip the avoid direction flag
            (*bs).flags ^= BFL_AVOIDRIGHT;
            // flip the direction
            // VectorNegate(sideward, sideward);
            VectorMA(sideward.as_ptr(), -1.0, hordir.as_ptr(), sideward.as_mut_ptr());
            // move in the other direction
            trap_BotMoveInDirection((*bs).ms, sideward.as_mut_ptr(), 400.0, movetype);
        }
    }
    //
    if ((*bs).notblocked_time as f64) < FloatTime() as f64 - 0.4 {
        // just reset goals and hope the bot will go into another direction?
        // is this still needed??
        if ainode_is(bs, AINode_Seek_NBG) {
            (*bs).nbg_time = 0.0;
        } else if ainode_is(bs, AINode_Seek_LTG) {
            (*bs).ltg_time = 0.0;
        }
    }
}

/*
==================
BotAIPredictObstacles

Predict the route towards the goal and check if the bot
will be blocked by certain obstacles. When the bot has obstacles
on it's path the bot should figure out if they can be removed
by activating certain entities.
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotAIPredictObstacles(bs: *mut bot_state_t, goal: *mut bot_goal_t) -> c_int {
    let modelnum: c_int;
    let entitynum: c_int;
    let bspent: c_int;
    let mut activategoal: bot_activategoal_t = core::mem::zeroed();
    let mut route: aas_predictroute_t = core::mem::zeroed();

    if bot_predictobstacles.integer == 0 {
        return qfalse;
    }

    // always predict when the goal change or at regular intervals
    if (*bs).predictobstacles_goalareanum == (*goal).areanum && (*bs).predictobstacles_time > FloatTime() - 6.0 {
        return qfalse;
    }
    (*bs).predictobstacles_goalareanum = (*goal).areanum;
    (*bs).predictobstacles_time = FloatTime();

    // predict at most 100 areas or 10 seconds ahead
    trap_AAS_PredictRoute(
        &mut route as *mut _ as *mut c_void,
        (*bs).areanum,
        (*bs).origin.as_mut_ptr(),
        (*goal).areanum,
        (*bs).tfl,
        100,
        1000,
        RSE_USETRAVELTYPE | RSE_ENTERCONTENTS,
        AREACONTENTS_MOVER,
        TFL_BRIDGE,
        0,
    );
    // if bot has to travel through an area with a mover
    if route.stopevent & RSE_ENTERCONTENTS != 0 {
        // if the bot will run into a mover
        if route.endcontents & AREACONTENTS_MOVER != 0 {
            //NOTE: this only works with bspc 2.1 or higher
            modelnum = (route.endcontents & AREACONTENTS_MODELNUM) >> AREACONTENTS_MODELNUMSHIFT;
            if modelnum != 0 {
                //
                entitynum = BotModelMinsMaxs(modelnum, ET_MOVER, 0, null_mut(), null_mut());
                if entitynum != 0 {
                    //NOTE: BotGetActivateGoal already checks if the door is open or not
                    bspent = BotGetActivateGoal(bs, entitynum, &mut activategoal);
                    if bspent != 0 {
                        //
                        if !(*bs).activatestack.is_null() && (*(*bs).activatestack).inuse == 0 {
                            (*bs).activatestack = null_mut();
                        }
                        // if not already trying to activate this entity
                        if BotIsGoingToActivateEntity(bs, activategoal.goal.entitynum) == 0 {
                            //
                            //BotAI_Print(PRT_MESSAGE, "blocked by mover model %d, entity %d ?\n", modelnum, entitynum);
                            //
                            BotGoForActivateGoal(bs, &mut activategoal);
                            return qtrue;
                        } else {
                            // enable any routing areas that were disabled
                            BotEnableActivateGoalAreas(&mut activategoal, qtrue);
                        }
                    }
                }
            }
        }
    } else if route.stopevent & RSE_USETRAVELTYPE != 0 {
        if route.endtravelflags & TFL_BRIDGE != 0 {
            //FIXME: check if the bridge is available to travel over
        }
    }
    qfalse
}

/*
==================
BotCheckConsoleMessages
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotCheckConsoleMessages(bs: *mut bot_state_t) {
    let mut botname: [c_char; MAX_NETNAME as usize] = [0; MAX_NETNAME as usize];
    let mut message: [c_char; MAX_MESSAGE_SIZE as usize] = [0; MAX_MESSAGE_SIZE as usize];
    let mut netname: [c_char; MAX_NETNAME as usize] = [0; MAX_NETNAME as usize];
    let mut ptr: *mut c_char;
    let mut chat_reply: f32;
    let mut context: c_int;
    let mut handle: c_int;
    let mut m: bot_consolemessage_t = core::mem::zeroed();
    let mut match_: bot_match_t = core::mem::zeroed();

    //the name of this bot
    ClientName((*bs).client, botname.as_mut_ptr(), size_of_val(&botname) as c_int);
    //
    loop {
        handle = trap_BotNextConsoleMessage((*bs).cs, &mut m as *mut _ as *mut c_void);
        if handle == 0 {
            break;
        }
        //if the chat state is flooded with messages the bot will read them quickly
        if trap_BotNumConsoleMessages((*bs).cs) < 10 {
            //if it is a chat message the bot needs some time to read it
            if m.type_ == CMS_CHAT && m.time > FloatTime() - (1.0 + random()) {
                break;
            }
        }
        //
        ptr = m.message.as_mut_ptr();
        //if it is a chat message then don't unify white spaces and don't
        //replace synonyms in the netname
        if m.type_ == CMS_CHAT {
            //
            if trap_BotFindMatch(m.message.as_mut_ptr(), &mut match_ as *mut _ as *mut c_void, MTCONTEXT_REPLYCHAT as c_ulong) != 0 {
                // found in the C: the offset is a (signed) char, so an
                // offset of 128 or more points before the message; here it
                // is taken as unsigned, inside the message
                ptr = m.message.as_mut_ptr().add(match_.variables[MESSAGE as usize].offset as u8 as usize);
            }
        }
        //unify the white spaces in the message
        trap_UnifyWhiteSpaces(ptr);
        //replace synonyms in the right context
        context = BotSynonymContext(bs);
        trap_BotReplaceSynonyms(ptr, context as c_ulong);
        //if there's no match
        if BotMatchMessage(bs, m.message.as_mut_ptr()) == 0 {
            //if it is a chat message
            if m.type_ == CMS_CHAT && bot_nochat.integer == 0 {
                //
                if trap_BotFindMatch(m.message.as_mut_ptr(), &mut match_ as *mut _ as *mut c_void, MTCONTEXT_REPLYCHAT as c_ulong) == 0 {
                    trap_BotRemoveConsoleMessage((*bs).cs, handle);
                    continue;
                }
                //don't use eliza chats with team messages
                if match_.subtype & ST_TEAM != 0 {
                    trap_BotRemoveConsoleMessage((*bs).cs, handle);
                    continue;
                }
                //
                trap_BotMatchVariable(&mut match_ as *mut _ as *mut c_void, NETNAME, netname.as_mut_ptr(), size_of_val(&netname) as c_int);
                trap_BotMatchVariable(&mut match_ as *mut _ as *mut c_void, MESSAGE, message.as_mut_ptr(), size_of_val(&message) as c_int);
                //if this is a message from the bot self
                if (*bs).client == ClientFromName(netname.as_mut_ptr()) {
                    trap_BotRemoveConsoleMessage((*bs).cs, handle);
                    continue;
                }
                //unify the message
                trap_UnifyWhiteSpaces(message.as_mut_ptr());
                //
                trap_Cvar_Update(addr_of_mut!(bot_testrchat));
                if bot_testrchat.integer != 0 {
                    //
                    trap_BotLibVarSet(c!("bot_testrchat") as *mut c_char, c!("1") as *mut c_char);
                    //if bot replies with a chat message
                    if trap_BotReplyChat(
                        (*bs).cs,
                        message.as_mut_ptr(),
                        context,
                        CONTEXT_REPLY,
                        null_mut(),
                        null_mut(),
                        null_mut(),
                        null_mut(),
                        null_mut(),
                        null_mut(),
                        botname.as_mut_ptr(),
                        netname.as_mut_ptr(),
                    ) != 0
                    {
                        BotAI_Print(PRT_MESSAGE, c!("------------------------\n") as *mut c_char);
                    } else {
                        BotAI_Print(PRT_MESSAGE, c!("**** no valid reply ****\n") as *mut c_char);
                    }
                }
                //if at a valid chat position and not chatting already and not in teamplay
                else if !ainode_is(bs, AINode_Stand) && BotValidChatPosition(bs) != 0 && TeamPlayIsOn() == 0 {
                    chat_reply = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CHAT_REPLY, 0.0, 1.0);
                    if (random() as f64) < 1.5 / (NumBots().wrapping_add(1)) as f64 && random() < chat_reply {
                        //if bot replies with a chat message
                        if trap_BotReplyChat(
                            (*bs).cs,
                            message.as_mut_ptr(),
                            context,
                            CONTEXT_REPLY,
                            null_mut(),
                            null_mut(),
                            null_mut(),
                            null_mut(),
                            null_mut(),
                            null_mut(),
                            botname.as_mut_ptr(),
                            netname.as_mut_ptr(),
                        ) != 0
                        {
                            //remove the console message
                            trap_BotRemoveConsoleMessage((*bs).cs, handle);
                            (*bs).stand_time = FloatTime() + BotChatTime(bs);
                            AIEnter_Stand(bs, c!("BotCheckConsoleMessages: reply chat") as *mut c_char);
                            //EA_Say(bs->client, bs->cs.chatmessage);
                            break;
                        }
                    }
                }
            }
        }
        //remove the console message
        trap_BotRemoveConsoleMessage((*bs).cs, handle);
    }
}

/*
==================
BotCheckEvents
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotCheckForGrenades(bs: *mut bot_state_t, state: *mut entityState_t) {
    // if this is not a grenade
    if (*state).eType != ET_MISSILE || (*state).weapon != WP_GRENADE_LAUNCHER {
        return;
    }
    // try to avoid the grenade
    trap_BotAddAvoidSpot((*bs).ms, (*state).pos.trBase.as_mut_ptr(), 160.0, AVOID_ALWAYS);
}

/*
==================
BotCheckForProxMines
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn BotCheckForProxMines(bs: *mut bot_state_t, state: *mut entityState_t) {
    // if this is not a prox mine
    if (*state).eType != ET_MISSILE || (*state).weapon != WP_PROX_LAUNCHER {
        return;
    }
    // if this prox mine is from someone on our own team
    if (*state).generic1 == BotTeam(bs) {
        return;
    }
    // if the bot doesn't have a weapon to deactivate the mine
    if !((*bs).inventory[INVENTORY_PLASMAGUN as usize] > 0 && (*bs).inventory[INVENTORY_CELLS as usize] > 0)
        && !((*bs).inventory[INVENTORY_ROCKETLAUNCHER as usize] > 0 && (*bs).inventory[INVENTORY_ROCKETS as usize] > 0)
        && !((*bs).inventory[INVENTORY_BFG10K as usize] > 0 && (*bs).inventory[INVENTORY_BFGAMMO as usize] > 0)
    {
        return;
    }
    // try to avoid the prox mine
    trap_BotAddAvoidSpot((*bs).ms, (*state).pos.trBase.as_mut_ptr(), 160.0, AVOID_ALWAYS);
    //
    if (*bs).numproxmines >= MAX_PROXMINES {
        return;
    }
    (*bs).proxmines[(*bs).numproxmines as usize] = (*state).number;
    (*bs).numproxmines += 1;
}

/*
==================
BotCheckForKamikazeBody
==================
*/
#[cfg(missionpack)]
#[no_mangle]
pub unsafe extern "C" fn BotCheckForKamikazeBody(bs: *mut bot_state_t, state: *mut entityState_t) {
    // if this entity is not wearing the kamikaze
    if (*state).eFlags & EF_KAMIKAZE == 0 {
        return;
    }
    // if this entity isn't dead
    if (*state).eFlags & EF_DEAD == 0 {
        return;
    }
    //remember this kamikaze body
    (*bs).kamikazebody = (*state).number;
}

/*
==================
BotCheckEvents
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotCheckEvents(bs: *mut bot_state_t, state: *mut entityState_t) {
    let event: c_int;
    let mut buf: [c_char; 128] = [0; 128];
    #[cfg(missionpack)]
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();

    //NOTE: this sucks, we're accessing the gentity_t directly
    //but there's no other fast way to do it right now
    if (*bs).entityeventTime[(*state).number as usize] == g_entities[(*state).number as usize].eventTime {
        return;
    }
    (*bs).entityeventTime[(*state).number as usize] = g_entities[(*state).number as usize].eventTime;
    //if it's an event only entity
    if (*state).eType > ET_EVENTS {
        event = (*state).eType.wrapping_sub(ET_EVENTS) & !EV_EVENT_BITS;
    } else {
        event = (*state).event & !EV_EVENT_BITS;
    }
    //
    match event {
        //client obituary event
        EV_OBITUARY => {
            let target: c_int;
            let attacker: c_int;
            let mod_: c_int;

            target = (*state).otherEntityNum;
            attacker = (*state).otherEntityNum2;
            mod_ = (*state).eventParm;
            //
            if target == (*bs).client {
                (*bs).botdeathtype = mod_;
                (*bs).lastkilledby = attacker;
                //
                if target == attacker || target == ENTITYNUM_NONE || target == ENTITYNUM_WORLD {
                    (*bs).botsuicide = qtrue;
                } else {
                    (*bs).botsuicide = qfalse;
                }
                //
                (*bs).num_deaths = (*bs).num_deaths.wrapping_add(1);
            }
            //else if this client was killed by the bot
            else if attacker == (*bs).client {
                (*bs).enemydeathtype = mod_;
                (*bs).lastkilledplayer = target;
                (*bs).killedenemy_time = FloatTime();
                //
                (*bs).num_kills = (*bs).num_kills.wrapping_add(1);
            } else if attacker == (*bs).enemy && target == attacker {
                (*bs).enemysuicide = qtrue;
            }
            //
            #[cfg(missionpack)]
            if gametype == GT_1FCTF {
                //
                BotEntityInfo(target, &mut entinfo);
                if entinfo.powerups & (1 << PW_NEUTRALFLAG) != 0 {
                    if BotSameTeam(bs, target) == 0 {
                        (*bs).neutralflagstatus = 3; //enemy dropped the flag
                        (*bs).flagstatuschanged = qtrue;
                    }
                }
            }
        }
        EV_GLOBAL_SOUND => {
            if (*state).eventParm < 0 || (*state).eventParm > MAX_SOUNDS {
                BotAI_Print(PRT_ERROR, c!("EV_GLOBAL_SOUND: eventParm (%d) out of range\n") as *mut c_char, (*state).eventParm);
                return;
            }
            trap_GetConfigstring(CS_SOUNDS + (*state).eventParm, buf.as_mut_ptr(), size_of_val(&buf) as c_int);
            /*
            if (!strcmp(buf, "sound/teamplay/flagret_red.wav")) {
                //red flag is returned
                bs->redflagstatus = 0;
                bs->flagstatuschanged = qtrue;
            }
            else if (!strcmp(buf, "sound/teamplay/flagret_blu.wav")) {
                //blue flag is returned
                bs->blueflagstatus = 0;
                bs->flagstatuschanged = qtrue;
            }
            else*/
            #[cfg(missionpack)]
            if strcmp(buf.as_ptr(), c!("sound/items/kamikazerespawn.wav")) == 0 {
                //the kamikaze respawned so dont avoid it
                BotDontAvoid(bs, c!("Kamikaze") as *mut c_char);
                return;
            }
            if strcmp(buf.as_ptr(), c!("sound/items/poweruprespawn.wav")) == 0 {
                //powerup respawned... go get it
                BotGoForPowerups(bs);
            }
        }
        EV_GLOBAL_TEAM_SOUND => {
            if gametype == GT_CTF {
                match (*state).eventParm {
                    GTS_RED_CAPTURE => {
                        (*bs).blueflagstatus = 0;
                        (*bs).redflagstatus = 0;
                        (*bs).flagstatuschanged = qtrue;
                        //see BotMatch_CTF
                    }
                    GTS_BLUE_CAPTURE => {
                        (*bs).blueflagstatus = 0;
                        (*bs).redflagstatus = 0;
                        (*bs).flagstatuschanged = qtrue;
                        //see BotMatch_CTF
                    }
                    GTS_RED_RETURN => {
                        //blue flag is returned
                        (*bs).blueflagstatus = 0;
                        (*bs).flagstatuschanged = qtrue;
                    }
                    GTS_BLUE_RETURN => {
                        //red flag is returned
                        (*bs).redflagstatus = 0;
                        (*bs).flagstatuschanged = qtrue;
                    }
                    GTS_RED_TAKEN => {
                        //blue flag is taken
                        (*bs).blueflagstatus = 1;
                        (*bs).flagstatuschanged = qtrue;
                        //see BotMatch_CTF
                    }
                    GTS_BLUE_TAKEN => {
                        //red flag is taken
                        (*bs).redflagstatus = 1;
                        (*bs).flagstatuschanged = qtrue;
                        //see BotMatch_CTF
                    }
                    _ => {}
                }
            } else {
                #[cfg(missionpack)]
                if gametype == GT_1FCTF {
                    match (*state).eventParm {
                        GTS_RED_CAPTURE => {
                            (*bs).neutralflagstatus = 0;
                            (*bs).flagstatuschanged = qtrue;
                        }
                        GTS_BLUE_CAPTURE => {
                            (*bs).neutralflagstatus = 0;
                            (*bs).flagstatuschanged = qtrue;
                        }
                        GTS_RED_RETURN => {
                            //flag has returned
                            (*bs).neutralflagstatus = 0;
                            (*bs).flagstatuschanged = qtrue;
                        }
                        GTS_BLUE_RETURN => {
                            //flag has returned
                            (*bs).neutralflagstatus = 0;
                            (*bs).flagstatuschanged = qtrue;
                        }
                        GTS_RED_TAKEN => {
                            (*bs).neutralflagstatus = if BotTeam(bs) == TEAM_RED { 2 } else { 1 }; //FIXME: check Team_TakeFlagSound in g_team.c
                            (*bs).flagstatuschanged = qtrue;
                        }
                        GTS_BLUE_TAKEN => {
                            (*bs).neutralflagstatus = if BotTeam(bs) == TEAM_BLUE { 2 } else { 1 }; //FIXME: check Team_TakeFlagSound in g_team.c
                            (*bs).flagstatuschanged = qtrue;
                        }
                        _ => {}
                    }
                }
            }
        }
        EV_PLAYER_TELEPORT_IN => {
            VectorCopy((*state).origin.as_ptr(), lastteleport_origin.as_mut_ptr());
            lastteleport_time = FloatTime();
        }
        EV_GENERAL_SOUND => {
            //if this sound is played on the bot
            if (*state).number == (*bs).client {
                if (*state).eventParm < 0 || (*state).eventParm > MAX_SOUNDS {
                    BotAI_Print(PRT_ERROR, c!("EV_GENERAL_SOUND: eventParm (%d) out of range\n") as *mut c_char, (*state).eventParm);
                    return;
                }
                //check out the sound
                trap_GetConfigstring(CS_SOUNDS + (*state).eventParm, buf.as_mut_ptr(), size_of_val(&buf) as c_int);
                //if falling into a death pit
                if strcmp(buf.as_ptr(), c!("*falling1.wav")) == 0 {
                    //if the bot has a personal teleporter
                    if (*bs).inventory[INVENTORY_TELEPORTER as usize] > 0 {
                        //use the holdable item
                        trap_EA_Use((*bs).client);
                    }
                }
            }
        }
        EV_FOOTSTEP | EV_FOOTSTEP_METAL | EV_FOOTSPLASH | EV_FOOTWADE | EV_SWIM | EV_FALL_SHORT | EV_FALL_MEDIUM | EV_FALL_FAR
        | EV_STEP_4 | EV_STEP_8 | EV_STEP_12 | EV_STEP_16 | EV_JUMP_PAD | EV_JUMP | EV_TAUNT | EV_WATER_TOUCH | EV_WATER_LEAVE
        | EV_WATER_UNDER | EV_WATER_CLEAR | EV_ITEM_PICKUP | EV_GLOBAL_ITEM_PICKUP | EV_NOAMMO | EV_CHANGE_WEAPON | EV_FIRE_WEAPON => {
            //FIXME: either add to sound queue or mark player as someone making noise
        }
        EV_USE_ITEM0 | EV_USE_ITEM1 | EV_USE_ITEM2 | EV_USE_ITEM3 | EV_USE_ITEM4 | EV_USE_ITEM5 | EV_USE_ITEM6 | EV_USE_ITEM7
        | EV_USE_ITEM8 | EV_USE_ITEM9 | EV_USE_ITEM10 | EV_USE_ITEM11 | EV_USE_ITEM12 | EV_USE_ITEM13 | EV_USE_ITEM14 => {}
        _ => {}
    }
}

/*
==================
BotCheckSnapshot
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotCheckSnapshot(bs: *mut bot_state_t) {
    let mut ent: c_int;
    let mut state: entityState_t = core::mem::zeroed();

    //remove all avoid spots
    trap_BotAddAvoidSpot((*bs).ms, addr_of_mut!(vec3_origin) as *mut vec_t, 0.0, AVOID_CLEAR);
    //reset kamikaze body
    (*bs).kamikazebody = 0;
    //reset number of proxmines
    (*bs).numproxmines = 0;
    //
    ent = 0;
    loop {
        ent = BotAI_GetSnapshotEntity((*bs).client, ent, &mut state);
        if ent == -1 {
            break;
        }
        //check the entity state for events
        BotCheckEvents(bs, &mut state);
        //check for grenades the bot should avoid
        BotCheckForGrenades(bs, &mut state);
        //
        #[cfg(missionpack)]
        {
            //check for proximity mines which the bot should deactivate
            BotCheckForProxMines(bs, &mut state);
            //check for dead bodies with the kamikaze effect which should be gibbed
            BotCheckForKamikazeBody(bs, &mut state);
        }
    }
    //check the player state for events
    BotAI_GetEntityState((*bs).client, &mut state);
    //copy the player state events to the entity state
    state.event = (*bs).cur_ps.externalEvent;
    state.eventParm = (*bs).cur_ps.externalEventParm;
    //
    BotCheckEvents(bs, &mut state);
}

/*
==================
BotCheckAir
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotCheckAir(bs: *mut bot_state_t) {
    if (*bs).inventory[INVENTORY_ENVIRONMENTSUIT as usize] <= 0 {
        if trap_AAS_PointContents((*bs).eye.as_mut_ptr()) & (CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA) != 0 {
            return;
        }
    }
    (*bs).lastair_time = FloatTime();
}

/*
==================
BotAlternateRoute
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotAlternateRoute(bs: *mut bot_state_t, goal: *mut bot_goal_t) -> *mut bot_goal_t {
    let t: c_int;

    // if the bot has an alternative route goal
    if (*bs).altroutegoal.areanum != 0 {
        //
        if (*bs).reachedaltroutegoal_time != 0.0 {
            return goal;
        }
        // travel time towards alternative route goal
        t = trap_AAS_AreaTravelTimeToGoalArea((*bs).areanum, (*bs).origin.as_mut_ptr(), (*bs).altroutegoal.areanum, (*bs).tfl);
        if t != 0 && t < 20 {
            //BotAI_Print(PRT_MESSAGE, "reached alternate route goal\n");
            (*bs).reachedaltroutegoal_time = FloatTime();
        }
        *goal = (*bs).altroutegoal;
        return addr_of_mut!((*bs).altroutegoal);
    }
    goal
}

/*
==================
BotGetAlternateRouteGoal
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotGetAlternateRouteGoal(bs: *mut bot_state_t, base: c_int) -> c_int {
    let altroutegoals: *mut aas_altroutegoal_t;
    let goal: *mut bot_goal_t;
    let numaltroutegoals: c_int;
    let mut rnd: c_int;

    if base == TEAM_RED {
        altroutegoals = addr_of_mut!(red_altroutegoals) as *mut aas_altroutegoal_t;
        numaltroutegoals = red_numaltroutegoals;
    } else {
        altroutegoals = addr_of_mut!(blue_altroutegoals) as *mut aas_altroutegoal_t;
        numaltroutegoals = blue_numaltroutegoals;
    }
    if numaltroutegoals == 0 {
        return qfalse;
    }
    rnd = c_ftoi(random() * numaltroutegoals as f32);
    if rnd >= numaltroutegoals {
        rnd = numaltroutegoals - 1;
    }
    goal = addr_of_mut!((*bs).altroutegoal);
    (*goal).areanum = (*altroutegoals.offset(rnd as isize)).areanum;
    VectorCopy((*altroutegoals.offset(rnd as isize)).origin.as_ptr(), (*goal).origin.as_mut_ptr());
    VectorSet((*goal).mins.as_mut_ptr(), -8.0, -8.0, -8.0);
    VectorSet((*goal).maxs.as_mut_ptr(), 8.0, 8.0, 8.0);
    (*goal).entitynum = 0;
    (*goal).iteminfo = 0;
    (*goal).number = 0;
    (*goal).flags = 0;
    //
    (*bs).reachedaltroutegoal_time = 0.0;
    qtrue
}

/// The alternative route goals from start to the red and the blue goal
#[cfg(missionpack)]
unsafe fn setup_altroutegoals(start: *mut bot_goal_t, red: *mut bot_goal_t, blue: *mut bot_goal_t) {
    red_numaltroutegoals = trap_AAS_AlternativeRouteGoals(
        (*start).origin.as_mut_ptr(),
        (*start).areanum,
        (*red).origin.as_mut_ptr(),
        (*red).areanum,
        TFL_DEFAULT,
        addr_of_mut!(red_altroutegoals) as *mut c_void,
        MAX_ALTROUTEGOALS as c_int,
        ALTROUTEGOAL_CLUSTERPORTALS | ALTROUTEGOAL_VIEWPORTALS,
    );
    blue_numaltroutegoals = trap_AAS_AlternativeRouteGoals(
        (*start).origin.as_mut_ptr(),
        (*start).areanum,
        (*blue).origin.as_mut_ptr(),
        (*blue).areanum,
        TFL_DEFAULT,
        addr_of_mut!(blue_altroutegoals) as *mut c_void,
        MAX_ALTROUTEGOALS as c_int,
        ALTROUTEGOAL_CLUSTERPORTALS | ALTROUTEGOAL_VIEWPORTALS,
    );
}

/*
==================
BotSetupAlternateRouteGoals
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotSetupAlternativeRouteGoals() {
    if altroutegoals_setup != 0 {
        return;
    }
    #[cfg(missionpack)]
    {
        if gametype == GT_CTF {
            if trap_BotGetLevelItemGoal(-1, c!("Neutral Flag") as *mut c_char, addr_of_mut!(ctf_neutralflag) as *mut c_void) < 0 {
                BotAI_Print(PRT_WARNING, c!("no alt routes without Neutral Flag\n") as *mut c_char);
            }
            if ctf_neutralflag.areanum != 0 {
                //
                setup_altroutegoals(addr_of_mut!(ctf_neutralflag), addr_of_mut!(ctf_redflag), addr_of_mut!(ctf_blueflag));
            }
        } else if gametype == GT_1FCTF {
            //
            setup_altroutegoals(addr_of_mut!(ctf_neutralflag), addr_of_mut!(ctf_redflag), addr_of_mut!(ctf_blueflag));
        } else if gametype == GT_OBELISK {
            if trap_BotGetLevelItemGoal(-1, c!("Neutral Obelisk") as *mut c_char, addr_of_mut!(neutralobelisk) as *mut c_void) < 0 {
                BotAI_Print(PRT_WARNING, c!("Harvester without neutral obelisk\n") as *mut c_char);
            }
            //
            setup_altroutegoals(addr_of_mut!(neutralobelisk), addr_of_mut!(redobelisk), addr_of_mut!(blueobelisk));
        } else if gametype == GT_HARVESTER {
            //
            setup_altroutegoals(addr_of_mut!(neutralobelisk), addr_of_mut!(redobelisk), addr_of_mut!(blueobelisk));
        }
    }
    altroutegoals_setup = qtrue;
}

/*
==================
BotDeathmatchAI
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotDeathmatchAI(bs: *mut bot_state_t, _thinktime: f32) {
    let mut gender: [c_char; 144] = [0; 144];
    let mut name: [c_char; 144] = [0; 144];
    let mut buf: [c_char; 144] = [0; 144];
    let mut userinfo: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];
    let mut i: c_int;

    //if the bot has just been setup
    if (*bs).setupcount > 0 {
        (*bs).setupcount -= 1;
        if (*bs).setupcount > 0 {
            return;
        }
        //get the gender characteristic
        trap_Characteristic_String((*bs).character, CHARACTERISTIC_GENDER, gender.as_mut_ptr(), size_of_val(&gender) as c_int);
        //set the bot gender
        trap_GetUserinfo((*bs).client, userinfo.as_mut_ptr(), size_of_val(&userinfo) as c_int);
        Info_SetValueForKey(userinfo.as_mut_ptr(), c!("sex"), gender.as_ptr());
        trap_SetUserinfo((*bs).client, userinfo.as_ptr());
        //set the team
        if (*bs).map_restart == 0 && g_gametype.integer != GT_TOURNAMENT {
            Com_sprintf(buf.as_mut_ptr(), size_of_val(&buf) as c_int, c!("team %s"), (*bs).settings.team.as_ptr());
            trap_EA_Command((*bs).client, buf.as_mut_ptr());
        }
        //set the chat gender
        if gender[0] == b'm' as c_char {
            trap_BotSetChatGender((*bs).cs, CHAT_GENDERMALE);
        } else if gender[0] == b'f' as c_char {
            trap_BotSetChatGender((*bs).cs, CHAT_GENDERFEMALE);
        } else {
            trap_BotSetChatGender((*bs).cs, CHAT_GENDERLESS);
        }
        //set the chat name
        ClientName((*bs).client, name.as_mut_ptr(), size_of_val(&name) as c_int);
        trap_BotSetChatName((*bs).cs, name.as_mut_ptr(), (*bs).client);
        //
        (*bs).lastframe_health = (*bs).inventory[INVENTORY_HEALTH as usize];
        (*bs).lasthitcount = (*bs).cur_ps.persistant[PERS_HITS as usize];
        //
        (*bs).setupcount = 0;
        //
        BotSetupAlternativeRouteGoals();
    }
    //no ideal view set
    (*bs).flags &= !BFL_IDEALVIEWSET;
    //
    if BotIntermission(bs) == 0 {
        //set the teleport time
        BotSetTeleportTime(bs);
        //update some inventory values
        BotUpdateInventory(bs);
        //check out the snapshot
        BotCheckSnapshot(bs);
        //check for air
        BotCheckAir(bs);
    }
    //check the console messages
    BotCheckConsoleMessages(bs);
    //if not in the intermission and not in observer mode
    if BotIntermission(bs) == 0 && BotIsObserver(bs) == 0 {
        //do team AI
        BotTeamAI(bs);
    }
    //if the bot has no ai node
    if (*bs).ainode.is_none() {
        AIEnter_Seek_LTG(bs, c!("BotDeathmatchAI: no ai node") as *mut c_char);
    }
    //if the bot entered the game less than 8 seconds ago
    if (*bs).entergamechat == 0 && (*bs).entergame_time > FloatTime() - 8.0 {
        if BotChat_EnterGame(bs) != 0 {
            (*bs).stand_time = FloatTime() + BotChatTime(bs);
            AIEnter_Stand(bs, c!("BotDeathmatchAI: chat enter game") as *mut c_char);
        }
        (*bs).entergamechat = qtrue;
    }
    //reset the node switches from the previous frame
    BotResetNodeSwitches();
    //execute AI nodes
    i = 0;
    while i < MAX_NODESWITCHES {
        // found in the C: a NULL ainode would be called; that is a G_Error here
        let node = match (*bs).ainode {
            Some(f) => f,
            None => {
                G_Error(c!("BotDeathmatchAI: no ai node"));
                return;
            }
        };
        if node(bs) != 0 {
            break;
        }
        i += 1;
    }
    //if the bot removed itself :)
    if (*bs).inuse == 0 {
        return;
    }
    //if the bot executed too many AI nodes
    if i >= MAX_NODESWITCHES {
        trap_BotDumpGoalStack((*bs).gs);
        trap_BotDumpAvoidGoals((*bs).gs);
        BotDumpNodeSwitches(bs);
        ClientName((*bs).client, name.as_mut_ptr(), size_of_val(&name) as c_int);
        BotAI_Print(
            PRT_ERROR,
            c!("%s at %1.1f switched more than %d AI nodes\n") as *mut c_char,
            name.as_ptr(),
            FloatTime() as f64,
            MAX_NODESWITCHES,
        );
    }
    //
    (*bs).lastframe_health = (*bs).inventory[INVENTORY_HEALTH as usize];
    (*bs).lasthitcount = (*bs).cur_ps.persistant[PERS_HITS as usize];
}

/*
==================
BotSetEntityNumForGoalWithModel
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotSetEntityNumForGoalWithModel(goal: *mut bot_goal_t, eType: c_int, modelname: *mut c_char) {
    let mut ent: *mut gentity_t;
    let mut i: c_int;
    let modelindex: c_int;
    let mut dir: vec3_t = [0.0; 3];

    modelindex = G_ModelIndex(modelname);
    ent = addr_of_mut!(g_entities[0]);
    i = 0;
    while i < level.num_entities {
        if (*ent).inuse != 0 && (eType == 0 || (*ent).s.eType == eType) && (*ent).s.modelindex == modelindex {
            VectorSubtract((*goal).origin.as_ptr(), (*ent).s.origin.as_ptr(), dir.as_mut_ptr());
            if VectorLengthSquared(dir.as_ptr()) < (10 * 10) as f32 {
                (*goal).entitynum = i;
                return;
            }
        }
        i += 1;
        ent = ent.add(1);
    }
}

/*
==================
BotSetEntityNumForGoal
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotSetEntityNumForGoal(goal: *mut bot_goal_t, classname: *mut c_char) {
    let mut ent: *mut gentity_t;
    let mut i: c_int;
    let mut dir: vec3_t = [0.0; 3];

    ent = addr_of_mut!(g_entities[0]);
    i = 0;
    while i < level.num_entities {
        // (the C skips the entities whose classname matches)
        if (*ent).inuse != 0 && Q_stricmp((*ent).classname, classname) != 0 {
            VectorSubtract((*goal).origin.as_ptr(), (*ent).s.origin.as_ptr(), dir.as_mut_ptr());
            if VectorLengthSquared(dir.as_ptr()) < (10 * 10) as f32 {
                (*goal).entitynum = i;
                return;
            }
        }
        i += 1;
        ent = ent.add(1);
    }
}

/*
==================
BotGoalForBSPEntity
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotGoalForBSPEntity(classname: *mut c_char, goal: *mut bot_goal_t) -> c_int {
    let mut value: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];
    let mut origin: vec3_t = [0.0; 3];
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut ent: c_int;
    let numareas: c_int;
    let mut areas: [c_int; 10] = [0; 10];

    memset(goal as *mut c_void, 0, size_of::<bot_goal_t>());
    ent = trap_AAS_NextBSPEntity(0);
    while ent != 0 {
        if trap_AAS_ValueForBSPEpairKey(ent, c!("classname") as *mut c_char, value.as_mut_ptr(), size_of_val(&value) as c_int) == 0 {
            ent = trap_AAS_NextBSPEntity(ent);
            continue;
        }
        if strcmp(value.as_ptr(), classname) == 0 {
            if trap_AAS_VectorForBSPEpairKey(ent, c!("origin") as *mut c_char, origin.as_mut_ptr()) == 0 {
                return qfalse;
            }
            VectorCopy(origin.as_ptr(), (*goal).origin.as_mut_ptr());
            VectorCopy(origin.as_ptr(), start.as_mut_ptr());
            start[2] -= 32.0;
            VectorCopy(origin.as_ptr(), end.as_mut_ptr());
            end[2] += 32.0;
            numareas = trap_AAS_TraceAreas(start.as_mut_ptr(), end.as_mut_ptr(), areas.as_mut_ptr(), null_mut(), 10);
            if numareas == 0 {
                return qfalse;
            }
            (*goal).areanum = areas[0];
            return qtrue;
        }
        ent = trap_AAS_NextBSPEntity(ent);
    }
    qfalse
}

/*
==================
BotSetupDeathmatchAI
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotSetupDeathmatchAI() {
    let mut ent: c_int;
    let mut modelnum: c_int;
    let mut model: [c_char; 128] = [0; 128];

    gametype = trap_Cvar_VariableIntegerValue(c!("g_gametype"));
    maxclients = trap_Cvar_VariableIntegerValue(c!("sv_maxclients"));

    trap_Cvar_Register(addr_of_mut!(bot_rocketjump), c!("bot_rocketjump"), c!("1"), 0);
    trap_Cvar_Register(addr_of_mut!(bot_grapple), c!("bot_grapple"), c!("0"), 0);
    trap_Cvar_Register(addr_of_mut!(bot_fastchat), c!("bot_fastchat"), c!("0"), 0);
    trap_Cvar_Register(addr_of_mut!(bot_nochat), c!("bot_nochat"), c!("0"), 0);
    trap_Cvar_Register(addr_of_mut!(bot_testrchat), c!("bot_testrchat"), c!("0"), 0);
    trap_Cvar_Register(addr_of_mut!(bot_challenge), c!("bot_challenge"), c!("0"), 0);
    trap_Cvar_Register(addr_of_mut!(bot_predictobstacles), c!("bot_predictobstacles"), c!("1"), 0);
    trap_Cvar_Register(addr_of_mut!(g_spSkill), c!("g_spSkill"), c!("2"), 0);
    //
    if gametype == GT_CTF {
        if trap_BotGetLevelItemGoal(-1, c!("Red Flag") as *mut c_char, addr_of_mut!(ctf_redflag) as *mut c_void) < 0 {
            BotAI_Print(PRT_WARNING, c!("CTF without Red Flag\n") as *mut c_char);
        }
        if trap_BotGetLevelItemGoal(-1, c!("Blue Flag") as *mut c_char, addr_of_mut!(ctf_blueflag) as *mut c_void) < 0 {
            BotAI_Print(PRT_WARNING, c!("CTF without Blue Flag\n") as *mut c_char);
        }
    } else {
        #[cfg(missionpack)]
        if gametype == GT_1FCTF {
            if trap_BotGetLevelItemGoal(-1, c!("Neutral Flag") as *mut c_char, addr_of_mut!(ctf_neutralflag) as *mut c_void) < 0 {
                BotAI_Print(PRT_WARNING, c!("One Flag CTF without Neutral Flag\n") as *mut c_char);
            }
            if trap_BotGetLevelItemGoal(-1, c!("Red Flag") as *mut c_char, addr_of_mut!(ctf_redflag) as *mut c_void) < 0 {
                BotAI_Print(PRT_WARNING, c!("CTF without Red Flag\n") as *mut c_char);
            }
            if trap_BotGetLevelItemGoal(-1, c!("Blue Flag") as *mut c_char, addr_of_mut!(ctf_blueflag) as *mut c_void) < 0 {
                BotAI_Print(PRT_WARNING, c!("CTF without Blue Flag\n") as *mut c_char);
            }
        } else if gametype == GT_OBELISK {
            if trap_BotGetLevelItemGoal(-1, c!("Red Obelisk") as *mut c_char, addr_of_mut!(redobelisk) as *mut c_void) < 0 {
                BotAI_Print(PRT_WARNING, c!("Obelisk without red obelisk\n") as *mut c_char);
            }
            BotSetEntityNumForGoal(addr_of_mut!(redobelisk), c!("team_redobelisk") as *mut c_char);
            if trap_BotGetLevelItemGoal(-1, c!("Blue Obelisk") as *mut c_char, addr_of_mut!(blueobelisk) as *mut c_void) < 0 {
                BotAI_Print(PRT_WARNING, c!("Obelisk without blue obelisk\n") as *mut c_char);
            }
            BotSetEntityNumForGoal(addr_of_mut!(blueobelisk), c!("team_blueobelisk") as *mut c_char);
        } else if gametype == GT_HARVESTER {
            if trap_BotGetLevelItemGoal(-1, c!("Red Obelisk") as *mut c_char, addr_of_mut!(redobelisk) as *mut c_void) < 0 {
                BotAI_Print(PRT_WARNING, c!("Harvester without red obelisk\n") as *mut c_char);
            }
            BotSetEntityNumForGoal(addr_of_mut!(redobelisk), c!("team_redobelisk") as *mut c_char);
            if trap_BotGetLevelItemGoal(-1, c!("Blue Obelisk") as *mut c_char, addr_of_mut!(blueobelisk) as *mut c_void) < 0 {
                BotAI_Print(PRT_WARNING, c!("Harvester without blue obelisk\n") as *mut c_char);
            }
            BotSetEntityNumForGoal(addr_of_mut!(blueobelisk), c!("team_blueobelisk") as *mut c_char);
            if trap_BotGetLevelItemGoal(-1, c!("Neutral Obelisk") as *mut c_char, addr_of_mut!(neutralobelisk) as *mut c_void) < 0 {
                BotAI_Print(PRT_WARNING, c!("Harvester without neutral obelisk\n") as *mut c_char);
            }
            BotSetEntityNumForGoal(addr_of_mut!(neutralobelisk), c!("team_neutralobelisk") as *mut c_char);
        }
    }

    max_bspmodelindex = 0;
    ent = trap_AAS_NextBSPEntity(0);
    while ent != 0 {
        if trap_AAS_ValueForBSPEpairKey(ent, c!("model") as *mut c_char, model.as_mut_ptr(), size_of_val(&model) as c_int) == 0 {
            ent = trap_AAS_NextBSPEntity(ent);
            continue;
        }
        if model[0] == b'*' as c_char {
            modelnum = atoi(model.as_ptr().add(1));
            if modelnum > max_bspmodelindex {
                max_bspmodelindex = modelnum;
            }
        }
        ent = trap_AAS_NextBSPEntity(ent);
    }
    //initialize the waypoint heap
    BotInitWaypoints();
}

/*
==================
BotShutdownDeathmatchAI
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotShutdownDeathmatchAI() {
    altroutegoals_setup = qfalse;
}
