//! ai_dmnet.c: the bot's AI network, the state machine of the deathmatch
//! bot: the AINode_* functions (stored in bs->ainode, run by
//! BotDeathmatchAI until one returns true) and the AIEnter_* transitions
//! that switch nodes (each recorded by BotRecordNodeSwitch, dumped when a
//! bot switches nodes too often in a frame): intermission, observer,
//! stand (chatting), respawn, seek long term goal, seek nearby goal,
//! activate an entity (buttons, shootable triggers), and the battle nodes
//! fight, chase, retreat and nearby goal while fighting. Also the long term
//! goal logic for team play (help, accompany, defend, kill, get an item,
//! camp, patrol, lead, and the CTF / 1FCTF / Overload / Harvester goals),
//! air goals, and clearing proximity mines and kamikaze bodies on the path.
//!
//! Found in the C:
//! - BotDumpNodeSwitches hands each recorded switch to BotAI_Print as the
//!   format; the text holds the bot's name and the node strings, so a '%'
//!   in a name would be read as a conversion. Here they are printed with
//!   "%s" (the same output for every text without '%').
//! - BotRecordNodeSwitch writes nodeswitch[numnodeswitches] with no bound:
//!   the array has MAX_NODESWITCHES + 1 entries, and numnodeswitches is
//!   reset only once a frame by BotDeathmatchAI, while switches recorded
//!   before the reset (other bots, console message replies) and the up to
//!   MAX_NODESWITCHES node runs of a frame add to it, so it can run past
//!   the array (into the following data). Here a switch past the array is
//!   not stored (numnodeswitches still counts it) and BotDumpNodeSwitches
//!   prints only the stored ones.
//! - BotGetLongTermGoal (LTG_PATROL) strcats the names of all the patrol
//!   points (up to 31 characters each, plus " to ") into a 256 byte
//!   buffer, unbounded: here the text is cut at the buffer's end
//!   (Q_strcat), the same for every patrol that fits.
//! - AINode_Battle_Chase builds the chase goal on the stack setting only
//!   the origin, area, bounds and entity number: number, flags and
//!   iteminfo are uninitialised when it goes to trap_BotTouchingGoal,
//!   BotNearbyGoal (as the long term goal of trap_BotChooseNBGItem),
//!   trap_BotMoveToGoal and trap_BotMovementViewTarget (botlib reads none
//!   of them there). Here every local starts zeroed.
//! - The nodes' moveresult (AINode_Seek_ActivateEntity, Seek_NBG,
//!   Seek_LTG, Battle_Chase, Battle_Retreat, Battle_NBG) is uninitialised
//!   in the C, and trap_BotMoveToGoal does not always set movedir: when
//!   trap_BotMovementViewTarget then finds no target the C turns the bot
//!   to vectoangles(moveresult.movedir) of stack leftovers (the bot
//!   lockstep met it in AINode_Seek_NBG: the C's view angles changed from
//!   run to run). Here moveresult starts zeroed.
//!   (This may change after the gameplay comparison with the 1.32 QVM.)
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use q3core::cstr_raw::cstr;

/// `BotEntityVisible(bs->entitynum, bs->eye, bs->viewangles, fov, ent)`
fn bot_entity_visible(bs: usize, fov: f32, ent: c_int, g: &mut Game) -> f32 {
    let (en, eye, va) = { let b = g.bs(bs); (b.entitynum, b.eye, b.viewangles) };
    BotEntityVisible(en, &eye, &va, fov, ent, g)
}

/// botai_initial_chat! for this file: the variables are evaluated (they
/// use `g` too) before `g` is lent to BotAI_BotInitialChat
macro_rules! botai_initial_chat {
    ($g:expr, $bs:expr, $type:expr $(, $a:expr)* $(,)?) => {{
        let __vars: Vec<CString> = vec![$(::std::convert::AsRef::<CStr>::as_ref(&$a).to_owned()),*];
        let __refs: Vec<&CStr> = __vars.iter().map(|c| c.as_c_str()).collect();
        $crate::game::ai_main::BotAI_BotInitialChat($bs, $type, &__refs, $g)
    }};
}

// ../../ui/menudef.h: the voice chats
const VOICECHAT_ONGETFLAG: &CStr = c"ongetflag"; // I'm getting the flag
#[cfg_attr(not(missionpack), allow(dead_code))] // used by MISSIONPACK code only
const VOICECHAT_ONOFFENSE: &CStr = c"onoffense"; // I'm on offense
const VOICECHAT_ONDEFENSE: &CStr = c"ondefense"; // I'm on defense
const VOICECHAT_ONRETURNFLAG: &CStr = c"onreturnflag"; // I'm returning our flag
const VOICECHAT_INPOSITION: &CStr = c"inposition"; // I'm in position
const VOICECHAT_YES: &CStr = c"yes"; // yes, affirmative, etc.

//goal flag, see be_ai_goal.h for the other GFL_*
const GFL_AIR: c_int = 128;

/// `VectorLengthSquared(v) < Square(n)` and the like: Square of an int
/// constant is an int, compared as a float
#[inline(always)]
fn Square(x: c_int) -> f32 {
    (x * x) as f32
}

/*
==================
BotResetNodeSwitches
==================
*/
pub fn BotResetNodeSwitches(g: &mut Game) {
    g.ai.numnodeswitches = 0;
}

/*
==================
BotDumpNodeSwitches
==================
*/
pub fn BotDumpNodeSwitches(bs: usize, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_NETNAME as usize];

    ClientName(g.bs(bs).client, &mut netname);
    botai_print!(
        PRT_MESSAGE,
        c"%s at %1.1f switched more than %d AI nodes\n",
        cstr(&netname),
        FloatTime(g) as f64,
        MAX_NODESWITCHES as c_int,
    );
    let mut i: c_int = 0;
    // only the stored switches (see the module comment)
    while i < g.ai.numnodeswitches && i <= MAX_NODESWITCHES {
        // the C passes the text as the format (see the module comment)
        botai_print!(PRT_MESSAGE, c"%s", &g.ai.nodeswitch[i as usize]);
        i += 1;
    }
    botai_print!(PRT_FATAL, c"");
}

/*
==================
BotRecordNodeSwitch
==================
*/
pub fn BotRecordNodeSwitch(
    bs: usize,
    node: &CStr,
    str: &CStr,
    s: &CStr,
    g: &mut Game,
) {
    let mut netname = [0 as c_char; MAX_NETNAME as usize];

    ClientName(g.bs(bs).client, &mut netname);
    // the C writes past the array too (see the module comment)
    if g.ai.numnodeswitches >= 0 && g.ai.numnodeswitches <= MAX_NODESWITCHES {
        let text = va!(c"%s at %2.1f entered %s: %s from %s\n", cstr(&netname), FloatTime(g) as f64, node, str, s);
        let i = g.ai.numnodeswitches as usize;
        Com_sprintf(&mut g.ai.nodeswitch[i], &text);
    }
    g.ai.numnodeswitches = g.ai.numnodeswitches.wrapping_add(1);
}

/*
==================
BotGetAirGoal
==================
*/
pub fn BotGetAirGoal(bs: usize, goal: &mut bot_goal_t, g: &mut Game) -> c_int {
    let mut bsptrace: bsp_trace_t = q3zero::zeroed();
    let mut end: vec3_t = [0.0; 3];
    let mins: vec3_t = [-15.0, -15.0, -2.0];
    let maxs: vec3_t = [15.0, 15.0, 2.0];

    //trace up until we hit solid
    let origin = g.bs(bs).origin;
    let entitynum = g.bs(bs).entitynum;
    VectorCopy(&origin, &mut end);
    end[2] += 1000.0;
    BotAI_Trace(
        &mut bsptrace,
        &origin,
        &mins,
        &maxs,
        &end,
        entitynum,
        CONTENTS_SOLID | CONTENTS_PLAYERCLIP,
        g);
    //trace down until we hit water
    VectorCopy(&bsptrace.endpos, &mut end);
    BotAI_Trace(
        &mut bsptrace,
        &end,
        &mins,
        &maxs,
        &origin,
        entitynum,
        CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA,
        g);
    //if we found the water surface
    if bsptrace.fraction > 0.0 {
        let areanum = BotPointAreaNum(&bsptrace.endpos);
        if areanum != 0 {
            VectorCopy(&bsptrace.endpos, &mut goal.origin);
            goal.origin[2] -= 2.0;
            goal.areanum = areanum;
            goal.mins[0] = -15.0;
            goal.mins[1] = -15.0;
            goal.mins[2] = -1.0;
            goal.maxs[0] = 15.0;
            goal.maxs[1] = 15.0;
            goal.maxs[2] = 1.0;
            goal.flags = GFL_AIR;
            goal.number = 0;
            goal.iteminfo = 0;
            goal.entitynum = 0;
            return qtrue as c_int;
        }
    }
    qfalse as c_int
}

/// `trap_BotChooseNBGItem(bs->gs, bs->origin, bs->inventory, tfl, ltg, range)`
fn BotChooseNBGItem(bs: usize, tfl: c_int, ltg: Option<&bot_goal_t>, range: f32, g: &mut Game) -> c_int {
    let (gs, origin, inventory) = { let b = g.bs(bs); (b.gs, b.origin, b.inventory) };
    trap_BotChooseNBGItem(gs, &origin, &inventory, tfl, ltg, range, g)
}

/*
==================
BotGoForAir
==================
*/
pub fn BotGoForAir(bs: usize, tfl: c_int, ltg: Option<&bot_goal_t>, range: f32, g: &mut Game) -> c_int {
    let mut goal: bot_goal_t = q3zero::zeroed();

    //if the bot needs air
    if g.bs(bs).lastair_time < FloatTime(g) - 6.0 {
        //
        //if we can find an air goal
        if BotGetAirGoal(bs, &mut goal, g) != 0 {
            trap_BotPushGoal(g.bs(bs).gs, &goal);
            return qtrue as c_int;
        } else {
            //get a nearby goal outside the water
            while BotChooseNBGItem(bs, tfl, ltg, range, g) != 0 {
                trap_BotGetTopGoal(g.bs(bs).gs, &mut goal);
                //if the goal is not in water
                if trap_AAS_PointContents(&goal.origin, g) & (CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA) == 0 {
                    return qtrue as c_int;
                }
                trap_BotPopGoal(g.bs(bs).gs);
            }
            trap_BotResetAvoidGoals(g.bs(bs).gs);
        }
    }
    qfalse as c_int
}

/*
==================
BotNearbyGoal
==================
*/
pub fn BotNearbyGoal(
    bs: usize,
    tfl: c_int,
    ltg: Option<&bot_goal_t>,
    mut range: f32,
    g: &mut Game,
) -> c_int {
    //check if the bot should go for air
    if BotGoForAir(bs, tfl, ltg, range, g) != 0 {
        return qtrue as c_int;
    }
    //if the bot is carrying the enemy flag
    if BotCTFCarryingFlag(bs, g) != 0 {
        //if the bot is just a few secs away from the base
        let b = g.bs(bs);
        if trap_AAS_AreaTravelTimeToGoalArea(b.areanum, &b.origin, b.teamgoal.areanum, TFL_DEFAULT) < 300 {
            //make the range really small
            range = 50.0;
        }
    }
    //
    let ret = BotChooseNBGItem(bs, tfl, ltg, range, g);
    /*
    if (ret)
    {
        char buf[128];
        //get the goal at the top of the stack
        trap_BotGetTopGoal(bs->gs, &goal);
        trap_BotGoalName(goal.number, buf, sizeof(buf));
        BotAI_Print(PRT_MESSAGE, "%1.1f: new nearby goal %s\n", FloatTime(g), buf);
    }
    */
    ret
}

/*
==================
BotReachedGoal
==================
*/
pub fn BotReachedGoal(bs: usize, goal: &bot_goal_t, g: &mut Game) -> c_int {
    if goal.flags & GFL_ITEM != 0 {
        //if touching the goal
        if ({ let o = g.bs(bs).origin; trap_BotTouchingGoal(&o, goal, g) }) != 0 {
            if goal.flags & GFL_DROPPED == 0 {
                trap_BotSetAvoidGoalTime(g.bs(bs).gs, goal.number, -1.0);
            }
            return qtrue as c_int;
        }
        //if the goal isn't there
        let (en, eye, va) = { let b = g.bs(bs); (b.entitynum, b.eye, b.viewangles) };
        if trap_BotItemGoalInVisButNotVisible(en, &eye, &va, goal, g) != 0 {
            /*
            float avoidtime;
            int t;

            avoidtime = trap_BotAvoidGoalTime(bs->gs, goal->number);
            if (avoidtime > 0) {
                t = trap_AAS_AreaTravelTimeToGoalArea(bs->areanum, bs->origin, goal->areanum, bs->tfl);
                if ((float) t * 0.009 < avoidtime)
                    return qtrue as c_int;
            }
            */
            return qtrue as c_int;
        }
        //if in the goal area and below or above the goal and not swimming
        if g.bs(bs).areanum == goal.areanum {
            if g.bs(bs).origin[0] > goal.origin[0] + goal.mins[0]
                && g.bs(bs).origin[0] < goal.origin[0] + goal.maxs[0]
            {
                if g.bs(bs).origin[1] > goal.origin[1] + goal.mins[1]
                    && g.bs(bs).origin[1] < goal.origin[1] + goal.maxs[1]
                {
                    if ({ let o = g.bs(bs).origin; trap_AAS_Swimming(&o, g) }) == 0 {
                        return qtrue as c_int;
                    }
                }
            }
        }
    } else if goal.flags & GFL_AIR != 0 {
        //if touching the goal
        if ({ let o = g.bs(bs).origin; trap_BotTouchingGoal(&o, goal, g) }) != 0 {
            return qtrue as c_int;
        }
        //if the bot got air
        if g.bs(bs).lastair_time > FloatTime(g) - 1.0 {
            return qtrue as c_int;
        }
    } else {
        //if touching the goal
        if ({ let o = g.bs(bs).origin; trap_BotTouchingGoal(&o, goal, g) }) != 0 {
            return qtrue as c_int;
        }
    }
    qfalse as c_int
}

/*
==================
BotGetItemLongTermGoal
==================
*/
pub fn BotGetItemLongTermGoal(bs: usize, tfl: c_int, goal: &mut bot_goal_t, g: &mut Game) -> c_int {
    //if the bot has no goal
    if trap_BotGetTopGoal(g.bs(bs).gs, &mut *goal) == 0 {
        //BotAI_Print(PRT_MESSAGE, "no ltg on stack\n");
        g.bs(bs).ltg_time = 0.0;
    }
    //if the bot touches the current goal
    else if BotReachedGoal(bs, goal, g) != 0 {
        BotChooseWeapon(bs, g);
        g.bs(bs).ltg_time = 0.0;
    }
    //if it is time to find a new long term goal
    if g.bs(bs).ltg_time < FloatTime(g) {
        //pop the current goal from the stack
        trap_BotPopGoal(g.bs(bs).gs);
        //BotAI_Print(PRT_MESSAGE, "%s: choosing new ltg\n", ClientName(bs->client, netname, sizeof(netname)));
        //choose a new goal
        //BotAI_Print(PRT_MESSAGE, "%6.1f client %d: BotChooseLTGItem\n", FloatTime(g), bs->client);
        if ({ let (gs, origin, inventory) = { let b = g.bs(bs); (b.gs, b.origin, b.inventory) }; trap_BotChooseLTGItem(gs, &origin, &inventory, tfl, g) }) != 0 {
            /*
            char buf[128];
            //get the goal at the top of the stack
            trap_BotGetTopGoal(bs->gs, goal);
            trap_BotGoalName(goal->number, buf, sizeof(buf));
            BotAI_Print(PRT_MESSAGE, "%1.1f: new long term goal %s\n", FloatTime(g), buf);
            */
            g.bs(bs).ltg_time = FloatTime(g) + 20.0;
        } else {
            //the bot gets sorta stuck with all the avoid timings, shouldn't happen though
            //
            //trap_BotDumpAvoidGoals(bs->gs);
            //reset the avoid goals and the avoid reach
            trap_BotResetAvoidGoals(g.bs(bs).gs);
            trap_BotResetAvoidReach(g.bs(bs).ms, g);
        }
        //get the goal at the top of the stack
        return trap_BotGetTopGoal(g.bs(bs).gs, &mut *goal);
    }
    qtrue as c_int
}

/// The team goal for a team mate seen at entinfo (if the entity
/// information is valid, entity in PVS): the update the C repeats for
/// help, accompany (teamgoal) and lead (lead_teamgoal).
#[inline(always)]
fn update_team_goal(teamgoal: &mut bot_goal_t, teammate: c_int, entinfo: &aas_entityinfo_t) {
    if entinfo.valid != 0 {
        let areanum = BotPointAreaNum(&entinfo.origin);
        if areanum != 0 && trap_AAS_AreaReachability(areanum) != 0 {
            //update team goal
            teamgoal.entitynum = teammate;
            teamgoal.areanum = areanum;
            VectorCopy(&entinfo.origin, &mut teamgoal.origin);
            VectorSet(&mut teamgoal.mins, -8.0, -8.0, -8.0);
            VectorSet(&mut teamgoal.maxs, 8.0, 8.0, 8.0);
        }
    }
}

/*
==================
BotGetLongTermGoal

we could also create a seperate AI node for every long term goal type
however this saves us a lot of code
==================
*/
#[cfg_attr(not(missionpack), allow(unused_variables))]
pub fn BotGetLongTermGoal(
    bs: usize,
    tfl: c_int,
    retreat: c_int,
    goal: &mut bot_goal_t,
    g: &mut Game,
) -> c_int {
    let mut target: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut dir2: vec3_t = [0.0; 3];
    let mut netname = [0 as c_char; MAX_NETNAME as usize];
    let mut buf = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let croucher: f32;
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    let mut botinfo: aas_entityinfo_t = q3zero::zeroed();

    if g.bs(bs).ltgtype == LTG_TEAMHELP && retreat == 0 {
        //check for bot typing status message
        if g.bs(bs).teammessage_time != 0.0 && g.bs(bs).teammessage_time < FloatTime(g) {
            botai_initial_chat!(
                g,
                bs,
                c"help_start",
                EasyClientName(g.bs(bs).teammate, &mut netname),
            );
            trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).decisionmaker, CHAT_TELL, g);
            BotVoiceChatOnly(bs, g.bs(bs).decisionmaker, VOICECHAT_YES, g);
            trap_EA_Action(g.bs(bs).client, ACTION_AFFIRMATIVE);
            g.bs(bs).teammessage_time = 0.0;
        }
        //if trying to help the team mate for more than a minute
        if g.bs(bs).teamgoal_time < FloatTime(g) {
            g.bs(bs).ltgtype = 0;
        }
        //if the team mate IS visible for quite some time
        if g.bs(bs).teammatevisible_time < FloatTime(g) - 10.0 {
            g.bs(bs).ltgtype = 0;
        }
        //get entity information of the companion
        BotEntityInfo(g.bs(bs).teammate, &mut entinfo);
        //if the team mate is visible
        if bot_entity_visible(bs, 360.0, g.bs(bs).teammate, g) != 0.0
        {
            //if close just stand still there
            VectorSubtract(&entinfo.origin, &g.bs(bs).origin, &mut dir);
            if VectorLengthSquared(&dir) < Square(100) {
                trap_BotResetAvoidReach(g.bs(bs).ms, g);
                return qfalse as c_int;
            }
        } else {
            //last time the bot was NOT visible
            g.bs(bs).teammatevisible_time = FloatTime(g);
        }
        //if the entity information is valid (entity in PVS)
        let tm = g.bs(bs).teammate;
        update_team_goal(&mut g.bs(bs).teamgoal, tm, &entinfo);
        *goal = g.bs(bs).teamgoal;
        return qtrue as c_int;
    }
    //if the bot accompanies someone
    if g.bs(bs).ltgtype == LTG_TEAMACCOMPANY && retreat == 0 {
        //check for bot typing status message
        if g.bs(bs).teammessage_time != 0.0 && g.bs(bs).teammessage_time < FloatTime(g) {
            botai_initial_chat!(
                g,
                bs,
                c"accompany_start",
                EasyClientName(g.bs(bs).teammate, &mut netname),
            );
            trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).decisionmaker, CHAT_TELL, g);
            BotVoiceChatOnly(bs, g.bs(bs).decisionmaker, VOICECHAT_YES, g);
            trap_EA_Action(g.bs(bs).client, ACTION_AFFIRMATIVE);
            g.bs(bs).teammessage_time = 0.0;
        }
        //if accompanying the companion for 3 minutes
        if g.bs(bs).teamgoal_time < FloatTime(g) {
            botai_initial_chat!(
                g,
                bs,
                c"accompany_stop",
                EasyClientName(g.bs(bs).teammate, &mut netname),
            );
            trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).teammate, CHAT_TELL, g);
            g.bs(bs).ltgtype = 0;
        }
        //get entity information of the companion
        BotEntityInfo(g.bs(bs).teammate, &mut entinfo);
        //if the companion is visible
        if bot_entity_visible(bs, 360.0, g.bs(bs).teammate, g) != 0.0
        {
            //update visible time
            g.bs(bs).teammatevisible_time = FloatTime(g);
            VectorSubtract(&entinfo.origin, &g.bs(bs).origin, &mut dir);
            if VectorLengthSquared(&dir) < g.bs(bs).formation_dist * g.bs(bs).formation_dist {
                //
                // if the client being followed bumps into this bot then
                // the bot should back up
                BotEntityInfo(g.bs(bs).entitynum, &mut botinfo);
                // if the followed client is not standing ontop of the bot
                if botinfo.origin[2] + botinfo.maxs[2] > entinfo.origin[2] + entinfo.mins[2] {
                    // if the bounding boxes touch each other
                    if botinfo.origin[0] + botinfo.maxs[0] > entinfo.origin[0] + entinfo.mins[0] - 4.0
                        && botinfo.origin[0] + botinfo.mins[0] < entinfo.origin[0] + entinfo.maxs[0] + 4.0
                    {
                        if botinfo.origin[1] + botinfo.maxs[1] > entinfo.origin[1] + entinfo.mins[1] - 4.0
                            && botinfo.origin[1] + botinfo.mins[1] < entinfo.origin[1] + entinfo.maxs[1] + 4.0
                        {
                            if botinfo.origin[2] + botinfo.maxs[2] > entinfo.origin[2] + entinfo.mins[2] - 4.0
                                && botinfo.origin[2] + botinfo.mins[2] < entinfo.origin[2] + entinfo.maxs[2] + 4.0
                            {
                                // if the followed client looks in the direction of this bot
                                AngleVectors(&entinfo.angles, Some(&mut dir), None, None);
                                dir[2] = 0.0;
                                VectorNormalize(&mut dir);
                                //VectorSubtract(entinfo.origin, entinfo.lastvisorigin, dir);
                                VectorSubtract(&g.bs(bs).origin, &entinfo.origin, &mut dir2);
                                VectorNormalize(&mut dir2);
                                if DotProduct(&dir, &dir2) > 0.7 {
                                    // back up
                                    BotSetupForMovement(bs, g);
                                    trap_BotMoveInDirection(g.bs(bs).ms, &dir2, 400.0, MOVE_WALK, g);
                                }
                            }
                        }
                    }
                }
                //check if the bot wants to crouch
                //don't crouch if crouched less than 5 seconds ago
                if g.bs(bs).attackcrouch_time < FloatTime(g) - 5.0 {
                    croucher = trap_Characteristic_BFloat(g.bs(bs).character, CHARACTERISTIC_CROUCHER, 0.0, 1.0);
                    if random() < g.bs(bs).thinktime * croucher {
                        g.bs(bs).attackcrouch_time = FloatTime(g) + 5.0 + croucher * 15.0;
                    }
                }
                //don't crouch when swimming
                if ({ let o = g.bs(bs).origin; trap_AAS_Swimming(&o, g) }) != 0 {
                    g.bs(bs).attackcrouch_time = FloatTime(g) - 1.0;
                }
                //if not arrived yet or arived some time ago
                if g.bs(bs).arrive_time < FloatTime(g) - 2.0 {
                    //if not arrived yet
                    if g.bs(bs).arrive_time == 0.0 {
                        trap_EA_Gesture(g.bs(bs).client);
                        botai_initial_chat!(
                            g,
                            bs,
                            c"accompany_arrive",
                            EasyClientName(g.bs(bs).teammate, &mut netname),
                        );
                        trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).teammate, CHAT_TELL, g);
                        g.bs(bs).arrive_time = FloatTime(g);
                    }
                    //if the bot wants to crouch
                    else if g.bs(bs).attackcrouch_time > FloatTime(g) {
                        trap_EA_Crouch(g.bs(bs).client);
                    }
                    //else do some model taunts
                    else if random() < g.bs(bs).thinktime * 0.05 {
                        //do a gesture :)
                        trap_EA_Gesture(g.bs(bs).client);
                    }
                }
                //if just arrived look at the companion
                if g.bs(bs).arrive_time > FloatTime(g) - 2.0 {
                    VectorSubtract(&entinfo.origin, &g.bs(bs).origin, &mut dir);
                    vectoangles(&dir, &mut g.bs(bs).ideal_viewangles);
                    g.bs(bs).ideal_viewangles[2] *= 0.5;
                }
                //else look strategically around for enemies
                else if random() < g.bs(bs).thinktime * 0.8 {
                    BotRoamGoal(bs, &mut target, g);
                    VectorSubtract(&target, &g.bs(bs).origin, &mut dir);
                    vectoangles(&dir, &mut g.bs(bs).ideal_viewangles);
                    g.bs(bs).ideal_viewangles[2] *= 0.5;
                }
                //check if the bot wants to go for air
                let tfl = g.bs(bs).tfl;
                let teamgoal = g.bs(bs).teamgoal;
                if BotGoForAir(bs, tfl, Some(&teamgoal), 400.0, g) != 0 {
                    trap_BotResetLastAvoidReach(g.bs(bs).ms, g);
                    //get the goal at the top of the stack
                    //trap_BotGetTopGoal(bs->gs, &tmpgoal);
                    //trap_BotGoalName(tmpgoal.number, buf, 144);
                    //BotAI_Print(PRT_MESSAGE, "new nearby goal %s\n", buf);
                    //time the bot gets to pick up the nearby goal item
                    g.bs(bs).nbg_time = FloatTime(g) + 8.0;
                    AIEnter_Seek_NBG(bs, c"BotLongTermGoal: go for air", g);
                    return qfalse as c_int;
                }
                //
                trap_BotResetAvoidReach(g.bs(bs).ms, g);
                return qfalse as c_int;
            }
        }
        //if the entity information is valid (entity in PVS)
        let tm = g.bs(bs).teammate;
        update_team_goal(&mut g.bs(bs).teamgoal, tm, &entinfo);
        //the goal the bot should go for
        *goal = g.bs(bs).teamgoal;
        //if the companion is NOT visible for too long
        if g.bs(bs).teammatevisible_time < FloatTime(g) - 60.0 {
            botai_initial_chat!(
                g,
                bs,
                c"accompany_cannotfind",
                EasyClientName(g.bs(bs).teammate, &mut netname),
            );
            trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).teammate, CHAT_TELL, g);
            g.bs(bs).ltgtype = 0;
            // just to make sure the bot won't spam this message
            g.bs(bs).teammatevisible_time = FloatTime(g);
        }
        return qtrue as c_int;
    }
    //
    if g.bs(bs).ltgtype == LTG_DEFENDKEYAREA {
        if ({ let b = g.bs(bs); trap_AAS_AreaTravelTimeToGoalArea(b.areanum, &b.origin, b.teamgoal.areanum, TFL_DEFAULT) }) as f32
            > g.bs(bs).defendaway_range
        {
            g.bs(bs).defendaway_time = 0.0;
        }
    }
    //if defending a key area
    if g.bs(bs).ltgtype == LTG_DEFENDKEYAREA && retreat == 0 && g.bs(bs).defendaway_time < FloatTime(g) {
        //check for bot typing status message
        if g.bs(bs).teammessage_time != 0.0 && g.bs(bs).teammessage_time < FloatTime(g) {
            trap_BotGoalName(g.bs(bs).teamgoal.number, &mut buf);
            botai_initial_chat!(g, bs, c"defend_start", cstr(&buf));
            trap_BotEnterChat(g.bs(bs).cs, 0, CHAT_TEAM, g);
            BotVoiceChatOnly(bs, -1, VOICECHAT_ONDEFENSE, g);
            g.bs(bs).teammessage_time = 0.0;
        }
        //set the bot goal
        *goal = g.bs(bs).teamgoal;
        //stop after 2 minutes
        if g.bs(bs).teamgoal_time < FloatTime(g) {
            trap_BotGoalName(g.bs(bs).teamgoal.number, &mut buf);
            botai_initial_chat!(g, bs, c"defend_stop", cstr(&buf));
            trap_BotEnterChat(g.bs(bs).cs, 0, CHAT_TEAM, g);
            g.bs(bs).ltgtype = 0;
        }
        //if very close... go away for some time
        VectorSubtract(&goal.origin, &g.bs(bs).origin, &mut dir);
        if VectorLengthSquared(&dir) < Square(70) {
            trap_BotResetAvoidReach(g.bs(bs).ms, g);
            g.bs(bs).defendaway_time = FloatTime(g) + 3.0 + 3.0 * random();
            if BotHasPersistantPowerupAndWeapon(bs, g) != 0 {
                g.bs(bs).defendaway_range = 100.0;
            } else {
                g.bs(bs).defendaway_range = 350.0;
            }
        }
        return qtrue as c_int;
    }
    //going to kill someone
    if g.bs(bs).ltgtype == LTG_KILL && retreat == 0 {
        //check for bot typing status message
        if g.bs(bs).teammessage_time != 0.0 && g.bs(bs).teammessage_time < FloatTime(g) {
            EasyClientName(g.bs(bs).teamgoal.entitynum, &mut buf);
            botai_initial_chat!(g, bs, c"kill_start", cstr(&buf));
            trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).decisionmaker, CHAT_TELL, g);
            g.bs(bs).teammessage_time = 0.0;
        }
        //
        if g.bs(bs).lastkilledplayer == g.bs(bs).teamgoal.entitynum {
            EasyClientName(g.bs(bs).teamgoal.entitynum, &mut buf);
            botai_initial_chat!(g, bs, c"kill_done", cstr(&buf));
            trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).decisionmaker, CHAT_TELL, g);
            g.bs(bs).lastkilledplayer = -1;
            g.bs(bs).ltgtype = 0;
        }
        //
        if g.bs(bs).teamgoal_time < FloatTime(g) {
            g.bs(bs).ltgtype = 0;
        }
        //just roam around
        return BotGetItemLongTermGoal(bs, tfl, goal, g);
    }
    //get an item
    if g.bs(bs).ltgtype == LTG_GETITEM && retreat == 0 {
        //check for bot typing status message
        if g.bs(bs).teammessage_time != 0.0 && g.bs(bs).teammessage_time < FloatTime(g) {
            trap_BotGoalName(g.bs(bs).teamgoal.number, &mut buf);
            botai_initial_chat!(g, bs, c"getitem_start", cstr(&buf));
            trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).decisionmaker, CHAT_TELL, g);
            BotVoiceChatOnly(bs, g.bs(bs).decisionmaker, VOICECHAT_YES, g);
            trap_EA_Action(g.bs(bs).client, ACTION_AFFIRMATIVE);
            g.bs(bs).teammessage_time = 0.0;
        }
        //set the bot goal
        *goal = g.bs(bs).teamgoal;
        //stop after some time
        if g.bs(bs).teamgoal_time < FloatTime(g) {
            g.bs(bs).ltgtype = 0;
        }
        //
        if ({ let (en, eye, va) = { let b = g.bs(bs); (b.entitynum, b.eye, b.viewangles) }; trap_BotItemGoalInVisButNotVisible(en, &eye, &va, goal, g) }) != 0 {
            trap_BotGoalName(g.bs(bs).teamgoal.number, &mut buf);
            botai_initial_chat!(g, bs, c"getitem_notthere", cstr(&buf));
            trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).decisionmaker, CHAT_TELL, g);
            g.bs(bs).ltgtype = 0;
        } else if BotReachedGoal(bs, goal, g) != 0 {
            trap_BotGoalName(g.bs(bs).teamgoal.number, &mut buf);
            botai_initial_chat!(g, bs, c"getitem_gotit", cstr(&buf));
            trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).decisionmaker, CHAT_TELL, g);
            g.bs(bs).ltgtype = 0;
        }
        return qtrue as c_int;
    }
    //if camping somewhere
    if (g.bs(bs).ltgtype == LTG_CAMP || g.bs(bs).ltgtype == LTG_CAMPORDER) && retreat == 0 {
        //check for bot typing status message
        if g.bs(bs).teammessage_time != 0.0 && g.bs(bs).teammessage_time < FloatTime(g) {
            if g.bs(bs).ltgtype == LTG_CAMPORDER {
                botai_initial_chat!(
                    g,
                    bs,
                    c"camp_start",
                    EasyClientName(g.bs(bs).teammate, &mut netname),
                );
                trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).decisionmaker, CHAT_TELL, g);
                BotVoiceChatOnly(bs, g.bs(bs).decisionmaker, VOICECHAT_YES, g);
                trap_EA_Action(g.bs(bs).client, ACTION_AFFIRMATIVE);
            }
            g.bs(bs).teammessage_time = 0.0;
        }
        //set the bot goal
        *goal = g.bs(bs).teamgoal;
        //
        if g.bs(bs).teamgoal_time < FloatTime(g) {
            if g.bs(bs).ltgtype == LTG_CAMPORDER {
                botai_initial_chat!(g, bs, c"camp_stop");
                trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).decisionmaker, CHAT_TELL, g);
            }
            g.bs(bs).ltgtype = 0;
        }
        //if really near the camp spot
        VectorSubtract(&goal.origin, &g.bs(bs).origin, &mut dir);
        if VectorLengthSquared(&dir) < Square(60) {
            //if not arrived yet
            if g.bs(bs).arrive_time == 0.0 {
                if g.bs(bs).ltgtype == LTG_CAMPORDER {
                    botai_initial_chat!(
                        g,
                        bs,
                        c"camp_arrive",
                        EasyClientName(g.bs(bs).teammate, &mut netname),
                    );
                    trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).decisionmaker, CHAT_TELL, g);
                    BotVoiceChatOnly(bs, g.bs(bs).decisionmaker, VOICECHAT_INPOSITION, g);
                }
                g.bs(bs).arrive_time = FloatTime(g);
            }
            //look strategically around for enemies
            if random() < g.bs(bs).thinktime * 0.8 {
                BotRoamGoal(bs, &mut target, g);
                VectorSubtract(&target, &g.bs(bs).origin, &mut dir);
                vectoangles(&dir, &mut g.bs(bs).ideal_viewangles);
                g.bs(bs).ideal_viewangles[2] *= 0.5;
            }
            //check if the bot wants to crouch
            //don't crouch if crouched less than 5 seconds ago
            if g.bs(bs).attackcrouch_time < FloatTime(g) - 5.0 {
                croucher = trap_Characteristic_BFloat(g.bs(bs).character, CHARACTERISTIC_CROUCHER, 0.0, 1.0);
                if random() < g.bs(bs).thinktime * croucher {
                    g.bs(bs).attackcrouch_time = FloatTime(g) + 5.0 + croucher * 15.0;
                }
            }
            //if the bot wants to crouch
            if g.bs(bs).attackcrouch_time > FloatTime(g) {
                trap_EA_Crouch(g.bs(bs).client);
            }
            //don't crouch when swimming
            if ({ let o = g.bs(bs).origin; trap_AAS_Swimming(&o, g) }) != 0 {
                g.bs(bs).attackcrouch_time = FloatTime(g) - 1.0;
            }
            //make sure the bot is not gonna drown
            if ({ let (eye, en) = { let b = g.bs(bs); (b.eye, b.entitynum) }; trap_PointContents(&eye, en, g) }) & (CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA) != 0
            {
                if g.bs(bs).ltgtype == LTG_CAMPORDER {
                    botai_initial_chat!(g, bs, c"camp_stop");
                    trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).decisionmaker, CHAT_TELL, g);
                    //
                    if g.bs(bs).lastgoal_ltgtype == LTG_CAMPORDER {
                        g.bs(bs).lastgoal_ltgtype = 0;
                    }
                }
                g.bs(bs).ltgtype = 0;
            }
            //
            if g.bs(bs).camp_range > 0.0 {
                //FIXME: move around a bit
            }
            //
            trap_BotResetAvoidReach(g.bs(bs).ms, g);
            return qfalse as c_int;
        }
        return qtrue as c_int;
    }
    //patrolling along several waypoints
    if g.bs(bs).ltgtype == LTG_PATROL && retreat == 0 {
        //check for bot typing status message
        if g.bs(bs).teammessage_time != 0.0 && g.bs(bs).teammessage_time < FloatTime(g) {
            Q_strncpyz(&mut buf, c"");
            let mut wp = g.bs(bs).patrolpoints;
            while wp.is_some() {
                // strcat in the C, unbounded (see the module comment)
                let name = waypoint(wp, g).name;
                Q_strcat(&mut buf, &cstr(&name));
                if waypoint(wp, g).next.is_some() {
                    Q_strcat(&mut buf, c" to ");
                }
                wp = waypoint(wp, g).next;
            }
            botai_initial_chat!(g, bs, c"patrol_start", cstr(&buf));
            trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).decisionmaker, CHAT_TELL, g);
            BotVoiceChatOnly(bs, g.bs(bs).decisionmaker, VOICECHAT_YES, g);
            trap_EA_Action(g.bs(bs).client, ACTION_AFFIRMATIVE);
            g.bs(bs).teammessage_time = 0.0;
        }
        //
        if g.bs(bs).curpatrolpoint.is_none() {
            g.bs(bs).ltgtype = 0;
            return qfalse as c_int;
        }
        //if the bot touches the current goal
        let cur = *waypoint(g.bs(bs).curpatrolpoint, g);
        if ({ let o = g.bs(bs).origin; trap_BotTouchingGoal(&o, &cur.goal, g) }) != 0 {
            if g.bs(bs).patrolflags & PATROL_BACK != 0 {
                if cur.prev.is_some() {
                    g.bs(bs).curpatrolpoint = cur.prev;
                } else {
                    g.bs(bs).curpatrolpoint = cur.next;
                    g.bs(bs).patrolflags &= !PATROL_BACK;
                }
            } else {
                if cur.next.is_some() {
                    g.bs(bs).curpatrolpoint = cur.next;
                } else {
                    g.bs(bs).curpatrolpoint = cur.prev;
                    g.bs(bs).patrolflags |= PATROL_BACK;
                }
            }
        }
        //stop after 5 minutes
        if g.bs(bs).teamgoal_time < FloatTime(g) {
            botai_initial_chat!(g, bs, c"patrol_stop");
            trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).decisionmaker, CHAT_TELL, g);
            g.bs(bs).ltgtype = 0;
        }
        if g.bs(bs).curpatrolpoint.is_none() {
            g.bs(bs).ltgtype = 0;
            return qfalse as c_int;
        }
        *goal = waypoint(g.bs(bs).curpatrolpoint, g).goal;
        return qtrue as c_int;
    }
    // #ifdef CTF (ai_main.h defines it)
    if g.ai.gametype == GT_CTF {
        //if going for enemy flag
        if g.bs(bs).ltgtype == LTG_GETFLAG {
            //check for bot typing status message
            if g.bs(bs).teammessage_time != 0.0 && g.bs(bs).teammessage_time < FloatTime(g) {
                botai_initial_chat!(g, bs, c"captureflag_start");
                trap_BotEnterChat(g.bs(bs).cs, 0, CHAT_TEAM, g);
                BotVoiceChatOnly(bs, -1, VOICECHAT_ONGETFLAG, g);
                g.bs(bs).teammessage_time = 0.0;
            }
            //
            match BotTeam(bs, g) {
                TEAM_RED => *goal = g.ai.ctf_blueflag,
                TEAM_BLUE => *goal = g.ai.ctf_redflag,
                _ => {
                    g.bs(bs).ltgtype = 0;
                    return qfalse as c_int;
                }
            }
            //if touching the flag
            if ({ let o = g.bs(bs).origin; trap_BotTouchingGoal(&o, goal, g) }) != 0 {
                // make sure the bot knows the flag isn't there anymore
                match BotTeam(bs, g) {
                    TEAM_RED => g.bs(bs).blueflagstatus = 1,
                    TEAM_BLUE => g.bs(bs).redflagstatus = 1,
                    _ => {}
                }
                g.bs(bs).ltgtype = 0;
            }
            //stop after 3 minutes
            if g.bs(bs).teamgoal_time < FloatTime(g) {
                g.bs(bs).ltgtype = 0;
            }
            BotAlternateRoute(bs, goal, g);
            return qtrue as c_int;
        }
        //if rushing to the base
        if g.bs(bs).ltgtype == LTG_RUSHBASE && g.bs(bs).rushbaseaway_time < FloatTime(g) {
            match BotTeam(bs, g) {
                TEAM_RED => *goal = g.ai.ctf_redflag,
                TEAM_BLUE => *goal = g.ai.ctf_blueflag,
                _ => {
                    g.bs(bs).ltgtype = 0;
                    return qfalse as c_int;
                }
            }
            //if not carrying the flag anymore
            if BotCTFCarryingFlag(bs, g) == 0 {
                g.bs(bs).ltgtype = 0;
            }
            //quit rushing after 2 minutes
            if g.bs(bs).teamgoal_time < FloatTime(g) {
                g.bs(bs).ltgtype = 0;
            }
            //if touching the base flag the bot should loose the enemy flag
            if ({ let o = g.bs(bs).origin; trap_BotTouchingGoal(&o, goal, g) }) != 0 {
                //if the bot is still carrying the enemy flag then the
                //base flag is gone, now just walk near the base a bit
                if BotCTFCarryingFlag(bs, g) != 0 {
                    trap_BotResetAvoidReach(g.bs(bs).ms, g);
                    g.bs(bs).rushbaseaway_time = FloatTime(g) + 5.0 + 10.0 * random();
                    //FIXME: add chat to tell the others to get back the flag
                } else {
                    g.bs(bs).ltgtype = 0;
                }
            }
            BotAlternateRoute(bs, goal, g);
            return qtrue as c_int;
        }
        //returning flag
        if g.bs(bs).ltgtype == LTG_RETURNFLAG {
            //check for bot typing status message
            if g.bs(bs).teammessage_time != 0.0 && g.bs(bs).teammessage_time < FloatTime(g) {
                botai_initial_chat!(g, bs, c"returnflag_start");
                trap_BotEnterChat(g.bs(bs).cs, 0, CHAT_TEAM, g);
                BotVoiceChatOnly(bs, -1, VOICECHAT_ONRETURNFLAG, g);
                g.bs(bs).teammessage_time = 0.0;
            }
            //
            match BotTeam(bs, g) {
                TEAM_RED => *goal = g.ai.ctf_blueflag,
                TEAM_BLUE => *goal = g.ai.ctf_redflag,
                _ => {
                    g.bs(bs).ltgtype = 0;
                    return qfalse as c_int;
                }
            }
            //if touching the flag
            if ({ let o = g.bs(bs).origin; trap_BotTouchingGoal(&o, goal, g) }) != 0 {
                g.bs(bs).ltgtype = 0;
            }
            //stop after 3 minutes
            if g.bs(bs).teamgoal_time < FloatTime(g) {
                g.bs(bs).ltgtype = 0;
            }
            BotAlternateRoute(bs, goal, g);
            return qtrue as c_int;
        }
    } else {
        #[cfg(missionpack)]
        {
            if g.ai.gametype == GT_1FCTF {
                if g.bs(bs).ltgtype == LTG_GETFLAG {
                    //check for bot typing status message
                    if g.bs(bs).teammessage_time != 0.0 && g.bs(bs).teammessage_time < FloatTime(g) {
                        botai_initial_chat!(g, bs, c"captureflag_start");
                        trap_BotEnterChat(g.bs(bs).cs, 0, CHAT_TEAM, g);
                        BotVoiceChatOnly(bs, -1, VOICECHAT_ONGETFLAG, g);
                        g.bs(bs).teammessage_time = 0.0;
                    }
                    *goal = g.ai.ctf_neutralflag;
                    //if touching the flag
                    if ({ let o = g.bs(bs).origin; trap_BotTouchingGoal(&o, goal, g) }) != 0 {
                        g.bs(bs).ltgtype = 0;
                    }
                    //stop after 3 minutes
                    if g.bs(bs).teamgoal_time < FloatTime(g) {
                        g.bs(bs).ltgtype = 0;
                    }
                    return qtrue as c_int;
                }
                //if rushing to the base
                if g.bs(bs).ltgtype == LTG_RUSHBASE {
                    match BotTeam(bs, g) {
                        TEAM_RED => *goal = g.ai.ctf_blueflag,
                        TEAM_BLUE => *goal = g.ai.ctf_redflag,
                        _ => {
                            g.bs(bs).ltgtype = 0;
                            return qfalse as c_int;
                        }
                    }
                    //if not carrying the flag anymore
                    if Bot1FCTFCarryingFlag(bs, g) == 0 {
                        g.bs(bs).ltgtype = 0;
                    }
                    //quit rushing after 2 minutes
                    if g.bs(bs).teamgoal_time < FloatTime(g) {
                        g.bs(bs).ltgtype = 0;
                    }
                    //if touching the base flag the bot should loose the enemy flag
                    if ({ let o = g.bs(bs).origin; trap_BotTouchingGoal(&o, goal, g) }) != 0 {
                        g.bs(bs).ltgtype = 0;
                    }
                    BotAlternateRoute(bs, goal, g);
                    return qtrue as c_int;
                }
                //attack the enemy base
                if g.bs(bs).ltgtype == LTG_ATTACKENEMYBASE && g.bs(bs).attackaway_time < FloatTime(g) {
                    //check for bot typing status message
                    if g.bs(bs).teammessage_time != 0.0 && g.bs(bs).teammessage_time < FloatTime(g) {
                        botai_initial_chat!(g, bs, c"attackenemybase_start");
                        trap_BotEnterChat(g.bs(bs).cs, 0, CHAT_TEAM, g);
                        BotVoiceChatOnly(bs, -1, VOICECHAT_ONOFFENSE, g);
                        g.bs(bs).teammessage_time = 0.0;
                    }
                    match BotTeam(bs, g) {
                        TEAM_RED => *goal = g.ai.ctf_blueflag,
                        TEAM_BLUE => *goal = g.ai.ctf_redflag,
                        _ => {
                            g.bs(bs).ltgtype = 0;
                            return qfalse as c_int;
                        }
                    }
                    //quit rushing after 2 minutes
                    if g.bs(bs).teamgoal_time < FloatTime(g) {
                        g.bs(bs).ltgtype = 0;
                    }
                    //if touching the base flag the bot should loose the enemy flag
                    if ({ let o = g.bs(bs).origin; trap_BotTouchingGoal(&o, goal, g) }) != 0 {
                        g.bs(bs).attackaway_time = FloatTime(g) + 2.0 + 5.0 * random();
                    }
                    return qtrue as c_int;
                }
                //returning flag
                if g.bs(bs).ltgtype == LTG_RETURNFLAG {
                    //check for bot typing status message
                    if g.bs(bs).teammessage_time != 0.0 && g.bs(bs).teammessage_time < FloatTime(g) {
                        botai_initial_chat!(g, bs, c"returnflag_start");
                        trap_BotEnterChat(g.bs(bs).cs, 0, CHAT_TEAM, g);
                        BotVoiceChatOnly(bs, -1, VOICECHAT_ONRETURNFLAG, g);
                        g.bs(bs).teammessage_time = 0.0;
                    }
                    //
                    if g.bs(bs).teamgoal_time < FloatTime(g) {
                        g.bs(bs).ltgtype = 0;
                    }
                    //just roam around
                    return BotGetItemLongTermGoal(bs, tfl, goal, g);
                }
            } else if g.ai.gametype == GT_OBELISK {
                if g.bs(bs).ltgtype == LTG_ATTACKENEMYBASE && g.bs(bs).attackaway_time < FloatTime(g) {
                    //check for bot typing status message
                    if g.bs(bs).teammessage_time != 0.0 && g.bs(bs).teammessage_time < FloatTime(g) {
                        botai_initial_chat!(g, bs, c"attackenemybase_start");
                        trap_BotEnterChat(g.bs(bs).cs, 0, CHAT_TEAM, g);
                        BotVoiceChatOnly(bs, -1, VOICECHAT_ONOFFENSE, g);
                        g.bs(bs).teammessage_time = 0.0;
                    }
                    match BotTeam(bs, g) {
                        TEAM_RED => *goal = g.ai.blueobelisk,
                        TEAM_BLUE => *goal = g.ai.redobelisk,
                        _ => {
                            g.bs(bs).ltgtype = 0;
                            return qfalse as c_int;
                        }
                    }
                    //if the bot no longer wants to attack the obelisk
                    if BotFeelingBad(bs, g) > 50.0 {
                        return BotGetItemLongTermGoal(bs, tfl, goal, g);
                    }
                    //if touching the obelisk
                    if ({ let o = g.bs(bs).origin; trap_BotTouchingGoal(&o, goal, g) }) != 0 {
                        g.bs(bs).attackaway_time = FloatTime(g) + 3.0 + 5.0 * random();
                    }
                    // or very close to the obelisk
                    VectorSubtract(&g.bs(bs).origin, &goal.origin, &mut dir);
                    if VectorLengthSquared(&dir) < Square(60) {
                        g.bs(bs).attackaway_time = FloatTime(g) + 3.0 + 5.0 * random();
                    }
                    //quit rushing after 2 minutes
                    if g.bs(bs).teamgoal_time < FloatTime(g) {
                        g.bs(bs).ltgtype = 0;
                    }
                    BotAlternateRoute(bs, goal, g);
                    //just move towards the obelisk
                    return qtrue as c_int;
                }
            } else if g.ai.gametype == GT_HARVESTER {
                //if rushing to the base
                if g.bs(bs).ltgtype == LTG_RUSHBASE {
                    match BotTeam(bs, g) {
                        TEAM_RED => *goal = g.ai.blueobelisk,
                        TEAM_BLUE => *goal = g.ai.redobelisk,
                        _ => {
                            BotGoHarvest(bs, g);
                            return qfalse as c_int;
                        }
                    }
                    //if not carrying any cubes
                    if BotHarvesterCarryingCubes(bs, g) == 0 {
                        BotGoHarvest(bs, g);
                        return qfalse as c_int;
                    }
                    //quit rushing after 2 minutes
                    if g.bs(bs).teamgoal_time < FloatTime(g) {
                        BotGoHarvest(bs, g);
                        return qfalse as c_int;
                    }
                    //if touching the base flag the bot should loose the enemy flag
                    if ({ let o = g.bs(bs).origin; trap_BotTouchingGoal(&o, goal, g) }) != 0 {
                        BotGoHarvest(bs, g);
                        return qfalse as c_int;
                    }
                    BotAlternateRoute(bs, goal, g);
                    return qtrue as c_int;
                }
                //attack the enemy base
                if g.bs(bs).ltgtype == LTG_ATTACKENEMYBASE && g.bs(bs).attackaway_time < FloatTime(g) {
                    //check for bot typing status message
                    if g.bs(bs).teammessage_time != 0.0 && g.bs(bs).teammessage_time < FloatTime(g) {
                        botai_initial_chat!(g, bs, c"attackenemybase_start");
                        trap_BotEnterChat(g.bs(bs).cs, 0, CHAT_TEAM, g);
                        BotVoiceChatOnly(bs, -1, VOICECHAT_ONOFFENSE, g);
                        g.bs(bs).teammessage_time = 0.0;
                    }
                    match BotTeam(bs, g) {
                        TEAM_RED => *goal = g.ai.blueobelisk,
                        TEAM_BLUE => *goal = g.ai.redobelisk,
                        _ => {
                            g.bs(bs).ltgtype = 0;
                            return qfalse as c_int;
                        }
                    }
                    //quit rushing after 2 minutes
                    if g.bs(bs).teamgoal_time < FloatTime(g) {
                        g.bs(bs).ltgtype = 0;
                    }
                    //if touching the base flag the bot should loose the enemy flag
                    if ({ let o = g.bs(bs).origin; trap_BotTouchingGoal(&o, goal, g) }) != 0 {
                        g.bs(bs).attackaway_time = FloatTime(g) + 2.0 + 5.0 * random();
                    }
                    return qtrue as c_int;
                }
                //harvest cubes
                if g.bs(bs).ltgtype == LTG_HARVEST && g.bs(bs).harvestaway_time < FloatTime(g) {
                    //check for bot typing status message
                    if g.bs(bs).teammessage_time != 0.0 && g.bs(bs).teammessage_time < FloatTime(g) {
                        botai_initial_chat!(g, bs, c"harvest_start");
                        trap_BotEnterChat(g.bs(bs).cs, 0, CHAT_TEAM, g);
                        BotVoiceChatOnly(bs, -1, VOICECHAT_ONOFFENSE, g);
                        g.bs(bs).teammessage_time = 0.0;
                    }
                    *goal = g.ai.neutralobelisk;
                    //
                    if g.bs(bs).teamgoal_time < FloatTime(g) {
                        g.bs(bs).ltgtype = 0;
                    }
                    //
                    if ({ let o = g.bs(bs).origin; trap_BotTouchingGoal(&o, goal, g) }) != 0 {
                        g.bs(bs).harvestaway_time = FloatTime(g) + 4.0 + 3.0 * random();
                    }
                    return qtrue as c_int;
                }
            }
        }
    }
    //normal goal stuff
    BotGetItemLongTermGoal(bs, tfl, goal, g)
}

/*
==================
BotLongTermGoal
==================
*/
pub fn BotLongTermGoal(
    bs: usize,
    tfl: c_int,
    retreat: c_int,
    goal: &mut bot_goal_t,
    g: &mut Game,
) -> c_int {
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    let mut teammate = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut dir: vec3_t = [0.0; 3];

    //FIXME: also have air long term goals?
    //
    //if the bot is leading someone and not retreating
    if g.bs(bs).lead_time > 0.0 && retreat == 0 {
        if g.bs(bs).lead_time < FloatTime(g) {
            botai_initial_chat!(
                g,
                bs,
                c"lead_stop",
                EasyClientName(g.bs(bs).lead_teammate, &mut teammate),
            );
            trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).teammate, CHAT_TELL, g);
            g.bs(bs).lead_time = 0.0;
            return BotGetLongTermGoal(bs, tfl, retreat, goal, g);
        }
        //
        if g.bs(bs).leadmessage_time < 0.0 && -g.bs(bs).leadmessage_time < FloatTime(g) {
            botai_initial_chat!(
                g,
                bs,
                c"followme",
                EasyClientName(g.bs(bs).lead_teammate, &mut teammate),
            );
            trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).teammate, CHAT_TELL, g);
            g.bs(bs).leadmessage_time = FloatTime(g);
        }
        //get entity information of the companion
        BotEntityInfo(g.bs(bs).lead_teammate, &mut entinfo);
        //
        let tm = g.bs(bs).lead_teammate;
        update_team_goal(&mut g.bs(bs).lead_teamgoal, tm, &entinfo);
        //if the team mate is visible
        if bot_entity_visible(bs, 360.0, g.bs(bs).lead_teammate, g) != 0.0
        {
            g.bs(bs).leadvisible_time = FloatTime(g);
        }
        //if the team mate is not visible for 1 seconds
        if g.bs(bs).leadvisible_time < FloatTime(g) - 1.0 {
            g.bs(bs).leadbackup_time = FloatTime(g) + 2.0;
        }
        //distance towards the team mate
        ({ let b = g.bs(bs); VectorSubtract(&b.origin, &b.lead_teamgoal.origin, &mut dir) });
        let squaredist = VectorLengthSquared(&dir);
        //if backing up towards the team mate
        if g.bs(bs).leadbackup_time > FloatTime(g) {
            if g.bs(bs).leadmessage_time < FloatTime(g) - 20.0 {
                botai_initial_chat!(
                    g,
                    bs,
                    c"followme",
                    EasyClientName(g.bs(bs).lead_teammate, &mut teammate),
                );
                trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).teammate, CHAT_TELL, g);
                g.bs(bs).leadmessage_time = FloatTime(g);
            }
            //if very close to the team mate
            if squaredist < Square(100) {
                g.bs(bs).leadbackup_time = 0.0;
            }
            //the bot should go back to the team mate
            *goal = g.bs(bs).lead_teamgoal;
            return qtrue as c_int;
        } else {
            //if quite distant from the team mate
            if squaredist > Square(500) {
                if g.bs(bs).leadmessage_time < FloatTime(g) - 20.0 {
                    botai_initial_chat!(
                        g,
                        bs,
                        c"followme",
                        EasyClientName(g.bs(bs).lead_teammate, &mut teammate),
                    );
                    trap_BotEnterChat(g.bs(bs).cs, g.bs(bs).teammate, CHAT_TELL, g);
                    g.bs(bs).leadmessage_time = FloatTime(g);
                }
                //look at the team mate
                VectorSubtract(&entinfo.origin, &g.bs(bs).origin, &mut dir);
                vectoangles(&dir, &mut g.bs(bs).ideal_viewangles);
                g.bs(bs).ideal_viewangles[2] *= 0.5;
                //just wait for the team mate
                return qfalse as c_int;
            }
        }
    }
    BotGetLongTermGoal(bs, tfl, retreat, goal, g)
}

/*
==================
AIEnter_Intermission
==================
*/
pub fn AIEnter_Intermission(bs: usize, s: &CStr, g: &mut Game) {
    BotRecordNodeSwitch(bs, c"intermission", c"", s, g);
    //reset the bot state
    BotResetState(bs, g);
    //check for end level chat
    if BotChat_EndLevel(bs, g) != 0 {
        trap_BotEnterChat(g.bs(bs).cs, 0, g.bs(bs).chatto, g);
    }
    g.bs(bs).ainode = Some(AINode_Intermission);
}

/*
==================
AINode_Intermission
==================
*/
pub fn AINode_Intermission(bs: usize, g: &mut Game) -> c_int {
    //if the intermission ended
    if BotIntermission(bs, g) == 0 {
        if BotChat_StartLevel(bs, g) != 0 {
            g.bs(bs).stand_time = FloatTime(g) + BotChatTime(bs, g);
        } else {
            g.bs(bs).stand_time = FloatTime(g) + 2.0;
        }
        AIEnter_Stand(bs, c"intermission: chat", g);
    }
    qtrue as c_int
}

/*
==================
AIEnter_Observer
==================
*/
pub fn AIEnter_Observer(bs: usize, s: &CStr, g: &mut Game) {
    BotRecordNodeSwitch(bs, c"observer", c"", s, g);
    //reset the bot state
    BotResetState(bs, g);
    g.bs(bs).ainode = Some(AINode_Observer);
}

/*
==================
AINode_Observer
==================
*/
pub fn AINode_Observer(bs: usize, g: &mut Game) -> c_int {
    //if the bot left observer mode
    if BotIsObserver(bs, g) == 0 {
        AIEnter_Stand(bs, c"observer: left observer", g);
    }
    qtrue as c_int
}

/*
==================
AIEnter_Stand
==================
*/
pub fn AIEnter_Stand(bs: usize, s: &CStr, g: &mut Game) {
    BotRecordNodeSwitch(bs, c"stand", c"", s, g);
    g.bs(bs).standfindenemy_time = FloatTime(g) + 1.0;
    g.bs(bs).ainode = Some(AINode_Stand);
}

/*
==================
AINode_Stand
==================
*/
pub fn AINode_Stand(bs: usize, g: &mut Game) -> c_int {
    //if the bot's health decreased
    if g.bs(bs).lastframe_health > g.bs(bs).inventory[INVENTORY_HEALTH as usize] {
        if BotChat_HitTalking(bs, g) != 0 {
            g.bs(bs).standfindenemy_time = FloatTime(g) + BotChatTime(bs, g) + 0.1;
            g.bs(bs).stand_time = FloatTime(g) + BotChatTime(bs, g) + 0.1;
        }
    }
    if g.bs(bs).standfindenemy_time < FloatTime(g) {
        if BotFindEnemy(bs, -1, g) != 0 {
            AIEnter_Battle_Fight(bs, c"stand: found enemy", g);
            return qfalse as c_int;
        }
        g.bs(bs).standfindenemy_time = FloatTime(g) + 1.0;
    }
    // put up chat icon
    trap_EA_Talk(g.bs(bs).client);
    // when done standing
    if g.bs(bs).stand_time < FloatTime(g) {
        trap_BotEnterChat(g.bs(bs).cs, 0, g.bs(bs).chatto, g);
        AIEnter_Seek_LTG(bs, c"stand: time out", g);
        return qfalse as c_int;
    }
    //
    qtrue as c_int
}

/*
==================
AIEnter_Respawn
==================
*/
pub fn AIEnter_Respawn(bs: usize, s: &CStr, g: &mut Game) {
    BotRecordNodeSwitch(bs, c"respawn", c"", s, g);
    //reset some states
    trap_BotResetMoveState(g.bs(bs).ms);
    trap_BotResetGoalState(g.bs(bs).gs);
    trap_BotResetAvoidGoals(g.bs(bs).gs);
    trap_BotResetAvoidReach(g.bs(bs).ms, g);
    //if the bot wants to chat
    if BotChat_Death(bs, g) != 0 {
        g.bs(bs).respawn_time = FloatTime(g) + BotChatTime(bs, g);
        g.bs(bs).respawnchat_time = FloatTime(g);
    } else {
        g.bs(bs).respawn_time = FloatTime(g) + 1.0 + random();
        g.bs(bs).respawnchat_time = 0.0;
    }
    //set respawn state
    g.bs(bs).respawn_wait = qfalse as c_int;
    g.bs(bs).ainode = Some(AINode_Respawn);
}

/*
==================
AINode_Respawn
==================
*/
pub fn AINode_Respawn(bs: usize, g: &mut Game) -> c_int {
    // if waiting for the actual respawn
    if g.bs(bs).respawn_wait != 0 {
        if BotIsDead(bs, g) == 0 {
            AIEnter_Seek_LTG(bs, c"respawn: respawned", g);
        } else {
            trap_EA_Respawn(g.bs(bs).client);
        }
    } else if g.bs(bs).respawn_time < FloatTime(g) {
        // wait until respawned
        g.bs(bs).respawn_wait = qtrue as c_int;
        // elementary action respawn
        trap_EA_Respawn(g.bs(bs).client);
        //
        if g.bs(bs).respawnchat_time != 0.0 {
            trap_BotEnterChat(g.bs(bs).cs, 0, g.bs(bs).chatto, g);
            g.bs(bs).enemy = -1;
        }
    }
    if g.bs(bs).respawnchat_time != 0.0 && g.bs(bs).respawnchat_time < FloatTime(g) - 0.5 {
        trap_EA_Talk(g.bs(bs).client);
    }
    //
    qtrue as c_int
}

/*
==================
BotSelectActivateWeapon
==================
*/
pub fn BotSelectActivateWeapon(bs: usize, g: &mut Game) -> c_int {
    let inventory = g.bs(bs).inventory;
    let inv = |i: c_int| inventory[i as usize];
    //
    if inv(INVENTORY_MACHINEGUN) > 0 && inv(INVENTORY_BULLETS) > 0 {
        return WEAPONINDEX_MACHINEGUN;
    } else if inv(INVENTORY_SHOTGUN) > 0 && inv(INVENTORY_SHELLS) > 0 {
        return WEAPONINDEX_SHOTGUN;
    } else if inv(INVENTORY_PLASMAGUN) > 0 && inv(INVENTORY_CELLS) > 0 {
        return WEAPONINDEX_PLASMAGUN;
    } else if inv(INVENTORY_LIGHTNING) > 0 && inv(INVENTORY_LIGHTNINGAMMO) > 0 {
        return WEAPONINDEX_LIGHTNING;
    }
    #[cfg(missionpack)]
    {
        if inv(INVENTORY_CHAINGUN) > 0 && inv(INVENTORY_BELT) > 0 {
            return WEAPONINDEX_CHAINGUN;
        } else if inv(INVENTORY_NAILGUN) > 0 && inv(INVENTORY_NAILS) > 0 {
            return WEAPONINDEX_NAILGUN;
        }
    }
    if inv(INVENTORY_RAILGUN) > 0 && inv(INVENTORY_SLUGS) > 0 {
        WEAPONINDEX_RAILGUN
    } else if inv(INVENTORY_ROCKETLAUNCHER) > 0 && inv(INVENTORY_ROCKETS) > 0 {
        WEAPONINDEX_ROCKET_LAUNCHER
    } else if inv(INVENTORY_BFG10K) > 0 && inv(INVENTORY_BFGAMMO) > 0 {
        WEAPONINDEX_BFG
    } else {
        -1
    }
}

/*
==================
BotClearPath

 try to deactivate obstacles like proximity mines on the bot's path
==================
*/
pub fn BotClearPath(bs: usize, moveresult: &mut bot_moveresult_t, g: &mut Game) {
    let mut bestmine: c_int;
    let mut dist: f32;
    let mut bestdist: f32;
    let mut target: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut bsptrace: bsp_trace_t = q3zero::zeroed();
    let mut state: entityState_t = q3zero::zeroed();

    // if there is a dead body wearing kamikze nearby
    if g.bs(bs).kamikazebody != 0 {
        // if the bot's view angles and weapon are not used for movement
        if moveresult.flags & (MOVERESULT_MOVEMENTVIEW | MOVERESULT_MOVEMENTWEAPON) == 0 {
            //
            BotAI_GetEntityState(g.bs(bs).kamikazebody, &mut state, g);
            VectorCopy(&state.pos.trBase, &mut target);
            target[2] += 8.0;
            VectorSubtract(&target, &g.bs(bs).eye, &mut dir);
            vectoangles(&dir, &mut moveresult.ideal_viewangles);
            //
            moveresult.weapon = BotSelectActivateWeapon(bs, g);
            if moveresult.weapon == -1 {
                // FIXME: run away!
                moveresult.weapon = 0;
            }
            if moveresult.weapon != 0 {
                //
                moveresult.flags |= MOVERESULT_MOVEMENTWEAPON | MOVERESULT_MOVEMENTVIEW;
                // if holding the right weapon
                if g.bs(bs).cur_ps.weapon == moveresult.weapon {
                    // if the bot is pretty close with it's aim
                    if InFieldOfVision(&g.bs(bs).viewangles, 20.0, &mut moveresult.ideal_viewangles)
                        != 0
                    {
                        //
                        ({ let (eye, en) = { let b = g.bs(bs); (b.eye, b.entitynum) }; BotAI_Trace(
                            &mut bsptrace,
                            &eye,
                            &vec3_origin,
                            &vec3_origin,
                            &mut target,
                            en,
                            MASK_SHOT,
                            g) });
                        // if the mine is visible from the current position
                        if bsptrace.fraction >= 1.0 || bsptrace.ent == state.number {
                            // shoot at the mine
                            trap_EA_Attack(g.bs(bs).client);
                        }
                    }
                }
            }
        }
    }
    if moveresult.flags & MOVERESULT_BLOCKEDBYAVOIDSPOT != 0 {
        g.bs(bs).blockedbyavoidspot_time = FloatTime(g) + 5.0;
    }
    // if blocked by an avoid spot and the view angles and weapon are used for movement
    if g.bs(bs).blockedbyavoidspot_time > FloatTime(g)
        && moveresult.flags & (MOVERESULT_MOVEMENTVIEW | MOVERESULT_MOVEMENTWEAPON) == 0
    {
        bestdist = 300.0;
        bestmine = -1;
        let mut i: c_int = 0;
        while i < g.bs(bs).numproxmines {
            BotAI_GetEntityState(g.bs(bs).proxmines[i as usize], &mut state, g);
            VectorSubtract(&state.pos.trBase, &g.bs(bs).origin, &mut dir);
            dist = VectorLength(&dir);
            if dist < bestdist {
                bestdist = dist;
                bestmine = i;
            }
            i += 1;
        }
        if bestmine != -1 {
            //
            // state->generic1 == TEAM_RED || state->generic1 == TEAM_BLUE
            //
            // deactivate prox mines in the bot's path by shooting
            // rockets or plasma cells etc. at them
            BotAI_GetEntityState(g.bs(bs).proxmines[bestmine as usize], &mut state, g);
            VectorCopy(&state.pos.trBase, &mut target);
            target[2] += 2.0;
            VectorSubtract(&target, &g.bs(bs).eye, &mut dir);
            vectoangles(&dir, &mut moveresult.ideal_viewangles);
            // if the bot has a weapon that does splash damage
            let inventory = g.bs(bs).inventory;
    let inv = |i: c_int| inventory[i as usize];
            if inv(INVENTORY_PLASMAGUN) > 0 && inv(INVENTORY_CELLS) > 0 {
                moveresult.weapon = WEAPONINDEX_PLASMAGUN;
            } else if inv(INVENTORY_ROCKETLAUNCHER) > 0 && inv(INVENTORY_ROCKETS) > 0 {
                moveresult.weapon = WEAPONINDEX_ROCKET_LAUNCHER;
            } else if inv(INVENTORY_BFG10K) > 0 && inv(INVENTORY_BFGAMMO) > 0 {
                moveresult.weapon = WEAPONINDEX_BFG;
            } else {
                moveresult.weapon = 0;
            }
            if moveresult.weapon != 0 {
                //
                moveresult.flags |= MOVERESULT_MOVEMENTWEAPON | MOVERESULT_MOVEMENTVIEW;
                // if holding the right weapon
                if g.bs(bs).cur_ps.weapon == moveresult.weapon {
                    // if the bot is pretty close with it's aim
                    if InFieldOfVision(&g.bs(bs).viewangles, 20.0, &mut moveresult.ideal_viewangles)
                        != 0
                    {
                        //
                        ({ let (eye, en) = { let b = g.bs(bs); (b.eye, b.entitynum) }; BotAI_Trace(
                            &mut bsptrace,
                            &eye,
                            &vec3_origin,
                            &vec3_origin,
                            &mut target,
                            en,
                            MASK_SHOT,
                            g) });
                        // if the mine is visible from the current position
                        if bsptrace.fraction >= 1.0 || bsptrace.ent == state.number {
                            // shoot at the mine
                            trap_EA_Attack(g.bs(bs).client);
                        }
                    }
                }
            }
        }
    }
}

/*
==================
AIEnter_Seek_ActivateEntity
==================
*/
pub fn AIEnter_Seek_ActivateEntity(bs: usize, s: &CStr, g: &mut Game) {
    BotRecordNodeSwitch(bs, c"activate entity", c"", s, g);
    g.bs(bs).ainode = Some(AINode_Seek_ActivateEntity);
}

/// The tfl of the movement nodes: TFL_DEFAULT, the grapple when bot_grapple
/// is set, lava and slime when the bot is in them.
#[inline(always)]
fn set_tfl(bs: usize, g: &mut Game) {
    g.bs(bs).tfl = TFL_DEFAULT;
    if g.cv.bot_grapple.integer != 0 {
        g.bs(bs).tfl |= TFL_GRAPPLEHOOK;
    }
    //if in lava or slime the bot should be able to get out
    if BotInLavaOrSlime(bs, g) != 0 {
        g.bs(bs).tfl |= TFL_LAVA | TFL_SLIME;
    }
}

/*
==================
AINode_Seek_Activate_Entity
==================
*/
pub fn AINode_Seek_ActivateEntity(bs: usize, g: &mut Game) -> c_int {
    let goal: bot_goal_t;
    let mut target: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut ideal_viewangles: vec3_t = [0.0; 3];
    let mut moveresult: bot_moveresult_t = q3zero::zeroed();
    let mut targetvisible: c_int;
    let mut bsptrace: bsp_trace_t = q3zero::zeroed();
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();

    if BotIsObserver(bs, g) != 0 {
        BotClearActivateGoalStack(bs, g);
        AIEnter_Observer(bs, c"active entity: observer", g);
        return qfalse as c_int;
    }
    //if in the intermission
    if BotIntermission(bs, g) != 0 {
        BotClearActivateGoalStack(bs, g);
        AIEnter_Intermission(bs, c"activate entity: intermission", g);
        return qfalse as c_int;
    }
    //respawn if dead
    if BotIsDead(bs, g) != 0 {
        BotClearActivateGoalStack(bs, g);
        AIEnter_Respawn(bs, c"activate entity: bot dead", g);
        return qfalse as c_int;
    }
    //
    // if in lava or slime the bot should be able to get out
    set_tfl(bs, g);
    // map specific code
    BotMapScripts(bs, g);
    // no enemy
    g.bs(bs).enemy = -1;
    // if the bot has no activate goal
    if g.bs(bs).activatestack.is_none() {
        BotClearActivateGoalStack(bs, g);
        AIEnter_Seek_NBG(bs, c"activate entity: no goal", g);
        return qfalse as c_int;
    }
    //
    // a copy of the goal on the top of the stack: the stack entry it was
    // is not written through it
    goal = activate_top(bs, g).goal;
    // initialize target being visible to false
    targetvisible = qfalse as c_int;
    // if the bot has to shoot at a target to activate something
    if activate_top(bs, g).shoot != 0 {
        //
        let eye = g.bs(bs).eye;
        let entitynum = g.bs(bs).entitynum;
        let atarget = activate_top(bs, g).target;
        BotAI_Trace(&mut bsptrace, &eye, &vec3_origin, &vec3_origin, &atarget, entitynum, MASK_SHOT, g);
        // if the shootable entity is visible from the current position
        if bsptrace.fraction >= 1.0 || bsptrace.ent == goal.entitynum {
            targetvisible = qtrue as c_int;
            // if holding the right weapon
            if g.bs(bs).cur_ps.weapon == activate_top(bs, g).weapon {
                let atarget = activate_top(bs, g).target;
                VectorSubtract(&atarget, &g.bs(bs).eye, &mut dir);
                vectoangles(&dir, &mut ideal_viewangles);
                // if the bot is pretty close with it's aim
                if InFieldOfVision(&g.bs(bs).viewangles, 20.0, &mut ideal_viewangles) != 0 {
                    trap_EA_Attack(g.bs(bs).client);
                }
            }
        }
    }
    // if the shoot target is visible
    if targetvisible != 0 {
        // get the entity info of the entity the bot is shooting at
        BotEntityInfo(goal.entitynum, &mut entinfo);
        // if the entity the bot shoots at moved
        if !VectorCompare(&activate_top(bs, g).origin, &entinfo.origin) {
            activate_top(bs, g).time = 0.0;
        }
        // if the activate goal has been activated or the bot takes too long
        if activate_top(bs, g).time < FloatTime(g) {
            BotPopFromActivateGoalStack(bs, g);
            // if there are more activate goals on the stack
            if g.bs(bs).activatestack.is_some() {
                activate_top(bs, g).time = FloatTime(g) + 10.0;
                return qfalse as c_int;
            }
            AIEnter_Seek_NBG(bs, c"activate entity: time out", g);
            return qfalse as c_int;
        }
        moveresult = q3zero::zeroed();
    } else {
        // if the bot has no goal (goal is the address of the stack entry's: never NULL)
        // if the bot does not have a shoot goal
        if activate_top(bs, g).shoot == 0 {
            //if the bot touches the current goal
            if ({ let o = g.bs(bs).origin; trap_BotTouchingGoal(&o, &goal, g) }) != 0 {
                activate_top(bs, g).time = 0.0;
            }
        }
        // if the activate goal has been activated or the bot takes too long
        if activate_top(bs, g).time < FloatTime(g) {
            BotPopFromActivateGoalStack(bs, g);
            // if there are more activate goals on the stack
            if g.bs(bs).activatestack.is_some() {
                activate_top(bs, g).time = FloatTime(g) + 10.0;
                return qfalse as c_int;
            }
            AIEnter_Seek_NBG(bs, c"activate entity: activated", g);
            return qfalse as c_int;
        }
        //predict obstacles
        if BotAIPredictObstacles(bs, &goal, g) != 0 {
            return qfalse as c_int;
        }
        //initialize the movement state
        BotSetupForMovement(bs, g);
        //move towards the goal
        trap_BotMoveToGoal(&mut moveresult, g.bs(bs).ms, &goal, g.bs(bs).tfl, g);
        //if the movement failed
        if moveresult.failure != 0 {
            //reset the avoid reach, otherwise bot is stuck in current area
            trap_BotResetAvoidReach(g.bs(bs).ms, g);
            //
            activate_top(bs, g).time = 0.0;
        }
        //check if the bot is blocked
        BotAIBlocked(bs, &mut moveresult, qtrue as c_int, g);
    }
    //
    BotClearPath(bs, &mut moveresult, g);
    // if the bot has to shoot to activate
    if activate_top(bs, g).shoot != 0 {
        // if the view angles aren't yet used for the movement
        if moveresult.flags & MOVERESULT_MOVEMENTVIEW == 0 {
            let atarget = activate_top(bs, g).target;
                VectorSubtract(&atarget, &g.bs(bs).eye, &mut dir);
            vectoangles(&dir, &mut moveresult.ideal_viewangles);
            moveresult.flags |= MOVERESULT_MOVEMENTVIEW;
        }
        // if there's no weapon yet used for the movement
        if moveresult.flags & MOVERESULT_MOVEMENTWEAPON == 0 {
            moveresult.flags |= MOVERESULT_MOVEMENTWEAPON;
            //
            activate_top(bs, g).weapon = BotSelectActivateWeapon(bs, g);
            if activate_top(bs, g).weapon == -1 {
                //FIXME: find a decent weapon first
                activate_top(bs, g).weapon = 0;
            }
            moveresult.weapon = activate_top(bs, g).weapon;
        }
    }
    // if the ideal view angles are set for movement
    if moveresult.flags & (MOVERESULT_MOVEMENTVIEWSET | MOVERESULT_MOVEMENTVIEW | MOVERESULT_SWIMVIEW) != 0 {
        VectorCopy(&moveresult.ideal_viewangles, &mut g.bs(bs).ideal_viewangles);
    }
    // if waiting for something
    else if moveresult.flags & MOVERESULT_WAITING != 0 {
        if random() < g.bs(bs).thinktime * 0.8 {
            BotRoamGoal(bs, &mut target, g);
            VectorSubtract(&target, &g.bs(bs).origin, &mut dir);
            vectoangles(&dir, &mut g.bs(bs).ideal_viewangles);
            g.bs(bs).ideal_viewangles[2] *= 0.5;
        }
    } else if g.bs(bs).flags & BFL_IDEALVIEWSET == 0 {
        if trap_BotMovementViewTarget(g.bs(bs).ms, &goal, g.bs(bs).tfl, 300.0, &mut target, g) != 0 {
            VectorSubtract(&target, &g.bs(bs).origin, &mut dir);
            vectoangles(&dir, &mut g.bs(bs).ideal_viewangles);
        } else {
            vectoangles(&moveresult.movedir, &mut g.bs(bs).ideal_viewangles);
        }
        g.bs(bs).ideal_viewangles[2] *= 0.5;
    }
    // if the weapon is used for the bot movement
    if moveresult.flags & MOVERESULT_MOVEMENTWEAPON != 0 {
        g.bs(bs).weaponnum = moveresult.weapon;
    }
    // if there is an enemy
    if BotFindEnemy(bs, -1, g) != 0 {
        if BotWantsToRetreat(bs, g) != 0 {
            //keep the current long term goal and retreat
            AIEnter_Battle_NBG(bs, c"activate entity: found enemy", g);
        } else {
            trap_BotResetLastAvoidReach(g.bs(bs).ms, g);
            //empty the goal stack
            trap_BotEmptyGoalStack(g.bs(bs).gs);
            //go fight
            AIEnter_Battle_Fight(bs, c"activate entity: found enemy", g);
        }
        BotClearActivateGoalStack(bs, g);
    }
    qtrue as c_int
}

/*
==================
AIEnter_Seek_NBG
==================
*/
pub fn AIEnter_Seek_NBG(bs: usize, s: &CStr, g: &mut Game) {
    let mut goal: bot_goal_t = q3zero::zeroed();
    let mut buf = [0 as c_char; 144];

    if trap_BotGetTopGoal(g.bs(bs).gs, &mut goal) != 0 {
        trap_BotGoalName(goal.number, &mut buf);
        BotRecordNodeSwitch(bs, c"seek NBG", &cstr(&buf), s, g);
    } else {
        BotRecordNodeSwitch(bs, c"seek NBG", c"no goal", s, g);
    }
    g.bs(bs).ainode = Some(AINode_Seek_NBG);
}

/*
==================
AINode_Seek_NBG
==================
*/
pub fn AINode_Seek_NBG(bs: usize, g: &mut Game) -> c_int {
    let mut goal: bot_goal_t = q3zero::zeroed();
    let mut target: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut moveresult: bot_moveresult_t = q3zero::zeroed();

    if BotIsObserver(bs, g) != 0 {
        AIEnter_Observer(bs, c"seek nbg: observer", g);
        return qfalse as c_int;
    }
    //if in the intermission
    if BotIntermission(bs, g) != 0 {
        AIEnter_Intermission(bs, c"seek nbg: intermision", g);
        return qfalse as c_int;
    }
    //respawn if dead
    if BotIsDead(bs, g) != 0 {
        AIEnter_Respawn(bs, c"seek nbg: bot dead", g);
        return qfalse as c_int;
    }
    //
    set_tfl(bs, g);
    //
    if BotCanAndWantsToRocketJump(bs, g) != 0 {
        g.bs(bs).tfl |= TFL_ROCKETJUMP;
    }
    //map specific code
    BotMapScripts(bs, g);
    //no enemy
    g.bs(bs).enemy = -1;
    //if the bot has no goal
    if trap_BotGetTopGoal(g.bs(bs).gs, &mut goal) == 0 {
        g.bs(bs).nbg_time = 0.0;
    }
    //if the bot touches the current goal
    else if BotReachedGoal(bs, &mut goal, g) != 0 {
        BotChooseWeapon(bs, g);
        g.bs(bs).nbg_time = 0.0;
    }
    //
    if g.bs(bs).nbg_time < FloatTime(g) {
        //pop the current goal from the stack
        trap_BotPopGoal(g.bs(bs).gs);
        //check for new nearby items right away
        //NOTE: we canNOT reset the check_time to zero because it would create an endless loop of node switches
        g.bs(bs).check_time = FloatTime(g) + 0.05;
        //go back to seek ltg
        AIEnter_Seek_LTG(bs, c"seek nbg: time out", g);
        return qfalse as c_int;
    }
    //predict obstacles
    if BotAIPredictObstacles(bs, &goal, g) != 0 {
        return qfalse as c_int;
    }
    //initialize the movement state
    BotSetupForMovement(bs, g);
    //move towards the goal
    trap_BotMoveToGoal(&mut moveresult, g.bs(bs).ms, &goal, g.bs(bs).tfl, g);
    //if the movement failed
    if moveresult.failure != 0 {
        //reset the avoid reach, otherwise bot is stuck in current area
        trap_BotResetAvoidReach(g.bs(bs).ms, g);
        g.bs(bs).nbg_time = 0.0;
    }
    //check if the bot is blocked
    BotAIBlocked(bs, &mut moveresult, qtrue as c_int, g);
    //
    BotClearPath(bs, &mut moveresult, g);
    //if the viewangles are used for the movement
    if moveresult.flags & (MOVERESULT_MOVEMENTVIEWSET | MOVERESULT_MOVEMENTVIEW | MOVERESULT_SWIMVIEW) != 0 {
        VectorCopy(&moveresult.ideal_viewangles, &mut g.bs(bs).ideal_viewangles);
    }
    //if waiting for something
    else if moveresult.flags & MOVERESULT_WAITING != 0 {
        if random() < g.bs(bs).thinktime * 0.8 {
            BotRoamGoal(bs, &mut target, g);
            VectorSubtract(&target, &g.bs(bs).origin, &mut dir);
            vectoangles(&dir, &mut g.bs(bs).ideal_viewangles);
            g.bs(bs).ideal_viewangles[2] *= 0.5;
        }
    } else if g.bs(bs).flags & BFL_IDEALVIEWSET == 0 {
        if trap_BotGetSecondGoal(g.bs(bs).gs, &mut goal) == 0 {
            trap_BotGetTopGoal(g.bs(bs).gs, &mut goal);
        }
        if trap_BotMovementViewTarget(g.bs(bs).ms, &goal, g.bs(bs).tfl, 300.0, &mut target, g) != 0 {
            VectorSubtract(&target, &g.bs(bs).origin, &mut dir);
            vectoangles(&dir, &mut g.bs(bs).ideal_viewangles);
        }
        //FIXME: look at cluster portals?
        else {
            vectoangles(&moveresult.movedir, &mut g.bs(bs).ideal_viewangles);
        }
        g.bs(bs).ideal_viewangles[2] *= 0.5;
    }
    //if the weapon is used for the bot movement
    if moveresult.flags & MOVERESULT_MOVEMENTWEAPON != 0 {
        g.bs(bs).weaponnum = moveresult.weapon;
    }
    //if there is an enemy
    if BotFindEnemy(bs, -1, g) != 0 {
        if BotWantsToRetreat(bs, g) != 0 {
            //keep the current long term goal and retreat
            AIEnter_Battle_NBG(bs, c"seek nbg: found enemy", g);
        } else {
            trap_BotResetLastAvoidReach(g.bs(bs).ms, g);
            //empty the goal stack
            trap_BotEmptyGoalStack(g.bs(bs).gs);
            //go fight
            AIEnter_Battle_Fight(bs, c"seek nbg: found enemy", g);
        }
    }
    qtrue as c_int
}

/*
==================
AIEnter_Seek_LTG
==================
*/
pub fn AIEnter_Seek_LTG(bs: usize, s: &CStr, g: &mut Game) {
    let mut goal: bot_goal_t = q3zero::zeroed();
    let mut buf = [0 as c_char; 144];

    if trap_BotGetTopGoal(g.bs(bs).gs, &mut goal) != 0 {
        trap_BotGoalName(goal.number, &mut buf);
        BotRecordNodeSwitch(bs, c"seek LTG", &cstr(&buf), s, g);
    } else {
        BotRecordNodeSwitch(bs, c"seek LTG", c"no goal", s, g);
    }
    g.bs(bs).ainode = Some(AINode_Seek_LTG);
}

/*
==================
AINode_Seek_LTG
==================
*/
pub fn AINode_Seek_LTG(bs: usize, g: &mut Game) -> c_int {
    let mut goal: bot_goal_t = q3zero::zeroed();
    let mut target: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut moveresult: bot_moveresult_t = q3zero::zeroed();
    let mut range: c_int;
    //char buf[128];
    //bot_goal_t tmpgoal;

    if BotIsObserver(bs, g) != 0 {
        AIEnter_Observer(bs, c"seek ltg: observer", g);
        return qfalse as c_int;
    }
    //if in the intermission
    if BotIntermission(bs, g) != 0 {
        AIEnter_Intermission(bs, c"seek ltg: intermission", g);
        return qfalse as c_int;
    }
    //respawn if dead
    if BotIsDead(bs, g) != 0 {
        AIEnter_Respawn(bs, c"seek ltg: bot dead", g);
        return qfalse as c_int;
    }
    //
    if BotChat_Random(bs, g) != 0 {
        g.bs(bs).stand_time = FloatTime(g) + BotChatTime(bs, g);
        AIEnter_Stand(bs, c"seek ltg: random chat", g);
        return qfalse as c_int;
    }
    //
    set_tfl(bs, g);
    //
    if BotCanAndWantsToRocketJump(bs, g) != 0 {
        g.bs(bs).tfl |= TFL_ROCKETJUMP;
    }
    //map specific code
    BotMapScripts(bs, g);
    //no enemy
    g.bs(bs).enemy = -1;
    //
    if g.bs(bs).killedenemy_time > FloatTime(g) - 2.0 {
        if random() < g.bs(bs).thinktime * 1.0 {
            trap_EA_Gesture(g.bs(bs).client);
        }
    }
    //if there is an enemy
    if BotFindEnemy(bs, -1, g) != 0 {
        if BotWantsToRetreat(bs, g) != 0 {
            //keep the current long term goal and retreat
            AIEnter_Battle_Retreat(bs, c"seek ltg: found enemy", g);
            return qfalse as c_int;
        } else {
            trap_BotResetLastAvoidReach(g.bs(bs).ms, g);
            //empty the goal stack
            trap_BotEmptyGoalStack(g.bs(bs).gs);
            //go fight
            AIEnter_Battle_Fight(bs, c"seek ltg: found enemy", g);
            return qfalse as c_int;
        }
    }
    //
    BotTeamGoals(bs, qfalse as c_int, g);
    //get the current long term goal
    if BotLongTermGoal(bs, g.bs(bs).tfl, qfalse as c_int, &mut goal, g) == 0 {
        return qtrue as c_int;
    }
    //check for nearby goals periodicly
    if g.bs(bs).check_time < FloatTime(g) {
        g.bs(bs).check_time = FloatTime(g) + 0.5;
        //check if the bot wants to camp
        BotWantsToCamp(bs, g);
        //
        if g.bs(bs).ltgtype == LTG_DEFENDKEYAREA {
            range = 400;
        } else {
            range = 150;
        }
        //
        // #ifdef CTF
        if g.ai.gametype == GT_CTF {
            //if carrying a flag the bot shouldn't be distracted too much
            if BotCTFCarryingFlag(bs, g) != 0 {
                range = 50;
            }
        } else {
            #[cfg(missionpack)]
            {
                if g.ai.gametype == GT_1FCTF {
                    if Bot1FCTFCarryingFlag(bs, g) != 0 {
                        range = 50;
                    }
                } else if g.ai.gametype == GT_HARVESTER {
                    if BotHarvesterCarryingCubes(bs, g) != 0 {
                        range = 80;
                    }
                }
            }
        }
        //
        if BotNearbyGoal(bs, g.bs(bs).tfl, Some(&goal), range as f32, g) != 0 {
            trap_BotResetLastAvoidReach(g.bs(bs).ms, g);
            //get the goal at the top of the stack
            //trap_BotGetTopGoal(bs->gs, &tmpgoal);
            //trap_BotGoalName(tmpgoal.number, buf, 144);
            //BotAI_Print(PRT_MESSAGE, "new nearby goal %s\n", buf);
            //time the bot gets to pick up the nearby goal item
            g.bs(bs).nbg_time = FloatTime(g) + 4.0 + range as f32 * 0.01;
            AIEnter_Seek_NBG(bs, c"ltg seek: nbg", g);
            return qfalse as c_int;
        }
    }
    //predict obstacles
    if BotAIPredictObstacles(bs, &goal, g) != 0 {
        return qfalse as c_int;
    }
    //initialize the movement state
    BotSetupForMovement(bs, g);
    //move towards the goal
    trap_BotMoveToGoal(&mut moveresult, g.bs(bs).ms, &goal, g.bs(bs).tfl, g);
    //if the movement failed
    if moveresult.failure != 0 {
        //reset the avoid reach, otherwise bot is stuck in current area
        trap_BotResetAvoidReach(g.bs(bs).ms, g);
        //BotAI_Print(PRT_MESSAGE, "movement failure %d\n", moveresult.traveltype);
        g.bs(bs).ltg_time = 0.0;
    }
    //
    BotAIBlocked(bs, &mut moveresult, qtrue as c_int, g);
    //
    BotClearPath(bs, &mut moveresult, g);
    //if the viewangles are used for the movement
    if moveresult.flags & (MOVERESULT_MOVEMENTVIEWSET | MOVERESULT_MOVEMENTVIEW | MOVERESULT_SWIMVIEW) != 0 {
        VectorCopy(&moveresult.ideal_viewangles, &mut g.bs(bs).ideal_viewangles);
    }
    //if waiting for something
    else if moveresult.flags & MOVERESULT_WAITING != 0 {
        if random() < g.bs(bs).thinktime * 0.8 {
            BotRoamGoal(bs, &mut target, g);
            VectorSubtract(&target, &g.bs(bs).origin, &mut dir);
            vectoangles(&dir, &mut g.bs(bs).ideal_viewangles);
            g.bs(bs).ideal_viewangles[2] *= 0.5;
        }
    } else if g.bs(bs).flags & BFL_IDEALVIEWSET == 0 {
        if trap_BotMovementViewTarget(g.bs(bs).ms, &goal, g.bs(bs).tfl, 300.0, &mut target, g) != 0 {
            VectorSubtract(&target, &g.bs(bs).origin, &mut dir);
            vectoangles(&dir, &mut g.bs(bs).ideal_viewangles);
        }
        //FIXME: look at cluster portals?
        else if VectorLengthSquared(&moveresult.movedir) != 0.0 {
            vectoangles(&moveresult.movedir, &mut g.bs(bs).ideal_viewangles);
        } else if random() < g.bs(bs).thinktime * 0.8 {
            BotRoamGoal(bs, &mut target, g);
            VectorSubtract(&target, &g.bs(bs).origin, &mut dir);
            vectoangles(&dir, &mut g.bs(bs).ideal_viewangles);
            g.bs(bs).ideal_viewangles[2] *= 0.5;
        }
        g.bs(bs).ideal_viewangles[2] *= 0.5;
    }
    //if the weapon is used for the bot movement
    if moveresult.flags & MOVERESULT_MOVEMENTWEAPON != 0 {
        g.bs(bs).weaponnum = moveresult.weapon;
    }
    //
    qtrue as c_int
}

/*
==================
AIEnter_Battle_Fight
==================
*/
pub fn AIEnter_Battle_Fight(bs: usize, s: &CStr, g: &mut Game) {
    BotRecordNodeSwitch(bs, c"battle fight", c"", s, g);
    trap_BotResetLastAvoidReach(g.bs(bs).ms, g);
    g.bs(bs).ainode = Some(AINode_Battle_Fight);
}

/*
==================
AIEnter_Battle_Fight
==================
*/
pub fn AIEnter_Battle_SuicidalFight(bs: usize, s: &CStr, g: &mut Game) {
    BotRecordNodeSwitch(bs, c"battle fight", c"", s, g);
    trap_BotResetLastAvoidReach(g.bs(bs).ms, g);
    g.bs(bs).ainode = Some(AINode_Battle_Fight);
    g.bs(bs).flags |= BFL_FIGHTSUICIDAL;
}

/// `target[2] += 16` when the bot attacks an obelisk (MISSIONPACK): the
/// enemy's origin is the obelisk's base. Nothing in baseq3.
#[inline(always)]
#[allow(unused_variables)]
fn obelisk_target(bs: usize, target: &mut vec3_t, g: &mut Game) {
    // if not a player enemy
    if g.bs(bs).enemy >= MAX_CLIENTS {
        #[cfg(missionpack)]
        {
            // if attacking an obelisk
            if g.bs(bs).enemy == g.ai.redobelisk.entitynum || g.bs(bs).enemy == g.ai.blueobelisk.entitynum {
                target[2] += 16.0;
            }
        }
    }
}

/*
==================
AINode_Battle_Fight
==================
*/
pub fn AINode_Battle_Fight(bs: usize, g: &mut Game) -> c_int {
    let mut target: vec3_t = [0.0; 3];
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    let mut moveresult: bot_moveresult_t;

    if BotIsObserver(bs, g) != 0 {
        AIEnter_Observer(bs, c"battle fight: observer", g);
        return qfalse as c_int;
    }

    //if in the intermission
    if BotIntermission(bs, g) != 0 {
        AIEnter_Intermission(bs, c"battle fight: intermission", g);
        return qfalse as c_int;
    }
    //respawn if dead
    if BotIsDead(bs, g) != 0 {
        AIEnter_Respawn(bs, c"battle fight: bot dead", g);
        return qfalse as c_int;
    }
    //if there is another better enemy
    if BotFindEnemy(bs, g.bs(bs).enemy, g) != 0 {}
    //if no enemy
    if g.bs(bs).enemy < 0 {
        AIEnter_Seek_LTG(bs, c"battle fight: no enemy", g);
        return qfalse as c_int;
    }
    //
    BotEntityInfo(g.bs(bs).enemy, &mut entinfo);
    //if the enemy is dead
    if g.bs(bs).enemydeath_time != 0.0 {
        if g.bs(bs).enemydeath_time < FloatTime(g) - 1.0 {
            g.bs(bs).enemydeath_time = 0.0;
            if g.bs(bs).enemysuicide != 0 {
                BotChat_EnemySuicide(bs, g);
            }
            if g.bs(bs).lastkilledplayer == g.bs(bs).enemy && BotChat_Kill(bs, g) != 0 {
                g.bs(bs).stand_time = FloatTime(g) + BotChatTime(bs, g);
                AIEnter_Stand(bs, c"battle fight: enemy dead", g);
            } else {
                g.bs(bs).ltg_time = 0.0;
                AIEnter_Seek_LTG(bs, c"battle fight: enemy dead", g);
            }
            return qfalse as c_int;
        }
    } else {
        if EntityIsDead(&mut entinfo, g) != 0 {
            g.bs(bs).enemydeath_time = FloatTime(g);
        }
    }
    //if the enemy is invisible and not shooting the bot looses track easily
    if EntityIsInvisible(&mut entinfo) != 0 && EntityIsShooting(&mut entinfo) == 0 {
        if random() < 0.2 {
            AIEnter_Seek_LTG(bs, c"battle fight: invisible", g);
            return qfalse as c_int;
        }
    }
    //
    VectorCopy(&entinfo.origin, &mut target);
    // if not a player enemy, if attacking an obelisk
    obelisk_target(bs, &mut target, g);
    //update the reachability area and origin if possible
    let areanum = BotPointAreaNum(&mut target);
    if areanum != 0 && trap_AAS_AreaReachability(areanum) != 0 {
        VectorCopy(&target, &mut g.bs(bs).lastenemyorigin);
        g.bs(bs).lastenemyareanum = areanum;
    }
    //update the attack inventory values
    BotUpdateBattleInventory(bs, g.bs(bs).enemy, g);
    //if the bot's health decreased
    if g.bs(bs).lastframe_health > g.bs(bs).inventory[INVENTORY_HEALTH as usize] {
        if BotChat_HitNoDeath(bs, g) != 0 {
            g.bs(bs).stand_time = FloatTime(g) + BotChatTime(bs, g);
            AIEnter_Stand(bs, c"battle fight: chat health decreased", g);
            return qfalse as c_int;
        }
    }
    //if the bot hit someone
    if g.bs(bs).cur_ps.persistant[PERS_HITS as usize] > g.bs(bs).lasthitcount {
        if BotChat_HitNoKill(bs, g) != 0 {
            g.bs(bs).stand_time = FloatTime(g) + BotChatTime(bs, g);
            AIEnter_Stand(bs, c"battle fight: chat hit someone", g);
            return qfalse as c_int;
        }
    }
    //if the enemy is not visible
    if bot_entity_visible(bs, 360.0, g.bs(bs).enemy, g)
        == 0.0
    {
        if BotWantsToChase(bs, g) != 0 {
            AIEnter_Battle_Chase(bs, c"battle fight: enemy out of sight", g);
            return qfalse as c_int;
        } else {
            AIEnter_Seek_LTG(bs, c"battle fight: enemy out of sight", g);
            return qfalse as c_int;
        }
    }
    //use holdable items
    BotBattleUseItems(bs, g);
    //
    set_tfl(bs, g);
    //
    if BotCanAndWantsToRocketJump(bs, g) != 0 {
        g.bs(bs).tfl |= TFL_ROCKETJUMP;
    }
    //choose the best weapon to fight with
    BotChooseWeapon(bs, g);
    //do attack movements
    moveresult = BotAttackMove(bs, g.bs(bs).tfl, g);
    //if the movement failed
    if moveresult.failure != 0 {
        //reset the avoid reach, otherwise bot is stuck in current area
        trap_BotResetAvoidReach(g.bs(bs).ms, g);
        //BotAI_Print(PRT_MESSAGE, "movement failure %d\n", moveresult.traveltype);
        g.bs(bs).ltg_time = 0.0;
    }
    //
    BotAIBlocked(bs, &mut moveresult, qfalse as c_int, g);
    //aim at the enemy
    BotAimAtEnemy(bs, g);
    //attack the enemy if possible
    BotCheckAttack(bs, g);
    //if the bot wants to retreat
    if g.bs(bs).flags & BFL_FIGHTSUICIDAL == 0 {
        if BotWantsToRetreat(bs, g) != 0 {
            AIEnter_Battle_Retreat(bs, c"battle fight: wants to retreat", g);
            return qtrue as c_int;
        }
    }
    qtrue as c_int
}

/*
==================
AIEnter_Battle_Chase
==================
*/
pub fn AIEnter_Battle_Chase(bs: usize, s: &CStr, g: &mut Game) {
    BotRecordNodeSwitch(bs, c"battle chase", c"", s, g);
    g.bs(bs).chase_time = FloatTime(g);
    g.bs(bs).ainode = Some(AINode_Battle_Chase);
}

/*
==================
AINode_Battle_Chase
==================
*/
pub fn AINode_Battle_Chase(bs: usize, g: &mut Game) -> c_int {
    let mut goal: bot_goal_t = q3zero::zeroed();
    let mut target: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut moveresult: bot_moveresult_t = q3zero::zeroed();
    let range: f32;

    if BotIsObserver(bs, g) != 0 {
        AIEnter_Observer(bs, c"battle chase: observer", g);
        return qfalse as c_int;
    }
    //if in the intermission
    if BotIntermission(bs, g) != 0 {
        AIEnter_Intermission(bs, c"battle chase: intermission", g);
        return qfalse as c_int;
    }
    //respawn if dead
    if BotIsDead(bs, g) != 0 {
        AIEnter_Respawn(bs, c"battle chase: bot dead", g);
        return qfalse as c_int;
    }
    //if no enemy
    if g.bs(bs).enemy < 0 {
        AIEnter_Seek_LTG(bs, c"battle chase: no enemy", g);
        return qfalse as c_int;
    }
    //if the enemy is visible
    if bot_entity_visible(bs, 360.0, g.bs(bs).enemy, g)
        != 0.0
    {
        AIEnter_Battle_Fight(bs, c"battle chase", g);
        return qfalse as c_int;
    }
    //if there is another enemy
    if BotFindEnemy(bs, -1, g) != 0 {
        AIEnter_Battle_Fight(bs, c"battle chase: better enemy", g);
        return qfalse as c_int;
    }
    //there is no last enemy area
    if g.bs(bs).lastenemyareanum == 0 {
        AIEnter_Seek_LTG(bs, c"battle chase: no enemy area", g);
        return qfalse as c_int;
    }
    //
    set_tfl(bs, g);
    //
    if BotCanAndWantsToRocketJump(bs, g) != 0 {
        g.bs(bs).tfl |= TFL_ROCKETJUMP;
    }
    //map specific code
    BotMapScripts(bs, g);
    //create the chase goal
    goal.entitynum = g.bs(bs).enemy;
    goal.areanum = g.bs(bs).lastenemyareanum;
    VectorCopy(&g.bs(bs).lastenemyorigin, &mut goal.origin);
    VectorSet(&mut goal.mins, -8.0, -8.0, -8.0);
    VectorSet(&mut goal.maxs, 8.0, 8.0, 8.0);
    //if the last seen enemy spot is reached the enemy could not be found
    if ({ let o = g.bs(bs).origin; trap_BotTouchingGoal(&o, &goal, g) }) != 0 {
        g.bs(bs).chase_time = 0.0;
    }
    //if there's no chase time left
    if g.bs(bs).chase_time == 0.0 || g.bs(bs).chase_time < FloatTime(g) - 10.0 {
        AIEnter_Seek_LTG(bs, c"battle chase: time out", g);
        return qfalse as c_int;
    }
    //check for nearby goals periodicly
    if g.bs(bs).check_time < FloatTime(g) {
        g.bs(bs).check_time = FloatTime(g) + 1.0;
        range = 150.0;
        //
        if BotNearbyGoal(bs, g.bs(bs).tfl, Some(&goal), range, g) != 0 {
            //the bot gets 5 seconds to pick up the nearby goal item
            g.bs(bs).nbg_time = FloatTime(g) + 0.1 * range + 1.0;
            trap_BotResetLastAvoidReach(g.bs(bs).ms, g);
            AIEnter_Battle_NBG(bs, c"battle chase: nbg", g);
            return qfalse as c_int;
        }
    }
    //
    BotUpdateBattleInventory(bs, g.bs(bs).enemy, g);
    //initialize the movement state
    BotSetupForMovement(bs, g);
    //move towards the goal
    trap_BotMoveToGoal(&mut moveresult, g.bs(bs).ms, &goal, g.bs(bs).tfl, g);
    //if the movement failed
    if moveresult.failure != 0 {
        //reset the avoid reach, otherwise bot is stuck in current area
        trap_BotResetAvoidReach(g.bs(bs).ms, g);
        //BotAI_Print(PRT_MESSAGE, "movement failure %d\n", moveresult.traveltype);
        g.bs(bs).ltg_time = 0.0;
    }
    //
    BotAIBlocked(bs, &mut moveresult, qfalse as c_int, g);
    //
    if moveresult.flags & (MOVERESULT_MOVEMENTVIEWSET | MOVERESULT_MOVEMENTVIEW | MOVERESULT_SWIMVIEW) != 0 {
        VectorCopy(&moveresult.ideal_viewangles, &mut g.bs(bs).ideal_viewangles);
    } else if g.bs(bs).flags & BFL_IDEALVIEWSET == 0 {
        if g.bs(bs).chase_time > FloatTime(g) - 2.0 {
            BotAimAtEnemy(bs, g);
        } else {
            if trap_BotMovementViewTarget(g.bs(bs).ms, &goal, g.bs(bs).tfl, 300.0, &mut target, g) != 0 {
                VectorSubtract(&target, &g.bs(bs).origin, &mut dir);
                vectoangles(&dir, &mut g.bs(bs).ideal_viewangles);
            } else {
                vectoangles(&moveresult.movedir, &mut g.bs(bs).ideal_viewangles);
            }
        }
        g.bs(bs).ideal_viewangles[2] *= 0.5;
    }
    //if the weapon is used for the bot movement
    if moveresult.flags & MOVERESULT_MOVEMENTWEAPON != 0 {
        g.bs(bs).weaponnum = moveresult.weapon;
    }
    //if the bot is in the area the enemy was last seen in
    if g.bs(bs).areanum == g.bs(bs).lastenemyareanum {
        g.bs(bs).chase_time = 0.0;
    }
    //if the bot wants to retreat (the bot could have been damage during the chase)
    if BotWantsToRetreat(bs, g) != 0 {
        AIEnter_Battle_Retreat(bs, c"battle chase: wants to retreat", g);
        return qtrue as c_int;
    }
    qtrue as c_int
}

/*
==================
AIEnter_Battle_Retreat
==================
*/
pub fn AIEnter_Battle_Retreat(bs: usize, s: &CStr, g: &mut Game) {
    BotRecordNodeSwitch(bs, c"battle retreat", c"", s, g);
    g.bs(bs).ainode = Some(AINode_Battle_Retreat);
}

/*
==================
AINode_Battle_Retreat
==================
*/
pub fn AINode_Battle_Retreat(bs: usize, g: &mut Game) -> c_int {
    let mut goal: bot_goal_t = q3zero::zeroed();
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    let mut moveresult: bot_moveresult_t = q3zero::zeroed();
    let mut target: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let attack_skill: f32;
    let mut range: f32;

    if BotIsObserver(bs, g) != 0 {
        AIEnter_Observer(bs, c"battle retreat: observer", g);
        return qfalse as c_int;
    }
    //if in the intermission
    if BotIntermission(bs, g) != 0 {
        AIEnter_Intermission(bs, c"battle retreat: intermission", g);
        return qfalse as c_int;
    }
    //respawn if dead
    if BotIsDead(bs, g) != 0 {
        AIEnter_Respawn(bs, c"battle retreat: bot dead", g);
        return qfalse as c_int;
    }
    //if no enemy
    if g.bs(bs).enemy < 0 {
        AIEnter_Seek_LTG(bs, c"battle retreat: no enemy", g);
        return qfalse as c_int;
    }
    //
    BotEntityInfo(g.bs(bs).enemy, &mut entinfo);
    if EntityIsDead(&mut entinfo, g) != 0 {
        AIEnter_Seek_LTG(bs, c"battle retreat: enemy dead", g);
        return qfalse as c_int;
    }
    //if there is another better enemy
    if BotFindEnemy(bs, g.bs(bs).enemy, g) != 0 {}
    //
    set_tfl(bs, g);
    //map specific code
    BotMapScripts(bs, g);
    //update the attack inventory values
    BotUpdateBattleInventory(bs, g.bs(bs).enemy, g);
    //if the bot doesn't want to retreat anymore... probably picked up some nice items
    if BotWantsToChase(bs, g) != 0 {
        //empty the goal stack, when chasing, only the enemy is the goal
        trap_BotEmptyGoalStack(g.bs(bs).gs);
        //go chase the enemy
        AIEnter_Battle_Chase(bs, c"battle retreat: wants to chase", g);
        return qfalse as c_int;
    }
    //update the last time the enemy was visible
    if bot_entity_visible(bs, 360.0, g.bs(bs).enemy, g)
        != 0.0
    {
        g.bs(bs).enemyvisible_time = FloatTime(g);
        VectorCopy(&entinfo.origin, &mut target);
        // if not a player enemy, if attacking an obelisk
        obelisk_target(bs, &mut target, g);
        //update the reachability area and origin if possible
        let areanum = BotPointAreaNum(&mut target);
        if areanum != 0 && trap_AAS_AreaReachability(areanum) != 0 {
            VectorCopy(&target, &mut g.bs(bs).lastenemyorigin);
            g.bs(bs).lastenemyareanum = areanum;
        }
    }
    //if the enemy is NOT visible for 4 seconds
    if g.bs(bs).enemyvisible_time < FloatTime(g) - 4.0 {
        AIEnter_Seek_LTG(bs, c"battle retreat: lost enemy", g);
        return qfalse as c_int;
    }
    //else if the enemy is NOT visible
    else if g.bs(bs).enemyvisible_time < FloatTime(g) {
        //if there is another enemy
        if BotFindEnemy(bs, -1, g) != 0 {
            AIEnter_Battle_Fight(bs, c"battle retreat: another enemy", g);
            return qfalse as c_int;
        }
    }
    //
    BotTeamGoals(bs, qtrue as c_int, g);
    //use holdable items
    BotBattleUseItems(bs, g);
    //get the current long term goal while retreating
    if BotLongTermGoal(bs, g.bs(bs).tfl, qtrue as c_int, &mut goal, g) == 0 {
        AIEnter_Battle_SuicidalFight(bs, c"battle retreat: no way out", g);
        return qfalse as c_int;
    }
    //check for nearby goals periodicly
    if g.bs(bs).check_time < FloatTime(g) {
        g.bs(bs).check_time = FloatTime(g) + 1.0;
        range = 150.0;
        // #ifdef CTF
        if g.ai.gametype == GT_CTF {
            //if carrying a flag the bot shouldn't be distracted too much
            if BotCTFCarryingFlag(bs, g) != 0 {
                range = 50.0;
            }
        } else {
            #[cfg(missionpack)]
            {
                if g.ai.gametype == GT_1FCTF {
                    if Bot1FCTFCarryingFlag(bs, g) != 0 {
                        range = 50.0;
                    }
                } else if g.ai.gametype == GT_HARVESTER {
                    if BotHarvesterCarryingCubes(bs, g) != 0 {
                        range = 80.0;
                    }
                }
            }
        }
        //
        if BotNearbyGoal(bs, g.bs(bs).tfl, Some(&goal), range, g) != 0 {
            trap_BotResetLastAvoidReach(g.bs(bs).ms, g);
            //time the bot gets to pick up the nearby goal item
            g.bs(bs).nbg_time = FloatTime(g) + range / 100.0 + 1.0;
            AIEnter_Battle_NBG(bs, c"battle retreat: nbg", g);
            return qfalse as c_int;
        }
    }
    //initialize the movement state
    BotSetupForMovement(bs, g);
    //move towards the goal
    trap_BotMoveToGoal(&mut moveresult, g.bs(bs).ms, &goal, g.bs(bs).tfl, g);
    //if the movement failed
    if moveresult.failure != 0 {
        //reset the avoid reach, otherwise bot is stuck in current area
        trap_BotResetAvoidReach(g.bs(bs).ms, g);
        //BotAI_Print(PRT_MESSAGE, "movement failure %d\n", moveresult.traveltype);
        g.bs(bs).ltg_time = 0.0;
    }
    //
    BotAIBlocked(bs, &mut moveresult, qfalse as c_int, g);
    //choose the best weapon to fight with
    BotChooseWeapon(bs, g);
    //if the view is fixed for the movement
    if moveresult.flags & (MOVERESULT_MOVEMENTVIEW | MOVERESULT_SWIMVIEW) != 0 {
        VectorCopy(&moveresult.ideal_viewangles, &mut g.bs(bs).ideal_viewangles);
    } else if moveresult.flags & MOVERESULT_MOVEMENTVIEWSET == 0 && g.bs(bs).flags & BFL_IDEALVIEWSET == 0 {
        attack_skill = trap_Characteristic_BFloat(g.bs(bs).character, CHARACTERISTIC_ATTACK_SKILL, 0.0, 1.0);
        //if the bot is skilled anough
        if attack_skill > 0.3 {
            BotAimAtEnemy(bs, g);
        } else {
            if trap_BotMovementViewTarget(g.bs(bs).ms, &goal, g.bs(bs).tfl, 300.0, &mut target, g) != 0 {
                VectorSubtract(&target, &g.bs(bs).origin, &mut dir);
                vectoangles(&dir, &mut g.bs(bs).ideal_viewangles);
            } else {
                vectoangles(&moveresult.movedir, &mut g.bs(bs).ideal_viewangles);
            }
            g.bs(bs).ideal_viewangles[2] *= 0.5;
        }
    }
    //if the weapon is used for the bot movement
    if moveresult.flags & MOVERESULT_MOVEMENTWEAPON != 0 {
        g.bs(bs).weaponnum = moveresult.weapon;
    }
    //attack the enemy if possible
    BotCheckAttack(bs, g);
    //
    qtrue as c_int
}

/*
==================
AIEnter_Battle_NBG
==================
*/
pub fn AIEnter_Battle_NBG(bs: usize, s: &CStr, g: &mut Game) {
    BotRecordNodeSwitch(bs, c"battle NBG", c"", s, g);
    g.bs(bs).ainode = Some(AINode_Battle_NBG);
}

/*
==================
AINode_Battle_NBG
==================
*/
pub fn AINode_Battle_NBG(bs: usize, g: &mut Game) -> c_int {
    let mut goal: bot_goal_t = q3zero::zeroed();
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    let mut moveresult: bot_moveresult_t = q3zero::zeroed();
    let attack_skill: f32;
    let mut target: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];

    if BotIsObserver(bs, g) != 0 {
        AIEnter_Observer(bs, c"battle nbg: observer", g);
        return qfalse as c_int;
    }
    //if in the intermission
    if BotIntermission(bs, g) != 0 {
        AIEnter_Intermission(bs, c"battle nbg: intermission", g);
        return qfalse as c_int;
    }
    //respawn if dead
    if BotIsDead(bs, g) != 0 {
        AIEnter_Respawn(bs, c"battle nbg: bot dead", g);
        return qfalse as c_int;
    }
    //if no enemy
    if g.bs(bs).enemy < 0 {
        AIEnter_Seek_NBG(bs, c"battle nbg: no enemy", g);
        return qfalse as c_int;
    }
    //
    BotEntityInfo(g.bs(bs).enemy, &mut entinfo);
    if EntityIsDead(&mut entinfo, g) != 0 {
        AIEnter_Seek_NBG(bs, c"battle nbg: enemy dead", g);
        return qfalse as c_int;
    }
    //
    set_tfl(bs, g);
    //
    if BotCanAndWantsToRocketJump(bs, g) != 0 {
        g.bs(bs).tfl |= TFL_ROCKETJUMP;
    }
    //map specific code
    BotMapScripts(bs, g);
    //update the last time the enemy was visible
    if bot_entity_visible(bs, 360.0, g.bs(bs).enemy, g)
        != 0.0
    {
        g.bs(bs).enemyvisible_time = FloatTime(g);
        VectorCopy(&entinfo.origin, &mut target);
        // if not a player enemy, if attacking an obelisk
        obelisk_target(bs, &mut target, g);
        //update the reachability area and origin if possible
        let areanum = BotPointAreaNum(&mut target);
        if areanum != 0 && trap_AAS_AreaReachability(areanum) != 0 {
            VectorCopy(&target, &mut g.bs(bs).lastenemyorigin);
            g.bs(bs).lastenemyareanum = areanum;
        }
    }
    //if the bot has no goal or touches the current goal
    if trap_BotGetTopGoal(g.bs(bs).gs, &mut goal) == 0 {
        g.bs(bs).nbg_time = 0.0;
    } else if BotReachedGoal(bs, &mut goal, g) != 0 {
        g.bs(bs).nbg_time = 0.0;
    }
    //
    if g.bs(bs).nbg_time < FloatTime(g) {
        //pop the current goal from the stack
        trap_BotPopGoal(g.bs(bs).gs);
        //if the bot still has a goal
        if trap_BotGetTopGoal(g.bs(bs).gs, &mut goal) != 0 {
            AIEnter_Battle_Retreat(bs, c"battle nbg: time out", g);
        } else {
            AIEnter_Battle_Fight(bs, c"battle nbg: time out", g);
        }
        //
        return qfalse as c_int;
    }
    //initialize the movement state
    BotSetupForMovement(bs, g);
    //move towards the goal
    trap_BotMoveToGoal(&mut moveresult, g.bs(bs).ms, &goal, g.bs(bs).tfl, g);
    //if the movement failed
    if moveresult.failure != 0 {
        //reset the avoid reach, otherwise bot is stuck in current area
        trap_BotResetAvoidReach(g.bs(bs).ms, g);
        //BotAI_Print(PRT_MESSAGE, "movement failure %d\n", moveresult.traveltype);
        g.bs(bs).nbg_time = 0.0;
    }
    //
    BotAIBlocked(bs, &mut moveresult, qfalse as c_int, g);
    //update the attack inventory values
    BotUpdateBattleInventory(bs, g.bs(bs).enemy, g);
    //choose the best weapon to fight with
    BotChooseWeapon(bs, g);
    //if the view is fixed for the movement
    if moveresult.flags & (MOVERESULT_MOVEMENTVIEW | MOVERESULT_SWIMVIEW) != 0 {
        VectorCopy(&moveresult.ideal_viewangles, &mut g.bs(bs).ideal_viewangles);
    } else if moveresult.flags & MOVERESULT_MOVEMENTVIEWSET == 0 && g.bs(bs).flags & BFL_IDEALVIEWSET == 0 {
        attack_skill = trap_Characteristic_BFloat(g.bs(bs).character, CHARACTERISTIC_ATTACK_SKILL, 0.0, 1.0);
        //if the bot is skilled anough and the enemy is visible
        if attack_skill > 0.3 {
            //&& BotEntityVisible(bs->entitynum, bs->eye, bs->viewangles, 360, bs->enemy)
            BotAimAtEnemy(bs, g);
        } else {
            if trap_BotMovementViewTarget(g.bs(bs).ms, &goal, g.bs(bs).tfl, 300.0, &mut target, g) != 0 {
                VectorSubtract(&target, &g.bs(bs).origin, &mut dir);
                vectoangles(&dir, &mut g.bs(bs).ideal_viewangles);
            } else {
                vectoangles(&moveresult.movedir, &mut g.bs(bs).ideal_viewangles);
            }
            g.bs(bs).ideal_viewangles[2] *= 0.5;
        }
    }
    //if the weapon is used for the bot movement
    if moveresult.flags & MOVERESULT_MOVEMENTWEAPON != 0 {
        g.bs(bs).weaponnum = moveresult.weapon;
    }
    //attack the enemy if possible
    BotCheckAttack(bs, g);
    //
    qtrue as c_int
}
