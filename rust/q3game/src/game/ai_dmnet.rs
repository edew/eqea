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
//! (The oracle's ub-patches 07 and 11 in rust/q3ref-game/ub-patches make
//! id's C do what the port does at the undefined reads and writes below.)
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
//!   run to run). Here moveresult starts zeroed (ub-patch 11).
//!   (This may change after the gameplay comparison with the 1.32 QVM.)
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/// A string literal as the C's `char *`.
macro_rules! s {
    ($x:literal) => {
        c!($x) as *mut c_char
    };
}

/// `FloatTime()`: ai_main.h's `#define FloatTime() floattime`
#[inline(always)]
unsafe fn FloatTime() -> f32 {
    floattime
}

// ../../ui/menudef.h: the voice chats
const VOICECHAT_ONGETFLAG: *mut c_char = s!("ongetflag"); // I'm getting the flag
#[cfg_attr(not(missionpack), allow(dead_code))] // used by MISSIONPACK code only
const VOICECHAT_ONOFFENSE: *mut c_char = s!("onoffense"); // I'm on offense
const VOICECHAT_ONDEFENSE: *mut c_char = s!("ondefense"); // I'm on defense
const VOICECHAT_ONRETURNFLAG: *mut c_char = s!("onreturnflag"); // I'm returning our flag
const VOICECHAT_INPOSITION: *mut c_char = s!("inposition"); // I'm in position
const VOICECHAT_YES: *mut c_char = s!("yes"); // yes, affirmative, etc.

//goal flag, see be_ai_goal.h for the other GFL_*
const GFL_AIR: c_int = 128;

#[no_mangle]
pub static mut numnodeswitches: c_int = 0;
#[no_mangle]
pub static mut nodeswitch: [[c_char; 144]; MAX_NODESWITCHES as usize + 1] = [[0; 144]; MAX_NODESWITCHES as usize + 1];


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
#[no_mangle]
pub unsafe extern "C" fn BotResetNodeSwitches() {
    numnodeswitches = 0;
}

/*
==================
BotDumpNodeSwitches
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotDumpNodeSwitches(bs: *mut bot_state_t) {
    let mut netname = [0 as c_char; MAX_NETNAME as usize];

    ClientName((*bs).client, netname.as_mut_ptr(), size_of_val(&netname) as c_int);
    BotAI_Print(
        PRT_MESSAGE,
        s!("%s at %1.1f switched more than %d AI nodes\n"),
        netname.as_ptr(),
        FloatTime() as f64,
        MAX_NODESWITCHES as c_int,
    );
    let mut i: c_int = 0;
    // only the stored switches (see the module comment)
    while i < numnodeswitches && i <= MAX_NODESWITCHES {
        // the C passes the text as the format (see the module comment)
        BotAI_Print(PRT_MESSAGE, s!("%s"), nodeswitch[i as usize].as_ptr());
        i += 1;
    }
    BotAI_Print(PRT_FATAL, s!(""));
}

/*
==================
BotRecordNodeSwitch
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotRecordNodeSwitch(bs: *mut bot_state_t, node: *mut c_char, str: *mut c_char, s: *mut c_char) {
    let mut netname = [0 as c_char; MAX_NETNAME as usize];

    ClientName((*bs).client, netname.as_mut_ptr(), size_of_val(&netname) as c_int);
    // the C writes past the array too (see the module comment)
    if numnodeswitches >= 0 && numnodeswitches <= MAX_NODESWITCHES {
        Com_sprintf(
            nodeswitch[numnodeswitches as usize].as_mut_ptr(),
            144,
            c!("%s at %2.1f entered %s: %s from %s\n"),
            netname.as_ptr(),
            FloatTime() as f64,
            node,
            str,
            s,
        );
    }
    numnodeswitches = numnodeswitches.wrapping_add(1);
}

/*
==================
BotGetAirGoal
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotGetAirGoal(bs: *mut bot_state_t, goal: *mut bot_goal_t) -> c_int {
    let mut bsptrace: bsp_trace_t = core::mem::zeroed();
    let mut end: vec3_t = [0.0; 3];
    let mut mins: vec3_t = [-15.0, -15.0, -2.0];
    let mut maxs: vec3_t = [15.0, 15.0, 2.0];

    //trace up until we hit solid
    VectorCopy((*bs).origin.as_ptr(), end.as_mut_ptr());
    end[2] += 1000.0;
    BotAI_Trace(
        &mut bsptrace,
        (*bs).origin.as_mut_ptr(),
        mins.as_mut_ptr(),
        maxs.as_mut_ptr(),
        end.as_mut_ptr(),
        (*bs).entitynum,
        CONTENTS_SOLID | CONTENTS_PLAYERCLIP,
    );
    //trace down until we hit water
    VectorCopy(bsptrace.endpos.as_ptr(), end.as_mut_ptr());
    BotAI_Trace(
        &mut bsptrace,
        end.as_mut_ptr(),
        mins.as_mut_ptr(),
        maxs.as_mut_ptr(),
        (*bs).origin.as_mut_ptr(),
        (*bs).entitynum,
        CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA,
    );
    //if we found the water surface
    if bsptrace.fraction > 0.0 {
        let areanum = BotPointAreaNum(bsptrace.endpos.as_mut_ptr());
        if areanum != 0 {
            VectorCopy(bsptrace.endpos.as_ptr(), (*goal).origin.as_mut_ptr());
            (*goal).origin[2] -= 2.0;
            (*goal).areanum = areanum;
            (*goal).mins[0] = -15.0;
            (*goal).mins[1] = -15.0;
            (*goal).mins[2] = -1.0;
            (*goal).maxs[0] = 15.0;
            (*goal).maxs[1] = 15.0;
            (*goal).maxs[2] = 1.0;
            (*goal).flags = GFL_AIR;
            (*goal).number = 0;
            (*goal).iteminfo = 0;
            (*goal).entitynum = 0;
            return qtrue as c_int;
        }
    }
    qfalse as c_int
}

/*
==================
BotGoForAir
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotGoForAir(bs: *mut bot_state_t, tfl: c_int, ltg: *mut bot_goal_t, range: f32) -> c_int {
    let mut goal: bot_goal_t = core::mem::zeroed();

    //if the bot needs air
    if (*bs).lastair_time < FloatTime() - 6.0 {
        //
        //if we can find an air goal
        if BotGetAirGoal(bs, &mut goal) != 0 {
            trap_BotPushGoal((*bs).gs, &mut goal as *mut bot_goal_t as *mut c_void);
            return qtrue as c_int;
        } else {
            //get a nearby goal outside the water
            while trap_BotChooseNBGItem(
                (*bs).gs,
                (*bs).origin.as_mut_ptr(),
                (*bs).inventory.as_mut_ptr(),
                tfl,
                ltg as *mut c_void,
                range,
            ) != 0
            {
                trap_BotGetTopGoal((*bs).gs, &mut goal as *mut bot_goal_t as *mut c_void);
                //if the goal is not in water
                if trap_AAS_PointContents(goal.origin.as_mut_ptr()) & (CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA) == 0 {
                    return qtrue as c_int;
                }
                trap_BotPopGoal((*bs).gs);
            }
            trap_BotResetAvoidGoals((*bs).gs);
        }
    }
    qfalse as c_int
}

/*
==================
BotNearbyGoal
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotNearbyGoal(bs: *mut bot_state_t, tfl: c_int, ltg: *mut bot_goal_t, mut range: f32) -> c_int {
    //check if the bot should go for air
    if BotGoForAir(bs, tfl, ltg, range) != 0 {
        return qtrue as c_int;
    }
    //if the bot is carrying the enemy flag
    if BotCTFCarryingFlag(bs) != 0 {
        //if the bot is just a few secs away from the base
        if trap_AAS_AreaTravelTimeToGoalArea(
            (*bs).areanum,
            (*bs).origin.as_mut_ptr(),
            (*bs).teamgoal.areanum,
            TFL_DEFAULT,
        ) < 300
        {
            //make the range really small
            range = 50.0;
        }
    }
    //
    let ret = trap_BotChooseNBGItem(
        (*bs).gs,
        (*bs).origin.as_mut_ptr(),
        (*bs).inventory.as_mut_ptr(),
        tfl,
        ltg as *mut c_void,
        range,
    );
    /*
    if (ret)
    {
        char buf[128];
        //get the goal at the top of the stack
        trap_BotGetTopGoal(bs->gs, &goal);
        trap_BotGoalName(goal.number, buf, sizeof(buf));
        BotAI_Print(PRT_MESSAGE, "%1.1f: new nearby goal %s\n", FloatTime(), buf);
    }
    */
    ret
}

/*
==================
BotReachedGoal
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotReachedGoal(bs: *mut bot_state_t, goal: *mut bot_goal_t) -> c_int {
    if (*goal).flags & GFL_ITEM != 0 {
        //if touching the goal
        if trap_BotTouchingGoal((*bs).origin.as_mut_ptr(), goal as *mut c_void) != 0 {
            if (*goal).flags & GFL_DROPPED == 0 {
                trap_BotSetAvoidGoalTime((*bs).gs, (*goal).number, -1.0);
            }
            return qtrue as c_int;
        }
        //if the goal isn't there
        if trap_BotItemGoalInVisButNotVisible(
            (*bs).entitynum,
            (*bs).eye.as_mut_ptr(),
            (*bs).viewangles.as_mut_ptr(),
            goal as *mut c_void,
        ) != 0
        {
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
        if (*bs).areanum == (*goal).areanum {
            if (*bs).origin[0] > (*goal).origin[0] + (*goal).mins[0]
                && (*bs).origin[0] < (*goal).origin[0] + (*goal).maxs[0]
            {
                if (*bs).origin[1] > (*goal).origin[1] + (*goal).mins[1]
                    && (*bs).origin[1] < (*goal).origin[1] + (*goal).maxs[1]
                {
                    if trap_AAS_Swimming((*bs).origin.as_mut_ptr()) == 0 {
                        return qtrue as c_int;
                    }
                }
            }
        }
    } else if (*goal).flags & GFL_AIR != 0 {
        //if touching the goal
        if trap_BotTouchingGoal((*bs).origin.as_mut_ptr(), goal as *mut c_void) != 0 {
            return qtrue as c_int;
        }
        //if the bot got air
        if (*bs).lastair_time > FloatTime() - 1.0 {
            return qtrue as c_int;
        }
    } else {
        //if touching the goal
        if trap_BotTouchingGoal((*bs).origin.as_mut_ptr(), goal as *mut c_void) != 0 {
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
#[no_mangle]
pub unsafe extern "C" fn BotGetItemLongTermGoal(bs: *mut bot_state_t, tfl: c_int, goal: *mut bot_goal_t) -> c_int {
    //if the bot has no goal
    if trap_BotGetTopGoal((*bs).gs, goal as *mut c_void) == 0 {
        //BotAI_Print(PRT_MESSAGE, "no ltg on stack\n");
        (*bs).ltg_time = 0.0;
    }
    //if the bot touches the current goal
    else if BotReachedGoal(bs, goal) != 0 {
        BotChooseWeapon(bs);
        (*bs).ltg_time = 0.0;
    }
    //if it is time to find a new long term goal
    if (*bs).ltg_time < FloatTime() {
        //pop the current goal from the stack
        trap_BotPopGoal((*bs).gs);
        //BotAI_Print(PRT_MESSAGE, "%s: choosing new ltg\n", ClientName(bs->client, netname, sizeof(netname)));
        //choose a new goal
        //BotAI_Print(PRT_MESSAGE, "%6.1f client %d: BotChooseLTGItem\n", FloatTime(), bs->client);
        if trap_BotChooseLTGItem((*bs).gs, (*bs).origin.as_mut_ptr(), (*bs).inventory.as_mut_ptr(), tfl) != 0 {
            /*
            char buf[128];
            //get the goal at the top of the stack
            trap_BotGetTopGoal(bs->gs, goal);
            trap_BotGoalName(goal->number, buf, sizeof(buf));
            BotAI_Print(PRT_MESSAGE, "%1.1f: new long term goal %s\n", FloatTime(), buf);
            */
            (*bs).ltg_time = FloatTime() + 20.0;
        } else {
            //the bot gets sorta stuck with all the avoid timings, shouldn't happen though
            //
            //trap_BotDumpAvoidGoals(bs->gs);
            //reset the avoid goals and the avoid reach
            trap_BotResetAvoidGoals((*bs).gs);
            trap_BotResetAvoidReach((*bs).ms);
        }
        //get the goal at the top of the stack
        return trap_BotGetTopGoal((*bs).gs, goal as *mut c_void);
    }
    qtrue as c_int
}

/// The team goal for a team mate seen at entinfo (if the entity
/// information is valid, entity in PVS): the update the C repeats for
/// help, accompany (teamgoal) and lead (lead_teamgoal).
#[inline(always)]
unsafe fn update_team_goal(teamgoal: *mut bot_goal_t, teammate: c_int, entinfo: *mut aas_entityinfo_t) {
    if (*entinfo).valid != 0 {
        let areanum = BotPointAreaNum((*entinfo).origin.as_mut_ptr());
        if areanum != 0 && trap_AAS_AreaReachability(areanum) != 0 {
            //update team goal
            (*teamgoal).entitynum = teammate;
            (*teamgoal).areanum = areanum;
            VectorCopy((*entinfo).origin.as_ptr(), (*teamgoal).origin.as_mut_ptr());
            VectorSet((*teamgoal).mins.as_mut_ptr(), -8.0, -8.0, -8.0);
            VectorSet((*teamgoal).maxs.as_mut_ptr(), 8.0, 8.0, 8.0);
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
#[no_mangle]
pub unsafe extern "C" fn BotGetLongTermGoal(bs: *mut bot_state_t, tfl: c_int, retreat: c_int, goal: *mut bot_goal_t) -> c_int {
    let mut target: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut dir2: vec3_t = [0.0; 3];
    let mut netname = [0 as c_char; MAX_NETNAME as usize];
    let mut buf = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let croucher: f32;
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let mut botinfo: aas_entityinfo_t = core::mem::zeroed();
    let mut wp: *mut bot_waypoint_t;

    if (*bs).ltgtype == LTG_TEAMHELP && retreat == 0 {
        //check for bot typing status message
        if (*bs).teammessage_time != 0.0 && (*bs).teammessage_time < FloatTime() {
            BotAI_BotInitialChat(
                bs,
                s!("help_start"),
                EasyClientName((*bs).teammate, netname.as_mut_ptr(), size_of_val(&netname) as c_int),
                null_mut::<c_char>(),
            );
            trap_BotEnterChat((*bs).cs, (*bs).decisionmaker, CHAT_TELL);
            BotVoiceChatOnly(bs, (*bs).decisionmaker, VOICECHAT_YES);
            trap_EA_Action((*bs).client, ACTION_AFFIRMATIVE);
            (*bs).teammessage_time = 0.0;
        }
        //if trying to help the team mate for more than a minute
        if (*bs).teamgoal_time < FloatTime() {
            (*bs).ltgtype = 0;
        }
        //if the team mate IS visible for quite some time
        if (*bs).teammatevisible_time < FloatTime() - 10.0 {
            (*bs).ltgtype = 0;
        }
        //get entity information of the companion
        BotEntityInfo((*bs).teammate, &mut entinfo);
        //if the team mate is visible
        if BotEntityVisible(
            (*bs).entitynum,
            (*bs).eye.as_mut_ptr(),
            (*bs).viewangles.as_mut_ptr(),
            360.0,
            (*bs).teammate,
        ) != 0.0
        {
            //if close just stand still there
            VectorSubtract(entinfo.origin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
            if VectorLengthSquared(dir.as_ptr()) < Square(100) {
                trap_BotResetAvoidReach((*bs).ms);
                return qfalse as c_int;
            }
        } else {
            //last time the bot was NOT visible
            (*bs).teammatevisible_time = FloatTime();
        }
        //if the entity information is valid (entity in PVS)
        update_team_goal(addr_of_mut!((*bs).teamgoal), (*bs).teammate, &mut entinfo);
        *goal = (*bs).teamgoal;
        return qtrue as c_int;
    }
    //if the bot accompanies someone
    if (*bs).ltgtype == LTG_TEAMACCOMPANY && retreat == 0 {
        //check for bot typing status message
        if (*bs).teammessage_time != 0.0 && (*bs).teammessage_time < FloatTime() {
            BotAI_BotInitialChat(
                bs,
                s!("accompany_start"),
                EasyClientName((*bs).teammate, netname.as_mut_ptr(), size_of_val(&netname) as c_int),
                null_mut::<c_char>(),
            );
            trap_BotEnterChat((*bs).cs, (*bs).decisionmaker, CHAT_TELL);
            BotVoiceChatOnly(bs, (*bs).decisionmaker, VOICECHAT_YES);
            trap_EA_Action((*bs).client, ACTION_AFFIRMATIVE);
            (*bs).teammessage_time = 0.0;
        }
        //if accompanying the companion for 3 minutes
        if (*bs).teamgoal_time < FloatTime() {
            BotAI_BotInitialChat(
                bs,
                s!("accompany_stop"),
                EasyClientName((*bs).teammate, netname.as_mut_ptr(), size_of_val(&netname) as c_int),
                null_mut::<c_char>(),
            );
            trap_BotEnterChat((*bs).cs, (*bs).teammate, CHAT_TELL);
            (*bs).ltgtype = 0;
        }
        //get entity information of the companion
        BotEntityInfo((*bs).teammate, &mut entinfo);
        //if the companion is visible
        if BotEntityVisible(
            (*bs).entitynum,
            (*bs).eye.as_mut_ptr(),
            (*bs).viewangles.as_mut_ptr(),
            360.0,
            (*bs).teammate,
        ) != 0.0
        {
            //update visible time
            (*bs).teammatevisible_time = FloatTime();
            VectorSubtract(entinfo.origin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
            if VectorLengthSquared(dir.as_ptr()) < (*bs).formation_dist * (*bs).formation_dist {
                //
                // if the client being followed bumps into this bot then
                // the bot should back up
                BotEntityInfo((*bs).entitynum, &mut botinfo);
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
                                AngleVectors(entinfo.angles.as_ptr(), dir.as_mut_ptr(), null_mut(), null_mut());
                                dir[2] = 0.0;
                                VectorNormalize(dir.as_mut_ptr());
                                //VectorSubtract(entinfo.origin, entinfo.lastvisorigin, dir);
                                VectorSubtract((*bs).origin.as_ptr(), entinfo.origin.as_ptr(), dir2.as_mut_ptr());
                                VectorNormalize(dir2.as_mut_ptr());
                                if DotProduct(dir.as_ptr(), dir2.as_ptr()) as f64 > 0.7 {
                                    // back up
                                    BotSetupForMovement(bs);
                                    trap_BotMoveInDirection((*bs).ms, dir2.as_mut_ptr(), 400.0, MOVE_WALK);
                                }
                            }
                        }
                    }
                }
                //check if the bot wants to crouch
                //don't crouch if crouched less than 5 seconds ago
                if (*bs).attackcrouch_time < FloatTime() - 5.0 {
                    croucher = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CROUCHER, 0.0, 1.0);
                    if random() < (*bs).thinktime * croucher {
                        (*bs).attackcrouch_time = FloatTime() + 5.0 + croucher * 15.0;
                    }
                }
                //don't crouch when swimming
                if trap_AAS_Swimming((*bs).origin.as_mut_ptr()) != 0 {
                    (*bs).attackcrouch_time = FloatTime() - 1.0;
                }
                //if not arrived yet or arived some time ago
                if (*bs).arrive_time < FloatTime() - 2.0 {
                    //if not arrived yet
                    if (*bs).arrive_time == 0.0 {
                        trap_EA_Gesture((*bs).client);
                        BotAI_BotInitialChat(
                            bs,
                            s!("accompany_arrive"),
                            EasyClientName((*bs).teammate, netname.as_mut_ptr(), size_of_val(&netname) as c_int),
                            null_mut::<c_char>(),
                        );
                        trap_BotEnterChat((*bs).cs, (*bs).teammate, CHAT_TELL);
                        (*bs).arrive_time = FloatTime();
                    }
                    //if the bot wants to crouch
                    else if (*bs).attackcrouch_time > FloatTime() {
                        trap_EA_Crouch((*bs).client);
                    }
                    //else do some model taunts
                    else if (random() as f64) < (*bs).thinktime as f64 * 0.05 {
                        //do a gesture :)
                        trap_EA_Gesture((*bs).client);
                    }
                }
                //if just arrived look at the companion
                if (*bs).arrive_time > FloatTime() - 2.0 {
                    VectorSubtract(entinfo.origin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
                    vectoangles(dir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
                    (*bs).ideal_viewangles[2] *= 0.5;
                }
                //else look strategically around for enemies
                else if (random() as f64) < (*bs).thinktime as f64 * 0.8 {
                    BotRoamGoal(bs, target.as_mut_ptr());
                    VectorSubtract(target.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
                    vectoangles(dir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
                    (*bs).ideal_viewangles[2] *= 0.5;
                }
                //check if the bot wants to go for air
                if BotGoForAir(bs, (*bs).tfl, addr_of_mut!((*bs).teamgoal), 400.0) != 0 {
                    trap_BotResetLastAvoidReach((*bs).ms);
                    //get the goal at the top of the stack
                    //trap_BotGetTopGoal(bs->gs, &tmpgoal);
                    //trap_BotGoalName(tmpgoal.number, buf, 144);
                    //BotAI_Print(PRT_MESSAGE, "new nearby goal %s\n", buf);
                    //time the bot gets to pick up the nearby goal item
                    (*bs).nbg_time = FloatTime() + 8.0;
                    AIEnter_Seek_NBG(bs, s!("BotLongTermGoal: go for air"));
                    return qfalse as c_int;
                }
                //
                trap_BotResetAvoidReach((*bs).ms);
                return qfalse as c_int;
            }
        }
        //if the entity information is valid (entity in PVS)
        update_team_goal(addr_of_mut!((*bs).teamgoal), (*bs).teammate, &mut entinfo);
        //the goal the bot should go for
        *goal = (*bs).teamgoal;
        //if the companion is NOT visible for too long
        if (*bs).teammatevisible_time < FloatTime() - 60.0 {
            BotAI_BotInitialChat(
                bs,
                s!("accompany_cannotfind"),
                EasyClientName((*bs).teammate, netname.as_mut_ptr(), size_of_val(&netname) as c_int),
                null_mut::<c_char>(),
            );
            trap_BotEnterChat((*bs).cs, (*bs).teammate, CHAT_TELL);
            (*bs).ltgtype = 0;
            // just to make sure the bot won't spam this message
            (*bs).teammatevisible_time = FloatTime();
        }
        return qtrue as c_int;
    }
    //
    if (*bs).ltgtype == LTG_DEFENDKEYAREA {
        if trap_AAS_AreaTravelTimeToGoalArea(
            (*bs).areanum,
            (*bs).origin.as_mut_ptr(),
            (*bs).teamgoal.areanum,
            TFL_DEFAULT,
        ) as f32
            > (*bs).defendaway_range
        {
            (*bs).defendaway_time = 0.0;
        }
    }
    //if defending a key area
    if (*bs).ltgtype == LTG_DEFENDKEYAREA && retreat == 0 && (*bs).defendaway_time < FloatTime() {
        //check for bot typing status message
        if (*bs).teammessage_time != 0.0 && (*bs).teammessage_time < FloatTime() {
            trap_BotGoalName((*bs).teamgoal.number, buf.as_mut_ptr(), size_of_val(&buf) as c_int);
            BotAI_BotInitialChat(bs, s!("defend_start"), buf.as_ptr(), null_mut::<c_char>());
            trap_BotEnterChat((*bs).cs, 0, CHAT_TEAM);
            BotVoiceChatOnly(bs, -1, VOICECHAT_ONDEFENSE);
            (*bs).teammessage_time = 0.0;
        }
        //set the bot goal
        *goal = (*bs).teamgoal;
        //stop after 2 minutes
        if (*bs).teamgoal_time < FloatTime() {
            trap_BotGoalName((*bs).teamgoal.number, buf.as_mut_ptr(), size_of_val(&buf) as c_int);
            BotAI_BotInitialChat(bs, s!("defend_stop"), buf.as_ptr(), null_mut::<c_char>());
            trap_BotEnterChat((*bs).cs, 0, CHAT_TEAM);
            (*bs).ltgtype = 0;
        }
        //if very close... go away for some time
        VectorSubtract((*goal).origin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
        if VectorLengthSquared(dir.as_ptr()) < Square(70) {
            trap_BotResetAvoidReach((*bs).ms);
            (*bs).defendaway_time = FloatTime() + 3.0 + 3.0 * random();
            if BotHasPersistantPowerupAndWeapon(bs) != 0 {
                (*bs).defendaway_range = 100.0;
            } else {
                (*bs).defendaway_range = 350.0;
            }
        }
        return qtrue as c_int;
    }
    //going to kill someone
    if (*bs).ltgtype == LTG_KILL && retreat == 0 {
        //check for bot typing status message
        if (*bs).teammessage_time != 0.0 && (*bs).teammessage_time < FloatTime() {
            EasyClientName((*bs).teamgoal.entitynum, buf.as_mut_ptr(), size_of_val(&buf) as c_int);
            BotAI_BotInitialChat(bs, s!("kill_start"), buf.as_ptr(), null_mut::<c_char>());
            trap_BotEnterChat((*bs).cs, (*bs).decisionmaker, CHAT_TELL);
            (*bs).teammessage_time = 0.0;
        }
        //
        if (*bs).lastkilledplayer == (*bs).teamgoal.entitynum {
            EasyClientName((*bs).teamgoal.entitynum, buf.as_mut_ptr(), size_of_val(&buf) as c_int);
            BotAI_BotInitialChat(bs, s!("kill_done"), buf.as_ptr(), null_mut::<c_char>());
            trap_BotEnterChat((*bs).cs, (*bs).decisionmaker, CHAT_TELL);
            (*bs).lastkilledplayer = -1;
            (*bs).ltgtype = 0;
        }
        //
        if (*bs).teamgoal_time < FloatTime() {
            (*bs).ltgtype = 0;
        }
        //just roam around
        return BotGetItemLongTermGoal(bs, tfl, goal);
    }
    //get an item
    if (*bs).ltgtype == LTG_GETITEM && retreat == 0 {
        //check for bot typing status message
        if (*bs).teammessage_time != 0.0 && (*bs).teammessage_time < FloatTime() {
            trap_BotGoalName((*bs).teamgoal.number, buf.as_mut_ptr(), size_of_val(&buf) as c_int);
            BotAI_BotInitialChat(bs, s!("getitem_start"), buf.as_ptr(), null_mut::<c_char>());
            trap_BotEnterChat((*bs).cs, (*bs).decisionmaker, CHAT_TELL);
            BotVoiceChatOnly(bs, (*bs).decisionmaker, VOICECHAT_YES);
            trap_EA_Action((*bs).client, ACTION_AFFIRMATIVE);
            (*bs).teammessage_time = 0.0;
        }
        //set the bot goal
        *goal = (*bs).teamgoal;
        //stop after some time
        if (*bs).teamgoal_time < FloatTime() {
            (*bs).ltgtype = 0;
        }
        //
        if trap_BotItemGoalInVisButNotVisible(
            (*bs).entitynum,
            (*bs).eye.as_mut_ptr(),
            (*bs).viewangles.as_mut_ptr(),
            goal as *mut c_void,
        ) != 0
        {
            trap_BotGoalName((*bs).teamgoal.number, buf.as_mut_ptr(), size_of_val(&buf) as c_int);
            BotAI_BotInitialChat(bs, s!("getitem_notthere"), buf.as_ptr(), null_mut::<c_char>());
            trap_BotEnterChat((*bs).cs, (*bs).decisionmaker, CHAT_TELL);
            (*bs).ltgtype = 0;
        } else if BotReachedGoal(bs, goal) != 0 {
            trap_BotGoalName((*bs).teamgoal.number, buf.as_mut_ptr(), size_of_val(&buf) as c_int);
            BotAI_BotInitialChat(bs, s!("getitem_gotit"), buf.as_ptr(), null_mut::<c_char>());
            trap_BotEnterChat((*bs).cs, (*bs).decisionmaker, CHAT_TELL);
            (*bs).ltgtype = 0;
        }
        return qtrue as c_int;
    }
    //if camping somewhere
    if ((*bs).ltgtype == LTG_CAMP || (*bs).ltgtype == LTG_CAMPORDER) && retreat == 0 {
        //check for bot typing status message
        if (*bs).teammessage_time != 0.0 && (*bs).teammessage_time < FloatTime() {
            if (*bs).ltgtype == LTG_CAMPORDER {
                BotAI_BotInitialChat(
                    bs,
                    s!("camp_start"),
                    EasyClientName((*bs).teammate, netname.as_mut_ptr(), size_of_val(&netname) as c_int),
                    null_mut::<c_char>(),
                );
                trap_BotEnterChat((*bs).cs, (*bs).decisionmaker, CHAT_TELL);
                BotVoiceChatOnly(bs, (*bs).decisionmaker, VOICECHAT_YES);
                trap_EA_Action((*bs).client, ACTION_AFFIRMATIVE);
            }
            (*bs).teammessage_time = 0.0;
        }
        //set the bot goal
        *goal = (*bs).teamgoal;
        //
        if (*bs).teamgoal_time < FloatTime() {
            if (*bs).ltgtype == LTG_CAMPORDER {
                BotAI_BotInitialChat(bs, s!("camp_stop"), null_mut::<c_char>());
                trap_BotEnterChat((*bs).cs, (*bs).decisionmaker, CHAT_TELL);
            }
            (*bs).ltgtype = 0;
        }
        //if really near the camp spot
        VectorSubtract((*goal).origin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
        if VectorLengthSquared(dir.as_ptr()) < Square(60) {
            //if not arrived yet
            if (*bs).arrive_time == 0.0 {
                if (*bs).ltgtype == LTG_CAMPORDER {
                    BotAI_BotInitialChat(
                        bs,
                        s!("camp_arrive"),
                        EasyClientName((*bs).teammate, netname.as_mut_ptr(), size_of_val(&netname) as c_int),
                        null_mut::<c_char>(),
                    );
                    trap_BotEnterChat((*bs).cs, (*bs).decisionmaker, CHAT_TELL);
                    BotVoiceChatOnly(bs, (*bs).decisionmaker, VOICECHAT_INPOSITION);
                }
                (*bs).arrive_time = FloatTime();
            }
            //look strategically around for enemies
            if (random() as f64) < (*bs).thinktime as f64 * 0.8 {
                BotRoamGoal(bs, target.as_mut_ptr());
                VectorSubtract(target.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
                vectoangles(dir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
                (*bs).ideal_viewangles[2] *= 0.5;
            }
            //check if the bot wants to crouch
            //don't crouch if crouched less than 5 seconds ago
            if (*bs).attackcrouch_time < FloatTime() - 5.0 {
                croucher = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CROUCHER, 0.0, 1.0);
                if random() < (*bs).thinktime * croucher {
                    (*bs).attackcrouch_time = FloatTime() + 5.0 + croucher * 15.0;
                }
            }
            //if the bot wants to crouch
            if (*bs).attackcrouch_time > FloatTime() {
                trap_EA_Crouch((*bs).client);
            }
            //don't crouch when swimming
            if trap_AAS_Swimming((*bs).origin.as_mut_ptr()) != 0 {
                (*bs).attackcrouch_time = FloatTime() - 1.0;
            }
            //make sure the bot is not gonna drown
            if trap_PointContents((*bs).eye.as_ptr(), (*bs).entitynum) & (CONTENTS_WATER | CONTENTS_SLIME | CONTENTS_LAVA) != 0 {
                if (*bs).ltgtype == LTG_CAMPORDER {
                    BotAI_BotInitialChat(bs, s!("camp_stop"), null_mut::<c_char>());
                    trap_BotEnterChat((*bs).cs, (*bs).decisionmaker, CHAT_TELL);
                    //
                    if (*bs).lastgoal_ltgtype == LTG_CAMPORDER {
                        (*bs).lastgoal_ltgtype = 0;
                    }
                }
                (*bs).ltgtype = 0;
            }
            //
            if (*bs).camp_range > 0.0 {
                //FIXME: move around a bit
            }
            //
            trap_BotResetAvoidReach((*bs).ms);
            return qfalse as c_int;
        }
        return qtrue as c_int;
    }
    //patrolling along several waypoints
    if (*bs).ltgtype == LTG_PATROL && retreat == 0 {
        //check for bot typing status message
        if (*bs).teammessage_time != 0.0 && (*bs).teammessage_time < FloatTime() {
            strcpy(buf.as_mut_ptr(), c!(""));
            wp = (*bs).patrolpoints;
            while !wp.is_null() {
                // strcat in the C, unbounded (see the module comment)
                Q_strcat(buf.as_mut_ptr(), size_of_val(&buf) as c_int, (*wp).name.as_ptr());
                if !(*wp).next.is_null() {
                    Q_strcat(buf.as_mut_ptr(), size_of_val(&buf) as c_int, c!(" to "));
                }
                wp = (*wp).next;
            }
            BotAI_BotInitialChat(bs, s!("patrol_start"), buf.as_ptr(), null_mut::<c_char>());
            trap_BotEnterChat((*bs).cs, (*bs).decisionmaker, CHAT_TELL);
            BotVoiceChatOnly(bs, (*bs).decisionmaker, VOICECHAT_YES);
            trap_EA_Action((*bs).client, ACTION_AFFIRMATIVE);
            (*bs).teammessage_time = 0.0;
        }
        //
        if (*bs).curpatrolpoint.is_null() {
            (*bs).ltgtype = 0;
            return qfalse as c_int;
        }
        //if the bot touches the current goal
        if trap_BotTouchingGoal((*bs).origin.as_mut_ptr(), addr_of_mut!((*(*bs).curpatrolpoint).goal) as *mut c_void) != 0 {
            if (*bs).patrolflags & PATROL_BACK != 0 {
                if !(*(*bs).curpatrolpoint).prev.is_null() {
                    (*bs).curpatrolpoint = (*(*bs).curpatrolpoint).prev;
                } else {
                    (*bs).curpatrolpoint = (*(*bs).curpatrolpoint).next;
                    (*bs).patrolflags &= !PATROL_BACK;
                }
            } else {
                if !(*(*bs).curpatrolpoint).next.is_null() {
                    (*bs).curpatrolpoint = (*(*bs).curpatrolpoint).next;
                } else {
                    (*bs).curpatrolpoint = (*(*bs).curpatrolpoint).prev;
                    (*bs).patrolflags |= PATROL_BACK;
                }
            }
        }
        //stop after 5 minutes
        if (*bs).teamgoal_time < FloatTime() {
            BotAI_BotInitialChat(bs, s!("patrol_stop"), null_mut::<c_char>());
            trap_BotEnterChat((*bs).cs, (*bs).decisionmaker, CHAT_TELL);
            (*bs).ltgtype = 0;
        }
        if (*bs).curpatrolpoint.is_null() {
            (*bs).ltgtype = 0;
            return qfalse as c_int;
        }
        *goal = (*(*bs).curpatrolpoint).goal;
        return qtrue as c_int;
    }
    // #ifdef CTF (ai_main.h defines it)
    if gametype == GT_CTF {
        //if going for enemy flag
        if (*bs).ltgtype == LTG_GETFLAG {
            //check for bot typing status message
            if (*bs).teammessage_time != 0.0 && (*bs).teammessage_time < FloatTime() {
                BotAI_BotInitialChat(bs, s!("captureflag_start"), null_mut::<c_char>());
                trap_BotEnterChat((*bs).cs, 0, CHAT_TEAM);
                BotVoiceChatOnly(bs, -1, VOICECHAT_ONGETFLAG);
                (*bs).teammessage_time = 0.0;
            }
            //
            match BotTeam(bs) {
                TEAM_RED => *goal = ctf_blueflag,
                TEAM_BLUE => *goal = ctf_redflag,
                _ => {
                    (*bs).ltgtype = 0;
                    return qfalse as c_int;
                }
            }
            //if touching the flag
            if trap_BotTouchingGoal((*bs).origin.as_mut_ptr(), goal as *mut c_void) != 0 {
                // make sure the bot knows the flag isn't there anymore
                match BotTeam(bs) {
                    TEAM_RED => (*bs).blueflagstatus = 1,
                    TEAM_BLUE => (*bs).redflagstatus = 1,
                    _ => {}
                }
                (*bs).ltgtype = 0;
            }
            //stop after 3 minutes
            if (*bs).teamgoal_time < FloatTime() {
                (*bs).ltgtype = 0;
            }
            BotAlternateRoute(bs, goal);
            return qtrue as c_int;
        }
        //if rushing to the base
        if (*bs).ltgtype == LTG_RUSHBASE && (*bs).rushbaseaway_time < FloatTime() {
            match BotTeam(bs) {
                TEAM_RED => *goal = ctf_redflag,
                TEAM_BLUE => *goal = ctf_blueflag,
                _ => {
                    (*bs).ltgtype = 0;
                    return qfalse as c_int;
                }
            }
            //if not carrying the flag anymore
            if BotCTFCarryingFlag(bs) == 0 {
                (*bs).ltgtype = 0;
            }
            //quit rushing after 2 minutes
            if (*bs).teamgoal_time < FloatTime() {
                (*bs).ltgtype = 0;
            }
            //if touching the base flag the bot should loose the enemy flag
            if trap_BotTouchingGoal((*bs).origin.as_mut_ptr(), goal as *mut c_void) != 0 {
                //if the bot is still carrying the enemy flag then the
                //base flag is gone, now just walk near the base a bit
                if BotCTFCarryingFlag(bs) != 0 {
                    trap_BotResetAvoidReach((*bs).ms);
                    (*bs).rushbaseaway_time = FloatTime() + 5.0 + 10.0 * random();
                    //FIXME: add chat to tell the others to get back the flag
                } else {
                    (*bs).ltgtype = 0;
                }
            }
            BotAlternateRoute(bs, goal);
            return qtrue as c_int;
        }
        //returning flag
        if (*bs).ltgtype == LTG_RETURNFLAG {
            //check for bot typing status message
            if (*bs).teammessage_time != 0.0 && (*bs).teammessage_time < FloatTime() {
                BotAI_BotInitialChat(bs, s!("returnflag_start"), null_mut::<c_char>());
                trap_BotEnterChat((*bs).cs, 0, CHAT_TEAM);
                BotVoiceChatOnly(bs, -1, VOICECHAT_ONRETURNFLAG);
                (*bs).teammessage_time = 0.0;
            }
            //
            match BotTeam(bs) {
                TEAM_RED => *goal = ctf_blueflag,
                TEAM_BLUE => *goal = ctf_redflag,
                _ => {
                    (*bs).ltgtype = 0;
                    return qfalse as c_int;
                }
            }
            //if touching the flag
            if trap_BotTouchingGoal((*bs).origin.as_mut_ptr(), goal as *mut c_void) != 0 {
                (*bs).ltgtype = 0;
            }
            //stop after 3 minutes
            if (*bs).teamgoal_time < FloatTime() {
                (*bs).ltgtype = 0;
            }
            BotAlternateRoute(bs, goal);
            return qtrue as c_int;
        }
    } else {
        #[cfg(missionpack)]
        {
            if gametype == GT_1FCTF {
                if (*bs).ltgtype == LTG_GETFLAG {
                    //check for bot typing status message
                    if (*bs).teammessage_time != 0.0 && (*bs).teammessage_time < FloatTime() {
                        BotAI_BotInitialChat(bs, s!("captureflag_start"), null_mut::<c_char>());
                        trap_BotEnterChat((*bs).cs, 0, CHAT_TEAM);
                        BotVoiceChatOnly(bs, -1, VOICECHAT_ONGETFLAG);
                        (*bs).teammessage_time = 0.0;
                    }
                    *goal = ctf_neutralflag;
                    //if touching the flag
                    if trap_BotTouchingGoal((*bs).origin.as_mut_ptr(), goal as *mut c_void) != 0 {
                        (*bs).ltgtype = 0;
                    }
                    //stop after 3 minutes
                    if (*bs).teamgoal_time < FloatTime() {
                        (*bs).ltgtype = 0;
                    }
                    return qtrue as c_int;
                }
                //if rushing to the base
                if (*bs).ltgtype == LTG_RUSHBASE {
                    match BotTeam(bs) {
                        TEAM_RED => *goal = ctf_blueflag,
                        TEAM_BLUE => *goal = ctf_redflag,
                        _ => {
                            (*bs).ltgtype = 0;
                            return qfalse as c_int;
                        }
                    }
                    //if not carrying the flag anymore
                    if Bot1FCTFCarryingFlag(bs) == 0 {
                        (*bs).ltgtype = 0;
                    }
                    //quit rushing after 2 minutes
                    if (*bs).teamgoal_time < FloatTime() {
                        (*bs).ltgtype = 0;
                    }
                    //if touching the base flag the bot should loose the enemy flag
                    if trap_BotTouchingGoal((*bs).origin.as_mut_ptr(), goal as *mut c_void) != 0 {
                        (*bs).ltgtype = 0;
                    }
                    BotAlternateRoute(bs, goal);
                    return qtrue as c_int;
                }
                //attack the enemy base
                if (*bs).ltgtype == LTG_ATTACKENEMYBASE && (*bs).attackaway_time < FloatTime() {
                    //check for bot typing status message
                    if (*bs).teammessage_time != 0.0 && (*bs).teammessage_time < FloatTime() {
                        BotAI_BotInitialChat(bs, s!("attackenemybase_start"), null_mut::<c_char>());
                        trap_BotEnterChat((*bs).cs, 0, CHAT_TEAM);
                        BotVoiceChatOnly(bs, -1, VOICECHAT_ONOFFENSE);
                        (*bs).teammessage_time = 0.0;
                    }
                    match BotTeam(bs) {
                        TEAM_RED => *goal = ctf_blueflag,
                        TEAM_BLUE => *goal = ctf_redflag,
                        _ => {
                            (*bs).ltgtype = 0;
                            return qfalse as c_int;
                        }
                    }
                    //quit rushing after 2 minutes
                    if (*bs).teamgoal_time < FloatTime() {
                        (*bs).ltgtype = 0;
                    }
                    //if touching the base flag the bot should loose the enemy flag
                    if trap_BotTouchingGoal((*bs).origin.as_mut_ptr(), goal as *mut c_void) != 0 {
                        (*bs).attackaway_time = FloatTime() + 2.0 + 5.0 * random();
                    }
                    return qtrue as c_int;
                }
                //returning flag
                if (*bs).ltgtype == LTG_RETURNFLAG {
                    //check for bot typing status message
                    if (*bs).teammessage_time != 0.0 && (*bs).teammessage_time < FloatTime() {
                        BotAI_BotInitialChat(bs, s!("returnflag_start"), null_mut::<c_char>());
                        trap_BotEnterChat((*bs).cs, 0, CHAT_TEAM);
                        BotVoiceChatOnly(bs, -1, VOICECHAT_ONRETURNFLAG);
                        (*bs).teammessage_time = 0.0;
                    }
                    //
                    if (*bs).teamgoal_time < FloatTime() {
                        (*bs).ltgtype = 0;
                    }
                    //just roam around
                    return BotGetItemLongTermGoal(bs, tfl, goal);
                }
            } else if gametype == GT_OBELISK {
                if (*bs).ltgtype == LTG_ATTACKENEMYBASE && (*bs).attackaway_time < FloatTime() {
                    //check for bot typing status message
                    if (*bs).teammessage_time != 0.0 && (*bs).teammessage_time < FloatTime() {
                        BotAI_BotInitialChat(bs, s!("attackenemybase_start"), null_mut::<c_char>());
                        trap_BotEnterChat((*bs).cs, 0, CHAT_TEAM);
                        BotVoiceChatOnly(bs, -1, VOICECHAT_ONOFFENSE);
                        (*bs).teammessage_time = 0.0;
                    }
                    match BotTeam(bs) {
                        TEAM_RED => *goal = blueobelisk,
                        TEAM_BLUE => *goal = redobelisk,
                        _ => {
                            (*bs).ltgtype = 0;
                            return qfalse as c_int;
                        }
                    }
                    //if the bot no longer wants to attack the obelisk
                    if BotFeelingBad(bs) > 50.0 {
                        return BotGetItemLongTermGoal(bs, tfl, goal);
                    }
                    //if touching the obelisk
                    if trap_BotTouchingGoal((*bs).origin.as_mut_ptr(), goal as *mut c_void) != 0 {
                        (*bs).attackaway_time = FloatTime() + 3.0 + 5.0 * random();
                    }
                    // or very close to the obelisk
                    VectorSubtract((*bs).origin.as_ptr(), (*goal).origin.as_ptr(), dir.as_mut_ptr());
                    if VectorLengthSquared(dir.as_ptr()) < Square(60) {
                        (*bs).attackaway_time = FloatTime() + 3.0 + 5.0 * random();
                    }
                    //quit rushing after 2 minutes
                    if (*bs).teamgoal_time < FloatTime() {
                        (*bs).ltgtype = 0;
                    }
                    BotAlternateRoute(bs, goal);
                    //just move towards the obelisk
                    return qtrue as c_int;
                }
            } else if gametype == GT_HARVESTER {
                //if rushing to the base
                if (*bs).ltgtype == LTG_RUSHBASE {
                    match BotTeam(bs) {
                        TEAM_RED => *goal = blueobelisk,
                        TEAM_BLUE => *goal = redobelisk,
                        _ => {
                            BotGoHarvest(bs);
                            return qfalse as c_int;
                        }
                    }
                    //if not carrying any cubes
                    if BotHarvesterCarryingCubes(bs) == 0 {
                        BotGoHarvest(bs);
                        return qfalse as c_int;
                    }
                    //quit rushing after 2 minutes
                    if (*bs).teamgoal_time < FloatTime() {
                        BotGoHarvest(bs);
                        return qfalse as c_int;
                    }
                    //if touching the base flag the bot should loose the enemy flag
                    if trap_BotTouchingGoal((*bs).origin.as_mut_ptr(), goal as *mut c_void) != 0 {
                        BotGoHarvest(bs);
                        return qfalse as c_int;
                    }
                    BotAlternateRoute(bs, goal);
                    return qtrue as c_int;
                }
                //attack the enemy base
                if (*bs).ltgtype == LTG_ATTACKENEMYBASE && (*bs).attackaway_time < FloatTime() {
                    //check for bot typing status message
                    if (*bs).teammessage_time != 0.0 && (*bs).teammessage_time < FloatTime() {
                        BotAI_BotInitialChat(bs, s!("attackenemybase_start"), null_mut::<c_char>());
                        trap_BotEnterChat((*bs).cs, 0, CHAT_TEAM);
                        BotVoiceChatOnly(bs, -1, VOICECHAT_ONOFFENSE);
                        (*bs).teammessage_time = 0.0;
                    }
                    match BotTeam(bs) {
                        TEAM_RED => *goal = blueobelisk,
                        TEAM_BLUE => *goal = redobelisk,
                        _ => {
                            (*bs).ltgtype = 0;
                            return qfalse as c_int;
                        }
                    }
                    //quit rushing after 2 minutes
                    if (*bs).teamgoal_time < FloatTime() {
                        (*bs).ltgtype = 0;
                    }
                    //if touching the base flag the bot should loose the enemy flag
                    if trap_BotTouchingGoal((*bs).origin.as_mut_ptr(), goal as *mut c_void) != 0 {
                        (*bs).attackaway_time = FloatTime() + 2.0 + 5.0 * random();
                    }
                    return qtrue as c_int;
                }
                //harvest cubes
                if (*bs).ltgtype == LTG_HARVEST && (*bs).harvestaway_time < FloatTime() {
                    //check for bot typing status message
                    if (*bs).teammessage_time != 0.0 && (*bs).teammessage_time < FloatTime() {
                        BotAI_BotInitialChat(bs, s!("harvest_start"), null_mut::<c_char>());
                        trap_BotEnterChat((*bs).cs, 0, CHAT_TEAM);
                        BotVoiceChatOnly(bs, -1, VOICECHAT_ONOFFENSE);
                        (*bs).teammessage_time = 0.0;
                    }
                    *goal = neutralobelisk;
                    //
                    if (*bs).teamgoal_time < FloatTime() {
                        (*bs).ltgtype = 0;
                    }
                    //
                    if trap_BotTouchingGoal((*bs).origin.as_mut_ptr(), goal as *mut c_void) != 0 {
                        (*bs).harvestaway_time = FloatTime() + 4.0 + 3.0 * random();
                    }
                    return qtrue as c_int;
                }
            }
        }
    }
    //normal goal stuff
    BotGetItemLongTermGoal(bs, tfl, goal)
}

/*
==================
BotLongTermGoal
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotLongTermGoal(bs: *mut bot_state_t, tfl: c_int, retreat: c_int, goal: *mut bot_goal_t) -> c_int {
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let mut teammate = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut dir: vec3_t = [0.0; 3];

    //FIXME: also have air long term goals?
    //
    //if the bot is leading someone and not retreating
    if (*bs).lead_time > 0.0 && retreat == 0 {
        if (*bs).lead_time < FloatTime() {
            BotAI_BotInitialChat(
                bs,
                s!("lead_stop"),
                EasyClientName((*bs).lead_teammate, teammate.as_mut_ptr(), size_of_val(&teammate) as c_int),
                null_mut::<c_char>(),
            );
            trap_BotEnterChat((*bs).cs, (*bs).teammate, CHAT_TELL);
            (*bs).lead_time = 0.0;
            return BotGetLongTermGoal(bs, tfl, retreat, goal);
        }
        //
        if (*bs).leadmessage_time < 0.0 && -(*bs).leadmessage_time < FloatTime() {
            BotAI_BotInitialChat(
                bs,
                s!("followme"),
                EasyClientName((*bs).lead_teammate, teammate.as_mut_ptr(), size_of_val(&teammate) as c_int),
                null_mut::<c_char>(),
            );
            trap_BotEnterChat((*bs).cs, (*bs).teammate, CHAT_TELL);
            (*bs).leadmessage_time = FloatTime();
        }
        //get entity information of the companion
        BotEntityInfo((*bs).lead_teammate, &mut entinfo);
        //
        update_team_goal(addr_of_mut!((*bs).lead_teamgoal), (*bs).lead_teammate, &mut entinfo);
        //if the team mate is visible
        if BotEntityVisible(
            (*bs).entitynum,
            (*bs).eye.as_mut_ptr(),
            (*bs).viewangles.as_mut_ptr(),
            360.0,
            (*bs).lead_teammate,
        ) != 0.0
        {
            (*bs).leadvisible_time = FloatTime();
        }
        //if the team mate is not visible for 1 seconds
        if (*bs).leadvisible_time < FloatTime() - 1.0 {
            (*bs).leadbackup_time = FloatTime() + 2.0;
        }
        //distance towards the team mate
        VectorSubtract((*bs).origin.as_ptr(), (*bs).lead_teamgoal.origin.as_ptr(), dir.as_mut_ptr());
        let squaredist = VectorLengthSquared(dir.as_ptr());
        //if backing up towards the team mate
        if (*bs).leadbackup_time > FloatTime() {
            if (*bs).leadmessage_time < FloatTime() - 20.0 {
                BotAI_BotInitialChat(
                    bs,
                    s!("followme"),
                    EasyClientName((*bs).lead_teammate, teammate.as_mut_ptr(), size_of_val(&teammate) as c_int),
                    null_mut::<c_char>(),
                );
                trap_BotEnterChat((*bs).cs, (*bs).teammate, CHAT_TELL);
                (*bs).leadmessage_time = FloatTime();
            }
            //if very close to the team mate
            if squaredist < Square(100) {
                (*bs).leadbackup_time = 0.0;
            }
            //the bot should go back to the team mate
            *goal = (*bs).lead_teamgoal;
            return qtrue as c_int;
        } else {
            //if quite distant from the team mate
            if squaredist > Square(500) {
                if (*bs).leadmessage_time < FloatTime() - 20.0 {
                    BotAI_BotInitialChat(
                        bs,
                        s!("followme"),
                        EasyClientName((*bs).lead_teammate, teammate.as_mut_ptr(), size_of_val(&teammate) as c_int),
                        null_mut::<c_char>(),
                    );
                    trap_BotEnterChat((*bs).cs, (*bs).teammate, CHAT_TELL);
                    (*bs).leadmessage_time = FloatTime();
                }
                //look at the team mate
                VectorSubtract(entinfo.origin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
                vectoangles(dir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
                (*bs).ideal_viewangles[2] *= 0.5;
                //just wait for the team mate
                return qfalse as c_int;
            }
        }
    }
    BotGetLongTermGoal(bs, tfl, retreat, goal)
}

/*
==================
AIEnter_Intermission
==================
*/
#[no_mangle]
pub unsafe extern "C" fn AIEnter_Intermission(bs: *mut bot_state_t, s: *mut c_char) {
    BotRecordNodeSwitch(bs, s!("intermission"), s!(""), s);
    //reset the bot state
    BotResetState(bs);
    //check for end level chat
    if BotChat_EndLevel(bs) != 0 {
        trap_BotEnterChat((*bs).cs, 0, (*bs).chatto);
    }
    (*bs).ainode = Some(AINode_Intermission);
}

/*
==================
AINode_Intermission
==================
*/
#[no_mangle]
pub unsafe extern "C" fn AINode_Intermission(bs: *mut bot_state_t) -> c_int {
    //if the intermission ended
    if BotIntermission(bs) == 0 {
        if BotChat_StartLevel(bs) != 0 {
            (*bs).stand_time = FloatTime() + BotChatTime(bs);
        } else {
            (*bs).stand_time = FloatTime() + 2.0;
        }
        AIEnter_Stand(bs, s!("intermission: chat"));
    }
    qtrue as c_int
}

/*
==================
AIEnter_Observer
==================
*/
#[no_mangle]
pub unsafe extern "C" fn AIEnter_Observer(bs: *mut bot_state_t, s: *mut c_char) {
    BotRecordNodeSwitch(bs, s!("observer"), s!(""), s);
    //reset the bot state
    BotResetState(bs);
    (*bs).ainode = Some(AINode_Observer);
}

/*
==================
AINode_Observer
==================
*/
#[no_mangle]
pub unsafe extern "C" fn AINode_Observer(bs: *mut bot_state_t) -> c_int {
    //if the bot left observer mode
    if BotIsObserver(bs) == 0 {
        AIEnter_Stand(bs, s!("observer: left observer"));
    }
    qtrue as c_int
}

/*
==================
AIEnter_Stand
==================
*/
#[no_mangle]
pub unsafe extern "C" fn AIEnter_Stand(bs: *mut bot_state_t, s: *mut c_char) {
    BotRecordNodeSwitch(bs, s!("stand"), s!(""), s);
    (*bs).standfindenemy_time = FloatTime() + 1.0;
    (*bs).ainode = Some(AINode_Stand);
}

/*
==================
AINode_Stand
==================
*/
#[no_mangle]
pub unsafe extern "C" fn AINode_Stand(bs: *mut bot_state_t) -> c_int {
    //if the bot's health decreased
    if (*bs).lastframe_health > (*bs).inventory[INVENTORY_HEALTH as usize] {
        if BotChat_HitTalking(bs) != 0 {
            (*bs).standfindenemy_time = ((FloatTime() + BotChatTime(bs)) as f64 + 0.1) as f32;
            (*bs).stand_time = ((FloatTime() + BotChatTime(bs)) as f64 + 0.1) as f32;
        }
    }
    if (*bs).standfindenemy_time < FloatTime() {
        if BotFindEnemy(bs, -1) != 0 {
            AIEnter_Battle_Fight(bs, s!("stand: found enemy"));
            return qfalse as c_int;
        }
        (*bs).standfindenemy_time = FloatTime() + 1.0;
    }
    // put up chat icon
    trap_EA_Talk((*bs).client);
    // when done standing
    if (*bs).stand_time < FloatTime() {
        trap_BotEnterChat((*bs).cs, 0, (*bs).chatto);
        AIEnter_Seek_LTG(bs, s!("stand: time out"));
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
#[no_mangle]
pub unsafe extern "C" fn AIEnter_Respawn(bs: *mut bot_state_t, s: *mut c_char) {
    BotRecordNodeSwitch(bs, s!("respawn"), s!(""), s);
    //reset some states
    trap_BotResetMoveState((*bs).ms);
    trap_BotResetGoalState((*bs).gs);
    trap_BotResetAvoidGoals((*bs).gs);
    trap_BotResetAvoidReach((*bs).ms);
    //if the bot wants to chat
    if BotChat_Death(bs) != 0 {
        (*bs).respawn_time = FloatTime() + BotChatTime(bs);
        (*bs).respawnchat_time = FloatTime();
    } else {
        (*bs).respawn_time = FloatTime() + 1.0 + random();
        (*bs).respawnchat_time = 0.0;
    }
    //set respawn state
    (*bs).respawn_wait = qfalse as c_int;
    (*bs).ainode = Some(AINode_Respawn);
}

/*
==================
AINode_Respawn
==================
*/
#[no_mangle]
pub unsafe extern "C" fn AINode_Respawn(bs: *mut bot_state_t) -> c_int {
    // if waiting for the actual respawn
    if (*bs).respawn_wait != 0 {
        if BotIsDead(bs) == 0 {
            AIEnter_Seek_LTG(bs, s!("respawn: respawned"));
        } else {
            trap_EA_Respawn((*bs).client);
        }
    } else if (*bs).respawn_time < FloatTime() {
        // wait until respawned
        (*bs).respawn_wait = qtrue as c_int;
        // elementary action respawn
        trap_EA_Respawn((*bs).client);
        //
        if (*bs).respawnchat_time != 0.0 {
            trap_BotEnterChat((*bs).cs, 0, (*bs).chatto);
            (*bs).enemy = -1;
        }
    }
    if (*bs).respawnchat_time != 0.0 && ((*bs).respawnchat_time as f64) < FloatTime() as f64 - 0.5 {
        trap_EA_Talk((*bs).client);
    }
    //
    qtrue as c_int
}

/*
==================
BotSelectActivateWeapon
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotSelectActivateWeapon(bs: *mut bot_state_t) -> c_int {
    let inv = |i: c_int| (*bs).inventory[i as usize];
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
#[no_mangle]
pub unsafe extern "C" fn BotClearPath(bs: *mut bot_state_t, moveresult: *mut bot_moveresult_t) {
    let mut bestmine: c_int;
    let mut dist: f32;
    let mut bestdist: f32;
    let mut target: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut bsptrace: bsp_trace_t = core::mem::zeroed();
    let mut state: entityState_t = core::mem::zeroed();

    // if there is a dead body wearing kamikze nearby
    if (*bs).kamikazebody != 0 {
        // if the bot's view angles and weapon are not used for movement
        if (*moveresult).flags & (MOVERESULT_MOVEMENTVIEW | MOVERESULT_MOVEMENTWEAPON) == 0 {
            //
            BotAI_GetEntityState((*bs).kamikazebody, &mut state);
            VectorCopy(state.pos.trBase.as_ptr(), target.as_mut_ptr());
            target[2] += 8.0;
            VectorSubtract(target.as_ptr(), (*bs).eye.as_ptr(), dir.as_mut_ptr());
            vectoangles(dir.as_ptr(), (*moveresult).ideal_viewangles.as_mut_ptr());
            //
            (*moveresult).weapon = BotSelectActivateWeapon(bs);
            if (*moveresult).weapon == -1 {
                // FIXME: run away!
                (*moveresult).weapon = 0;
            }
            if (*moveresult).weapon != 0 {
                //
                (*moveresult).flags |= MOVERESULT_MOVEMENTWEAPON | MOVERESULT_MOVEMENTVIEW;
                // if holding the right weapon
                if (*bs).cur_ps.weapon == (*moveresult).weapon {
                    // if the bot is pretty close with it's aim
                    if InFieldOfVision((*bs).viewangles.as_mut_ptr(), 20.0, (*moveresult).ideal_viewangles.as_mut_ptr()) != 0 {
                        //
                        BotAI_Trace(
                            &mut bsptrace,
                            (*bs).eye.as_mut_ptr(),
                            null_mut(),
                            null_mut(),
                            target.as_mut_ptr(),
                            (*bs).entitynum,
                            MASK_SHOT,
                        );
                        // if the mine is visible from the current position
                        if bsptrace.fraction >= 1.0 || bsptrace.ent == state.number {
                            // shoot at the mine
                            trap_EA_Attack((*bs).client);
                        }
                    }
                }
            }
        }
    }
    if (*moveresult).flags & MOVERESULT_BLOCKEDBYAVOIDSPOT != 0 {
        (*bs).blockedbyavoidspot_time = FloatTime() + 5.0;
    }
    // if blocked by an avoid spot and the view angles and weapon are used for movement
    if (*bs).blockedbyavoidspot_time > FloatTime()
        && (*moveresult).flags & (MOVERESULT_MOVEMENTVIEW | MOVERESULT_MOVEMENTWEAPON) == 0
    {
        bestdist = 300.0;
        bestmine = -1;
        let mut i: c_int = 0;
        while i < (*bs).numproxmines {
            BotAI_GetEntityState((*bs).proxmines[i as usize], &mut state);
            VectorSubtract(state.pos.trBase.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
            dist = VectorLength(dir.as_ptr());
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
            BotAI_GetEntityState((*bs).proxmines[bestmine as usize], &mut state);
            VectorCopy(state.pos.trBase.as_ptr(), target.as_mut_ptr());
            target[2] += 2.0;
            VectorSubtract(target.as_ptr(), (*bs).eye.as_ptr(), dir.as_mut_ptr());
            vectoangles(dir.as_ptr(), (*moveresult).ideal_viewangles.as_mut_ptr());
            // if the bot has a weapon that does splash damage
            let inv = |i: c_int| (*bs).inventory[i as usize];
            if inv(INVENTORY_PLASMAGUN) > 0 && inv(INVENTORY_CELLS) > 0 {
                (*moveresult).weapon = WEAPONINDEX_PLASMAGUN;
            } else if inv(INVENTORY_ROCKETLAUNCHER) > 0 && inv(INVENTORY_ROCKETS) > 0 {
                (*moveresult).weapon = WEAPONINDEX_ROCKET_LAUNCHER;
            } else if inv(INVENTORY_BFG10K) > 0 && inv(INVENTORY_BFGAMMO) > 0 {
                (*moveresult).weapon = WEAPONINDEX_BFG;
            } else {
                (*moveresult).weapon = 0;
            }
            if (*moveresult).weapon != 0 {
                //
                (*moveresult).flags |= MOVERESULT_MOVEMENTWEAPON | MOVERESULT_MOVEMENTVIEW;
                // if holding the right weapon
                if (*bs).cur_ps.weapon == (*moveresult).weapon {
                    // if the bot is pretty close with it's aim
                    if InFieldOfVision((*bs).viewangles.as_mut_ptr(), 20.0, (*moveresult).ideal_viewangles.as_mut_ptr()) != 0 {
                        //
                        BotAI_Trace(
                            &mut bsptrace,
                            (*bs).eye.as_mut_ptr(),
                            null_mut(),
                            null_mut(),
                            target.as_mut_ptr(),
                            (*bs).entitynum,
                            MASK_SHOT,
                        );
                        // if the mine is visible from the current position
                        if bsptrace.fraction >= 1.0 || bsptrace.ent == state.number {
                            // shoot at the mine
                            trap_EA_Attack((*bs).client);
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
#[no_mangle]
pub unsafe extern "C" fn AIEnter_Seek_ActivateEntity(bs: *mut bot_state_t, s: *mut c_char) {
    BotRecordNodeSwitch(bs, s!("activate entity"), s!(""), s);
    (*bs).ainode = Some(AINode_Seek_ActivateEntity);
}

/// The tfl of the movement nodes: TFL_DEFAULT, the grapple when bot_grapple
/// is set, lava and slime when the bot is in them.
#[inline(always)]
unsafe fn set_tfl(bs: *mut bot_state_t) {
    (*bs).tfl = TFL_DEFAULT;
    if bot_grapple.integer != 0 {
        (*bs).tfl |= TFL_GRAPPLEHOOK;
    }
    //if in lava or slime the bot should be able to get out
    if BotInLavaOrSlime(bs) != 0 {
        (*bs).tfl |= TFL_LAVA | TFL_SLIME;
    }
}

/*
==================
AINode_Seek_Activate_Entity
==================
*/
#[no_mangle]
pub unsafe extern "C" fn AINode_Seek_ActivateEntity(bs: *mut bot_state_t) -> c_int {
    let goal: *mut bot_goal_t;
    let mut target: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut ideal_viewangles: vec3_t = [0.0; 3];
    let mut moveresult: bot_moveresult_t = core::mem::zeroed();
    let mut targetvisible: c_int;
    let mut bsptrace: bsp_trace_t = core::mem::zeroed();
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();

    if BotIsObserver(bs) != 0 {
        BotClearActivateGoalStack(bs);
        AIEnter_Observer(bs, s!("active entity: observer"));
        return qfalse as c_int;
    }
    //if in the intermission
    if BotIntermission(bs) != 0 {
        BotClearActivateGoalStack(bs);
        AIEnter_Intermission(bs, s!("activate entity: intermission"));
        return qfalse as c_int;
    }
    //respawn if dead
    if BotIsDead(bs) != 0 {
        BotClearActivateGoalStack(bs);
        AIEnter_Respawn(bs, s!("activate entity: bot dead"));
        return qfalse as c_int;
    }
    //
    // if in lava or slime the bot should be able to get out
    set_tfl(bs);
    // map specific code
    BotMapScripts(bs);
    // no enemy
    (*bs).enemy = -1;
    // if the bot has no activate goal
    if (*bs).activatestack.is_null() {
        BotClearActivateGoalStack(bs);
        AIEnter_Seek_NBG(bs, s!("activate entity: no goal"));
        return qfalse as c_int;
    }
    //
    goal = addr_of_mut!((*(*bs).activatestack).goal);
    // initialize target being visible to false
    targetvisible = qfalse as c_int;
    // if the bot has to shoot at a target to activate something
    if (*(*bs).activatestack).shoot != 0 {
        //
        BotAI_Trace(
            &mut bsptrace,
            (*bs).eye.as_mut_ptr(),
            null_mut(),
            null_mut(),
            (*(*bs).activatestack).target.as_mut_ptr(),
            (*bs).entitynum,
            MASK_SHOT,
        );
        // if the shootable entity is visible from the current position
        if bsptrace.fraction >= 1.0 || bsptrace.ent == (*goal).entitynum {
            targetvisible = qtrue as c_int;
            // if holding the right weapon
            if (*bs).cur_ps.weapon == (*(*bs).activatestack).weapon {
                VectorSubtract((*(*bs).activatestack).target.as_ptr(), (*bs).eye.as_ptr(), dir.as_mut_ptr());
                vectoangles(dir.as_ptr(), ideal_viewangles.as_mut_ptr());
                // if the bot is pretty close with it's aim
                if InFieldOfVision((*bs).viewangles.as_mut_ptr(), 20.0, ideal_viewangles.as_mut_ptr()) != 0 {
                    trap_EA_Attack((*bs).client);
                }
            }
        }
    }
    // if the shoot target is visible
    if targetvisible != 0 {
        // get the entity info of the entity the bot is shooting at
        BotEntityInfo((*goal).entitynum, &mut entinfo);
        // if the entity the bot shoots at moved
        if VectorCompare((*(*bs).activatestack).origin.as_ptr(), entinfo.origin.as_ptr()) == 0 {
            (*(*bs).activatestack).time = 0.0;
        }
        // if the activate goal has been activated or the bot takes too long
        if (*(*bs).activatestack).time < FloatTime() {
            BotPopFromActivateGoalStack(bs);
            // if there are more activate goals on the stack
            if !(*bs).activatestack.is_null() {
                (*(*bs).activatestack).time = FloatTime() + 10.0;
                return qfalse as c_int;
            }
            AIEnter_Seek_NBG(bs, s!("activate entity: time out"));
            return qfalse as c_int;
        }
        memset(&mut moveresult as *mut bot_moveresult_t as *mut c_void, 0, size_of::<bot_moveresult_t>());
    } else {
        // if the bot has no goal
        if goal.is_null() {
            (*(*bs).activatestack).time = 0.0;
        }
        // if the bot does not have a shoot goal
        else if (*(*bs).activatestack).shoot == 0 {
            //if the bot touches the current goal
            if trap_BotTouchingGoal((*bs).origin.as_mut_ptr(), goal as *mut c_void) != 0 {
                (*(*bs).activatestack).time = 0.0;
            }
        }
        // if the activate goal has been activated or the bot takes too long
        if (*(*bs).activatestack).time < FloatTime() {
            BotPopFromActivateGoalStack(bs);
            // if there are more activate goals on the stack
            if !(*bs).activatestack.is_null() {
                (*(*bs).activatestack).time = FloatTime() + 10.0;
                return qfalse as c_int;
            }
            AIEnter_Seek_NBG(bs, s!("activate entity: activated"));
            return qfalse as c_int;
        }
        //predict obstacles
        if BotAIPredictObstacles(bs, goal) != 0 {
            return qfalse as c_int;
        }
        //initialize the movement state
        BotSetupForMovement(bs);
        //move towards the goal
        trap_BotMoveToGoal(
            &mut moveresult as *mut bot_moveresult_t as *mut c_void,
            (*bs).ms,
            goal as *mut c_void,
            (*bs).tfl,
        );
        //if the movement failed
        if moveresult.failure != 0 {
            //reset the avoid reach, otherwise bot is stuck in current area
            trap_BotResetAvoidReach((*bs).ms);
            //
            (*(*bs).activatestack).time = 0.0;
        }
        //check if the bot is blocked
        BotAIBlocked(bs, &mut moveresult, qtrue as c_int);
    }
    //
    BotClearPath(bs, &mut moveresult);
    // if the bot has to shoot to activate
    if (*(*bs).activatestack).shoot != 0 {
        // if the view angles aren't yet used for the movement
        if moveresult.flags & MOVERESULT_MOVEMENTVIEW == 0 {
            VectorSubtract((*(*bs).activatestack).target.as_ptr(), (*bs).eye.as_ptr(), dir.as_mut_ptr());
            vectoangles(dir.as_ptr(), moveresult.ideal_viewangles.as_mut_ptr());
            moveresult.flags |= MOVERESULT_MOVEMENTVIEW;
        }
        // if there's no weapon yet used for the movement
        if moveresult.flags & MOVERESULT_MOVEMENTWEAPON == 0 {
            moveresult.flags |= MOVERESULT_MOVEMENTWEAPON;
            //
            (*(*bs).activatestack).weapon = BotSelectActivateWeapon(bs);
            if (*(*bs).activatestack).weapon == -1 {
                //FIXME: find a decent weapon first
                (*(*bs).activatestack).weapon = 0;
            }
            moveresult.weapon = (*(*bs).activatestack).weapon;
        }
    }
    // if the ideal view angles are set for movement
    if moveresult.flags & (MOVERESULT_MOVEMENTVIEWSET | MOVERESULT_MOVEMENTVIEW | MOVERESULT_SWIMVIEW) != 0 {
        VectorCopy(moveresult.ideal_viewangles.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
    }
    // if waiting for something
    else if moveresult.flags & MOVERESULT_WAITING != 0 {
        if (random() as f64) < (*bs).thinktime as f64 * 0.8 {
            BotRoamGoal(bs, target.as_mut_ptr());
            VectorSubtract(target.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
            vectoangles(dir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
            (*bs).ideal_viewangles[2] *= 0.5;
        }
    } else if (*bs).flags & BFL_IDEALVIEWSET == 0 {
        if trap_BotMovementViewTarget((*bs).ms, goal as *mut c_void, (*bs).tfl, 300.0, target.as_mut_ptr()) != 0 {
            VectorSubtract(target.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
            vectoangles(dir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
        } else {
            vectoangles(moveresult.movedir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
        }
        (*bs).ideal_viewangles[2] *= 0.5;
    }
    // if the weapon is used for the bot movement
    if moveresult.flags & MOVERESULT_MOVEMENTWEAPON != 0 {
        (*bs).weaponnum = moveresult.weapon;
    }
    // if there is an enemy
    if BotFindEnemy(bs, -1) != 0 {
        if BotWantsToRetreat(bs) != 0 {
            //keep the current long term goal and retreat
            AIEnter_Battle_NBG(bs, s!("activate entity: found enemy"));
        } else {
            trap_BotResetLastAvoidReach((*bs).ms);
            //empty the goal stack
            trap_BotEmptyGoalStack((*bs).gs);
            //go fight
            AIEnter_Battle_Fight(bs, s!("activate entity: found enemy"));
        }
        BotClearActivateGoalStack(bs);
    }
    qtrue as c_int
}

/*
==================
AIEnter_Seek_NBG
==================
*/
#[no_mangle]
pub unsafe extern "C" fn AIEnter_Seek_NBG(bs: *mut bot_state_t, s: *mut c_char) {
    let mut goal: bot_goal_t = core::mem::zeroed();
    let mut buf = [0 as c_char; 144];

    if trap_BotGetTopGoal((*bs).gs, &mut goal as *mut bot_goal_t as *mut c_void) != 0 {
        trap_BotGoalName(goal.number, buf.as_mut_ptr(), 144);
        BotRecordNodeSwitch(bs, s!("seek NBG"), buf.as_mut_ptr(), s);
    } else {
        BotRecordNodeSwitch(bs, s!("seek NBG"), s!("no goal"), s);
    }
    (*bs).ainode = Some(AINode_Seek_NBG);
}

/*
==================
AINode_Seek_NBG
==================
*/
#[no_mangle]
pub unsafe extern "C" fn AINode_Seek_NBG(bs: *mut bot_state_t) -> c_int {
    let mut goal: bot_goal_t = core::mem::zeroed();
    let mut target: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut moveresult: bot_moveresult_t = core::mem::zeroed();

    if BotIsObserver(bs) != 0 {
        AIEnter_Observer(bs, s!("seek nbg: observer"));
        return qfalse as c_int;
    }
    //if in the intermission
    if BotIntermission(bs) != 0 {
        AIEnter_Intermission(bs, s!("seek nbg: intermision"));
        return qfalse as c_int;
    }
    //respawn if dead
    if BotIsDead(bs) != 0 {
        AIEnter_Respawn(bs, s!("seek nbg: bot dead"));
        return qfalse as c_int;
    }
    //
    set_tfl(bs);
    //
    if BotCanAndWantsToRocketJump(bs) != 0 {
        (*bs).tfl |= TFL_ROCKETJUMP;
    }
    //map specific code
    BotMapScripts(bs);
    //no enemy
    (*bs).enemy = -1;
    //if the bot has no goal
    if trap_BotGetTopGoal((*bs).gs, &mut goal as *mut bot_goal_t as *mut c_void) == 0 {
        (*bs).nbg_time = 0.0;
    }
    //if the bot touches the current goal
    else if BotReachedGoal(bs, &mut goal) != 0 {
        BotChooseWeapon(bs);
        (*bs).nbg_time = 0.0;
    }
    //
    if (*bs).nbg_time < FloatTime() {
        //pop the current goal from the stack
        trap_BotPopGoal((*bs).gs);
        //check for new nearby items right away
        //NOTE: we canNOT reset the check_time to zero because it would create an endless loop of node switches
        (*bs).check_time = (FloatTime() as f64 + 0.05) as f32;
        //go back to seek ltg
        AIEnter_Seek_LTG(bs, s!("seek nbg: time out"));
        return qfalse as c_int;
    }
    //predict obstacles
    if BotAIPredictObstacles(bs, &mut goal) != 0 {
        return qfalse as c_int;
    }
    //initialize the movement state
    BotSetupForMovement(bs);
    //move towards the goal
    trap_BotMoveToGoal(
        &mut moveresult as *mut bot_moveresult_t as *mut c_void,
        (*bs).ms,
        &mut goal as *mut bot_goal_t as *mut c_void,
        (*bs).tfl,
    );
    //if the movement failed
    if moveresult.failure != 0 {
        //reset the avoid reach, otherwise bot is stuck in current area
        trap_BotResetAvoidReach((*bs).ms);
        (*bs).nbg_time = 0.0;
    }
    //check if the bot is blocked
    BotAIBlocked(bs, &mut moveresult, qtrue as c_int);
    //
    BotClearPath(bs, &mut moveresult);
    //if the viewangles are used for the movement
    if moveresult.flags & (MOVERESULT_MOVEMENTVIEWSET | MOVERESULT_MOVEMENTVIEW | MOVERESULT_SWIMVIEW) != 0 {
        VectorCopy(moveresult.ideal_viewangles.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
    }
    //if waiting for something
    else if moveresult.flags & MOVERESULT_WAITING != 0 {
        if (random() as f64) < (*bs).thinktime as f64 * 0.8 {
            BotRoamGoal(bs, target.as_mut_ptr());
            VectorSubtract(target.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
            vectoangles(dir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
            (*bs).ideal_viewangles[2] *= 0.5;
        }
    } else if (*bs).flags & BFL_IDEALVIEWSET == 0 {
        if trap_BotGetSecondGoal((*bs).gs, &mut goal as *mut bot_goal_t as *mut c_void) == 0 {
            trap_BotGetTopGoal((*bs).gs, &mut goal as *mut bot_goal_t as *mut c_void);
        }
        if trap_BotMovementViewTarget(
            (*bs).ms,
            &mut goal as *mut bot_goal_t as *mut c_void,
            (*bs).tfl,
            300.0,
            target.as_mut_ptr(),
        ) != 0
        {
            VectorSubtract(target.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
            vectoangles(dir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
        }
        //FIXME: look at cluster portals?
        else {
            vectoangles(moveresult.movedir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
        }
        (*bs).ideal_viewangles[2] *= 0.5;
    }
    //if the weapon is used for the bot movement
    if moveresult.flags & MOVERESULT_MOVEMENTWEAPON != 0 {
        (*bs).weaponnum = moveresult.weapon;
    }
    //if there is an enemy
    if BotFindEnemy(bs, -1) != 0 {
        if BotWantsToRetreat(bs) != 0 {
            //keep the current long term goal and retreat
            AIEnter_Battle_NBG(bs, s!("seek nbg: found enemy"));
        } else {
            trap_BotResetLastAvoidReach((*bs).ms);
            //empty the goal stack
            trap_BotEmptyGoalStack((*bs).gs);
            //go fight
            AIEnter_Battle_Fight(bs, s!("seek nbg: found enemy"));
        }
    }
    qtrue as c_int
}

/*
==================
AIEnter_Seek_LTG
==================
*/
#[no_mangle]
pub unsafe extern "C" fn AIEnter_Seek_LTG(bs: *mut bot_state_t, s: *mut c_char) {
    let mut goal: bot_goal_t = core::mem::zeroed();
    let mut buf = [0 as c_char; 144];

    if trap_BotGetTopGoal((*bs).gs, &mut goal as *mut bot_goal_t as *mut c_void) != 0 {
        trap_BotGoalName(goal.number, buf.as_mut_ptr(), 144);
        BotRecordNodeSwitch(bs, s!("seek LTG"), buf.as_mut_ptr(), s);
    } else {
        BotRecordNodeSwitch(bs, s!("seek LTG"), s!("no goal"), s);
    }
    (*bs).ainode = Some(AINode_Seek_LTG);
}

/*
==================
AINode_Seek_LTG
==================
*/
#[no_mangle]
pub unsafe extern "C" fn AINode_Seek_LTG(bs: *mut bot_state_t) -> c_int {
    let mut goal: bot_goal_t = core::mem::zeroed();
    let mut target: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut moveresult: bot_moveresult_t = core::mem::zeroed();
    let mut range: c_int;
    //char buf[128];
    //bot_goal_t tmpgoal;

    if BotIsObserver(bs) != 0 {
        AIEnter_Observer(bs, s!("seek ltg: observer"));
        return qfalse as c_int;
    }
    //if in the intermission
    if BotIntermission(bs) != 0 {
        AIEnter_Intermission(bs, s!("seek ltg: intermission"));
        return qfalse as c_int;
    }
    //respawn if dead
    if BotIsDead(bs) != 0 {
        AIEnter_Respawn(bs, s!("seek ltg: bot dead"));
        return qfalse as c_int;
    }
    //
    if BotChat_Random(bs) != 0 {
        (*bs).stand_time = FloatTime() + BotChatTime(bs);
        AIEnter_Stand(bs, s!("seek ltg: random chat"));
        return qfalse as c_int;
    }
    //
    set_tfl(bs);
    //
    if BotCanAndWantsToRocketJump(bs) != 0 {
        (*bs).tfl |= TFL_ROCKETJUMP;
    }
    //map specific code
    BotMapScripts(bs);
    //no enemy
    (*bs).enemy = -1;
    //
    if (*bs).killedenemy_time > FloatTime() - 2.0 {
        if random() < (*bs).thinktime * 1.0 {
            trap_EA_Gesture((*bs).client);
        }
    }
    //if there is an enemy
    if BotFindEnemy(bs, -1) != 0 {
        if BotWantsToRetreat(bs) != 0 {
            //keep the current long term goal and retreat
            AIEnter_Battle_Retreat(bs, s!("seek ltg: found enemy"));
            return qfalse as c_int;
        } else {
            trap_BotResetLastAvoidReach((*bs).ms);
            //empty the goal stack
            trap_BotEmptyGoalStack((*bs).gs);
            //go fight
            AIEnter_Battle_Fight(bs, s!("seek ltg: found enemy"));
            return qfalse as c_int;
        }
    }
    //
    BotTeamGoals(bs, qfalse as c_int);
    //get the current long term goal
    if BotLongTermGoal(bs, (*bs).tfl, qfalse as c_int, &mut goal) == 0 {
        return qtrue as c_int;
    }
    //check for nearby goals periodicly
    if (*bs).check_time < FloatTime() {
        (*bs).check_time = (FloatTime() as f64 + 0.5) as f32;
        //check if the bot wants to camp
        BotWantsToCamp(bs);
        //
        if (*bs).ltgtype == LTG_DEFENDKEYAREA {
            range = 400;
        } else {
            range = 150;
        }
        //
        // #ifdef CTF
        if gametype == GT_CTF {
            //if carrying a flag the bot shouldn't be distracted too much
            if BotCTFCarryingFlag(bs) != 0 {
                range = 50;
            }
        } else {
            #[cfg(missionpack)]
            {
                if gametype == GT_1FCTF {
                    if Bot1FCTFCarryingFlag(bs) != 0 {
                        range = 50;
                    }
                } else if gametype == GT_HARVESTER {
                    if BotHarvesterCarryingCubes(bs) != 0 {
                        range = 80;
                    }
                }
            }
        }
        //
        if BotNearbyGoal(bs, (*bs).tfl, &mut goal, range as f32) != 0 {
            trap_BotResetLastAvoidReach((*bs).ms);
            //get the goal at the top of the stack
            //trap_BotGetTopGoal(bs->gs, &tmpgoal);
            //trap_BotGoalName(tmpgoal.number, buf, 144);
            //BotAI_Print(PRT_MESSAGE, "new nearby goal %s\n", buf);
            //time the bot gets to pick up the nearby goal item
            (*bs).nbg_time = ((FloatTime() + 4.0) as f64 + range as f64 * 0.01) as f32;
            AIEnter_Seek_NBG(bs, s!("ltg seek: nbg"));
            return qfalse as c_int;
        }
    }
    //predict obstacles
    if BotAIPredictObstacles(bs, &mut goal) != 0 {
        return qfalse as c_int;
    }
    //initialize the movement state
    BotSetupForMovement(bs);
    //move towards the goal
    trap_BotMoveToGoal(
        &mut moveresult as *mut bot_moveresult_t as *mut c_void,
        (*bs).ms,
        &mut goal as *mut bot_goal_t as *mut c_void,
        (*bs).tfl,
    );
    //if the movement failed
    if moveresult.failure != 0 {
        //reset the avoid reach, otherwise bot is stuck in current area
        trap_BotResetAvoidReach((*bs).ms);
        //BotAI_Print(PRT_MESSAGE, "movement failure %d\n", moveresult.traveltype);
        (*bs).ltg_time = 0.0;
    }
    //
    BotAIBlocked(bs, &mut moveresult, qtrue as c_int);
    //
    BotClearPath(bs, &mut moveresult);
    //if the viewangles are used for the movement
    if moveresult.flags & (MOVERESULT_MOVEMENTVIEWSET | MOVERESULT_MOVEMENTVIEW | MOVERESULT_SWIMVIEW) != 0 {
        VectorCopy(moveresult.ideal_viewangles.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
    }
    //if waiting for something
    else if moveresult.flags & MOVERESULT_WAITING != 0 {
        if (random() as f64) < (*bs).thinktime as f64 * 0.8 {
            BotRoamGoal(bs, target.as_mut_ptr());
            VectorSubtract(target.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
            vectoangles(dir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
            (*bs).ideal_viewangles[2] *= 0.5;
        }
    } else if (*bs).flags & BFL_IDEALVIEWSET == 0 {
        if trap_BotMovementViewTarget(
            (*bs).ms,
            &mut goal as *mut bot_goal_t as *mut c_void,
            (*bs).tfl,
            300.0,
            target.as_mut_ptr(),
        ) != 0
        {
            VectorSubtract(target.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
            vectoangles(dir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
        }
        //FIXME: look at cluster portals?
        else if VectorLengthSquared(moveresult.movedir.as_ptr()) != 0.0 {
            vectoangles(moveresult.movedir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
        } else if (random() as f64) < (*bs).thinktime as f64 * 0.8 {
            BotRoamGoal(bs, target.as_mut_ptr());
            VectorSubtract(target.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
            vectoangles(dir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
            (*bs).ideal_viewangles[2] *= 0.5;
        }
        (*bs).ideal_viewangles[2] *= 0.5;
    }
    //if the weapon is used for the bot movement
    if moveresult.flags & MOVERESULT_MOVEMENTWEAPON != 0 {
        (*bs).weaponnum = moveresult.weapon;
    }
    //
    qtrue as c_int
}

/*
==================
AIEnter_Battle_Fight
==================
*/
#[no_mangle]
pub unsafe extern "C" fn AIEnter_Battle_Fight(bs: *mut bot_state_t, s: *mut c_char) {
    BotRecordNodeSwitch(bs, s!("battle fight"), s!(""), s);
    trap_BotResetLastAvoidReach((*bs).ms);
    (*bs).ainode = Some(AINode_Battle_Fight);
}

/*
==================
AIEnter_Battle_Fight
==================
*/
#[no_mangle]
pub unsafe extern "C" fn AIEnter_Battle_SuicidalFight(bs: *mut bot_state_t, s: *mut c_char) {
    BotRecordNodeSwitch(bs, s!("battle fight"), s!(""), s);
    trap_BotResetLastAvoidReach((*bs).ms);
    (*bs).ainode = Some(AINode_Battle_Fight);
    (*bs).flags |= BFL_FIGHTSUICIDAL;
}

/// `target[2] += 16` when the bot attacks an obelisk (MISSIONPACK): the
/// enemy's origin is the obelisk's base. Nothing in baseq3.
#[inline(always)]
#[allow(unused_variables)]
unsafe fn obelisk_target(bs: *mut bot_state_t, target: &mut vec3_t) {
    // if not a player enemy
    if (*bs).enemy >= MAX_CLIENTS {
        #[cfg(missionpack)]
        {
            // if attacking an obelisk
            if (*bs).enemy == redobelisk.entitynum || (*bs).enemy == blueobelisk.entitynum {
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
#[no_mangle]
pub unsafe extern "C" fn AINode_Battle_Fight(bs: *mut bot_state_t) -> c_int {
    let mut target: vec3_t = [0.0; 3];
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let mut moveresult: bot_moveresult_t;

    if BotIsObserver(bs) != 0 {
        AIEnter_Observer(bs, s!("battle fight: observer"));
        return qfalse as c_int;
    }

    //if in the intermission
    if BotIntermission(bs) != 0 {
        AIEnter_Intermission(bs, s!("battle fight: intermission"));
        return qfalse as c_int;
    }
    //respawn if dead
    if BotIsDead(bs) != 0 {
        AIEnter_Respawn(bs, s!("battle fight: bot dead"));
        return qfalse as c_int;
    }
    //if there is another better enemy
    if BotFindEnemy(bs, (*bs).enemy) != 0 {}
    //if no enemy
    if (*bs).enemy < 0 {
        AIEnter_Seek_LTG(bs, s!("battle fight: no enemy"));
        return qfalse as c_int;
    }
    //
    BotEntityInfo((*bs).enemy, &mut entinfo);
    //if the enemy is dead
    if (*bs).enemydeath_time != 0.0 {
        if ((*bs).enemydeath_time as f64) < FloatTime() as f64 - 1.0 {
            (*bs).enemydeath_time = 0.0;
            if (*bs).enemysuicide != 0 {
                BotChat_EnemySuicide(bs);
            }
            if (*bs).lastkilledplayer == (*bs).enemy && BotChat_Kill(bs) != 0 {
                (*bs).stand_time = FloatTime() + BotChatTime(bs);
                AIEnter_Stand(bs, s!("battle fight: enemy dead"));
            } else {
                (*bs).ltg_time = 0.0;
                AIEnter_Seek_LTG(bs, s!("battle fight: enemy dead"));
            }
            return qfalse as c_int;
        }
    } else {
        if EntityIsDead(&mut entinfo) != 0 {
            (*bs).enemydeath_time = FloatTime();
        }
    }
    //if the enemy is invisible and not shooting the bot looses track easily
    if EntityIsInvisible(&mut entinfo) != 0 && EntityIsShooting(&mut entinfo) == 0 {
        if (random() as f64) < 0.2 {
            AIEnter_Seek_LTG(bs, s!("battle fight: invisible"));
            return qfalse as c_int;
        }
    }
    //
    VectorCopy(entinfo.origin.as_ptr(), target.as_mut_ptr());
    // if not a player enemy, if attacking an obelisk
    obelisk_target(bs, &mut target);
    //update the reachability area and origin if possible
    let areanum = BotPointAreaNum(target.as_mut_ptr());
    if areanum != 0 && trap_AAS_AreaReachability(areanum) != 0 {
        VectorCopy(target.as_ptr(), (*bs).lastenemyorigin.as_mut_ptr());
        (*bs).lastenemyareanum = areanum;
    }
    //update the attack inventory values
    BotUpdateBattleInventory(bs, (*bs).enemy);
    //if the bot's health decreased
    if (*bs).lastframe_health > (*bs).inventory[INVENTORY_HEALTH as usize] {
        if BotChat_HitNoDeath(bs) != 0 {
            (*bs).stand_time = FloatTime() + BotChatTime(bs);
            AIEnter_Stand(bs, s!("battle fight: chat health decreased"));
            return qfalse as c_int;
        }
    }
    //if the bot hit someone
    if (*bs).cur_ps.persistant[PERS_HITS as usize] > (*bs).lasthitcount {
        if BotChat_HitNoKill(bs) != 0 {
            (*bs).stand_time = FloatTime() + BotChatTime(bs);
            AIEnter_Stand(bs, s!("battle fight: chat hit someone"));
            return qfalse as c_int;
        }
    }
    //if the enemy is not visible
    if BotEntityVisible((*bs).entitynum, (*bs).eye.as_mut_ptr(), (*bs).viewangles.as_mut_ptr(), 360.0, (*bs).enemy) == 0.0 {
        if BotWantsToChase(bs) != 0 {
            AIEnter_Battle_Chase(bs, s!("battle fight: enemy out of sight"));
            return qfalse as c_int;
        } else {
            AIEnter_Seek_LTG(bs, s!("battle fight: enemy out of sight"));
            return qfalse as c_int;
        }
    }
    //use holdable items
    BotBattleUseItems(bs);
    //
    set_tfl(bs);
    //
    if BotCanAndWantsToRocketJump(bs) != 0 {
        (*bs).tfl |= TFL_ROCKETJUMP;
    }
    //choose the best weapon to fight with
    BotChooseWeapon(bs);
    //do attack movements
    moveresult = BotAttackMove(bs, (*bs).tfl);
    //if the movement failed
    if moveresult.failure != 0 {
        //reset the avoid reach, otherwise bot is stuck in current area
        trap_BotResetAvoidReach((*bs).ms);
        //BotAI_Print(PRT_MESSAGE, "movement failure %d\n", moveresult.traveltype);
        (*bs).ltg_time = 0.0;
    }
    //
    BotAIBlocked(bs, &mut moveresult, qfalse as c_int);
    //aim at the enemy
    BotAimAtEnemy(bs);
    //attack the enemy if possible
    BotCheckAttack(bs);
    //if the bot wants to retreat
    if (*bs).flags & BFL_FIGHTSUICIDAL == 0 {
        if BotWantsToRetreat(bs) != 0 {
            AIEnter_Battle_Retreat(bs, s!("battle fight: wants to retreat"));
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
#[no_mangle]
pub unsafe extern "C" fn AIEnter_Battle_Chase(bs: *mut bot_state_t, s: *mut c_char) {
    BotRecordNodeSwitch(bs, s!("battle chase"), s!(""), s);
    (*bs).chase_time = FloatTime();
    (*bs).ainode = Some(AINode_Battle_Chase);
}

/*
==================
AINode_Battle_Chase
==================
*/
#[no_mangle]
pub unsafe extern "C" fn AINode_Battle_Chase(bs: *mut bot_state_t) -> c_int {
    let mut goal: bot_goal_t = core::mem::zeroed();
    let mut target: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut moveresult: bot_moveresult_t = core::mem::zeroed();
    let range: f32;

    if BotIsObserver(bs) != 0 {
        AIEnter_Observer(bs, s!("battle chase: observer"));
        return qfalse as c_int;
    }
    //if in the intermission
    if BotIntermission(bs) != 0 {
        AIEnter_Intermission(bs, s!("battle chase: intermission"));
        return qfalse as c_int;
    }
    //respawn if dead
    if BotIsDead(bs) != 0 {
        AIEnter_Respawn(bs, s!("battle chase: bot dead"));
        return qfalse as c_int;
    }
    //if no enemy
    if (*bs).enemy < 0 {
        AIEnter_Seek_LTG(bs, s!("battle chase: no enemy"));
        return qfalse as c_int;
    }
    //if the enemy is visible
    if BotEntityVisible((*bs).entitynum, (*bs).eye.as_mut_ptr(), (*bs).viewangles.as_mut_ptr(), 360.0, (*bs).enemy) != 0.0 {
        AIEnter_Battle_Fight(bs, s!("battle chase"));
        return qfalse as c_int;
    }
    //if there is another enemy
    if BotFindEnemy(bs, -1) != 0 {
        AIEnter_Battle_Fight(bs, s!("battle chase: better enemy"));
        return qfalse as c_int;
    }
    //there is no last enemy area
    if (*bs).lastenemyareanum == 0 {
        AIEnter_Seek_LTG(bs, s!("battle chase: no enemy area"));
        return qfalse as c_int;
    }
    //
    set_tfl(bs);
    //
    if BotCanAndWantsToRocketJump(bs) != 0 {
        (*bs).tfl |= TFL_ROCKETJUMP;
    }
    //map specific code
    BotMapScripts(bs);
    //create the chase goal
    goal.entitynum = (*bs).enemy;
    goal.areanum = (*bs).lastenemyareanum;
    VectorCopy((*bs).lastenemyorigin.as_ptr(), goal.origin.as_mut_ptr());
    VectorSet(goal.mins.as_mut_ptr(), -8.0, -8.0, -8.0);
    VectorSet(goal.maxs.as_mut_ptr(), 8.0, 8.0, 8.0);
    //if the last seen enemy spot is reached the enemy could not be found
    if trap_BotTouchingGoal((*bs).origin.as_mut_ptr(), &mut goal as *mut bot_goal_t as *mut c_void) != 0 {
        (*bs).chase_time = 0.0;
    }
    //if there's no chase time left
    if (*bs).chase_time == 0.0 || (*bs).chase_time < FloatTime() - 10.0 {
        AIEnter_Seek_LTG(bs, s!("battle chase: time out"));
        return qfalse as c_int;
    }
    //check for nearby goals periodicly
    if (*bs).check_time < FloatTime() {
        (*bs).check_time = FloatTime() + 1.0;
        range = 150.0;
        //
        if BotNearbyGoal(bs, (*bs).tfl, &mut goal, range) != 0 {
            //the bot gets 5 seconds to pick up the nearby goal item
            (*bs).nbg_time = (FloatTime() as f64 + 0.1 * range as f64 + 1.0) as f32;
            trap_BotResetLastAvoidReach((*bs).ms);
            AIEnter_Battle_NBG(bs, s!("battle chase: nbg"));
            return qfalse as c_int;
        }
    }
    //
    BotUpdateBattleInventory(bs, (*bs).enemy);
    //initialize the movement state
    BotSetupForMovement(bs);
    //move towards the goal
    trap_BotMoveToGoal(
        &mut moveresult as *mut bot_moveresult_t as *mut c_void,
        (*bs).ms,
        &mut goal as *mut bot_goal_t as *mut c_void,
        (*bs).tfl,
    );
    //if the movement failed
    if moveresult.failure != 0 {
        //reset the avoid reach, otherwise bot is stuck in current area
        trap_BotResetAvoidReach((*bs).ms);
        //BotAI_Print(PRT_MESSAGE, "movement failure %d\n", moveresult.traveltype);
        (*bs).ltg_time = 0.0;
    }
    //
    BotAIBlocked(bs, &mut moveresult, qfalse as c_int);
    //
    if moveresult.flags & (MOVERESULT_MOVEMENTVIEWSET | MOVERESULT_MOVEMENTVIEW | MOVERESULT_SWIMVIEW) != 0 {
        VectorCopy(moveresult.ideal_viewangles.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
    } else if (*bs).flags & BFL_IDEALVIEWSET == 0 {
        if (*bs).chase_time > FloatTime() - 2.0 {
            BotAimAtEnemy(bs);
        } else {
            if trap_BotMovementViewTarget(
                (*bs).ms,
                &mut goal as *mut bot_goal_t as *mut c_void,
                (*bs).tfl,
                300.0,
                target.as_mut_ptr(),
            ) != 0
            {
                VectorSubtract(target.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
                vectoangles(dir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
            } else {
                vectoangles(moveresult.movedir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
            }
        }
        (*bs).ideal_viewangles[2] *= 0.5;
    }
    //if the weapon is used for the bot movement
    if moveresult.flags & MOVERESULT_MOVEMENTWEAPON != 0 {
        (*bs).weaponnum = moveresult.weapon;
    }
    //if the bot is in the area the enemy was last seen in
    if (*bs).areanum == (*bs).lastenemyareanum {
        (*bs).chase_time = 0.0;
    }
    //if the bot wants to retreat (the bot could have been damage during the chase)
    if BotWantsToRetreat(bs) != 0 {
        AIEnter_Battle_Retreat(bs, s!("battle chase: wants to retreat"));
        return qtrue as c_int;
    }
    qtrue as c_int
}

/*
==================
AIEnter_Battle_Retreat
==================
*/
#[no_mangle]
pub unsafe extern "C" fn AIEnter_Battle_Retreat(bs: *mut bot_state_t, s: *mut c_char) {
    BotRecordNodeSwitch(bs, s!("battle retreat"), s!(""), s);
    (*bs).ainode = Some(AINode_Battle_Retreat);
}

/*
==================
AINode_Battle_Retreat
==================
*/
#[no_mangle]
pub unsafe extern "C" fn AINode_Battle_Retreat(bs: *mut bot_state_t) -> c_int {
    let mut goal: bot_goal_t = core::mem::zeroed();
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let mut moveresult: bot_moveresult_t = core::mem::zeroed();
    let mut target: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let attack_skill: f32;
    let mut range: f32;

    if BotIsObserver(bs) != 0 {
        AIEnter_Observer(bs, s!("battle retreat: observer"));
        return qfalse as c_int;
    }
    //if in the intermission
    if BotIntermission(bs) != 0 {
        AIEnter_Intermission(bs, s!("battle retreat: intermission"));
        return qfalse as c_int;
    }
    //respawn if dead
    if BotIsDead(bs) != 0 {
        AIEnter_Respawn(bs, s!("battle retreat: bot dead"));
        return qfalse as c_int;
    }
    //if no enemy
    if (*bs).enemy < 0 {
        AIEnter_Seek_LTG(bs, s!("battle retreat: no enemy"));
        return qfalse as c_int;
    }
    //
    BotEntityInfo((*bs).enemy, &mut entinfo);
    if EntityIsDead(&mut entinfo) != 0 {
        AIEnter_Seek_LTG(bs, s!("battle retreat: enemy dead"));
        return qfalse as c_int;
    }
    //if there is another better enemy
    if BotFindEnemy(bs, (*bs).enemy) != 0 {}
    //
    set_tfl(bs);
    //map specific code
    BotMapScripts(bs);
    //update the attack inventory values
    BotUpdateBattleInventory(bs, (*bs).enemy);
    //if the bot doesn't want to retreat anymore... probably picked up some nice items
    if BotWantsToChase(bs) != 0 {
        //empty the goal stack, when chasing, only the enemy is the goal
        trap_BotEmptyGoalStack((*bs).gs);
        //go chase the enemy
        AIEnter_Battle_Chase(bs, s!("battle retreat: wants to chase"));
        return qfalse as c_int;
    }
    //update the last time the enemy was visible
    if BotEntityVisible((*bs).entitynum, (*bs).eye.as_mut_ptr(), (*bs).viewangles.as_mut_ptr(), 360.0, (*bs).enemy) != 0.0 {
        (*bs).enemyvisible_time = FloatTime();
        VectorCopy(entinfo.origin.as_ptr(), target.as_mut_ptr());
        // if not a player enemy, if attacking an obelisk
        obelisk_target(bs, &mut target);
        //update the reachability area and origin if possible
        let areanum = BotPointAreaNum(target.as_mut_ptr());
        if areanum != 0 && trap_AAS_AreaReachability(areanum) != 0 {
            VectorCopy(target.as_ptr(), (*bs).lastenemyorigin.as_mut_ptr());
            (*bs).lastenemyareanum = areanum;
        }
    }
    //if the enemy is NOT visible for 4 seconds
    if (*bs).enemyvisible_time < FloatTime() - 4.0 {
        AIEnter_Seek_LTG(bs, s!("battle retreat: lost enemy"));
        return qfalse as c_int;
    }
    //else if the enemy is NOT visible
    else if (*bs).enemyvisible_time < FloatTime() {
        //if there is another enemy
        if BotFindEnemy(bs, -1) != 0 {
            AIEnter_Battle_Fight(bs, s!("battle retreat: another enemy"));
            return qfalse as c_int;
        }
    }
    //
    BotTeamGoals(bs, qtrue as c_int);
    //use holdable items
    BotBattleUseItems(bs);
    //get the current long term goal while retreating
    if BotLongTermGoal(bs, (*bs).tfl, qtrue as c_int, &mut goal) == 0 {
        AIEnter_Battle_SuicidalFight(bs, s!("battle retreat: no way out"));
        return qfalse as c_int;
    }
    //check for nearby goals periodicly
    if (*bs).check_time < FloatTime() {
        (*bs).check_time = FloatTime() + 1.0;
        range = 150.0;
        // #ifdef CTF
        if gametype == GT_CTF {
            //if carrying a flag the bot shouldn't be distracted too much
            if BotCTFCarryingFlag(bs) != 0 {
                range = 50.0;
            }
        } else {
            #[cfg(missionpack)]
            {
                if gametype == GT_1FCTF {
                    if Bot1FCTFCarryingFlag(bs) != 0 {
                        range = 50.0;
                    }
                } else if gametype == GT_HARVESTER {
                    if BotHarvesterCarryingCubes(bs) != 0 {
                        range = 80.0;
                    }
                }
            }
        }
        //
        if BotNearbyGoal(bs, (*bs).tfl, &mut goal, range) != 0 {
            trap_BotResetLastAvoidReach((*bs).ms);
            //time the bot gets to pick up the nearby goal item
            (*bs).nbg_time = FloatTime() + range / 100.0 + 1.0;
            AIEnter_Battle_NBG(bs, s!("battle retreat: nbg"));
            return qfalse as c_int;
        }
    }
    //initialize the movement state
    BotSetupForMovement(bs);
    //move towards the goal
    trap_BotMoveToGoal(
        &mut moveresult as *mut bot_moveresult_t as *mut c_void,
        (*bs).ms,
        &mut goal as *mut bot_goal_t as *mut c_void,
        (*bs).tfl,
    );
    //if the movement failed
    if moveresult.failure != 0 {
        //reset the avoid reach, otherwise bot is stuck in current area
        trap_BotResetAvoidReach((*bs).ms);
        //BotAI_Print(PRT_MESSAGE, "movement failure %d\n", moveresult.traveltype);
        (*bs).ltg_time = 0.0;
    }
    //
    BotAIBlocked(bs, &mut moveresult, qfalse as c_int);
    //choose the best weapon to fight with
    BotChooseWeapon(bs);
    //if the view is fixed for the movement
    if moveresult.flags & (MOVERESULT_MOVEMENTVIEW | MOVERESULT_SWIMVIEW) != 0 {
        VectorCopy(moveresult.ideal_viewangles.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
    } else if moveresult.flags & MOVERESULT_MOVEMENTVIEWSET == 0 && (*bs).flags & BFL_IDEALVIEWSET == 0 {
        attack_skill = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_ATTACK_SKILL, 0.0, 1.0);
        //if the bot is skilled anough
        if attack_skill as f64 > 0.3 {
            BotAimAtEnemy(bs);
        } else {
            if trap_BotMovementViewTarget(
                (*bs).ms,
                &mut goal as *mut bot_goal_t as *mut c_void,
                (*bs).tfl,
                300.0,
                target.as_mut_ptr(),
            ) != 0
            {
                VectorSubtract(target.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
                vectoangles(dir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
            } else {
                vectoangles(moveresult.movedir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
            }
            (*bs).ideal_viewangles[2] *= 0.5;
        }
    }
    //if the weapon is used for the bot movement
    if moveresult.flags & MOVERESULT_MOVEMENTWEAPON != 0 {
        (*bs).weaponnum = moveresult.weapon;
    }
    //attack the enemy if possible
    BotCheckAttack(bs);
    //
    qtrue as c_int
}

/*
==================
AIEnter_Battle_NBG
==================
*/
#[no_mangle]
pub unsafe extern "C" fn AIEnter_Battle_NBG(bs: *mut bot_state_t, s: *mut c_char) {
    BotRecordNodeSwitch(bs, s!("battle NBG"), s!(""), s);
    (*bs).ainode = Some(AINode_Battle_NBG);
}

/*
==================
AINode_Battle_NBG
==================
*/
#[no_mangle]
pub unsafe extern "C" fn AINode_Battle_NBG(bs: *mut bot_state_t) -> c_int {
    let mut goal: bot_goal_t = core::mem::zeroed();
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let mut moveresult: bot_moveresult_t = core::mem::zeroed();
    let attack_skill: f32;
    let mut target: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];

    if BotIsObserver(bs) != 0 {
        AIEnter_Observer(bs, s!("battle nbg: observer"));
        return qfalse as c_int;
    }
    //if in the intermission
    if BotIntermission(bs) != 0 {
        AIEnter_Intermission(bs, s!("battle nbg: intermission"));
        return qfalse as c_int;
    }
    //respawn if dead
    if BotIsDead(bs) != 0 {
        AIEnter_Respawn(bs, s!("battle nbg: bot dead"));
        return qfalse as c_int;
    }
    //if no enemy
    if (*bs).enemy < 0 {
        AIEnter_Seek_NBG(bs, s!("battle nbg: no enemy"));
        return qfalse as c_int;
    }
    //
    BotEntityInfo((*bs).enemy, &mut entinfo);
    if EntityIsDead(&mut entinfo) != 0 {
        AIEnter_Seek_NBG(bs, s!("battle nbg: enemy dead"));
        return qfalse as c_int;
    }
    //
    set_tfl(bs);
    //
    if BotCanAndWantsToRocketJump(bs) != 0 {
        (*bs).tfl |= TFL_ROCKETJUMP;
    }
    //map specific code
    BotMapScripts(bs);
    //update the last time the enemy was visible
    if BotEntityVisible((*bs).entitynum, (*bs).eye.as_mut_ptr(), (*bs).viewangles.as_mut_ptr(), 360.0, (*bs).enemy) != 0.0 {
        (*bs).enemyvisible_time = FloatTime();
        VectorCopy(entinfo.origin.as_ptr(), target.as_mut_ptr());
        // if not a player enemy, if attacking an obelisk
        obelisk_target(bs, &mut target);
        //update the reachability area and origin if possible
        let areanum = BotPointAreaNum(target.as_mut_ptr());
        if areanum != 0 && trap_AAS_AreaReachability(areanum) != 0 {
            VectorCopy(target.as_ptr(), (*bs).lastenemyorigin.as_mut_ptr());
            (*bs).lastenemyareanum = areanum;
        }
    }
    //if the bot has no goal or touches the current goal
    if trap_BotGetTopGoal((*bs).gs, &mut goal as *mut bot_goal_t as *mut c_void) == 0 {
        (*bs).nbg_time = 0.0;
    } else if BotReachedGoal(bs, &mut goal) != 0 {
        (*bs).nbg_time = 0.0;
    }
    //
    if (*bs).nbg_time < FloatTime() {
        //pop the current goal from the stack
        trap_BotPopGoal((*bs).gs);
        //if the bot still has a goal
        if trap_BotGetTopGoal((*bs).gs, &mut goal as *mut bot_goal_t as *mut c_void) != 0 {
            AIEnter_Battle_Retreat(bs, s!("battle nbg: time out"));
        } else {
            AIEnter_Battle_Fight(bs, s!("battle nbg: time out"));
        }
        //
        return qfalse as c_int;
    }
    //initialize the movement state
    BotSetupForMovement(bs);
    //move towards the goal
    trap_BotMoveToGoal(
        &mut moveresult as *mut bot_moveresult_t as *mut c_void,
        (*bs).ms,
        &mut goal as *mut bot_goal_t as *mut c_void,
        (*bs).tfl,
    );
    //if the movement failed
    if moveresult.failure != 0 {
        //reset the avoid reach, otherwise bot is stuck in current area
        trap_BotResetAvoidReach((*bs).ms);
        //BotAI_Print(PRT_MESSAGE, "movement failure %d\n", moveresult.traveltype);
        (*bs).nbg_time = 0.0;
    }
    //
    BotAIBlocked(bs, &mut moveresult, qfalse as c_int);
    //update the attack inventory values
    BotUpdateBattleInventory(bs, (*bs).enemy);
    //choose the best weapon to fight with
    BotChooseWeapon(bs);
    //if the view is fixed for the movement
    if moveresult.flags & (MOVERESULT_MOVEMENTVIEW | MOVERESULT_SWIMVIEW) != 0 {
        VectorCopy(moveresult.ideal_viewangles.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
    } else if moveresult.flags & MOVERESULT_MOVEMENTVIEWSET == 0 && (*bs).flags & BFL_IDEALVIEWSET == 0 {
        attack_skill = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_ATTACK_SKILL, 0.0, 1.0);
        //if the bot is skilled anough and the enemy is visible
        if attack_skill as f64 > 0.3 {
            //&& BotEntityVisible(bs->entitynum, bs->eye, bs->viewangles, 360, bs->enemy)
            BotAimAtEnemy(bs);
        } else {
            if trap_BotMovementViewTarget(
                (*bs).ms,
                &mut goal as *mut bot_goal_t as *mut c_void,
                (*bs).tfl,
                300.0,
                target.as_mut_ptr(),
            ) != 0
            {
                VectorSubtract(target.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
                vectoangles(dir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
            } else {
                vectoangles(moveresult.movedir.as_ptr(), (*bs).ideal_viewangles.as_mut_ptr());
            }
            (*bs).ideal_viewangles[2] *= 0.5;
        }
    }
    //if the weapon is used for the bot movement
    if moveresult.flags & MOVERESULT_MOVEMENTWEAPON != 0 {
        (*bs).weaponnum = moveresult.weapon;
    }
    //attack the enemy if possible
    BotCheckAttack(bs);
    //
    qtrue as c_int
}
