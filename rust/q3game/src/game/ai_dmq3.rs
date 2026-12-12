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
//! - EntityIsDead: when BotAI_GetClientState fails (the entity is not in
//!   use or has no client) the C reads its uninitialised playerState_t;
//!   here it is zeroed (pm_type PM_NORMAL, so "not dead").
//! - EasyClientName: `strcpy(name, ClientName(client, name))`
//!   copies the buffer onto itself (overlapping strcpy); the copy is
//!   skipped when ClientName returns the buffer.
//! - BotAttackMove and BotAimAtEnemy: the chase / prediction goal handed to
//!   trap_BotMoveToGoal and trap_BotPredictVisiblePosition has its
//!   iteminfo, number and flags uninitialised; zeroed here.
//! - BotAttackMove's moveresult is uninitialised in the C on the
//!   attack-chase path (before its memset), where trap_BotMoveToGoal sets
//!   it only in part and it is returned; zeroed here.
//! - BotWantsToCamp: trap_BotGetNextCampSpotGoal sets only the area,
//!   origin, entity number and bounds of the camp spot goal, so its
//!   number, flags and iteminfo are uninitialised in the C, and BotGoCamp
//!   copies them into bs->teamgoal (handed to trap_BotMoveToGoal); zeroed
//!   here.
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
use q3core::cstr_raw::cstr;

impl Game {
    /// `g.bs(bs)` for reading: the borrow is shared, so several fields of
    /// one bot (and other parts of the game) can be read at once
    #[inline(always)]
    #[track_caller]
    pub fn bsr(&self, bs: usize) -> &bot_state_t {
        self.ai.botstates[bs].as_deref().expect("no bot state")
    }
}

/// `BotEntityVisible(bs->entitynum, bs->eye, bs->viewangles, fov, ent)`
fn bot_entity_visible(bs: usize, fov: f32, ent: c_int, g: &mut Game) -> f32 {
    let b = g.bsr(bs);
    let (entitynum, eye, viewangles) = (b.entitynum, b.eye, b.viewangles);
    BotEntityVisible(entitynum, &eye, &viewangles, fov, ent, g)
}

/// `bs->ainode == node`
#[inline(always)]
fn ainode_is(bs: usize, node: fn(usize, &mut Game) -> c_int, g: &mut Game) -> bool {
    match g.bsr(bs).ainode {
        Some(f) => f as usize == node as usize,
        None => false,
    }
}

// for the voice chats (ui/menudef.h)
const VOICECHAT_NO: &CStr = c"no"; // no, negative, etc.
const VOICECHAT_ONFOLLOW: &CStr = c"onfollow"; // I'm following
const VOICECHAT_IHAVEFLAG: &CStr = c"ihaveflag"; // I have the flag
#[cfg(missionpack)]
const VOICECHAT_WANTONDEFENSE: &CStr = c"wantondefense"; // I want to be on defense
#[cfg(missionpack)]
const VOICECHAT_WANTONOFFENSE: &CStr = c"wantonoffense"; // I want to be on offense

// from aasfile.h
const AREACONTENTS_MOVER: c_int = 1024;
const AREACONTENTS_MODELNUMSHIFT: c_int = 24;
const AREACONTENTS_MAXMODELNUM: c_int = 0xFF;
const AREACONTENTS_MODELNUM: c_int = AREACONTENTS_MAXMODELNUM << AREACONTENTS_MODELNUMSHIFT;

const IDEAL_ATTACKDIST: c_int = 140;

pub(crate) const MAX_WAYPOINTS: usize = 128;
//

//NOTE: not using a cvars which can be updated because the game should be reloaded anyway
//game type
//maximum number of clients

//last teleport event origin
//last teleport event time
//maximum BSP model index

//CTF flag goals

pub(crate) const MAX_ALTROUTEGOALS: usize = 32;

/*
==================
BotSetUserInfo
==================
*/
pub fn BotSetUserInfo(bs: usize, key: &CStr, value: &CStr, g: &mut Game) {
    let mut userinfo: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];

    trap_GetUserinfo(g.bsr(bs).client, &mut userinfo);
    Info_SetValueForKey(&mut userinfo, key, value);
    trap_SetUserinfo(g.bsr(bs).client, &cstr(&userinfo));
    ClientUserinfoChanged(g.bsr(bs).client, g);
}

/*
==================
BotCTFCarryingFlag
==================
*/
pub fn BotCTFCarryingFlag(bs: usize, g: &mut Game) -> c_int {
    if g.ai.gametype != GT_CTF {
        return CTF_FLAG_NONE;
    }

    if g.bsr(bs).inventory[INVENTORY_REDFLAG as usize] > 0 {
        return CTF_FLAG_RED;
    } else if g.bsr(bs).inventory[INVENTORY_BLUEFLAG as usize] > 0 {
        return CTF_FLAG_BLUE;
    }
    CTF_FLAG_NONE
}

/*
==================
BotTeam
==================
*/
pub fn BotTeam(bs: usize, g: &mut Game) -> c_int {
    let mut info: [c_char; 1024] = [0; 1024];

    if g.bsr(bs).client < 0 || g.bsr(bs).client >= MAX_CLIENTS {
        //BotAI_Print(PRT_ERROR, "BotCTFTeam: client out of range\n");
        return qfalse as c_int;
    }
    trap_GetConfigstring(CS_PLAYERS + g.bsr(bs).client, &mut info);
    //
    if atoi(&Info_ValueForKey(&cstr(&info), c"t")) == TEAM_RED {
        return TEAM_RED;
    } else if atoi(&Info_ValueForKey(&cstr(&info), c"t")) == TEAM_BLUE {
        return TEAM_BLUE;
    }
    TEAM_FREE
}

/*
==================
BotOppositeTeam
==================
*/
pub fn BotOppositeTeam(bs: usize, g: &mut Game) -> c_int {
    match BotTeam(bs, g) {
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
pub fn BotEnemyFlag(bs: usize, g: &mut Game) -> bot_goal_t {
    if BotTeam(bs, g) == TEAM_RED {
        g.ai.ctf_blueflag
    } else {
        g.ai.ctf_redflag
    }
}

/*
==================
BotTeamFlag
==================
*/
pub fn BotTeamFlag(bs: usize, g: &mut Game) -> bot_goal_t {
    if BotTeam(bs, g) == TEAM_RED {
        g.ai.ctf_redflag
    } else {
        g.ai.ctf_blueflag
    }
}

/*
==================
EntityIsDead
==================
*/
pub fn EntityIsDead(entinfo: &aas_entityinfo_t, g: &Game) -> qboolean {
    // found in the C: ps is left uninitialised when the client is not in
    // use; here it reads as zeros (PM_NORMAL)
    let mut ps: playerState_t = q3zero::zeroed();

    if entinfo.number >= 0 && entinfo.number < MAX_CLIENTS {
        //retrieve the current client state
        BotAI_GetClientState(entinfo.number, &mut ps, g);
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
pub fn EntityCarriesFlag(entinfo: &aas_entityinfo_t) -> qboolean {
    if entinfo.powerups & (1 << PW_REDFLAG) != 0 {
        return qtrue;
    }
    if entinfo.powerups & (1 << PW_BLUEFLAG) != 0 {
        return qtrue;
    }
    #[cfg(missionpack)]
    if entinfo.powerups & (1 << PW_NEUTRALFLAG) != 0 {
        return qtrue;
    }
    qfalse
}

/*
==================
EntityIsInvisible
==================
*/
pub fn EntityIsInvisible(entinfo: &aas_entityinfo_t) -> qboolean {
    // the flag is always visible
    if EntityCarriesFlag(entinfo) != 0 {
        return qfalse;
    }
    if entinfo.powerups & (1 << PW_INVIS) != 0 {
        return qtrue;
    }
    qfalse
}

/*
==================
EntityIsShooting
==================
*/
pub fn EntityIsShooting(entinfo: &aas_entityinfo_t) -> qboolean {
    if entinfo.flags & EF_FIRING != 0 {
        return qtrue;
    }
    qfalse
}

/*
==================
EntityIsChatting
==================
*/
pub fn EntityIsChatting(entinfo: &aas_entityinfo_t) -> qboolean {
    if entinfo.flags & EF_TALK != 0 {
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
pub fn EntityCarriesCubes(entinfo: &aas_entityinfo_t, g: &Game) -> qboolean {
    let mut state: entityState_t = q3zero::zeroed();

    if g.ai.gametype != GT_HARVESTER {
        return qfalse;
    }
    //FIXME: get this info from the aas_entityinfo_t ?
    BotAI_GetEntityState(entinfo.number, &mut state, g);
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
pub fn Bot1FCTFCarryingFlag(bs: usize, g: &mut Game) -> c_int {
    if g.ai.gametype != GT_1FCTF {
        return qfalse as c_int;
    }

    if g.bsr(bs).inventory[INVENTORY_NEUTRALFLAG as usize] > 0 {
        return qtrue as c_int;
    }
    qfalse as c_int
}

/*
==================
BotHarvesterCarryingCubes
==================
*/
#[cfg(missionpack)]
pub fn BotHarvesterCarryingCubes(bs: usize, g: &mut Game) -> c_int {
    if g.ai.gametype != GT_HARVESTER {
        return qfalse as c_int;
    }

    if g.bsr(bs).inventory[INVENTORY_REDCUBE as usize] > 0 {
        return qtrue as c_int;
    }
    if g.bsr(bs).inventory[INVENTORY_BLUECUBE as usize] > 0 {
        return qtrue as c_int;
    }
    qfalse as c_int
}

/*
==================
BotRememberLastOrderedTask
==================
*/
pub fn BotRememberLastOrderedTask(bs: usize, g: &mut Game) {
    if g.bsr(bs).ordered == 0 {
        return;
    }
    g.bs(bs).lastgoal_decisionmaker = g.bsr(bs).decisionmaker;
    g.bs(bs).lastgoal_ltgtype = g.bsr(bs).ltgtype;
    g.bs(bs).lastgoal_teamgoal = g.bsr(bs).teamgoal;
    g.bs(bs).lastgoal_teammate = g.bsr(bs).teammate;
}

/*
==================
BotSetTeamStatus
==================
*/
pub fn BotSetTeamStatus(bs: usize, g: &mut Game) {
    #[cfg(missionpack)]
    {
        let mut teamtask: c_int;
        let mut entinfo: aas_entityinfo_t = q3zero::zeroed();

        teamtask = TEAMTASK_PATROL;

        match g.bsr(bs).ltgtype {
            LTG_TEAMHELP => {}
            LTG_TEAMACCOMPANY => {
                BotEntityInfo(g.bsr(bs).teammate, &mut entinfo);
                if ((g.ai.gametype == GT_CTF || g.ai.gametype == GT_1FCTF) && EntityCarriesFlag(&entinfo) != 0)
                    || (g.ai.gametype == GT_HARVESTER && EntityCarriesCubes(&mut entinfo, g) != 0)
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
        BotSetUserInfo(bs, c"teamtask", &va!(c"%d", teamtask), g);
    }
}

/*
==================
BotSetLastOrderedTask
==================
*/
pub fn BotSetLastOrderedTask(bs: usize, g: &mut Game) -> c_int {
    if g.ai.gametype == GT_CTF {
        // don't go back to returning the flag if it's at the base
        if g.bsr(bs).lastgoal_ltgtype == LTG_RETURNFLAG {
            if BotTeam(bs, g) == TEAM_RED {
                if g.bsr(bs).redflagstatus == 0 {
                    g.bs(bs).lastgoal_ltgtype = 0;
                }
            } else if g.bsr(bs).blueflagstatus == 0 {
                g.bs(bs).lastgoal_ltgtype = 0;
            }
        }
    }

    if g.bsr(bs).lastgoal_ltgtype != 0 {
        g.bs(bs).decisionmaker = g.bsr(bs).lastgoal_decisionmaker;
        g.bs(bs).ordered = qtrue as c_int;
        g.bs(bs).ltgtype = g.bsr(bs).lastgoal_ltgtype;
        g.bs(bs).teamgoal = g.bsr(bs).lastgoal_teamgoal;
        g.bs(bs).teammate = g.bsr(bs).lastgoal_teammate;
        g.bs(bs).teamgoal_time = FloatTime(g) + 300.0;
        BotSetTeamStatus(bs, g);
        //
        if g.ai.gametype == GT_CTF {
            if g.bsr(bs).ltgtype == LTG_GETFLAG {
                let tb: bot_goal_t;
                let eb: bot_goal_t;
                let tt: c_int;
                let et: c_int;

                tb = BotTeamFlag(bs, g);
                eb = BotEnemyFlag(bs, g);
                tt = trap_AAS_AreaTravelTimeToGoalArea(g.bsr(bs).areanum, &g.bsr(bs).origin, tb.areanum, TFL_DEFAULT);
                et = trap_AAS_AreaTravelTimeToGoalArea(g.bsr(bs).areanum, &g.bsr(bs).origin, eb.areanum, TFL_DEFAULT);
                // if the travel time towards the enemy base is larger than towards our base
                if et > tt {
                    //get an alternative route goal towards the enemy base
                    BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs, g), g);
                }
            }
        }
        return qtrue as c_int;
    }
    qfalse as c_int
}

/*
==================
BotRefuseOrder
==================
*/
pub fn BotRefuseOrder(bs: usize, g: &mut Game) {
    if g.bsr(bs).ordered == 0 {
        return;
    }
    // if the bot was ordered to do something
    if g.bsr(bs).order_time != 0.0 && g.bsr(bs).order_time > FloatTime(g) - 10.0 {
        trap_EA_Action(g.bsr(bs).client, ACTION_NEGATIVE);
        BotVoiceChat(bs, g.bsr(bs).decisionmaker, VOICECHAT_NO, g);
        g.bs(bs).order_time = 0.0;
    }
}

/// `bs->owndecision_time = FloatTime() + 5;` (an int)
#[inline(always)]
fn set_owndecision(bs: usize, g: &mut Game) {
    g.bs(bs).owndecision_time = c_ftoi(FloatTime(g) + 5.0);
}

/*
==================
BotCTFSeekGoals
==================
*/
pub fn BotCTFSeekGoals(bs: usize, g: &mut Game) {
    let rnd: f32;
    let l1: f32;
    let l2: f32;
    let flagstatus: c_int;
    let c: c_int;
    let mut dir: vec3_t = [0.0; 3];
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();

    //when carrying a flag in ctf the bot should rush to the base
    if BotCTFCarryingFlag(bs, g) != 0 {
        //if not already rushing to the base
        if g.bsr(bs).ltgtype != LTG_RUSHBASE {
            BotRefuseOrder(bs, g);
            g.bs(bs).ltgtype = LTG_RUSHBASE;
            g.bs(bs).teamgoal_time = FloatTime(g) + CTF_RUSHBASE_TIME as f32;
            g.bs(bs).rushbaseaway_time = 0.0;
            g.bs(bs).decisionmaker = g.bsr(bs).client;
            g.bs(bs).ordered = qfalse as c_int;
            //
            match BotTeam(bs, g) {
                TEAM_RED => VectorSubtract(&g.bsr(bs).origin, &g.ai.ctf_blueflag.origin, &mut dir),
                TEAM_BLUE => VectorSubtract(&g.bsr(bs).origin, &g.ai.ctf_redflag.origin, &mut dir),
                _ => VectorSet(&mut dir, 999.0, 999.0, 999.0),
            }
            // if the bot picked up the flag very close to the enemy base
            if VectorLength(&dir) < 128.0 {
                // get an alternative route goal through the enemy base
                BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs, g), g);
            } else {
                // don't use any alt route goal, just get the hell out of the base
                g.bs(bs).altroutegoal.areanum = 0;
            }
            BotSetUserInfo(bs, c"teamtask", &va!(c"%d", TEAMTASK_OFFENSE), g);
            BotVoiceChat(bs, -1, VOICECHAT_IHAVEFLAG, g);
        } else if g.bsr(bs).rushbaseaway_time > FloatTime(g) {
            let flagstatus =
                if BotTeam(bs, g) == TEAM_RED { g.bsr(bs).redflagstatus } else { g.bsr(bs).blueflagstatus };
            //if the flag is back
            if flagstatus == 0 {
                g.bs(bs).rushbaseaway_time = 0.0;
            }
        }
        return;
    }
    // if the bot decided to follow someone
    if g.bsr(bs).ltgtype == LTG_TEAMACCOMPANY && g.bsr(bs).ordered == 0 {
        // if the team mate being accompanied no longer carries the flag
        BotEntityInfo(g.bsr(bs).teammate, &mut entinfo);
        if EntityCarriesFlag(&entinfo) == 0 {
            g.bs(bs).ltgtype = 0;
        }
    }
    //
    if BotTeam(bs, g) == TEAM_RED {
        flagstatus = g.bsr(bs).redflagstatus.wrapping_mul(2).wrapping_add(g.bsr(bs).blueflagstatus);
    } else {
        flagstatus = g.bsr(bs).blueflagstatus.wrapping_mul(2).wrapping_add(g.bsr(bs).redflagstatus);
    }
    //if our team has the enemy flag and our flag is at the base
    if flagstatus == 1 {
        //
        if (g.bsr(bs).owndecision_time as f32) < FloatTime(g) {
            //if Not defending the base already
            if !(g.bsr(bs).ltgtype == LTG_DEFENDKEYAREA
                && (g.bsr(bs).teamgoal.number == g.ai.ctf_redflag.number
                    || g.bsr(bs).teamgoal.number == g.ai.ctf_blueflag.number))
            {
                //if there is a visible team mate flag carrier
                c = BotTeamFlagCarrierVisible(bs, g);
                if c >= 0 &&
                    // and not already following the team mate flag carrier
                    (g.bsr(bs).ltgtype != LTG_TEAMACCOMPANY || g.bsr(bs).teammate != c)
                {
                    //
                    BotRefuseOrder(bs, g);
                    //follow the flag carrier
                    g.bs(bs).decisionmaker = g.bsr(bs).client;
                    g.bs(bs).ordered = qfalse as c_int;
                    //the team mate
                    g.bs(bs).teammate = c;
                    //last time the team mate was visible
                    g.bs(bs).teammatevisible_time = FloatTime(g);
                    //no message
                    g.bs(bs).teammessage_time = 0.0;
                    //no arrive message
                    g.bs(bs).arrive_time = 1.0;
                    //
                    BotVoiceChat(bs, g.bsr(bs).teammate, VOICECHAT_ONFOLLOW, g);
                    //get the team goal time
                    g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_ACCOMPANY_TIME as f32;
                    g.bs(bs).ltgtype = LTG_TEAMACCOMPANY;
                    g.bs(bs).formation_dist = (3.5 * 32.0) as f32; //3.5 meter
                    BotSetTeamStatus(bs, g);
                    set_owndecision(bs, g);
                }
            }
        }
        return;
    }
    //if the enemy has our flag
    else if flagstatus == 2 {
        //
        if (g.bsr(bs).owndecision_time as f32) < FloatTime(g) {
            //if enemy flag carrier is visible
            c = BotEnemyFlagCarrierVisible(bs, g);
            if c >= 0 {
                //FIXME: fight enemy flag carrier
            }
            //if not already doing something important
            if g.bsr(bs).ltgtype != LTG_GETFLAG
                && g.bsr(bs).ltgtype != LTG_RETURNFLAG
                && g.bsr(bs).ltgtype != LTG_TEAMHELP
                && g.bsr(bs).ltgtype != LTG_TEAMACCOMPANY
                && g.bsr(bs).ltgtype != LTG_CAMPORDER
                && g.bsr(bs).ltgtype != LTG_PATROL
                && g.bsr(bs).ltgtype != LTG_GETITEM
            {
                BotRefuseOrder(bs, g);
                g.bs(bs).decisionmaker = g.bsr(bs).client;
                g.bs(bs).ordered = qfalse as c_int;
                //
                if random() < 0.5 {
                    //go for the enemy flag
                    g.bs(bs).ltgtype = LTG_GETFLAG;
                } else {
                    g.bs(bs).ltgtype = LTG_RETURNFLAG;
                }
                //no team message
                g.bs(bs).teammessage_time = 0.0;
                //set the time the bot will stop getting the flag
                g.bs(bs).teamgoal_time = FloatTime(g) + CTF_GETFLAG_TIME as f32;
                //get an alternative route goal towards the enemy base
                BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs, g), g);
                //
                BotSetTeamStatus(bs, g);
                set_owndecision(bs, g);
            }
        }
        return;
    }
    //if both flags Not at their bases
    else if flagstatus == 3 {
        //
        if (g.bsr(bs).owndecision_time as f32) < FloatTime(g) {
            // if not trying to return the flag and not following the team flag carrier
            if g.bsr(bs).ltgtype != LTG_RETURNFLAG && g.bsr(bs).ltgtype != LTG_TEAMACCOMPANY {
                //
                c = BotTeamFlagCarrierVisible(bs, g);
                // if there is a visible team mate flag carrier
                if c >= 0 {
                    BotRefuseOrder(bs, g);
                    //follow the flag carrier
                    g.bs(bs).decisionmaker = g.bsr(bs).client;
                    g.bs(bs).ordered = qfalse as c_int;
                    //the team mate
                    g.bs(bs).teammate = c;
                    //last time the team mate was visible
                    g.bs(bs).teammatevisible_time = FloatTime(g);
                    //no message
                    g.bs(bs).teammessage_time = 0.0;
                    //no arrive message
                    g.bs(bs).arrive_time = 1.0;
                    //
                    BotVoiceChat(bs, g.bsr(bs).teammate, VOICECHAT_ONFOLLOW, g);
                    //get the team goal time
                    g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_ACCOMPANY_TIME as f32;
                    g.bs(bs).ltgtype = LTG_TEAMACCOMPANY;
                    g.bs(bs).formation_dist = (3.5 * 32.0) as f32; //3.5 meter
                                                                   //
                    BotSetTeamStatus(bs, g);
                    set_owndecision(bs, g);
                } else {
                    BotRefuseOrder(bs, g);
                    g.bs(bs).decisionmaker = g.bsr(bs).client;
                    g.bs(bs).ordered = qfalse as c_int;
                    //get the enemy flag
                    g.bs(bs).teammessage_time = FloatTime(g) + 2.0 * random();
                    //get the flag
                    g.bs(bs).ltgtype = LTG_RETURNFLAG;
                    //set the time the bot will stop getting the flag
                    g.bs(bs).teamgoal_time = FloatTime(g) + CTF_RETURNFLAG_TIME as f32;
                    //get an alternative route goal towards the enemy base
                    BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs, g), g);
                    //
                    BotSetTeamStatus(bs, g);
                    set_owndecision(bs, g);
                }
            }
        }
        return;
    }
    // don't just do something wait for the bot team leader to give orders
    if BotTeamLeader(bs, g) != 0 {
        return;
    }
    // if the bot is ordered to do something
    if g.bsr(bs).lastgoal_ltgtype != 0 {
        g.bs(bs).teamgoal_time += 60.0;
    }
    // if the bot decided to do something on it's own and has a last ordered goal
    if g.bsr(bs).ordered == 0 && g.bsr(bs).lastgoal_ltgtype != 0 {
        g.bs(bs).ltgtype = 0;
    }
    //if already a CTF or team goal
    if g.bsr(bs).ltgtype == LTG_TEAMHELP
        || g.bsr(bs).ltgtype == LTG_TEAMACCOMPANY
        || g.bsr(bs).ltgtype == LTG_DEFENDKEYAREA
        || g.bsr(bs).ltgtype == LTG_GETFLAG
        || g.bsr(bs).ltgtype == LTG_RUSHBASE
        || g.bsr(bs).ltgtype == LTG_RETURNFLAG
        || g.bsr(bs).ltgtype == LTG_CAMPORDER
        || g.bsr(bs).ltgtype == LTG_PATROL
        || g.bsr(bs).ltgtype == LTG_GETITEM
        || g.bsr(bs).ltgtype == LTG_MAKELOVE_UNDER
        || g.bsr(bs).ltgtype == LTG_MAKELOVE_ONTOP
    {
        return;
    }
    //
    if BotSetLastOrderedTask(bs, g) != 0 {
        return;
    }
    //
    if (g.bsr(bs).owndecision_time as f32) > FloatTime(g) {
        return;
    }
    //if the bot is roaming
    if g.bsr(bs).ctfroam_time > FloatTime(g) {
        return;
    }
    //if the bot has anough aggression to decide what to do
    if BotAggression(bs, g) < 50.0 {
        return;
    }
    //set the time to send a message to the team mates
    g.bs(bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //
    if g.bsr(bs).teamtaskpreference & (TEAMTP_ATTACKER | TEAMTP_DEFENDER) != 0 {
        if g.bsr(bs).teamtaskpreference & TEAMTP_ATTACKER != 0 {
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
    if rnd < l1 && g.ai.ctf_redflag.areanum != 0 && g.ai.ctf_blueflag.areanum != 0 {
        g.bs(bs).decisionmaker = g.bsr(bs).client;
        g.bs(bs).ordered = qfalse as c_int;
        g.bs(bs).ltgtype = LTG_GETFLAG;
        //set the time the bot will stop getting the flag
        g.bs(bs).teamgoal_time = FloatTime(g) + CTF_GETFLAG_TIME as f32;
        //get an alternative route goal towards the enemy base
        BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs, g), g);
        BotSetTeamStatus(bs, g);
    } else if rnd < l2 && g.ai.ctf_redflag.areanum != 0 && g.ai.ctf_blueflag.areanum != 0 {
        g.bs(bs).decisionmaker = g.bsr(bs).client;
        g.bs(bs).ordered = qfalse as c_int;
        //
        if BotTeam(bs, g) == TEAM_RED {
            g.bs(bs).teamgoal = g.ai.ctf_redflag;
        } else {
            g.bs(bs).teamgoal = g.ai.ctf_blueflag;
        }
        //set the ltg type
        g.bs(bs).ltgtype = LTG_DEFENDKEYAREA;
        //set the time the bot stops defending the base
        g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_DEFENDKEYAREA_TIME as f32;
        g.bs(bs).defendaway_time = 0.0;
        BotSetTeamStatus(bs, g);
    } else {
        g.bs(bs).ltgtype = 0;
        //set the time the bot will stop roaming
        g.bs(bs).ctfroam_time = FloatTime(g) + CTF_ROAM_TIME as f32;
        BotSetTeamStatus(bs, g);
    }
    set_owndecision(bs, g);
}

/*
==================
BotCTFRetreatGoals
==================
*/
pub fn BotCTFRetreatGoals(bs: usize, g: &mut Game) {
    //when carrying a flag in ctf the bot should rush to the base
    if BotCTFCarryingFlag(bs, g) != 0 {
        //if not already rushing to the base
        if g.bsr(bs).ltgtype != LTG_RUSHBASE {
            BotRefuseOrder(bs, g);
            g.bs(bs).ltgtype = LTG_RUSHBASE;
            g.bs(bs).teamgoal_time = FloatTime(g) + CTF_RUSHBASE_TIME as f32;
            g.bs(bs).rushbaseaway_time = 0.0;
            g.bs(bs).decisionmaker = g.bsr(bs).client;
            g.bs(bs).ordered = qfalse as c_int;
            BotSetTeamStatus(bs, g);
        }
    }
}

/*
==================
Bot1FCTFSeekGoals
==================
*/
#[cfg(missionpack)]
pub fn Bot1FCTFSeekGoals(bs: usize, g: &mut Game) {
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    let rnd: f32;
    let l1: f32;
    let l2: f32;
    let c: c_int;

    //when carrying a flag in ctf the bot should rush to the base
    if Bot1FCTFCarryingFlag(bs, g) != 0 {
        //if not already rushing to the base
        if g.bsr(bs).ltgtype != LTG_RUSHBASE {
            BotRefuseOrder(bs, g);
            g.bs(bs).ltgtype = LTG_RUSHBASE;
            g.bs(bs).teamgoal_time = FloatTime(g) + CTF_RUSHBASE_TIME as f32;
            g.bs(bs).rushbaseaway_time = 0.0;
            g.bs(bs).decisionmaker = g.bsr(bs).client;
            g.bs(bs).ordered = qfalse as c_int;
            //get an alternative route goal towards the enemy base
            BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs, g), g);
            //
            BotSetTeamStatus(bs, g);
            BotVoiceChat(bs, -1, VOICECHAT_IHAVEFLAG, g);
        }
        return;
    }
    // if the bot decided to follow someone
    if g.bsr(bs).ltgtype == LTG_TEAMACCOMPANY && g.bsr(bs).ordered == 0 {
        // if the team mate being accompanied no longer carries the flag
        BotEntityInfo(g.bsr(bs).teammate, &mut entinfo);
        if EntityCarriesFlag(&entinfo) == 0 {
            g.bs(bs).ltgtype = 0;
        }
    }
    //our team has the flag
    if g.bsr(bs).neutralflagstatus == 1 {
        if (g.bsr(bs).owndecision_time as f32) < FloatTime(g) {
            // if not already following someone
            if g.bsr(bs).ltgtype != LTG_TEAMACCOMPANY {
                //if there is a visible team mate flag carrier
                c = BotTeamFlagCarrierVisible(bs, g);
                if c >= 0 {
                    BotRefuseOrder(bs, g);
                    //follow the flag carrier
                    g.bs(bs).decisionmaker = g.bsr(bs).client;
                    g.bs(bs).ordered = qfalse as c_int;
                    //the team mate
                    g.bs(bs).teammate = c;
                    //last time the team mate was visible
                    g.bs(bs).teammatevisible_time = FloatTime(g);
                    //no message
                    g.bs(bs).teammessage_time = 0.0;
                    //no arrive message
                    g.bs(bs).arrive_time = 1.0;
                    //
                    BotVoiceChat(bs, g.bsr(bs).teammate, VOICECHAT_ONFOLLOW, g);
                    //get the team goal time
                    g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_ACCOMPANY_TIME as f32;
                    g.bs(bs).ltgtype = LTG_TEAMACCOMPANY;
                    g.bs(bs).formation_dist = (3.5 * 32.0) as f32; //3.5 meter
                    BotSetTeamStatus(bs, g);
                    set_owndecision(bs, g);
                    return;
                }
            }
            //if already a CTF or team goal
            if g.bsr(bs).ltgtype == LTG_TEAMHELP
                || g.bsr(bs).ltgtype == LTG_TEAMACCOMPANY
                || g.bsr(bs).ltgtype == LTG_DEFENDKEYAREA
                || g.bsr(bs).ltgtype == LTG_GETFLAG
                || g.bsr(bs).ltgtype == LTG_RUSHBASE
                || g.bsr(bs).ltgtype == LTG_CAMPORDER
                || g.bsr(bs).ltgtype == LTG_PATROL
                || g.bsr(bs).ltgtype == LTG_ATTACKENEMYBASE
                || g.bsr(bs).ltgtype == LTG_GETITEM
                || g.bsr(bs).ltgtype == LTG_MAKELOVE_UNDER
                || g.bsr(bs).ltgtype == LTG_MAKELOVE_ONTOP
            {
                return;
            }
            //if not already attacking the enemy base
            if g.bsr(bs).ltgtype != LTG_ATTACKENEMYBASE {
                BotRefuseOrder(bs, g);
                g.bs(bs).decisionmaker = g.bsr(bs).client;
                g.bs(bs).ordered = qfalse as c_int;
                //
                if BotTeam(bs, g) == TEAM_RED {
                    g.bs(bs).teamgoal = g.ai.ctf_blueflag;
                } else {
                    g.bs(bs).teamgoal = g.ai.ctf_redflag;
                }
                //set the ltg type
                g.bs(bs).ltgtype = LTG_ATTACKENEMYBASE;
                //set the time the bot will stop getting the flag
                g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_ATTACKENEMYBASE_TIME as f32;
                BotSetTeamStatus(bs, g);
                set_owndecision(bs, g);
            }
        }
        return;
    }
    //enemy team has the flag
    else if g.bsr(bs).neutralflagstatus == 2 {
        if (g.bsr(bs).owndecision_time as f32) < FloatTime(g) {
            c = BotEnemyFlagCarrierVisible(bs, g);
            if c >= 0 {
                //FIXME: attack enemy flag carrier
            }
            //if already a CTF or team goal
            if g.bsr(bs).ltgtype == LTG_TEAMHELP
                || g.bsr(bs).ltgtype == LTG_TEAMACCOMPANY
                || g.bsr(bs).ltgtype == LTG_CAMPORDER
                || g.bsr(bs).ltgtype == LTG_PATROL
                || g.bsr(bs).ltgtype == LTG_GETITEM
            {
                return;
            }
            // if not already defending the base
            if g.bsr(bs).ltgtype != LTG_DEFENDKEYAREA {
                BotRefuseOrder(bs, g);
                g.bs(bs).decisionmaker = g.bsr(bs).client;
                g.bs(bs).ordered = qfalse as c_int;
                //
                if BotTeam(bs, g) == TEAM_RED {
                    g.bs(bs).teamgoal = g.ai.ctf_redflag;
                } else {
                    g.bs(bs).teamgoal = g.ai.ctf_blueflag;
                }
                //set the ltg type
                g.bs(bs).ltgtype = LTG_DEFENDKEYAREA;
                //set the time the bot stops defending the base
                g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_DEFENDKEYAREA_TIME as f32;
                g.bs(bs).defendaway_time = 0.0;
                BotSetTeamStatus(bs, g);
                set_owndecision(bs, g);
            }
        }
        return;
    }
    // don't just do something wait for the bot team leader to give orders
    if BotTeamLeader(bs, g) != 0 {
        return;
    }
    // if the bot is ordered to do something
    if g.bsr(bs).lastgoal_ltgtype != 0 {
        g.bs(bs).teamgoal_time += 60.0;
    }
    // if the bot decided to do something on it's own and has a last ordered goal
    if g.bsr(bs).ordered == 0 && g.bsr(bs).lastgoal_ltgtype != 0 {
        g.bs(bs).ltgtype = 0;
    }
    //if already a CTF or team goal
    if g.bsr(bs).ltgtype == LTG_TEAMHELP
        || g.bsr(bs).ltgtype == LTG_TEAMACCOMPANY
        || g.bsr(bs).ltgtype == LTG_DEFENDKEYAREA
        || g.bsr(bs).ltgtype == LTG_GETFLAG
        || g.bsr(bs).ltgtype == LTG_RUSHBASE
        || g.bsr(bs).ltgtype == LTG_RETURNFLAG
        || g.bsr(bs).ltgtype == LTG_CAMPORDER
        || g.bsr(bs).ltgtype == LTG_PATROL
        || g.bsr(bs).ltgtype == LTG_ATTACKENEMYBASE
        || g.bsr(bs).ltgtype == LTG_GETITEM
        || g.bsr(bs).ltgtype == LTG_MAKELOVE_UNDER
        || g.bsr(bs).ltgtype == LTG_MAKELOVE_ONTOP
    {
        return;
    }
    //
    if BotSetLastOrderedTask(bs, g) != 0 {
        return;
    }
    //
    if (g.bsr(bs).owndecision_time as f32) > FloatTime(g) {
        return;
    }
    //if the bot is roaming
    if g.bsr(bs).ctfroam_time > FloatTime(g) {
        return;
    }
    //if the bot has anough aggression to decide what to do
    if BotAggression(bs, g) < 50.0 {
        return;
    }
    //set the time to send a message to the team mates
    g.bs(bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //
    if g.bsr(bs).teamtaskpreference & (TEAMTP_ATTACKER | TEAMTP_DEFENDER) != 0 {
        if g.bsr(bs).teamtaskpreference & TEAMTP_ATTACKER != 0 {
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
    if rnd < l1 && g.ai.ctf_neutralflag.areanum != 0 {
        g.bs(bs).decisionmaker = g.bsr(bs).client;
        g.bs(bs).ordered = qfalse as c_int;
        g.bs(bs).ltgtype = LTG_GETFLAG;
        //set the time the bot will stop getting the flag
        g.bs(bs).teamgoal_time = FloatTime(g) + CTF_GETFLAG_TIME as f32;
        BotSetTeamStatus(bs, g);
    } else if rnd < l2 && g.ai.ctf_redflag.areanum != 0 && g.ai.ctf_blueflag.areanum != 0 {
        g.bs(bs).decisionmaker = g.bsr(bs).client;
        g.bs(bs).ordered = qfalse as c_int;
        //
        if BotTeam(bs, g) == TEAM_RED {
            g.bs(bs).teamgoal = g.ai.ctf_redflag;
        } else {
            g.bs(bs).teamgoal = g.ai.ctf_blueflag;
        }
        //set the ltg type
        g.bs(bs).ltgtype = LTG_DEFENDKEYAREA;
        //set the time the bot stops defending the base
        g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_DEFENDKEYAREA_TIME as f32;
        g.bs(bs).defendaway_time = 0.0;
        BotSetTeamStatus(bs, g);
    } else {
        g.bs(bs).ltgtype = 0;
        //set the time the bot will stop roaming
        g.bs(bs).ctfroam_time = FloatTime(g) + CTF_ROAM_TIME as f32;
        BotSetTeamStatus(bs, g);
    }
    set_owndecision(bs, g);
}

/*
==================
Bot1FCTFRetreatGoals
==================
*/
#[cfg(missionpack)]
pub fn Bot1FCTFRetreatGoals(bs: usize, g: &mut Game) {
    //when carrying a flag in ctf the bot should rush to the enemy base
    if Bot1FCTFCarryingFlag(bs, g) != 0 {
        //if not already rushing to the base
        if g.bsr(bs).ltgtype != LTG_RUSHBASE {
            BotRefuseOrder(bs, g);
            g.bs(bs).ltgtype = LTG_RUSHBASE;
            g.bs(bs).teamgoal_time = FloatTime(g) + CTF_RUSHBASE_TIME as f32;
            g.bs(bs).rushbaseaway_time = 0.0;
            g.bs(bs).decisionmaker = g.bsr(bs).client;
            g.bs(bs).ordered = qfalse as c_int;
            //get an alternative route goal towards the enemy base
            BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs, g), g);
            BotSetTeamStatus(bs, g);
        }
    }
}

/*
==================
BotObeliskSeekGoals
==================
*/
#[cfg(missionpack)]
pub fn BotObeliskSeekGoals(bs: usize, g: &mut Game) {
    let rnd: f32;
    let l1: f32;
    let l2: f32;

    // don't just do something wait for the bot team leader to give orders
    if BotTeamLeader(bs, g) != 0 {
        return;
    }
    // if the bot is ordered to do something
    if g.bsr(bs).lastgoal_ltgtype != 0 {
        g.bs(bs).teamgoal_time += 60.0;
    }
    //if already a team goal
    if g.bsr(bs).ltgtype == LTG_TEAMHELP
        || g.bsr(bs).ltgtype == LTG_TEAMACCOMPANY
        || g.bsr(bs).ltgtype == LTG_DEFENDKEYAREA
        || g.bsr(bs).ltgtype == LTG_GETFLAG
        || g.bsr(bs).ltgtype == LTG_RUSHBASE
        || g.bsr(bs).ltgtype == LTG_RETURNFLAG
        || g.bsr(bs).ltgtype == LTG_CAMPORDER
        || g.bsr(bs).ltgtype == LTG_PATROL
        || g.bsr(bs).ltgtype == LTG_ATTACKENEMYBASE
        || g.bsr(bs).ltgtype == LTG_GETITEM
        || g.bsr(bs).ltgtype == LTG_MAKELOVE_UNDER
        || g.bsr(bs).ltgtype == LTG_MAKELOVE_ONTOP
    {
        return;
    }
    //
    if BotSetLastOrderedTask(bs, g) != 0 {
        return;
    }
    //if the bot is roaming
    if g.bsr(bs).ctfroam_time > FloatTime(g) {
        return;
    }
    //if the bot has anough aggression to decide what to do
    if BotAggression(bs, g) < 50.0 {
        return;
    }
    //set the time to send a message to the team mates
    g.bs(bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //
    if g.bsr(bs).teamtaskpreference & (TEAMTP_ATTACKER | TEAMTP_DEFENDER) != 0 {
        if g.bsr(bs).teamtaskpreference & TEAMTP_ATTACKER != 0 {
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
    if rnd < l1 && g.ai.redobelisk.areanum != 0 && g.ai.blueobelisk.areanum != 0 {
        g.bs(bs).decisionmaker = g.bsr(bs).client;
        g.bs(bs).ordered = qfalse as c_int;
        //
        if BotTeam(bs, g) == TEAM_RED {
            g.bs(bs).teamgoal = g.ai.blueobelisk;
        } else {
            g.bs(bs).teamgoal = g.ai.redobelisk;
        }
        //set the ltg type
        g.bs(bs).ltgtype = LTG_ATTACKENEMYBASE;
        //set the time the bot will stop attacking the enemy base
        g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_ATTACKENEMYBASE_TIME as f32;
        //get an alternate route goal towards the enemy base
        BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs, g), g);
        BotSetTeamStatus(bs, g);
    } else if rnd < l2 && g.ai.redobelisk.areanum != 0 && g.ai.blueobelisk.areanum != 0 {
        g.bs(bs).decisionmaker = g.bsr(bs).client;
        g.bs(bs).ordered = qfalse as c_int;
        //
        if BotTeam(bs, g) == TEAM_RED {
            g.bs(bs).teamgoal = g.ai.redobelisk;
        } else {
            g.bs(bs).teamgoal = g.ai.blueobelisk;
        }
        //set the ltg type
        g.bs(bs).ltgtype = LTG_DEFENDKEYAREA;
        //set the time the bot stops defending the base
        g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_DEFENDKEYAREA_TIME as f32;
        g.bs(bs).defendaway_time = 0.0;
        BotSetTeamStatus(bs, g);
    } else {
        g.bs(bs).ltgtype = 0;
        //set the time the bot will stop roaming
        g.bs(bs).ctfroam_time = FloatTime(g) + CTF_ROAM_TIME as f32;
        BotSetTeamStatus(bs, g);
    }
}

/*
==================
BotGoHarvest
==================
*/
#[cfg(missionpack)]
pub fn BotGoHarvest(bs: usize, g: &mut Game) {
    //
    if BotTeam(bs, g) == TEAM_RED {
        g.bs(bs).teamgoal = g.ai.blueobelisk;
    } else {
        g.bs(bs).teamgoal = g.ai.redobelisk;
    }
    //set the ltg type
    g.bs(bs).ltgtype = LTG_HARVEST;
    //set the time the bot will stop harvesting
    g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_HARVEST_TIME as f32;
    g.bs(bs).harvestaway_time = 0.0;
    BotSetTeamStatus(bs, g);
}

/*
==================
BotObeliskRetreatGoals
==================
*/
#[cfg(missionpack)]
pub fn BotObeliskRetreatGoals(_bs: usize, _g: &mut Game) {
    //nothing special
}

/*
==================
BotHarvesterSeekGoals
==================
*/
#[cfg(missionpack)]
pub fn BotHarvesterSeekGoals(bs: usize, g: &mut Game) {
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    let rnd: f32;
    let l1: f32;
    let l2: f32;
    let mut c: c_int;

    //when carrying cubes in harvester the bot should rush to the base
    if BotHarvesterCarryingCubes(bs, g) != 0 {
        //if not already rushing to the base
        if g.bsr(bs).ltgtype != LTG_RUSHBASE {
            BotRefuseOrder(bs, g);
            g.bs(bs).ltgtype = LTG_RUSHBASE;
            g.bs(bs).teamgoal_time = FloatTime(g) + CTF_RUSHBASE_TIME as f32;
            g.bs(bs).rushbaseaway_time = 0.0;
            g.bs(bs).decisionmaker = g.bsr(bs).client;
            g.bs(bs).ordered = qfalse as c_int;
            //get an alternative route goal towards the enemy base
            BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs, g), g);
            //
            BotSetTeamStatus(bs, g);
        }
        return;
    }
    // don't just do something wait for the bot team leader to give orders
    if BotTeamLeader(bs, g) != 0 {
        return;
    }
    // if the bot decided to follow someone
    if g.bsr(bs).ltgtype == LTG_TEAMACCOMPANY && g.bsr(bs).ordered == 0 {
        // if the team mate being accompanied no longer carries the flag
        BotEntityInfo(g.bsr(bs).teammate, &mut entinfo);
        if EntityCarriesCubes(&mut entinfo, g) == 0 {
            g.bs(bs).ltgtype = 0;
        }
    }
    // if the bot is ordered to do something
    if g.bsr(bs).lastgoal_ltgtype != 0 {
        g.bs(bs).teamgoal_time += 60.0;
    }
    //if not yet doing something
    if g.bsr(bs).ltgtype == LTG_TEAMHELP
        || g.bsr(bs).ltgtype == LTG_TEAMACCOMPANY
        || g.bsr(bs).ltgtype == LTG_DEFENDKEYAREA
        || g.bsr(bs).ltgtype == LTG_GETFLAG
        || g.bsr(bs).ltgtype == LTG_CAMPORDER
        || g.bsr(bs).ltgtype == LTG_PATROL
        || g.bsr(bs).ltgtype == LTG_ATTACKENEMYBASE
        || g.bsr(bs).ltgtype == LTG_HARVEST
        || g.bsr(bs).ltgtype == LTG_GETITEM
        || g.bsr(bs).ltgtype == LTG_MAKELOVE_UNDER
        || g.bsr(bs).ltgtype == LTG_MAKELOVE_ONTOP
    {
        return;
    }
    //
    if BotSetLastOrderedTask(bs, g) != 0 {
        return;
    }
    //if the bot is roaming
    if g.bsr(bs).ctfroam_time > FloatTime(g) {
        return;
    }
    //if the bot has anough aggression to decide what to do
    if BotAggression(bs, g) < 50.0 {
        return;
    }
    //set the time to send a message to the team mates
    g.bs(bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //
    c = BotEnemyCubeCarrierVisible(bs, g);
    if c >= 0 {
        //FIXME: attack enemy cube carrier
    }
    if g.bsr(bs).ltgtype != LTG_TEAMACCOMPANY {
        //if there is a visible team mate carrying cubes
        c = BotTeamCubeCarrierVisible(bs, g);
        if c >= 0 {
            //follow the team mate carrying cubes
            g.bs(bs).decisionmaker = g.bsr(bs).client;
            g.bs(bs).ordered = qfalse as c_int;
            //the team mate
            g.bs(bs).teammate = c;
            //last time the team mate was visible
            g.bs(bs).teammatevisible_time = FloatTime(g);
            //no message
            g.bs(bs).teammessage_time = 0.0;
            //no arrive message
            g.bs(bs).arrive_time = 1.0;
            //
            BotVoiceChat(bs, g.bsr(bs).teammate, VOICECHAT_ONFOLLOW, g);
            //get the team goal time
            g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_ACCOMPANY_TIME as f32;
            g.bs(bs).ltgtype = LTG_TEAMACCOMPANY;
            g.bs(bs).formation_dist = (3.5 * 32.0) as f32; //3.5 meter
            BotSetTeamStatus(bs, g);
            return;
        }
    }
    //
    if g.bsr(bs).teamtaskpreference & (TEAMTP_ATTACKER | TEAMTP_DEFENDER) != 0 {
        if g.bsr(bs).teamtaskpreference & TEAMTP_ATTACKER != 0 {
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
    if rnd < l1 && g.ai.redobelisk.areanum != 0 && g.ai.blueobelisk.areanum != 0 {
        g.bs(bs).decisionmaker = g.bsr(bs).client;
        g.bs(bs).ordered = qfalse as c_int;
        BotGoHarvest(bs, g);
    } else if rnd < l2 && g.ai.redobelisk.areanum != 0 && g.ai.blueobelisk.areanum != 0 {
        g.bs(bs).decisionmaker = g.bsr(bs).client;
        g.bs(bs).ordered = qfalse as c_int;
        //
        if BotTeam(bs, g) == TEAM_RED {
            g.bs(bs).teamgoal = g.ai.redobelisk;
        } else {
            g.bs(bs).teamgoal = g.ai.blueobelisk;
        }
        //set the ltg type
        g.bs(bs).ltgtype = LTG_DEFENDKEYAREA;
        //set the time the bot stops defending the base
        g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_DEFENDKEYAREA_TIME as f32;
        g.bs(bs).defendaway_time = 0.0;
        BotSetTeamStatus(bs, g);
    } else {
        g.bs(bs).ltgtype = 0;
        //set the time the bot will stop roaming
        g.bs(bs).ctfroam_time = FloatTime(g) + CTF_ROAM_TIME as f32;
        BotSetTeamStatus(bs, g);
    }
}

/*
==================
BotHarvesterRetreatGoals
==================
*/
#[cfg(missionpack)]
pub fn BotHarvesterRetreatGoals(bs: usize, g: &mut Game) {
    //when carrying cubes in harvester the bot should rush to the base
    if BotHarvesterCarryingCubes(bs, g) != 0 {
        //if not already rushing to the base
        if g.bsr(bs).ltgtype != LTG_RUSHBASE {
            BotRefuseOrder(bs, g);
            g.bs(bs).ltgtype = LTG_RUSHBASE;
            g.bs(bs).teamgoal_time = FloatTime(g) + CTF_RUSHBASE_TIME as f32;
            g.bs(bs).rushbaseaway_time = 0.0;
            g.bs(bs).decisionmaker = g.bsr(bs).client;
            g.bs(bs).ordered = qfalse as c_int;
            BotSetTeamStatus(bs, g);
        }
        return;
    }
}

/*
==================
BotTeamGoals
==================
*/
pub fn BotTeamGoals(bs: usize, retreat: c_int, g: &mut Game) {
    if retreat != 0 {
        if g.ai.gametype == GT_CTF {
            BotCTFRetreatGoals(bs, g);
        } else {
            #[cfg(missionpack)]
            if g.ai.gametype == GT_1FCTF {
                Bot1FCTFRetreatGoals(bs, g);
            } else if g.ai.gametype == GT_OBELISK {
                BotObeliskRetreatGoals(bs, g);
            } else if g.ai.gametype == GT_HARVESTER {
                BotHarvesterRetreatGoals(bs, g);
            }
        }
    } else if g.ai.gametype == GT_CTF {
        //decide what to do in CTF mode
        BotCTFSeekGoals(bs, g);
    } else {
        #[cfg(missionpack)]
        if g.ai.gametype == GT_1FCTF {
            Bot1FCTFSeekGoals(bs, g);
        } else if g.ai.gametype == GT_OBELISK {
            BotObeliskSeekGoals(bs, g);
        } else if g.ai.gametype == GT_HARVESTER {
            BotHarvesterSeekGoals(bs, g);
        }
    }
    // reset the order time which is used to see if
    // we decided to refuse an order
    g.bs(bs).order_time = 0.0;
}

/*
==================
BotPointAreaNum
==================
*/
pub fn BotPointAreaNum(origin: &vec3_t) -> c_int {
    let areanum: c_int;
    let numareas: c_int;
    let mut areas: [c_int; 10] = [0; 10];
    let mut end: vec3_t = [0.0; 3];

    areanum = trap_AAS_PointAreaNum(origin);
    if areanum != 0 {
        return areanum;
    }
    VectorCopy(origin, &mut end);
    end[2] += 10.0;
    numareas = trap_AAS_TraceAreas(origin, &end, &mut areas, None);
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
pub fn ClientName(client: c_int, name: &mut [c_char]) -> CString {
    let mut buf: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];

    if client < 0 || client >= MAX_CLIENTS {
        botai_print!(PRT_ERROR, c"ClientName: client out of range\n");
        return c"[client out of range]".to_owned();
    }
    trap_GetConfigstring(CS_PLAYERS + client, &mut buf);
    Q_strncpyz(name, &Info_ValueForKey(&cstr(&buf), c"n"));
    Q_CleanStr(name);
    cstr(name)
}

/*
==================
ClientFromName
==================
*/
pub fn ClientFromName(name: &CStr, g: &mut Game) -> c_int {
    let mut i: c_int;
    let mut buf: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];

    if g.ai.ClientFromName_maxclients == 0 {
        g.ai.ClientFromName_maxclients = trap_Cvar_VariableIntegerValue(c"sv_maxclients");
    }
    i = 0;
    while i < g.ai.ClientFromName_maxclients && i < MAX_CLIENTS {
        trap_GetConfigstring(CS_PLAYERS + i, &mut buf);
        Q_CleanStr(&mut buf);
        if Q_stricmp(&Info_ValueForKey(&cstr(&buf), c"n"), name) == 0 {
            return i;
        }
        i += 1;
    }
    -1
}

/*
==================
ClientOnSameTeamFromName
==================
*/
pub fn ClientOnSameTeamFromName(bs: usize, name: &CStr, g: &mut Game) -> c_int {
    let mut i: c_int;
    let mut buf: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];

    if g.ai.ClientOnSameTeamFromName_maxclients == 0 {
        g.ai.ClientOnSameTeamFromName_maxclients = trap_Cvar_VariableIntegerValue(c"sv_maxclients");
    }
    i = 0;
    while i < g.ai.ClientOnSameTeamFromName_maxclients && i < MAX_CLIENTS {
        if BotSameTeam(bs, i, g) == 0 {
            i += 1;
            continue;
        }
        trap_GetConfigstring(CS_PLAYERS + i, &mut buf);
        Q_CleanStr(&mut buf);
        if Q_stricmp(&Info_ValueForKey(&cstr(&buf), c"n"), name) == 0 {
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
pub fn stristr(str_: &CStr, charset: &CStr) -> Option<usize> {
    let s = str_.to_bytes();
    let c = charset.to_bytes();

    for start in 0..s.len() {
        let mut i = 0;
        while i < c.len() && start + i < s.len() {
            if c[i].to_ascii_uppercase() != s[start + i].to_ascii_uppercase() {
                break;
            }
            i += 1;
        }
        if i == c.len() {
            return Some(start);
        }
    }
    None
}

/*
==================
EasyClientName
==================
*/
pub fn EasyClientName(client: c_int, buf: &mut [c_char]) -> CString {
    let mut i: usize;
    let mut c: c_char;
    let mut name: [c_char; 128] = [0; 128];

    // found in the C: strcpy(name, ClientName(client, name)) copies
    // name onto itself when the client is in range; that copy is skipped
    let n = ClientName(client, &mut name).to_owned();
    if client < 0 || client >= MAX_CLIENTS {
        Q_strncpyz(&mut name, &n);
    }
    i = 0;
    while name[i] != 0 {
        name[i] &= 127;
        i += 1;
    }
    // memmove(name + dst, name + src, strlen(name + src) + 1)
    fn memmove_str(name: &mut [c_char], dst: usize, src: usize) {
        let len = cstr(&name[src..]).count_bytes() + 1;
        name.copy_within(src..src + len, dst);
    }
    fn strstr(name: &[c_char], c: u8) -> Option<usize> {
        cstr(name).to_bytes().iter().position(|&b| b == c)
    }
    //remove all spaces
    while let Some(ptr) = strstr(&name, b' ') {
        memmove_str(&mut name, ptr, ptr + 1);
    }
    //check for [x] and ]x[ clan names
    if let (Some(str1), Some(str2)) = (strstr(&name, b'['), strstr(&name, b']')) {
        if str2 > str1 {
            memmove_str(&mut name, str1, str2 + 1);
        } else {
            memmove_str(&mut name, str2, str1 + 1);
        }
    }
    //remove Mr prefix
    if (name[0] == b'm' as c_char || name[0] == b'M' as c_char)
        && (name[1] == b'r' as c_char || name[1] == b'R' as c_char)
    {
        memmove_str(&mut name, 0, 2);
    }
    //only allow lower case alphabet characters
    let mut ptr = 0;
    while name[ptr] != 0 {
        c = name[ptr];
        if (c >= b'a' as c_char && c <= b'z' as c_char)
            || (c >= b'0' as c_char && c <= b'9' as c_char)
            || c == b'_' as c_char
        {
            ptr += 1;
        } else if c >= b'A' as c_char && c <= b'Z' as c_char {
            name[ptr] += (b'a' - b'A') as c_char;
            ptr += 1;
        } else {
            memmove_str(&mut name, ptr, ptr + 1);
        }
    }
    Q_strncpyz(buf, &cstr(&name));
    cstr(buf)
}

/*
==================
BotSynonymContext
==================
*/
pub fn BotSynonymContext(bs: usize, g: &mut Game) -> c_int {
    let mut context: c_int;

    context = CONTEXT_NORMAL | CONTEXT_NEARBYITEM | CONTEXT_NAMES;
    //
    #[cfg(not(missionpack))]
    let ctf = g.ai.gametype == GT_CTF;
    #[cfg(missionpack)]
    let ctf = g.ai.gametype == GT_CTF || g.ai.gametype == GT_1FCTF;
    if ctf {
        if BotTeam(bs, g) == TEAM_RED {
            context |= CONTEXT_CTFREDTEAM;
        } else {
            context |= CONTEXT_CTFBLUETEAM;
        }
    } else {
        #[cfg(missionpack)]
        if g.ai.gametype == GT_OBELISK {
            if BotTeam(bs, g) == TEAM_RED {
                context |= CONTEXT_OBELISKREDTEAM;
            } else {
                context |= CONTEXT_OBELISKBLUETEAM;
            }
        } else if g.ai.gametype == GT_HARVESTER {
            if BotTeam(bs, g) == TEAM_RED {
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
pub fn BotChooseWeapon(bs: usize, g: &mut Game) {
    let newweaponnum: c_int;

    if g.bsr(bs).cur_ps.weaponstate == WEAPON_RAISING || g.bsr(bs).cur_ps.weaponstate == WEAPON_DROPPING {
        trap_EA_SelectWeapon(g.bsr(bs).client, g.bsr(bs).weaponnum);
    } else {
        newweaponnum = trap_BotChooseBestFightWeapon(g.bsr(bs).ws, &g.bsr(bs).inventory);
        if g.bsr(bs).weaponnum != newweaponnum {
            g.bs(bs).weaponchange_time = FloatTime(g);
        }
        g.bs(bs).weaponnum = newweaponnum;
        //BotAI_Print(PRT_MESSAGE, "bs->weaponnum = %d\n", bs->weaponnum);
        trap_EA_SelectWeapon(g.bsr(bs).client, g.bsr(bs).weaponnum);
    }
}

/*
==================
BotSetupForMovement
==================
*/
pub fn BotSetupForMovement(bs: usize, g: &mut Game) {
    let mut initmove: bot_initmove_t = q3zero::zeroed();

    VectorCopy(&g.bsr(bs).cur_ps.origin, &mut initmove.origin);
    VectorCopy(&g.bsr(bs).cur_ps.velocity, &mut initmove.velocity);
    VectorClear(&mut initmove.viewoffset);
    initmove.viewoffset[2] += g.bsr(bs).cur_ps.viewheight as f32;
    initmove.entitynum = g.bsr(bs).entitynum;
    initmove.client = g.bsr(bs).client;
    initmove.thinktime = g.bsr(bs).thinktime;
    //set the onground flag
    if g.bsr(bs).cur_ps.groundEntityNum != ENTITYNUM_NONE {
        initmove.or_moveflags |= MFL_ONGROUND;
    }
    //set the teleported flag
    if (g.bsr(bs).cur_ps.pm_flags & PMF_TIME_KNOCKBACK) != 0 && (g.bsr(bs).cur_ps.pm_time > 0) {
        initmove.or_moveflags |= MFL_TELEPORTED;
    }
    //set the waterjump flag
    if (g.bsr(bs).cur_ps.pm_flags & PMF_TIME_WATERJUMP) != 0 && (g.bsr(bs).cur_ps.pm_time > 0) {
        initmove.or_moveflags |= MFL_WATERJUMP;
    }
    //set presence type
    if g.bsr(bs).cur_ps.pm_flags & PMF_DUCKED != 0 {
        initmove.presencetype = PRESENCE_CROUCH;
    } else {
        initmove.presencetype = PRESENCE_NORMAL;
    }
    //
    if g.bsr(bs).walker > 0.5 {
        initmove.or_moveflags |= MFL_WALK;
    }
    //
    VectorCopy(&g.bsr(bs).viewangles, &mut initmove.viewangles);
    //
    trap_BotInitMoveState(g.bsr(bs).ms, &initmove);
}

/*
==================
BotCheckItemPickup
==================
*/
pub fn BotCheckItemPickup(bs: usize, oldinventory: &[c_int], g: &mut Game) {
    #[cfg(missionpack)]
    {
        let mut offence: c_int;
        let leader: c_int;
        let old = |i: c_int| oldinventory[i as usize];

        if g.ai.gametype <= GT_TEAM {
            return;
        }

        offence = -1;
        // go into offence if picked up the kamikaze or invulnerability
        if old(INVENTORY_KAMIKAZE) == 0 && g.bsr(bs).inventory[INVENTORY_KAMIKAZE as usize] >= 1 {
            offence = qtrue as c_int;
        }
        if old(INVENTORY_INVULNERABILITY) == 0 && g.bsr(bs).inventory[INVENTORY_INVULNERABILITY as usize] >= 1 {
            offence = qtrue as c_int;
        }
        // if not already wearing the kamikaze or invulnerability
        if g.bsr(bs).inventory[INVENTORY_KAMIKAZE as usize] == 0
            && g.bsr(bs).inventory[INVENTORY_INVULNERABILITY as usize] == 0
        {
            if old(INVENTORY_SCOUT) == 0 && g.bsr(bs).inventory[INVENTORY_SCOUT as usize] >= 1 {
                offence = qtrue as c_int;
            }
            if old(INVENTORY_GUARD) == 0 && g.bsr(bs).inventory[INVENTORY_GUARD as usize] >= 1 {
                offence = qtrue as c_int;
            }
            if old(INVENTORY_DOUBLER) == 0 && g.bsr(bs).inventory[INVENTORY_DOUBLER as usize] >= 1 {
                offence = qfalse as c_int;
            }
            if old(INVENTORY_AMMOREGEN) == 0 && g.bsr(bs).inventory[INVENTORY_AMMOREGEN as usize] >= 1 {
                offence = qfalse as c_int;
            }
        }

        if offence >= 0 {
            let teamleader = g.bsr(bs).teamleader;
            leader = ClientFromName(&cstr(&teamleader), g);
            if offence != 0 {
                if g.bsr(bs).teamtaskpreference & TEAMTP_ATTACKER == 0 {
                    // if we have a bot team leader
                    if BotTeamLeader(bs, g) != 0 {
                        // tell the leader we want to be on offence
                        BotVoiceChat(bs, leader, VOICECHAT_WANTONOFFENSE, g);
                        //BotAI_BotInitialChat(bs, "wantoffence", NULL);
                        //trap_BotEnterChat(bs->cs, leader, CHAT_TELL);
                    } else if g.cv.g_spSkill.integer <= 3 {
                        if g.bsr(bs).ltgtype != LTG_GETFLAG
                            && g.bsr(bs).ltgtype != LTG_ATTACKENEMYBASE
                            && g.bsr(bs).ltgtype != LTG_HARVEST
                        {
                            //
                            if (g.ai.gametype != GT_CTF
                                || (g.bsr(bs).redflagstatus == 0 && g.bsr(bs).blueflagstatus == 0))
                                && (g.ai.gametype != GT_1FCTF || g.bsr(bs).neutralflagstatus == 0)
                            {
                                // tell the leader we want to be on offence
                                BotVoiceChat(bs, leader, VOICECHAT_WANTONOFFENSE, g);
                                //BotAI_BotInitialChat(bs, "wantoffence", NULL);
                                //trap_BotEnterChat(bs->cs, leader, CHAT_TELL);
                            }
                        }
                        g.bs(bs).teamtaskpreference |= TEAMTP_ATTACKER;
                    }
                }
                g.bs(bs).teamtaskpreference &= !TEAMTP_DEFENDER;
            } else {
                if g.bsr(bs).teamtaskpreference & TEAMTP_DEFENDER == 0 {
                    // if we have a bot team leader
                    if BotTeamLeader(bs, g) != 0 {
                        // tell the leader we want to be on defense
                        BotVoiceChat(bs, -1, VOICECHAT_WANTONDEFENSE, g);
                        //BotAI_BotInitialChat(bs, "wantdefence", NULL);
                        //trap_BotEnterChat(bs->cs, leader, CHAT_TELL);
                    } else if g.cv.g_spSkill.integer <= 3 {
                        if g.bsr(bs).ltgtype != LTG_DEFENDKEYAREA {
                            //
                            if (g.ai.gametype != GT_CTF
                                || (g.bsr(bs).redflagstatus == 0 && g.bsr(bs).blueflagstatus == 0))
                                && (g.ai.gametype != GT_1FCTF || g.bsr(bs).neutralflagstatus == 0)
                            {
                                // tell the leader we want to be on defense
                                BotVoiceChat(bs, -1, VOICECHAT_WANTONDEFENSE, g);
                                //BotAI_BotInitialChat(bs, "wantdefence", NULL);
                                //trap_BotEnterChat(bs->cs, leader, CHAT_TELL);
                            }
                        }
                    }
                    g.bs(bs).teamtaskpreference |= TEAMTP_DEFENDER;
                }
                g.bs(bs).teamtaskpreference &= !TEAMTP_ATTACKER;
            }
        }
    }
}

/*
==================
BotUpdateInventory
==================
*/
pub fn BotUpdateInventory(bs: usize, g: &mut Game) {
    #[cfg(missionpack)]
    let team_red = BotTeam(bs, g) == TEAM_RED;
    let b = g.bs(bs);
    let ps = &b.cur_ps;
    let inv = &mut b.inventory;
    let oldinventory = *inv;
    let mut set = |i: c_int, v: c_int| inv[i as usize] = v;
    let has = |w: c_int| (ps.stats[STAT_WEAPONS as usize] & (1 << w) != 0) as c_int;

    //armor
    set(INVENTORY_ARMOR, ps.stats[STAT_ARMOR as usize]);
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
    set(INVENTORY_SHELLS, ps.ammo[WP_SHOTGUN as usize]);
    set(INVENTORY_BULLETS, ps.ammo[WP_MACHINEGUN as usize]);
    set(INVENTORY_GRENADES, ps.ammo[WP_GRENADE_LAUNCHER as usize]);
    set(INVENTORY_CELLS, ps.ammo[WP_PLASMAGUN as usize]);
    set(INVENTORY_LIGHTNINGAMMO, ps.ammo[WP_LIGHTNING as usize]);
    set(INVENTORY_ROCKETS, ps.ammo[WP_ROCKET_LAUNCHER as usize]);
    set(INVENTORY_SLUGS, ps.ammo[WP_RAILGUN as usize]);
    set(INVENTORY_BFGAMMO, ps.ammo[WP_BFG as usize]);
    #[cfg(missionpack)]
    {
        set(INVENTORY_NAILS, ps.ammo[WP_NAILGUN as usize]);
        set(INVENTORY_MINES, ps.ammo[WP_PROX_LAUNCHER as usize]);
        set(INVENTORY_BELT, ps.ammo[WP_CHAINGUN as usize]);
    }
    //powerups
    set(INVENTORY_HEALTH, ps.stats[STAT_HEALTH as usize]);
    set(INVENTORY_TELEPORTER, (ps.stats[STAT_HOLDABLE_ITEM as usize] == MODELINDEX_TELEPORTER) as c_int);
    set(INVENTORY_MEDKIT, (ps.stats[STAT_HOLDABLE_ITEM as usize] == MODELINDEX_MEDKIT) as c_int);
    #[cfg(missionpack)]
    {
        set(INVENTORY_KAMIKAZE, (ps.stats[STAT_HOLDABLE_ITEM as usize] == MODELINDEX_KAMIKAZE) as c_int);
        set(INVENTORY_PORTAL, (ps.stats[STAT_HOLDABLE_ITEM as usize] == MODELINDEX_PORTAL) as c_int);
        set(INVENTORY_INVULNERABILITY, (ps.stats[STAT_HOLDABLE_ITEM as usize] == MODELINDEX_INVULNERABILITY) as c_int);
    }
    set(INVENTORY_QUAD, (ps.powerups[PW_QUAD as usize] != 0) as c_int);
    set(INVENTORY_ENVIRONMENTSUIT, (ps.powerups[PW_BATTLESUIT as usize] != 0) as c_int);
    set(INVENTORY_HASTE, (ps.powerups[PW_HASTE as usize] != 0) as c_int);
    set(INVENTORY_INVISIBILITY, (ps.powerups[PW_INVIS as usize] != 0) as c_int);
    set(INVENTORY_REGEN, (ps.powerups[PW_REGEN as usize] != 0) as c_int);
    set(INVENTORY_FLIGHT, (ps.powerups[PW_FLIGHT as usize] != 0) as c_int);
    #[cfg(missionpack)]
    {
        set(INVENTORY_SCOUT, (ps.stats[STAT_PERSISTANT_POWERUP as usize] == MODELINDEX_SCOUT) as c_int);
        set(INVENTORY_GUARD, (ps.stats[STAT_PERSISTANT_POWERUP as usize] == MODELINDEX_GUARD) as c_int);
        set(INVENTORY_DOUBLER, (ps.stats[STAT_PERSISTANT_POWERUP as usize] == MODELINDEX_DOUBLER) as c_int);
        set(INVENTORY_AMMOREGEN, (ps.stats[STAT_PERSISTANT_POWERUP as usize] == MODELINDEX_AMMOREGEN) as c_int);
    }
    set(INVENTORY_REDFLAG, (ps.powerups[PW_REDFLAG as usize] != 0) as c_int);
    set(INVENTORY_BLUEFLAG, (ps.powerups[PW_BLUEFLAG as usize] != 0) as c_int);
    #[cfg(missionpack)]
    {
        set(INVENTORY_NEUTRALFLAG, (ps.powerups[PW_NEUTRALFLAG as usize] != 0) as c_int);
        if team_red {
            set(INVENTORY_REDCUBE, ps.generic1);
            set(INVENTORY_BLUECUBE, 0);
        } else {
            set(INVENTORY_REDCUBE, 0);
            set(INVENTORY_BLUECUBE, ps.generic1);
        }
    }
    BotCheckItemPickup(bs, &oldinventory, g);
}

/*
==================
BotUpdateBattleInventory
==================
*/
pub fn BotUpdateBattleInventory(bs: usize, enemy: c_int, g: &mut Game) {
    let mut dir: vec3_t = [0.0; 3];
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();

    BotEntityInfo(enemy, &mut entinfo);
    VectorSubtract(&entinfo.origin, &g.bsr(bs).origin, &mut dir);
    g.bs(bs).inventory[ENEMY_HEIGHT as usize] = c_ftoi(dir[2]);
    dir[2] = 0.0;
    g.bs(bs).inventory[ENEMY_HORIZONTAL_DIST as usize] = c_ftoi(VectorLength(&dir));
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
pub fn BotUseKamikaze(bs: usize, g: &mut Game) {
    let mut c: c_int;
    let mut teammates: c_int = 0;
    let mut enemies: c_int = 0;
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    let mut dir: vec3_t = [0.0; 3];
    let mut target: vec3_t = [0.0; 3];
    let goal: bot_goal_t;
    let mut trace: bsp_trace_t = q3zero::zeroed();
    // Square(KAMIKAZE_DIST), an int
    let sq_dist = (KAMIKAZE_DIST * KAMIKAZE_DIST) as f32;

    //if the bot has no kamikaze
    if g.bsr(bs).inventory[INVENTORY_KAMIKAZE as usize] <= 0 {
        return;
    }
    if g.bsr(bs).kamikaze_time > FloatTime(g) {
        return;
    }
    g.bs(bs).kamikaze_time = FloatTime(g) + 0.2;
    if g.ai.gametype == GT_CTF {
        //never use kamikaze if the team flag carrier is visible
        if BotCTFCarryingFlag(bs, g) != 0 {
            return;
        }
        c = BotTeamFlagCarrierVisible(bs, g);
        if c >= 0 {
            BotEntityInfo(c, &mut entinfo);
            VectorSubtract(&entinfo.origin, &g.bsr(bs).origin, &mut dir);
            if VectorLengthSquared(&dir) < sq_dist {
                return;
            }
        }
        c = BotEnemyFlagCarrierVisible(bs, g);
        if c >= 0 {
            BotEntityInfo(c, &mut entinfo);
            VectorSubtract(&entinfo.origin, &g.bsr(bs).origin, &mut dir);
            if VectorLengthSquared(&dir) < sq_dist {
                trap_EA_Use(g.bsr(bs).client);
                return;
            }
        }
    } else if g.ai.gametype == GT_1FCTF {
        //never use kamikaze if the team flag carrier is visible
        if Bot1FCTFCarryingFlag(bs, g) != 0 {
            return;
        }
        c = BotTeamFlagCarrierVisible(bs, g);
        if c >= 0 {
            BotEntityInfo(c, &mut entinfo);
            VectorSubtract(&entinfo.origin, &g.bsr(bs).origin, &mut dir);
            if VectorLengthSquared(&dir) < sq_dist {
                return;
            }
        }
        c = BotEnemyFlagCarrierVisible(bs, g);
        if c >= 0 {
            BotEntityInfo(c, &mut entinfo);
            VectorSubtract(&entinfo.origin, &g.bsr(bs).origin, &mut dir);
            if VectorLengthSquared(&dir) < sq_dist {
                trap_EA_Use(g.bsr(bs).client);
                return;
            }
        }
    } else if g.ai.gametype == GT_OBELISK {
        goal = match BotTeam(bs, g) {
            TEAM_RED => g.ai.blueobelisk,
            _ => g.ai.redobelisk,
        };
        //if the obelisk is visible
        VectorCopy(&goal.origin, &mut target);
        target[2] += 1.0;
        VectorSubtract(&g.bsr(bs).origin, &target, &mut dir);
        // Square(KAMIKAZE_DIST * 0.9), folded
        let d = KAMIKAZE_DIST as f64 * 0.9;
        if VectorLengthSquared(&dir) < (d * d) as f32 {
            let bs_eye = g.bsr(bs).eye;
            BotAI_Trace(
                &mut trace,
                &bs_eye,
                &vec3_origin,
                &vec3_origin,
                &target,
                g.bsr(bs).client,
                CONTENTS_SOLID,
                    g,
            );
            if trace.fraction >= 1.0 || trace.ent == goal.entitynum {
                trap_EA_Use(g.bsr(bs).client);
                return;
            }
        }
    } else if g.ai.gametype == GT_HARVESTER {
        //
        if BotHarvesterCarryingCubes(bs, g) != 0 {
            return;
        }
        //never use kamikaze if a team mate carrying cubes is visible
        c = BotTeamCubeCarrierVisible(bs, g);
        if c >= 0 {
            BotEntityInfo(c, &mut entinfo);
            VectorSubtract(&entinfo.origin, &g.bsr(bs).origin, &mut dir);
            if VectorLengthSquared(&dir) < sq_dist {
                return;
            }
        }
        c = BotEnemyCubeCarrierVisible(bs, g);
        if c >= 0 {
            BotEntityInfo(c, &mut entinfo);
            VectorSubtract(&entinfo.origin, &g.bsr(bs).origin, &mut dir);
            if VectorLengthSquared(&dir) < sq_dist {
                trap_EA_Use(g.bsr(bs).client);
                return;
            }
        }
    }
    //
    BotVisibleTeamMatesAndEnemies(bs, Some(&mut teammates), Some(&mut enemies), KAMIKAZE_DIST as f32, g);
    //
    if enemies > 2 && enemies > teammates.wrapping_add(1) {
        trap_EA_Use(g.bsr(bs).client);
        return;
    }
}

/// BotUseInvulnerability's repeated "if the goal is near and visible from
/// the eye then use the invulnerability" (range is the C's Square() argument)
#[cfg(missionpack)]
fn use_if_goal_visible(bs: usize, goal: &bot_goal_t, range: c_int, g: &mut Game) -> bool {
    let mut dir: vec3_t = [0.0; 3];
    let mut target: vec3_t = [0.0; 3];
    let mut trace: bsp_trace_t = q3zero::zeroed();

    VectorCopy(&goal.origin, &mut target);
    target[2] += 1.0;
    VectorSubtract(&g.bsr(bs).origin, &target, &mut dir);
    if VectorLengthSquared(&dir) < (range * range) as f32 {
        let eye = g.bsr(bs).eye;
        BotAI_Trace(&mut trace, &eye, &vec3_origin, &vec3_origin, &target, g.bsr(bs).client, CONTENTS_SOLID, g);
        if trace.fraction >= 1.0 || trace.ent == goal.entitynum {
            trap_EA_Use(g.bsr(bs).client);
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
pub fn BotUseInvulnerability(bs: usize, g: &mut Game) {
    let c: c_int;
    let goal: bot_goal_t;

    //if the bot has no invulnerability
    if g.bsr(bs).inventory[INVENTORY_INVULNERABILITY as usize] <= 0 {
        return;
    }
    if g.bsr(bs).invulnerability_time > FloatTime(g) {
        return;
    }
    g.bs(bs).invulnerability_time = FloatTime(g) + 0.2;
    if g.ai.gametype == GT_CTF {
        //never use kamikaze if the team flag carrier is visible
        if BotCTFCarryingFlag(bs, g) != 0 {
            return;
        }
        c = BotEnemyFlagCarrierVisible(bs, g);
        if c >= 0 {
            return;
        }
        //if near enemy flag and the flag is visible
        goal = match BotTeam(bs, g) {
            TEAM_RED => g.ai.ctf_blueflag,
            _ => g.ai.ctf_redflag,
        };
        //if the obelisk is visible
        if use_if_goal_visible(bs, &goal, 200, g) {
            return;
        }
    } else if g.ai.gametype == GT_1FCTF {
        //never use kamikaze if the team flag carrier is visible
        if Bot1FCTFCarryingFlag(bs, g) != 0 {
            return;
        }
        c = BotEnemyFlagCarrierVisible(bs, g);
        if c >= 0 {
            return;
        }
        //if near enemy flag and the flag is visible
        goal = match BotTeam(bs, g) {
            TEAM_RED => g.ai.ctf_blueflag,
            _ => g.ai.ctf_redflag,
        };
        //if the obelisk is visible
        if use_if_goal_visible(bs, &goal, 200, g) {
            return;
        }
    } else if g.ai.gametype == GT_OBELISK {
        goal = match BotTeam(bs, g) {
            TEAM_RED => g.ai.blueobelisk,
            _ => g.ai.redobelisk,
        };
        //if the obelisk is visible
        if use_if_goal_visible(bs, &goal, 300, g) {
            return;
        }
    } else if g.ai.gametype == GT_HARVESTER {
        //
        if BotHarvesterCarryingCubes(bs, g) != 0 {
            return;
        }
        c = BotEnemyCubeCarrierVisible(bs, g);
        if c >= 0 {
            return;
        }
        //if near enemy base and enemy base is visible
        goal = match BotTeam(bs, g) {
            TEAM_RED => g.ai.blueobelisk,
            _ => g.ai.redobelisk,
        };
        //if the obelisk is visible
        if use_if_goal_visible(bs, &goal, 200, g) {
            return;
        }
    }
}

/*
==================
BotBattleUseItems
==================
*/
pub fn BotBattleUseItems(bs: usize, g: &mut Game) {
    if g.bsr(bs).inventory[INVENTORY_HEALTH as usize] < 40 {
        if g.bsr(bs).inventory[INVENTORY_TELEPORTER as usize] > 0 {
            #[cfg(not(missionpack))]
            let carrying = BotCTFCarryingFlag(bs, g) != 0;
            #[cfg(missionpack)]
            let carrying = BotCTFCarryingFlag(bs, g) != 0
                || Bot1FCTFCarryingFlag(bs, g) != 0
                || BotHarvesterCarryingCubes(bs, g) != 0;
            if !carrying {
                trap_EA_Use(g.bsr(bs).client);
            }
        }
    }
    if g.bsr(bs).inventory[INVENTORY_HEALTH as usize] < 60 {
        if g.bsr(bs).inventory[INVENTORY_MEDKIT as usize] > 0 {
            trap_EA_Use(g.bsr(bs).client);
        }
    }
    #[cfg(missionpack)]
    {
        BotUseKamikaze(bs, g);
        BotUseInvulnerability(bs, g);
    }
}

/*
==================
BotSetTeleportTime
==================
*/
pub fn BotSetTeleportTime(bs: usize, g: &mut Game) {
    if (g.bsr(bs).cur_ps.eFlags ^ g.bsr(bs).last_eFlags) & EF_TELEPORT_BIT != 0 {
        g.bs(bs).teleport_time = FloatTime(g);
    }
    g.bs(bs).last_eFlags = g.bsr(bs).cur_ps.eFlags;
}

/*
==================
BotIsDead
==================
*/
pub fn BotIsDead(bs: usize, g: &mut Game) -> qboolean {
    (g.bsr(bs).cur_ps.pm_type == PM_DEAD) as qboolean
}

/*
==================
BotIsObserver
==================
*/
pub fn BotIsObserver(bs: usize, g: &mut Game) -> qboolean {
    let mut buf: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];
    if g.bsr(bs).cur_ps.pm_type == PM_SPECTATOR {
        return qtrue;
    }
    trap_GetConfigstring(CS_PLAYERS + g.bsr(bs).client, &mut buf);
    if atoi(&Info_ValueForKey(&cstr(&buf), c"t")) == TEAM_SPECTATOR {
        return qtrue;
    }
    qfalse
}

/*
==================
BotIntermission
==================
*/
pub fn BotIntermission(bs: usize, g: &mut Game) -> qboolean {
    //NOTE: we shouldn't be looking at the game code...
    if g.level.intermissiontime != 0 {
        return qtrue;
    }
    (g.bsr(bs).cur_ps.pm_type == PM_FREEZE || g.bsr(bs).cur_ps.pm_type == PM_INTERMISSION) as qboolean
}

/*
==================
BotInLavaOrSlime
==================
*/
pub fn BotInLavaOrSlime(bs: usize, g: &mut Game) -> qboolean {
    let mut feet: vec3_t = [0.0; 3];

    VectorCopy(&g.bsr(bs).origin, &mut feet);
    feet[2] -= 23.0;
    (trap_AAS_PointContents(&feet, g) & (CONTENTS_LAVA | CONTENTS_SLIME)) as qboolean
}

/*
==================
BotCreateWayPoint
==================
*/
pub fn BotCreateWayPoint(name: &CStr, origin: &vec3_t, areanum: c_int, g: &mut Game) -> Idx {
    let waypointmins: vec3_t = [-8.0, -8.0, -8.0];
    let waypointmaxs: vec3_t = [8.0, 8.0, 8.0];

    let Some(i) = g.ai.botai_freewaypoints.get() else {
        botai_print!(PRT_WARNING, c"BotCreateWayPoint: Out of waypoints\n");
        return Idx::NONE;
    };
    let wp = &mut g.ai.botai_waypoints[i];
    g.ai.botai_freewaypoints = wp.next;

    Q_strncpyz(&mut wp.name, name);
    VectorCopy(origin, &mut wp.goal.origin);
    VectorCopy(&waypointmins, &mut wp.goal.mins);
    VectorCopy(&waypointmaxs, &mut wp.goal.maxs);
    wp.goal.areanum = areanum;
    wp.next = Idx::NONE;
    wp.prev = Idx::NONE;
    Idx::some(i)
}

/// Waypoint `i` of the game's botai_waypoints.
pub fn waypoint(i: Idx, g: &mut Game) -> &mut bot_waypoint_t {
    &mut g.ai.botai_waypoints[i.get().expect("a NULL waypoint")]
}

/*
==================
BotFindWayPoint
==================
*/
pub fn BotFindWayPoint(waypoints: Idx, name: &CStr, g: &mut Game) -> Idx {
    let mut wp = waypoints;
    while wp.is_some() {
        if Q_stricmp(&cstr(&waypoint(wp, g).name), name) == 0 {
            return wp;
        }
        wp = waypoint(wp, g).next;
    }
    Idx::NONE
}

/*
==================
BotFreeWaypoints
==================
*/
pub fn BotFreeWaypoints(mut wp: Idx, g: &mut Game) {
    while wp.is_some() {
        let nextwp = waypoint(wp, g).next;
        waypoint(wp, g).next = g.ai.botai_freewaypoints;
        g.ai.botai_freewaypoints = wp;
        wp = nextwp;
    }
}

/*
==================
BotInitWaypoints
==================
*/
pub fn BotInitWaypoints(g: &mut Game) {
    g.ai.botai_freewaypoints = Idx::NONE;
    for i in 0..MAX_WAYPOINTS {
        g.ai.botai_waypoints[i].next = g.ai.botai_freewaypoints;
        g.ai.botai_freewaypoints = Idx::some(i);
    }
}

/*
==================
TeamPlayIsOn
==================
*/
pub fn TeamPlayIsOn(g: &mut Game) -> c_int {
    (g.ai.gametype >= GT_TEAM) as c_int
}

/*
==================
BotAggression
==================
*/
pub fn BotAggression(bs: usize, g: &mut Game) -> f32 {
    let inv = |i: c_int| g.bsr(bs).inventory[i as usize];
    //if the bot has quad
    if inv(INVENTORY_QUAD) != 0 {
        //if the bot is not holding the gauntlet or the enemy is really nearby
        if g.bsr(bs).weaponnum != WP_GAUNTLET || inv(ENEMY_HORIZONTAL_DIST) < 80 {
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
#[cfg_attr(not(missionpack), allow(dead_code))] // MISSIONPACK code uses it
pub fn BotFeelingBad(bs: usize, g: &mut Game) -> f32 {
    if g.bsr(bs).weaponnum == WP_GAUNTLET {
        return 100.0;
    }
    if g.bsr(bs).inventory[INVENTORY_HEALTH as usize] < 40 {
        return 100.0;
    }
    if g.bsr(bs).weaponnum == WP_MACHINEGUN {
        return 90.0;
    }
    if g.bsr(bs).inventory[INVENTORY_HEALTH as usize] < 60 {
        return 80.0;
    }
    0.0
}

/*
==================
BotWantsToRetreat
==================
*/
pub fn BotWantsToRetreat(bs: usize, g: &mut Game) -> c_int {
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();

    if g.ai.gametype == GT_CTF {
        //always retreat when carrying a CTF flag
        if BotCTFCarryingFlag(bs, g) != 0 {
            return qtrue as c_int;
        }
    } else {
        #[cfg(missionpack)]
        if g.ai.gametype == GT_1FCTF {
            //if carrying the flag then always retreat
            if Bot1FCTFCarryingFlag(bs, g) != 0 {
                return qtrue as c_int;
            }
        } else if g.ai.gametype == GT_OBELISK {
            //the bots should be dedicated to attacking the enemy obelisk
            if g.bsr(bs).ltgtype == LTG_ATTACKENEMYBASE {
                if g.bsr(bs).enemy != g.ai.redobelisk.entitynum || g.bsr(bs).enemy != g.ai.blueobelisk.entitynum {
                    return qtrue as c_int;
                }
            }
            if BotFeelingBad(bs, g) > 50.0 {
                return qtrue as c_int;
            }
            return qfalse as c_int;
        } else if g.ai.gametype == GT_HARVESTER {
            //if carrying cubes then always retreat
            if BotHarvesterCarryingCubes(bs, g) != 0 {
                return qtrue as c_int;
            }
        }
    }
    //
    if g.bsr(bs).enemy >= 0 {
        //if the enemy is carrying a flag
        BotEntityInfo(g.bsr(bs).enemy, &mut entinfo);
        if EntityCarriesFlag(&entinfo) != 0 {
            return qfalse as c_int;
        }
    }
    //if the bot is getting the flag
    if g.bsr(bs).ltgtype == LTG_GETFLAG {
        return qtrue as c_int;
    }
    //
    if BotAggression(bs, g) < 50.0 {
        return qtrue as c_int;
    }
    qfalse as c_int
}

/*
==================
BotWantsToChase
==================
*/
pub fn BotWantsToChase(bs: usize, g: &mut Game) -> c_int {
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();

    if g.ai.gametype == GT_CTF {
        //never chase when carrying a CTF flag
        if BotCTFCarryingFlag(bs, g) != 0 {
            return qfalse as c_int;
        }
        //always chase if the enemy is carrying a flag
        BotEntityInfo(g.bsr(bs).enemy, &mut entinfo);
        if EntityCarriesFlag(&entinfo) != 0 {
            return qtrue as c_int;
        }
    } else {
        #[cfg(missionpack)]
        if g.ai.gametype == GT_1FCTF {
            //never chase if carrying the flag
            if Bot1FCTFCarryingFlag(bs, g) != 0 {
                return qfalse as c_int;
            }
            //always chase if the enemy is carrying a flag
            BotEntityInfo(g.bsr(bs).enemy, &mut entinfo);
            if EntityCarriesFlag(&entinfo) != 0 {
                return qtrue as c_int;
            }
        } else if g.ai.gametype == GT_OBELISK {
            //the bots should be dedicated to attacking the enemy obelisk
            if g.bsr(bs).ltgtype == LTG_ATTACKENEMYBASE {
                if g.bsr(bs).enemy != g.ai.redobelisk.entitynum || g.bsr(bs).enemy != g.ai.blueobelisk.entitynum {
                    return qfalse as c_int;
                }
            }
        } else if g.ai.gametype == GT_HARVESTER {
            //never chase if carrying cubes
            if BotHarvesterCarryingCubes(bs, g) != 0 {
                return qfalse as c_int;
            }
        }
    }
    //if the bot is getting the flag
    if g.bsr(bs).ltgtype == LTG_GETFLAG {
        return qfalse as c_int;
    }
    //
    if BotAggression(bs, g) > 50.0 {
        return qtrue as c_int;
    }
    qfalse as c_int
}

/*
==================
BotCanAndWantsToRocketJump
==================
*/
pub fn BotCanAndWantsToRocketJump(bs: usize, g: &mut Game) -> c_int {
    let rocketjumper: f32;

    //if rocket jumping is disabled
    if g.cv.bot_rocketjump.integer == 0 {
        return qfalse as c_int;
    }
    //if no rocket launcher
    if g.bsr(bs).inventory[INVENTORY_ROCKETLAUNCHER as usize] <= 0 {
        return qfalse as c_int;
    }
    //if low on rockets
    if g.bsr(bs).inventory[INVENTORY_ROCKETS as usize] < 3 {
        return qfalse as c_int;
    }
    //never rocket jump with the Quad
    if g.bsr(bs).inventory[INVENTORY_QUAD as usize] != 0 {
        return qfalse as c_int;
    }
    //if low on health
    if g.bsr(bs).inventory[INVENTORY_HEALTH as usize] < 60 {
        return qfalse as c_int;
    }
    //if not full health
    if g.bsr(bs).inventory[INVENTORY_HEALTH as usize] < 90 {
        //if the bot has insufficient armor
        if g.bsr(bs).inventory[INVENTORY_ARMOR as usize] < 40 {
            return qfalse as c_int;
        }
    }
    rocketjumper = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_WEAPONJUMPING, 0.0, 1.0);
    if rocketjumper < 0.5 {
        return qfalse as c_int;
    }
    qtrue as c_int
}

/*
==================
BotHasPersistantPowerupAndWeapon
==================
*/
pub fn BotHasPersistantPowerupAndWeapon(bs: usize, g: &mut Game) -> c_int {
    let inv = |i: c_int| g.bsr(bs).inventory[i as usize];
    #[cfg(missionpack)]
    {
        // if the bot does not have a persistant powerup
        if inv(INVENTORY_SCOUT) == 0
            && inv(INVENTORY_GUARD) == 0
            && inv(INVENTORY_DOUBLER) == 0
            && inv(INVENTORY_AMMOREGEN) == 0
        {
            return qfalse as c_int;
        }
    }
    //if the bot is very low on health
    if inv(INVENTORY_HEALTH) < 60 {
        return qfalse as c_int;
    }
    //if the bot is low on health
    if inv(INVENTORY_HEALTH) < 80 {
        //if the bot has insufficient armor
        if inv(INVENTORY_ARMOR) < 40 {
            return qfalse as c_int;
        }
    }
    //if the bot can use the bfg
    if inv(INVENTORY_BFG10K) > 0 && inv(INVENTORY_BFGAMMO) > 7 {
        return qtrue as c_int;
    }
    //if the bot can use the railgun
    if inv(INVENTORY_RAILGUN) > 0 && inv(INVENTORY_SLUGS) > 5 {
        return qtrue as c_int;
    }
    //if the bot can use the lightning gun
    if inv(INVENTORY_LIGHTNING) > 0 && inv(INVENTORY_LIGHTNINGAMMO) > 50 {
        return qtrue as c_int;
    }
    //if the bot can use the rocketlauncher
    if inv(INVENTORY_ROCKETLAUNCHER) > 0 && inv(INVENTORY_ROCKETS) > 5 {
        return qtrue as c_int;
    }
    //
    if inv(INVENTORY_NAILGUN) > 0 && inv(INVENTORY_NAILS) > 5 {
        return qtrue as c_int;
    }
    //
    if inv(INVENTORY_PROXLAUNCHER) > 0 && inv(INVENTORY_MINES) > 5 {
        return qtrue as c_int;
    }
    //
    if inv(INVENTORY_CHAINGUN) > 0 && inv(INVENTORY_BELT) > 40 {
        return qtrue as c_int;
    }
    //if the bot can use the plasmagun
    if inv(INVENTORY_PLASMAGUN) > 0 && inv(INVENTORY_CELLS) > 20 {
        return qtrue as c_int;
    }
    qfalse as c_int
}

/*
==================
BotGoCamp
==================
*/
pub fn BotGoCamp(bs: usize, goal: &bot_goal_t, g: &mut Game) {
    let camper: f32;

    g.bs(bs).decisionmaker = g.bsr(bs).client;
    //set message time to zero so bot will NOT show any message
    g.bs(bs).teammessage_time = 0.0;
    //set the ltg type
    g.bs(bs).ltgtype = LTG_CAMP;
    //set the team goal
    g.bs(bs).teamgoal = *goal;
    //get the team goal time
    camper = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_CAMPER, 0.0, 1.0);
    if camper > 0.99 {
        g.bs(bs).teamgoal_time = FloatTime(g) + 99999.0;
    } else {
        g.bs(bs).teamgoal_time = FloatTime(g) + 120.0 + 180.0 * camper + random() * 15.0;
    }
    //set the last time the bot started camping
    g.bs(bs).camp_time = FloatTime(g);
    //the teammate that requested the camping
    g.bs(bs).teammate = 0;
    //do NOT type arrive message
    g.bs(bs).arrive_time = 1.0;
}

/*
==================
BotWantsToCamp
==================
*/
pub fn BotWantsToCamp(bs: usize, g: &mut Game) -> c_int {
    let camper: f32;
    let mut cs: c_int;
    let mut traveltime: c_int;
    let mut besttraveltime: c_int;
    let mut goal: bot_goal_t = q3zero::zeroed();
    let mut bestgoal: bot_goal_t = q3zero::zeroed();

    camper = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_CAMPER, 0.0, 1.0);
    if camper < 0.1 {
        return qfalse as c_int;
    }
    //if the bot has a team goal
    if g.bsr(bs).ltgtype == LTG_TEAMHELP
        || g.bsr(bs).ltgtype == LTG_TEAMACCOMPANY
        || g.bsr(bs).ltgtype == LTG_DEFENDKEYAREA
        || g.bsr(bs).ltgtype == LTG_GETFLAG
        || g.bsr(bs).ltgtype == LTG_RUSHBASE
        || g.bsr(bs).ltgtype == LTG_CAMP
        || g.bsr(bs).ltgtype == LTG_CAMPORDER
        || g.bsr(bs).ltgtype == LTG_PATROL
    {
        return qfalse as c_int;
    }
    //if camped recently
    if g.bsr(bs).camp_time > FloatTime(g) - 60.0 + 300.0 * (1.0 - camper) {
        return qfalse as c_int;
    }
    //
    if random() > camper {
        g.bs(bs).camp_time = FloatTime(g);
        return qfalse as c_int;
    }
    //if the bot isn't healthy anough
    if BotAggression(bs, g) < 50.0 {
        return qfalse as c_int;
    }
    //the bot should have at least have the rocket launcher, the railgun or the bfg10k with some ammo
    // (the C indexes the inventory with `INVENTORY_ROCKETS < 10`, which is 0)
    if (g.bsr(bs).inventory[INVENTORY_ROCKETLAUNCHER as usize] <= 0
        || g.bsr(bs).inventory[(INVENTORY_ROCKETS < 10) as usize] != 0)
        && (g.bsr(bs).inventory[INVENTORY_RAILGUN as usize] <= 0 || g.bsr(bs).inventory[INVENTORY_SLUGS as usize] < 10)
        && (g.bsr(bs).inventory[INVENTORY_BFG10K as usize] <= 0 || g.bsr(bs).inventory[INVENTORY_BFGAMMO as usize] < 10)
    {
        return qfalse as c_int;
    }
    //find the closest camp spot
    besttraveltime = 99999;
    cs = trap_BotGetNextCampSpotGoal(0, &mut goal, g);
    while cs != 0 {
        traveltime = trap_AAS_AreaTravelTimeToGoalArea(g.bsr(bs).areanum, &g.bsr(bs).origin, goal.areanum, TFL_DEFAULT);
        if traveltime != 0 && traveltime < besttraveltime {
            besttraveltime = traveltime;
            bestgoal = goal;
        }
        cs = trap_BotGetNextCampSpotGoal(cs, &mut goal, g);
    }
    if besttraveltime > 150 {
        return qfalse as c_int;
    }
    //ok found a camp spot, go camp there
    BotGoCamp(bs, &mut bestgoal, g);
    g.bs(bs).ordered = qfalse as c_int;
    //
    qtrue as c_int
}

/*
==================
BotDontAvoid
==================
*/
pub fn BotDontAvoid(bs: usize, itemname: &CStr, g: &mut Game) {
    let mut goal: bot_goal_t = q3zero::zeroed();
    let mut num: c_int;

    num = trap_BotGetLevelItemGoal(-1, itemname, &mut goal, g);
    while num >= 0 {
        trap_BotRemoveFromAvoidGoals(g.bsr(bs).gs, goal.number);
        num = trap_BotGetLevelItemGoal(num, itemname, &mut goal, g);
    }
}

/*
==================
BotGoForPowerups
==================
*/
pub fn BotGoForPowerups(bs: usize, g: &mut Game) {
    //don't avoid any of the powerups anymore
    BotDontAvoid(bs, c"Quad Damage", g);
    BotDontAvoid(bs, c"Regeneration", g);
    BotDontAvoid(bs, c"Battle Suit", g);
    BotDontAvoid(bs, c"Speed", g);
    BotDontAvoid(bs, c"Invisibility", g);
    //BotDontAvoid(bs, "Flight", g);
    //reset the long term goal time so the bot will go for the powerup
    //NOTE: the long term goal type doesn't change
    g.bs(bs).ltg_time = 0.0;
}

/*
==================
BotRoamGoal
==================
*/
pub fn BotRoamGoal(bs: usize, goal: &mut vec3_t, g: &mut Game) {
    let mut pc: c_int;
    let mut i: c_int;
    let mut len: f32;
    let mut rnd: f32;
    let mut dir: vec3_t = [0.0; 3];
    let mut bestorg: vec3_t = [0.0; 3];
    let mut belowbestorg: vec3_t = [0.0; 3];
    let mut trace: bsp_trace_t = q3zero::zeroed();

    i = 0;
    while i < 10 {
        //start at the bot origin
        VectorCopy(&g.bsr(bs).origin, &mut bestorg);
        rnd = random();
        if rnd > 0.25 {
            //add a random value to the x-coordinate
            if random() < 0.5 {
                bestorg[0] -= 800.0 * random() + 100.0;
            } else {
                bestorg[0] += 800.0 * random() + 100.0;
            }
        }
        if rnd < 0.75 {
            //add a random value to the y-coordinate
            if random() < 0.5 {
                bestorg[1] -= 800.0 * random() + 100.0;
            } else {
                bestorg[1] += 800.0 * random() + 100.0;
            }
        }
        //add a random value to the z-coordinate (NOTE: 48 = maxjump?)
        bestorg[2] += (2 * 48) as f32 * crandom();
        //trace a line from the origin to the roam target
        let bs_origin = g.bsr(bs).origin;
        BotAI_Trace(
            &mut trace,
            &bs_origin,
            &vec3_origin,
            &vec3_origin,
            &bestorg,
            g.bsr(bs).entitynum,
            MASK_SOLID,
                    g,
        );
        //direction and length towards the roam target
        VectorSubtract(&trace.endpos, &g.bsr(bs).origin, &mut dir);
        len = VectorNormalize(&mut dir);
        //if the roam target is far away anough
        if len > 200.0 {
            //the roam target is in the given direction before walls
            VectorScale(&dir.clone(), len * trace.fraction - 40.0, &mut dir);
            VectorAdd(&g.bsr(bs).origin, &dir, &mut bestorg);
            //get the coordinates of the floor below the roam target
            belowbestorg[0] = bestorg[0];
            belowbestorg[1] = bestorg[1];
            belowbestorg[2] = bestorg[2] - 800.0;
            BotAI_Trace(
                &mut trace,
                &bestorg,
                &vec3_origin,
                &vec3_origin,
                &belowbestorg,
                g.bsr(bs).entitynum,
                MASK_SOLID,
                    g,
            );
            //
            if trace.startsolid == 0 {
                trace.endpos[2] += 1.0;
                pc = trap_PointContents(&trace.endpos, g.bsr(bs).entitynum, g);
                if pc & (CONTENTS_LAVA | CONTENTS_SLIME) == 0 {
                    VectorCopy(&bestorg, goal);
                    return;
                }
            }
        }
        i += 1;
    }
    VectorCopy(&bestorg, goal);
}

/*
==================
BotAttackMove
==================
*/
pub fn BotAttackMove(bs: usize, tfl: c_int, g: &mut Game) -> bot_moveresult_t {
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
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    let mut moveresult: bot_moveresult_t = q3zero::zeroed();
    // found in the C: the chase goal's iteminfo, number and flags are left
    // uninitialised; zeros here
    let mut goal: bot_goal_t = q3zero::zeroed();

    attackentity = g.bsr(bs).enemy;
    //
    if g.bsr(bs).attackchase_time > FloatTime(g) {
        //create the chase goal
        goal.entitynum = attackentity;
        goal.areanum = g.bsr(bs).lastenemyareanum;
        VectorCopy(&g.bsr(bs).lastenemyorigin, &mut goal.origin);
        VectorSet(&mut goal.mins, -8.0, -8.0, -8.0);
        VectorSet(&mut goal.maxs, 8.0, 8.0, 8.0);
        //initialize the movement state
        BotSetupForMovement(bs, g);
        //move towards the goal
        trap_BotMoveToGoal(&mut moveresult, g.bsr(bs).ms, &goal, tfl, g);
        return moveresult;
    }
    //
    //
    attack_skill = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_ATTACK_SKILL, 0.0, 1.0);
    jumper = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_JUMPER, 0.0, 1.0);
    croucher = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_CROUCHER, 0.0, 1.0);
    //if the bot is really stupid
    if attack_skill < 0.2 {
        return moveresult;
    }
    //initialize the movement state
    BotSetupForMovement(bs, g);
    //get the enemy entity info
    BotEntityInfo(attackentity, &mut entinfo);
    //direction towards the enemy
    VectorSubtract(&entinfo.origin, &g.bsr(bs).origin, &mut forward);
    //the distance towards the enemy
    dist = VectorNormalize(&mut forward);
    VectorNegate(&forward, &mut backward);
    //walk, crouch or jump
    movetype = MOVE_WALK;
    //
    if g.bsr(bs).attackcrouch_time < FloatTime(g) - 1.0 {
        if random() < jumper {
            movetype = MOVE_JUMP;
        }
        //wait at least one second before crouching again
        else if g.bsr(bs).attackcrouch_time < FloatTime(g) - 1.0 && random() < croucher {
            g.bs(bs).attackcrouch_time = FloatTime(g) + croucher * 5.0;
        }
    }
    if g.bsr(bs).attackcrouch_time > FloatTime(g) {
        movetype = MOVE_CROUCH;
    }
    //if the bot should jump
    if movetype == MOVE_JUMP {
        //if jumped last frame
        if g.bsr(bs).attackjump_time > FloatTime(g) {
            movetype = MOVE_WALK;
        } else {
            g.bs(bs).attackjump_time = FloatTime(g) + 1.0;
        }
    }
    if g.bsr(bs).cur_ps.weapon == WP_GAUNTLET {
        attack_dist = 0.0;
        attack_range = 0.0;
    } else {
        attack_dist = IDEAL_ATTACKDIST as f32;
        attack_range = 40.0;
    }
    //if the bot is stupid
    if attack_skill <= 0.4 {
        //just walk to or away from the enemy
        if dist > attack_dist + attack_range {
            if trap_BotMoveInDirection(g.bsr(bs).ms, &forward, 400.0, movetype, g) != 0 {
                return moveresult;
            }
        }
        if dist < attack_dist - attack_range {
            if trap_BotMoveInDirection(g.bsr(bs).ms, &backward, 400.0, movetype, g) != 0 {
                return moveresult;
            }
        }
        return moveresult;
    }
    //increase the strafe time
    g.bs(bs).attackstrafe_time += g.bsr(bs).thinktime;
    //get the strafe change time
    strafechange_time = 0.4 + (1.0 - attack_skill) * 0.2;
    if attack_skill > 0.7 {
        strafechange_time += crandom() * 0.2;
    }
    //if the strafe direction should be changed
    if g.bsr(bs).attackstrafe_time > strafechange_time {
        //some magic number :)
        if random() > 0.935 {
            //flip the strafe direction
            g.bs(bs).flags ^= BFL_STRAFERIGHT;
            g.bs(bs).attackstrafe_time = 0.0;
        }
    }
    //
    i = 0;
    while i < 2 {
        hordir[0] = forward[0];
        hordir[1] = forward[1];
        hordir[2] = 0.0;
        VectorNormalize(&mut hordir);
        //get the sideward vector
        CrossProduct(&hordir, &up, &mut sideward);
        //reverse the vector depending on the strafe direction
        if g.bsr(bs).flags & BFL_STRAFERIGHT != 0 {
            VectorNegate(&sideward.clone(), &mut sideward);
        }
        //randomly go back a little
        if random() > 0.9 {
            VectorAdd(&sideward.clone(), &backward, &mut sideward);
        } else {
            //walk forward or backward to get at the ideal attack distance
            if dist > attack_dist + attack_range {
                VectorAdd(&sideward.clone(), &forward, &mut sideward);
            } else if dist < attack_dist - attack_range {
                VectorAdd(&sideward.clone(), &backward, &mut sideward);
            }
        }
        //perform the movement
        if trap_BotMoveInDirection(g.bsr(bs).ms, &sideward, 400.0, movetype, g) != 0 {
            return moveresult;
        }
        //movement failed, flip the strafe direction
        g.bs(bs).flags ^= BFL_STRAFERIGHT;
        g.bs(bs).attackstrafe_time = 0.0;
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
pub fn BotSameTeam(bs: usize, entnum: c_int, g: &mut Game) -> c_int {
    let mut info1: [c_char; 1024] = [0; 1024];
    let mut info2: [c_char; 1024] = [0; 1024];

    if g.bsr(bs).client < 0 || g.bsr(bs).client >= MAX_CLIENTS {
        //BotAI_Print(PRT_ERROR, "BotSameTeam: client out of range\n");
        return qfalse as c_int;
    }
    if entnum < 0 || entnum >= MAX_CLIENTS {
        //BotAI_Print(PRT_ERROR, "BotSameTeam: client out of range\n");
        return qfalse as c_int;
    }
    if g.ai.gametype >= GT_TEAM {
        trap_GetConfigstring(CS_PLAYERS + g.bsr(bs).client, &mut info1);
        trap_GetConfigstring(CS_PLAYERS + entnum, &mut info2);
        //
        if atoi(&Info_ValueForKey(&cstr(&info1), c"t")) == atoi(&Info_ValueForKey(&cstr(&info2), c"t")) {
            return qtrue as c_int;
        }
    }
    qfalse as c_int
}

/*
==================
InFieldOfVision
==================
*/
pub fn InFieldOfVision(viewangles: &vec3_t, fov: f32, angles: &mut vec3_t) -> qboolean {
    let mut i: usize;
    let mut diff: f32;
    let mut angle: f32;

    i = 0;
    while i < 2 {
        angle = AngleMod(viewangles[i]);
        angles[i] = AngleMod(angles[i]);
        diff = angles[i] - angle;
        if angles[i] > angle {
            if diff > 180.0 {
                diff -= 360.0;
            }
        } else if diff < -180.0 {
            diff += 360.0;
        }
        if diff > 0.0 {
            if diff > fov * 0.5 {
                return qfalse;
            }
        } else if diff < -fov * 0.5 {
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
pub fn BotEntityVisible(viewer: c_int, eye: &vec3_t, viewangles: &vec3_t, fov: f32, ent: c_int, g: &mut Game) -> f32 {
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
    let mut trace: bsp_trace_t = q3zero::zeroed();
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    let mut dir: vec3_t = [0.0; 3];
    let mut entangles: vec3_t = [0.0; 3];
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut middle: vec3_t = [0.0; 3];

    //calculate middle of bounding box
    BotEntityInfo(ent, &mut entinfo);
    VectorAdd(&entinfo.mins, &entinfo.maxs, &mut middle);
    // (a double 0.5 in the C: the product is exact either way)
    VectorScale(&middle.clone(), 0.5, &mut middle);
    VectorAdd(&entinfo.origin, &middle.clone(), &mut middle);
    //check if entity is within field of vision
    VectorSubtract(&middle, eye, &mut dir);
    vectoangles(&dir, &mut entangles);
    if InFieldOfVision(viewangles, fov, &mut entangles) == 0 {
        return 0.0;
    }
    //
    pc = trap_AAS_PointContents(eye, g);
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
        VectorCopy(eye, &mut start);
        VectorCopy(&middle, &mut end);
        //if the entity is in water, lava or slime
        if trap_AAS_PointContents(&middle, g) & (CONTENTS_LAVA | CONTENTS_SLIME | CONTENTS_WATER) != 0 {
            contents_mask |= CONTENTS_LAVA | CONTENTS_SLIME | CONTENTS_WATER;
        }
        //if eye is in water, lava or slime
        if inwater != 0 {
            if contents_mask & (CONTENTS_LAVA | CONTENTS_SLIME | CONTENTS_WATER) == 0 {
                passent = ent;
                hitent = viewer;
                VectorCopy(&middle, &mut start);
                VectorCopy(eye, &mut end);
            }
            contents_mask ^= CONTENTS_LAVA | CONTENTS_SLIME | CONTENTS_WATER;
        }
        //trace from start to end
        BotAI_Trace(&mut trace, &start, &vec3_origin, &vec3_origin, &end, passent, contents_mask, g);
        //if water was hit
        waterfactor = 1.0;
        if trace.contents & (CONTENTS_LAVA | CONTENTS_SLIME | CONTENTS_WATER) != 0 {
            //if the water surface is translucent
            {
                //trace through the water
                contents_mask &= !(CONTENTS_LAVA | CONTENTS_SLIME | CONTENTS_WATER);
                let start = trace.endpos;
                BotAI_Trace(&mut trace, &start, &vec3_origin, &vec3_origin, &end, passent, contents_mask, g);
                waterfactor = 0.5;
            }
        }
        //if a full trace or the hitent was hit
        if trace.fraction >= 1.0 || trace.ent == hitent {
            //check for fog, assuming there's only one fog brush where
            //either the viewer or the entity is in or both are in
            otherinfog = trap_AAS_PointContents(&middle, g) & CONTENTS_FOG;
            if infog != 0 && otherinfog != 0 {
                VectorSubtract(&trace.endpos, eye, &mut dir);
                squaredfogdist = VectorLengthSquared(&dir);
            } else if infog != 0 {
                VectorCopy(&trace.endpos, &mut start);
                BotAI_Trace(&mut trace, &start, &vec3_origin, &vec3_origin, eye, viewer, CONTENTS_FOG, g);
                VectorSubtract(eye, &trace.endpos, &mut dir);
                squaredfogdist = VectorLengthSquared(&dir);
            } else if otherinfog != 0 {
                VectorCopy(&trace.endpos, &mut end);
                BotAI_Trace(&mut trace, eye, &vec3_origin, &vec3_origin, &end, viewer, CONTENTS_FOG, g);
                VectorSubtract(&end, &trace.endpos, &mut dir);
                squaredfogdist = VectorLengthSquared(&dir);
            } else {
                //if the entity and the viewer are not in fog assume there's no fog in between
                squaredfogdist = 0.0;
            }
            //decrease visibility with the view distance through fog
            let f = squaredfogdist * 0.001;
            vis = 1.0 / if f < 1.0 { 1.0 } else { f };
            //if entering water visibility is reduced
            vis *= waterfactor;
            //
            if vis > bestvis {
                bestvis = vis;
            }
            //if pretty much no fog
            if bestvis >= 0.95 {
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
pub fn BotFindEnemy(bs: usize, curenemy: c_int, g: &mut Game) -> c_int {
    let mut i: c_int;
    let healthdecrease: c_int;
    let mut f: f32;
    let alertness: f32;
    let easyfragger: f32;
    let mut vis: f32;
    let mut squaredist: f32;
    let cursquaredist: f32;
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    let mut curenemyinfo: aas_entityinfo_t = q3zero::zeroed();
    let mut dir: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];

    alertness = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_ALERTNESS, 0.0, 1.0);
    easyfragger = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_EASY_FRAGGER, 0.0, 1.0);
    //check if the health decreased
    healthdecrease = (g.bsr(bs).lasthealth > g.bsr(bs).inventory[INVENTORY_HEALTH as usize]) as c_int;
    //remember the current health value
    g.bs(bs).lasthealth = g.bsr(bs).inventory[INVENTORY_HEALTH as usize];
    //
    if curenemy >= 0 {
        BotEntityInfo(curenemy, &mut curenemyinfo);
        if EntityCarriesFlag(&curenemyinfo) != 0 {
            return qfalse as c_int;
        }
        VectorSubtract(&curenemyinfo.origin, &g.bsr(bs).origin, &mut dir);
        cursquaredist = VectorLengthSquared(&dir);
    } else {
        cursquaredist = 0.0;
    }
    #[cfg(missionpack)]
    if g.ai.gametype == GT_OBELISK {
        let mut target: vec3_t = [0.0; 3];
        let goal: bot_goal_t;
        let mut trace: bsp_trace_t = q3zero::zeroed();

        if BotTeam(bs, g) == TEAM_RED {
            goal = g.ai.blueobelisk;
        } else {
            goal = g.ai.redobelisk;
        }
        //if the obelisk is visible
        VectorCopy(&goal.origin, &mut target);
        target[2] += 1.0;
        let eye = g.bsr(bs).eye;
        BotAI_Trace(&mut trace, &eye, &vec3_origin, &vec3_origin, &target, g.bsr(bs).client, CONTENTS_SOLID, g);
        if trace.fraction >= 1.0 || trace.ent == goal.entitynum {
            if goal.entitynum == g.bsr(bs).enemy {
                return qfalse as c_int;
            }
            g.bs(bs).enemy = goal.entitynum;
            g.bs(bs).enemysight_time = FloatTime(g);
            g.bs(bs).enemysuicide = qfalse as c_int;
            g.bs(bs).enemydeath_time = 0.0;
            g.bs(bs).enemyvisible_time = FloatTime(g);
            return qtrue as c_int;
        }
    }
    //
    i = 0;
    while i < g.ai.maxclients && i < MAX_CLIENTS {
        // (the C's for loop: continue goes to i++)
        let ii = i;
        i += 1;
        let i = ii;

        if i == g.bsr(bs).client {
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
        if EntityIsDead(&entinfo, g) != 0 || entinfo.number == g.bsr(bs).entitynum {
            continue;
        }
        //if the enemy is invisible and not shooting
        if EntityIsInvisible(&entinfo) != 0 && EntityIsShooting(&entinfo) == 0 {
            continue;
        }
        //if not an easy fragger don't shoot at chatting players
        if easyfragger < 0.5 && EntityIsChatting(&entinfo) != 0 {
            continue;
        }
        //
        if g.ai.lastteleport_time > FloatTime(g) - 3.0 {
            VectorSubtract(&entinfo.origin, &g.ai.lastteleport_origin, &mut dir);
            if VectorLengthSquared(&dir) < (70 * 70) as f32 {
                continue;
            }
        }
        //calculate the distance towards the enemy
        VectorSubtract(&entinfo.origin, &g.bsr(bs).origin, &mut dir);
        squaredist = VectorLengthSquared(&dir);
        //if this entity is not carrying a flag
        if EntityCarriesFlag(&entinfo) == 0 {
            //if this enemy is further away than the current one
            if curenemy >= 0 && squaredist > cursquaredist {
                continue;
            }
        } //end if
          //if the bot has no
        let maxdist = 900.0 + alertness * 4000.0;
        if squaredist > maxdist * maxdist {
            continue;
        }
        //if on the same team
        if BotSameTeam(bs, i, g) != 0 {
            continue;
        }
        //if the bot's health decreased or the enemy is shooting
        if curenemy < 0 && (healthdecrease != 0 || EntityIsShooting(&entinfo) != 0) {
            f = 360.0;
        } else {
            let sq = if squaredist > (810 * 810) as f32 { (810 * 810) as f32 } else { squaredist };
            f = (90 + 90) as f32 - (90.0 - sq / (810 * 9) as f32);
        }
        //check if the enemy is visible
        vis = bot_entity_visible(bs, f, i, g);
        if vis <= 0.0 {
            continue;
        }
        //if the enemy is quite far away, not shooting and the bot is not damaged
        if curenemy < 0 && squaredist > (100 * 100) as f32 && healthdecrease == 0 && EntityIsShooting(&entinfo) == 0 {
            //check if we can avoid this enemy
            VectorSubtract(&g.bsr(bs).origin, &entinfo.origin, &mut dir);
            vectoangles(&dir, &mut angles);
            //if the bot isn't in the fov of the enemy
            if InFieldOfVision(&mut entinfo.angles, 90.0, &mut angles) == 0 {
                //update some stuff for this enemy
                BotUpdateBattleInventory(bs, i, g);
                //if the bot doesn't really want to fight
                if BotWantsToRetreat(bs, g) != 0 {
                    continue;
                }
            }
        }
        //found an enemy
        g.bs(bs).enemy = entinfo.number;
        if curenemy >= 0 {
            g.bs(bs).enemysight_time = FloatTime(g) - 2.0;
        } else {
            g.bs(bs).enemysight_time = FloatTime(g);
        }
        g.bs(bs).enemysuicide = qfalse as c_int;
        g.bs(bs).enemydeath_time = 0.0;
        g.bs(bs).enemyvisible_time = FloatTime(g);
        return qtrue as c_int;
    }
    qfalse as c_int
}

/*
==================
BotTeamFlagCarrierVisible
==================
*/
pub fn BotTeamFlagCarrierVisible(bs: usize, g: &mut Game) -> c_int {
    let mut i: c_int;
    let mut vis: f32;
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();

    i = 0;
    while i < g.ai.maxclients && i < MAX_CLIENTS {
        let ii = i;
        i += 1;
        let i = ii;
        if i == g.bsr(bs).client {
            continue;
        }
        //
        BotEntityInfo(i, &mut entinfo);
        //if this player is active
        if entinfo.valid == 0 {
            continue;
        }
        //if this player is carrying a flag
        if EntityCarriesFlag(&entinfo) == 0 {
            continue;
        }
        //if the flag carrier is not on the same team
        if BotSameTeam(bs, i, g) == 0 {
            continue;
        }
        //if the flag carrier is not visible
        vis = bot_entity_visible(bs, 360.0, i, g);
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
#[cfg_attr(not(missionpack), allow(dead_code))] // MISSIONPACK code uses it
pub fn BotTeamFlagCarrier(bs: usize, g: &mut Game) -> c_int {
    let mut i: c_int;
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();

    i = 0;
    while i < g.ai.maxclients && i < MAX_CLIENTS {
        let ii = i;
        i += 1;
        let i = ii;
        if i == g.bsr(bs).client {
            continue;
        }
        //
        BotEntityInfo(i, &mut entinfo);
        //if this player is active
        if entinfo.valid == 0 {
            continue;
        }
        //if this player is carrying a flag
        if EntityCarriesFlag(&entinfo) == 0 {
            continue;
        }
        //if the flag carrier is not on the same team
        if BotSameTeam(bs, i, g) == 0 {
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
pub fn BotEnemyFlagCarrierVisible(bs: usize, g: &mut Game) -> c_int {
    let mut i: c_int;
    let mut vis: f32;
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();

    i = 0;
    while i < g.ai.maxclients && i < MAX_CLIENTS {
        let ii = i;
        i += 1;
        let i = ii;
        if i == g.bsr(bs).client {
            continue;
        }
        //
        BotEntityInfo(i, &mut entinfo);
        //if this player is active
        if entinfo.valid == 0 {
            continue;
        }
        //if this player is carrying a flag
        if EntityCarriesFlag(&entinfo) == 0 {
            continue;
        }
        //if the flag carrier is on the same team
        if BotSameTeam(bs, i, g) != 0 {
            continue;
        }
        //if the flag carrier is not visible
        vis = bot_entity_visible(bs, 360.0, i, g);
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
#[cfg_attr(not(missionpack), allow(dead_code))] // MISSIONPACK code uses it
pub fn BotVisibleTeamMatesAndEnemies(
    bs: usize,
    mut teammates: Option<&mut c_int>,
    mut enemies: Option<&mut c_int>,
    range: f32,
    g: &mut Game,
) {
    let mut i: c_int;
    let mut vis: f32;
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    let mut dir: vec3_t = [0.0; 3];

    if let Some(t) = teammates.as_deref_mut() {
        *t = 0;
    }
    if let Some(e) = enemies.as_deref_mut() {
        *e = 0;
    }
    i = 0;
    while i < g.ai.maxclients && i < MAX_CLIENTS {
        let ii = i;
        i += 1;
        let i = ii;
        if i == g.bsr(bs).client {
            continue;
        }
        //
        BotEntityInfo(i, &mut entinfo);
        //if this player is active
        if entinfo.valid == 0 {
            continue;
        }
        //if this player is carrying a flag
        if EntityCarriesFlag(&entinfo) == 0 {
            continue;
        }
        //if not within range
        VectorSubtract(&entinfo.origin, &g.bsr(bs).origin, &mut dir);
        if VectorLengthSquared(&dir) > range * range {
            continue;
        }
        //if the flag carrier is not visible
        vis = bot_entity_visible(bs, 360.0, i, g);
        if vis <= 0.0 {
            continue;
        }
        //if the flag carrier is on the same team
        if BotSameTeam(bs, i, g) != 0 {
            if let Some(t) = teammates.as_deref_mut() {
                *t = t.wrapping_add(1);
            }
        } else if let Some(e) = enemies.as_deref_mut() {
            *e = e.wrapping_add(1);
        }
    }
}

/*
==================
BotTeamCubeCarrierVisible
==================
*/
#[cfg(missionpack)]
pub fn BotTeamCubeCarrierVisible(bs: usize, g: &mut Game) -> c_int {
    let mut i: c_int;
    let mut vis: f32;
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();

    i = 0;
    while i < g.ai.maxclients && i < MAX_CLIENTS {
        let ii = i;
        i += 1;
        let i = ii;
        if i == g.bsr(bs).client {
            continue;
        }
        //
        BotEntityInfo(i, &mut entinfo);
        //if this player is active
        if entinfo.valid == 0 {
            continue;
        }
        //if this player is carrying a flag
        if EntityCarriesCubes(&mut entinfo, g) == 0 {
            continue;
        }
        //if the flag carrier is not on the same team
        if BotSameTeam(bs, i, g) == 0 {
            continue;
        }
        //if the flag carrier is not visible
        vis = bot_entity_visible(bs, 360.0, i, g);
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
pub fn BotEnemyCubeCarrierVisible(bs: usize, g: &mut Game) -> c_int {
    let mut i: c_int;
    let mut vis: f32;
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();

    i = 0;
    while i < g.ai.maxclients && i < MAX_CLIENTS {
        let ii = i;
        i += 1;
        let i = ii;
        if i == g.bsr(bs).client {
            continue;
        }
        //
        BotEntityInfo(i, &mut entinfo);
        //if this player is active
        if entinfo.valid == 0 {
            continue;
        }
        //if this player is carrying a flag
        if EntityCarriesCubes(&mut entinfo, g) == 0 {
            continue;
        }
        //if the flag carrier is on the same team
        if BotSameTeam(bs, i, g) != 0 {
            continue;
        }
        //if the flag carrier is not visible
        vis = bot_entity_visible(bs, 360.0, i, g);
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
pub fn BotAimAtEnemy(bs: usize, g: &mut Game) {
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
    let mins: vec3_t = [-4.0, -4.0, -4.0];
    let maxs: vec3_t = [4.0, 4.0, 4.0];
    let mut wi: weaponinfo_t = q3zero::zeroed();
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    // found in the C: the goal's iteminfo, number and flags are left
    // uninitialised; zeros here
    let mut goal: bot_goal_t = q3zero::zeroed();
    let mut trace: bsp_trace_t = q3zero::zeroed();
    let mut target: vec3_t = [0.0; 3];

    //if the bot has no enemy
    if g.bsr(bs).enemy < 0 {
        return;
    }
    //get the enemy entity information
    BotEntityInfo(g.bsr(bs).enemy, &mut entinfo);
    //if this is not a player (should be an obelisk)
    if g.bsr(bs).enemy >= MAX_CLIENTS {
        //if the obelisk is visible
        VectorCopy(&entinfo.origin, &mut target);
        // if attacking an obelisk
        #[cfg(missionpack)]
        if g.bsr(bs).enemy == g.ai.redobelisk.entitynum || g.bsr(bs).enemy == g.ai.blueobelisk.entitynum {
            target[2] += 32.0;
        }
        //aim at the obelisk
        VectorSubtract(&target, &g.bsr(bs).eye, &mut dir);
        vectoangles(&dir, &mut g.bs(bs).ideal_viewangles);
        //set the aim target before trying to attack
        VectorCopy(&target, &mut g.bs(bs).aimtarget);
        return;
    }
    //
    //BotAI_Print(PRT_MESSAGE, "client %d: aiming at client %d\n", bs->entitynum, bs->enemy);
    //
    aim_skill = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_AIM_SKILL, 0.0, 1.0);
    aim_accuracy = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_AIM_ACCURACY, 0.0, 1.0);
    //
    if aim_skill > 0.95 {
        //don't aim too early
        reactiontime = 0.5 * trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_REACTIONTIME, 0.0, 1.0);
        if g.bsr(bs).enemysight_time > FloatTime(g) - reactiontime {
            return;
        }
        if g.bsr(bs).teleport_time > FloatTime(g) - reactiontime {
            return;
        }
    }

    //get the weapon information
    trap_BotGetWeaponInfo(g.bsr(bs).ws, g.bsr(bs).weaponnum, &mut wi);
    //get the weapon specific aim accuracy and or aim skill
    if wi.number == WP_MACHINEGUN {
        aim_accuracy =
            trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_AIM_ACCURACY_MACHINEGUN, 0.0, 1.0);
    } else if wi.number == WP_SHOTGUN {
        aim_accuracy = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_AIM_ACCURACY_SHOTGUN, 0.0, 1.0);
    } else if wi.number == WP_GRENADE_LAUNCHER {
        aim_accuracy =
            trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_AIM_ACCURACY_GRENADELAUNCHER, 0.0, 1.0);
        aim_skill = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_AIM_SKILL_GRENADELAUNCHER, 0.0, 1.0);
    } else if wi.number == WP_ROCKET_LAUNCHER {
        aim_accuracy =
            trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_AIM_ACCURACY_ROCKETLAUNCHER, 0.0, 1.0);
        aim_skill = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_AIM_SKILL_ROCKETLAUNCHER, 0.0, 1.0);
    } else if wi.number == WP_LIGHTNING {
        aim_accuracy = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_AIM_ACCURACY_LIGHTNING, 0.0, 1.0);
    } else if wi.number == WP_RAILGUN {
        aim_accuracy = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_AIM_ACCURACY_RAILGUN, 0.0, 1.0);
    } else if wi.number == WP_PLASMAGUN {
        aim_accuracy = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_AIM_ACCURACY_PLASMAGUN, 0.0, 1.0);
        aim_skill = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_AIM_SKILL_PLASMAGUN, 0.0, 1.0);
    } else if wi.number == WP_BFG {
        aim_accuracy = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_AIM_ACCURACY_BFG10K, 0.0, 1.0);
        aim_skill = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_AIM_SKILL_BFG10K, 0.0, 1.0);
    }
    //
    if aim_accuracy <= 0.0 {
        aim_accuracy = 0.0001f32;
    }
    //get the enemy entity information
    BotEntityInfo(g.bsr(bs).enemy, &mut entinfo);
    //if the enemy is invisible then shoot crappy most of the time
    if EntityIsInvisible(&entinfo) != 0 {
        if random() > 0.1 {
            aim_accuracy *= 0.4f32;
        }
    }
    //
    VectorSubtract(&entinfo.origin, &entinfo.lastvisorigin, &mut enemyvelocity);
    VectorScale(&enemyvelocity.clone(), 1.0 / entinfo.update_time, &mut enemyvelocity);
    //enemy origin and velocity is remembered every 0.5 seconds
    if g.bsr(bs).enemyposition_time < FloatTime(g) {
        //
        g.bs(bs).enemyposition_time = FloatTime(g) + 0.5;
        VectorCopy(&enemyvelocity, &mut g.bs(bs).enemyvelocity);
        VectorCopy(&entinfo.origin, &mut g.bs(bs).enemyorigin);
    }
    //if not extremely skilled
    if aim_skill < 0.9 {
        VectorSubtract(&entinfo.origin, &g.bsr(bs).enemyorigin, &mut dir);
        //if the enemy moved a bit
        if VectorLengthSquared(&dir) > (48 * 48) as f32 {
            //if the enemy changed direction
            if DotProduct(&g.bsr(bs).enemyvelocity, &enemyvelocity) < 0.0 {
                //aim accuracy should be worse now
                aim_accuracy *= 0.7f32;
            }
        }
    }
    //check visibility of enemy
    enemyvisible =
        c_ftoi(bot_entity_visible(bs, 360.0, g.bsr(bs).enemy, g));
    //if the enemy is visible
    if enemyvisible != 0 {
        //
        VectorCopy(&entinfo.origin, &mut bestorigin);
        bestorigin[2] += 8.0;
        //get the start point shooting from
        //NOTE: the x and y projectile start offsets are ignored
        VectorCopy(&g.bsr(bs).origin, &mut start);
        start[2] += g.bsr(bs).cur_ps.viewheight as f32;
        start[2] += wi.offset[2];
        //
        BotAI_Trace(&mut trace, &start, &mins, &maxs, &bestorigin, g.bsr(bs).entitynum, MASK_SHOT, g);
        //if the enemy is NOT hit
        if trace.fraction <= 1.0 && trace.ent != entinfo.number {
            bestorigin[2] += 16.0;
        }
        //if it is not an instant hit weapon the bot might want to predict the enemy
        if wi.speed != 0.0 {
            //
            VectorSubtract(&bestorigin, &g.bsr(bs).origin, &mut dir);
            dist = VectorLength(&dir);
            VectorSubtract(&entinfo.origin, &g.bsr(bs).enemyorigin, &mut dir);
            //if the enemy is NOT pretty far away and strafing just small steps left and right
            if !(dist > 100.0 && VectorLengthSquared(&dir) < (32 * 32) as f32) {
                //if skilled anough do exact prediction
                if aim_skill > 0.8 &&
                    //if the weapon is ready to fire
                    g.bsr(bs).cur_ps.weaponstate == WEAPON_READY
                {
                    let mut move_: aas_clientmove_t = q3zero::zeroed();
                    let mut origin: vec3_t = [0.0; 3];

                    VectorSubtract(&entinfo.origin, &g.bsr(bs).origin, &mut dir);
                    //distance towards the enemy
                    dist = VectorLength(&dir);
                    //direction the enemy is moving in
                    VectorSubtract(&entinfo.origin, &entinfo.lastvisorigin, &mut dir);
                    //
                    VectorScale(&dir.clone(), 1.0 / entinfo.update_time, &mut dir);
                    //
                    VectorCopy(&entinfo.origin, &mut origin);
                    origin[2] += 1.0;
                    //
                    VectorClear(&mut cmdmove);
                    //AAS_ClearShownDebugLines();
                    trap_AAS_PredictClientMovement(
                        &mut move_,
                        g.bsr(bs).enemy,
                        &origin,
                        PRESENCE_CROUCH,
                        qfalse as c_int,
                        &dir,
                        &cmdmove,
                        0,
                        c_ftoi(dist * 10.0 / wi.speed),
                        0.1f32,
                        0,
                        0,
                        qfalse as c_int,
                    g,
                    );
                    VectorCopy(&move_.endpos, &mut bestorigin);
                    //BotAI_Print(PRT_MESSAGE, "%1.1f predicted speed = %f, frames = %f\n", FloatTime(), VectorLength(dir), dist * 10 / wi.speed);
                }
                //if not that skilled do linear prediction
                else if aim_skill > 0.4 {
                    VectorSubtract(&entinfo.origin, &g.bsr(bs).origin, &mut dir);
                    //distance towards the enemy
                    dist = VectorLength(&dir);
                    //direction the enemy is moving in
                    VectorSubtract(&entinfo.origin, &entinfo.lastvisorigin, &mut dir);
                    dir[2] = 0.0;
                    //
                    speed = VectorNormalize(&mut dir) / entinfo.update_time;
                    //botimport.Print(PRT_MESSAGE, "speed = %f, wi->speed = %f\n", speed, wi->speed);
                    //best spot to aim at
                    VectorMA(&entinfo.origin, (dist / wi.speed) * speed, &dir, &mut bestorigin);
                }
            }
        }
        //if the projectile does radial damage
        if aim_skill > 0.6 && wi.proj.damagetype & DAMAGETYPE_RADIAL != 0 {
            //if the enemy isn't standing significantly higher than the bot
            if entinfo.origin[2] < g.bsr(bs).origin[2] + 16.0 {
                //try to aim at the ground in front of the enemy
                VectorCopy(&entinfo.origin, &mut end);
                end[2] -= 64.0;
                BotAI_Trace(&mut trace, &entinfo.origin, &vec3_origin, &vec3_origin, &end, entinfo.number, MASK_SHOT, g);
                //
                VectorCopy(&bestorigin, &mut groundtarget);
                if trace.startsolid != 0 {
                    groundtarget[2] = entinfo.origin[2] - 16.0;
                } else {
                    groundtarget[2] = trace.endpos[2] - 8.0;
                }
                //trace a line from projectile start to ground target
                BotAI_Trace(
                    &mut trace,
                    &start,
                    &vec3_origin,
                    &vec3_origin,
                    &groundtarget,
                    g.bsr(bs).entitynum,
                    MASK_SHOT,
                    g,
                );
                //if hitpoint is not vertically too far from the ground target
                if (trace.endpos[2] - groundtarget[2]).abs() < 50.0 {
                    VectorSubtract(&trace.endpos, &groundtarget, &mut dir);
                    //if the hitpoint is near anough the ground target
                    if VectorLengthSquared(&dir) < (60 * 60) as f32 {
                        VectorSubtract(&trace.endpos, &start, &mut dir);
                        //if the hitpoint is far anough from the bot
                        if VectorLengthSquared(&dir) > (100 * 100) as f32 {
                            //check if the bot is visible from the ground target
                            trace.endpos[2] += 1.0;
                            let start = trace.endpos;
                            BotAI_Trace(
                                &mut trace,
                                &start,
                                &vec3_origin,
                                &vec3_origin,
                                &entinfo.origin,
                                entinfo.number,
                                MASK_SHOT,
                    g,
                            );
                            if trace.fraction >= 1.0 {
                                //botimport.Print(PRT_MESSAGE, "%1.1f aiming at ground\n", AAS_Time());
                                VectorCopy(&groundtarget, &mut bestorigin);
                            }
                        }
                    }
                }
            }
        }
        bestorigin[0] += 20.0 * crandom() * (1.0 - aim_accuracy);
        bestorigin[1] += 20.0 * crandom() * (1.0 - aim_accuracy);
        bestorigin[2] += 10.0 * crandom() * (1.0 - aim_accuracy);
    } else {
        //
        VectorCopy(&g.bsr(bs).lastenemyorigin, &mut bestorigin);
        bestorigin[2] += 8.0;
        //if the bot is skilled anough
        if aim_skill > 0.5 {
            //do prediction shots around corners
            if wi.number == WP_BFG || wi.number == WP_ROCKET_LAUNCHER || wi.number == WP_GRENADE_LAUNCHER {
                //create the chase goal
                goal.entitynum = g.bsr(bs).client;
                goal.areanum = g.bsr(bs).areanum;
                VectorCopy(&g.bsr(bs).eye, &mut goal.origin);
                VectorSet(&mut goal.mins, -8.0, -8.0, -8.0);
                VectorSet(&mut goal.maxs, 8.0, 8.0, 8.0);
                //
                let lastenemyorigin = g.bsr(bs).lastenemyorigin;
                if trap_BotPredictVisiblePosition(
                    &lastenemyorigin,
                    g.bsr(bs).lastenemyareanum,
                    &goal,
                    TFL_DEFAULT,
                    &mut target,
                    g,
                ) != 0
                {
                    VectorSubtract(&target, &g.bsr(bs).eye, &mut dir);
                    if VectorLengthSquared(&dir) > (80 * 80) as f32 {
                        VectorCopy(&target, &mut bestorigin);
                        bestorigin[2] -= 20.0;
                    }
                }
                aim_accuracy = 1.0;
            }
        }
    }
    //
    if enemyvisible != 0 {
        let bs_eye = g.bsr(bs).eye;
        BotAI_Trace(
            &mut trace,
            &bs_eye,
            &vec3_origin,
            &vec3_origin,
            &bestorigin,
            g.bsr(bs).entitynum,
            MASK_SHOT,
                    g,
        );
        VectorCopy(&trace.endpos, &mut g.bs(bs).aimtarget);
    } else {
        VectorCopy(&bestorigin, &mut g.bs(bs).aimtarget);
    }
    //get aim direction
    VectorSubtract(&bestorigin, &g.bsr(bs).eye, &mut dir);
    //
    if wi.number == WP_MACHINEGUN || wi.number == WP_SHOTGUN || wi.number == WP_LIGHTNING || wi.number == WP_RAILGUN {
        //distance towards the enemy
        dist = VectorLength(&dir);
        if dist > 150.0 {
            dist = 150.0;
        }
        f = 0.6 + dist / 150.0 * 0.4;
        aim_accuracy *= f;
    }
    //add some random stuff to the aim direction depending on the aim accuracy
    if aim_accuracy < 0.8 {
        VectorNormalize(&mut dir);
        i = 0;
        while i < 3 {
            dir[i] += 0.3 * crandom() * (1.0 - aim_accuracy);
            i += 1;
        }
    }
    //set the ideal view angles
    vectoangles(&dir, &mut g.bs(bs).ideal_viewangles);
    //take the weapon spread into account for lower skilled bots
    g.bs(bs).ideal_viewangles[PITCH] += 6.0 * wi.vspread * crandom() * (1.0 - aim_accuracy);
    g.bs(bs).ideal_viewangles[PITCH] = AngleMod(g.bsr(bs).ideal_viewangles[PITCH]);
    g.bs(bs).ideal_viewangles[YAW] += 6.0 * wi.hspread * crandom() * (1.0 - aim_accuracy);
    g.bs(bs).ideal_viewangles[YAW] = AngleMod(g.bsr(bs).ideal_viewangles[YAW]);
    //if the bots should be really challenging
    if g.cv.bot_challenge.integer != 0 {
        //if the bot is really accurate and has the enemy in view for some time
        if aim_accuracy > 0.9 && g.bsr(bs).enemysight_time < FloatTime(g) - 1.0 {
            //set the view angles directly
            if g.bsr(bs).ideal_viewangles[PITCH] > 180.0 {
                g.bs(bs).ideal_viewangles[PITCH] -= 360.0;
            }
            g.bs(bs).viewangles = g.bsr(bs).ideal_viewangles;
            trap_EA_View(g.bsr(bs).client, &g.bsr(bs).viewangles);
        }
    }
}

/*
==================
BotCheckAttack
==================
*/
pub fn BotCheckAttack(bs: usize, g: &mut Game) {
    let points: f32;
    let reactiontime: f32;
    let fov: f32;
    let firethrottle: f32;
    let attackentity: c_int;
    let mut bsptrace: bsp_trace_t = q3zero::zeroed();
    //float selfpreservation;
    let mut forward: vec3_t = [0.0; 3];
    let mut right: vec3_t = [0.0; 3];
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    let mut wi: weaponinfo_t = q3zero::zeroed();
    let mut trace: bsp_trace_t = q3zero::zeroed();
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    let mins: vec3_t = [-8.0, -8.0, -8.0];
    let maxs: vec3_t = [8.0, 8.0, 8.0];

    attackentity = g.bsr(bs).enemy;
    //
    BotEntityInfo(attackentity, &mut entinfo);
    // if not attacking a player
    if attackentity >= MAX_CLIENTS {
        #[cfg(missionpack)]
        {
            // if attacking an obelisk
            if entinfo.number == g.ai.redobelisk.entitynum || entinfo.number == g.ai.blueobelisk.entitynum {
                // if obelisk is respawning return
                if let Some(activator) = g.ents[entinfo.number as usize].activator.get() {
                    if g.ents[activator].s.frame == 2 {
                        return;
                    }
                }
            }
        }
    }
    //
    reactiontime = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_REACTIONTIME, 0.0, 1.0);
    if g.bsr(bs).enemysight_time > FloatTime(g) - reactiontime {
        return;
    }
    if g.bsr(bs).teleport_time > FloatTime(g) - reactiontime {
        return;
    }
    //if changing weapons
    if g.bsr(bs).weaponchange_time > FloatTime(g) - 0.1 {
        return;
    }
    //check fire throttle characteristic
    if g.bsr(bs).firethrottlewait_time > FloatTime(g) {
        return;
    }
    firethrottle = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_FIRETHROTTLE, 0.0, 1.0);
    if g.bsr(bs).firethrottleshoot_time < FloatTime(g) {
        if random() > firethrottle {
            g.bs(bs).firethrottlewait_time = FloatTime(g) + firethrottle;
            g.bs(bs).firethrottleshoot_time = 0.0;
        } else {
            g.bs(bs).firethrottleshoot_time = FloatTime(g) + 1.0 - firethrottle;
            g.bs(bs).firethrottlewait_time = 0.0;
        }
    }
    //
    //
    VectorSubtract(&g.bsr(bs).aimtarget, &g.bsr(bs).eye, &mut dir);
    //
    if g.bsr(bs).weaponnum == WP_GAUNTLET {
        if VectorLengthSquared(&dir) > (60 * 60) as f32 {
            return;
        }
    }
    if VectorLengthSquared(&dir) < (100 * 100) as f32 {
        fov = 120.0;
    } else {
        fov = 50.0;
    }
    //
    vectoangles(&dir, &mut angles);
    if InFieldOfVision(&g.bsr(bs).viewangles.clone(), fov, &mut angles) == 0 {
        return;
    }
    let bs_aimtarget = g.bsr(bs).aimtarget;
    let bs_eye = g.bsr(bs).eye;
    BotAI_Trace(
        &mut bsptrace,
        &bs_eye,
        &vec3_origin,
        &vec3_origin,
        &bs_aimtarget,
        g.bsr(bs).client,
        CONTENTS_SOLID | CONTENTS_PLAYERCLIP,
                    g,
    );
    if bsptrace.fraction < 1.0 && bsptrace.ent != attackentity {
        return;
    }

    //get the weapon info
    trap_BotGetWeaponInfo(g.bsr(bs).ws, g.bsr(bs).weaponnum, &mut wi);
    //get the start point shooting from
    VectorCopy(&g.bsr(bs).origin, &mut start);
    start[2] += g.bsr(bs).cur_ps.viewheight as f32;
    AngleVectors(&g.bsr(bs).viewangles, Some(&mut forward), Some(&mut right), None);
    start[0] += forward[0] * wi.offset[0] + right[0] * wi.offset[1];
    start[1] += forward[1] * wi.offset[0] + right[1] * wi.offset[1];
    start[2] += forward[2] * wi.offset[0] + right[2] * wi.offset[1] + wi.offset[2];
    //end point aiming at
    VectorMA(&start, 1000.0, &forward, &mut end);
    //a little back to make sure not inside a very close enemy
    VectorMA(&start.clone(), -12.0, &forward, &mut start);
    BotAI_Trace(&mut trace, &start, &mins, &maxs, &end, g.bsr(bs).entitynum, MASK_SHOT, g);
    //if the entity is a client
    if trace.ent > 0 && trace.ent <= MAX_CLIENTS {
        if trace.ent != attackentity {
            //if a teammate is hit
            if BotSameTeam(bs, trace.ent, g) != 0 {
                return;
            }
        }
    }
    //if won't hit the enemy or not attacking a player (obelisk)
    if trace.ent != attackentity || attackentity >= MAX_CLIENTS {
        //if the projectile does radial damage
        if wi.proj.damagetype & DAMAGETYPE_RADIAL != 0 {
            if trace.fraction * 1000.0 < wi.proj.radius {
                points = (wi.proj.damage as f32 - 0.5 * trace.fraction * 1000.0) * 0.5;
                if points > 0.0 {
                    return;
                }
            }
            //FIXME: check if a teammate gets radial damage
        }
    }
    //if fire has to be release to activate weapon
    if wi.flags & WFL_FIRERELEASED != 0 {
        if g.bsr(bs).flags & BFL_ATTACKED != 0 {
            trap_EA_Attack(g.bsr(bs).client);
        }
    } else {
        trap_EA_Attack(g.bsr(bs).client);
    }
    g.bs(bs).flags ^= BFL_ATTACKED;
}

/*
==================
BotMapScripts
==================
*/
pub fn BotMapScripts(bs: usize, g: &mut Game) {
    let mut info: [c_char; 1024] = [0; 1024];
    let mut mapname: [c_char; 128] = [0; 128];
    let mut i: c_int;
    let mut shootbutton: c_int;
    let aim_accuracy: f32;
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    let mut dir: vec3_t = [0.0; 3];

    trap_GetServerinfo(&mut info);

    Q_strncpyz(&mut mapname, &Info_ValueForKey(&cstr(&info), c"mapname"));

    if Q_stricmp(&cstr(&mapname), c"q3tourney6") == 0 {
        let mins: vec3_t = [700.0, 204.0, 672.0];
        let maxs: vec3_t = [964.0, 468.0, 680.0];
        let buttonorg: vec3_t = [304.0, 352.0, 920.0];
        //NOTE: NEVER use the func_bobbing in q3tourney6
        g.bs(bs).tfl &= !TFL_FUNCBOB;
        //if the bot is below the bounding box
        if g.bsr(bs).origin[0] > mins[0] && g.bsr(bs).origin[0] < maxs[0] {
            if g.bsr(bs).origin[1] > mins[1] && g.bsr(bs).origin[1] < maxs[1] {
                if g.bsr(bs).origin[2] < mins[2] {
                    return;
                }
            }
        }
        shootbutton = qfalse as c_int;
        //if an enemy is below this bounding box then shoot the button
        i = 0;
        while i < g.ai.maxclients && i < MAX_CLIENTS {
            let ii = i;
            i += 1;
            let i = ii;

            if i == g.bsr(bs).client {
                continue;
            }
            //
            BotEntityInfo(i, &mut entinfo);
            //
            if entinfo.valid == 0 {
                continue;
            }
            //if the enemy isn't dead and the enemy isn't the bot self
            if EntityIsDead(&entinfo, g) != 0 || entinfo.number == g.bsr(bs).entitynum {
                continue;
            }
            //
            if entinfo.origin[0] > mins[0] && entinfo.origin[0] < maxs[0] {
                if entinfo.origin[1] > mins[1] && entinfo.origin[1] < maxs[1] {
                    if entinfo.origin[2] < mins[2] {
                        //if there's a team mate below the crusher
                        if BotSameTeam(bs, i, g) != 0 {
                            shootbutton = qfalse as c_int;
                            break;
                        } else {
                            shootbutton = qtrue as c_int;
                        }
                    }
                }
            }
        }
        if shootbutton != 0 {
            g.bs(bs).flags |= BFL_IDEALVIEWSET;
            VectorSubtract(&buttonorg, &g.bsr(bs).eye, &mut dir);
            vectoangles(&dir, &mut g.bs(bs).ideal_viewangles);
            aim_accuracy = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_AIM_ACCURACY, 0.0, 1.0);
            g.bs(bs).ideal_viewangles[PITCH] =
                g.bsr(bs).ideal_viewangles[PITCH] + 8.0 * crandom() * (1.0 - aim_accuracy);
            g.bs(bs).ideal_viewangles[PITCH] = AngleMod(g.bsr(bs).ideal_viewangles[PITCH]);
            g.bs(bs).ideal_viewangles[YAW] = g.bsr(bs).ideal_viewangles[YAW] + 8.0 * crandom() * (1.0 - aim_accuracy);
            g.bs(bs).ideal_viewangles[YAW] = AngleMod(g.bsr(bs).ideal_viewangles[YAW]);
            //
            if InFieldOfVision(&g.bsr(bs).viewangles.clone(), 20.0, &mut g.bs(bs).ideal_viewangles) != 0 {
                trap_EA_Attack(g.bsr(bs).client);
            }
        }
    } else if Q_stricmp(&cstr(&mapname), c"mpq3tourney6") == 0 {
        //NOTE: NEVER use the func_bobbing in mpq3tourney6
        g.bs(bs).tfl &= !TFL_FUNCBOB;
    }
}

/*
==================
BotSetMovedir
==================
*/
// bk001205 - made these static
static VEC_UP: vec3_t = [0.0, -1.0, 0.0];
static MOVEDIR_UP: vec3_t = [0.0, 0.0, 1.0];
static VEC_DOWN: vec3_t = [0.0, -2.0, 0.0];
static MOVEDIR_DOWN: vec3_t = [0.0, 0.0, -1.0];

pub fn BotSetMovedir(angles: &vec3_t, movedir: &mut vec3_t) {
    if VectorCompare(angles, &VEC_UP) {
        VectorCopy(&MOVEDIR_UP, movedir);
    } else if VectorCompare(angles, &VEC_DOWN) {
        VectorCopy(&MOVEDIR_DOWN, movedir);
    } else {
        AngleVectors(angles, Some(movedir), None, None);
    }
}

/*
==================
BotModelMinsMaxs

this is ugly
==================
*/
pub fn BotModelMinsMaxs(
    modelindex: c_int,
    eType: c_int,
    contents: c_int,
    mut mins: Option<&mut vec3_t>,
    mut maxs: Option<&mut vec3_t>,
    g: &Game,
) -> c_int {
    let mut i: c_int;

    i = 0;
    while i < g.level.num_entities {
        let ent = &g.ents[i as usize];
        if ent.inuse == 0 {
            i += 1;
            continue;
        }
        if eType != 0 && ent.s.eType != eType {
            i += 1;
            continue;
        }
        if contents != 0 && ent.r.contents != contents {
            i += 1;
            continue;
        }
        if ent.s.modelindex == modelindex {
            if let Some(mins) = mins.as_deref_mut() {
                VectorAdd(&ent.r.currentOrigin, &ent.r.mins, mins);
            }
            if let Some(maxs) = maxs.as_deref_mut() {
                VectorAdd(&ent.r.currentOrigin, &ent.r.maxs, maxs);
            }
            return i;
        }
        i += 1;
    }
    if let Some(mins) = mins {
        VectorClear(mins);
    }
    if let Some(maxs) = maxs {
        VectorClear(maxs);
    }
    0
}

/*
==================
BotFuncButtonGoal
==================
*/
// (the C sets lip and never reads it)
#[allow(unused_assignments)]
pub fn BotFuncButtonActivateGoal(
    bs: usize,
    bspent: c_int,
    activategoal: &mut bot_activategoal_t,
    g: &mut Game,
) -> c_int {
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
    let mut bsptrace: bsp_trace_t = q3zero::zeroed();
    let fabs = |x: f32| x.abs();

    activategoal.shoot = qfalse as c_int;
    VectorClear(&mut activategoal.target);
    //create a bot goal towards the button
    trap_AAS_ValueForBSPEpairKey(bspent, c"model", &mut model);
    if model[0] == 0 {
        return qfalse as c_int;
    }
    modelindex = atoi(&cstr(&model[1..]));
    if modelindex == 0 {
        return qfalse as c_int;
    }
    VectorClear(&mut angles);
    entitynum = BotModelMinsMaxs(modelindex, ET_MOVER, 0, Some(&mut mins), Some(&mut maxs), g);
    //get the lip of the button
    trap_AAS_FloatForBSPEpairKey(bspent, c"lip", &mut lip);
    if lip == 0.0 {
        lip = 4.0;
    }
    //get the move direction from the angle
    trap_AAS_FloatForBSPEpairKey(bspent, c"angle", &mut angle);
    VectorSet(&mut angles, 0.0, angle, 0.0);
    BotSetMovedir(&mut angles, &mut movedir);
    //button size
    VectorSubtract(&maxs, &mins, &mut size);
    //button origin
    VectorAdd(&mins, &maxs, &mut origin);
    VectorScale(&origin.clone(), 0.5, &mut origin);
    //touch distance of the button
    dist = fabs(movedir[0]) * size[0] + fabs(movedir[1]) * size[1] + fabs(movedir[2]) * size[2];
    dist *= 0.5;
    //
    trap_AAS_FloatForBSPEpairKey(bspent, c"health", &mut health);
    //if the button is shootable
    if health != 0.0 {
        //calculate the shoot target
        VectorMA(&origin, -dist, &movedir, &mut goalorigin);
        //
        VectorCopy(&goalorigin, &mut activategoal.target);
        activategoal.shoot = qtrue as c_int;
        //
        let bs_eye = g.bsr(bs).eye;
        BotAI_Trace(
            &mut bsptrace,
            &bs_eye,
            &vec3_origin,
            &vec3_origin,
            &goalorigin,
            g.bsr(bs).entitynum,
            MASK_SHOT,
                    g,
        );
        // if the button is visible from the current position
        if bsptrace.fraction >= 1.0 || bsptrace.ent == entitynum {
            //
            activategoal.goal.entitynum = entitynum; //NOTE: this is the entity number of the shootable button
            activategoal.goal.number = 0;
            activategoal.goal.flags = 0;
            VectorCopy(&g.bsr(bs).origin, &mut activategoal.goal.origin);
            activategoal.goal.areanum = g.bsr(bs).areanum;
            VectorSet(&mut activategoal.goal.mins, -8.0, -8.0, -8.0);
            VectorSet(&mut activategoal.goal.maxs, 8.0, 8.0, 8.0);
            //
            return qtrue as c_int;
        } else {
            //create a goal from where the button is visible and shoot at the button from there
            //add bounding box size to the dist
            trap_AAS_PresenceTypeBoundingBox(PRESENCE_CROUCH, &mut bboxmins, &mut bboxmaxs);
            i = 0;
            while i < 3 {
                let k = i as usize;
                if movedir[k] < 0.0 {
                    dist += fabs(movedir[k]) * fabs(bboxmaxs[k]);
                } else {
                    dist += fabs(movedir[k]) * fabs(bboxmins[k]);
                }
                i += 1;
            }
            //calculate the goal origin
            VectorMA(&origin, -dist, &movedir, &mut goalorigin);
            //
            VectorCopy(&goalorigin, &mut start);
            start[2] += 24.0;
            VectorCopy(&start, &mut end);
            end[2] -= 512.0;
            numareas = trap_AAS_TraceAreas(&start, &end, &mut areas, Some(&mut points));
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
                VectorCopy(&points[i as usize], &mut activategoal.goal.origin);
                activategoal.goal.areanum = areas[i as usize];
                VectorSet(&mut activategoal.goal.mins, 8.0, 8.0, 8.0);
                VectorSet(&mut activategoal.goal.maxs, -8.0, -8.0, -8.0);
                //
                i = 0;
                while i < 3 {
                    let k = i as usize;
                    if movedir[k] < 0.0 {
                        activategoal.goal.maxs[k] = activategoal.goal.maxs[k] + fabs(movedir[k]) * fabs(extramaxs[k]);
                    } else {
                        activategoal.goal.mins[k] = activategoal.goal.mins[k] + fabs(movedir[k]) * fabs(extramins[k]);
                    }
                    i += 1;
                } //end for
                  //
                activategoal.goal.entitynum = entitynum;
                activategoal.goal.number = 0;
                activategoal.goal.flags = 0;
                return qtrue as c_int;
            }
        }
        qfalse as c_int
    } else {
        //add bounding box size to the dist
        trap_AAS_PresenceTypeBoundingBox(PRESENCE_CROUCH, &mut bboxmins, &mut bboxmaxs);
        i = 0;
        while i < 3 {
            let k = i as usize;
            if movedir[k] < 0.0 {
                dist += fabs(movedir[k]) * fabs(bboxmaxs[k]);
            } else {
                dist += fabs(movedir[k]) * fabs(bboxmins[k]);
            }
            i += 1;
        }
        //calculate the goal origin
        VectorMA(&origin, -dist, &movedir, &mut goalorigin);
        //
        VectorCopy(&goalorigin, &mut start);
        start[2] += 24.0;
        VectorCopy(&start, &mut end);
        end[2] -= 100.0;
        numareas = trap_AAS_TraceAreas(&start, &end, &mut areas, None);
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
            VectorCopy(&origin, &mut activategoal.goal.origin);
            activategoal.goal.areanum = areas[i as usize];
            VectorSubtract(&mins, &origin, &mut activategoal.goal.mins);
            VectorSubtract(&maxs, &origin, &mut activategoal.goal.maxs);
            //
            i = 0;
            while i < 3 {
                let k = i as usize;
                if movedir[k] < 0.0 {
                    activategoal.goal.maxs[k] = activategoal.goal.maxs[k] + fabs(movedir[k]) * fabs(extramaxs[k]);
                } else {
                    activategoal.goal.mins[k] = activategoal.goal.mins[k] + fabs(movedir[k]) * fabs(extramins[k]);
                }
                i += 1;
            } //end for
              //
            activategoal.goal.entitynum = entitynum;
            activategoal.goal.number = 0;
            activategoal.goal.flags = 0;
            return qtrue as c_int;
        }
        qfalse as c_int
    }
}

/*
==================
BotFuncDoorGoal
==================
*/
pub fn BotFuncDoorActivateGoal(bs: usize, bspent: c_int, activategoal: &mut bot_activategoal_t, g: &mut Game) -> c_int {
    let modelindex: c_int;
    let entitynum: c_int;
    let mut model: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];

    //shoot at the shootable door
    trap_AAS_ValueForBSPEpairKey(bspent, c"model", &mut model);
    if model[0] == 0 {
        return qfalse as c_int;
    }
    modelindex = atoi(&cstr(&model[1..]));
    if modelindex == 0 {
        return qfalse as c_int;
    }
    VectorClear(&mut angles);
    entitynum = BotModelMinsMaxs(modelindex, ET_MOVER, 0, Some(&mut mins), Some(&mut maxs), g);
    //door origin
    VectorAdd(&mins, &maxs, &mut origin);
    VectorScale(&origin.clone(), 0.5, &mut origin);
    VectorCopy(&origin, &mut activategoal.target);
    activategoal.shoot = qtrue as c_int;
    //
    activategoal.goal.entitynum = entitynum; //NOTE: this is the entity number of the shootable door
    activategoal.goal.number = 0;
    activategoal.goal.flags = 0;
    VectorCopy(&g.bsr(bs).origin, &mut activategoal.goal.origin);
    activategoal.goal.areanum = g.bsr(bs).areanum;
    VectorSet(&mut activategoal.goal.mins, -8.0, -8.0, -8.0);
    VectorSet(&mut activategoal.goal.maxs, 8.0, 8.0, 8.0);
    qtrue as c_int
}

/*
==================
BotTriggerMultipleGoal
==================
*/
// (the C does not use bs)
#[allow(unused_variables)]
pub fn BotTriggerMultipleActivateGoal(
    bs: usize,
    bspent: c_int,
    activategoal: &mut bot_activategoal_t,
    g: &mut Game,
) -> c_int {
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

    activategoal.shoot = qfalse as c_int;
    VectorClear(&mut activategoal.target);
    //create a bot goal towards the trigger
    trap_AAS_ValueForBSPEpairKey(bspent, c"model", &mut model);
    if model[0] == 0 {
        return qfalse as c_int;
    }
    modelindex = atoi(&cstr(&model[1..]));
    if modelindex == 0 {
        return qfalse as c_int;
    }
    VectorClear(&mut angles);
    entitynum = BotModelMinsMaxs(modelindex, 0, CONTENTS_TRIGGER, Some(&mut mins), Some(&mut maxs), g);
    //trigger origin
    VectorAdd(&mins, &maxs, &mut origin);
    VectorScale(&origin.clone(), 0.5, &mut origin);
    VectorCopy(&origin, &mut goalorigin);
    //
    VectorCopy(&goalorigin, &mut start);
    start[2] += 24.0;
    VectorCopy(&start, &mut end);
    end[2] -= 100.0;
    numareas = trap_AAS_TraceAreas(&start, &end, &mut areas, None);
    //
    i = 0;
    while i < numareas {
        if trap_AAS_AreaReachability(areas[i as usize]) != 0 {
            break;
        }
        i += 1;
    }
    if i < numareas {
        VectorCopy(&origin, &mut activategoal.goal.origin);
        activategoal.goal.areanum = areas[i as usize];
        VectorSubtract(&mins, &origin, &mut activategoal.goal.mins);
        VectorSubtract(&maxs, &origin, &mut activategoal.goal.maxs);
        //
        activategoal.goal.entitynum = entitynum;
        activategoal.goal.number = 0;
        activategoal.goal.flags = 0;
        return qtrue as c_int;
    }
    qfalse as c_int
}

/*
==================
BotPopFromActivateGoalStack
==================
*/
pub fn BotPopFromActivateGoalStack(bs: usize, g: &mut Game) -> c_int {
    if g.bsr(bs).activatestack.is_none() {
        return qfalse as c_int;
    }
    BotEnableActivateGoalAreas(activate_top(bs, g), qtrue as c_int);
    activate_top(bs, g).inuse = qfalse as c_int;
    activate_top(bs, g).justused_time = FloatTime(g);
    g.bs(bs).activatestack = activate_top(bs, g).next;
    qtrue as c_int
}

/*
==================
BotPushOntoActivateGoalStack
==================
*/
pub fn BotPushOntoActivateGoalStack(bs: usize, activategoal: &mut bot_activategoal_t, g: &mut Game) -> c_int {
    let mut i: usize;
    let mut best: c_int;
    let mut besttime: f32;

    best = -1;
    besttime = FloatTime(g) + 9999.0;
    //
    i = 0;
    while i < MAX_ACTIVATESTACK as usize {
        if g.bsr(bs).activategoalheap[i].inuse == 0 {
            if g.bsr(bs).activategoalheap[i].justused_time < besttime {
                besttime = g.bsr(bs).activategoalheap[i].justused_time;
                best = i as c_int;
            }
        }
        i += 1;
    }
    if best != -1 {
        let b = best as usize;
        g.bs(bs).activategoalheap[b] = *activategoal;
        g.bs(bs).activategoalheap[b].inuse = qtrue as c_int;
        g.bs(bs).activategoalheap[b].next = g.bsr(bs).activatestack;
        g.bs(bs).activatestack = Idx::some(b);
        return qtrue as c_int;
    }
    qfalse as c_int
}

/// Goal `i` of the bot's activategoalheap (`i` is not NONE).
pub fn activate_at(bs: usize, i: Idx, g: &mut Game) -> &mut bot_activategoal_t {
    &mut g.bs(bs).activategoalheap[i.get().expect("a NULL activate goal")]
}

/// The top of the bot's activate goal stack (the stack is not empty).
pub fn activate_top(bs: usize, g: &mut Game) -> &mut bot_activategoal_t {
    let top = g.bsr(bs).activatestack;
    activate_at(bs, top, g)
}

/*
==================
BotClearActivateGoalStack
==================
*/
pub fn BotClearActivateGoalStack(bs: usize, g: &mut Game) {
    while g.bsr(bs).activatestack.is_some() {
        BotPopFromActivateGoalStack(bs, g);
    }
}

/*
==================
BotEnableActivateGoalAreas
==================
*/
pub fn BotEnableActivateGoalAreas(activategoal: &mut bot_activategoal_t, enable: c_int) {
    let mut i: c_int;

    if activategoal.areasdisabled == (enable == 0) as c_int {
        return;
    }
    i = 0;
    while i < activategoal.numareas {
        trap_AAS_EnableRoutingArea(activategoal.areas[i as usize], enable);
        i += 1;
    }
    activategoal.areasdisabled = (enable == 0) as c_int;
}

/*
==================
BotIsGoingToActivateEntity
==================
*/
pub fn BotIsGoingToActivateEntity(bs: usize, entitynum: c_int, g: &mut Game) -> c_int {
    let mut a: Idx;
    let mut i: usize;

    a = g.bsr(bs).activatestack;
    while let Some(ai) = a.get() {
        let act = &g.bsr(bs).activategoalheap[ai];
        if act.time < FloatTime(g) {
            a = act.next;
            continue;
        }
        if act.goal.entitynum == entitynum {
            return qtrue as c_int;
        }
        a = act.next;
    }
    i = 0;
    while i < MAX_ACTIVATESTACK as usize {
        if g.bsr(bs).activategoalheap[i].inuse != 0 {
            i += 1;
            continue;
        }
        //
        if g.bsr(bs).activategoalheap[i].goal.entitynum == entitynum {
            // if the bot went for this goal less than 2 seconds ago
            if g.bsr(bs).activategoalheap[i].justused_time > FloatTime(g) - 2.0 {
                return qtrue as c_int;
            }
        }
        i += 1;
    }
    qfalse as c_int
}

/*
==================
BotGetActivateGoal

  returns the number of the bsp entity to activate
  goal->entitynum will be set to the game entity to activate
==================
*/
//#define OBSTACLEDEBUG

pub fn BotGetActivateGoal(bs: usize, entitynum: c_int, activategoal: &mut bot_activategoal_t, g: &mut Game) -> c_int {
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
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    let mut areainfo: aas_areainfo_t = q3zero::zeroed();
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    let mut absmins: vec3_t = [0.0; 3];
    let mut absmaxs: vec3_t = [0.0; 3];

    *activategoal = q3zero::zeroed();
    BotEntityInfo(entitynum, &mut entinfo);
    com_sprintf!(&mut model, c"*%d", entinfo.modelindex);
    ent = trap_AAS_NextBSPEntity(0);
    while ent != 0 {
        if trap_AAS_ValueForBSPEpairKey(ent, c"model", &mut tmpmodel) == 0 {
            ent = trap_AAS_NextBSPEntity(ent);
            continue;
        }
        if cstr(&model) == cstr(&tmpmodel) {
            break;
        }
        ent = trap_AAS_NextBSPEntity(ent);
    }
    if ent == 0 {
        botai_print!(PRT_ERROR, c"BotGetActivateGoal: no entity found with model %s\n", &model);
        return 0;
    }
    trap_AAS_ValueForBSPEpairKey(ent, c"classname", &mut classname);
    // (the C's `if (!classname)` tests an array: never true)
    //if it is a door
    if cstr(&classname) == c"func_door" {
        if trap_AAS_FloatForBSPEpairKey(ent, c"health", &mut health) != 0 {
            //if the door has health then the door must be shot to open
            if health != 0.0 {
                BotFuncDoorActivateGoal(bs, ent, activategoal, g);
                return ent;
            }
        }
        //
        trap_AAS_IntForBSPEpairKey(ent, c"spawnflags", &mut spawnflags);
        // if the door starts open then just wait for the door to return
        if spawnflags & 1 != 0 {
            return 0;
        }
        //get the door origin
        if trap_AAS_VectorForBSPEpairKey(ent, c"origin", &mut origin) == 0 {
            VectorClear(&mut origin);
        }
        //if the door is open or opening already
        if !VectorCompare(&origin, &entinfo.origin) {
            return 0;
        }
        // store all the areas the door is in
        trap_AAS_ValueForBSPEpairKey(ent, c"model", &mut model);
        if model[0] != 0 {
            modelindex = atoi(&cstr(&model[1..]));
            if modelindex != 0 {
                VectorClear(&mut angles);
                BotModelMinsMaxs(modelindex, ET_MOVER, 0, Some(&mut absmins), Some(&mut absmaxs), g);
                //
                numareas = trap_AAS_BBoxAreas(&absmins, &absmaxs, &mut areas);
                // store the areas with reachabilities first
                i = 0;
                while i < numareas {
                    if activategoal.numareas >= MAX_ACTIVATEAREAS {
                        break;
                    }
                    if trap_AAS_AreaReachability(areas[i as usize]) == 0 {
                        i += 1;
                        continue;
                    }
                    trap_AAS_AreaInfo(areas[i as usize], &mut areainfo);
                    if areainfo.contents & AREACONTENTS_MOVER != 0 {
                        activategoal.areas[activategoal.numareas as usize] = areas[i as usize];
                        activategoal.numareas += 1;
                    }
                    i += 1;
                }
                // store any remaining areas
                i = 0;
                while i < numareas {
                    if activategoal.numareas >= MAX_ACTIVATEAREAS {
                        break;
                    }
                    if trap_AAS_AreaReachability(areas[i as usize]) != 0 {
                        i += 1;
                        continue;
                    }
                    trap_AAS_AreaInfo(areas[i as usize], &mut areainfo);
                    if areainfo.contents & AREACONTENTS_MOVER != 0 {
                        activategoal.areas[activategoal.numareas as usize] = areas[i as usize];
                        activategoal.numareas += 1;
                    }
                    i += 1;
                }
            }
        }
    }
    // if the bot is blocked by or standing on top of a button
    if cstr(&classname) == c"func_button" {
        return 0;
    }
    // get the targetname so we can find an entity with a matching target
    if trap_AAS_ValueForBSPEpairKey(ent, c"targetname", &mut targetname[0]) == 0 {
        if g.cv.bot_developer.integer != 0 {
            botai_print!(PRT_ERROR, c"BotGetActivateGoal: entity with model \"%s\" has no targetname\n", &model);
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
            if trap_AAS_ValueForBSPEpairKey(ent, c"target", &mut target) == 0 {
                ent = trap_AAS_NextBSPEntity(ent);
                continue;
            }
            if cstr(&targetname[k]) == cstr(&target) {
                cur_entities[k] = trap_AAS_NextBSPEntity(ent);
                break;
            }
            ent = trap_AAS_NextBSPEntity(ent);
        }
        if ent == 0 {
            if g.cv.bot_developer.integer != 0 {
                botai_print!(PRT_ERROR, c"BotGetActivateGoal: no entity with target \"%s\"\n", &targetname[k]);
            }
            i -= 1;
            continue;
        }
        if trap_AAS_ValueForBSPEpairKey(ent, c"classname", &mut classname) == 0 {
            if g.cv.bot_developer.integer != 0 {
                botai_print!(
                    PRT_ERROR,
                    c"BotGetActivateGoal: entity with target \"%s\" has no classname\n",
                    &targetname[k],
                );
            }
            continue;
        }
        // BSP button model
        if cstr(&classname) == c"func_button" {
            //
            if BotFuncButtonActivateGoal(bs, ent, activategoal, g) == 0 {
                continue;
            }
            // if the bot tries to activate this button already
            if g.bsr(bs).activatestack.is_some()
                && activate_top(bs, g).inuse != 0
                && activate_top(bs, g).goal.entitynum == activategoal.goal.entitynum
                && activate_top(bs, g).time > FloatTime(g)
                && activate_top(bs, g).start_time < FloatTime(g) - 2.0
            {
                continue;
            }
            // if the bot is in a reachability area
            if trap_AAS_AreaReachability(g.bsr(bs).areanum) != 0 {
                // disable all areas the blocking entity is in
                BotEnableActivateGoalAreas(activategoal, qfalse as c_int);
                //
                t = trap_AAS_AreaTravelTimeToGoalArea(
                    g.bsr(bs).areanum,
                    &g.bsr(bs).origin,
                    activategoal.goal.areanum,
                    g.bsr(bs).tfl,
                );
                // if the button is not reachable
                if t == 0 {
                    continue;
                }
                activategoal.time = FloatTime(g) + t as f32 * 0.01 + 5.0;
            }
            return ent;
        }
        // invisible trigger multiple box
        else if cstr(&classname) == c"trigger_multiple" {
            //
            if BotTriggerMultipleActivateGoal(bs, ent, activategoal, g) == 0 {
                continue;
            }
            // if the bot tries to activate this trigger already
            if g.bsr(bs).activatestack.is_some()
                && activate_top(bs, g).inuse != 0
                && activate_top(bs, g).goal.entitynum == activategoal.goal.entitynum
                && activate_top(bs, g).time > FloatTime(g)
                && activate_top(bs, g).start_time < FloatTime(g) - 2.0
            {
                continue;
            }
            // if the bot is in a reachability area
            if trap_AAS_AreaReachability(g.bsr(bs).areanum) != 0 {
                // disable all areas the blocking entity is in
                BotEnableActivateGoalAreas(activategoal, qfalse as c_int);
                //
                t = trap_AAS_AreaTravelTimeToGoalArea(
                    g.bsr(bs).areanum,
                    &g.bsr(bs).origin,
                    activategoal.goal.areanum,
                    g.bsr(bs).tfl,
                );
                // if the trigger is not reachable
                if t == 0 {
                    continue;
                }
                activategoal.time = FloatTime(g) + t as f32 * 0.01 + 5.0;
            }
            return ent;
        } else if cstr(&classname) == c"func_timer" {
            // just skip the func_timer
            continue;
        }
        // the actual button or trigger might be linked through a target_relay or target_delay
        else if cstr(&classname) == c"target_relay" || cstr(&classname) == c"target_delay" {
            // found in the C: at the tenth level (i == 9) the C reads the
            // targetname into targetname[10] and stores the next entity in
            // cur_entities[10], past both arrays, and then leaves the loop;
            // here a scratch buffer takes the targetname and the entity is
            // not stored
            if k + 1 < 10 {
                if trap_AAS_ValueForBSPEpairKey(ent, c"targetname", &mut targetname[k + 1]) != 0 {
                    i += 1;
                    cur_entities[i as usize] = trap_AAS_NextBSPEntity(0);
                }
            } else {
                let mut scratch: [c_char; 128] = [0; 128];
                if trap_AAS_ValueForBSPEpairKey(ent, c"targetname", &mut scratch) != 0 {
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
pub fn BotGoForActivateGoal(bs: usize, activategoal: &mut bot_activategoal_t, g: &mut Game) -> c_int {
    let mut activateinfo: aas_entityinfo_t = q3zero::zeroed();

    activategoal.inuse = qtrue as c_int;
    if activategoal.time == 0.0 {
        activategoal.time = FloatTime(g) + 10.0;
    }
    activategoal.start_time = FloatTime(g);
    BotEntityInfo(activategoal.goal.entitynum, &mut activateinfo);
    VectorCopy(&activateinfo.origin, &mut activategoal.origin);
    //
    if BotPushOntoActivateGoalStack(bs, activategoal, g) != 0 {
        // enter the activate entity AI node
        AIEnter_Seek_ActivateEntity(bs, c"BotGoForActivateGoal", g);
        qtrue as c_int
    } else {
        // enable any routing areas that were disabled
        BotEnableActivateGoalAreas(activategoal, qtrue as c_int);
        qfalse as c_int
    }
}

/*
==================
BotRandomMove
==================
*/
pub fn BotRandomMove(bs: usize, moveresult: &mut bot_moveresult_t, g: &mut Game) {
    let mut dir: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];

    angles[0] = 0.0;
    angles[1] = random() * 360.0;
    angles[2] = 0.0;
    AngleVectors(&angles, Some(&mut dir), None, None);

    trap_BotMoveInDirection(g.bsr(bs).ms, &dir, 400.0, MOVE_WALK, g);

    moveresult.failure = qfalse as c_int;
    VectorCopy(&dir, &mut moveresult.movedir);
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
pub fn BotAIBlocked(bs: usize, moveresult: &mut bot_moveresult_t, activate: c_int, g: &mut Game) {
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
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    let mut activategoal: bot_activategoal_t = q3zero::zeroed();

    // if the bot is not blocked by anything
    if moveresult.blocked == 0 {
        g.bs(bs).notblocked_time = FloatTime(g);
        return;
    }
    // if stuck in a solid area
    if moveresult.type_ == RESULTTYPE_INSOLIDAREA {
        // move in a random direction in the hope to get out
        BotRandomMove(bs, moveresult, g);
        //
        return;
    }
    // get info for the entity that is blocking the bot
    BotEntityInfo(moveresult.blockentity, &mut entinfo);
    //#ifdef OBSTACLEDEBUG
    //	ClientName(bs->client, netname);
    //	BotAI_Print(PRT_MESSAGE, "%s: I'm blocked by model %d\n", netname, entinfo.modelindex);
    //#endif // OBSTACLEDEBUG
    // if blocked by a bsp model and the bot wants to activate it
    if activate != 0 && entinfo.modelindex > 0 && entinfo.modelindex <= g.ai.max_bspmodelindex {
        // find the bsp entity which should be activated in order to get the blocking entity out of the way
        bspent = BotGetActivateGoal(bs, entinfo.number, &mut activategoal, g);
        if bspent != 0 {
            //
            if g.bsr(bs).activatestack.is_some() && activate_top(bs, g).inuse == 0 {
                g.bs(bs).activatestack = Idx::NONE;
            }
            // if not already trying to activate this entity
            if BotIsGoingToActivateEntity(bs, activategoal.goal.entitynum, g) == 0 {
                //
                BotGoForActivateGoal(bs, &mut activategoal, g);
            }
            // if ontop of an obstacle or
            // if the bot is not in a reachability area it'll still
            // need some dynamic obstacle avoidance, otherwise return
            if moveresult.flags & MOVERESULT_ONTOPOFOBSTACLE == 0 && trap_AAS_AreaReachability(g.bsr(bs).areanum) != 0 {
                return;
            }
        } else {
            // enable any routing areas that were disabled
            BotEnableActivateGoalAreas(&mut activategoal, qtrue as c_int);
        }
    }
    // just some basic dynamic obstacle avoidance code
    hordir[0] = moveresult.movedir[0];
    hordir[1] = moveresult.movedir[1];
    hordir[2] = 0.0;
    // if no direction just take a random direction
    if VectorNormalize(&mut hordir) < 0.1 {
        VectorSet(&mut angles, 0.0, 360.0 * random(), 0.0);
        AngleVectors(&angles, Some(&mut hordir), None, None);
    }
    //
    //if (moveresult->flags & MOVERESULT_ONTOPOFOBSTACLE) movetype = MOVE_JUMP;
    //else
    movetype = MOVE_WALK;
    // if there's an obstacle at the bot's feet and head then
    // the bot might be able to crouch through
    VectorCopy(&g.bsr(bs).origin, &mut start);
    start[2] += 18.0;
    VectorMA(&start, 5.0, &hordir, &mut end);
    VectorSet(&mut mins, -16.0, -16.0, -24.0);
    VectorSet(&mut maxs, 16.0, 16.0, 4.0);
    //
    //bsptrace = AAS_Trace(start, mins, maxs, end, bs->entitynum, MASK_PLAYERSOLID);
    //if (bsptrace.fraction >= 1) movetype = MOVE_CROUCH;
    // get the sideward vector
    CrossProduct(&hordir, &up, &mut sideward);
    //
    if g.bsr(bs).flags & BFL_AVOIDRIGHT != 0 {
        VectorNegate(&sideward.clone(), &mut sideward);
    }
    // try to crouch straight forward?
    if movetype != MOVE_CROUCH || trap_BotMoveInDirection(g.bsr(bs).ms, &hordir, 400.0, movetype, g) == 0 {
        // perform the movement
        if trap_BotMoveInDirection(g.bsr(bs).ms, &sideward, 400.0, movetype, g) == 0 {
            // flip the avoid direction flag
            g.bs(bs).flags ^= BFL_AVOIDRIGHT;
            // flip the direction
            // VectorNegate(sideward, sideward);
            VectorMA(&sideward.clone(), -1.0, &hordir, &mut sideward);
            // move in the other direction
            trap_BotMoveInDirection(g.bsr(bs).ms, &sideward, 400.0, movetype, g);
        }
    }
    //
    if g.bsr(bs).notblocked_time < FloatTime(g) - 0.4 {
        // just reset goals and hope the bot will go into another direction?
        // is this still needed??
        if ainode_is(bs, AINode_Seek_NBG, g) {
            g.bs(bs).nbg_time = 0.0;
        } else if ainode_is(bs, AINode_Seek_LTG, g) {
            g.bs(bs).ltg_time = 0.0;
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
pub fn BotAIPredictObstacles(bs: usize, goal: &bot_goal_t, g: &mut Game) -> c_int {
    let modelnum: c_int;
    let entitynum: c_int;
    let bspent: c_int;
    let mut activategoal: bot_activategoal_t = q3zero::zeroed();
    let mut route: aas_predictroute_t = q3zero::zeroed();

    if g.cv.bot_predictobstacles.integer == 0 {
        return qfalse as c_int;
    }

    // always predict when the goal change or at regular intervals
    if g.bsr(bs).predictobstacles_goalareanum == goal.areanum && g.bsr(bs).predictobstacles_time > FloatTime(g) - 6.0 {
        return qfalse as c_int;
    }
    g.bs(bs).predictobstacles_goalareanum = goal.areanum;
    g.bs(bs).predictobstacles_time = FloatTime(g);

    // predict at most 100 areas or 10 seconds ahead
    trap_AAS_PredictRoute(
        &mut route,
        g.bsr(bs).areanum,
        &g.bsr(bs).origin,
        goal.areanum,
        g.bsr(bs).tfl,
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
                entitynum = BotModelMinsMaxs(modelnum, ET_MOVER, 0, None, None, g);
                if entitynum != 0 {
                    //NOTE: BotGetActivateGoal already checks if the door is open or not
                    bspent = BotGetActivateGoal(bs, entitynum, &mut activategoal, g);
                    if bspent != 0 {
                        //
                        if g.bsr(bs).activatestack.is_some() && activate_top(bs, g).inuse == 0 {
                            g.bs(bs).activatestack = Idx::NONE;
                        }
                        // if not already trying to activate this entity
                        if BotIsGoingToActivateEntity(bs, activategoal.goal.entitynum, g) == 0 {
                            //
                            //BotAI_Print(PRT_MESSAGE, "blocked by mover model %d, entity %d ?\n", modelnum, entitynum);
                            //
                            BotGoForActivateGoal(bs, &mut activategoal, g);
                            return qtrue as c_int;
                        } else {
                            // enable any routing areas that were disabled
                            BotEnableActivateGoalAreas(&mut activategoal, qtrue as c_int);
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
    qfalse as c_int
}

/*
==================
BotCheckConsoleMessages
==================
*/
pub fn BotCheckConsoleMessages(bs: usize, g: &mut Game) {
    let mut botname: [c_char; MAX_NETNAME as usize] = [0; MAX_NETNAME as usize];
    let mut message: [c_char; MAX_MESSAGE_SIZE as usize] = [0; MAX_MESSAGE_SIZE as usize];
    let mut netname: [c_char; MAX_NETNAME as usize] = [0; MAX_NETNAME as usize];
    let mut ptr: usize;
    let mut chat_reply: f32;
    let mut context: c_int;
    let mut handle: c_int;
    let mut m: bot_consolemessage_t = q3zero::zeroed();
    let mut match_: bot_match_t = q3zero::zeroed();

    //the name of this bot
    ClientName(g.bsr(bs).client, &mut botname);
    //
    loop {
        handle = trap_BotNextConsoleMessage(g.bsr(bs).cs, &mut m);
        if handle == 0 {
            break;
        }
        //if the chat state is flooded with messages the bot will read them quickly
        if trap_BotNumConsoleMessages(g.bsr(bs).cs) < 10 {
            //if it is a chat message the bot needs some time to read it
            if m.type_ == CMS_CHAT && m.time > FloatTime(g) - (1.0 + random()) {
                break;
            }
        }
        //
        ptr = 0;
        //if it is a chat message then don't unify white spaces and don't
        //replace synonyms in the netname
        if m.type_ == CMS_CHAT {
            //
            if trap_BotFindMatch(&cstr(&m.message), &mut match_, MTCONTEXT_REPLYCHAT as c_ulong) != 0 {
                // found in the C: the offset is a (signed) char, so an
                // offset of 128 or more points before the message; here it
                // is taken as unsigned, inside the message
                ptr = match_.variables[MESSAGE as usize].offset as u8 as usize;
            }
        }
        //unify the white spaces in the message
        trap_UnifyWhiteSpaces(&mut m.message[ptr..]);
        //replace synonyms in the right context
        context = BotSynonymContext(bs, g);
        trap_BotReplaceSynonyms(&mut m.message[ptr..], context as c_ulong);
        //if there's no match
        if BotMatchMessage(bs, &cstr(&m.message), g) == 0 {
            //if it is a chat message
            if m.type_ == CMS_CHAT && g.cv.bot_nochat.integer == 0 {
                //
                if trap_BotFindMatch(&cstr(&m.message), &mut match_, MTCONTEXT_REPLYCHAT as c_ulong) == 0 {
                    trap_BotRemoveConsoleMessage(g.bsr(bs).cs, handle);
                    continue;
                }
                //don't use eliza chats with team messages
                if match_.subtype & ST_TEAM != 0 {
                    trap_BotRemoveConsoleMessage(g.bsr(bs).cs, handle);
                    continue;
                }
                //
                trap_BotMatchVariable(&mut match_, NETNAME, &mut netname);
                trap_BotMatchVariable(&mut match_, MESSAGE, &mut message);
                //if this is a message from the bot self
                if g.bsr(bs).client == ClientFromName(&cstr(&netname), g) {
                    trap_BotRemoveConsoleMessage(g.bsr(bs).cs, handle);
                    continue;
                }
                //unify the message
                trap_UnifyWhiteSpaces(&mut message);
                //
                trap_Cvar_Update(&mut g.cv.bot_testrchat);
                if g.cv.bot_testrchat.integer != 0 {
                    //
                    trap_BotLibVarSet(c"bot_testrchat", c"1");
                    //if bot replies with a chat message
                    if trap_BotReplyChat(
                        g.bsr(bs).cs,
                        &cstr(&message),
                        context,
                        CONTEXT_REPLY,
                        [None, None, None, None, None, None, Some(&cstr(&botname)), Some(&cstr(&netname))],
                    ) != 0
                    {
                        botai_print!(PRT_MESSAGE, c"------------------------\n");
                    } else {
                        botai_print!(PRT_MESSAGE, c"**** no valid reply ****\n");
                    }
                }
                //if at a valid chat position and not chatting already and not in teamplay
                else if !ainode_is(bs, AINode_Stand, g) && BotValidChatPosition(bs, g) != 0 && TeamPlayIsOn(g) == 0 {
                    chat_reply = trap_Characteristic_BFloat(g.bsr(bs).character, CHARACTERISTIC_CHAT_REPLY, 0.0, 1.0);
                    if random() < 1.5 / (NumBots(g).wrapping_add(1)) as f32 && random() < chat_reply {
                        //if bot replies with a chat message
                        if trap_BotReplyChat(
                            g.bsr(bs).cs,
                            &cstr(&message),
                            context,
                            CONTEXT_REPLY,
                            [None, None, None, None, None, None, Some(&cstr(&botname)), Some(&cstr(&netname))],
                        ) != 0
                        {
                            //remove the console message
                            trap_BotRemoveConsoleMessage(g.bsr(bs).cs, handle);
                            g.bs(bs).stand_time = FloatTime(g) + BotChatTime(bs, g);
                            AIEnter_Stand(bs, c"BotCheckConsoleMessages: reply chat", g);
                            //EA_Say(bs->client, bs->cs.chatmessage);
                            break;
                        }
                    }
                }
            }
        }
        //remove the console message
        trap_BotRemoveConsoleMessage(g.bsr(bs).cs, handle);
    }
}

/*
==================
BotCheckEvents
==================
*/
pub fn BotCheckForGrenades(bs: usize, state: &entityState_t, g: &mut Game) {
    // if this is not a grenade
    if state.eType != ET_MISSILE || state.weapon != WP_GRENADE_LAUNCHER {
        return;
    }
    // try to avoid the grenade
    trap_BotAddAvoidSpot(g.bsr(bs).ms, &state.pos.trBase, 160.0, AVOID_ALWAYS);
}

/*
==================
BotCheckForProxMines
==================
*/
#[cfg(missionpack)]
pub fn BotCheckForProxMines(bs: usize, state: &entityState_t, g: &mut Game) {
    // if this is not a prox mine
    if state.eType != ET_MISSILE || state.weapon != WP_PROX_LAUNCHER {
        return;
    }
    // if this prox mine is from someone on our own team
    if state.generic1 == BotTeam(bs, g) {
        return;
    }
    // if the bot doesn't have a weapon to deactivate the mine
    if !(g.bsr(bs).inventory[INVENTORY_PLASMAGUN as usize] > 0 && g.bsr(bs).inventory[INVENTORY_CELLS as usize] > 0)
        && !(g.bsr(bs).inventory[INVENTORY_ROCKETLAUNCHER as usize] > 0
            && g.bsr(bs).inventory[INVENTORY_ROCKETS as usize] > 0)
        && !(g.bsr(bs).inventory[INVENTORY_BFG10K as usize] > 0 && g.bsr(bs).inventory[INVENTORY_BFGAMMO as usize] > 0)
    {
        return;
    }
    // try to avoid the prox mine
    trap_BotAddAvoidSpot(g.bsr(bs).ms, &state.pos.trBase, 160.0, AVOID_ALWAYS);
    //
    if g.bsr(bs).numproxmines >= MAX_PROXMINES {
        return;
    }
    let n = g.bsr(bs).numproxmines as usize;
    g.bs(bs).proxmines[n] = state.number;
    g.bs(bs).numproxmines += 1;
}

/*
==================
BotCheckForKamikazeBody
==================
*/
#[cfg(missionpack)]
pub fn BotCheckForKamikazeBody(bs: usize, state: &entityState_t, g: &mut Game) {
    // if this entity is not wearing the kamikaze
    if state.eFlags & EF_KAMIKAZE == 0 {
        return;
    }
    // if this entity isn't dead
    if state.eFlags & EF_DEAD == 0 {
        return;
    }
    //remember this kamikaze body
    g.bs(bs).kamikazebody = state.number;
}

/*
==================
BotCheckEvents
==================
*/
pub fn BotCheckEvents(bs: usize, state: &entityState_t, g: &mut Game) {
    let event: c_int;
    let mut buf: [c_char; 128] = [0; 128];
    #[cfg(missionpack)]
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();

    //NOTE: this sucks, we're accessing the gentity_t directly
    //but there's no other fast way to do it right now
    if g.bsr(bs).entityeventTime[state.number as usize] == g.ents[state.number as usize].eventTime {
        return;
    }
    g.bs(bs).entityeventTime[state.number as usize] = g.ents[state.number as usize].eventTime;
    //if it's an event only entity
    if state.eType > ET_EVENTS {
        event = state.eType.wrapping_sub(ET_EVENTS) & !EV_EVENT_BITS;
    } else {
        event = state.event & !EV_EVENT_BITS;
    }
    //
    match event {
        //client obituary event
        EV_OBITUARY => {
            let target: c_int;
            let attacker: c_int;
            let mod_: c_int;

            target = state.otherEntityNum;
            attacker = state.otherEntityNum2;
            mod_ = state.eventParm;
            //
            if target == g.bsr(bs).client {
                g.bs(bs).botdeathtype = mod_;
                g.bs(bs).lastkilledby = attacker;
                //
                if target == attacker || target == ENTITYNUM_NONE || target == ENTITYNUM_WORLD {
                    g.bs(bs).botsuicide = qtrue as c_int;
                } else {
                    g.bs(bs).botsuicide = qfalse as c_int;
                }
                //
                g.bs(bs).num_deaths = g.bsr(bs).num_deaths.wrapping_add(1);
            }
            //else if this client was killed by the bot
            else if attacker == g.bsr(bs).client {
                g.bs(bs).enemydeathtype = mod_;
                g.bs(bs).lastkilledplayer = target;
                g.bs(bs).killedenemy_time = FloatTime(g);
                //
                g.bs(bs).num_kills = g.bsr(bs).num_kills.wrapping_add(1);
            } else if attacker == g.bsr(bs).enemy && target == attacker {
                g.bs(bs).enemysuicide = qtrue as c_int;
            }
            //
            #[cfg(missionpack)]
            if g.ai.gametype == GT_1FCTF {
                //
                BotEntityInfo(target, &mut entinfo);
                if entinfo.powerups & (1 << PW_NEUTRALFLAG) != 0 {
                    if BotSameTeam(bs, target, g) == 0 {
                        g.bs(bs).neutralflagstatus = 3; //enemy dropped the flag
                        g.bs(bs).flagstatuschanged = qtrue as c_int;
                    }
                }
            }
        }
        EV_GLOBAL_SOUND => {
            if state.eventParm < 0 || state.eventParm > MAX_SOUNDS {
                botai_print!(PRT_ERROR, c"EV_GLOBAL_SOUND: eventParm (%d) out of range\n", state.eventParm);
                return;
            }
            trap_GetConfigstring(CS_SOUNDS + state.eventParm, &mut buf);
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
            if cstr(&buf) == c"sound/items/kamikazerespawn.wav" {
                //the kamikaze respawned so dont avoid it
                BotDontAvoid(bs, c"Kamikaze", g);
                return;
            }
            if cstr(&buf) == c"sound/items/poweruprespawn.wav" {
                //powerup respawned... go get it
                BotGoForPowerups(bs, g);
            }
        }
        EV_GLOBAL_TEAM_SOUND => {
            if g.ai.gametype == GT_CTF {
                match state.eventParm {
                    GTS_RED_CAPTURE => {
                        g.bs(bs).blueflagstatus = 0;
                        g.bs(bs).redflagstatus = 0;
                        g.bs(bs).flagstatuschanged = qtrue as c_int;
                        //see BotMatch_CTF
                    }
                    GTS_BLUE_CAPTURE => {
                        g.bs(bs).blueflagstatus = 0;
                        g.bs(bs).redflagstatus = 0;
                        g.bs(bs).flagstatuschanged = qtrue as c_int;
                        //see BotMatch_CTF
                    }
                    GTS_RED_RETURN => {
                        //blue flag is returned
                        g.bs(bs).blueflagstatus = 0;
                        g.bs(bs).flagstatuschanged = qtrue as c_int;
                    }
                    GTS_BLUE_RETURN => {
                        //red flag is returned
                        g.bs(bs).redflagstatus = 0;
                        g.bs(bs).flagstatuschanged = qtrue as c_int;
                    }
                    GTS_RED_TAKEN => {
                        //blue flag is taken
                        g.bs(bs).blueflagstatus = 1;
                        g.bs(bs).flagstatuschanged = qtrue as c_int;
                        //see BotMatch_CTF
                    }
                    GTS_BLUE_TAKEN => {
                        //red flag is taken
                        g.bs(bs).redflagstatus = 1;
                        g.bs(bs).flagstatuschanged = qtrue as c_int;
                        //see BotMatch_CTF
                    }
                    _ => {}
                }
            } else {
                #[cfg(missionpack)]
                if g.ai.gametype == GT_1FCTF {
                    match state.eventParm {
                        GTS_RED_CAPTURE => {
                            g.bs(bs).neutralflagstatus = 0;
                            g.bs(bs).flagstatuschanged = qtrue as c_int;
                        }
                        GTS_BLUE_CAPTURE => {
                            g.bs(bs).neutralflagstatus = 0;
                            g.bs(bs).flagstatuschanged = qtrue as c_int;
                        }
                        GTS_RED_RETURN => {
                            //flag has returned
                            g.bs(bs).neutralflagstatus = 0;
                            g.bs(bs).flagstatuschanged = qtrue as c_int;
                        }
                        GTS_BLUE_RETURN => {
                            //flag has returned
                            g.bs(bs).neutralflagstatus = 0;
                            g.bs(bs).flagstatuschanged = qtrue as c_int;
                        }
                        GTS_RED_TAKEN => {
                            g.bs(bs).neutralflagstatus = if BotTeam(bs, g) == TEAM_RED { 2 } else { 1 }; //FIXME: check Team_TakeFlagSound in g_team.c
                            g.bs(bs).flagstatuschanged = qtrue as c_int;
                        }
                        GTS_BLUE_TAKEN => {
                            g.bs(bs).neutralflagstatus = if BotTeam(bs, g) == TEAM_BLUE { 2 } else { 1 }; //FIXME: check Team_TakeFlagSound in g_team.c
                            g.bs(bs).flagstatuschanged = qtrue as c_int;
                        }
                        _ => {}
                    }
                }
            }
        }
        EV_PLAYER_TELEPORT_IN => {
            VectorCopy(&state.origin, &mut g.ai.lastteleport_origin);
            g.ai.lastteleport_time = FloatTime(g);
        }
        EV_GENERAL_SOUND => {
            //if this sound is played on the bot
            if state.number == g.bsr(bs).client {
                if state.eventParm < 0 || state.eventParm > MAX_SOUNDS {
                    botai_print!(PRT_ERROR, c"EV_GENERAL_SOUND: eventParm (%d) out of range\n", state.eventParm);
                    return;
                }
                //check out the sound
                trap_GetConfigstring(CS_SOUNDS + state.eventParm, &mut buf);
                //if falling into a death pit
                if cstr(&buf) == c"*falling1.wav" {
                    //if the bot has a personal teleporter
                    if g.bsr(bs).inventory[INVENTORY_TELEPORTER as usize] > 0 {
                        //use the holdable item
                        trap_EA_Use(g.bsr(bs).client);
                    }
                }
            }
        }
        EV_FOOTSTEP
        | EV_FOOTSTEP_METAL
        | EV_FOOTSPLASH
        | EV_FOOTWADE
        | EV_SWIM
        | EV_FALL_SHORT
        | EV_FALL_MEDIUM
        | EV_FALL_FAR
        | EV_STEP_4
        | EV_STEP_8
        | EV_STEP_12
        | EV_STEP_16
        | EV_JUMP_PAD
        | EV_JUMP
        | EV_TAUNT
        | EV_WATER_TOUCH
        | EV_WATER_LEAVE
        | EV_WATER_UNDER
        | EV_WATER_CLEAR
        | EV_ITEM_PICKUP
        | EV_GLOBAL_ITEM_PICKUP
        | EV_NOAMMO
        | EV_CHANGE_WEAPON
        | EV_FIRE_WEAPON => {
            //FIXME: either add to sound queue or mark player as someone making noise
        }
        EV_USE_ITEM0 | EV_USE_ITEM1 | EV_USE_ITEM2 | EV_USE_ITEM3 | EV_USE_ITEM4 | EV_USE_ITEM5 | EV_USE_ITEM6
        | EV_USE_ITEM7 | EV_USE_ITEM8 | EV_USE_ITEM9 | EV_USE_ITEM10 | EV_USE_ITEM11 | EV_USE_ITEM12
        | EV_USE_ITEM13 | EV_USE_ITEM14 => {}
        _ => {}
    }
}

/*
==================
BotCheckSnapshot
==================
*/
pub fn BotCheckSnapshot(bs: usize, g: &mut Game) {
    let mut ent: c_int;
    let mut state: entityState_t = q3zero::zeroed();

    //remove all avoid spots
    trap_BotAddAvoidSpot(g.bsr(bs).ms, &vec3_origin, 0.0, AVOID_CLEAR);
    //reset kamikaze body
    g.bs(bs).kamikazebody = 0;
    //reset number of proxmines
    g.bs(bs).numproxmines = 0;
    //
    ent = 0;
    loop {
        ent = BotAI_GetSnapshotEntity(g.bsr(bs).client, ent, &mut state, g);
        if ent == -1 {
            break;
        }
        //check the entity state for events
        BotCheckEvents(bs, &mut state, g);
        //check for grenades the bot should avoid
        BotCheckForGrenades(bs, &mut state, g);
        //
        #[cfg(missionpack)]
        {
            //check for proximity mines which the bot should deactivate
            BotCheckForProxMines(bs, &mut state, g);
            //check for dead bodies with the kamikaze effect which should be gibbed
            BotCheckForKamikazeBody(bs, &mut state, g);
        }
    }
    //check the player state for events
    BotAI_GetEntityState(g.bsr(bs).client, &mut state, g);
    //copy the player state events to the entity state
    state.event = g.bsr(bs).cur_ps.externalEvent;
    state.eventParm = g.bsr(bs).cur_ps.externalEventParm;
    //
    BotCheckEvents(bs, &mut state, g);
}

/*
==================
BotCheckAir
==================
*/
pub fn BotCheckAir(bs: usize, g: &mut Game) {
    if g.bsr(bs).inventory[INVENTORY_ENVIRONMENTSUIT as usize] <= 0 {
        let eye = g.bsr(bs).eye;
        if trap_AAS_PointContents(&eye, g) & (CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA) != 0 {
            return;
        }
    }
    g.bs(bs).lastair_time = FloatTime(g);
}

/*
==================
BotAlternateRoute
==================
*/
pub fn BotAlternateRoute(bs: usize, goal: &mut bot_goal_t, g: &mut Game) {
    let t: c_int;

    // if the bot has an alternative route goal
    if g.bsr(bs).altroutegoal.areanum != 0 {
        //
        if g.bsr(bs).reachedaltroutegoal_time != 0.0 {
            return;
        }
        // travel time towards alternative route goal
        t = trap_AAS_AreaTravelTimeToGoalArea(
            g.bsr(bs).areanum,
            &g.bsr(bs).origin,
            g.bsr(bs).altroutegoal.areanum,
            g.bsr(bs).tfl,
        );
        if t != 0 && t < 20 {
            //BotAI_Print(PRT_MESSAGE, "reached alternate route goal\n");
            g.bs(bs).reachedaltroutegoal_time = FloatTime(g);
        }
        *goal = g.bsr(bs).altroutegoal;
    }
}

/*
==================
BotGetAlternateRouteGoal
==================
*/
pub fn BotGetAlternateRouteGoal(bs: usize, base: c_int, g: &mut Game) -> c_int {
    let numaltroutegoals: c_int;
    let mut rnd: c_int;

    if base == TEAM_RED {
        numaltroutegoals = g.ai.red_numaltroutegoals;
    } else {
        numaltroutegoals = g.ai.blue_numaltroutegoals;
    }
    if numaltroutegoals == 0 {
        return qfalse as c_int;
    }
    rnd = c_ftoi(random() * numaltroutegoals as f32);
    if rnd >= numaltroutegoals {
        rnd = numaltroutegoals - 1;
    }
    let altroutegoal =
        if base == TEAM_RED { &g.ai.red_altroutegoals[rnd as usize] } else { &g.ai.blue_altroutegoals[rnd as usize] };
    let (areanum, origin) = (altroutegoal.areanum, altroutegoal.origin);
    let goal = &mut g.bs(bs).altroutegoal;
    goal.areanum = areanum;
    VectorCopy(&origin, &mut goal.origin);
    VectorSet(&mut goal.mins, -8.0, -8.0, -8.0);
    VectorSet(&mut goal.maxs, 8.0, 8.0, 8.0);
    goal.entitynum = 0;
    goal.iteminfo = 0;
    goal.number = 0;
    goal.flags = 0;
    //
    g.bs(bs).reachedaltroutegoal_time = 0.0;
    qtrue as c_int
}

/// The alternative route goals from start to the red and the blue goal
#[cfg(missionpack)]
fn setup_altroutegoals(start: bot_goal_t, red: bot_goal_t, blue: bot_goal_t, g: &mut Game) {
    g.ai.red_numaltroutegoals = trap_AAS_AlternativeRouteGoals(
        &start.origin,
        start.areanum,
        &red.origin,
        red.areanum,
        TFL_DEFAULT,
        &mut g.ai.red_altroutegoals,
        ALTROUTEGOAL_CLUSTERPORTALS | ALTROUTEGOAL_VIEWPORTALS,
    );
    g.ai.blue_numaltroutegoals = trap_AAS_AlternativeRouteGoals(
        &start.origin,
        start.areanum,
        &blue.origin,
        blue.areanum,
        TFL_DEFAULT,
        &mut g.ai.blue_altroutegoals,
        ALTROUTEGOAL_CLUSTERPORTALS | ALTROUTEGOAL_VIEWPORTALS,
    );
}

/*
==================
BotSetupAlternateRouteGoals
==================
*/
pub fn BotSetupAlternativeRouteGoals(g: &mut Game) {
    if g.ai.altroutegoals_setup != 0 {
        return;
    }
    #[cfg(missionpack)]
    {
        if g.ai.gametype == GT_CTF {
            let mut goal = g.ai.ctf_neutralflag;
            let r = trap_BotGetLevelItemGoal(-1, c"Neutral Flag", &mut goal, g);
            g.ai.ctf_neutralflag = goal;
            if r < 0 {
                botai_print!(PRT_WARNING, c"no alt routes without Neutral Flag\n");
            }
            if g.ai.ctf_neutralflag.areanum != 0 {
                //
                setup_altroutegoals(g.ai.ctf_neutralflag, g.ai.ctf_redflag, g.ai.ctf_blueflag, g);
            }
        } else if g.ai.gametype == GT_1FCTF {
            //
            setup_altroutegoals(g.ai.ctf_neutralflag, g.ai.ctf_redflag, g.ai.ctf_blueflag, g);
        } else if g.ai.gametype == GT_OBELISK {
            let mut goal = g.ai.neutralobelisk;
            let r = trap_BotGetLevelItemGoal(-1, c"Neutral Obelisk", &mut goal, g);
            g.ai.neutralobelisk = goal;
            if r < 0 {
                botai_print!(PRT_WARNING, c"Harvester without neutral obelisk\n");
            }
            //
            setup_altroutegoals(g.ai.neutralobelisk, g.ai.redobelisk, g.ai.blueobelisk, g);
        } else if g.ai.gametype == GT_HARVESTER {
            //
            setup_altroutegoals(g.ai.neutralobelisk, g.ai.redobelisk, g.ai.blueobelisk, g);
        }
    }
    g.ai.altroutegoals_setup = qtrue as c_int;
}

/*
==================
BotDeathmatchAI
==================
*/
pub fn BotDeathmatchAI(bs: usize, _thinktime: f32, g: &mut Game) {
    let mut gender: [c_char; 144] = [0; 144];
    let mut name: [c_char; 144] = [0; 144];
    let mut buf: [c_char; 144] = [0; 144];
    let mut userinfo: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];
    let mut i: c_int;

    //if the bot has just been setup
    if g.bsr(bs).setupcount > 0 {
        g.bs(bs).setupcount -= 1;
        if g.bsr(bs).setupcount > 0 {
            return;
        }
        //get the gender characteristic
        trap_Characteristic_String(g.bsr(bs).character, CHARACTERISTIC_GENDER, &mut gender);
        //set the bot gender
        trap_GetUserinfo(g.bsr(bs).client, &mut userinfo);
        Info_SetValueForKey(&mut userinfo, c"sex", &cstr(&gender));
        trap_SetUserinfo(g.bsr(bs).client, &cstr(&userinfo));
        //set the team
        if g.bsr(bs).map_restart == 0 && g.cv.g_gametype.integer != GT_TOURNAMENT {
            com_sprintf!(&mut buf, c"team %s", &g.bsr(bs).settings.team);
            trap_EA_Command(g.bsr(bs).client, &cstr(&buf), g);
        }
        //set the chat gender
        if gender[0] == b'm' as c_char {
            trap_BotSetChatGender(g.bsr(bs).cs, CHAT_GENDERMALE);
        } else if gender[0] == b'f' as c_char {
            trap_BotSetChatGender(g.bsr(bs).cs, CHAT_GENDERFEMALE);
        } else {
            trap_BotSetChatGender(g.bsr(bs).cs, CHAT_GENDERLESS);
        }
        //set the chat name
        ClientName(g.bsr(bs).client, &mut name);
        trap_BotSetChatName(g.bsr(bs).cs, &cstr(&name), g.bsr(bs).client);
        //
        g.bs(bs).lastframe_health = g.bsr(bs).inventory[INVENTORY_HEALTH as usize];
        g.bs(bs).lasthitcount = g.bsr(bs).cur_ps.persistant[PERS_HITS as usize];
        //
        g.bs(bs).setupcount = 0;
        //
        BotSetupAlternativeRouteGoals(g);
    }
    //no ideal view set
    g.bs(bs).flags &= !BFL_IDEALVIEWSET;
    //
    if BotIntermission(bs, g) == 0 {
        //set the teleport time
        BotSetTeleportTime(bs, g);
        //update some inventory values
        BotUpdateInventory(bs, g);
        //check out the snapshot
        BotCheckSnapshot(bs, g);
        //check for air
        BotCheckAir(bs, g);
    }
    //check the console messages
    BotCheckConsoleMessages(bs, g);
    //if not in the intermission and not in observer mode
    if BotIntermission(bs, g) == 0 && BotIsObserver(bs, g) == 0 {
        //do team AI
        BotTeamAI(bs, g);
    }
    //if the bot has no ai node
    if g.bsr(bs).ainode.is_none() {
        AIEnter_Seek_LTG(bs, c"BotDeathmatchAI: no ai node", g);
    }
    //if the bot entered the game less than 8 seconds ago
    if g.bsr(bs).entergamechat == 0 && g.bsr(bs).entergame_time > FloatTime(g) - 8.0 {
        if BotChat_EnterGame(bs, g) != 0 {
            g.bs(bs).stand_time = FloatTime(g) + BotChatTime(bs, g);
            AIEnter_Stand(bs, c"BotDeathmatchAI: chat enter game", g);
        }
        g.bs(bs).entergamechat = qtrue as c_int;
    }
    //reset the node switches from the previous frame
    BotResetNodeSwitches(g);
    //execute AI nodes
    i = 0;
    while i < MAX_NODESWITCHES {
        // found in the C: a NULL ainode would be called; that is a G_Error here
        let node = match g.bsr(bs).ainode {
            Some(f) => f,
            None => {
                g_error!(c"BotDeathmatchAI: no ai node");
                return;
            }
        };
        if node(bs, g) != 0 {
            break;
        }
        i += 1;
    }
    //if the bot removed itself :)
    if g.bsr(bs).inuse == 0 {
        return;
    }
    //if the bot executed too many AI nodes
    if i >= MAX_NODESWITCHES {
        trap_BotDumpGoalStack(g.bsr(bs).gs);
        trap_BotDumpAvoidGoals(g.bsr(bs).gs);
        BotDumpNodeSwitches(bs, g);
        ClientName(g.bsr(bs).client, &mut name);
        botai_print!(
            PRT_ERROR,
            c"%s at %1.1f switched more than %d AI nodes\n",
            &name,
            FloatTime(g) as f64,
            MAX_NODESWITCHES,
        );
    }
    //
    g.bs(bs).lastframe_health = g.bsr(bs).inventory[INVENTORY_HEALTH as usize];
    g.bs(bs).lasthitcount = g.bsr(bs).cur_ps.persistant[PERS_HITS as usize];
}

/*
==================
BotSetEntityNumForGoal
==================
*/
#[cfg_attr(not(missionpack), allow(dead_code))] // used by MISSIONPACK code only
pub fn BotSetEntityNumForGoal(goal: &mut bot_goal_t, classname: &CStr, g: &Game) {
    let mut i: c_int;
    let mut dir: vec3_t = [0.0; 3];

    i = 0;
    while i < g.level.num_entities {
        let ent = &g.ents[i as usize];
        // (the C skips the entities whose classname matches; a NULL one never matches)
        if ent.inuse != 0 && ent.classname.map_or(true, |c| Q_stricmp(c, classname) != 0) {
            VectorSubtract(&goal.origin, &ent.s.origin, &mut dir);
            if VectorLengthSquared(&dir) < (10 * 10) as f32 {
                goal.entitynum = i;
                return;
            }
        }
        i += 1;
    }
}

/*
==================
BotSetupDeathmatchAI
==================
*/
pub fn BotSetupDeathmatchAI(g: &mut Game) {
    let mut ent: c_int;
    let mut modelnum: c_int;
    let mut model: [c_char; 128] = [0; 128];

    g.ai.gametype = trap_Cvar_VariableIntegerValue(c"g_gametype");
    g.ai.maxclients = trap_Cvar_VariableIntegerValue(c"sv_maxclients");

    trap_Cvar_Register(Some(&mut g.cv.bot_rocketjump), c"bot_rocketjump", c"1", 0);
    trap_Cvar_Register(Some(&mut g.cv.bot_grapple), c"bot_grapple", c"0", 0);
    trap_Cvar_Register(Some(&mut g.cv.bot_fastchat), c"bot_fastchat", c"0", 0);
    trap_Cvar_Register(Some(&mut g.cv.bot_nochat), c"bot_nochat", c"0", 0);
    trap_Cvar_Register(Some(&mut g.cv.bot_testrchat), c"bot_testrchat", c"0", 0);
    trap_Cvar_Register(Some(&mut g.cv.bot_challenge), c"bot_challenge", c"0", 0);
    trap_Cvar_Register(Some(&mut g.cv.bot_predictobstacles), c"bot_predictobstacles", c"1", 0);
    trap_Cvar_Register(Some(&mut g.cv.g_spSkill), c"g_spSkill", c"2", 0);
    //
    if g.ai.gametype == GT_CTF {
        let mut goal = g.ai.ctf_redflag;
        let r = trap_BotGetLevelItemGoal(-1, c"Red Flag", &mut goal, g);
        g.ai.ctf_redflag = goal;
        if r < 0 {
            botai_print!(PRT_WARNING, c"CTF without Red Flag\n");
        }
        let mut goal = g.ai.ctf_blueflag;
        let r = trap_BotGetLevelItemGoal(-1, c"Blue Flag", &mut goal, g);
        g.ai.ctf_blueflag = goal;
        if r < 0 {
            botai_print!(PRT_WARNING, c"CTF without Blue Flag\n");
        }
    } else {
        #[cfg(missionpack)]
        if g.ai.gametype == GT_1FCTF {
            let mut goal = g.ai.ctf_neutralflag;
            let r = trap_BotGetLevelItemGoal(-1, c"Neutral Flag", &mut goal, g);
            g.ai.ctf_neutralflag = goal;
            if r < 0 {
                botai_print!(PRT_WARNING, c"One Flag CTF without Neutral Flag\n");
            }
            let mut goal = g.ai.ctf_redflag;
            let r = trap_BotGetLevelItemGoal(-1, c"Red Flag", &mut goal, g);
            g.ai.ctf_redflag = goal;
            if r < 0 {
                botai_print!(PRT_WARNING, c"CTF without Red Flag\n");
            }
            let mut goal = g.ai.ctf_blueflag;
            let r = trap_BotGetLevelItemGoal(-1, c"Blue Flag", &mut goal, g);
            g.ai.ctf_blueflag = goal;
            if r < 0 {
                botai_print!(PRT_WARNING, c"CTF without Blue Flag\n");
            }
        } else if g.ai.gametype == GT_OBELISK {
            let mut goal = g.ai.redobelisk;
            let r = trap_BotGetLevelItemGoal(-1, c"Red Obelisk", &mut goal, g);
            g.ai.redobelisk = goal;
            if r < 0 {
                botai_print!(PRT_WARNING, c"Obelisk without red obelisk\n");
            }
            {
                let mut goal = g.ai.redobelisk;
                BotSetEntityNumForGoal(&mut goal, c"team_redobelisk", g);
                g.ai.redobelisk = goal;
            }
            let mut goal = g.ai.blueobelisk;
            let r = trap_BotGetLevelItemGoal(-1, c"Blue Obelisk", &mut goal, g);
            g.ai.blueobelisk = goal;
            if r < 0 {
                botai_print!(PRT_WARNING, c"Obelisk without blue obelisk\n");
            }
            {
                let mut goal = g.ai.blueobelisk;
                BotSetEntityNumForGoal(&mut goal, c"team_blueobelisk", g);
                g.ai.blueobelisk = goal;
            }
        } else if g.ai.gametype == GT_HARVESTER {
            let mut goal = g.ai.redobelisk;
            let r = trap_BotGetLevelItemGoal(-1, c"Red Obelisk", &mut goal, g);
            g.ai.redobelisk = goal;
            if r < 0 {
                botai_print!(PRT_WARNING, c"Harvester without red obelisk\n");
            }
            {
                let mut goal = g.ai.redobelisk;
                BotSetEntityNumForGoal(&mut goal, c"team_redobelisk", g);
                g.ai.redobelisk = goal;
            }
            let mut goal = g.ai.blueobelisk;
            let r = trap_BotGetLevelItemGoal(-1, c"Blue Obelisk", &mut goal, g);
            g.ai.blueobelisk = goal;
            if r < 0 {
                botai_print!(PRT_WARNING, c"Harvester without blue obelisk\n");
            }
            {
                let mut goal = g.ai.blueobelisk;
                BotSetEntityNumForGoal(&mut goal, c"team_blueobelisk", g);
                g.ai.blueobelisk = goal;
            }
            let mut goal = g.ai.neutralobelisk;
            let r = trap_BotGetLevelItemGoal(-1, c"Neutral Obelisk", &mut goal, g);
            g.ai.neutralobelisk = goal;
            if r < 0 {
                botai_print!(PRT_WARNING, c"Harvester without neutral obelisk\n");
            }
            {
                let mut goal = g.ai.neutralobelisk;
                BotSetEntityNumForGoal(&mut goal, c"team_neutralobelisk", g);
                g.ai.neutralobelisk = goal;
            }
        }
    }

    g.ai.max_bspmodelindex = 0;
    ent = trap_AAS_NextBSPEntity(0);
    while ent != 0 {
        if trap_AAS_ValueForBSPEpairKey(ent, c"model", &mut model) == 0 {
            ent = trap_AAS_NextBSPEntity(ent);
            continue;
        }
        if model[0] == b'*' as c_char {
            modelnum = atoi(&cstr(&model[1..]));
            if modelnum > g.ai.max_bspmodelindex {
                g.ai.max_bspmodelindex = modelnum;
            }
        }
        ent = trap_AAS_NextBSPEntity(ent);
    }
    //initialize the waypoint heap
    BotInitWaypoints(g);
}
