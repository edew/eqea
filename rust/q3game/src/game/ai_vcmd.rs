//! ai_vcmd.c: the voice chat orders a bot obeys from its team mates (get
//! the flag, offense, defend, patrol, camp, follow me, return the flag,
//! team leadership, task preferences): BotVoiceChatCommand parses a
//! "vtchat"/"vtell" command and calls the handler from voiceCommands.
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
const VOICECHAT_GETFLAG: *const c_char = c!("getflag"); // command someone to get the flag
const VOICECHAT_OFFENSE: *const c_char = c!("offense"); // command someone to go on offense
const VOICECHAT_DEFEND: *const c_char = c!("defend"); // command someone to go on defense
const VOICECHAT_DEFENDFLAG: *const c_char = c!("defendflag"); // command someone to defend the flag
const VOICECHAT_PATROL: *const c_char = c!("patrol"); // command someone to go on patrol (roam)
const VOICECHAT_CAMP: *const c_char = c!("camp"); // command someone to camp (we don't have sounds for this one)
const VOICECHAT_FOLLOWME: *const c_char = c!("followme"); // command someone to follow you
const VOICECHAT_RETURNFLAG: *const c_char = c!("returnflag"); // command someone to return our flag
const VOICECHAT_FOLLOWFLAGCARRIER: *const c_char = c!("followflagcarrier"); // command someone to follow the flag carrier
const VOICECHAT_YES: *const c_char = c!("yes"); // yes, affirmative, etc.
const VOICECHAT_ONPATROL: *const c_char = c!("onpatrol"); // I'm on patrol (roaming)
const VOICECHAT_STARTLEADER: *const c_char = c!("startleader"); // I'm the leader
const VOICECHAT_STOPLEADER: *const c_char = c!("stopleader"); // I resign leadership
const VOICECHAT_WHOISLEADER: *const c_char = c!("whoisleader"); // who is the team leader
const VOICECHAT_WANTONDEFENSE: *const c_char = c!("wantondefense"); // I want to be on defense
const VOICECHAT_WANTONOFFENSE: *const c_char = c!("wantonoffense"); // I want to be on offense

#[repr(C)]
#[derive(Copy, Clone)]
pub struct voiceCommand_s {
    pub cmd: *mut c_char,
    pub func: unsafe fn(bs: *mut bot_state_t, client: c_int, mode: c_int, g: &mut Game),
}
pub type voiceCommand_t = voiceCommand_s;

// SAFETY: the table is immutable and its pointers are string literals.
unsafe impl Sync for voiceCommand_s {}

/*
==================
BotVoiceChat_GetFlag
==================
*/
pub unsafe fn BotVoiceChat_GetFlag(bs: *mut bot_state_t, client: c_int, _mode: c_int, g: &mut Game) {
    //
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
BotVoiceChat_Offense
==================
*/
pub unsafe fn BotVoiceChat_Offense(bs: *mut bot_state_t, client: c_int, mode: c_int, g: &mut Game) {
    if g.ai.gametype == GT_CTF || (cfg!(missionpack) && g.ai.gametype == GT_1FCTF) {
        BotVoiceChat_GetFlag(bs, client, mode, g);
        return;
    }
    if cfg!(missionpack) && g.ai.gametype == GT_HARVESTER {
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
    } else {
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
}

/*
==================
BotVoiceChat_Defend
==================
*/
pub unsafe fn BotVoiceChat_Defend(bs: *mut bot_state_t, client: c_int, _mode: c_int, g: &mut Game) {
    #[allow(unused_mut)]
    let mut obelisk = false;
    #[cfg(missionpack)]
    if g.ai.gametype == GT_OBELISK || g.ai.gametype == GT_HARVESTER {
        //
        match BotTeam(bs) {
            TEAM_RED => (*bs).teamgoal = g.ai.redobelisk,
            TEAM_BLUE => (*bs).teamgoal = g.ai.blueobelisk,
            _ => return,
        }
        obelisk = true;
    }
    if obelisk {
    } else if g.ai.gametype == GT_CTF || (cfg!(missionpack) && g.ai.gametype == GT_1FCTF) {
        //
        match BotTeam(bs) {
            TEAM_RED => (*bs).teamgoal = g.ai.ctf_redflag,
            TEAM_BLUE => (*bs).teamgoal = g.ai.ctf_blueflag,
            _ => return,
        }
    } else {
        return;
    }
    //
    (*bs).decisionmaker = client;
    (*bs).ordered = qtrue as c_int;
    (*bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    (*bs).ltgtype = LTG_DEFENDKEYAREA;
    //get the team goal time
    (*bs).teamgoal_time = FloatTime(g) + TEAM_DEFENDKEYAREA_TIME as f32;
    //away from defending
    (*bs).defendaway_time = 0.0;
    //
    BotSetTeamStatus(bs, g);
    // remember last ordered task
    BotRememberLastOrderedTask(bs);
}

/*
==================
BotVoiceChat_DefendFlag
==================
*/
pub unsafe fn BotVoiceChat_DefendFlag(bs: *mut bot_state_t, client: c_int, mode: c_int, g: &mut Game) {
    BotVoiceChat_Defend(bs, client, mode, g);
}

/*
==================
BotVoiceChat_Patrol
==================
*/
pub unsafe fn BotVoiceChat_Patrol(bs: *mut bot_state_t, client: c_int, _mode: c_int, g: &mut Game) {
    //
    (*bs).decisionmaker = client;
    //
    (*bs).ltgtype = 0;
    (*bs).lead_time = 0.0;
    (*bs).lastgoal_ltgtype = 0;
    //
    botai_initial_chat!(g, bs, s!("dismissed"), null_mut::<c_char>());
    trap_BotEnterChat((*bs).cs, client, CHAT_TELL);
    BotVoiceChatOnly(bs, -1, VOICECHAT_ONPATROL as *mut c_char);
    //
    BotSetTeamStatus(bs, g);
}

/*
==================
BotVoiceChat_Camp
==================
*/
pub unsafe fn BotVoiceChat_Camp(bs: *mut bot_state_t, client: c_int, _mode: c_int, g: &mut Game) {
    let areanum: c_int;
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let mut netname = [0 as c_char; MAX_NETNAME as usize];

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
        botai_initial_chat!(g, 
            bs,
            s!("whereareyou"),
            EasyClientName(client, netname.as_mut_ptr(), netname.len() as c_int),
            null_mut::<c_char>(),
        );
        trap_BotEnterChat((*bs).cs, client, CHAT_TELL);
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
    (*bs).teamgoal_time = FloatTime(g) + TEAM_CAMP_TIME as f32;
    //the teammate that requested the camping
    (*bs).teammate = client;
    //not arrived yet
    (*bs).arrive_time = 0.0;
    //
    BotSetTeamStatus(bs, g);
    // remember last ordered task
    BotRememberLastOrderedTask(bs);
}

/*
==================
BotVoiceChat_FollowMe
==================
*/
pub unsafe fn BotVoiceChat_FollowMe(bs: *mut bot_state_t, client: c_int, _mode: c_int, g: &mut Game) {
    let areanum: c_int;
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();
    let mut netname = [0 as c_char; MAX_NETNAME as usize];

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
    //if the other is not visible
    if (*bs).teamgoal.entitynum < 0 {
        botai_initial_chat!(g, 
            bs,
            s!("whereareyou"),
            EasyClientName(client, netname.as_mut_ptr(), netname.len() as c_int),
            null_mut::<c_char>(),
        );
        trap_BotEnterChat((*bs).cs, client, CHAT_TELL);
        return;
    }
    //
    (*bs).decisionmaker = client;
    (*bs).ordered = qtrue as c_int;
    (*bs).order_time = FloatTime(g);
    //the team mate
    (*bs).teammate = client;
    //last time the team mate was assumed visible
    (*bs).teammatevisible_time = FloatTime(g);
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //get the team goal time
    (*bs).teamgoal_time = FloatTime(g) + TEAM_ACCOMPANY_TIME as f32;
    //set the ltg type
    (*bs).ltgtype = LTG_TEAMACCOMPANY;
    (*bs).formation_dist = (3.5 * 32.0) as f32; //3.5 meter
    (*bs).arrive_time = 0.0;
    //
    BotSetTeamStatus(bs, g);
    // remember last ordered task
    BotRememberLastOrderedTask(bs);
}

/*
==================
BotVoiceChat_FollowFlagCarrier
==================
*/
pub unsafe fn BotVoiceChat_FollowFlagCarrier(bs: *mut bot_state_t, _client: c_int, mode: c_int, g: &mut Game) {
    let carrier: c_int;

    carrier = BotTeamFlagCarrier(bs, g);
    if carrier >= 0 {
        BotVoiceChat_FollowMe(bs, carrier, mode, g);
    }
}

/*
==================
BotVoiceChat_ReturnFlag
==================
*/
pub unsafe fn BotVoiceChat_ReturnFlag(bs: *mut bot_state_t, client: c_int, _mode: c_int, g: &mut Game) {
    //if not in CTF mode
    if g.ai.gametype != GT_CTF && !(cfg!(missionpack) && g.ai.gametype == GT_1FCTF) {
        return;
    }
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
    BotSetTeamStatus(bs, g);
}

/*
==================
BotVoiceChat_StartLeader
==================
*/
pub unsafe fn BotVoiceChat_StartLeader(bs: *mut bot_state_t, client: c_int, _mode: c_int, _g: &mut Game) {
    ClientName(client, (*bs).teamleader.as_mut_ptr(), (*bs).teamleader.len() as c_int);
}

/*
==================
BotVoiceChat_StopLeader
==================
*/
pub unsafe fn BotVoiceChat_StopLeader(bs: *mut bot_state_t, client: c_int, _mode: c_int, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];

    if Q_stricmp(
        (*bs).teamleader.as_ptr(),
        ClientName(client, netname.as_mut_ptr(), netname.len() as c_int),
    ) == 0
    {
        (*bs).teamleader[0] = 0;
        g.ai.notleader[client as usize] = qtrue as c_int;
    }
}

/*
==================
BotVoiceChat_WhoIsLeader
==================
*/
pub unsafe fn BotVoiceChat_WhoIsLeader(bs: *mut bot_state_t, _client: c_int, _mode: c_int, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];

    if TeamPlayIsOn(g) == 0 {
        return;
    }

    ClientName((*bs).client, netname.as_mut_ptr(), netname.len() as c_int);
    //if this bot IS the team leader
    if Q_stricmp(netname.as_ptr(), (*bs).teamleader.as_ptr()) == 0 {
        botai_initial_chat!(g, bs, s!("iamteamleader"), null_mut::<c_char>());
        trap_BotEnterChat((*bs).cs, 0, CHAT_TEAM);
        BotVoiceChatOnly(bs, -1, VOICECHAT_STARTLEADER as *mut c_char);
    }
}

/*
==================
BotVoiceChat_WantOnDefense
==================
*/
pub unsafe fn BotVoiceChat_WantOnDefense(bs: *mut bot_state_t, client: c_int, _mode: c_int, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_NETNAME as usize];
    let mut preference: c_int;

    preference = BotGetTeamMateTaskPreference(bs, client, g);
    preference &= !TEAMTP_ATTACKER;
    preference |= TEAMTP_DEFENDER;
    BotSetTeamMateTaskPreference(bs, client, preference, g);
    //
    EasyClientName(client, netname.as_mut_ptr(), netname.len() as c_int);
    botai_initial_chat!(g, bs, s!("keepinmind"), netname.as_mut_ptr(), null_mut::<c_char>());
    trap_BotEnterChat((*bs).cs, client, CHAT_TELL);
    BotVoiceChatOnly(bs, client, VOICECHAT_YES as *mut c_char);
    trap_EA_Action((*bs).client, ACTION_AFFIRMATIVE);
}

/*
==================
BotVoiceChat_WantOnOffense
==================
*/
pub unsafe fn BotVoiceChat_WantOnOffense(bs: *mut bot_state_t, client: c_int, _mode: c_int, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_NETNAME as usize];
    let mut preference: c_int;

    preference = BotGetTeamMateTaskPreference(bs, client, g);
    preference &= !TEAMTP_DEFENDER;
    preference |= TEAMTP_ATTACKER;
    BotSetTeamMateTaskPreference(bs, client, preference, g);
    //
    EasyClientName(client, netname.as_mut_ptr(), netname.len() as c_int);
    botai_initial_chat!(g, bs, s!("keepinmind"), netname.as_mut_ptr(), null_mut::<c_char>());
    trap_BotEnterChat((*bs).cs, client, CHAT_TELL);
    BotVoiceChatOnly(bs, client, VOICECHAT_YES as *mut c_char);
    trap_EA_Action((*bs).client, ACTION_AFFIRMATIVE);
}

pub unsafe fn BotVoiceChat_Dummy(_bs: *mut bot_state_t, _client: c_int, _mode: c_int, _g: &mut Game) {}

pub static voiceCommands: [voiceCommand_t; 15] = [
    voiceCommand_t { cmd: VOICECHAT_GETFLAG as *mut c_char, func: BotVoiceChat_GetFlag },
    voiceCommand_t { cmd: VOICECHAT_OFFENSE as *mut c_char, func: BotVoiceChat_Offense },
    voiceCommand_t { cmd: VOICECHAT_DEFEND as *mut c_char, func: BotVoiceChat_Defend },
    voiceCommand_t { cmd: VOICECHAT_DEFENDFLAG as *mut c_char, func: BotVoiceChat_DefendFlag },
    voiceCommand_t { cmd: VOICECHAT_PATROL as *mut c_char, func: BotVoiceChat_Patrol },
    voiceCommand_t { cmd: VOICECHAT_CAMP as *mut c_char, func: BotVoiceChat_Camp },
    voiceCommand_t { cmd: VOICECHAT_FOLLOWME as *mut c_char, func: BotVoiceChat_FollowMe },
    voiceCommand_t { cmd: VOICECHAT_FOLLOWFLAGCARRIER as *mut c_char, func: BotVoiceChat_FollowFlagCarrier },
    voiceCommand_t { cmd: VOICECHAT_RETURNFLAG as *mut c_char, func: BotVoiceChat_ReturnFlag },
    voiceCommand_t { cmd: VOICECHAT_STARTLEADER as *mut c_char, func: BotVoiceChat_StartLeader },
    voiceCommand_t { cmd: VOICECHAT_STOPLEADER as *mut c_char, func: BotVoiceChat_StopLeader },
    voiceCommand_t { cmd: VOICECHAT_WHOISLEADER as *mut c_char, func: BotVoiceChat_WhoIsLeader },
    voiceCommand_t { cmd: VOICECHAT_WANTONDEFENSE as *mut c_char, func: BotVoiceChat_WantOnDefense },
    voiceCommand_t { cmd: VOICECHAT_WANTONOFFENSE as *mut c_char, func: BotVoiceChat_WantOnOffense },
    voiceCommand_t { cmd: null_mut(), func: BotVoiceChat_Dummy },
];

pub unsafe fn BotVoiceChatCommand(bs: *mut bot_state_t, mode: c_int, voiceChat: *mut c_char, g: &mut Game) -> c_int {
    let _voiceOnly: c_int;
    let clientNum: c_int;
    let _color: c_int;
    let mut ptr: *mut c_char;
    let mut buf = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut cmd: *mut c_char;

    if TeamPlayIsOn(g) == 0 {
        return qfalse as c_int;
    }

    if mode == SAY_ALL {
        return qfalse as c_int; // don't do anything with voice chats to everyone
    }

    Q_strncpyz(buf.as_mut_ptr(), voiceChat, buf.len() as c_int);
    cmd = buf.as_mut_ptr();
    ptr = cmd;
    while *cmd != 0 && *cmd > b' ' as c_char {
        cmd = cmd.add(1);
    }
    while *cmd != 0 && *cmd <= b' ' as c_char {
        *cmd = 0;
        cmd = cmd.add(1);
    }
    _voiceOnly = atoi(ptr);
    ptr = cmd;
    while *cmd != 0 && *cmd > b' ' as c_char {
        cmd = cmd.add(1);
    }
    while *cmd != 0 && *cmd <= b' ' as c_char {
        *cmd = 0;
        cmd = cmd.add(1);
    }
    clientNum = atoi(ptr);
    ptr = cmd;
    while *cmd != 0 && *cmd > b' ' as c_char {
        cmd = cmd.add(1);
    }
    while *cmd != 0 && *cmd <= b' ' as c_char {
        *cmd = 0;
        cmd = cmd.add(1);
    }
    _color = atoi(ptr);

    if BotSameTeam(bs, clientNum, g) == 0 {
        return qfalse as c_int;
    }

    let mut i = 0usize;
    while !voiceCommands[i].cmd.is_null() {
        if Q_stricmp(cmd, voiceCommands[i].cmd) == 0 {
            (voiceCommands[i].func)(bs, clientNum, mode, g);
            return qtrue as c_int;
        }
        i += 1;
    }
    qfalse as c_int
}
