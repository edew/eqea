//! ai_cmd.c: the team orders and questions a bot understands in chat
//! (help, accompany, defend, camp, patrol, get the flag, rush the base,
//! team leadership, check points, "where are you", ...), matched with the
//! botlib's match templates (trap_BotFindMatch, trap_BotMatchVariable),
//! and the bot's reactions: its team goal, and its answers in chat.
//!
//! BotPrintTeamGoal is only compiled into the C with DEBUG, which the
//! module's build does not define: it is not here either.
//!
//! Found in the C:
//! - BotMatch_StartTeamLeaderShip writes the terminator at
//!   teamleader[sizeof(teamleader)], one past the array: GCC stores the
//!   zero byte in the next field, the low byte of askteamleader_time. Here
//!   the same byte is written through a byte pointer into the bot state,
//!   so the effect is the C's.
//! - BotMatch_LeadTheWay answers "whereareyou" with netname, which is
//!   never set when the bot is asked to lead itself (ST_SOMEONE with the
//!   bot's own name): the C sends whatever was on the stack. Here netname
//!   starts empty.
//! - BotMatch_HelpAccompany, asked to help or accompany someone else whom
//!   it cannot find (or whose position it does not know), looks up the
//!   client to talk to with ClientFromName(netname), and netname is only
//!   set when the bot was asked for the sender itself: the C looks up
//!   whatever was on the stack. Here netname starts empty. The client
//!   found goes to trap_BotEnterChat with CHAT_TEAM, which does not use it.
//! - BotNearestVisibleItem looks up the name of tmpgoal.number even when
//!   the first trap_BotGetLevelItemGoal found nothing and left tmpgoal
//!   unset. Here tmpgoal starts zeroed: goal number 0 is no level item, so
//!   the name is empty, as it is for any number that is no level item.
//! - BotMatch_CheckPoint dereferences the check point BotCreateWayPoint
//!   returns, which is NULL when the waypoints are used up (the C
//!   crashes). Here the message is ignored then.
//! - BotMatch_LeadTheWay checks bs->teamgoal.entitynum where it means
//!   lead_teamgoal; BotMatch_AttackEnemyBase in CTF calls BotMatch_GetFlag
//!   and then goes on as for the other game types; ST_1FCTFGOTFLAG is
//!   65535, so in one flag CTF every CTF message matches. Kept.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/// a string literal for the `char *` arguments
macro_rules! s {
    ($s:literal) => {
        c!($s) as *mut c_char
    };
}

// ui/menudef.h
const VOICECHAT_YES: *const c_char = c!("yes"); // yes, affirmative, etc.
const VOICECHAT_TAUNT: *const c_char = c!("taunt"); // I want to taunt you

/*
==================
BotGetItemTeamGoal

FIXME: add stuff like "upper rocket launcher"
"the rl near the railgun", "lower grenade launcher" etc.
==================
*/
pub unsafe extern "C-unwind" fn BotGetItemTeamGoal(goalname: *mut c_char, goal: *mut bot_goal_t) -> c_int {
    let mut i: c_int;

    if strlen(goalname) == 0 {
        return qfalse as c_int;
    }
    i = -1;
    loop {
        i = trap_BotGetLevelItemGoal(i, cs(goalname), &mut *goal);
        if i > 0 {
            //do NOT defend dropped items
            if (*goal).flags & GFL_DROPPED == 0 {
                return qtrue as c_int;
            }
        }
        if i <= 0 {
            break;
        }
    }
    qfalse as c_int
}

/*
==================
BotGetMessageTeamGoal
==================
*/
pub unsafe fn BotGetMessageTeamGoal(
    bs: *mut bot_state_t,
    goalname: *mut c_char,
    goal: *mut bot_goal_t,
    g: &mut Game,
) -> c_int {
    if BotGetItemTeamGoal(goalname, goal) != 0 {
        return qtrue as c_int;
    }

    let cp = BotFindWayPoint((*bs).checkpoints, goalname, g);
    if cp.is_some() {
        *goal = waypoint(cp, g).goal;
        return qtrue as c_int;
    }
    qfalse as c_int
}

/*
==================
BotGetTime
==================
*/
pub unsafe fn BotGetTime(match_: *mut bot_match_t, g: &mut Game) -> f32 {
    let mut timematch: bot_match_t = core::mem::zeroed();
    let mut timestring = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let t: f32;

    //if the matched string has a time
    if (*match_).subtype & ST_TIME != 0 {
        //get the time string
        trap_BotMatchVariable(&mut *match_, TIME, &mut timestring);
        //match it to find out if the time is in seconds or minutes
        if trap_BotFindMatch(cs(timestring.as_mut_ptr()), &mut timematch, MTCONTEXT_TIME as c_ulong) != 0 {
            if timematch.type_ == MSG_FOREVER {
                t = 99999999.0;
            } else if timematch.type_ == MSG_FORAWHILE {
                t = (10 * 60) as f32; // 10 minutes
            } else if timematch.type_ == MSG_FORALONGTIME {
                t = (30 * 60) as f32; // 30 minutes
            } else {
                trap_BotMatchVariable(&mut timematch, TIME, &mut timestring);
                if timematch.type_ == MSG_MINUTES {
                    t = atof(timestring.as_ptr()) * 60.0;
                } else if timematch.type_ == MSG_SECONDS {
                    t = atof(timestring.as_ptr());
                } else {
                    t = 0.0;
                }
            }
            //if there's a valid time
            if t > 0.0 {
                return FloatTime(g) + t;
            }
        }
    }
    0.0
}

/*
==================
FindClientByName
==================
*/
pub unsafe fn FindClientByName(name: *mut c_char, g: &mut Game) -> c_int {
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];

    if g.ai.FindClientByName_maxclients == 0 {
        g.ai.FindClientByName_maxclients = trap_Cvar_VariableIntegerValue(c"sv_maxclients");
    }
    for i in 0..MAX_CLIENTS {
        if i >= g.ai.FindClientByName_maxclients {
            break;
        }
        ClientName(i, buf.as_mut_ptr(), buf.len() as c_int);
        if Q_stricmp(buf.as_ptr(), name) == 0 {
            return i;
        }
    }
    for i in 0..MAX_CLIENTS {
        if i >= g.ai.FindClientByName_maxclients {
            break;
        }
        ClientName(i, buf.as_mut_ptr(), buf.len() as c_int);
        if !stristr(buf.as_mut_ptr(), name).is_null() {
            return i;
        }
    }
    -1
}

/*
==================
FindEnemyByName
==================
*/
pub unsafe fn FindEnemyByName(bs: *mut bot_state_t, name: *mut c_char, g: &mut Game) -> c_int {
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];

    if g.ai.FindEnemyByName_maxclients == 0 {
        g.ai.FindEnemyByName_maxclients = trap_Cvar_VariableIntegerValue(c"sv_maxclients");
    }
    for i in 0..MAX_CLIENTS {
        if i >= g.ai.FindEnemyByName_maxclients {
            break;
        }
        if BotSameTeam(bs, i, g) != 0 {
            continue;
        }
        ClientName(i, buf.as_mut_ptr(), buf.len() as c_int);
        if Q_stricmp(buf.as_ptr(), name) == 0 {
            return i;
        }
    }
    for i in 0..MAX_CLIENTS {
        if i >= g.ai.FindEnemyByName_maxclients {
            break;
        }
        if BotSameTeam(bs, i, g) != 0 {
            continue;
        }
        ClientName(i, buf.as_mut_ptr(), buf.len() as c_int);
        if !stristr(buf.as_mut_ptr(), name).is_null() {
            return i;
        }
    }
    -1
}

/*
==================
NumPlayersOnSameTeam
==================
*/
pub unsafe fn NumPlayersOnSameTeam(bs: *mut bot_state_t, g: &mut Game) -> c_int {
    let mut num: c_int;
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];

    if g.ai.NumPlayersOnSameTeam_maxclients == 0 {
        g.ai.NumPlayersOnSameTeam_maxclients = trap_Cvar_VariableIntegerValue(c"sv_maxclients");
    }

    num = 0;
    for i in 0..MAX_CLIENTS {
        if i >= g.ai.NumPlayersOnSameTeam_maxclients {
            break;
        }
        trap_GetConfigstring(CS_PLAYERS + i, &mut buf);
        if strlen(buf.as_ptr()) != 0 {
            if BotSameTeam(bs, i + 1, g) != 0 {
                num += 1;
            }
        }
    }
    num
}

/*
==================
TeamPlayIsOn
==================
*/
pub unsafe fn BotGetPatrolWaypoints(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) -> c_int {
    let mut keyarea = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut patrolflags: c_int;
    let mut wp: Idx;
    let mut newwp: Idx;
    let mut newpatrolpoints: Idx;
    let mut keyareamatch: bot_match_t = core::mem::zeroed();
    let mut goal: bot_goal_t = core::mem::zeroed();

    newpatrolpoints = Idx::NONE;
    patrolflags = 0;
    //
    trap_BotMatchVariable(&mut *match_, KEYAREA, &mut keyarea);
    //
    loop {
        if trap_BotFindMatch(cs(keyarea.as_mut_ptr()), &mut keyareamatch, MTCONTEXT_PATROLKEYAREA as c_ulong) == 0 {
            trap_EA_SayTeam((*bs).client, cs(s!("what do you say?")));
            BotFreeWaypoints(newpatrolpoints, g);
            (*bs).patrolpoints = Idx::NONE;
            return qfalse as c_int;
        }
        trap_BotMatchVariable(&mut keyareamatch, KEYAREA, &mut keyarea);
        if BotGetMessageTeamGoal(bs, keyarea.as_mut_ptr(), &mut goal, g) == 0 {
            //BotAI_BotInitialChat(bs, "cannotfind", keyarea, NULL);
            //trap_BotEnterChat(bs->cs, 0, CHAT_TEAM);
            BotFreeWaypoints(newpatrolpoints, g);
            (*bs).patrolpoints = Idx::NONE;
            return qfalse as c_int;
        }
        //create a new waypoint
        newwp = BotCreateWayPoint(keyarea.as_mut_ptr(), goal.origin.as_mut_ptr(), goal.areanum, g);
        if newwp.is_none() {
            break;
        }
        //add the waypoint to the patrol points
        waypoint(newwp, g).next = Idx::NONE;
        wp = newpatrolpoints;
        while wp.is_some() && waypoint(wp, g).next.is_some() {
            wp = waypoint(wp, g).next;
        }
        if wp.is_none() {
            newpatrolpoints = newwp;
            waypoint(newwp, g).prev = Idx::NONE;
        } else {
            waypoint(wp, g).next = newwp;
            waypoint(newwp, g).prev = wp;
        }
        //
        if keyareamatch.subtype & ST_BACK != 0 {
            patrolflags = PATROL_LOOP;
            break;
        } else if keyareamatch.subtype & ST_REVERSE != 0 {
            patrolflags = PATROL_REVERSE;
            break;
        } else if keyareamatch.subtype & ST_MORE != 0 {
            trap_BotMatchVariable(&mut keyareamatch, MORE, &mut keyarea);
        } else {
            break;
        }
    }
    //
    if newpatrolpoints.is_none() || waypoint(newpatrolpoints, g).next.is_none() {
        trap_EA_SayTeam((*bs).client, cs(s!("I need more key points to patrol\n")));
        BotFreeWaypoints(newpatrolpoints, g);
        return qfalse as c_int;
    }
    //
    BotFreeWaypoints((*bs).patrolpoints, g);
    (*bs).patrolpoints = newpatrolpoints;
    //
    (*bs).curpatrolpoint = (*bs).patrolpoints;
    (*bs).patrolflags = patrolflags;
    //
    qtrue as c_int
}

/*
==================
BotAddressedToBot
==================
*/
pub unsafe fn BotAddressedToBot(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) -> c_int {
    let mut addressedto = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut name = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut botname = [0 as c_char; 128];
    let client: c_int;
    let mut addresseematch: bot_match_t = core::mem::zeroed();
    let am = &mut addresseematch as *mut bot_match_t;

    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    client = ClientOnSameTeamFromName(bs, netname.as_mut_ptr(), g);
    if client < 0 {
        return qfalse as c_int;
    }
    //if the message is addressed to someone
    if (*match_).subtype & ST_ADDRESSED != 0 {
        trap_BotMatchVariable(&mut *match_, ADDRESSEE, &mut addressedto);
        //the name of this bot
        ClientName((*bs).client, botname.as_mut_ptr(), 128);
        //
        while trap_BotFindMatch(cs(addressedto.as_mut_ptr()), &mut *am, MTCONTEXT_ADDRESSEE as c_ulong) != 0 {
            if addresseematch.type_ == MSG_EVERYONE {
                return qtrue as c_int;
            } else if addresseematch.type_ == MSG_MULTIPLENAMES {
                trap_BotMatchVariable(&mut *am, TEAMMATE, &mut name);
                if strlen(name.as_ptr()) != 0 {
                    if !stristr(botname.as_mut_ptr(), name.as_mut_ptr()).is_null() {
                        return qtrue as c_int;
                    }
                    if !stristr((*bs).subteam.as_mut_ptr(), name.as_mut_ptr()).is_null() {
                        return qtrue as c_int;
                    }
                }
                trap_BotMatchVariable(&mut *am, MORE, &mut addressedto);
            } else {
                trap_BotMatchVariable(&mut *am, TEAMMATE, &mut name);
                if strlen(name.as_ptr()) != 0 {
                    if !stristr(botname.as_mut_ptr(), name.as_mut_ptr()).is_null() {
                        return qtrue as c_int;
                    }
                    if !stristr((*bs).subteam.as_mut_ptr(), name.as_mut_ptr()).is_null() {
                        return qtrue as c_int;
                    }
                }
                break;
            }
        }
        //Com_sprintf(buf, sizeof(buf), "not addressed to me but %s", addressedto);
        //trap_EA_Say(bs->client, buf);
        return qfalse as c_int;
    } else {
        let mut tellmatch: bot_match_t = core::mem::zeroed();

        tellmatch.type_ = 0;
        //if this message wasn't directed solely to this bot
        if trap_BotFindMatch(cs((*match_).string.as_mut_ptr()), &mut tellmatch, MTCONTEXT_REPLYCHAT as c_ulong) == 0
            || tellmatch.type_ != MSG_CHATTELL
        {
            //make sure not everyone reacts to this message
            if random() > 1.0f32 / NumPlayersOnSameTeam(bs, g).wrapping_sub(1) as f32 {
                return qfalse as c_int;
            }
        }
    }
    qtrue as c_int
}

/*
==================
BotMatch_HelpAccompany
==================
*/
pub unsafe fn BotMatch_HelpAccompany(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut client: c_int;
    let other: c_int;
    let areanum: c_int;
    let mut teammate = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut itemname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut teammatematch: bot_match_t = core::mem::zeroed();
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let m = match_;

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //get the team mate name
    trap_BotMatchVariable(&mut *m, TEAMMATE, &mut teammate);
    //get the client to help
    if trap_BotFindMatch(cs(teammate.as_mut_ptr()), &mut teammatematch, MTCONTEXT_TEAMMATE as c_ulong) != 0
        //if someone asks for him or herself
        && teammatematch.type_ == MSG_ME
    {
        //get the netname
        trap_BotMatchVariable(&mut *m, NETNAME, &mut netname);
        client = ClientFromName(netname.as_mut_ptr(), g);
        other = qfalse as c_int;
    } else {
        //asked for someone else
        client = FindClientByName(teammate.as_mut_ptr(), g);
        //if this is the bot self
        if client == (*bs).client {
            other = qfalse as c_int;
        } else if BotSameTeam(bs, client, g) == 0 {
            //FIXME: say "I don't help the enemy"
            return;
        } else {
            other = qtrue as c_int;
        }
    }
    //if the bot doesn't know who to help (FindClientByName returned -1)
    if client < 0 {
        if other != 0 {
            botai_initial_chat!(g, bs, s!("whois"), teammate.as_mut_ptr(), null_mut::<c_char>());
        } else {
            botai_initial_chat!(g, bs, s!("whois"), netname.as_mut_ptr(), null_mut::<c_char>());
        }
        client = ClientFromName(netname.as_mut_ptr(), g);
        trap_BotEnterChat((*bs).cs, client, CHAT_TELL);
        return;
    }
    //don't help or accompany yourself
    if client == (*bs).client {
        return;
    }
    //
    (*bs).teamgoal.entitynum = -1;
    BotEntityInfo(client, &mut entinfo);
    //if info is valid (in PVS)
    if entinfo.valid != 0 {
        areanum = BotPointAreaNum(entinfo.origin.as_mut_ptr());
        if areanum != 0 {
            // && trap_AAS_AreaReachability(areanum)) {
            (*bs).teamgoal.entitynum = client;
            (*bs).teamgoal.areanum = areanum;
            VectorCopy(entinfo.origin.as_ptr(), (*bs).teamgoal.origin.as_mut_ptr());
            VectorSet((*bs).teamgoal.mins.as_mut_ptr(), -8.0, -8.0, -8.0);
            VectorSet((*bs).teamgoal.maxs.as_mut_ptr(), 8.0, 8.0, 8.0);
        }
    }
    //if no teamgoal yet
    if (*bs).teamgoal.entitynum < 0 {
        //if near an item
        if (*match_).subtype & ST_NEARITEM != 0 {
            //get the match variable
            trap_BotMatchVariable(&mut *m, ITEM, &mut itemname);
            //
            if BotGetMessageTeamGoal(bs, itemname.as_mut_ptr(), &mut (*bs).teamgoal, g) == 0 {
                //BotAI_BotInitialChat(bs, "cannotfind", itemname, NULL);
                //trap_BotEnterChat(bs->cs, bs->client, CHAT_TEAM);
                return;
            }
        }
    }
    //
    if (*bs).teamgoal.entitynum < 0 {
        if other != 0 {
            botai_initial_chat!(g, bs, s!("whereis"), teammate.as_mut_ptr(), null_mut::<c_char>());
        } else {
            botai_initial_chat!(g, bs, s!("whereareyou"), netname.as_mut_ptr(), null_mut::<c_char>());
        }
        client = ClientFromName(netname.as_mut_ptr(), g);
        trap_BotEnterChat((*bs).cs, client, CHAT_TEAM);
        return;
    }
    //the team mate
    (*bs).teammate = client;
    //
    trap_BotMatchVariable(&mut *m, NETNAME, &mut netname);
    //
    client = ClientFromName(netname.as_mut_ptr(), g);
    //the team mate who ordered
    (*bs).decisionmaker = client;
    (*bs).ordered = qtrue as c_int;
    (*bs).order_time = FloatTime(g);
    //last time the team mate was assumed visible
    (*bs).teammatevisible_time = FloatTime(g);
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //get the team goal time
    (*bs).teamgoal_time = BotGetTime(match_, g);
    //set the ltg type
    if (*match_).type_ == MSG_HELP {
        (*bs).ltgtype = LTG_TEAMHELP;
        if (*bs).teamgoal_time == 0.0 {
            (*bs).teamgoal_time = FloatTime(g) + TEAM_HELP_TIME as f32;
        }
    } else {
        (*bs).ltgtype = LTG_TEAMACCOMPANY;
        if (*bs).teamgoal_time == 0.0 {
            (*bs).teamgoal_time = FloatTime(g) + TEAM_ACCOMPANY_TIME as f32;
        }
        (*bs).formation_dist = (3.5 * 32.0) as f32; //3.5 meter
        (*bs).arrive_time = 0.0;
        //
        BotSetTeamStatus(bs, g);
        // remember last ordered task
        BotRememberLastOrderedTask(bs);
    }
}

/*
==================
BotMatch_DefendKeyArea
==================
*/
pub unsafe fn BotMatch_DefendKeyArea(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut itemname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let client: c_int;
    let m = match_;

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //get the match variable
    trap_BotMatchVariable(&mut *m, KEYAREA, &mut itemname);
    //
    if BotGetMessageTeamGoal(bs, itemname.as_mut_ptr(), &mut (*bs).teamgoal, g) == 0 {
        //BotAI_BotInitialChat(bs, "cannotfind", itemname, NULL);
        //trap_BotEnterChat(bs->cs, bs->client, CHAT_TEAM);
        return;
    }
    //
    trap_BotMatchVariable(&mut *m, NETNAME, &mut netname);
    //
    client = ClientFromName(netname.as_mut_ptr(), g);
    //the team mate who ordered
    (*bs).decisionmaker = client;
    (*bs).ordered = qtrue as c_int;
    (*bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    (*bs).ltgtype = LTG_DEFENDKEYAREA;
    //get the team goal time
    (*bs).teamgoal_time = BotGetTime(match_, g);
    //set the team goal time
    if (*bs).teamgoal_time == 0.0 {
        (*bs).teamgoal_time = FloatTime(g) + TEAM_DEFENDKEYAREA_TIME as f32;
    }
    //away from defending
    (*bs).defendaway_time = 0.0;
    //
    BotSetTeamStatus(bs, g);
    // remember last ordered task
    BotRememberLastOrderedTask(bs);
}

/*
==================
BotMatch_GetItem
==================
*/
pub unsafe fn BotMatch_GetItem(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut itemname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let client: c_int;
    let m = match_;

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //get the match variable
    trap_BotMatchVariable(&mut *m, ITEM, &mut itemname);
    //
    if BotGetMessageTeamGoal(bs, itemname.as_mut_ptr(), &mut (*bs).teamgoal, g) == 0 {
        //BotAI_BotInitialChat(bs, "cannotfind", itemname, NULL);
        //trap_BotEnterChat(bs->cs, bs->client, CHAT_TEAM);
        return;
    }
    trap_BotMatchVariable(&mut *m, NETNAME, &mut netname);
    client = ClientOnSameTeamFromName(bs, netname.as_mut_ptr(), g);
    //
    (*bs).decisionmaker = client;
    (*bs).ordered = qtrue as c_int;
    (*bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    (*bs).ltgtype = LTG_GETITEM;
    //set the team goal time
    (*bs).teamgoal_time = FloatTime(g) + TEAM_GETITEM_TIME as f32;
    //
    BotSetTeamStatus(bs, g);
}

/*
==================
BotMatch_Camp
==================
*/
pub unsafe fn BotMatch_Camp(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut client: c_int;
    let areanum: c_int;
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut itemname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let m = match_;

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //
    trap_BotMatchVariable(&mut *m, NETNAME, &mut netname);
    //asked for someone else
    client = FindClientByName(netname.as_mut_ptr(), g);
    //if there's no valid client with this name
    if client < 0 {
        botai_initial_chat!(g, bs, s!("whois"), netname.as_mut_ptr(), null_mut::<c_char>());
        trap_BotEnterChat((*bs).cs, (*bs).client, CHAT_TEAM);
        return;
    }
    //get the match variable
    trap_BotMatchVariable(&mut *m, KEYAREA, &mut itemname);
    //in CTF it could be the base
    if (*match_).subtype & ST_THERE != 0 {
        //camp at the spot the bot is currently standing
        (*bs).teamgoal.entitynum = (*bs).entitynum;
        (*bs).teamgoal.areanum = (*bs).areanum;
        VectorCopy((*bs).origin.as_ptr(), (*bs).teamgoal.origin.as_mut_ptr());
        VectorSet((*bs).teamgoal.mins.as_mut_ptr(), -8.0, -8.0, -8.0);
        VectorSet((*bs).teamgoal.maxs.as_mut_ptr(), 8.0, 8.0, 8.0);
    } else if (*match_).subtype & ST_HERE != 0 {
        //if this is the bot self
        if client == (*bs).client {
            return;
        }
        //
        (*bs).teamgoal.entitynum = -1;
        BotEntityInfo(client, &mut entinfo);
        //if info is valid (in PVS)
        if entinfo.valid != 0 {
            areanum = BotPointAreaNum(entinfo.origin.as_mut_ptr());
            if areanum != 0 {
                // && trap_AAS_AreaReachability(areanum)) {
                //NOTE: just assume the bot knows where the person is
                //if (BotEntityVisible(bs->entitynum, bs->eye, bs->viewangles, 360, client)) {
                (*bs).teamgoal.entitynum = client;
                (*bs).teamgoal.areanum = areanum;
                VectorCopy(entinfo.origin.as_ptr(), (*bs).teamgoal.origin.as_mut_ptr());
                VectorSet((*bs).teamgoal.mins.as_mut_ptr(), -8.0, -8.0, -8.0);
                VectorSet((*bs).teamgoal.maxs.as_mut_ptr(), 8.0, 8.0, 8.0);
                //}
            }
        }
        //if the other is not visible
        if (*bs).teamgoal.entitynum < 0 {
            botai_initial_chat!(g, bs, s!("whereareyou"), netname.as_mut_ptr(), null_mut::<c_char>());
            client = ClientFromName(netname.as_mut_ptr(), g);
            trap_BotEnterChat((*bs).cs, client, CHAT_TELL);
            return;
        }
    } else if BotGetMessageTeamGoal(bs, itemname.as_mut_ptr(), &mut (*bs).teamgoal, g) == 0 {
        //BotAI_BotInitialChat(bs, "cannotfind", itemname, NULL);
        //client = ClientFromName(netname);
        //trap_BotEnterChat(bs->cs, client, CHAT_TELL);
        return;
    }
    //
    (*bs).decisionmaker = client;
    (*bs).ordered = qtrue as c_int;
    (*bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    (*bs).ltgtype = LTG_CAMPORDER;
    //get the team goal time
    (*bs).teamgoal_time = BotGetTime(match_, g);
    //set the team goal time
    if (*bs).teamgoal_time == 0.0 {
        (*bs).teamgoal_time = FloatTime(g) + TEAM_CAMP_TIME as f32;
    }
    //not arrived yet
    (*bs).arrive_time = 0.0;
    //
    BotSetTeamStatus(bs, g);
    // remember last ordered task
    BotRememberLastOrderedTask(bs);
}

/*
==================
BotMatch_Patrol
==================
*/
pub unsafe fn BotMatch_Patrol(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let client: c_int;

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //get the patrol waypoints
    if BotGetPatrolWaypoints(bs, match_, g) == 0 {
        return;
    }
    //
    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    //
    client = FindClientByName(netname.as_mut_ptr(), g);
    //
    (*bs).decisionmaker = client;
    (*bs).ordered = qtrue as c_int;
    (*bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    (*bs).ltgtype = LTG_PATROL;
    //get the team goal time
    (*bs).teamgoal_time = BotGetTime(match_, g);
    //set the team goal time if not set already
    if (*bs).teamgoal_time == 0.0 {
        (*bs).teamgoal_time = FloatTime(g) + TEAM_PATROL_TIME as f32;
    }
    //
    BotSetTeamStatus(bs, g);
    // remember last ordered task
    BotRememberLastOrderedTask(bs);
}

/*
==================
BotMatch_GetFlag
==================
*/
pub unsafe fn BotMatch_GetFlag(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let client: c_int;

    if g.ai.gametype == GT_CTF {
        if g.ai.ctf_redflag.areanum == 0 || g.ai.ctf_blueflag.areanum == 0 {
            return;
        }
    } else {
        #[cfg(missionpack)]
        if g.ai.gametype == GT_1FCTF {
            if g.ai.ctf_neutralflag.areanum == 0 || g.ai.ctf_redflag.areanum == 0 || g.ai.ctf_blueflag.areanum == 0 {
                return;
            }
        } else {
            return;
        }
        #[cfg(not(missionpack))]
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //
    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    //
    client = FindClientByName(netname.as_mut_ptr(), g);
    //
    (*bs).decisionmaker = client;
    (*bs).ordered = qtrue as c_int;
    (*bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    (*bs).ltgtype = LTG_GETFLAG;
    //set the team goal time
    (*bs).teamgoal_time = FloatTime(g) + CTF_GETFLAG_TIME as f32;
    // get an alternate route in ctf
    if g.ai.gametype == GT_CTF {
        //get an alternative route goal towards the enemy base
        BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs), g);
    }
    //
    BotSetTeamStatus(bs, g);
    // remember last ordered task
    BotRememberLastOrderedTask(bs);
}

/*
==================
BotMatch_AttackEnemyBase
==================
*/
#[cfg_attr(not(missionpack), allow(dead_code))] // used by MISSIONPACK code only
pub unsafe fn BotMatch_AttackEnemyBase(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let client: c_int;

    if g.ai.gametype == GT_CTF {
        BotMatch_GetFlag(bs, match_, g);
    } else {
        #[cfg(missionpack)]
        if g.ai.gametype == GT_1FCTF || g.ai.gametype == GT_OBELISK || g.ai.gametype == GT_HARVESTER {
            if g.ai.redobelisk.areanum == 0 || g.ai.blueobelisk.areanum == 0 {
                return;
            }
        } else {
            return;
        }
        #[cfg(not(missionpack))]
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //
    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    //
    client = FindClientByName(netname.as_mut_ptr(), g);
    //
    (*bs).decisionmaker = client;
    (*bs).ordered = qtrue as c_int;
    (*bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    (*bs).ltgtype = LTG_ATTACKENEMYBASE;
    //set the team goal time
    (*bs).teamgoal_time = FloatTime(g) + TEAM_ATTACKENEMYBASE_TIME as f32;
    (*bs).attackaway_time = 0.0;
    //
    BotSetTeamStatus(bs, g);
    // remember last ordered task
    BotRememberLastOrderedTask(bs);
}

/*
==================
BotMatch_Harvest
==================
*/
#[cfg(missionpack)]
pub unsafe fn BotMatch_Harvest(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let client: c_int;

    if g.ai.gametype == GT_HARVESTER {
        if g.ai.neutralobelisk.areanum == 0 || g.ai.redobelisk.areanum == 0 || g.ai.blueobelisk.areanum == 0 {
            return;
        }
    } else {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //
    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    //
    client = FindClientByName(netname.as_mut_ptr(), g);
    //
    (*bs).decisionmaker = client;
    (*bs).ordered = qtrue as c_int;
    (*bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    (*bs).ltgtype = LTG_HARVEST;
    //set the team goal time
    (*bs).teamgoal_time = FloatTime(g) + TEAM_HARVEST_TIME as f32;
    (*bs).harvestaway_time = 0.0;
    //
    BotSetTeamStatus(bs, g);
    // remember last ordered task
    BotRememberLastOrderedTask(bs);
}

/*
==================
BotMatch_RushBase
==================
*/
pub unsafe fn BotMatch_RushBase(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let client: c_int;

    if g.ai.gametype == GT_CTF {
        if g.ai.ctf_redflag.areanum == 0 || g.ai.ctf_blueflag.areanum == 0 {
            return;
        }
    } else {
        #[cfg(missionpack)]
        if g.ai.gametype == GT_1FCTF || g.ai.gametype == GT_HARVESTER {
            if g.ai.redobelisk.areanum == 0 || g.ai.blueobelisk.areanum == 0 {
                return;
            }
        } else {
            return;
        }
        #[cfg(not(missionpack))]
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //
    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    //
    client = FindClientByName(netname.as_mut_ptr(), g);
    //
    (*bs).decisionmaker = client;
    (*bs).ordered = qtrue as c_int;
    (*bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    (*bs).ltgtype = LTG_RUSHBASE;
    //set the team goal time
    (*bs).teamgoal_time = FloatTime(g) + CTF_RUSHBASE_TIME as f32;
    (*bs).rushbaseaway_time = 0.0;
    //
    BotSetTeamStatus(bs, g);
}

/*
==================
BotMatch_TaskPreference
==================
*/
pub unsafe fn BotMatch_TaskPreference(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_NETNAME as usize];
    let mut teammatename = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let teammate: c_int;
    let mut preference: c_int;

    ClientName((*bs).client, netname.as_mut_ptr(), netname.len() as c_int);
    if Q_stricmp(netname.as_ptr(), (*bs).teamleader.as_ptr()) != 0 {
        return;
    }

    trap_BotMatchVariable(&mut *match_, NETNAME, &mut teammatename);
    teammate = ClientFromName(teammatename.as_mut_ptr(), g);
    if teammate < 0 {
        return;
    }

    preference = BotGetTeamMateTaskPreference(bs, teammate, g);
    match (*match_).subtype {
        ST_DEFENDER => {
            preference &= !TEAMTP_ATTACKER;
            preference |= TEAMTP_DEFENDER;
        }
        ST_ATTACKER => {
            preference &= !TEAMTP_DEFENDER;
            preference |= TEAMTP_ATTACKER;
        }
        ST_ROAMER => {
            preference &= !(TEAMTP_ATTACKER | TEAMTP_DEFENDER);
        }
        _ => {}
    }
    BotSetTeamMateTaskPreference(bs, teammate, preference, g);
    //
    EasyClientName(teammate, teammatename.as_mut_ptr(), teammatename.len() as c_int);
    botai_initial_chat!(g, bs, s!("keepinmind"), teammatename.as_mut_ptr(), null_mut::<c_char>());
    trap_BotEnterChat((*bs).cs, teammate, CHAT_TELL);
    BotVoiceChatOnly(bs, teammate, VOICECHAT_YES as *mut c_char);
    trap_EA_Action((*bs).client, ACTION_AFFIRMATIVE);
}

/*
==================
BotMatch_ReturnFlag
==================
*/
pub unsafe fn BotMatch_ReturnFlag(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let client: c_int;

    //if not in CTF mode
    if g.ai.gametype != GT_CTF && !(cfg!(missionpack) && g.ai.gametype == GT_1FCTF) {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //
    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    //
    client = FindClientByName(netname.as_mut_ptr(), g);
    //
    (*bs).decisionmaker = client;
    (*bs).ordered = qtrue as c_int;
    (*bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    (*bs).ltgtype = LTG_RETURNFLAG;
    //set the team goal time
    (*bs).teamgoal_time = FloatTime(g) + CTF_RETURNFLAG_TIME as f32;
    (*bs).rushbaseaway_time = 0.0;
    //
    BotSetTeamStatus(bs, g);
}

/*
==================
BotMatch_JoinSubteam
==================
*/
pub unsafe fn BotMatch_JoinSubteam(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut teammate = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let client: c_int;
    let m = match_;

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //get the sub team name
    trap_BotMatchVariable(&mut *m, TEAMNAME, &mut teammate);
    //set the sub team name
    strncpy((*bs).subteam.as_mut_ptr(), teammate.as_ptr(), 32);
    (*bs).subteam[31] = 0;
    //
    trap_BotMatchVariable(&mut *m, NETNAME, &mut netname);
    botai_initial_chat!(g, bs, s!("joinedteam"), teammate.as_mut_ptr(), null_mut::<c_char>());
    client = ClientFromName(netname.as_mut_ptr(), g);
    trap_BotEnterChat((*bs).cs, client, CHAT_TELL);
}

/*
==================
BotMatch_LeaveSubteam
==================
*/
pub unsafe fn BotMatch_LeaveSubteam(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let client: c_int;

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //
    if strlen((*bs).subteam.as_ptr()) != 0 {
        botai_initial_chat!(g, bs, s!("leftteam"), (*bs).subteam.as_mut_ptr(), null_mut::<c_char>());
        trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
        client = ClientFromName(netname.as_mut_ptr(), g);
        trap_BotEnterChat((*bs).cs, client, CHAT_TELL);
    } //end if
    strcpy((*bs).subteam.as_mut_ptr(), c!(""));
}

/*
==================
BotMatch_LeaveSubteam
==================
*/
pub unsafe fn BotMatch_WhichTeam(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //
    if strlen((*bs).subteam.as_ptr()) != 0 {
        botai_initial_chat!(g, bs, s!("inteam"), (*bs).subteam.as_mut_ptr(), null_mut::<c_char>());
    } else {
        botai_initial_chat!(g, bs, s!("noteam"), null_mut::<c_char>());
    }
    trap_BotEnterChat((*bs).cs, (*bs).client, CHAT_TEAM);
}

/*
==================
BotMatch_CheckPoint
==================
*/
pub unsafe fn BotMatch_CheckPoint(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let areanum: c_int;
    let client: c_int;
    let mut buf = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut position: vec3_t = [0.0; 3];
    let mut cp: Idx;
    let m = match_;

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //
    trap_BotMatchVariable(&mut *m, POSITION, &mut buf);
    VectorClear(position.as_mut_ptr());
    //
    trap_BotMatchVariable(&mut *m, NETNAME, &mut netname);
    client = ClientFromName(netname.as_mut_ptr(), g);
    //BotGPSToPosition(buf, position);
    sscanf(
        buf.as_ptr(),
        c!("%f %f %f"),
        &[
            &mut position[0] as *mut _ as *mut c_void,
            &mut position[1] as *mut _ as *mut c_void,
            &mut position[2] as *mut _ as *mut c_void,
        ],
    );
    position[2] += 0.5;
    areanum = BotPointAreaNum(position.as_mut_ptr());
    if areanum == 0 {
        if BotAddressedToBot(bs, match_, g) != 0 {
            botai_initial_chat!(g, bs, s!("checkpoint_invalid"), null_mut::<c_char>());
            trap_BotEnterChat((*bs).cs, client, CHAT_TELL);
        }
        return;
    }
    //
    trap_BotMatchVariable(&mut *m, NAME, &mut buf);
    //check if there already exists a checkpoint with this name
    cp = BotFindWayPoint((*bs).checkpoints, buf.as_mut_ptr(), g);
    if cp.is_some() {
        let (next, prev) = (waypoint(cp, g).next, waypoint(cp, g).prev);
        if next.is_some() {
            waypoint(next, g).prev = prev;
        }
        if prev.is_some() {
            waypoint(prev, g).next = next;
        } else {
            (*bs).checkpoints = next;
        }
        waypoint(cp, g).inuse = qfalse as c_int;
    }
    //create a new check point
    cp = BotCreateWayPoint(buf.as_mut_ptr(), position.as_mut_ptr(), areanum, g);
    if cp.is_none() {
        // the C dereferences NULL here (out of waypoints)
        return;
    }
    //add the check point to the bot's known chech points
    waypoint(cp, g).next = (*bs).checkpoints;
    if (*bs).checkpoints.is_some() {
        waypoint((*bs).checkpoints, g).prev = cp;
    }
    (*bs).checkpoints = cp;
    //
    if BotAddressedToBot(bs, match_, g) != 0 {
        let mut cp = *waypoint(cp, g);
        com_sprintf!(
            buf.as_mut_ptr(),
            buf.len() as c_int,
            c!("%1.0f %1.0f %1.0f"),
            cp.goal.origin[0] as f64,
            cp.goal.origin[1] as f64,
            cp.goal.origin[2] as f64,
        );

        botai_initial_chat!(
            g,
            bs,
            s!("checkpoint_confirm"),
            cp.name.as_mut_ptr(),
            buf.as_mut_ptr(),
            null_mut::<c_char>(),
        );
        trap_BotEnterChat((*bs).cs, client, CHAT_TELL);
    }
}

/*
==================
BotMatch_FormationSpace
==================
*/
pub unsafe fn BotMatch_FormationSpace(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut buf = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut space: f32;

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //
    trap_BotMatchVariable(&mut *match_, NUMBER, &mut buf);
    //if it's the distance in feet
    if (*match_).subtype & ST_FEET != 0 {
        // 0.3048 * 32 folded
        space = (0.3048f64 * 32.0) as f32 * atof(buf.as_ptr());
    }
    //else it's in meters
    else {
        space = 32.0 * atof(buf.as_ptr());
    }
    //check if the formation intervening space is valid
    if space < 48.0 || space > 500.0 {
        space = 100.0;
    }
    (*bs).formation_dist = space;
}

/*
==================
BotMatch_Dismiss
==================
*/
pub unsafe fn BotMatch_Dismiss(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let client: c_int;

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    client = ClientFromName(netname.as_mut_ptr(), g);
    //
    (*bs).decisionmaker = client;
    //
    (*bs).ltgtype = 0;
    (*bs).lead_time = 0.0;
    (*bs).lastgoal_ltgtype = 0;
    //
    botai_initial_chat!(g, bs, s!("dismissed"), null_mut::<c_char>());
    trap_BotEnterChat((*bs).cs, client, CHAT_TELL);
}

/*
==================
BotMatch_Suicide
==================
*/
pub unsafe fn BotMatch_Suicide(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let client: c_int;

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //
    trap_EA_Command((*bs).client, cs(s!("kill")));
    //
    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    client = ClientFromName(netname.as_mut_ptr(), g);
    //
    BotVoiceChat(bs, client, VOICECHAT_TAUNT as *mut c_char);
    trap_EA_Action((*bs).client, ACTION_AFFIRMATIVE);
}

/*
==================
BotMatch_StartTeamLeaderShip
==================
*/
pub unsafe fn BotMatch_StartTeamLeaderShip(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let client: c_int;
    let mut teammate = [0 as c_char; MAX_MESSAGE_SIZE as usize];

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if chats for him or herself
    if (*match_).subtype & ST_I != 0 {
        //get the team mate that will be the team leader
        trap_BotMatchVariable(&mut *match_, NETNAME, &mut teammate);
        strncpy((*bs).teamleader.as_mut_ptr(), teammate.as_ptr(), 32);
        // bs->teamleader[sizeof(bs->teamleader)] = '\0': one past the array,
        // the byte after it in the bot state (see the module comment)
        *(bs as *mut u8).add(core::mem::offset_of!(bot_state_t, teamleader) + 32) = 0;
    }
    //chats for someone else
    else {
        //get the team mate that will be the team leader
        trap_BotMatchVariable(&mut *match_, TEAMMATE, &mut teammate);
        client = FindClientByName(teammate.as_mut_ptr(), g);
        if client >= 0 {
            ClientName(client, (*bs).teamleader.as_mut_ptr(), 32);
        }
    }
}

/*
==================
BotMatch_StopTeamLeaderShip
==================
*/
pub unsafe fn BotMatch_StopTeamLeaderShip(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let client: c_int;
    let mut teammate = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //get the team mate that stops being the team leader
    trap_BotMatchVariable(&mut *match_, TEAMMATE, &mut teammate);
    //if chats for him or herself
    if (*match_).subtype & ST_I != 0 {
        trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
        client = FindClientByName(netname.as_mut_ptr(), g);
    }
    //chats for someone else
    else {
        client = FindClientByName(teammate.as_mut_ptr(), g);
    } //end else
    if client >= 0 {
        if Q_stricmp((*bs).teamleader.as_ptr(), ClientName(client, netname.as_mut_ptr(), netname.len() as c_int)) == 0 {
            (*bs).teamleader[0] = 0;
            g.ai.notleader[client as usize] = qtrue as c_int;
        }
    }
}

/*
==================
BotMatch_WhoIsTeamLeader
==================
*/
pub unsafe fn BotMatch_WhoIsTeamLeader(bs: *mut bot_state_t, _match: *mut bot_match_t, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];

    if TeamPlayIsOn(g) == 0 {
        return;
    }

    ClientName((*bs).client, netname.as_mut_ptr(), netname.len() as c_int);
    //if this bot IS the team leader
    if Q_stricmp(netname.as_ptr(), (*bs).teamleader.as_ptr()) == 0 {
        trap_EA_SayTeam((*bs).client, cs(s!("I'm the team leader\n")));
    }
}

/*
==================
BotMatch_WhatAreYouDoing
==================
*/
pub unsafe fn BotMatch_WhatAreYouDoing(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut goalname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let client: c_int;

    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //
    match (*bs).ltgtype {
        LTG_TEAMHELP => {
            EasyClientName((*bs).teammate, netname.as_mut_ptr(), netname.len() as c_int);
            botai_initial_chat!(g, bs, s!("helping"), netname.as_mut_ptr(), null_mut::<c_char>());
        }
        LTG_TEAMACCOMPANY => {
            EasyClientName((*bs).teammate, netname.as_mut_ptr(), netname.len() as c_int);
            botai_initial_chat!(g, bs, s!("accompanying"), netname.as_mut_ptr(), null_mut::<c_char>());
        }
        LTG_DEFENDKEYAREA => {
            trap_BotGoalName((*bs).teamgoal.number, &mut goalname);
            botai_initial_chat!(g, bs, s!("defending"), goalname.as_mut_ptr(), null_mut::<c_char>());
        }
        LTG_GETITEM => {
            trap_BotGoalName((*bs).teamgoal.number, &mut goalname);
            botai_initial_chat!(g, bs, s!("gettingitem"), goalname.as_mut_ptr(), null_mut::<c_char>());
        }
        LTG_KILL => {
            ClientName((*bs).teamgoal.entitynum, netname.as_mut_ptr(), netname.len() as c_int);
            botai_initial_chat!(g, bs, s!("killing"), netname.as_mut_ptr(), null_mut::<c_char>());
        }
        LTG_CAMP | LTG_CAMPORDER => {
            botai_initial_chat!(g, bs, s!("camping"), null_mut::<c_char>());
        }
        LTG_PATROL => {
            botai_initial_chat!(g, bs, s!("patrolling"), null_mut::<c_char>());
        }
        LTG_GETFLAG => {
            botai_initial_chat!(g, bs, s!("capturingflag"), null_mut::<c_char>());
        }
        LTG_RUSHBASE => {
            botai_initial_chat!(g, bs, s!("rushingbase"), null_mut::<c_char>());
        }
        LTG_RETURNFLAG => {
            botai_initial_chat!(g, bs, s!("returningflag"), null_mut::<c_char>());
        }
        #[cfg(missionpack)]
        LTG_ATTACKENEMYBASE => {
            botai_initial_chat!(g, bs, s!("attackingenemybase"), null_mut::<c_char>());
        }
        #[cfg(missionpack)]
        LTG_HARVEST => {
            botai_initial_chat!(g, bs, s!("harvesting"), null_mut::<c_char>());
        }
        _ => {
            botai_initial_chat!(g, bs, s!("roaming"), null_mut::<c_char>());
        }
    }
    //chat what the bot is doing
    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    client = ClientFromName(netname.as_mut_ptr(), g);
    trap_BotEnterChat((*bs).cs, client, CHAT_TELL);
}

/*
==================
BotMatch_WhatIsMyCommand
==================
*/
pub unsafe extern "C-unwind" fn BotMatch_WhatIsMyCommand(bs: *mut bot_state_t, _match: *mut bot_match_t) {
    let mut netname = [0 as c_char; MAX_NETNAME as usize];

    ClientName((*bs).client, netname.as_mut_ptr(), netname.len() as c_int);
    if Q_stricmp(netname.as_ptr(), (*bs).teamleader.as_ptr()) != 0 {
        return;
    }
    (*bs).forceorders = qtrue as c_int;
}

/*
==================
BotNearestVisibleItem
==================
*/
pub unsafe extern "C-unwind" fn BotNearestVisibleItem(
    bs: *mut bot_state_t,
    itemname: *mut c_char,
    goal: *mut bot_goal_t,
) -> f32 {
    let mut i: c_int;
    let mut name = [0 as c_char; 64];
    let mut tmpgoal: bot_goal_t = core::mem::zeroed();
    let mut dist: f32;
    let mut bestdist: f32;
    let mut dir: vec3_t = [0.0; 3];
    let mut trace: bsp_trace_t = core::mem::zeroed();

    bestdist = 999999.0;
    i = -1;
    loop {
        i = trap_BotGetLevelItemGoal(i, cs(itemname), &mut tmpgoal);
        trap_BotGoalName(tmpgoal.number, &mut name);
        if Q_stricmp(itemname, name.as_ptr()) == 0 {
            VectorSubtract(tmpgoal.origin.as_ptr(), (*bs).origin.as_ptr(), dir.as_mut_ptr());
            dist = VectorLength(dir.as_ptr());
            if dist < bestdist {
                //trace from start to end
                BotAI_Trace(
                    &mut trace,
                    (*bs).eye.as_mut_ptr(),
                    null_mut(),
                    null_mut(),
                    tmpgoal.origin.as_mut_ptr(),
                    (*bs).client,
                    CONTENTS_SOLID | CONTENTS_PLAYERCLIP,
                );
                if trace.fraction >= 1.0 {
                    bestdist = dist;
                    *goal = tmpgoal;
                }
            }
        }
        if i <= 0 {
            break;
        }
    }
    bestdist
}

/*
==================
BotMatch_WhereAreYou
==================
*/
pub unsafe fn BotMatch_WhereAreYou(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut dist: f32;
    let mut bestdist: f32;
    let mut bestitem: c_int;
    let redtt: c_int;
    let bluett: c_int;
    let client: c_int;
    let mut goal: bot_goal_t = core::mem::zeroed();
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let nearbyitems: &[*const c_char] = &[
        c!("Shotgun"),
        c!("Grenade Launcher"),
        c!("Rocket Launcher"),
        c!("Plasmagun"),
        c!("Railgun"),
        c!("Lightning Gun"),
        c!("BFG10K"),
        c!("Quad Damage"),
        c!("Regeneration"),
        c!("Battle Suit"),
        c!("Speed"),
        c!("Invisibility"),
        c!("Flight"),
        c!("Armor"),
        c!("Heavy Armor"),
        c!("Red Flag"),
        c!("Blue Flag"),
        #[cfg(missionpack)]
        c!("Nailgun"),
        #[cfg(missionpack)]
        c!("Prox Launcher"),
        #[cfg(missionpack)]
        c!("Chaingun"),
        #[cfg(missionpack)]
        c!("Scout"),
        #[cfg(missionpack)]
        c!("Guard"),
        #[cfg(missionpack)]
        c!("Doubler"),
        #[cfg(missionpack)]
        c!("Ammo Regen"),
        #[cfg(missionpack)]
        c!("Neutral Flag"),
        #[cfg(missionpack)]
        c!("Red Obelisk"),
        #[cfg(missionpack)]
        c!("Blue Obelisk"),
        #[cfg(missionpack)]
        c!("Neutral Obelisk"),
    ];
    //
    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }

    bestitem = -1;
    bestdist = 999999.0;
    for i in 0..nearbyitems.len() {
        dist = BotNearestVisibleItem(bs, nearbyitems[i] as *mut c_char, &mut goal);
        if dist < bestdist {
            bestdist = dist;
            bestitem = i as c_int;
        }
    }
    if bestitem != -1 {
        let item = nearbyitems[bestitem as usize] as *mut c_char;
        // the base the bot is nearest to: the flags in CTF (and one flag
        // CTF), the obelisks in Obelisk and Harvester
        let bases: Option<(c_int, c_int)> =
            if g.ai.gametype == GT_CTF || (cfg!(missionpack) && g.ai.gametype == GT_1FCTF) {
                Some((g.ai.ctf_redflag.areanum, g.ai.ctf_blueflag.areanum))
            } else {
                obelisk_areas(g)
            };
        if let Some((redarea, bluearea)) = bases {
            redtt = trap_AAS_AreaTravelTimeToGoalArea((*bs).areanum, &(*bs).origin, redarea, TFL_DEFAULT);
            bluett = trap_AAS_AreaTravelTimeToGoalArea((*bs).areanum, &(*bs).origin, bluearea, TFL_DEFAULT);
            if (redtt as f32) < redtt.wrapping_add(bluett) as f32 * 0.4 {
                botai_initial_chat!(g, bs, s!("teamlocation"), item, s!("red"), null_mut::<c_char>());
            } else if (bluett as f32) < redtt.wrapping_add(bluett) as f32 * 0.4 {
                botai_initial_chat!(g, bs, s!("teamlocation"), item, s!("blue"), null_mut::<c_char>());
            } else {
                botai_initial_chat!(g, bs, s!("location"), item, null_mut::<c_char>());
            }
        } else {
            botai_initial_chat!(g, bs, s!("location"), item, null_mut::<c_char>());
        }
        trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
        client = ClientFromName(netname.as_mut_ptr(), g);
        trap_BotEnterChat((*bs).cs, client, CHAT_TELL);
    }
}

/// BotMatch_WhereAreYou's MISSIONPACK case: in Obelisk and Harvester the
/// areas of the red and blue obelisks
#[cfg(missionpack)]
unsafe fn obelisk_areas(g: &mut Game) -> Option<(c_int, c_int)> {
    if g.ai.gametype == GT_OBELISK || g.ai.gametype == GT_HARVESTER {
        Some((g.ai.redobelisk.areanum, g.ai.blueobelisk.areanum))
    } else {
        None
    }
}
#[cfg(not(missionpack))]
unsafe fn obelisk_areas(_g: &mut Game) -> Option<(c_int, c_int)> {
    None
}

/*
==================
BotMatch_LeadTheWay
==================
*/
pub unsafe fn BotMatch_LeadTheWay(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut teammate = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let client: c_int;
    let areanum: c_int;
    let other: c_int;

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //if someone asks for someone else
    if (*match_).subtype & ST_SOMEONE != 0 {
        //get the team mate name
        trap_BotMatchVariable(&mut *match_, TEAMMATE, &mut teammate);
        client = FindClientByName(teammate.as_mut_ptr(), g);
        //if this is the bot self
        if client == (*bs).client {
            other = qfalse as c_int;
        } else if BotSameTeam(bs, client, g) == 0 {
            //FIXME: say "I don't help the enemy"
            return;
        } else {
            other = qtrue as c_int;
        }
    } else {
        //get the netname
        trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
        client = ClientFromName(netname.as_mut_ptr(), g);
        other = qfalse as c_int;
    }
    //if the bot doesn't know who to help (FindClientByName returned -1)
    if client < 0 {
        botai_initial_chat!(g, bs, s!("whois"), netname.as_mut_ptr(), null_mut::<c_char>());
        trap_BotEnterChat((*bs).cs, (*bs).client, CHAT_TEAM);
        return;
    }
    //
    (*bs).lead_teamgoal.entitynum = -1;
    BotEntityInfo(client, &mut entinfo);
    //if info is valid (in PVS)
    if entinfo.valid != 0 {
        areanum = BotPointAreaNum(entinfo.origin.as_mut_ptr());
        if areanum != 0 {
            // && trap_AAS_AreaReachability(areanum)) {
            (*bs).lead_teamgoal.entitynum = client;
            (*bs).lead_teamgoal.areanum = areanum;
            VectorCopy(entinfo.origin.as_ptr(), (*bs).lead_teamgoal.origin.as_mut_ptr());
            VectorSet((*bs).lead_teamgoal.mins.as_mut_ptr(), -8.0, -8.0, -8.0);
            VectorSet((*bs).lead_teamgoal.maxs.as_mut_ptr(), 8.0, 8.0, 8.0);
        }
    }

    if (*bs).teamgoal.entitynum < 0 {
        if other != 0 {
            botai_initial_chat!(g, bs, s!("whereis"), teammate.as_mut_ptr(), null_mut::<c_char>());
        } else {
            botai_initial_chat!(g, bs, s!("whereareyou"), netname.as_mut_ptr(), null_mut::<c_char>());
        }
        trap_BotEnterChat((*bs).cs, (*bs).client, CHAT_TEAM);
        return;
    }
    (*bs).lead_teammate = client;
    (*bs).lead_time = FloatTime(g) + TEAM_LEAD_TIME as f32;
    (*bs).leadvisible_time = 0.0;
    (*bs).leadmessage_time = -(FloatTime(g) + 2.0 * random());
}

/*
==================
BotMatch_Kill
==================
*/
pub unsafe fn BotMatch_Kill(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut enemy = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut client: c_int;

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }

    trap_BotMatchVariable(&mut *match_, ENEMY, &mut enemy);
    //
    client = FindEnemyByName(bs, enemy.as_mut_ptr(), g);
    if client < 0 {
        botai_initial_chat!(g, bs, s!("whois"), enemy.as_mut_ptr(), null_mut::<c_char>());
        trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
        client = ClientFromName(netname.as_mut_ptr(), g);
        trap_BotEnterChat((*bs).cs, client, CHAT_TELL);
        return;
    }
    (*bs).teamgoal.entitynum = client;
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    (*bs).ltgtype = LTG_KILL;
    //set the team goal time
    (*bs).teamgoal_time = FloatTime(g) + TEAM_KILL_SOMEONE as f32;
    //
    BotSetTeamStatus(bs, g);
}

/*
==================
BotMatch_CTF
==================
*/
pub unsafe fn BotMatch_CTF(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let mut flag = [0 as c_char; 128];
    let mut netname = [0 as c_char; MAX_NETNAME as usize];
    let m = match_;

    if g.ai.gametype == GT_CTF {
        trap_BotMatchVariable(&mut *m, FLAG, &mut flag);
        if (*match_).subtype & ST_GOTFLAG != 0 {
            if Q_stricmp(flag.as_ptr(), c!("red")) == 0 {
                (*bs).redflagstatus = 1;
                if BotTeam(bs) == TEAM_BLUE {
                    trap_BotMatchVariable(&mut *m, NETNAME, &mut netname);
                    (*bs).flagcarrier = ClientFromName(netname.as_mut_ptr(), g);
                }
            } else {
                (*bs).blueflagstatus = 1;
                if BotTeam(bs) == TEAM_RED {
                    trap_BotMatchVariable(&mut *m, NETNAME, &mut netname);
                    (*bs).flagcarrier = ClientFromName(netname.as_mut_ptr(), g);
                }
            }
            (*bs).flagstatuschanged = 1;
            (*bs).lastflagcapture_time = FloatTime(g);
        } else if (*match_).subtype & ST_CAPTUREDFLAG != 0 {
            (*bs).redflagstatus = 0;
            (*bs).blueflagstatus = 0;
            (*bs).flagcarrier = 0;
            (*bs).flagstatuschanged = 1;
        } else if (*match_).subtype & ST_RETURNEDFLAG != 0 {
            if Q_stricmp(flag.as_ptr(), c!("red")) == 0 {
                (*bs).redflagstatus = 0;
            } else {
                (*bs).blueflagstatus = 0;
            }
            (*bs).flagstatuschanged = 1;
        }
    } else if cfg!(missionpack) && g.ai.gametype == GT_1FCTF {
        if (*match_).subtype & ST_1FCTFGOTFLAG != 0 {
            trap_BotMatchVariable(&mut *m, NETNAME, &mut netname);
            (*bs).flagcarrier = ClientFromName(netname.as_mut_ptr(), g);
        }
    }
}

pub unsafe fn BotMatch_EnterGame(_bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let client: c_int;
    let mut netname = [0 as c_char; MAX_NETNAME as usize];

    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    client = FindClientByName(netname.as_mut_ptr(), g);
    if client >= 0 {
        g.ai.notleader[client as usize] = qfalse as c_int;
    }
    //NOTE: eliza chats will catch this
    //Com_sprintf(buf, sizeof(buf), "heya %s", netname);
    //EA_Say(bs->client, buf);
}

pub unsafe fn BotMatch_NewLeader(bs: *mut bot_state_t, match_: *mut bot_match_t, g: &mut Game) {
    let client: c_int;
    let mut netname = [0 as c_char; MAX_NETNAME as usize];

    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    client = FindClientByName(netname.as_mut_ptr(), g);
    if BotSameTeam(bs, client, g) == 0 {
        return;
    }
    Q_strncpyz((*bs).teamleader.as_mut_ptr(), netname.as_ptr(), 32);
}

/*
==================
BotMatchMessage
==================
*/
#[allow(unused_assignments)]
pub unsafe fn BotMatchMessage(bs: *mut bot_state_t, message: *mut c_char, g: &mut Game) -> c_int {
    let mut match_: bot_match_t = core::mem::zeroed();
    let m = &mut match_ as *mut bot_match_t;

    match_.type_ = 0;
    //if it is an unknown message
    if trap_BotFindMatch(cs(message), &mut *m, (MTCONTEXT_MISC | MTCONTEXT_INITIALTEAMCHAT | MTCONTEXT_CTF) as c_ulong)
        == 0
    {
        return qfalse as c_int;
    }
    //react to the found message
    match (*m).type_ {
        MSG_HELP | MSG_ACCOMPANY => {
            //someone calling for help, someone calling for company
            BotMatch_HelpAccompany(bs, m, g);
        }
        MSG_DEFENDKEYAREA => {
            //teamplay defend a key area
            BotMatch_DefendKeyArea(bs, m, g);
        }
        MSG_CAMP => {
            //camp somewhere
            BotMatch_Camp(bs, m, g);
        }
        MSG_PATROL => {
            //patrol between several key areas
            BotMatch_Patrol(bs, m, g);
        }
        //CTF & 1FCTF
        MSG_GETFLAG => {
            //ctf get the enemy flag
            BotMatch_GetFlag(bs, m, g);
        }
        //CTF & 1FCTF & Obelisk & Harvester
        #[cfg(missionpack)]
        MSG_ATTACKENEMYBASE => {
            BotMatch_AttackEnemyBase(bs, m, g);
        }
        //Harvester
        #[cfg(missionpack)]
        MSG_HARVEST => {
            BotMatch_Harvest(bs, m, g);
        }
        //CTF & 1FCTF & Harvester
        MSG_RUSHBASE => {
            //ctf rush to the base
            BotMatch_RushBase(bs, m, g);
        }
        //CTF & 1FCTF
        MSG_RETURNFLAG => {
            BotMatch_ReturnFlag(bs, m, g);
        }
        //CTF & 1FCTF & Obelisk & Harvester
        MSG_TASKPREFERENCE => {
            BotMatch_TaskPreference(bs, m, g);
        }
        //CTF & 1FCTF
        MSG_CTF => {
            BotMatch_CTF(bs, m, g);
        }
        MSG_GETITEM => {
            BotMatch_GetItem(bs, m, g);
        }
        MSG_JOINSUBTEAM => {
            //join a sub team
            BotMatch_JoinSubteam(bs, m, g);
        }
        MSG_LEAVESUBTEAM => {
            //leave a sub team
            BotMatch_LeaveSubteam(bs, m, g);
        }
        MSG_WHICHTEAM => {
            BotMatch_WhichTeam(bs, m, g);
        }
        MSG_CHECKPOINT => {
            //remember a check point
            BotMatch_CheckPoint(bs, m, g);
        }
        MSG_CREATENEWFORMATION => {
            //start the creation of a new formation
            trap_EA_SayTeam((*bs).client, cs(s!("the part of my brain to create formations has been damaged")));
        }
        MSG_FORMATIONPOSITION => {
            //tell someone his/her position in the formation
            trap_EA_SayTeam((*bs).client, cs(s!("the part of my brain to create formations has been damaged")));
        }
        MSG_FORMATIONSPACE => {
            //set the formation space
            BotMatch_FormationSpace(bs, m, g);
        }
        MSG_DOFORMATION => {
            //form a certain formation
        }
        MSG_DISMISS => {
            //dismiss someone
            BotMatch_Dismiss(bs, m, g);
        }
        MSG_STARTTEAMLEADERSHIP => {
            //someone will become the team leader
            BotMatch_StartTeamLeaderShip(bs, m, g);
        }
        MSG_STOPTEAMLEADERSHIP => {
            //someone will stop being the team leader
            BotMatch_StopTeamLeaderShip(bs, m, g);
        }
        MSG_WHOISTEAMLAEDER => {
            BotMatch_WhoIsTeamLeader(bs, m, g);
        }
        MSG_WHATAREYOUDOING => {
            //ask a bot what he/she is doing
            BotMatch_WhatAreYouDoing(bs, m, g);
        }
        MSG_WHATISMYCOMMAND => {
            BotMatch_WhatIsMyCommand(bs, m);
        }
        MSG_WHEREAREYOU => {
            BotMatch_WhereAreYou(bs, m, g);
        }
        MSG_LEADTHEWAY => {
            BotMatch_LeadTheWay(bs, m, g);
        }
        MSG_KILL => {
            BotMatch_Kill(bs, m, g);
        }
        MSG_ENTERGAME => {
            //someone entered the game
            BotMatch_EnterGame(bs, m, g);
        }
        MSG_NEWLEADER => {
            BotMatch_NewLeader(bs, m, g);
        }
        MSG_WAIT => {}
        MSG_SUICIDE => {
            BotMatch_Suicide(bs, m, g);
        }
        _ => {
            botai_print!(PRT_MESSAGE, s!("unknown match type\n"));
        }
    }
    qtrue as c_int
}
