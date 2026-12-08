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
    pub func: unsafe extern "C" fn(bs: *mut bot_state_t, client: c_int, mode: c_int),
}
pub type voiceCommand_t = voiceCommand_s;

/*
==================
BotVoiceChat_GetFlag
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotVoiceChat_GetFlag(bs: *mut bot_state_t, client: c_int, _mode: c_int) {
    //
    if gametype == GT_CTF {
        if ctf_redflag.areanum == 0 || ctf_blueflag.areanum == 0 {
            return;
        }
    } else {
        #[cfg(missionpack)]
        if gametype == GT_1FCTF {
            if ctf_neutralflag.areanum == 0 || ctf_redflag.areanum == 0 || ctf_blueflag.areanum == 0 {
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
    (*bs).ordered = qtrue;
    (*bs).order_time = FloatTime();
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime() + 2.0 * random();
    //set the ltg type
    (*bs).ltgtype = LTG_GETFLAG;
    //set the team goal time
    (*bs).teamgoal_time = FloatTime() + CTF_GETFLAG_TIME as f32;
    // get an alternate route in ctf
    if gametype == GT_CTF {
        //get an alternative route goal towards the enemy base
        BotGetAlternateRouteGoal(bs, BotOppositeTeam(bs));
    }
    //
    BotSetTeamStatus(bs);
    // remember last ordered task
    BotRememberLastOrderedTask(bs);
}

/*
==================
BotVoiceChat_Offense
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotVoiceChat_Offense(bs: *mut bot_state_t, client: c_int, mode: c_int) {
    if gametype == GT_CTF || (cfg!(missionpack) && gametype == GT_1FCTF) {
        BotVoiceChat_GetFlag(bs, client, mode);
        return;
    }
    if cfg!(missionpack) && gametype == GT_HARVESTER {
        //
        (*bs).decisionmaker = client;
        (*bs).ordered = qtrue;
        (*bs).order_time = FloatTime();
        //set the time to send a message to the team mates
        (*bs).teammessage_time = FloatTime() + 2.0 * random();
        //set the ltg type
        (*bs).ltgtype = LTG_HARVEST;
        //set the team goal time
        (*bs).teamgoal_time = FloatTime() + TEAM_HARVEST_TIME as f32;
        (*bs).harvestaway_time = 0.0;
        //
        BotSetTeamStatus(bs);
        // remember last ordered task
        BotRememberLastOrderedTask(bs);
    } else {
        //
        (*bs).decisionmaker = client;
        (*bs).ordered = qtrue;
        (*bs).order_time = FloatTime();
        //set the time to send a message to the team mates
        (*bs).teammessage_time = FloatTime() + 2.0 * random();
        //set the ltg type
        (*bs).ltgtype = LTG_ATTACKENEMYBASE;
        //set the team goal time
        (*bs).teamgoal_time = FloatTime() + TEAM_ATTACKENEMYBASE_TIME as f32;
        (*bs).attackaway_time = 0.0;
        //
        BotSetTeamStatus(bs);
        // remember last ordered task
        BotRememberLastOrderedTask(bs);
    }
}

/*
==================
BotVoiceChat_Defend
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotVoiceChat_Defend(bs: *mut bot_state_t, client: c_int, _mode: c_int) {
    #[allow(unused_mut)]
    let mut obelisk = false;
    #[cfg(missionpack)]
    if gametype == GT_OBELISK || gametype == GT_HARVESTER {
        //
        match BotTeam(bs) {
            TEAM_RED => (*bs).teamgoal = redobelisk,
            TEAM_BLUE => (*bs).teamgoal = blueobelisk,
            _ => return,
        }
        obelisk = true;
    }
    if obelisk {
    } else if gametype == GT_CTF || (cfg!(missionpack) && gametype == GT_1FCTF) {
        //
        match BotTeam(bs) {
            TEAM_RED => (*bs).teamgoal = ctf_redflag,
            TEAM_BLUE => (*bs).teamgoal = ctf_blueflag,
            _ => return,
        }
    } else {
        return;
    }
    //
    (*bs).decisionmaker = client;
    (*bs).ordered = qtrue;
    (*bs).order_time = FloatTime();
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime() + 2.0 * random();
    //set the ltg type
    (*bs).ltgtype = LTG_DEFENDKEYAREA;
    //get the team goal time
    (*bs).teamgoal_time = FloatTime() + TEAM_DEFENDKEYAREA_TIME as f32;
    //away from defending
    (*bs).defendaway_time = 0.0;
    //
    BotSetTeamStatus(bs);
    // remember last ordered task
    BotRememberLastOrderedTask(bs);
}

/*
==================
BotVoiceChat_DefendFlag
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotVoiceChat_DefendFlag(bs: *mut bot_state_t, client: c_int, mode: c_int) {
    BotVoiceChat_Defend(bs, client, mode);
}

/*
==================
BotVoiceChat_Patrol
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotVoiceChat_Patrol(bs: *mut bot_state_t, client: c_int, _mode: c_int) {
    //
    (*bs).decisionmaker = client;
    //
    (*bs).ltgtype = 0;
    (*bs).lead_time = 0.0;
    (*bs).lastgoal_ltgtype = 0;
    //
    BotAI_BotInitialChat(bs, s!("dismissed"), null_mut::<c_char>());
    trap_BotEnterChat((*bs).cs, client, CHAT_TELL);
    BotVoiceChatOnly(bs, -1, VOICECHAT_ONPATROL as *mut c_char);
    //
    BotSetTeamStatus(bs);
}

/*
==================
BotVoiceChat_Camp
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotVoiceChat_Camp(bs: *mut bot_state_t, client: c_int, _mode: c_int) {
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
        BotAI_BotInitialChat(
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
    (*bs).ordered = qtrue;
    (*bs).order_time = FloatTime();
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime() + 2.0 * random();
    //set the ltg type
    (*bs).ltgtype = LTG_CAMPORDER;
    //get the team goal time
    (*bs).teamgoal_time = FloatTime() + TEAM_CAMP_TIME as f32;
    //the teammate that requested the camping
    (*bs).teammate = client;
    //not arrived yet
    (*bs).arrive_time = 0.0;
    //
    BotSetTeamStatus(bs);
    // remember last ordered task
    BotRememberLastOrderedTask(bs);
}

/*
==================
BotVoiceChat_FollowMe
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotVoiceChat_FollowMe(bs: *mut bot_state_t, client: c_int, _mode: c_int) {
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
        BotAI_BotInitialChat(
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
    (*bs).ordered = qtrue;
    (*bs).order_time = FloatTime();
    //the team mate
    (*bs).teammate = client;
    //last time the team mate was assumed visible
    (*bs).teammatevisible_time = FloatTime();
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime() + 2.0 * random();
    //get the team goal time
    (*bs).teamgoal_time = FloatTime() + TEAM_ACCOMPANY_TIME as f32;
    //set the ltg type
    (*bs).ltgtype = LTG_TEAMACCOMPANY;
    (*bs).formation_dist = (3.5 * 32.0) as f32; //3.5 meter
    (*bs).arrive_time = 0.0;
    //
    BotSetTeamStatus(bs);
    // remember last ordered task
    BotRememberLastOrderedTask(bs);
}

/*
==================
BotVoiceChat_FollowFlagCarrier
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotVoiceChat_FollowFlagCarrier(bs: *mut bot_state_t, _client: c_int, mode: c_int) {
    let carrier: c_int;

    carrier = BotTeamFlagCarrier(bs);
    if carrier >= 0 {
        BotVoiceChat_FollowMe(bs, carrier, mode);
    }
}

/*
==================
BotVoiceChat_ReturnFlag
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotVoiceChat_ReturnFlag(bs: *mut bot_state_t, client: c_int, _mode: c_int) {
    //if not in CTF mode
    if gametype != GT_CTF && !(cfg!(missionpack) && gametype == GT_1FCTF) {
        return;
    }
    //
    (*bs).decisionmaker = client;
    (*bs).ordered = qtrue;
    (*bs).order_time = FloatTime();
    //set the time to send a message to the team mates
    (*bs).teammessage_time = FloatTime() + 2.0 * random();
    //set the ltg type
    (*bs).ltgtype = LTG_RETURNFLAG;
    //set the team goal time
    (*bs).teamgoal_time = FloatTime() + CTF_RETURNFLAG_TIME as f32;
    (*bs).rushbaseaway_time = 0.0;
    BotSetTeamStatus(bs);
}

/*
==================
BotVoiceChat_StartLeader
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotVoiceChat_StartLeader(bs: *mut bot_state_t, client: c_int, _mode: c_int) {
    ClientName(client, (*bs).teamleader.as_mut_ptr(), (*bs).teamleader.len() as c_int);
}

/*
==================
BotVoiceChat_StopLeader
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotVoiceChat_StopLeader(bs: *mut bot_state_t, client: c_int, _mode: c_int) {
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];

    if Q_stricmp(
        (*bs).teamleader.as_ptr(),
        ClientName(client, netname.as_mut_ptr(), netname.len() as c_int),
    ) == 0
    {
        (*bs).teamleader[0] = 0;
        notleader[client as usize] = qtrue;
    }
}

/*
==================
BotVoiceChat_WhoIsLeader
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotVoiceChat_WhoIsLeader(bs: *mut bot_state_t, _client: c_int, _mode: c_int) {
    let mut netname = [0 as c_char; MAX_MESSAGE_SIZE as usize];

    if TeamPlayIsOn() == 0 {
        return;
    }

    ClientName((*bs).client, netname.as_mut_ptr(), netname.len() as c_int);
    //if this bot IS the team leader
    if Q_stricmp(netname.as_ptr(), (*bs).teamleader.as_ptr()) == 0 {
        BotAI_BotInitialChat(bs, s!("iamteamleader"), null_mut::<c_char>());
        trap_BotEnterChat((*bs).cs, 0, CHAT_TEAM);
        BotVoiceChatOnly(bs, -1, VOICECHAT_STARTLEADER as *mut c_char);
    }
}

/*
==================
BotVoiceChat_WantOnDefense
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotVoiceChat_WantOnDefense(bs: *mut bot_state_t, client: c_int, _mode: c_int) {
    let mut netname = [0 as c_char; MAX_NETNAME as usize];
    let mut preference: c_int;

    preference = BotGetTeamMateTaskPreference(bs, client);
    preference &= !TEAMTP_ATTACKER;
    preference |= TEAMTP_DEFENDER;
    BotSetTeamMateTaskPreference(bs, client, preference);
    //
    EasyClientName(client, netname.as_mut_ptr(), netname.len() as c_int);
    BotAI_BotInitialChat(bs, s!("keepinmind"), netname.as_mut_ptr(), null_mut::<c_char>());
    trap_BotEnterChat((*bs).cs, client, CHAT_TELL);
    BotVoiceChatOnly(bs, client, VOICECHAT_YES as *mut c_char);
    trap_EA_Action((*bs).client, ACTION_AFFIRMATIVE);
}

/*
==================
BotVoiceChat_WantOnOffense
==================
*/
#[no_mangle]
pub unsafe extern "C" fn BotVoiceChat_WantOnOffense(bs: *mut bot_state_t, client: c_int, _mode: c_int) {
    let mut netname = [0 as c_char; MAX_NETNAME as usize];
    let mut preference: c_int;

    preference = BotGetTeamMateTaskPreference(bs, client);
    preference &= !TEAMTP_DEFENDER;
    preference |= TEAMTP_ATTACKER;
    BotSetTeamMateTaskPreference(bs, client, preference);
    //
    EasyClientName(client, netname.as_mut_ptr(), netname.len() as c_int);
    BotAI_BotInitialChat(bs, s!("keepinmind"), netname.as_mut_ptr(), null_mut::<c_char>());
    trap_BotEnterChat((*bs).cs, client, CHAT_TELL);
    BotVoiceChatOnly(bs, client, VOICECHAT_YES as *mut c_char);
    trap_EA_Action((*bs).client, ACTION_AFFIRMATIVE);
}

#[no_mangle]
pub unsafe extern "C" fn BotVoiceChat_Dummy(_bs: *mut bot_state_t, _client: c_int, _mode: c_int) {}

#[no_mangle]
pub static mut voiceCommands: [voiceCommand_t; 15] = [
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

#[no_mangle]
pub unsafe extern "C" fn BotVoiceChatCommand(bs: *mut bot_state_t, mode: c_int, voiceChat: *mut c_char) -> c_int {
    let _voiceOnly: c_int;
    let clientNum: c_int;
    let _color: c_int;
    let mut ptr: *mut c_char;
    let mut buf = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let mut cmd: *mut c_char;

    if TeamPlayIsOn() == 0 {
        return qfalse;
    }

    if mode == SAY_ALL {
        return qfalse; // don't do anything with voice chats to everyone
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

    if BotSameTeam(bs, clientNum) == 0 {
        return qfalse;
    }

    let mut i = 0usize;
    while !voiceCommands[i].cmd.is_null() {
        if Q_stricmp(cmd, voiceCommands[i].cmd) == 0 {
            (voiceCommands[i].func)(bs, clientNum, mode);
            return qtrue;
        }
        i += 1;
    }
    qfalse
}
