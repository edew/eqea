//! ai_team.c: the bot team leader. BotTeamAI makes sure every bot knows a
//! team leader (a human willing to lead, else it asks "who is team leader"
//! and after a while becomes the leader itself), and the leader gives its
//! team mates orders, by chat and (Team Arena) voice chat: groups in Team
//! Deathmatch, defenders and attackers in CTF (per flag status, passive or
//! aggressive strategy, team mates sorted by travel time to the base and
//! by their task preference), and under MISSIONPACK One Flag CTF,
//! Overload and Harvester. Also the team mates' task preferences
//! (ctftaskpreferences) and BotVoiceChat / BotVoiceChatOnly.
//!
//! Found in the C:
//! - BotTeamAI, becoming the team leader, ends the strncpy into
//!   bs->teamleader (32 chars) with `bs->teamleader[sizeof(bs->teamleader)]
//!   = '\0'`: one past the array, which is the lowest byte of the next
//!   field, askteamleader_time (gcc stores it there). Here the same byte of
//!   the bot state is zeroed, as an explicit write into askteamleader_time,
//!   so a netname of 32 characters or more stays terminated as in the C.
//! - BotClientTravelTimeToGoal dereferences the goal, which
//!   BotSortTeamMatesByBaseTravelTime leaves NULL in baseq3 outside CTF and
//!   1FCTF (no caller gets there: the orders that sort are CTF's): the C
//!   would crash; here that is a G_Error. It also reads the player state
//!   BotAI_GetClientState did not fill when the client's entity is not in
//!   use (a configstring without an entity): uninitialised stack in the C,
//!   a zeroed player state here.
//! - BotCTFOrders_BothFlagsNotAtBase and BotCTFOrders_FlagNotAtBase switch
//!   on bs->numteammates but index the team mates they sorted themselves:
//!   with fewer of those than bs->numteammates they read uninitialised
//!   entries of teammates[] (BotTeamAI always sets bs->numteammates to the
//!   same count first, so that does not happen from there). Here the arrays
//!   start zeroed. The same in Bot1FCTFOrders_TeamHasFlag (aggressive, 3 or
//!   more team mates) when bs->flagcarrier is -1: ClientName refuses the
//!   client and carriername stays uninitialised, then is sent in the chat;
//!   here it is the empty string.
//! - BotSortTeamMatesByBaseTravelTime is passed sizeof(teammates) (256) as
//!   the size of the 64 entry arrays: harmless, there are at most 64
//!   clients.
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
unsafe fn FloatTime(g: &mut Game) -> f32 {
    g.ai.floattime
}

// ../../ui/menudef.h: the voice chats
const VOICECHAT_GETFLAG: *mut c_char = s!("getflag"); // command someone to get the flag
#[cfg_attr(not(missionpack), allow(dead_code))] // used by MISSIONPACK code only
const VOICECHAT_OFFENSE: *mut c_char = s!("offense"); // command someone to go on offense
const VOICECHAT_DEFEND: *mut c_char = s!("defend"); // command someone to go on defense
const VOICECHAT_FOLLOWME: *mut c_char = s!("followme"); // command someone to follow you
const VOICECHAT_RETURNFLAG: *mut c_char = s!("returnflag"); // command someone to return our flag
const VOICECHAT_FOLLOWFLAGCARRIER: *mut c_char = s!("followflagcarrier"); // command someone to follow the flag carrier
const VOICECHAT_STARTLEADER: *mut c_char = s!("startleader"); // I'm the leader

//ctf task preferences for a client
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bot_ctftaskpreference_s {
    pub name: [c_char; 36],
    pub preference: c_int,
}
pub type bot_ctftaskpreference_t = bot_ctftaskpreference_s;

/*
==================
BotValidTeamLeader
==================
*/
pub unsafe fn BotValidTeamLeader(bs: *mut bot_state_t, g: &mut Game) -> c_int {
    if strlen((*bs).teamleader.as_ptr()) == 0 {
        return qfalse as c_int;
    }
    if ClientFromName((*bs).teamleader.as_mut_ptr(), g) == -1 {
        return qfalse as c_int;
    }
    qtrue as c_int
}

/*
==================
BotNumTeamMates
==================
*/
pub unsafe fn BotNumTeamMates(bs: *mut bot_state_t, g: &mut Game) -> c_int {
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];

    if g.ai.BotNumTeamMates_maxclients == 0 {
        g.ai.BotNumTeamMates_maxclients = trap_Cvar_VariableIntegerValue(c"sv_maxclients");
    }

    let mut numplayers: c_int = 0;
    let mut i: c_int = 0;
    while i < g.ai.BotNumTeamMates_maxclients && i < MAX_CLIENTS {
        trap_GetConfigstring(CS_PLAYERS + i, &mut buf);
        //if no config string or no name
        if strlen(buf.as_ptr()) == 0 || strlen(Info_ValueForKey(buf.as_ptr(), c!("n"))) == 0 {
            i += 1;
            continue;
        }
        //skip spectators
        if atoi(Info_ValueForKey(buf.as_ptr(), c!("t"))) == TEAM_SPECTATOR as c_int {
            i += 1;
            continue;
        }
        //
        if BotSameTeam(bs, i, g) != 0 {
            numplayers += 1;
        }
        i += 1;
    }
    numplayers
}

/*
==================
BotClientTravelTimeToGoal
==================
*/
pub unsafe extern "C-unwind" fn BotClientTravelTimeToGoal(client: c_int, goal: *mut bot_goal_t) -> c_int {
    let mut ps: playerState_t = core::mem::zeroed();

    BotAI_GetClientState(client, &mut ps);
    let areanum = BotPointAreaNum(ps.origin.as_mut_ptr());
    if areanum == 0 {
        return 1;
    }
    if goal.is_null() {
        // the C dereferences NULL here (see the module comment)
        g_error!(c!("BotClientTravelTimeToGoal: no goal"));
    }
    trap_AAS_AreaTravelTimeToGoalArea(areanum, &ps.origin, (*goal).areanum, TFL_DEFAULT)
}

/*
==================
BotSortTeamMatesByBaseTravelTime
==================
*/
#[allow(unused_assignments)]
pub unsafe fn BotSortTeamMatesByBaseTravelTime(
    bs: *mut bot_state_t,
    teammates: *mut c_int,
    maxteammates: c_int,
    g: &mut Game,
) -> c_int {
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];
    let mut traveltimes = [0 as c_int; MAX_CLIENTS as usize];
    let mut goal: *mut bot_goal_t = null_mut();

    if g.ai.gametype == GT_CTF as c_int || g.ai.gametype == GT_1FCTF as c_int {
        if BotTeam(bs) == TEAM_RED as c_int {
            goal = addr_of_mut!(g.ai.ctf_redflag);
        } else {
            goal = addr_of_mut!(g.ai.ctf_blueflag);
        }
    } else {
        #[cfg(missionpack)]
        {
            if BotTeam(bs) == TEAM_RED as c_int {
                goal = addr_of_mut!(g.ai.redobelisk);
            } else {
                goal = addr_of_mut!(g.ai.blueobelisk);
            }
        }
    }
    if g.ai.BotSortTeamMatesByBaseTravelTime_maxclients == 0 {
        g.ai.BotSortTeamMatesByBaseTravelTime_maxclients = trap_Cvar_VariableIntegerValue(c"sv_maxclients");
    }

    let mut numteammates: c_int = 0;
    let mut i: c_int = 0;
    while i < g.ai.BotSortTeamMatesByBaseTravelTime_maxclients && i < MAX_CLIENTS {
        trap_GetConfigstring(CS_PLAYERS + i, &mut buf);
        //if no config string or no name
        if strlen(buf.as_ptr()) == 0 || strlen(Info_ValueForKey(buf.as_ptr(), c!("n"))) == 0 {
            i += 1;
            continue;
        }
        //skip spectators
        if atoi(Info_ValueForKey(buf.as_ptr(), c!("t"))) == TEAM_SPECTATOR as c_int {
            i += 1;
            continue;
        }
        //
        if BotSameTeam(bs, i, g) != 0 {
            //
            let traveltime = BotClientTravelTimeToGoal(i, goal);
            //
            let mut j: c_int = 0;
            while j < numteammates {
                if traveltime < traveltimes[j as usize] {
                    let mut k = numteammates;
                    while k > j {
                        traveltimes[k as usize] = traveltimes[(k - 1) as usize];
                        *teammates.add(k as usize) = *teammates.add((k - 1) as usize);
                        k -= 1;
                    }
                    break;
                }
                j += 1;
            }
            traveltimes[j as usize] = traveltime;
            *teammates.add(j as usize) = i;
            numteammates += 1;
            if numteammates >= maxteammates {
                break;
            }
        }
        i += 1;
    }
    numteammates
}

/*
==================
BotSetTeamMateTaskPreference
==================
*/
pub unsafe fn BotSetTeamMateTaskPreference(_bs: *mut bot_state_t, teammate: c_int, preference: c_int, g: &mut Game) {
    let mut teammatename = [0 as c_char; MAX_NETNAME as usize];

    g.ai.ctftaskpreferences[teammate as usize].preference = preference;
    ClientName(teammate, teammatename.as_mut_ptr(), size_of_val(&teammatename) as c_int);
    strcpy(g.ai.ctftaskpreferences[teammate as usize].name.as_mut_ptr(), teammatename.as_ptr());
}

/*
==================
BotGetTeamMateTaskPreference
==================
*/
pub unsafe fn BotGetTeamMateTaskPreference(_bs: *mut bot_state_t, teammate: c_int, g: &mut Game) -> c_int {
    let mut teammatename = [0 as c_char; MAX_NETNAME as usize];

    if g.ai.ctftaskpreferences[teammate as usize].preference == 0 {
        return 0;
    }
    ClientName(teammate, teammatename.as_mut_ptr(), size_of_val(&teammatename) as c_int);
    if Q_stricmp(teammatename.as_ptr(), g.ai.ctftaskpreferences[teammate as usize].name.as_ptr()) != 0 {
        return 0;
    }
    g.ai.ctftaskpreferences[teammate as usize].preference
}

/*
==================
BotSortTeamMatesByTaskPreference
==================
*/
pub unsafe fn BotSortTeamMatesByTaskPreference(
    bs: *mut bot_state_t,
    teammates: *mut c_int,
    mut numteammates: c_int,
    g: &mut Game,
) -> c_int {
    let mut defenders = [0 as c_int; MAX_CLIENTS as usize];
    let mut attackers = [0 as c_int; MAX_CLIENTS as usize];
    let mut roamers = [0 as c_int; MAX_CLIENTS as usize];

    let mut numdefenders: c_int = 0;
    let mut numattackers: c_int = 0;
    let mut numroamers: c_int = 0;
    for i in 0..numteammates.max(0) as usize {
        let preference = BotGetTeamMateTaskPreference(bs, *teammates.add(i), g);
        if preference & TEAMTP_DEFENDER != 0 {
            defenders[numdefenders as usize] = *teammates.add(i);
            numdefenders += 1;
        } else if preference & TEAMTP_ATTACKER != 0 {
            attackers[numattackers as usize] = *teammates.add(i);
            numattackers += 1;
        } else {
            roamers[numroamers as usize] = *teammates.add(i);
            numroamers += 1;
        }
    }
    numteammates = 0;
    //defenders at the front of the list
    memcpy(
        teammates.add(numteammates as usize) as *mut c_void,
        defenders.as_ptr() as *const c_void,
        numdefenders as usize * size_of::<c_int>(),
    );
    numteammates += numdefenders;
    //roamers in the middle
    memcpy(
        teammates.add(numteammates as usize) as *mut c_void,
        roamers.as_ptr() as *const c_void,
        numroamers as usize * size_of::<c_int>(),
    );
    numteammates += numroamers;
    //attacker in the back of the list
    memcpy(
        teammates.add(numteammates as usize) as *mut c_void,
        attackers.as_ptr() as *const c_void,
        numattackers as usize * size_of::<c_int>(),
    );
    numteammates += numattackers;

    numteammates
}

/*
==================
BotSayTeamOrders
==================
*/
pub unsafe extern "C-unwind" fn BotSayTeamOrderAlways(bs: *mut bot_state_t, toclient: c_int) {
    let mut teamchat = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut buf = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut name = [0 as c_char; MAX_NETNAME as usize];

    //if the bot is talking to itself
    if (*bs).client == toclient {
        //don't show the message just put it in the console message queue
        trap_BotGetChatMessage((*bs).cs, &mut buf);
        ClientName((*bs).client, name.as_mut_ptr(), size_of_val(&name) as c_int);
        // EC"(%s"EC")"EC": %s"
        com_sprintf!(
            teamchat.as_mut_ptr(),
            size_of_val(&teamchat) as c_int,
            c!("\x19(%s\x19)\x19: %s"),
            name.as_ptr(),
            buf.as_ptr(),
        );
        trap_BotQueueConsoleMessage((*bs).cs, CMS_CHAT, cs(teamchat.as_mut_ptr()));
    } else {
        trap_BotEnterChat((*bs).cs, toclient, CHAT_TELL);
    }
}

/*
==================
BotSayTeamOrders
==================
*/
#[allow(unused_variables)]
pub unsafe extern "C-unwind" fn BotSayTeamOrder(bs: *mut bot_state_t, toclient: c_int) {
    #[cfg(missionpack)]
    {
        // voice chats only
        let mut buf = [0 as c_char; MAX_MESSAGE_SIZE as usize];

        trap_BotGetChatMessage((*bs).cs, &mut buf);
    }
    #[cfg(not(missionpack))]
    {
        BotSayTeamOrderAlways(bs, toclient);
    }
}

/*
==================
BotVoiceChat
==================
*/
#[allow(unused_variables)]
pub unsafe extern "C-unwind" fn BotVoiceChat(bs: *mut bot_state_t, toclient: c_int, voicechat: *mut c_char) {
    #[cfg(missionpack)]
    {
        if toclient == -1 {
            // voice only say team
            trap_EA_Command((*bs).client, cs(va!(c!("vsay_team %s"), voicechat)));
        } else {
            // voice only tell single player
            trap_EA_Command((*bs).client, cs(va!(c!("vtell %d %s"), toclient, voicechat)));
        }
    }
}

/*
==================
BotVoiceChatOnly
==================
*/
#[allow(unused_variables)]
pub unsafe extern "C-unwind" fn BotVoiceChatOnly(bs: *mut bot_state_t, toclient: c_int, voicechat: *mut c_char) {
    #[cfg(missionpack)]
    {
        if toclient == -1 {
            // voice only say team
            trap_EA_Command((*bs).client, cs(va!(c!("vosay_team %s"), voicechat)));
        } else {
            // voice only tell single player
            trap_EA_Command((*bs).client, cs(va!(c!("votell %d %s"), toclient, voicechat)));
        }
    }
}

/*
==================
BotSayVoiceTeamOrder
==================
*/
#[allow(unused_variables)]
pub unsafe extern "C-unwind" fn BotSayVoiceTeamOrder(bs: *mut bot_state_t, toclient: c_int, voicechat: *mut c_char) {
    #[cfg(missionpack)]
    {
        BotVoiceChat(bs, toclient, voicechat);
    }
}

/// `ClientName(client, name, sizeof(name))` for the MAX_NETNAME buffers
#[inline(always)]
unsafe fn client_name(client: c_int, name: &mut [c_char; MAX_NETNAME as usize]) {
    ClientName(client, name.as_mut_ptr(), MAX_NETNAME);
}

/// `(int) (float) n * f + 0.5`: the cast binds to n, the rest is double
#[inline(always)]
fn share(n: c_int, f: f64) -> c_int {
    c_dtoi(n as f32 as f64 * f + 0.5)
}

/*
==================
BotCTFOrders
==================
*/
pub unsafe fn BotCTFOrders_BothFlagsNotAtBase(bs: *mut bot_state_t, g: &mut Game) {
    let mut teammates = [0 as c_int; MAX_CLIENTS as usize];
    let mut name = [0 as c_char; MAX_NETNAME as usize];
    let mut carriername = [0 as c_char; MAX_NETNAME as usize];
    let other: c_int;
    let tm = teammates.as_mut_ptr();

    let numteammates = BotSortTeamMatesByBaseTravelTime(bs, tm, size_of_val(&teammates) as c_int, g);
    BotSortTeamMatesByTaskPreference(bs, tm, numteammates, g);
    //different orders based on the number of team mates
    match (*bs).numteammates {
        1 => {}
        2 => {
            //tell the one not carrying the flag to attack the enemy base
            if teammates[0] != (*bs).flagcarrier {
                other = teammates[0];
            } else {
                other = teammates[1];
            }
            client_name(other, &mut name);
            botai_initial_chat!(g, bs, s!("cmd_getflag"), name.as_ptr(), null_mut::<c_char>());
            BotSayTeamOrder(bs, other);
            BotSayVoiceTeamOrder(bs, other, VOICECHAT_GETFLAG);
        }
        3 => {
            //tell the one closest to the base not carrying the flag to accompany the flag carrier
            let mut other = if teammates[0] != (*bs).flagcarrier { teammates[0] } else { teammates[1] };
            client_name(other, &mut name);
            if (*bs).flagcarrier != -1 {
                client_name((*bs).flagcarrier, &mut carriername);
                if (*bs).flagcarrier == (*bs).client {
                    botai_initial_chat!(g, bs, s!("cmd_accompanyme"), name.as_ptr(), null_mut::<c_char>());
                    BotSayVoiceTeamOrder(bs, other, VOICECHAT_FOLLOWME);
                } else {
                    botai_initial_chat!(
                        g,
                        bs,
                        s!("cmd_accompany"),
                        name.as_ptr(),
                        carriername.as_ptr(),
                        null_mut::<c_char>(),
                    );
                    BotSayVoiceTeamOrder(bs, other, VOICECHAT_FOLLOWFLAGCARRIER);
                }
            } else {
                //
                botai_initial_chat!(g, bs, s!("cmd_getflag"), name.as_ptr(), null_mut::<c_char>());
                BotSayVoiceTeamOrder(bs, other, VOICECHAT_GETFLAG);
            }
            BotSayTeamOrder(bs, other);
            //tell the one furthest from the the base not carrying the flag to get the enemy flag
            if teammates[2] != (*bs).flagcarrier {
                other = teammates[2];
            } else {
                other = teammates[1];
            }
            client_name(other, &mut name);
            botai_initial_chat!(g, bs, s!("cmd_getflag"), name.as_ptr(), null_mut::<c_char>());
            BotSayTeamOrder(bs, other);
            BotSayVoiceTeamOrder(bs, other, VOICECHAT_RETURNFLAG);
        }
        _ => {
            let mut defenders = share(numteammates, 0.4);
            if defenders > 4 {
                defenders = 4;
            }
            let mut attackers = share(numteammates, 0.5);
            if attackers > 5 {
                attackers = 5;
            }
            if (*bs).flagcarrier != -1 {
                client_name((*bs).flagcarrier, &mut carriername);
                for i in 0..defenders.max(0) as usize {
                    //
                    if teammates[i] == (*bs).flagcarrier {
                        continue;
                    }
                    //
                    client_name(teammates[i], &mut name);
                    if (*bs).flagcarrier == (*bs).client {
                        botai_initial_chat!(g, bs, s!("cmd_accompanyme"), name.as_ptr(), null_mut::<c_char>());
                        BotSayVoiceTeamOrder(bs, teammates[i], VOICECHAT_FOLLOWME);
                    } else {
                        botai_initial_chat!(
                            g,
                            bs,
                            s!("cmd_accompany"),
                            name.as_ptr(),
                            carriername.as_ptr(),
                            null_mut::<c_char>(),
                        );
                        BotSayVoiceTeamOrder(bs, teammates[i], VOICECHAT_FOLLOWFLAGCARRIER);
                    }
                    BotSayTeamOrder(bs, teammates[i]);
                }
            } else {
                for i in 0..defenders.max(0) as usize {
                    //
                    if teammates[i] == (*bs).flagcarrier {
                        continue;
                    }
                    //
                    client_name(teammates[i], &mut name);
                    botai_initial_chat!(g, bs, s!("cmd_getflag"), name.as_ptr(), null_mut::<c_char>());
                    BotSayVoiceTeamOrder(bs, teammates[i], VOICECHAT_GETFLAG);
                    BotSayTeamOrder(bs, teammates[i]);
                }
            }
            for i in 0..attackers.max(0) {
                let t = teammates[(numteammates - i - 1) as usize];
                //
                if t == (*bs).flagcarrier {
                    continue;
                }
                //
                client_name(t, &mut name);
                botai_initial_chat!(g, bs, s!("cmd_getflag"), name.as_ptr(), null_mut::<c_char>());
                BotSayTeamOrder(bs, t);
                BotSayVoiceTeamOrder(bs, t, VOICECHAT_RETURNFLAG);
            }
            //
        }
    }
}

/// `ClientName(t, name); BotAI_BotInitialChat(bs, cmd, name, NULL);
/// BotSayTeamOrder(bs, t); BotSayVoiceTeamOrder(bs, v, voice);`: the order
/// the C repeats for each team mate it commands (v is the team mate except
/// where the C names another).
#[inline(always)]
unsafe fn order(
    bs: *mut bot_state_t,
    name: &mut [c_char; MAX_NETNAME as usize],
    t: c_int,
    cmd: *mut c_char,
    v: c_int,
    voice: *mut c_char,
    g: &mut Game,
) {
    client_name(t, name);
    botai_initial_chat!(g, bs, cmd, name.as_ptr(), null_mut::<c_char>());
    BotSayTeamOrder(bs, t);
    BotSayVoiceTeamOrder(bs, v, voice);
}

/*
==================
BotCTFOrders
==================
*/
pub unsafe fn BotCTFOrders_FlagNotAtBase(bs: *mut bot_state_t, g: &mut Game) {
    let mut teammates = [0 as c_int; MAX_CLIENTS as usize];
    let mut name = [0 as c_char; MAX_NETNAME as usize];
    let tm = teammates.as_mut_ptr();

    let numteammates = BotSortTeamMatesByBaseTravelTime(bs, tm, size_of_val(&teammates) as c_int, g);
    BotSortTeamMatesByTaskPreference(bs, tm, numteammates, g);
    //passive strategy
    if (*bs).ctfstrategy & CTFS_AGRESSIVE == 0 {
        //different orders based on the number of team mates
        match (*bs).numteammates {
            1 => {}
            2 => {
                //both will go for the enemy flag
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_GETFLAG, g);
                //
                order(bs, &mut name, teammates[1], s!("cmd_getflag"), teammates[1], VOICECHAT_GETFLAG, g);
            }
            3 => {
                //keep one near the base for when the flag is returned
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the other two get the flag
                order(bs, &mut name, teammates[1], s!("cmd_getflag"), teammates[1], VOICECHAT_GETFLAG, g);
                //
                order(bs, &mut name, teammates[2], s!("cmd_getflag"), teammates[2], VOICECHAT_GETFLAG, g);
            }
            _ => {
                //keep some people near the base for when the flag is returned
                let mut defenders = share(numteammates, 0.3);
                if defenders > 3 {
                    defenders = 3;
                }
                let mut attackers = share(numteammates, 0.7);
                if attackers > 6 {
                    attackers = 6;
                }
                for i in 0..defenders.max(0) as usize {
                    //
                    order(bs, &mut name, teammates[i], s!("cmd_defendbase"), teammates[i], VOICECHAT_DEFEND, g);
                }
                for i in 0..attackers.max(0) {
                    //
                    let t = teammates[(numteammates - i - 1) as usize];
                    order(bs, &mut name, t, s!("cmd_getflag"), teammates[0], VOICECHAT_GETFLAG, g);
                }
                //
            }
        }
    } else {
        //different orders based on the number of team mates
        match (*bs).numteammates {
            1 => {}
            2 => {
                //both will go for the enemy flag
                order(bs, &mut name, teammates[0], s!("cmd_getflag"), teammates[0], VOICECHAT_GETFLAG, g);
                //
                order(bs, &mut name, teammates[1], s!("cmd_getflag"), teammates[1], VOICECHAT_GETFLAG, g);
            }
            3 => {
                //everyone go for the flag
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_GETFLAG, g);
                //
                order(bs, &mut name, teammates[1], s!("cmd_getflag"), teammates[1], VOICECHAT_GETFLAG, g);
                //
                order(bs, &mut name, teammates[2], s!("cmd_getflag"), teammates[2], VOICECHAT_GETFLAG, g);
            }
            _ => {
                //keep some people near the base for when the flag is returned
                let mut defenders = share(numteammates, 0.2);
                if defenders > 2 {
                    defenders = 2;
                }
                let mut attackers = share(numteammates, 0.7);
                if attackers > 7 {
                    attackers = 7;
                }
                for i in 0..defenders.max(0) as usize {
                    //
                    order(bs, &mut name, teammates[i], s!("cmd_defendbase"), teammates[i], VOICECHAT_DEFEND, g);
                }
                for i in 0..attackers.max(0) {
                    //
                    let t = teammates[(numteammates - i - 1) as usize];
                    order(bs, &mut name, t, s!("cmd_getflag"), t, VOICECHAT_GETFLAG, g);
                }
                //
            }
        }
    }
}

/*
==================
BotCTFOrders
==================
*/
pub unsafe fn BotCTFOrders_EnemyFlagNotAtBase(bs: *mut bot_state_t, g: &mut Game) {
    let mut teammates = [0 as c_int; MAX_CLIENTS as usize];
    let mut name = [0 as c_char; MAX_NETNAME as usize];
    let mut carriername = [0 as c_char; MAX_NETNAME as usize];
    let mut other: c_int;
    let tm = teammates.as_mut_ptr();

    let numteammates = BotSortTeamMatesByBaseTravelTime(bs, tm, size_of_val(&teammates) as c_int, g);
    BotSortTeamMatesByTaskPreference(bs, tm, numteammates, g);
    //different orders based on the number of team mates
    match numteammates {
        1 => {}
        2 => {
            //tell the one not carrying the flag to defend the base
            if teammates[0] == (*bs).flagcarrier {
                other = teammates[1];
            } else {
                other = teammates[0];
            }
            order(bs, &mut name, other, s!("cmd_defendbase"), other, VOICECHAT_DEFEND, g);
        }
        3 => {
            //tell the one closest to the base not carrying the flag to defend the base
            if teammates[0] != (*bs).flagcarrier {
                other = teammates[0];
            } else {
                other = teammates[1];
            }
            order(bs, &mut name, other, s!("cmd_defendbase"), other, VOICECHAT_DEFEND, g);
            //tell the other also to defend the base
            if teammates[2] != (*bs).flagcarrier {
                other = teammates[2];
            } else {
                other = teammates[1];
            }
            order(bs, &mut name, other, s!("cmd_defendbase"), other, VOICECHAT_DEFEND, g);
        }
        _ => {
            //60% will defend the base
            let mut defenders = share(numteammates, 0.6);
            if defenders > 6 {
                defenders = 6;
            }
            //30% accompanies the flag carrier
            let mut attackers = share(numteammates, 0.3);
            if attackers > 3 {
                attackers = 3;
            }
            for i in 0..defenders.max(0) as usize {
                //
                if teammates[i] == (*bs).flagcarrier {
                    continue;
                }
                order(bs, &mut name, teammates[i], s!("cmd_defendbase"), teammates[i], VOICECHAT_DEFEND, g);
            }
            // if we have a flag carrier
            if (*bs).flagcarrier != -1 {
                client_name((*bs).flagcarrier, &mut carriername);
                for i in 0..attackers.max(0) {
                    let t = teammates[(numteammates - i - 1) as usize];
                    //
                    if t == (*bs).flagcarrier {
                        continue;
                    }
                    //
                    client_name(t, &mut name);
                    if (*bs).flagcarrier == (*bs).client {
                        botai_initial_chat!(g, bs, s!("cmd_accompanyme"), name.as_ptr(), null_mut::<c_char>());
                        BotSayVoiceTeamOrder(bs, t, VOICECHAT_FOLLOWME);
                    } else {
                        botai_initial_chat!(
                            g,
                            bs,
                            s!("cmd_accompany"),
                            name.as_ptr(),
                            carriername.as_ptr(),
                            null_mut::<c_char>(),
                        );
                        BotSayVoiceTeamOrder(bs, t, VOICECHAT_FOLLOWFLAGCARRIER);
                    }
                    BotSayTeamOrder(bs, t);
                }
            } else {
                for i in 0..attackers.max(0) {
                    let t = teammates[(numteammates - i - 1) as usize];
                    //
                    if t == (*bs).flagcarrier {
                        continue;
                    }
                    //
                    client_name(t, &mut name);
                    botai_initial_chat!(g, bs, s!("cmd_getflag"), name.as_ptr(), null_mut::<c_char>());
                    BotSayVoiceTeamOrder(bs, t, VOICECHAT_GETFLAG);
                    BotSayTeamOrder(bs, t);
                }
            }
            //
        }
    }
}

/*
==================
BotCTFOrders
==================
*/
pub unsafe fn BotCTFOrders_BothFlagsAtBase(bs: *mut bot_state_t, g: &mut Game) {
    let mut teammates = [0 as c_int; MAX_CLIENTS as usize];
    let mut name = [0 as c_char; MAX_NETNAME as usize];
    let tm = teammates.as_mut_ptr();

    //sort team mates by travel time to base
    let numteammates = BotSortTeamMatesByBaseTravelTime(bs, tm, size_of_val(&teammates) as c_int, g);
    //sort team mates by CTF preference
    BotSortTeamMatesByTaskPreference(bs, tm, numteammates, g);
    //passive strategy
    if (*bs).ctfstrategy & CTFS_AGRESSIVE == 0 {
        //different orders based on the number of team mates
        match numteammates {
            1 => {}
            2 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the other will get the flag
                order(bs, &mut name, teammates[1], s!("cmd_getflag"), teammates[1], VOICECHAT_GETFLAG, g);
            }
            3 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the second one closest to the base will defend the base
                order(bs, &mut name, teammates[1], s!("cmd_defendbase"), teammates[1], VOICECHAT_DEFEND, g);
                //the other will get the flag
                order(bs, &mut name, teammates[2], s!("cmd_getflag"), teammates[2], VOICECHAT_GETFLAG, g);
            }
            _ => {
                let mut defenders = share(numteammates, 0.5);
                if defenders > 5 {
                    defenders = 5;
                }
                let mut attackers = share(numteammates, 0.4);
                if attackers > 4 {
                    attackers = 4;
                }
                for i in 0..defenders.max(0) as usize {
                    //
                    order(bs, &mut name, teammates[i], s!("cmd_defendbase"), teammates[i], VOICECHAT_DEFEND, g);
                }
                for i in 0..attackers.max(0) {
                    //
                    let t = teammates[(numteammates - i - 1) as usize];
                    order(bs, &mut name, t, s!("cmd_getflag"), t, VOICECHAT_GETFLAG, g);
                }
                //
            }
        }
    } else {
        //different orders based on the number of team mates
        match numteammates {
            1 => {}
            2 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the other will get the flag
                order(bs, &mut name, teammates[1], s!("cmd_getflag"), teammates[1], VOICECHAT_GETFLAG, g);
            }
            3 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the others should go for the enemy flag
                order(bs, &mut name, teammates[1], s!("cmd_getflag"), teammates[1], VOICECHAT_GETFLAG, g);
                //
                order(bs, &mut name, teammates[2], s!("cmd_getflag"), teammates[2], VOICECHAT_GETFLAG, g);
            }
            _ => {
                let mut defenders = share(numteammates, 0.4);
                if defenders > 4 {
                    defenders = 4;
                }
                let mut attackers = share(numteammates, 0.5);
                if attackers > 5 {
                    attackers = 5;
                }
                for i in 0..defenders.max(0) as usize {
                    //
                    order(bs, &mut name, teammates[i], s!("cmd_defendbase"), teammates[i], VOICECHAT_DEFEND, g);
                }
                for i in 0..attackers.max(0) {
                    //
                    let t = teammates[(numteammates - i - 1) as usize];
                    order(bs, &mut name, t, s!("cmd_getflag"), t, VOICECHAT_GETFLAG, g);
                }
                //
            }
        }
    }
}

/*
==================
BotCTFOrders
==================
*/
pub unsafe fn BotCTFOrders(bs: *mut bot_state_t, g: &mut Game) {
    let flagstatus: c_int;

    //
    if BotTeam(bs) == TEAM_RED as c_int {
        flagstatus = (*bs).redflagstatus.wrapping_mul(2).wrapping_add((*bs).blueflagstatus);
    } else {
        flagstatus = (*bs).blueflagstatus.wrapping_mul(2).wrapping_add((*bs).redflagstatus);
    }
    //
    match flagstatus {
        0 => BotCTFOrders_BothFlagsAtBase(bs, g),
        1 => BotCTFOrders_EnemyFlagNotAtBase(bs, g),
        2 => BotCTFOrders_FlagNotAtBase(bs, g),
        3 => BotCTFOrders_BothFlagsNotAtBase(bs, g),
        _ => {}
    }
}

/*
==================
BotCreateGroup
==================
*/
pub unsafe fn BotCreateGroup(bs: *mut bot_state_t, teammates: *mut c_int, groupsize: c_int, g: &mut Game) {
    let mut name = [0 as c_char; MAX_NETNAME as usize];
    let mut leadername = [0 as c_char; MAX_NETNAME as usize];

    // the others in the group will follow the teammates[0]
    client_name(*teammates, &mut leadername);
    let mut i: c_int = 1;
    while i < groupsize {
        client_name(*teammates.add(i as usize), &mut name);
        if *teammates == (*bs).client {
            botai_initial_chat!(g, bs, s!("cmd_accompanyme"), name.as_ptr(), null_mut::<c_char>());
        } else {
            botai_initial_chat!(g, bs, s!("cmd_accompany"), name.as_ptr(), leadername.as_ptr(), null_mut::<c_char>());
        }
        BotSayTeamOrderAlways(bs, *teammates.add(i as usize));
        i += 1;
    }
}

/*
==================
BotTeamOrders

  FIXME: defend key areas?
==================
*/
pub unsafe fn BotTeamOrders(bs: *mut bot_state_t, g: &mut Game) {
    let mut teammates = [0 as c_int; MAX_CLIENTS as usize];
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];

    if g.ai.BotTeamOrders_maxclients == 0 {
        g.ai.BotTeamOrders_maxclients = trap_Cvar_VariableIntegerValue(c"sv_maxclients");
    }

    let mut numteammates: c_int = 0;
    let mut i: c_int = 0;
    while i < g.ai.BotTeamOrders_maxclients && i < MAX_CLIENTS {
        trap_GetConfigstring(CS_PLAYERS + i, &mut buf);
        //if no config string or no name
        if strlen(buf.as_ptr()) == 0 || strlen(Info_ValueForKey(buf.as_ptr(), c!("n"))) == 0 {
            i += 1;
            continue;
        }
        //skip spectators
        if atoi(Info_ValueForKey(buf.as_ptr(), c!("t"))) == TEAM_SPECTATOR as c_int {
            i += 1;
            continue;
        }
        //
        if BotSameTeam(bs, i, g) != 0 {
            teammates[numteammates as usize] = i;
            numteammates += 1;
        }
        i += 1;
    }
    //
    let tm = teammates.as_mut_ptr();
    match numteammates {
        1 => {}
        2 => {
            //nothing special
        }
        3 => {
            //have one follow another and one free roaming
            BotCreateGroup(bs, tm, 2, g);
        }
        4 => {
            BotCreateGroup(bs, tm, 2, g); //a group of 2
            BotCreateGroup(bs, tm.add(2), 2, g); //a group of 2
        }
        5 => {
            BotCreateGroup(bs, tm, 2, g); //a group of 2
            BotCreateGroup(bs, tm.add(2), 3, g); //a group of 3
        }
        _ => {
            if numteammates <= 10 {
                for i in 0..numteammates / 2 {
                    BotCreateGroup(bs, tm.add((i * 2) as usize), 2, g); //groups of 2
                }
            }
        }
    }
}

/*
==================
Bot1FCTFOrders_FlagAtCenter

  X% defend the base, Y% get the flag
==================
*/
#[cfg(missionpack)]
pub unsafe fn Bot1FCTFOrders_FlagAtCenter(bs: *mut bot_state_t, g: &mut Game) {
    let mut teammates = [0 as c_int; MAX_CLIENTS as usize];
    let mut name = [0 as c_char; MAX_NETNAME as usize];
    let tm = teammates.as_mut_ptr();

    //sort team mates by travel time to base
    let numteammates = BotSortTeamMatesByBaseTravelTime(bs, tm, size_of_val(&teammates) as c_int, g);
    //sort team mates by CTF preference
    BotSortTeamMatesByTaskPreference(bs, tm, numteammates, g);
    //passive strategy
    if (*bs).ctfstrategy & CTFS_AGRESSIVE == 0 {
        //different orders based on the number of team mates
        match numteammates {
            1 => {}
            2 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the other will get the flag
                order(bs, &mut name, teammates[1], s!("cmd_getflag"), teammates[1], VOICECHAT_GETFLAG, g);
            }
            3 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the second one closest to the base will defend the base
                order(bs, &mut name, teammates[1], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the other will get the flag
                order(bs, &mut name, teammates[2], s!("cmd_getflag"), teammates[2], VOICECHAT_GETFLAG, g);
            }
            _ => {
                //50% defend the base
                let mut defenders = share(numteammates, 0.5);
                if defenders > 5 {
                    defenders = 5;
                }
                //40% get the flag
                let mut attackers = share(numteammates, 0.4);
                if attackers > 4 {
                    attackers = 4;
                }
                for i in 0..defenders.max(0) as usize {
                    //
                    order(bs, &mut name, teammates[i], s!("cmd_defendbase"), teammates[i], VOICECHAT_DEFEND, g);
                }
                for i in 0..attackers.max(0) {
                    //
                    let t = teammates[(numteammates - i - 1) as usize];
                    order(bs, &mut name, t, s!("cmd_getflag"), t, VOICECHAT_GETFLAG, g);
                }
                //
            }
        }
    } else {
        //agressive
        //different orders based on the number of team mates
        match numteammates {
            1 => {}
            2 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the other will get the flag
                order(bs, &mut name, teammates[1], s!("cmd_getflag"), teammates[1], VOICECHAT_GETFLAG, g);
            }
            3 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the others should go for the enemy flag
                order(bs, &mut name, teammates[1], s!("cmd_getflag"), teammates[1], VOICECHAT_GETFLAG, g);
                //
                order(bs, &mut name, teammates[2], s!("cmd_getflag"), teammates[2], VOICECHAT_GETFLAG, g);
            }
            _ => {
                //30% defend the base
                let mut defenders = share(numteammates, 0.3);
                if defenders > 3 {
                    defenders = 3;
                }
                //60% get the flag
                let mut attackers = share(numteammates, 0.6);
                if attackers > 6 {
                    attackers = 6;
                }
                for i in 0..defenders.max(0) as usize {
                    //
                    order(bs, &mut name, teammates[i], s!("cmd_defendbase"), teammates[i], VOICECHAT_DEFEND, g);
                }
                for i in 0..attackers.max(0) {
                    //
                    let t = teammates[(numteammates - i - 1) as usize];
                    order(bs, &mut name, t, s!("cmd_getflag"), t, VOICECHAT_GETFLAG, g);
                }
                //
            }
        }
    }
}

/*
==================
Bot1FCTFOrders_TeamHasFlag

  X% towards neutral flag, Y% go towards enemy base and accompany flag carrier if visible
==================
*/
#[cfg(missionpack)]
pub unsafe fn Bot1FCTFOrders_TeamHasFlag(bs: *mut bot_state_t, g: &mut Game) {
    let mut teammates = [0 as c_int; MAX_CLIENTS as usize];
    let mut name = [0 as c_char; MAX_NETNAME as usize];
    let mut carriername = [0 as c_char; MAX_NETNAME as usize];
    let mut other: c_int;
    let tm = teammates.as_mut_ptr();

    //sort team mates by travel time to base
    let numteammates = BotSortTeamMatesByBaseTravelTime(bs, tm, size_of_val(&teammates) as c_int, g);
    //sort team mates by CTF preference
    BotSortTeamMatesByTaskPreference(bs, tm, numteammates, g);
    //passive strategy
    if (*bs).ctfstrategy & CTFS_AGRESSIVE == 0 {
        //different orders based on the number of team mates
        match numteammates {
            1 => {}
            2 => {
                //tell the one not carrying the flag to attack the enemy base
                if teammates[0] == (*bs).flagcarrier {
                    other = teammates[1];
                } else {
                    other = teammates[0];
                }
                order(bs, &mut name, other, s!("cmd_attackenemybase"), other, VOICECHAT_OFFENSE, g);
            }
            3 => {
                //tell the one closest to the base not carrying the flag to defend the base
                if teammates[0] != (*bs).flagcarrier {
                    other = teammates[0];
                } else {
                    other = teammates[1];
                }
                order(bs, &mut name, other, s!("cmd_defendbase"), other, VOICECHAT_DEFEND, g);
                //tell the one furthest from the base not carrying the flag to accompany the flag carrier
                if teammates[2] != (*bs).flagcarrier {
                    other = teammates[2];
                } else {
                    other = teammates[1];
                }
                client_name(other, &mut name);
                if (*bs).flagcarrier != -1 {
                    client_name((*bs).flagcarrier, &mut carriername);
                    if (*bs).flagcarrier == (*bs).client {
                        botai_initial_chat!(g, bs, s!("cmd_accompanyme"), name.as_ptr(), null_mut::<c_char>());
                        BotSayVoiceTeamOrder(bs, other, VOICECHAT_FOLLOWME);
                    } else {
                        botai_initial_chat!(
                            g,
                            bs,
                            s!("cmd_accompany"),
                            name.as_ptr(),
                            carriername.as_ptr(),
                            null_mut::<c_char>(),
                        );
                        BotSayVoiceTeamOrder(bs, other, VOICECHAT_FOLLOWFLAGCARRIER);
                    }
                } else {
                    //
                    botai_initial_chat!(g, bs, s!("cmd_getflag"), name.as_ptr(), null_mut::<c_char>());
                    BotSayVoiceTeamOrder(bs, other, VOICECHAT_GETFLAG);
                }
                BotSayTeamOrder(bs, other);
            }
            _ => {
                //30% will defend the base
                let mut defenders = share(numteammates, 0.3);
                if defenders > 3 {
                    defenders = 3;
                }
                //70% accompanies the flag carrier
                let mut attackers = share(numteammates, 0.7);
                if attackers > 7 {
                    attackers = 7;
                }
                for i in 0..defenders.max(0) as usize {
                    //
                    if teammates[i] == (*bs).flagcarrier {
                        continue;
                    }
                    order(bs, &mut name, teammates[i], s!("cmd_defendbase"), teammates[i], VOICECHAT_DEFEND, g);
                }
                if (*bs).flagcarrier != -1 {
                    client_name((*bs).flagcarrier, &mut carriername);
                    for i in 0..attackers.max(0) {
                        let t = teammates[(numteammates - i - 1) as usize];
                        //
                        if t == (*bs).flagcarrier {
                            continue;
                        }
                        //
                        client_name(t, &mut name);
                        if (*bs).flagcarrier == (*bs).client {
                            botai_initial_chat!(g, bs, s!("cmd_accompanyme"), name.as_ptr(), null_mut::<c_char>());
                            BotSayVoiceTeamOrder(bs, t, VOICECHAT_FOLLOWME);
                        } else {
                            botai_initial_chat!(
                                g,
                                bs,
                                s!("cmd_accompany"),
                                name.as_ptr(),
                                carriername.as_ptr(),
                                null_mut::<c_char>(),
                            );
                            BotSayVoiceTeamOrder(bs, t, VOICECHAT_FOLLOWFLAGCARRIER);
                        }
                        BotSayTeamOrder(bs, t);
                    }
                } else {
                    for i in 0..attackers.max(0) {
                        let t = teammates[(numteammates - i - 1) as usize];
                        //
                        if t == (*bs).flagcarrier {
                            continue;
                        }
                        //
                        order(bs, &mut name, t, s!("cmd_getflag"), t, VOICECHAT_GETFLAG, g);
                    }
                }
                //
            }
        }
    } else {
        //agressive
        //different orders based on the number of team mates
        match numteammates {
            1 => {}
            2 => {
                //tell the one not carrying the flag to defend the base
                if teammates[0] == (*bs).flagcarrier {
                    other = teammates[1];
                } else {
                    other = teammates[0];
                }
                order(bs, &mut name, other, s!("cmd_defendbase"), other, VOICECHAT_DEFEND, g);
            }
            3 => {
                //tell the one closest to the base not carrying the flag to defend the base
                if teammates[0] != (*bs).flagcarrier {
                    other = teammates[0];
                } else {
                    other = teammates[1];
                }
                order(bs, &mut name, other, s!("cmd_defendbase"), other, VOICECHAT_DEFEND, g);
                //tell the one furthest from the base not carrying the flag to accompany the flag carrier
                if teammates[2] != (*bs).flagcarrier {
                    other = teammates[2];
                } else {
                    other = teammates[1];
                }
                client_name(other, &mut name);
                client_name((*bs).flagcarrier, &mut carriername);
                if (*bs).flagcarrier == (*bs).client {
                    botai_initial_chat!(g, bs, s!("cmd_accompanyme"), name.as_ptr(), null_mut::<c_char>());
                    BotSayVoiceTeamOrder(bs, other, VOICECHAT_FOLLOWME);
                } else {
                    botai_initial_chat!(
                        g,
                        bs,
                        s!("cmd_accompany"),
                        name.as_ptr(),
                        carriername.as_ptr(),
                        null_mut::<c_char>(),
                    );
                    BotSayVoiceTeamOrder(bs, other, VOICECHAT_FOLLOWFLAGCARRIER);
                }
                BotSayTeamOrder(bs, other);
            }
            _ => {
                //20% will defend the base
                let mut defenders = share(numteammates, 0.2);
                if defenders > 2 {
                    defenders = 2;
                }
                //80% accompanies the flag carrier
                let mut attackers = share(numteammates, 0.8);
                if attackers > 8 {
                    attackers = 8;
                }
                for i in 0..defenders.max(0) as usize {
                    //
                    if teammates[i] == (*bs).flagcarrier {
                        continue;
                    }
                    order(bs, &mut name, teammates[i], s!("cmd_defendbase"), teammates[i], VOICECHAT_DEFEND, g);
                }
                client_name((*bs).flagcarrier, &mut carriername);
                for i in 0..attackers.max(0) {
                    let t = teammates[(numteammates - i - 1) as usize];
                    //
                    if t == (*bs).flagcarrier {
                        continue;
                    }
                    //
                    client_name(t, &mut name);
                    if (*bs).flagcarrier == (*bs).client {
                        botai_initial_chat!(g, bs, s!("cmd_accompanyme"), name.as_ptr(), null_mut::<c_char>());
                        BotSayVoiceTeamOrder(bs, t, VOICECHAT_FOLLOWME);
                    } else {
                        botai_initial_chat!(
                            g,
                            bs,
                            s!("cmd_accompany"),
                            name.as_ptr(),
                            carriername.as_ptr(),
                            null_mut::<c_char>(),
                        );
                        BotSayVoiceTeamOrder(bs, t, VOICECHAT_FOLLOWFLAGCARRIER);
                    }
                    BotSayTeamOrder(bs, t);
                }
                //
            }
        }
    }
}

/*
==================
Bot1FCTFOrders_EnemyHasFlag

  X% defend the base, Y% towards neutral flag
==================
*/
#[cfg(missionpack)]
pub unsafe fn Bot1FCTFOrders_EnemyHasFlag(bs: *mut bot_state_t, g: &mut Game) {
    let mut teammates = [0 as c_int; MAX_CLIENTS as usize];
    let mut name = [0 as c_char; MAX_NETNAME as usize];
    let tm = teammates.as_mut_ptr();

    //sort team mates by travel time to base
    let numteammates = BotSortTeamMatesByBaseTravelTime(bs, tm, size_of_val(&teammates) as c_int, g);
    //sort team mates by CTF preference
    BotSortTeamMatesByTaskPreference(bs, tm, numteammates, g);
    //passive strategy
    if (*bs).ctfstrategy & CTFS_AGRESSIVE == 0 {
        //different orders based on the number of team mates
        match numteammates {
            1 => {}
            2 => {
                //both defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //
                order(bs, &mut name, teammates[1], s!("cmd_defendbase"), teammates[1], VOICECHAT_DEFEND, g);
            }
            3 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the second one closest to the base will defend the base
                order(bs, &mut name, teammates[1], s!("cmd_defendbase"), teammates[1], VOICECHAT_DEFEND, g);
                //the other will also defend the base
                order(bs, &mut name, teammates[2], s!("cmd_defendbase"), teammates[2], VOICECHAT_DEFEND, g);
            }
            _ => {
                //80% will defend the base
                let mut defenders = share(numteammates, 0.8);
                if defenders > 8 {
                    defenders = 8;
                }
                //10% will try to return the flag
                let mut attackers = share(numteammates, 0.1);
                if attackers > 2 {
                    attackers = 2;
                }
                for i in 0..defenders.max(0) as usize {
                    //
                    order(bs, &mut name, teammates[i], s!("cmd_defendbase"), teammates[i], VOICECHAT_DEFEND, g);
                }
                for i in 0..attackers.max(0) {
                    //
                    let t = teammates[(numteammates - i - 1) as usize];
                    order(bs, &mut name, t, s!("cmd_returnflag"), t, VOICECHAT_GETFLAG, g);
                }
                //
            }
        }
    } else {
        //agressive
        //different orders based on the number of team mates
        match numteammates {
            1 => {}
            2 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the other will get the flag
                order(bs, &mut name, teammates[1], s!("cmd_defendbase"), teammates[1], VOICECHAT_DEFEND, g);
            }
            3 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the others should go for the enemy flag
                order(bs, &mut name, teammates[1], s!("cmd_defendbase"), teammates[1], VOICECHAT_DEFEND, g);
                //
                order(bs, &mut name, teammates[2], s!("cmd_returnflag"), teammates[2], VOICECHAT_GETFLAG, g);
            }
            _ => {
                //70% defend the base
                let mut defenders = share(numteammates, 0.7);
                if defenders > 8 {
                    defenders = 8;
                }
                //20% try to return the flag
                let mut attackers = share(numteammates, 0.2);
                if attackers > 2 {
                    attackers = 2;
                }
                for i in 0..defenders.max(0) as usize {
                    //
                    order(bs, &mut name, teammates[i], s!("cmd_defendbase"), teammates[i], VOICECHAT_DEFEND, g);
                }
                for i in 0..attackers.max(0) {
                    //
                    let t = teammates[(numteammates - i - 1) as usize];
                    order(bs, &mut name, t, s!("cmd_returnflag"), t, VOICECHAT_GETFLAG, g);
                }
                //
            }
        }
    }
}

/*
==================
Bot1FCTFOrders_EnemyDroppedFlag

  X% defend the base, Y% get the flag
==================
*/
#[cfg(missionpack)]
pub unsafe fn Bot1FCTFOrders_EnemyDroppedFlag(bs: *mut bot_state_t, g: &mut Game) {
    let mut teammates = [0 as c_int; MAX_CLIENTS as usize];
    let mut name = [0 as c_char; MAX_NETNAME as usize];
    let tm = teammates.as_mut_ptr();

    //sort team mates by travel time to base
    let numteammates = BotSortTeamMatesByBaseTravelTime(bs, tm, size_of_val(&teammates) as c_int, g);
    //sort team mates by CTF preference
    BotSortTeamMatesByTaskPreference(bs, tm, numteammates, g);
    //passive strategy
    if (*bs).ctfstrategy & CTFS_AGRESSIVE == 0 {
        //different orders based on the number of team mates
        match numteammates {
            1 => {}
            2 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the other will get the flag
                order(bs, &mut name, teammates[1], s!("cmd_getflag"), teammates[1], VOICECHAT_GETFLAG, g);
            }
            3 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the second one closest to the base will defend the base
                order(bs, &mut name, teammates[1], s!("cmd_defendbase"), teammates[1], VOICECHAT_DEFEND, g);
                //the other will get the flag
                order(bs, &mut name, teammates[2], s!("cmd_getflag"), teammates[2], VOICECHAT_GETFLAG, g);
            }
            _ => {
                //50% defend the base
                let mut defenders = share(numteammates, 0.5);
                if defenders > 5 {
                    defenders = 5;
                }
                //40% get the flag
                let mut attackers = share(numteammates, 0.4);
                if attackers > 4 {
                    attackers = 4;
                }
                for i in 0..defenders.max(0) as usize {
                    //
                    order(bs, &mut name, teammates[i], s!("cmd_defendbase"), teammates[i], VOICECHAT_DEFEND, g);
                }
                for i in 0..attackers.max(0) {
                    //
                    let t = teammates[(numteammates - i - 1) as usize];
                    order(bs, &mut name, t, s!("cmd_getflag"), t, VOICECHAT_GETFLAG, g);
                }
                //
            }
        }
    } else {
        //agressive
        //different orders based on the number of team mates
        match numteammates {
            1 => {}
            2 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the other will get the flag
                order(bs, &mut name, teammates[1], s!("cmd_getflag"), teammates[1], VOICECHAT_GETFLAG, g);
            }
            3 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the others should go for the enemy flag
                order(bs, &mut name, teammates[1], s!("cmd_getflag"), teammates[1], VOICECHAT_GETFLAG, g);
                //
                order(bs, &mut name, teammates[2], s!("cmd_getflag"), teammates[2], VOICECHAT_GETFLAG, g);
            }
            _ => {
                //30% defend the base
                let mut defenders = share(numteammates, 0.3);
                if defenders > 3 {
                    defenders = 3;
                }
                //60% get the flag
                let mut attackers = share(numteammates, 0.6);
                if attackers > 6 {
                    attackers = 6;
                }
                for i in 0..defenders.max(0) as usize {
                    //
                    order(bs, &mut name, teammates[i], s!("cmd_defendbase"), teammates[i], VOICECHAT_DEFEND, g);
                }
                for i in 0..attackers.max(0) {
                    //
                    let t = teammates[(numteammates - i - 1) as usize];
                    order(bs, &mut name, t, s!("cmd_getflag"), t, VOICECHAT_DEFEND, g);
                }
                //
            }
        }
    }
}

/*
==================
Bot1FCTFOrders
==================
*/
#[cfg(missionpack)]
pub unsafe fn Bot1FCTFOrders(bs: *mut bot_state_t, g: &mut Game) {
    match (*bs).neutralflagstatus {
        0 => Bot1FCTFOrders_FlagAtCenter(bs, g),
        1 => Bot1FCTFOrders_TeamHasFlag(bs, g),
        2 => Bot1FCTFOrders_EnemyHasFlag(bs, g),
        3 => Bot1FCTFOrders_EnemyDroppedFlag(bs, g),
        _ => {}
    }
}

/*
==================
BotObeliskOrders

  X% in defence Y% in offence
==================
*/
#[cfg(missionpack)]
pub unsafe fn BotObeliskOrders(bs: *mut bot_state_t, g: &mut Game) {
    let mut teammates = [0 as c_int; MAX_CLIENTS as usize];
    let mut name = [0 as c_char; MAX_NETNAME as usize];
    let tm = teammates.as_mut_ptr();

    //sort team mates by travel time to base
    let numteammates = BotSortTeamMatesByBaseTravelTime(bs, tm, size_of_val(&teammates) as c_int, g);
    //sort team mates by CTF preference
    BotSortTeamMatesByTaskPreference(bs, tm, numteammates, g);
    //passive strategy
    if (*bs).ctfstrategy & CTFS_AGRESSIVE == 0 {
        //different orders based on the number of team mates
        match numteammates {
            1 => {}
            2 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the other will attack the enemy base
                order(bs, &mut name, teammates[1], s!("cmd_attackenemybase"), teammates[1], VOICECHAT_OFFENSE, g);
            }
            3 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the one second closest to the base also defends the base
                order(bs, &mut name, teammates[1], s!("cmd_defendbase"), teammates[1], VOICECHAT_DEFEND, g);
                //the other one attacks the enemy base
                order(bs, &mut name, teammates[2], s!("cmd_attackenemybase"), teammates[2], VOICECHAT_OFFENSE, g);
            }
            _ => {
                //50% defend the base
                let mut defenders = share(numteammates, 0.5);
                if defenders > 5 {
                    defenders = 5;
                }
                //40% attack the enemy base
                let mut attackers = share(numteammates, 0.4);
                if attackers > 4 {
                    attackers = 4;
                }
                for i in 0..defenders.max(0) as usize {
                    //
                    order(bs, &mut name, teammates[i], s!("cmd_defendbase"), teammates[i], VOICECHAT_DEFEND, g);
                }
                for i in 0..attackers.max(0) {
                    //
                    let t = teammates[(numteammates - i - 1) as usize];
                    order(bs, &mut name, t, s!("cmd_attackenemybase"), t, VOICECHAT_OFFENSE, g);
                }
                //
            }
        }
    } else {
        //different orders based on the number of team mates
        match numteammates {
            1 => {}
            2 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the other will attack the enemy base
                order(bs, &mut name, teammates[1], s!("cmd_attackenemybase"), teammates[1], VOICECHAT_OFFENSE, g);
            }
            3 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the others attack the enemy base
                order(bs, &mut name, teammates[1], s!("cmd_attackenemybase"), teammates[1], VOICECHAT_OFFENSE, g);
                //
                order(bs, &mut name, teammates[2], s!("cmd_attackenemybase"), teammates[2], VOICECHAT_OFFENSE, g);
            }
            _ => {
                //30% defend the base
                let mut defenders = share(numteammates, 0.3);
                if defenders > 3 {
                    defenders = 3;
                }
                //70% attack the enemy base
                let mut attackers = share(numteammates, 0.7);
                if attackers > 7 {
                    attackers = 7;
                }
                for i in 0..defenders.max(0) as usize {
                    //
                    order(bs, &mut name, teammates[i], s!("cmd_defendbase"), teammates[i], VOICECHAT_DEFEND, g);
                }
                for i in 0..attackers.max(0) {
                    //
                    let t = teammates[(numteammates - i - 1) as usize];
                    order(bs, &mut name, t, s!("cmd_attackenemybase"), t, VOICECHAT_OFFENSE, g);
                }
                //
            }
        }
    }
}

/*
==================
BotHarvesterOrders

  X% defend the base, Y% harvest
==================
*/
#[cfg(missionpack)]
pub unsafe fn BotHarvesterOrders(bs: *mut bot_state_t, g: &mut Game) {
    let mut teammates = [0 as c_int; MAX_CLIENTS as usize];
    let mut name = [0 as c_char; MAX_NETNAME as usize];
    let tm = teammates.as_mut_ptr();

    //sort team mates by travel time to base
    let numteammates = BotSortTeamMatesByBaseTravelTime(bs, tm, size_of_val(&teammates) as c_int, g);
    //sort team mates by CTF preference
    BotSortTeamMatesByTaskPreference(bs, tm, numteammates, g);
    //passive strategy
    if (*bs).ctfstrategy & CTFS_AGRESSIVE == 0 {
        //different orders based on the number of team mates
        match numteammates {
            1 => {}
            2 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the other will harvest
                order(bs, &mut name, teammates[1], s!("cmd_harvest"), teammates[1], VOICECHAT_OFFENSE, g);
            }
            3 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the one second closest to the base also defends the base
                order(bs, &mut name, teammates[1], s!("cmd_defendbase"), teammates[1], VOICECHAT_DEFEND, g);
                //the other one goes harvesting
                order(bs, &mut name, teammates[2], s!("cmd_harvest"), teammates[2], VOICECHAT_OFFENSE, g);
            }
            _ => {
                //50% defend the base
                let mut defenders = share(numteammates, 0.5);
                if defenders > 5 {
                    defenders = 5;
                }
                //40% goes harvesting
                let mut attackers = share(numteammates, 0.4);
                if attackers > 4 {
                    attackers = 4;
                }
                for i in 0..defenders.max(0) as usize {
                    //
                    order(bs, &mut name, teammates[i], s!("cmd_defendbase"), teammates[i], VOICECHAT_DEFEND, g);
                }
                for i in 0..attackers.max(0) {
                    //
                    let t = teammates[(numteammates - i - 1) as usize];
                    order(bs, &mut name, t, s!("cmd_harvest"), t, VOICECHAT_OFFENSE, g);
                }
                //
            }
        }
    } else {
        //different orders based on the number of team mates
        match numteammates {
            1 => {}
            2 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the other will harvest
                order(bs, &mut name, teammates[1], s!("cmd_harvest"), teammates[1], VOICECHAT_OFFENSE, g);
            }
            3 => {
                //the one closest to the base will defend the base
                order(bs, &mut name, teammates[0], s!("cmd_defendbase"), teammates[0], VOICECHAT_DEFEND, g);
                //the others go harvesting
                order(bs, &mut name, teammates[1], s!("cmd_harvest"), teammates[1], VOICECHAT_OFFENSE, g);
                //
                order(bs, &mut name, teammates[2], s!("cmd_harvest"), teammates[2], VOICECHAT_OFFENSE, g);
            }
            _ => {
                //30% defend the base
                let mut defenders = share(numteammates, 0.3);
                if defenders > 3 {
                    defenders = 3;
                }
                //70% go harvesting
                let mut attackers = share(numteammates, 0.7);
                if attackers > 7 {
                    attackers = 7;
                }
                for i in 0..defenders.max(0) as usize {
                    //
                    order(bs, &mut name, teammates[i], s!("cmd_defendbase"), teammates[i], VOICECHAT_DEFEND, g);
                }
                for i in 0..attackers.max(0) {
                    //
                    let t = teammates[(numteammates - i - 1) as usize];
                    order(bs, &mut name, t, s!("cmd_harvest"), t, VOICECHAT_OFFENSE, g);
                }
                //
            }
        }
    }
}

/*
==================
FindHumanTeamLeader
==================
*/
pub unsafe fn FindHumanTeamLeader(bs: *mut bot_state_t, g: &mut Game) -> c_int {
    for i in 0..MAX_CLIENTS {
        if (*g_entity(i as usize)).inuse != 0 {
            // if this player is not a bot
            if (*g_entity(i as usize)).r.svFlags & SVF_BOT == 0 {
                // if this player is ok with being the leader
                if g.ai.notleader[i as usize] == 0 {
                    // if this player is on the same team
                    if BotSameTeam(bs, i, g) != 0 {
                        ClientName(i, (*bs).teamleader.as_mut_ptr(), size_of_val(&(*bs).teamleader) as c_int);
                        // if not yet ordered to do anything
                        if BotSetLastOrderedTask(bs, g) == 0 {
                            // go on defense by default
                            BotVoiceChat_Defend(bs, i, SAY_TELL, g);
                        }
                        return qtrue as c_int;
                    }
                }
            }
        }
    }
    qfalse as c_int
}

/*
==================
BotTeamAI
==================
*/
pub unsafe fn BotTeamAI(bs: *mut bot_state_t, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_NETNAME as usize];

    //
    if g.ai.gametype < GT_TEAM as c_int {
        return;
    }
    // make sure we've got a valid team leader
    if BotValidTeamLeader(bs, g) == 0 {
        //
        if FindHumanTeamLeader(bs, g) == 0 {
            //
            if (*bs).askteamleader_time == 0.0 && (*bs).becometeamleader_time == 0.0 {
                if (*bs).entergame_time + 10.0 > FloatTime(g) {
                    (*bs).askteamleader_time = FloatTime(g) + 5.0 + random() * 10.0;
                } else {
                    (*bs).becometeamleader_time = FloatTime(g) + 5.0 + random() * 10.0;
                }
            }
            if (*bs).askteamleader_time != 0.0 && (*bs).askteamleader_time < FloatTime(g) {
                // if asked for a team leader and no response
                botai_initial_chat!(g, bs, s!("whoisteamleader"), null_mut::<c_char>());
                trap_BotEnterChat((*bs).cs, 0, CHAT_TEAM);
                (*bs).askteamleader_time = 0.0;
                (*bs).becometeamleader_time = FloatTime(g) + 8.0 + random() * 10.0;
            }
            if (*bs).becometeamleader_time != 0.0 && (*bs).becometeamleader_time < FloatTime(g) {
                botai_initial_chat!(g, bs, s!("iamteamleader"), null_mut::<c_char>());
                trap_BotEnterChat((*bs).cs, 0, CHAT_TEAM);
                BotSayVoiceTeamOrder(bs, -1, VOICECHAT_STARTLEADER);
                ClientName((*bs).client, netname.as_mut_ptr(), size_of_val(&netname) as c_int);
                strncpy((*bs).teamleader.as_mut_ptr(), netname.as_ptr(), size_of_val(&(*bs).teamleader));
                // bs->teamleader[sizeof(bs->teamleader)] = '\0': one past the
                // array, the first byte of askteamleader_time (see the module
                // comment)
                *((bs as *mut u8)
                    .add(core::mem::offset_of!(bot_state_t, teamleader) + size_of_val(&(*bs).teamleader))) = 0;
                (*bs).becometeamleader_time = 0.0;
            }
            return;
        }
    }
    (*bs).askteamleader_time = 0.0;
    (*bs).becometeamleader_time = 0.0;

    //return if this bot is NOT the team leader
    ClientName((*bs).client, netname.as_mut_ptr(), size_of_val(&netname) as c_int);
    if Q_stricmp(netname.as_ptr(), (*bs).teamleader.as_ptr()) != 0 {
        return;
    }
    //
    let numteammates = BotNumTeamMates(bs, g);
    //give orders
    match g.ai.gametype {
        GT_TEAM => {
            if (*bs).numteammates != numteammates || (*bs).forceorders != 0 {
                (*bs).teamgiveorders_time = FloatTime(g);
                (*bs).numteammates = numteammates;
                (*bs).forceorders = qfalse as c_int;
            }
            //if it's time to give orders
            if (*bs).teamgiveorders_time != 0.0 && (*bs).teamgiveorders_time < FloatTime(g) - 5.0 {
                BotTeamOrders(bs, g);
                //give orders again after 120 seconds
                (*bs).teamgiveorders_time = FloatTime(g) + 120.0;
            }
        }
        GT_CTF => {
            //if the number of team mates changed or the flag status changed
            //or someone wants to know what to do
            if (*bs).numteammates != numteammates || (*bs).flagstatuschanged != 0 || (*bs).forceorders != 0 {
                (*bs).teamgiveorders_time = FloatTime(g);
                (*bs).numteammates = numteammates;
                (*bs).flagstatuschanged = qfalse as c_int;
                (*bs).forceorders = qfalse as c_int;
            }
            //if there were no flag captures the last 3 minutes
            if (*bs).lastflagcapture_time < FloatTime(g) - 240.0 {
                (*bs).lastflagcapture_time = FloatTime(g);
                //randomly change the CTF strategy
                if (random() as f64) < 0.4 {
                    (*bs).ctfstrategy ^= CTFS_AGRESSIVE;
                    (*bs).teamgiveorders_time = FloatTime(g);
                }
            }
            //if it's time to give orders
            if (*bs).teamgiveorders_time != 0.0 && (*bs).teamgiveorders_time < FloatTime(g) - 3.0 {
                BotCTFOrders(bs, g);
                //
                (*bs).teamgiveorders_time = 0.0;
            }
        }
        #[cfg(missionpack)]
        GT_1FCTF => {
            if (*bs).numteammates != numteammates || (*bs).flagstatuschanged != 0 || (*bs).forceorders != 0 {
                (*bs).teamgiveorders_time = FloatTime(g);
                (*bs).numteammates = numteammates;
                (*bs).flagstatuschanged = qfalse as c_int;
                (*bs).forceorders = qfalse as c_int;
            }
            //if there were no flag captures the last 4 minutes
            if (*bs).lastflagcapture_time < FloatTime(g) - 240.0 {
                (*bs).lastflagcapture_time = FloatTime(g);
                //randomly change the CTF strategy
                if (random() as f64) < 0.4 {
                    (*bs).ctfstrategy ^= CTFS_AGRESSIVE;
                    (*bs).teamgiveorders_time = FloatTime(g);
                }
            }
            //if it's time to give orders
            if (*bs).teamgiveorders_time != 0.0 && (*bs).teamgiveorders_time < FloatTime(g) - 2.0 {
                Bot1FCTFOrders(bs, g);
                //
                (*bs).teamgiveorders_time = 0.0;
            }
        }
        #[cfg(missionpack)]
        GT_OBELISK => {
            if (*bs).numteammates != numteammates || (*bs).forceorders != 0 {
                (*bs).teamgiveorders_time = FloatTime(g);
                (*bs).numteammates = numteammates;
                (*bs).forceorders = qfalse as c_int;
            }
            //if it's time to give orders
            if (*bs).teamgiveorders_time != 0.0 && (*bs).teamgiveorders_time < FloatTime(g) - 5.0 {
                BotObeliskOrders(bs, g);
                //give orders again after 30 seconds
                (*bs).teamgiveorders_time = FloatTime(g) + 30.0;
            }
        }
        #[cfg(missionpack)]
        GT_HARVESTER => {
            if (*bs).numteammates != numteammates || (*bs).forceorders != 0 {
                (*bs).teamgiveorders_time = FloatTime(g);
                (*bs).numteammates = numteammates;
                (*bs).forceorders = qfalse as c_int;
            }
            //if it's time to give orders
            if (*bs).teamgiveorders_time != 0.0 && (*bs).teamgiveorders_time < FloatTime(g) - 5.0 {
                BotHarvesterOrders(bs, g);
                //give orders again after 30 seconds
                (*bs).teamgiveorders_time = FloatTime(g) + 30.0;
            }
        }
        _ => {}
    }
}
