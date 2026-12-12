//! ai_vcmd.c: the voice chat orders a bot obeys from its team mates (get
//! the flag, offense, defend, patrol, camp, follow me, return the flag,
//! team leadership, task preferences): BotVoiceChatCommand parses a
//! "vtchat"/"vtell" command and calls the handler from voiceCommands.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use q3core::cstr_raw::cstr;

// ui/menudef.h
const VOICECHAT_GETFLAG: &CStr = c"getflag"; // command someone to get the flag
const VOICECHAT_OFFENSE: &CStr = c"offense"; // command someone to go on offense
const VOICECHAT_DEFEND: &CStr = c"defend"; // command someone to go on defense
const VOICECHAT_DEFENDFLAG: &CStr = c"defendflag"; // command someone to defend the flag
const VOICECHAT_PATROL: &CStr = c"patrol"; // command someone to go on patrol (roam)
const VOICECHAT_CAMP: &CStr = c"camp"; // command someone to camp (we don't have sounds for this one)
const VOICECHAT_FOLLOWME: &CStr = c"followme"; // command someone to follow you
const VOICECHAT_RETURNFLAG: &CStr = c"returnflag"; // command someone to return our flag
const VOICECHAT_FOLLOWFLAGCARRIER: &CStr = c"followflagcarrier"; // command someone to follow the flag carrier
const VOICECHAT_YES: &CStr = c"yes"; // yes, affirmative, etc.
const VOICECHAT_ONPATROL: &CStr = c"onpatrol"; // I'm on patrol (roaming)
const VOICECHAT_STARTLEADER: &CStr = c"startleader"; // I'm the leader
const VOICECHAT_STOPLEADER: &CStr = c"stopleader"; // I resign leadership
const VOICECHAT_WHOISLEADER: &CStr = c"whoisleader"; // who is the team leader
const VOICECHAT_WANTONDEFENSE: &CStr = c"wantondefense"; // I want to be on defense
const VOICECHAT_WANTONOFFENSE: &CStr = c"wantonoffense"; // I want to be on offense

#[derive(Copy, Clone)]
pub struct voiceCommand_s {
    pub cmd: Option<&'static CStr>,
    pub func: fn(bs: usize, client: c_int, mode: c_int, g: &mut Game),
}
pub type voiceCommand_t = voiceCommand_s;

/*
==================
BotVoiceChat_GetFlag
==================
*/
pub fn BotVoiceChat_GetFlag(bs: usize, client: c_int, _mode: c_int, g: &mut Game) {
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
BotVoiceChat_Offense
==================
*/
pub fn BotVoiceChat_Offense(bs: usize, client: c_int, mode: c_int, g: &mut Game) {
    if g.ai.gametype == GT_CTF || (cfg!(missionpack) && g.ai.gametype == GT_1FCTF) {
        BotVoiceChat_GetFlag(bs, client, mode, g);
        return;
    }
    if cfg!(missionpack) && g.ai.gametype == GT_HARVESTER {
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
    } else {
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
}

/*
==================
BotVoiceChat_Defend
==================
*/
pub fn BotVoiceChat_Defend(bs: usize, client: c_int, _mode: c_int, g: &mut Game) {
    #[allow(unused_mut)]
    let mut obelisk = false;
    #[cfg(missionpack)]
    if g.ai.gametype == GT_OBELISK || g.ai.gametype == GT_HARVESTER {
        //
        match BotTeam(bs, g) {
            TEAM_RED => g.bs(bs).teamgoal = g.ai.redobelisk,
            TEAM_BLUE => g.bs(bs).teamgoal = g.ai.blueobelisk,
            _ => return,
        }
        obelisk = true;
    }
    if obelisk {
    } else if g.ai.gametype == GT_CTF || (cfg!(missionpack) && g.ai.gametype == GT_1FCTF) {
        //
        match BotTeam(bs, g) {
            TEAM_RED => g.bs(bs).teamgoal = g.ai.ctf_redflag,
            TEAM_BLUE => g.bs(bs).teamgoal = g.ai.ctf_blueflag,
            _ => return,
        }
    } else {
        return;
    }
    //
    g.bs(bs).decisionmaker = client;
    g.bs(bs).ordered = qtrue as c_int;
    g.bs(bs).order_time = FloatTime(g);
    //set the time to send a message to the team mates
    g.bs(bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //set the ltg type
    g.bs(bs).ltgtype = LTG_DEFENDKEYAREA;
    //get the team goal time
    g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_DEFENDKEYAREA_TIME as f32;
    //away from defending
    g.bs(bs).defendaway_time = 0.0;
    //
    BotSetTeamStatus(bs, g);
    // remember last ordered task
    BotRememberLastOrderedTask(bs, g);
}

/*
==================
BotVoiceChat_DefendFlag
==================
*/
pub fn BotVoiceChat_DefendFlag(bs: usize, client: c_int, mode: c_int, g: &mut Game) {
    BotVoiceChat_Defend(bs, client, mode, g);
}

/*
==================
BotVoiceChat_Patrol
==================
*/
pub fn BotVoiceChat_Patrol(bs: usize, client: c_int, _mode: c_int, g: &mut Game) {
    //
    g.bs(bs).decisionmaker = client;
    //
    g.bs(bs).ltgtype = 0;
    g.bs(bs).lead_time = 0.0;
    g.bs(bs).lastgoal_ltgtype = 0;
    //
    botai_initial_chat!(g, bs, c"dismissed");
    trap_BotEnterChat(g.bs(bs).cs, client, CHAT_TELL, g);
    BotVoiceChatOnly(bs, -1, VOICECHAT_ONPATROL, g);
    //
    BotSetTeamStatus(bs, g);
}

/*
==================
BotVoiceChat_Camp
==================
*/
pub fn BotVoiceChat_Camp(bs: usize, client: c_int, _mode: c_int, g: &mut Game) {
    let areanum: c_int;
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    let mut netname = [0 as c_char; MAX_NETNAME as usize];

    //
    g.bs(bs).teamgoal.entitynum = -1;
    BotEntityInfo(client, &mut entinfo);
    //if info is valid (in PVS)
    if entinfo.valid != 0 {
        areanum = BotPointAreaNum(&entinfo.origin);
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
    if g.bs(bs).teamgoal.entitynum < 0 {
        botai_initial_chat!(
            g,
            bs,
            c"whereareyou",
            {
                EasyClientName(client, &mut netname);
                cstr(&netname)
            },
        );
        trap_BotEnterChat(g.bs(bs).cs, client, CHAT_TELL, g);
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
    g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_CAMP_TIME as f32;
    //the teammate that requested the camping
    g.bs(bs).teammate = client;
    //not arrived yet
    g.bs(bs).arrive_time = 0.0;
    //
    BotSetTeamStatus(bs, g);
    // remember last ordered task
    BotRememberLastOrderedTask(bs, g);
}

/*
==================
BotVoiceChat_FollowMe
==================
*/
pub fn BotVoiceChat_FollowMe(bs: usize, client: c_int, _mode: c_int, g: &mut Game) {
    let areanum: c_int;
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    let mut netname = [0 as c_char; MAX_NETNAME as usize];

    g.bs(bs).teamgoal.entitynum = -1;
    BotEntityInfo(client, &mut entinfo);
    //if info is valid (in PVS)
    if entinfo.valid != 0 {
        areanum = BotPointAreaNum(&entinfo.origin);
        if areanum != 0 {
            // && trap_AAS_AreaReachability(areanum)) {
            g.bs(bs).teamgoal.entitynum = client;
            g.bs(bs).teamgoal.areanum = areanum;
            VectorCopy(&entinfo.origin, &mut g.bs(bs).teamgoal.origin);
            VectorSet(&mut g.bs(bs).teamgoal.mins, -8.0, -8.0, -8.0);
            VectorSet(&mut g.bs(bs).teamgoal.maxs, 8.0, 8.0, 8.0);
        }
    }
    //if the other is not visible
    if g.bs(bs).teamgoal.entitynum < 0 {
        botai_initial_chat!(
            g,
            bs,
            c"whereareyou",
            {
                EasyClientName(client, &mut netname);
                cstr(&netname)
            },
        );
        trap_BotEnterChat(g.bs(bs).cs, client, CHAT_TELL, g);
        return;
    }
    //
    g.bs(bs).decisionmaker = client;
    g.bs(bs).ordered = qtrue as c_int;
    g.bs(bs).order_time = FloatTime(g);
    //the team mate
    g.bs(bs).teammate = client;
    //last time the team mate was assumed visible
    g.bs(bs).teammatevisible_time = FloatTime(g);
    //set the time to send a message to the team mates
    g.bs(bs).teammessage_time = FloatTime(g) + 2.0 * random();
    //get the team goal time
    g.bs(bs).teamgoal_time = FloatTime(g) + TEAM_ACCOMPANY_TIME as f32;
    //set the ltg type
    g.bs(bs).ltgtype = LTG_TEAMACCOMPANY;
    g.bs(bs).formation_dist = (3.5 * 32.0) as f32; //3.5 meter
    g.bs(bs).arrive_time = 0.0;
    //
    BotSetTeamStatus(bs, g);
    // remember last ordered task
    BotRememberLastOrderedTask(bs, g);
}

/*
==================
BotVoiceChat_FollowFlagCarrier
==================
*/
pub fn BotVoiceChat_FollowFlagCarrier(bs: usize, _client: c_int, mode: c_int, g: &mut Game) {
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
pub fn BotVoiceChat_ReturnFlag(bs: usize, client: c_int, _mode: c_int, g: &mut Game) {
    //if not in CTF mode
    if g.ai.gametype != GT_CTF && !(cfg!(missionpack) && g.ai.gametype == GT_1FCTF) {
        return;
    }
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
    BotSetTeamStatus(bs, g);
}

/*
==================
BotVoiceChat_StartLeader
==================
*/
pub fn BotVoiceChat_StartLeader(bs: usize, client: c_int, _mode: c_int, g: &mut Game) {
    let mut teamleader = g.bs(bs).teamleader;
    ClientName(client, &mut teamleader);
    g.bs(bs).teamleader = teamleader;
}

/*
==================
BotVoiceChat_StopLeader
==================
*/
pub fn BotVoiceChat_StopLeader(bs: usize, client: c_int, _mode: c_int, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];

    ClientName(client, &mut netname);
    if Q_stricmp(&cstr(&g.bs(bs).teamleader), &cstr(&netname)) == 0 {
        g.bs(bs).teamleader[0] = 0;
        g.ai.notleader[client as usize] = qtrue as c_int;
    }
}

/*
==================
BotVoiceChat_WhoIsLeader
==================
*/
pub fn BotVoiceChat_WhoIsLeader(bs: usize, _client: c_int, _mode: c_int, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];

    if TeamPlayIsOn(g) == 0 {
        return;
    }

    ClientName(g.bs(bs).client, &mut netname);
    //if this bot IS the team leader
    if Q_stricmp(&cstr(&netname), &cstr(&g.bs(bs).teamleader)) == 0 {
        botai_initial_chat!(g, bs, c"iamteamleader");
        trap_BotEnterChat(g.bs(bs).cs, 0, CHAT_TEAM, g);
        BotVoiceChatOnly(bs, -1, VOICECHAT_STARTLEADER, g);
    }
}

/*
==================
BotVoiceChat_WantOnDefense
==================
*/
pub fn BotVoiceChat_WantOnDefense(bs: usize, client: c_int, _mode: c_int, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_NETNAME as usize];
    let mut preference: c_int;

    preference = BotGetTeamMateTaskPreference(bs, client, g);
    preference &= !TEAMTP_ATTACKER;
    preference |= TEAMTP_DEFENDER;
    BotSetTeamMateTaskPreference(bs, client, preference, g);
    //
    EasyClientName(client, &mut netname);
    botai_initial_chat!(g, bs, c"keepinmind", cstr(&netname));
    trap_BotEnterChat(g.bs(bs).cs, client, CHAT_TELL, g);
    BotVoiceChatOnly(bs, client, VOICECHAT_YES, g);
    trap_EA_Action(g.bs(bs).client, ACTION_AFFIRMATIVE);
}

/*
==================
BotVoiceChat_WantOnOffense
==================
*/
pub fn BotVoiceChat_WantOnOffense(bs: usize, client: c_int, _mode: c_int, g: &mut Game) {
    let mut netname = [0 as c_char; MAX_NETNAME as usize];
    let mut preference: c_int;

    preference = BotGetTeamMateTaskPreference(bs, client, g);
    preference &= !TEAMTP_DEFENDER;
    preference |= TEAMTP_ATTACKER;
    BotSetTeamMateTaskPreference(bs, client, preference, g);
    //
    EasyClientName(client, &mut netname);
    botai_initial_chat!(g, bs, c"keepinmind", cstr(&netname));
    trap_BotEnterChat(g.bs(bs).cs, client, CHAT_TELL, g);
    BotVoiceChatOnly(bs, client, VOICECHAT_YES, g);
    trap_EA_Action(g.bs(bs).client, ACTION_AFFIRMATIVE);
}

pub fn BotVoiceChat_Dummy(_bs: usize, _client: c_int, _mode: c_int, _g: &mut Game) {}

pub static voiceCommands: [voiceCommand_t; 15] = [
    voiceCommand_t { cmd: Some(VOICECHAT_GETFLAG), func: BotVoiceChat_GetFlag },
    voiceCommand_t { cmd: Some(VOICECHAT_OFFENSE), func: BotVoiceChat_Offense },
    voiceCommand_t { cmd: Some(VOICECHAT_DEFEND), func: BotVoiceChat_Defend },
    voiceCommand_t { cmd: Some(VOICECHAT_DEFENDFLAG), func: BotVoiceChat_DefendFlag },
    voiceCommand_t { cmd: Some(VOICECHAT_PATROL), func: BotVoiceChat_Patrol },
    voiceCommand_t { cmd: Some(VOICECHAT_CAMP), func: BotVoiceChat_Camp },
    voiceCommand_t { cmd: Some(VOICECHAT_FOLLOWME), func: BotVoiceChat_FollowMe },
    voiceCommand_t { cmd: Some(VOICECHAT_FOLLOWFLAGCARRIER), func: BotVoiceChat_FollowFlagCarrier },
    voiceCommand_t { cmd: Some(VOICECHAT_RETURNFLAG), func: BotVoiceChat_ReturnFlag },
    voiceCommand_t { cmd: Some(VOICECHAT_STARTLEADER), func: BotVoiceChat_StartLeader },
    voiceCommand_t { cmd: Some(VOICECHAT_STOPLEADER), func: BotVoiceChat_StopLeader },
    voiceCommand_t { cmd: Some(VOICECHAT_WHOISLEADER), func: BotVoiceChat_WhoIsLeader },
    voiceCommand_t { cmd: Some(VOICECHAT_WANTONDEFENSE), func: BotVoiceChat_WantOnDefense },
    voiceCommand_t { cmd: Some(VOICECHAT_WANTONOFFENSE), func: BotVoiceChat_WantOnOffense },
    voiceCommand_t { cmd: None, func: BotVoiceChat_Dummy },
];

pub fn BotVoiceChatCommand(bs: usize, mode: c_int, voiceChat: &CStr, g: &mut Game) -> c_int {
    let _voiceOnly: c_int;
    let clientNum: c_int;
    let _color: c_int;
    let mut buf = [0 as c_char; MAX_MESSAGE_SIZE as usize];

    if TeamPlayIsOn(g) == 0 {
        return qfalse as c_int;
    }

    if mode == SAY_ALL {
        return qfalse as c_int; // don't do anything with voice chats to everyone
    }

    Q_strncpyz(&mut buf, voiceChat);
    // the C walks `cmd` over buf, ending each token with a NUL; `ptr` is
    // the start of the token (an offset here)
    let mut cmd: usize = 0;
    let mut ptr: usize = cmd;
    while buf[cmd] != 0 && buf[cmd] > b' ' as c_char {
        cmd += 1;
    }
    while buf[cmd] != 0 && buf[cmd] <= b' ' as c_char {
        buf[cmd] = 0;
        cmd += 1;
    }
    _voiceOnly = atoi(&cstr(&buf[ptr..]));
    ptr = cmd;
    while buf[cmd] != 0 && buf[cmd] > b' ' as c_char {
        cmd += 1;
    }
    while buf[cmd] != 0 && buf[cmd] <= b' ' as c_char {
        buf[cmd] = 0;
        cmd += 1;
    }
    clientNum = atoi(&cstr(&buf[ptr..]));
    ptr = cmd;
    while buf[cmd] != 0 && buf[cmd] > b' ' as c_char {
        cmd += 1;
    }
    while buf[cmd] != 0 && buf[cmd] <= b' ' as c_char {
        buf[cmd] = 0;
        cmd += 1;
    }
    _color = atoi(&cstr(&buf[ptr..]));

    if BotSameTeam(bs, clientNum, g) == 0 {
        return qfalse as c_int;
    }

    let cmd = cstr(&buf[cmd..]);
    let mut i = 0usize;
    while let Some(name) = voiceCommands[i].cmd {
        if Q_stricmp(&cmd, name) == 0 {
            (voiceCommands[i].func)(bs, clientNum, mode, g);
            return qtrue as c_int;
        }
        i += 1;
    }
    qfalse as c_int
}
