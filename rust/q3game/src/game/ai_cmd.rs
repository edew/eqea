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
use bg_lib::ScanArg;
use q3core::cstr_raw::cstr;

/// `strncpy(dest, src, n)`: at most n characters of the string, then NULs up to n
/// (no terminator when the string is n or longer)
fn strncpy_c(dest: &mut [c_char], src: &[c_char], n: usize) {
    let len = cstr(src).count_bytes();
    for (i, d) in dest.iter_mut().take(n).enumerate() {
        *d = if i < len { src[i] } else { 0 };
    }
}

// ui/menudef.h
const VOICECHAT_YES: &CStr = c"yes"; // yes, affirmative, etc.
const VOICECHAT_TAUNT: &CStr = c"taunt"; // I want to taunt you

/*
==================
BotGetItemTeamGoal

FIXME: add stuff like "upper rocket launcher"
"the rl near the railgun", "lower grenade launcher" etc.
==================
*/
pub fn BotGetItemTeamGoal(goalname: &CStr, goal: &mut bot_goal_t, g: &mut Game) -> c_int {
    let mut i: c_int;

    if goalname.count_bytes() == 0 {
        return qfalse as c_int;
    }
    i = -1;
    loop {
        i = trap_BotGetLevelItemGoal(i, goalname, &mut *goal, g);
        if i > 0 {
            //do NOT defend dropped items
            if goal.flags & GFL_DROPPED == 0 {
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
pub fn BotGetMessageTeamGoal(bs: usize, goalname: &CStr, goal: &mut bot_goal_t, g: &mut Game) -> c_int {
    if BotGetItemTeamGoal(goalname, goal, g) != 0 {
        return qtrue as c_int;
    }

    let cp = BotFindWayPoint(g.bsr(bs).checkpoints, goalname, g);
    if cp.is_some() {
        *goal = waypoint(cp, g).goal;
        return qtrue as c_int;
    }
    qfalse as c_int
}

/// BotGetMessageTeamGoal(bs, goalname, &bs->teamgoal)
fn BotGetMessageTeamGoal_teamgoal(bs: usize, goalname: &CStr, g: &mut Game) -> c_int {
    let mut goal = g.bsr(bs).teamgoal;
    let r = BotGetMessageTeamGoal(bs, goalname, &mut goal, g);
    g.bs(bs).teamgoal = goal;
    r
}

/*
==================
BotGetTime
==================
*/
pub fn BotGetTime(match_: &mut bot_match_t, g: &mut Game) -> f32 {
    let mut timematch: bot_match_t = q3zero::zeroed();
    let mut timestring = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let t: f32;

    //if the matched string has a time
    if match_.subtype & ST_TIME != 0 {
        //get the time string
        trap_BotMatchVariable(&mut *match_, TIME, &mut timestring);
        //match it to find out if the time is in seconds or minutes
        if trap_BotFindMatch(&cstr(&timestring), &mut timematch, MTCONTEXT_TIME as c_ulong) != 0 {
            if timematch.type_ == MSG_FOREVER {
                t = 99999999.0;
            } else if timematch.type_ == MSG_FORAWHILE {
                t = (10 * 60) as f32; // 10 minutes
            } else if timematch.type_ == MSG_FORALONGTIME {
                t = (30 * 60) as f32; // 30 minutes
            } else {
                trap_BotMatchVariable(&mut timematch, TIME, &mut timestring);
                if timematch.type_ == MSG_MINUTES {
                    t = atof(&cstr(&timestring)) * 60.0;
                } else if timematch.type_ == MSG_SECONDS {
                    t = atof(&cstr(&timestring));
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
pub fn FindClientByName(name: &CStr, g: &mut Game) -> c_int {
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];

    if g.ai.FindClientByName_maxclients == 0 {
        g.ai.FindClientByName_maxclients = trap_Cvar_VariableIntegerValue(c"sv_maxclients");
    }
    for i in 0..MAX_CLIENTS {
        if i >= g.ai.FindClientByName_maxclients {
            break;
        }
        ClientName(i, &mut buf);
        if Q_stricmp(&cstr(&buf), name) == 0 {
            return i;
        }
    }
    for i in 0..MAX_CLIENTS {
        if i >= g.ai.FindClientByName_maxclients {
            break;
        }
        ClientName(i, &mut buf);
        if stristr(&cstr(&buf), name).is_some() {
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
pub fn FindEnemyByName(bs: usize, name: &CStr, g: &mut Game) -> c_int {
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
        ClientName(i, &mut buf);
        if Q_stricmp(&cstr(&buf), name) == 0 {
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
        ClientName(i, &mut buf);
        if stristr(&cstr(&buf), name).is_some() {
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
pub fn NumPlayersOnSameTeam(bs: usize, g: &mut Game) -> c_int {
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
        if cstr(&buf).count_bytes() != 0 {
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
pub fn BotGetPatrolWaypoints(bs: usize, match_: &mut bot_match_t, g: &mut Game) -> c_int {
    let mut keyarea = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut patrolflags: c_int;
    let mut wp: Idx;
    let mut newwp: Idx;
    let mut newpatrolpoints: Idx;
    let mut keyareamatch: bot_match_t = q3zero::zeroed();
    let mut goal: bot_goal_t = q3zero::zeroed();

    newpatrolpoints = Idx::NONE;
    patrolflags = 0;
    //
    trap_BotMatchVariable(&mut *match_, KEYAREA, &mut keyarea);
    //
    loop {
        if trap_BotFindMatch(&cstr(&keyarea), &mut keyareamatch, MTCONTEXT_PATROLKEYAREA as c_ulong) == 0 {
            trap_EA_SayTeam(g.bsr(bs).client, c"what do you say?", g);
            BotFreeWaypoints(newpatrolpoints, g);
            g.bs(bs).patrolpoints = Idx::NONE;
            return qfalse as c_int;
        }
        trap_BotMatchVariable(&mut keyareamatch, KEYAREA, &mut keyarea);
        if BotGetMessageTeamGoal(bs, &cstr(&keyarea), &mut goal, g) == 0 {
            //BotAI_BotInitialChat(bs, "cannotfind", keyarea, NULL);
            //trap_BotEnterChat(bs->cs, 0, CHAT_TEAM);
            BotFreeWaypoints(newpatrolpoints, g);
            g.bs(bs).patrolpoints = Idx::NONE;
            return qfalse as c_int;
        }
        //create a new waypoint
        newwp = BotCreateWayPoint(&cstr(&keyarea), &mut goal.origin, goal.areanum, g);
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
        trap_EA_SayTeam(g.bsr(bs).client, c"I need more key points to patrol\n", g);
        BotFreeWaypoints(newpatrolpoints, g);
        return qfalse as c_int;
    }
    //
    BotFreeWaypoints(g.bsr(bs).patrolpoints, g);
    g.bs(bs).patrolpoints = newpatrolpoints;
    //
    g.bs(bs).curpatrolpoint = g.bsr(bs).patrolpoints;
    g.bs(bs).patrolflags = patrolflags;
    //
    qtrue as c_int
}

/*
==================
BotAddressedToBot
==================
*/
pub fn BotAddressedToBot(bs: usize, match_: &mut bot_match_t, g: &mut Game) -> c_int {
    let mut addressedto = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut name = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut botname = [0 as c_char; 128];
    let client: c_int;
    let mut addresseematch: bot_match_t = q3zero::zeroed();

    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    client = ClientOnSameTeamFromName(bs, &cstr(&netname), g);
    if client < 0 {
        return qfalse as c_int;
    }
    //if the message is addressed to someone
    if match_.subtype & ST_ADDRESSED != 0 {
        trap_BotMatchVariable(&mut *match_, ADDRESSEE, &mut addressedto);
        //the name of this bot
        ClientName(g.bsr(bs).client, &mut botname);
        //
        while trap_BotFindMatch(&cstr(&addressedto), &mut addresseematch, MTCONTEXT_ADDRESSEE as c_ulong) != 0 {
            if addresseematch.type_ == MSG_EVERYONE {
                return qtrue as c_int;
            } else if addresseematch.type_ == MSG_MULTIPLENAMES {
                trap_BotMatchVariable(&mut addresseematch, TEAMMATE, &mut name);
                if cstr(&name).count_bytes() != 0 {
                    if stristr(&cstr(&botname), &cstr(&name)).is_some() {
                        return qtrue as c_int;
                    }
                    if stristr(&cstr(&g.bsr(bs).subteam), &cstr(&name)).is_some() {
                        return qtrue as c_int;
                    }
                }
                trap_BotMatchVariable(&mut addresseematch, MORE, &mut addressedto);
            } else {
                trap_BotMatchVariable(&mut addresseematch, TEAMMATE, &mut name);
                if cstr(&name).count_bytes() != 0 {
                    if stristr(&cstr(&botname), &cstr(&name)).is_some() {
                        return qtrue as c_int;
                    }
                    if stristr(&cstr(&g.bsr(bs).subteam), &cstr(&name)).is_some() {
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
        let mut tellmatch: bot_match_t = q3zero::zeroed();

        tellmatch.type_ = 0;
        //if this message wasn't directed solely to this bot
        if trap_BotFindMatch(&cstr(&match_.string), &mut tellmatch, MTCONTEXT_REPLYCHAT as c_ulong) == 0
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
pub fn BotMatch_HelpAccompany(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
    let mut client: c_int;
    let other: c_int;
    let areanum: c_int;
    let mut teammate = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut itemname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut teammatematch: bot_match_t = q3zero::zeroed();
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //get the team mate name
    trap_BotMatchVariable(&mut *match_, TEAMMATE, &mut teammate);
    //get the client to help
    if trap_BotFindMatch(&cstr(&teammate), &mut teammatematch, MTCONTEXT_TEAMMATE as c_ulong) != 0
        //if someone asks for him or herself
        && teammatematch.type_ == MSG_ME
    {
        //get the netname
        trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
        client = ClientFromName(&cstr(&netname), g);
        other = qfalse as c_int;
    } else {
        //asked for someone else
        client = FindClientByName(&cstr(&teammate), g);
        //if this is the bot self
        if client == g.bsr(bs).client {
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
            botai_initial_chat!(g, bs, c"whois", cstr(&teammate));
        } else {
            botai_initial_chat!(g, bs, c"whois", cstr(&netname));
        }
        client = ClientFromName(&cstr(&netname), g);
        trap_BotEnterChat(g.bsr(bs).cs, client, CHAT_TELL, g);
        return;
    }
    //don't help or accompany yourself
    if client == g.bsr(bs).client {
        return;
    }
    //
    g.bs(bs).teamgoal.entitynum = -1;
    BotEntityInfo(client, &mut entinfo);
    //if info is valid (in PVS)
    if entinfo.valid != 0 {
        areanum = BotPointAreaNum(&mut entinfo.origin);
        if areanum != 0 {
            // && trap_AAS_AreaReachability(areanum)) {
            g.bs(bs).teamgoal.entitynum = client;
            g.bs(bs).teamgoal.areanum = areanum;
            VectorCopy(&entinfo.origin, &mut g.bs(bs).teamgoal.origin);
            VectorSet(&mut g.bs(bs).teamgoal.mins, -8.0, -8.0, -8.0);
            VectorSet(&mut g.bs(bs).teamgoal.maxs, 8.0, 8.0, 8.0);
        }
    }
    //if no teamgoal yet
    if g.bsr(bs).teamgoal.entitynum < 0 {
        //if near an item
        if match_.subtype & ST_NEARITEM != 0 {
            //get the match variable
            trap_BotMatchVariable(&mut *match_, ITEM, &mut itemname);
            //
            if BotGetMessageTeamGoal_teamgoal(bs, &cstr(&itemname), g) == 0 {
                //BotAI_BotInitialChat(bs, "cannotfind", itemname, NULL);
                //trap_BotEnterChat(bs->cs, bs->client, CHAT_TEAM);
                return;
            }
        }
    }
    //
    if g.bsr(bs).teamgoal.entitynum < 0 {
        if other != 0 {
            botai_initial_chat!(g, bs, c"whereis", cstr(&teammate));
        } else {
            botai_initial_chat!(g, bs, c"whereareyou", cstr(&netname));
        }
        client = ClientFromName(&cstr(&netname), g);
        trap_BotEnterChat(g.bsr(bs).cs, client, CHAT_TEAM, g);
        return;
    }
    //the team mate
    g.bs(bs).teammate = client;
    //
    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    //
    client = ClientFromName(&cstr(&netname), g);
    //the team mate who ordered
    g.bs(bs).decisionmaker = client;
    g.bs(bs).ordered = qtrue as c_int;
    g.bs(bs).order_time = FloatTime(g);
    //last time the team mate was assumed visible
    g.bs(bs).teammatevisible_time = FloatTime(g);
    //set the time to send a message to the team mates
    g.bs(bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //get the team goal time
    g.bs(bs).teamgoal_time = BotGetTime(match_, g);
    //set the ltg type
    if match_.type_ == MSG_HELP {
        g.bs(bs).ltgtype = LTG_TEAMHELP;
        if g.bsr(bs).teamgoal_time == 0.0 {
            g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_HELP_TIME as f32;
        }
    } else {
        g.bs(bs).ltgtype = LTG_TEAMACCOMPANY;
        if g.bsr(bs).teamgoal_time == 0.0 {
            g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_ACCOMPANY_TIME as f32;
        }
        g.bs(bs).formation_dist = (3.5 * 32.0) as f32; //3.5 meter
        g.bs(bs).arrive_time = 0.0;
        //
        BotSetTeamStatus(bs, g);
        // remember last ordered task
        BotRememberLastOrderedTask(bs, g);
    }
}

/*
==================
BotMatch_DefendKeyArea
==================
*/
pub fn BotMatch_DefendKeyArea(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
    let mut itemname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let client: c_int;

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //get the match variable
    trap_BotMatchVariable(&mut *match_, KEYAREA, &mut itemname);
    //
    if BotGetMessageTeamGoal_teamgoal(bs, &cstr(&itemname), g) == 0 {
        //BotAI_BotInitialChat(bs, "cannotfind", itemname, NULL);
        //trap_BotEnterChat(bs->cs, bs->client, CHAT_TEAM);
        return;
    }
    //
    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    //
    client = ClientFromName(&cstr(&netname), g);
    //the team mate who ordered
    g.bs(bs).decisionmaker = client;
    g.bs(bs).ordered = qtrue as c_int;
    g.bs(bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    g.bs(bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    g.bs(bs).ltgtype = LTG_DEFENDKEYAREA;
    //get the team goal time
    g.bs(bs).teamgoal_time = BotGetTime(match_, g);
    //set the team goal time
    if g.bsr(bs).teamgoal_time == 0.0 {
        g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_DEFENDKEYAREA_TIME as f32;
    }
    //away from defending
    g.bs(bs).defendaway_time = 0.0;
    //
    BotSetTeamStatus(bs, g);
    // remember last ordered task
    BotRememberLastOrderedTask(bs, g);
}

/*
==================
BotMatch_GetItem
==================
*/
pub fn BotMatch_GetItem(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
    let mut itemname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let client: c_int;

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //get the match variable
    trap_BotMatchVariable(&mut *match_, ITEM, &mut itemname);
    //
    if BotGetMessageTeamGoal_teamgoal(bs, &cstr(&itemname), g) == 0 {
        //BotAI_BotInitialChat(bs, "cannotfind", itemname, NULL);
        //trap_BotEnterChat(bs->cs, bs->client, CHAT_TEAM);
        return;
    }
    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    client = ClientOnSameTeamFromName(bs, &cstr(&netname), g);
    //
    g.bs(bs).decisionmaker = client;
    g.bs(bs).ordered = qtrue as c_int;
    g.bs(bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    g.bs(bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    g.bs(bs).ltgtype = LTG_GETITEM;
    //set the team goal time
    g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_GETITEM_TIME as f32;
    //
    BotSetTeamStatus(bs, g);
}

/*
==================
BotMatch_Camp
==================
*/
pub fn BotMatch_Camp(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
    let mut client: c_int;
    let areanum: c_int;
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut itemname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //
    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    //asked for someone else
    client = FindClientByName(&cstr(&netname), g);
    //if there's no valid client with this name
    if client < 0 {
        botai_initial_chat!(g, bs, c"whois", cstr(&netname));
        trap_BotEnterChat(g.bsr(bs).cs, g.bsr(bs).client, CHAT_TEAM, g);
        return;
    }
    //get the match variable
    trap_BotMatchVariable(&mut *match_, KEYAREA, &mut itemname);
    //in CTF it could be the base
    if match_.subtype & ST_THERE != 0 {
        //camp at the spot the bot is currently standing
        g.bs(bs).teamgoal.entitynum = g.bsr(bs).entitynum;
        g.bs(bs).teamgoal.areanum = g.bsr(bs).areanum;
        g.bs(bs).teamgoal.origin = g.bsr(bs).origin;
        VectorSet(&mut g.bs(bs).teamgoal.mins, -8.0, -8.0, -8.0);
        VectorSet(&mut g.bs(bs).teamgoal.maxs, 8.0, 8.0, 8.0);
    } else if match_.subtype & ST_HERE != 0 {
        //if this is the bot self
        if client == g.bsr(bs).client {
            return;
        }
        //
        g.bs(bs).teamgoal.entitynum = -1;
        BotEntityInfo(client, &mut entinfo);
        //if info is valid (in PVS)
        if entinfo.valid != 0 {
            areanum = BotPointAreaNum(&mut entinfo.origin);
            if areanum != 0 {
                // && trap_AAS_AreaReachability(areanum)) {
                //NOTE: just assume the bot knows where the person is
                //if (BotEntityVisible(bs->entitynum, bs->eye, bs->viewangles, 360, client)) {
                g.bs(bs).teamgoal.entitynum = client;
                g.bs(bs).teamgoal.areanum = areanum;
                VectorCopy(&entinfo.origin, &mut g.bs(bs).teamgoal.origin);
                VectorSet(&mut g.bs(bs).teamgoal.mins, -8.0, -8.0, -8.0);
                VectorSet(&mut g.bs(bs).teamgoal.maxs, 8.0, 8.0, 8.0);
                //}
            }
        }
        //if the other is not visible
        if g.bsr(bs).teamgoal.entitynum < 0 {
            botai_initial_chat!(g, bs, c"whereareyou", cstr(&netname));
            client = ClientFromName(&cstr(&netname), g);
            trap_BotEnterChat(g.bsr(bs).cs, client, CHAT_TELL, g);
            return;
        }
    } else if BotGetMessageTeamGoal_teamgoal(bs, &cstr(&itemname), g) == 0 {
        //BotAI_BotInitialChat(bs, "cannotfind", itemname, NULL);
        //client = ClientFromName(netname);
        //trap_BotEnterChat(bs->cs, client, CHAT_TELL);
        return;
    }
    //
    g.bs(bs).decisionmaker = client;
    g.bs(bs).ordered = qtrue as c_int;
    g.bs(bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    g.bs(bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    g.bs(bs).ltgtype = LTG_CAMPORDER;
    //get the team goal time
    g.bs(bs).teamgoal_time = BotGetTime(match_, g);
    //set the team goal time
    if g.bsr(bs).teamgoal_time == 0.0 {
        g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_CAMP_TIME as f32;
    }
    //not arrived yet
    g.bs(bs).arrive_time = 0.0;
    //
    BotSetTeamStatus(bs, g);
    // remember last ordered task
    BotRememberLastOrderedTask(bs, g);
}

/*
==================
BotMatch_Patrol
==================
*/
pub fn BotMatch_Patrol(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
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
    client = FindClientByName(&cstr(&netname), g);
    //
    g.bs(bs).decisionmaker = client;
    g.bs(bs).ordered = qtrue as c_int;
    g.bs(bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    g.bs(bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    g.bs(bs).ltgtype = LTG_PATROL;
    //get the team goal time
    g.bs(bs).teamgoal_time = BotGetTime(match_, g);
    //set the team goal time if not set already
    if g.bsr(bs).teamgoal_time == 0.0 {
        g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_PATROL_TIME as f32;
    }
    //
    BotSetTeamStatus(bs, g);
    // remember last ordered task
    BotRememberLastOrderedTask(bs, g);
}

/*
==================
BotMatch_GetFlag
==================
*/
pub fn BotMatch_GetFlag(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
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
    client = FindClientByName(&cstr(&netname), g);
    //
    g.bs(bs).decisionmaker = client;
    g.bs(bs).ordered = qtrue as c_int;
    g.bs(bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    g.bs(bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    g.bs(bs).ltgtype = LTG_GETFLAG;
    //set the team goal time
    g.bs(bs).teamgoal_time = FloatTime(g) + CTF_GETFLAG_TIME as f32;
    // get an alternate route in ctf
    if g.ai.gametype == GT_CTF {
        //get an alternative route goal towards the enemy base
        BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs, g), g);
    }
    //
    BotSetTeamStatus(bs, g);
    // remember last ordered task
    BotRememberLastOrderedTask(bs, g);
}

/*
==================
BotMatch_AttackEnemyBase
==================
*/
#[cfg_attr(not(missionpack), allow(dead_code))] // used by MISSIONPACK code only
pub fn BotMatch_AttackEnemyBase(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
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
    client = FindClientByName(&cstr(&netname), g);
    //
    g.bs(bs).decisionmaker = client;
    g.bs(bs).ordered = qtrue as c_int;
    g.bs(bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    g.bs(bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    g.bs(bs).ltgtype = LTG_ATTACKENEMYBASE;
    //set the team goal time
    g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_ATTACKENEMYBASE_TIME as f32;
    g.bs(bs).attackaway_time = 0.0;
    //
    BotSetTeamStatus(bs, g);
    // remember last ordered task
    BotRememberLastOrderedTask(bs, g);
}

/*
==================
BotMatch_Harvest
==================
*/
#[cfg(missionpack)]
pub fn BotMatch_Harvest(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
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
    client = FindClientByName(&cstr(&netname), g);
    //
    g.bs(bs).decisionmaker = client;
    g.bs(bs).ordered = qtrue as c_int;
    g.bs(bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    g.bs(bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    g.bs(bs).ltgtype = LTG_HARVEST;
    //set the team goal time
    g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_HARVEST_TIME as f32;
    g.bs(bs).harvestaway_time = 0.0;
    //
    BotSetTeamStatus(bs, g);
    // remember last ordered task
    BotRememberLastOrderedTask(bs, g);
}

/*
==================
BotMatch_RushBase
==================
*/
pub fn BotMatch_RushBase(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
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
    client = FindClientByName(&cstr(&netname), g);
    //
    g.bs(bs).decisionmaker = client;
    g.bs(bs).ordered = qtrue as c_int;
    g.bs(bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    g.bs(bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    g.bs(bs).ltgtype = LTG_RUSHBASE;
    //set the team goal time
    g.bs(bs).teamgoal_time = FloatTime(g) + CTF_RUSHBASE_TIME as f32;
    g.bs(bs).rushbaseaway_time = 0.0;
    //
    BotSetTeamStatus(bs, g);
}

/*
==================
BotMatch_TaskPreference
==================
*/
pub fn BotMatch_TaskPreference(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_NETNAME as usize];
    let mut teammatename = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let teammate: c_int;
    let mut preference: c_int;

    ClientName(g.bsr(bs).client, &mut netname);
    if Q_stricmp(&cstr(&netname), &cstr(&g.bsr(bs).teamleader)) != 0 {
        return;
    }

    trap_BotMatchVariable(&mut *match_, NETNAME, &mut teammatename);
    teammate = ClientFromName(&cstr(&teammatename), g);
    if teammate < 0 {
        return;
    }

    preference = BotGetTeamMateTaskPreference(bs, teammate, g);
    match match_.subtype {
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
    EasyClientName(teammate, &mut teammatename);
    botai_initial_chat!(g, bs, c"keepinmind", cstr(&teammatename));
    trap_BotEnterChat(g.bsr(bs).cs, teammate, CHAT_TELL, g);
    BotVoiceChatOnly(bs, teammate, VOICECHAT_YES, g);
    trap_EA_Action(g.bsr(bs).client, ACTION_AFFIRMATIVE);
}

/*
==================
BotMatch_ReturnFlag
==================
*/
pub fn BotMatch_ReturnFlag(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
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
    client = FindClientByName(&cstr(&netname), g);
    //
    g.bs(bs).decisionmaker = client;
    g.bs(bs).ordered = qtrue as c_int;
    g.bs(bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    g.bs(bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    g.bs(bs).ltgtype = LTG_RETURNFLAG;
    //set the team goal time
    g.bs(bs).teamgoal_time = FloatTime(g) + CTF_RETURNFLAG_TIME as f32;
    g.bs(bs).rushbaseaway_time = 0.0;
    //
    BotSetTeamStatus(bs, g);
}

/*
==================
BotMatch_JoinSubteam
==================
*/
pub fn BotMatch_JoinSubteam(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
    let mut teammate = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let client: c_int;

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //get the sub team name
    trap_BotMatchVariable(&mut *match_, TEAMNAME, &mut teammate);
    //set the sub team name
    strncpy_c(&mut g.bs(bs).subteam, &teammate, 32);
    g.bs(bs).subteam[31] = 0;
    //
    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    botai_initial_chat!(g, bs, c"joinedteam", cstr(&teammate));
    client = ClientFromName(&cstr(&netname), g);
    trap_BotEnterChat(g.bsr(bs).cs, client, CHAT_TELL, g);
}

/*
==================
BotMatch_LeaveSubteam
==================
*/
pub fn BotMatch_LeaveSubteam(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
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
    if cstr(&g.bsr(bs).subteam).count_bytes() != 0 {
        let subteam = g.bsr(bs).subteam;
        botai_initial_chat!(g, bs, c"leftteam", subteam);
        trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
        client = ClientFromName(&cstr(&netname), g);
        trap_BotEnterChat(g.bsr(bs).cs, client, CHAT_TELL, g);
    } //end if
    g.bs(bs).subteam[0] = 0;
}

/*
==================
BotMatch_LeaveSubteam
==================
*/
pub fn BotMatch_WhichTeam(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //
    if cstr(&g.bsr(bs).subteam).count_bytes() != 0 {
        let subteam = g.bsr(bs).subteam;
        botai_initial_chat!(g, bs, c"inteam", subteam);
    } else {
        botai_initial_chat!(g, bs, c"noteam");
    }
    trap_BotEnterChat(g.bsr(bs).cs, g.bsr(bs).client, CHAT_TEAM, g);
}

/*
==================
BotMatch_CheckPoint
==================
*/
pub fn BotMatch_CheckPoint(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
    let areanum: c_int;
    let client: c_int;
    let mut buf = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut position: vec3_t = [0.0; 3];
    let mut cp: Idx;

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //
    trap_BotMatchVariable(&mut *match_, POSITION, &mut buf);
    VectorClear(&mut position);
    //
    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    client = ClientFromName(&cstr(&netname), g);
    //BotGPSToPosition(buf, position);
    let [x, y, z] = &mut position;
    sscanf(&cstr(&buf), c"%f %f %f", &mut [ScanArg::Float(x), ScanArg::Float(y), ScanArg::Float(z)]);
    position[2] += 0.5;
    areanum = BotPointAreaNum(&position);
    if areanum == 0 {
        if BotAddressedToBot(bs, match_, g) != 0 {
            botai_initial_chat!(g, bs, c"checkpoint_invalid");
            trap_BotEnterChat(g.bsr(bs).cs, client, CHAT_TELL, g);
        }
        return;
    }
    //
    trap_BotMatchVariable(&mut *match_, NAME, &mut buf);
    //check if there already exists a checkpoint with this name
    cp = BotFindWayPoint(g.bsr(bs).checkpoints, &cstr(&buf), g);
    if cp.is_some() {
        let (next, prev) = (waypoint(cp, g).next, waypoint(cp, g).prev);
        if next.is_some() {
            waypoint(next, g).prev = prev;
        }
        if prev.is_some() {
            waypoint(prev, g).next = next;
        } else {
            g.bs(bs).checkpoints = next;
        }
        waypoint(cp, g).inuse = qfalse as c_int;
    }
    //create a new check point
    cp = BotCreateWayPoint(&cstr(&buf), &mut position, areanum, g);
    if cp.is_none() {
        // the C dereferences NULL here (out of waypoints)
        return;
    }
    //add the check point to the bot's known chech points
    waypoint(cp, g).next = g.bsr(bs).checkpoints;
    if g.bsr(bs).checkpoints.is_some() {
        waypoint(g.bsr(bs).checkpoints, g).prev = cp;
    }
    g.bs(bs).checkpoints = cp;
    //
    if BotAddressedToBot(bs, match_, g) != 0 {
        let cp = *waypoint(cp, g);
        com_sprintf!(
            &mut buf,
            c"%1.0f %1.0f %1.0f",
            cp.goal.origin[0] as f64,
            cp.goal.origin[1] as f64,
            cp.goal.origin[2] as f64,
        );

        botai_initial_chat!(g, bs, c"checkpoint_confirm", cstr(&cp.name), cstr(&buf),);
        trap_BotEnterChat(g.bsr(bs).cs, client, CHAT_TELL, g);
    }
}

/*
==================
BotMatch_FormationSpace
==================
*/
pub fn BotMatch_FormationSpace(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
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
    if match_.subtype & ST_FEET != 0 {
        // 0.3048 * 32 folded
        space = (0.3048f64 * 32.0) as f32 * atof(&cstr(&buf));
    }
    //else it's in meters
    else {
        space = 32.0 * atof(&cstr(&buf));
    }
    //check if the formation intervening space is valid
    if space < 48.0 || space > 500.0 {
        space = 100.0;
    }
    g.bs(bs).formation_dist = space;
}

/*
==================
BotMatch_Dismiss
==================
*/
pub fn BotMatch_Dismiss(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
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
    client = ClientFromName(&cstr(&netname), g);
    //
    g.bs(bs).decisionmaker = client;
    //
    g.bs(bs).ltgtype = 0;
    g.bs(bs).lead_time = 0.0;
    g.bs(bs).lastgoal_ltgtype = 0;
    //
    botai_initial_chat!(g, bs, c"dismissed");
    trap_BotEnterChat(g.bsr(bs).cs, client, CHAT_TELL, g);
}

/*
==================
BotMatch_Suicide
==================
*/
pub fn BotMatch_Suicide(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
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
    trap_EA_Command(g.bsr(bs).client, c"kill", g);
    //
    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    client = ClientFromName(&cstr(&netname), g);
    //
    BotVoiceChat(bs, client, VOICECHAT_TAUNT, g);
    trap_EA_Action(g.bsr(bs).client, ACTION_AFFIRMATIVE);
}

/*
==================
BotMatch_StartTeamLeaderShip
==================
*/
pub fn BotMatch_StartTeamLeaderShip(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
    let client: c_int;
    let mut teammate = [0 as c_char; MAX_MESSAGE_SIZE as usize];

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //if chats for him or herself
    if match_.subtype & ST_I != 0 {
        //get the team mate that will be the team leader
        trap_BotMatchVariable(&mut *match_, NETNAME, &mut teammate);
        strncpy_c(&mut g.bs(bs).teamleader, &teammate, 32);
        // bs->teamleader[sizeof(bs->teamleader)] = '\0': one past the array,
        // the byte after it in the bot state (see the module comment)
        // (askteamleader_time follows teamleader: its low byte, little-endian)
        let askteamleader_time = &mut g.bs(bs).askteamleader_time;
        *askteamleader_time = f32::from_bits(askteamleader_time.to_bits() & !0xff);
    }
    //chats for someone else
    else {
        //get the team mate that will be the team leader
        trap_BotMatchVariable(&mut *match_, TEAMMATE, &mut teammate);
        client = FindClientByName(&cstr(&teammate), g);
        if client >= 0 {
            ClientName(client, &mut g.bs(bs).teamleader);
        }
    }
}

/*
==================
BotMatch_StopTeamLeaderShip
==================
*/
pub fn BotMatch_StopTeamLeaderShip(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
    let client: c_int;
    let mut teammate = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];

    if TeamPlayIsOn(g) == 0 {
        return;
    }
    //get the team mate that stops being the team leader
    trap_BotMatchVariable(&mut *match_, TEAMMATE, &mut teammate);
    //if chats for him or herself
    if match_.subtype & ST_I != 0 {
        trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
        client = FindClientByName(&cstr(&netname), g);
    }
    //chats for someone else
    else {
        client = FindClientByName(&cstr(&teammate), g);
    } //end else
    if client >= 0 {
        if Q_stricmp(&cstr(&g.bsr(bs).teamleader), &ClientName(client, &mut netname)) == 0 {
            g.bs(bs).teamleader[0] = 0;
            g.ai.notleader[client as usize] = qtrue as c_int;
        }
    }
}

/*
==================
BotMatch_WhoIsTeamLeader
==================
*/
pub fn BotMatch_WhoIsTeamLeader(bs: usize, _match: &mut bot_match_t, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];

    if TeamPlayIsOn(g) == 0 {
        return;
    }

    ClientName(g.bsr(bs).client, &mut netname);
    //if this bot IS the team leader
    if Q_stricmp(&cstr(&netname), &cstr(&g.bsr(bs).teamleader)) == 0 {
        trap_EA_SayTeam(g.bsr(bs).client, c"I'm the team leader\n", g);
    }
}

/*
==================
BotMatch_WhatAreYouDoing
==================
*/
pub fn BotMatch_WhatAreYouDoing(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut goalname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let client: c_int;

    //if not addressed to this bot
    if BotAddressedToBot(bs, match_, g) == 0 {
        return;
    }
    //
    match g.bsr(bs).ltgtype {
        LTG_TEAMHELP => {
            EasyClientName(g.bsr(bs).teammate, &mut netname);
            botai_initial_chat!(g, bs, c"helping", cstr(&netname));
        }
        LTG_TEAMACCOMPANY => {
            EasyClientName(g.bsr(bs).teammate, &mut netname);
            botai_initial_chat!(g, bs, c"accompanying", cstr(&netname));
        }
        LTG_DEFENDKEYAREA => {
            trap_BotGoalName(g.bsr(bs).teamgoal.number, &mut goalname);
            botai_initial_chat!(g, bs, c"defending", cstr(&goalname));
        }
        LTG_GETITEM => {
            trap_BotGoalName(g.bsr(bs).teamgoal.number, &mut goalname);
            botai_initial_chat!(g, bs, c"gettingitem", cstr(&goalname));
        }
        LTG_KILL => {
            ClientName(g.bsr(bs).teamgoal.entitynum, &mut netname);
            botai_initial_chat!(g, bs, c"killing", cstr(&netname));
        }
        LTG_CAMP | LTG_CAMPORDER => {
            botai_initial_chat!(g, bs, c"camping");
        }
        LTG_PATROL => {
            botai_initial_chat!(g, bs, c"patrolling");
        }
        LTG_GETFLAG => {
            botai_initial_chat!(g, bs, c"capturingflag");
        }
        LTG_RUSHBASE => {
            botai_initial_chat!(g, bs, c"rushingbase");
        }
        LTG_RETURNFLAG => {
            botai_initial_chat!(g, bs, c"returningflag");
        }
        #[cfg(missionpack)]
        LTG_ATTACKENEMYBASE => {
            botai_initial_chat!(g, bs, c"attackingenemybase");
        }
        #[cfg(missionpack)]
        LTG_HARVEST => {
            botai_initial_chat!(g, bs, c"harvesting");
        }
        _ => {
            botai_initial_chat!(g, bs, c"roaming");
        }
    }
    //chat what the bot is doing
    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    client = ClientFromName(&cstr(&netname), g);
    trap_BotEnterChat(g.bsr(bs).cs, client, CHAT_TELL, g);
}

/*
==================
BotMatch_WhatIsMyCommand
==================
*/
pub fn BotMatch_WhatIsMyCommand(bs: usize, _match: &mut bot_match_t, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_NETNAME as usize];

    ClientName(g.bsr(bs).client, &mut netname);
    if Q_stricmp(&cstr(&netname), &cstr(&g.bsr(bs).teamleader)) != 0 {
        return;
    }
    g.bs(bs).forceorders = qtrue as c_int;
}

/*
==================
BotNearestVisibleItem
==================
*/
pub fn BotNearestVisibleItem(bs: usize, itemname: &CStr, goal: &mut bot_goal_t, g: &mut Game) -> f32 {
    let mut i: c_int;
    let mut name = [0 as c_char; 64];
    let mut tmpgoal: bot_goal_t = q3zero::zeroed();
    let mut dist: f32;
    let mut bestdist: f32;
    let mut dir: vec3_t = [0.0; 3];
    let mut trace: bsp_trace_t = q3zero::zeroed();

    bestdist = 999999.0;
    i = -1;
    loop {
        i = trap_BotGetLevelItemGoal(i, itemname, &mut tmpgoal, g);
        trap_BotGoalName(tmpgoal.number, &mut name);
        if Q_stricmp(itemname, &cstr(&name)) == 0 {
            VectorSubtract(&tmpgoal.origin, &g.bsr(bs).origin, &mut dir);
            dist = VectorLength(&dir);
            if dist < bestdist {
                //trace from start to end
                let eye = g.bsr(bs).eye;
                let client = g.bsr(bs).client;
                BotAI_Trace(
                    &mut trace,
                    &eye,
                    &vec3_origin,
                    &vec3_origin,
                    &tmpgoal.origin,
                    client,
                    CONTENTS_SOLID | CONTENTS_PLAYERCLIP,
                    g,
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
pub fn BotMatch_WhereAreYou(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
    let mut dist: f32;
    let mut bestdist: f32;
    let mut bestitem: c_int;
    let redtt: c_int;
    let bluett: c_int;
    let client: c_int;
    let mut goal: bot_goal_t = q3zero::zeroed();
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let nearbyitems: &[&CStr] = &[
        c"Shotgun",
        c"Grenade Launcher",
        c"Rocket Launcher",
        c"Plasmagun",
        c"Railgun",
        c"Lightning Gun",
        c"BFG10K",
        c"Quad Damage",
        c"Regeneration",
        c"Battle Suit",
        c"Speed",
        c"Invisibility",
        c"Flight",
        c"Armor",
        c"Heavy Armor",
        c"Red Flag",
        c"Blue Flag",
        #[cfg(missionpack)]
        c"Nailgun",
        #[cfg(missionpack)]
        c"Prox Launcher",
        #[cfg(missionpack)]
        c"Chaingun",
        #[cfg(missionpack)]
        c"Scout",
        #[cfg(missionpack)]
        c"Guard",
        #[cfg(missionpack)]
        c"Doubler",
        #[cfg(missionpack)]
        c"Ammo Regen",
        #[cfg(missionpack)]
        c"Neutral Flag",
        #[cfg(missionpack)]
        c"Red Obelisk",
        #[cfg(missionpack)]
        c"Blue Obelisk",
        #[cfg(missionpack)]
        c"Neutral Obelisk",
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
        dist = BotNearestVisibleItem(bs, nearbyitems[i], &mut goal, g);
        if dist < bestdist {
            bestdist = dist;
            bestitem = i as c_int;
        }
    }
    if bestitem != -1 {
        let item = nearbyitems[bestitem as usize];
        // the base the bot is nearest to: the flags in CTF (and one flag
        // CTF), the obelisks in Obelisk and Harvester
        let bases: Option<(c_int, c_int)> =
            if g.ai.gametype == GT_CTF || (cfg!(missionpack) && g.ai.gametype == GT_1FCTF) {
                Some((g.ai.ctf_redflag.areanum, g.ai.ctf_blueflag.areanum))
            } else {
                obelisk_areas(g)
            };
        if let Some((redarea, bluearea)) = bases {
            redtt = trap_AAS_AreaTravelTimeToGoalArea(g.bsr(bs).areanum, &g.bsr(bs).origin, redarea, TFL_DEFAULT);
            bluett = trap_AAS_AreaTravelTimeToGoalArea(g.bsr(bs).areanum, &g.bsr(bs).origin, bluearea, TFL_DEFAULT);
            if (redtt as f32) < redtt.wrapping_add(bluett) as f32 * 0.4 {
                botai_initial_chat!(g, bs, c"teamlocation", item, c"red");
            } else if (bluett as f32) < redtt.wrapping_add(bluett) as f32 * 0.4 {
                botai_initial_chat!(g, bs, c"teamlocation", item, c"blue");
            } else {
                botai_initial_chat!(g, bs, c"location", item);
            }
        } else {
            botai_initial_chat!(g, bs, c"location", item);
        }
        trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
        client = ClientFromName(&cstr(&netname), g);
        trap_BotEnterChat(g.bsr(bs).cs, client, CHAT_TELL, g);
    }
}

/// BotMatch_WhereAreYou's MISSIONPACK case: in Obelisk and Harvester the
/// areas of the red and blue obelisks
#[cfg(missionpack)]
fn obelisk_areas(g: &mut Game) -> Option<(c_int, c_int)> {
    if g.ai.gametype == GT_OBELISK || g.ai.gametype == GT_HARVESTER {
        Some((g.ai.redobelisk.areanum, g.ai.blueobelisk.areanum))
    } else {
        None
    }
}
#[cfg(not(missionpack))]
fn obelisk_areas(_g: &mut Game) -> Option<(c_int, c_int)> {
    None
}

/*
==================
BotMatch_LeadTheWay
==================
*/
pub fn BotMatch_LeadTheWay(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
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
    if match_.subtype & ST_SOMEONE != 0 {
        //get the team mate name
        trap_BotMatchVariable(&mut *match_, TEAMMATE, &mut teammate);
        client = FindClientByName(&cstr(&teammate), g);
        //if this is the bot self
        if client == g.bsr(bs).client {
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
        client = ClientFromName(&cstr(&netname), g);
        other = qfalse as c_int;
    }
    //if the bot doesn't know who to help (FindClientByName returned -1)
    if client < 0 {
        botai_initial_chat!(g, bs, c"whois", cstr(&netname));
        trap_BotEnterChat(g.bsr(bs).cs, g.bsr(bs).client, CHAT_TEAM, g);
        return;
    }
    //
    g.bs(bs).lead_teamgoal.entitynum = -1;
    BotEntityInfo(client, &mut entinfo);
    //if info is valid (in PVS)
    if entinfo.valid != 0 {
        areanum = BotPointAreaNum(&mut entinfo.origin);
        if areanum != 0 {
            // && trap_AAS_AreaReachability(areanum)) {
            g.bs(bs).lead_teamgoal.entitynum = client;
            g.bs(bs).lead_teamgoal.areanum = areanum;
            VectorCopy(&entinfo.origin, &mut g.bs(bs).lead_teamgoal.origin);
            VectorSet(&mut g.bs(bs).lead_teamgoal.mins, -8.0, -8.0, -8.0);
            VectorSet(&mut g.bs(bs).lead_teamgoal.maxs, 8.0, 8.0, 8.0);
        }
    }

    if g.bsr(bs).teamgoal.entitynum < 0 {
        if other != 0 {
            botai_initial_chat!(g, bs, c"whereis", cstr(&teammate));
        } else {
            botai_initial_chat!(g, bs, c"whereareyou", cstr(&netname));
        }
        trap_BotEnterChat(g.bsr(bs).cs, g.bsr(bs).client, CHAT_TEAM, g);
        return;
    }
    g.bs(bs).lead_teammate = client;
    g.bs(bs).lead_time = FloatTime(g) + TEAM_LEAD_TIME as f32;
    g.bs(bs).leadvisible_time = 0.0;
    g.bs(bs).leadmessage_time = -(FloatTime(g) + 2.0 * random());
}

/*
==================
BotMatch_Kill
==================
*/
pub fn BotMatch_Kill(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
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
    client = FindEnemyByName(bs, &cstr(&enemy), g);
    if client < 0 {
        botai_initial_chat!(g, bs, c"whois", cstr(&enemy));
        trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
        client = ClientFromName(&cstr(&netname), g);
        trap_BotEnterChat(g.bsr(bs).cs, client, CHAT_TELL, g);
        return;
    }
    g.bs(bs).teamgoal.entitynum = client;
    //set the time to send a message to the team mates
    g.bs(bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    g.bs(bs).ltgtype = LTG_KILL;
    //set the team goal time
    g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_KILL_SOMEONE as f32;
    //
    BotSetTeamStatus(bs, g);
}

/*
==================
BotMatch_CTF
==================
*/
pub fn BotMatch_CTF(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
    let mut flag = [0 as c_char; 128];
    let mut netname = [0 as c_char; MAX_NETNAME as usize];

    if g.ai.gametype == GT_CTF {
        trap_BotMatchVariable(&mut *match_, FLAG, &mut flag);
        if match_.subtype & ST_GOTFLAG != 0 {
            if Q_stricmp(&cstr(&flag), c"red") == 0 {
                g.bs(bs).redflagstatus = 1;
                if BotTeam(bs, g) == TEAM_BLUE {
                    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
                    g.bs(bs).flagcarrier = ClientFromName(&cstr(&netname), g);
                }
            } else {
                g.bs(bs).blueflagstatus = 1;
                if BotTeam(bs, g) == TEAM_RED {
                    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
                    g.bs(bs).flagcarrier = ClientFromName(&cstr(&netname), g);
                }
            }
            g.bs(bs).flagstatuschanged = 1;
            g.bs(bs).lastflagcapture_time = FloatTime(g);
        } else if match_.subtype & ST_CAPTUREDFLAG != 0 {
            g.bs(bs).redflagstatus = 0;
            g.bs(bs).blueflagstatus = 0;
            g.bs(bs).flagcarrier = 0;
            g.bs(bs).flagstatuschanged = 1;
        } else if match_.subtype & ST_RETURNEDFLAG != 0 {
            if Q_stricmp(&cstr(&flag), c"red") == 0 {
                g.bs(bs).redflagstatus = 0;
            } else {
                g.bs(bs).blueflagstatus = 0;
            }
            g.bs(bs).flagstatuschanged = 1;
        }
    } else if cfg!(missionpack) && g.ai.gametype == GT_1FCTF {
        if match_.subtype & ST_1FCTFGOTFLAG != 0 {
            trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
            g.bs(bs).flagcarrier = ClientFromName(&cstr(&netname), g);
        }
    }
}

pub fn BotMatch_EnterGame(_bs: usize, match_: &mut bot_match_t, g: &mut Game) {
    let client: c_int;
    let mut netname = [0 as c_char; MAX_NETNAME as usize];

    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    client = FindClientByName(&cstr(&netname), g);
    if client >= 0 {
        g.ai.notleader[client as usize] = qfalse as c_int;
    }
    //NOTE: eliza chats will catch this
    //Com_sprintf(buf, sizeof(buf), "heya %s", netname);
    //EA_Say(bs->client, buf);
}

pub fn BotMatch_NewLeader(bs: usize, match_: &mut bot_match_t, g: &mut Game) {
    let client: c_int;
    let mut netname = [0 as c_char; MAX_NETNAME as usize];

    trap_BotMatchVariable(&mut *match_, NETNAME, &mut netname);
    client = FindClientByName(&cstr(&netname), g);
    if BotSameTeam(bs, client, g) == 0 {
        return;
    }
    Q_strncpyz(&mut g.bs(bs).teamleader, &cstr(&netname));
}

/*
==================
BotMatchMessage
==================
*/
#[allow(unused_assignments)]
pub fn BotMatchMessage(bs: usize, message: &CStr, g: &mut Game) -> c_int {
    let mut match_: bot_match_t = q3zero::zeroed();

    match_.type_ = 0;
    //if it is an unknown message
    if trap_BotFindMatch(message, &mut match_, (MTCONTEXT_MISC | MTCONTEXT_INITIALTEAMCHAT | MTCONTEXT_CTF) as c_ulong)
        == 0
    {
        return qfalse as c_int;
    }
    //react to the found message
    match match_.type_ {
        MSG_HELP | MSG_ACCOMPANY => {
            //someone calling for help, someone calling for company
            BotMatch_HelpAccompany(bs, &mut match_, g);
        }
        MSG_DEFENDKEYAREA => {
            //teamplay defend a key area
            BotMatch_DefendKeyArea(bs, &mut match_, g);
        }
        MSG_CAMP => {
            //camp somewhere
            BotMatch_Camp(bs, &mut match_, g);
        }
        MSG_PATROL => {
            //patrol between several key areas
            BotMatch_Patrol(bs, &mut match_, g);
        }
        //CTF & 1FCTF
        MSG_GETFLAG => {
            //ctf get the enemy flag
            BotMatch_GetFlag(bs, &mut match_, g);
        }
        //CTF & 1FCTF & Obelisk & Harvester
        #[cfg(missionpack)]
        MSG_ATTACKENEMYBASE => {
            BotMatch_AttackEnemyBase(bs, &mut match_, g);
        }
        //Harvester
        #[cfg(missionpack)]
        MSG_HARVEST => {
            BotMatch_Harvest(bs, &mut match_, g);
        }
        //CTF & 1FCTF & Harvester
        MSG_RUSHBASE => {
            //ctf rush to the base
            BotMatch_RushBase(bs, &mut match_, g);
        }
        //CTF & 1FCTF
        MSG_RETURNFLAG => {
            BotMatch_ReturnFlag(bs, &mut match_, g);
        }
        //CTF & 1FCTF & Obelisk & Harvester
        MSG_TASKPREFERENCE => {
            BotMatch_TaskPreference(bs, &mut match_, g);
        }
        //CTF & 1FCTF
        MSG_CTF => {
            BotMatch_CTF(bs, &mut match_, g);
        }
        MSG_GETITEM => {
            BotMatch_GetItem(bs, &mut match_, g);
        }
        MSG_JOINSUBTEAM => {
            //join a sub team
            BotMatch_JoinSubteam(bs, &mut match_, g);
        }
        MSG_LEAVESUBTEAM => {
            //leave a sub team
            BotMatch_LeaveSubteam(bs, &mut match_, g);
        }
        MSG_WHICHTEAM => {
            BotMatch_WhichTeam(bs, &mut match_, g);
        }
        MSG_CHECKPOINT => {
            //remember a check point
            BotMatch_CheckPoint(bs, &mut match_, g);
        }
        MSG_CREATENEWFORMATION => {
            //start the creation of a new formation
            trap_EA_SayTeam(g.bsr(bs).client, c"the part of my brain to create formations has been damaged", g);
        }
        MSG_FORMATIONPOSITION => {
            //tell someone his/her position in the formation
            trap_EA_SayTeam(g.bsr(bs).client, c"the part of my brain to create formations has been damaged", g);
        }
        MSG_FORMATIONSPACE => {
            //set the formation space
            BotMatch_FormationSpace(bs, &mut match_, g);
        }
        MSG_DOFORMATION => {
            //form a certain formation
        }
        MSG_DISMISS => {
            //dismiss someone
            BotMatch_Dismiss(bs, &mut match_, g);
        }
        MSG_STARTTEAMLEADERSHIP => {
            //someone will become the team leader
            BotMatch_StartTeamLeaderShip(bs, &mut match_, g);
        }
        MSG_STOPTEAMLEADERSHIP => {
            //someone will stop being the team leader
            BotMatch_StopTeamLeaderShip(bs, &mut match_, g);
        }
        MSG_WHOISTEAMLAEDER => {
            BotMatch_WhoIsTeamLeader(bs, &mut match_, g);
        }
        MSG_WHATAREYOUDOING => {
            //ask a bot what he/she is doing
            BotMatch_WhatAreYouDoing(bs, &mut match_, g);
        }
        MSG_WHATISMYCOMMAND => {
            BotMatch_WhatIsMyCommand(bs, &mut match_, g);
        }
        MSG_WHEREAREYOU => {
            BotMatch_WhereAreYou(bs, &mut match_, g);
        }
        MSG_LEADTHEWAY => {
            BotMatch_LeadTheWay(bs, &mut match_, g);
        }
        MSG_KILL => {
            BotMatch_Kill(bs, &mut match_, g);
        }
        MSG_ENTERGAME => {
            //someone entered the game
            BotMatch_EnterGame(bs, &mut match_, g);
        }
        MSG_NEWLEADER => {
            BotMatch_NewLeader(bs, &mut match_, g);
        }
        MSG_WAIT => {}
        MSG_SUICIDE => {
            BotMatch_Suicide(bs, &mut match_, g);
        }
        _ => {
            botai_print!(PRT_MESSAGE, c"unknown match type\n");
        }
    }
    qtrue as c_int
}
