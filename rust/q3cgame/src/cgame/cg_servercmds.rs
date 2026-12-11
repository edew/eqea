//! cg_servercmds.c: reliably sequenced text commands sent by the server.
//! These are processed at snapshot transition time, so there will
//! definitely be a valid snapshot this frame. Also the configstring
//! updates and the missionpack's voice chats.
//!
//! Found in the C:
//! - CG_ParseTeamInfo stores a count and client numbers from the server
//!   unchecked into sortedTeamPlayers[TEAM_MAXOVERLAY] and
//!   cgs.clientinfo[MAX_CLIENTS]. The port clamps the count to
//!   TEAM_MAXOVERLAY and takes an out-of-range client as 0, as
//!   CG_ParseScores does in the same file.
//! - CG_ShaderStateChanged strncpys each part of CS_SHADERSTATE into its
//!   buffer (MAX_QPATH, MAX_QPATH, 16) with the part's length: a longer part
//!   is cut to the buffer.
//! - CG_ConfigStringModified copies a team vote string with the size of
//!   both strings (Q_strncpyz pads it with zeros), so the second one writes
//!   past cgs.teamVoteString: the size is what is left of the array.
//! - CG_GetVoiceChat's index `random() * numSounds` is numSounds when rand
//!   gives 0x7fff, past the arrays for a full chat (MAX_VOICESOUNDS): it is
//!   cut to the last.
//! - CG_AddBufferedVoiceChat steps voiceChatBufferOut past the end of the
//!   ring (no `% MAX_VOICECHATBUFFER`), which CG_PlayBufferedVoiceChats
//!   then indexes: the step wraps.
//! - CG_ServerCommand passes three CG_Argv calls to trap_R_RemapShader,
//!   which all return CG_Argv's one buffer: what it holds depends on the
//!   order the compiler evaluates the arguments (unspecified). The port
//!   evaluates left to right.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use std::ffi::{CStr, CString};
use q3shared::q_str::Q_COLOR_ESCAPE;

/// A NUL-terminated constant of menudef.h (a byte string) as a C string
#[cfg(missionpack)]
fn vc(b: &[u8]) -> &CStr {
    CStr::from_bytes_with_nul(b).unwrap()
}

/// the valid orders of the voice chats and their team tasks
#[cfg(missionpack)]
fn validOrders() -> [(&'static CStr, c_int); 9] {
    [
        (vc(VOICECHAT_GETFLAG), TEAMTASK_OFFENSE as c_int),
        (vc(VOICECHAT_OFFENSE), TEAMTASK_OFFENSE as c_int),
        (vc(VOICECHAT_DEFEND), TEAMTASK_DEFENSE as c_int),
        (vc(VOICECHAT_DEFENDFLAG), TEAMTASK_DEFENSE as c_int),
        (vc(VOICECHAT_PATROL), TEAMTASK_PATROL as c_int),
        (vc(VOICECHAT_CAMP), TEAMTASK_CAMP as c_int),
        (vc(VOICECHAT_FOLLOWME), TEAMTASK_FOLLOW as c_int),
        (vc(VOICECHAT_RETURNFLAG), TEAMTASK_RETRIEVE as c_int),
        (vc(VOICECHAT_FOLLOWFLAGCARRIER), TEAMTASK_ESCORT as c_int),
    ]
}

#[cfg(missionpack)]
fn CG_ValidOrder(p: &CStr) -> c_int {
    for (order, taskNum) in validOrders() {
        if Q_stricmp(p, order) == 0 {
            return taskNum;
        }
    }
    -1
}

fn argi(cx: Cx, n: c_int) -> c_int {
    atoi(&CG_Argv(cx, n))
}

/// the character at `i` of a string: its NUL past the end
fn char_at(s: &CStr, i: usize) -> c_int {
    s.to_bytes_with_nul().get(i).map_or(0, |&b| b as c_char as c_int)
}

#[cfg_attr(missionpack, allow(unsafe_code))]
/// CG_ParseScores
fn CG_ParseScores(mut cx: Cx) {
    cx.cg.numScores = argi(cx, 1);
    if cx.cg.numScores > MAX_CLIENTS as c_int {
        cx.cg.numScores = MAX_CLIENTS as c_int;
    }

    cx.cg.teamScores[0] = argi(cx, 2);
    cx.cg.teamScores[1] = argi(cx, 3);

    // (all zero)
    cx.cg.scores = [score_t {
        client: 0,
        score: 0,
        ping: 0,
        time: 0,
        scoreFlags: 0,
        powerUps: 0,
        accuracy: 0,
        impressiveCount: 0,
        excellentCount: 0,
        guantletCount: 0,
        defendCount: 0,
        assistCount: 0,
        captures: 0,
        perfect: 0,
        team: 0,
    }; 64];
    let mut i: c_int = 0;
    while i < cx.cg.numScores {
        let mut s = cx.cg.scores[i as usize];
        let b = i * 14;
        s.client = argi(cx, b + 4);
        s.score = argi(cx, b + 5);
        s.ping = argi(cx, b + 6);
        s.time = argi(cx, b + 7);
        s.scoreFlags = argi(cx, b + 8);
        let powerups = argi(cx, b + 9);
        s.accuracy = argi(cx, b + 10);
        s.impressiveCount = argi(cx, b + 11);
        s.excellentCount = argi(cx, b + 12);
        s.guantletCount = argi(cx, b + 13);
        s.defendCount = argi(cx, b + 14);
        s.assistCount = argi(cx, b + 15);
        s.perfect = argi(cx, b + 16) as qboolean;
        s.captures = argi(cx, b + 17);

        if s.client < 0 || s.client >= MAX_CLIENTS as c_int {
            s.client = 0;
        }
        cx.cgs.clientinfo[s.client as usize].score = s.score;
        cx.cgs.clientinfo[s.client as usize].powerups = powerups;

        s.team = cx.cgs.clientinfo[s.client as usize].team;
        cx.cg.scores[i as usize] = s;
        i += 1;
    }
    #[cfg(missionpack)]
    // SAFETY: cg_main's (missionpack) function takes the state it is given; None is no menu
    unsafe { CG_SetScoreSelection(cx, None) };
}

/// CG_ParseTeamInfo
fn CG_ParseTeamInfo(mut cx: Cx) {
    cx.numSortedTeamPlayers = argi(cx, 1);
    // unchecked in the C (see the module comment)
    if cx.numSortedTeamPlayers > TEAM_MAXOVERLAY as c_int {
        cx.numSortedTeamPlayers = TEAM_MAXOVERLAY as c_int;
    }

    let mut i: c_int = 0;
    while i < cx.numSortedTeamPlayers {
        let mut client = argi(cx, i * 6 + 2);
        if client < 0 || client >= MAX_CLIENTS as c_int {
            client = 0;
        }

        cx.sortedTeamPlayers[i as usize] = client;

        let location = argi(cx, i * 6 + 3);
        let health = argi(cx, i * 6 + 4);
        let armor = argi(cx, i * 6 + 5);
        let curWeapon = argi(cx, i * 6 + 6);
        let powerups = argi(cx, i * 6 + 7);
        let ci = &mut cx.cgs.clientinfo[client as usize];
        ci.location = location;
        ci.health = health;
        ci.armor = armor;
        ci.curWeapon = curWeapon;
        ci.powerups = powerups;
        i += 1;
    }
}

/// CG_ParseServerinfo: this is called explicitly when the gamestate is
/// first received, and whenever the server updates any serverinfo flagged
/// cvars
pub fn CG_ParseServerinfo(mut cx: Cx) {
    let info = CG_ConfigString(cx, CS_SERVERINFO as c_int);
    cx.cgs.gametype = atoi(&Info_ValueForKey(&info, c"g_gametype")) as gametype_t;
    trap_Cvar_Set(c"g_gametype", &va!(c"%i", cx.cgs.gametype as c_int));
    cx.cgs.dmflags = atoi(&Info_ValueForKey(&info, c"dmflags"));
    cx.cgs.teamflags = atoi(&Info_ValueForKey(&info, c"teamflags"));
    cx.cgs.fraglimit = atoi(&Info_ValueForKey(&info, c"fraglimit"));
    cx.cgs.capturelimit = atoi(&Info_ValueForKey(&info, c"capturelimit"));
    cx.cgs.timelimit = atoi(&Info_ValueForKey(&info, c"timelimit"));
    cx.cgs.maxclients = atoi(&Info_ValueForKey(&info, c"sv_maxclients"));
    let mapname = Info_ValueForKey(&info, c"mapname");
    com_sprintf!(&mut cx.cgs.mapname, c"maps/%s.bsp", &mapname);
    Q_strncpyz(&mut cx.cgs.redTeam, &Info_ValueForKey(&info, c"g_redTeam"));
    trap_Cvar_Set(c"g_redTeam", cstr(&cx.cgs.redTeam));
    Q_strncpyz(&mut cx.cgs.blueTeam, &Info_ValueForKey(&info, c"g_blueTeam"));
    trap_Cvar_Set(c"g_blueTeam", cstr(&cx.cgs.blueTeam));
}

/// CG_ParseWarmup
fn CG_ParseWarmup(mut cx: Cx) {
    let info = CG_ConfigString(cx, CS_WARMUP as c_int);

    let warmup = atoi(&info);
    cx.cg.warmupCount = -1;

    if warmup == 0 && cx.cg.warmup != 0 {
    } else if warmup > 0 && cx.cg.warmup <= 0 {
        #[cfg(missionpack)]
        if cx.cgs.gametype >= GT_CTF && cx.cgs.gametype <= GT_HARVESTER {
            trap_S_StartLocalSound(cx.cgs.media.countPrepareTeamSound, CHAN_ANNOUNCER as c_int);
        } else {
            trap_S_StartLocalSound(cx.cgs.media.countPrepareSound, CHAN_ANNOUNCER as c_int);
        }
        #[cfg(not(missionpack))]
        trap_S_StartLocalSound(cx.cgs.media.countPrepareSound, CHAN_ANNOUNCER as c_int);
    }

    cx.cg.warmup = warmup;
}

/// CG_SetConfigValues: called on load to set the initial values from
/// configure strings
pub fn CG_SetConfigValues(mut cx: Cx) {
    cx.cgs.scores1 = atoi(&CG_ConfigString(cx, CS_SCORES1 as c_int));
    cx.cgs.scores2 = atoi(&CG_ConfigString(cx, CS_SCORES2 as c_int));
    cx.cgs.levelStartTime = atoi(&CG_ConfigString(cx, CS_LEVEL_START_TIME as c_int));
    if cx.cgs.gametype == GT_CTF {
        let s = CG_ConfigString(cx, CS_FLAGSTATUS as c_int);
        cx.cgs.redflag = char_at(&s, 0) - '0' as c_int;
        cx.cgs.blueflag = char_at(&s, 1) - '0' as c_int;
    } else {
        #[cfg(missionpack)]
        if cx.cgs.gametype == GT_1FCTF {
            let s = CG_ConfigString(cx, CS_FLAGSTATUS as c_int);
            cx.cgs.flagStatus = char_at(&s, 0) - '0' as c_int;
        }
    }
    cx.cg.warmup = atoi(&CG_ConfigString(cx, CS_WARMUP as c_int));
}

/// strncpy(dest, src, len); dest[len] = 0, with len cut to the buffer
/// (see the module comment)
fn copy_part(dest: &mut [c_char], src: &[u8]) {
    let len = if src.len() < dest.len() { src.len() } else { dest.len() - 1 };
    for k in 0..len {
        dest[k] = src[k] as c_char;
    }
    dest[len] = 0;
}

/// the offset of the first `c` in `s` (strstr of a one character string)
fn find(s: &[u8], c: u8) -> Option<usize> {
    s.iter().position(|&b| b == c)
}

/// CG_ShaderStateChanged
pub fn CG_ShaderStateChanged(cx: Cx) {
    let mut originalShader = [0 as c_char; MAX_QPATH as usize];
    let mut newShader = [0 as c_char; MAX_QPATH as usize];
    let mut timeOffset = [0 as c_char; 16];

    let state = CG_ConfigString(cx, CS_SHADERSTATE as c_int);
    let mut o: Option<&[u8]> = Some(state.to_bytes());
    while let Some(os) = o {
        if os.is_empty() {
            break;
        }
        let Some(ni) = find(os, b'=') else { break };
        copy_part(&mut originalShader, &os[..ni]);
        let n = &os[ni + 1..];
        let Some(ti) = find(n, b':') else { break };
        copy_part(&mut newShader, &n[..ti]);
        let t = &n[ti + 1..];
        match find(t, b'@') {
            Some(oi) => {
                copy_part(&mut timeOffset, &t[..oi]);
                o = Some(&t[oi + 1..]);
                trap_R_RemapShader(cstr(&originalShader), cstr(&newShader), cstr(&timeOffset));
            }
            None => o = None,
        }
    }
}

/// CG_ConfigStringModified
fn CG_ConfigStringModified(mut cx: Cx) {
    let num = argi(cx, 1);

    // get the gamestate from the client system, which will have the
    // new configstring already integrated
    trap_GetGameState(&mut cx.cgs.gameState);

    // look up the individual string that was modified
    let str_ = CG_ConfigString(cx, num);

    // do something with it if necessary
    if num == CS_MUSIC as c_int {
        CG_StartMusic(cx);
    } else if num == CS_SERVERINFO as c_int {
        CG_ParseServerinfo(cx);
    } else if num == CS_WARMUP as c_int {
        CG_ParseWarmup(cx);
    } else if num == CS_SCORES1 as c_int {
        cx.cgs.scores1 = atoi(&str_);
    } else if num == CS_SCORES2 as c_int {
        cx.cgs.scores2 = atoi(&str_);
    } else if num == CS_LEVEL_START_TIME as c_int {
        cx.cgs.levelStartTime = atoi(&str_);
    } else if num == CS_VOTE_TIME as c_int {
        cx.cgs.voteTime = atoi(&str_);
        cx.cgs.voteModified = qtrue;
    } else if num == CS_VOTE_YES as c_int {
        cx.cgs.voteYes = atoi(&str_);
        cx.cgs.voteModified = qtrue;
    } else if num == CS_VOTE_NO as c_int {
        cx.cgs.voteNo = atoi(&str_);
        cx.cgs.voteModified = qtrue;
    } else if num == CS_VOTE_STRING as c_int {
        Q_strncpyz(&mut cx.cgs.voteString, &str_);
        #[cfg(missionpack)]
        trap_S_StartLocalSound(cx.cgs.media.voteNow, CHAN_ANNOUNCER as c_int);
    } else if num >= CS_TEAMVOTE_TIME as c_int && num <= CS_TEAMVOTE_TIME as c_int + 1 {
        let k = (num - CS_TEAMVOTE_TIME as c_int) as usize;
        cx.cgs.teamVoteTime[k] = atoi(&str_);
        cx.cgs.teamVoteModified[k] = qtrue;
    } else if num >= CS_TEAMVOTE_YES as c_int && num <= CS_TEAMVOTE_YES as c_int + 1 {
        let k = (num - CS_TEAMVOTE_YES as c_int) as usize;
        cx.cgs.teamVoteYes[k] = atoi(&str_);
        cx.cgs.teamVoteModified[k] = qtrue;
    } else if num >= CS_TEAMVOTE_NO as c_int && num <= CS_TEAMVOTE_NO as c_int + 1 {
        let k = (num - CS_TEAMVOTE_NO as c_int) as usize;
        cx.cgs.teamVoteNo[k] = atoi(&str_);
        cx.cgs.teamVoteModified[k] = qtrue;
    } else if num >= CS_TEAMVOTE_STRING as c_int && num <= CS_TEAMVOTE_STRING as c_int + 1 {
        let k = (num - CS_TEAMVOTE_STRING as c_int) as usize;
        // the C gives the size of both strings (see the module comment)
        let each = cx.cgs.teamVoteString[0].len();
        Q_strncpyz(&mut cx.cgs.teamVoteString.as_flattened_mut()[k * each..], &str_);
        #[cfg(missionpack)]
        trap_S_StartLocalSound(cx.cgs.media.voteNow, CHAN_ANNOUNCER as c_int);
    } else if num == CS_INTERMISSION as c_int {
        cx.cg.intermissionStarted = atoi(&str_) as qboolean;
    } else if num >= CS_MODELS as c_int && num < CS_MODELS as c_int + MAX_MODELS as c_int {
        cx.cgs.gameModels[(num - CS_MODELS as c_int) as usize] = trap_R_RegisterModel(&str_);
    } else if num >= CS_SOUNDS as c_int && num < CS_SOUNDS as c_int + MAX_MODELS as c_int {
        if char_at(&str_, 0) != b'*' as c_char as c_int {
            // player specific sounds don't register here
            cx.cgs.gameSounds[(num - CS_SOUNDS as c_int) as usize] = trap_S_RegisterSound(&str_, false);
        }
    } else if num >= CS_PLAYERS as c_int && num < CS_PLAYERS as c_int + MAX_CLIENTS as c_int {
        CG_NewClientInfo(cx, num - CS_PLAYERS as c_int);
        CG_BuildSpectatorString(cx);
    } else if num == CS_FLAGSTATUS as c_int {
        if cx.cgs.gametype == GT_CTF {
            // format is rb where its red/blue, 0 is at base, 1 is taken, 2 is dropped
            cx.cgs.redflag = char_at(&str_, 0) - '0' as c_int;
            cx.cgs.blueflag = char_at(&str_, 1) - '0' as c_int;
        } else {
            #[cfg(missionpack)]
            if cx.cgs.gametype == GT_1FCTF {
                cx.cgs.flagStatus = char_at(&str_, 0) - '0' as c_int;
            }
        }
    } else if num == CS_SHADERSTATE as c_int {
        CG_ShaderStateChanged(cx);
    }
}

/// CG_AddToTeamChat
fn CG_AddToTeamChat(mut cx: Cx, str_: &CStr) {
    let chatHeight = if cx.cv.cg_teamChatHeight.integer < TEAMCHAT_HEIGHT as c_int {
        cx.cv.cg_teamChatHeight.integer
    } else {
        TEAMCHAT_HEIGHT as c_int
    };

    if chatHeight <= 0 || cx.cv.cg_teamChatTime.integer <= 0 {
        // team chat disabled, dump into normal chat
        cx.cgs.teamLastChatPos = 0;
        cx.cgs.teamChatPos = 0;
        return;
    }

    // the text, as characters (a NUL past the end)
    let src = chars(str_);
    let at = |i: usize| -> c_char { src.get(i).copied().unwrap_or(0) };
    // p is an index into the row of teamChatMsgs that the message is in
    let mut row = (cx.cgs.teamChatPos % chatHeight) as usize;

    let mut len: c_int = 0;

    let mut p: usize = 0;
    cx.cgs.teamChatMsgs[row][p] = 0;

    let mut lastcolor: c_char = b'7' as c_char;

    let mut si: usize = 0;
    let mut ls: Option<usize> = None;
    while at(si) != 0 {
        if len > TEAMCHAT_WIDTH as c_int - 1 {
            if let Some(ls) = ls {
                si -= p - ls;
                si += 1;
                p -= p - ls;
            }
            cx.cgs.teamChatMsgs[row][p] = 0;

            let slot = (cx.cgs.teamChatPos % chatHeight) as usize;
            cx.cgs.teamChatMsgTimes[slot] = cx.cg.time;

            cx.cgs.teamChatPos = cx.cgs.teamChatPos.wrapping_add(1);
            row = (cx.cgs.teamChatPos % chatHeight) as usize;
            p = 0;
            cx.cgs.teamChatMsgs[row][p] = 0;
            cx.cgs.teamChatMsgs[row][p] = Q_COLOR_ESCAPE as c_char;
            p += 1;
            cx.cgs.teamChatMsgs[row][p] = lastcolor;
            p += 1;
            len = 0;
            ls = None;
        }

        if Q_IsColorString(&src[si..]) {
            cx.cgs.teamChatMsgs[row][p] = at(si);
            p += 1;
            si += 1;
            lastcolor = at(si);
            cx.cgs.teamChatMsgs[row][p] = at(si);
            p += 1;
            si += 1;
            continue;
        }
        if at(si) == b' ' as c_char {
            ls = Some(p);
        }
        cx.cgs.teamChatMsgs[row][p] = at(si);
        p += 1;
        si += 1;
        len += 1;
    }
    cx.cgs.teamChatMsgs[row][p] = 0;

    let slot = (cx.cgs.teamChatPos % chatHeight) as usize;
    cx.cgs.teamChatMsgTimes[slot] = cx.cg.time;
    cx.cgs.teamChatPos = cx.cgs.teamChatPos.wrapping_add(1);

    if cx.cgs.teamChatPos.wrapping_sub(cx.cgs.teamLastChatPos) > chatHeight {
        cx.cgs.teamLastChatPos = cx.cgs.teamChatPos.wrapping_sub(chatHeight);
    }
}

/// CG_MapRestart: the server has issued a map_restart, so the next
/// snapshot is completely new and should not be interpolated to.
///
/// A tournement restart will clear everything, but doesn't require a
/// reload of all the media
fn CG_MapRestart(mut cx: Cx) {
    if cx.cv.cg_showmiss.integer != 0 {
        cg_printf!(c"CG_MapRestart\n");
    }

    CG_InitLocalEntities(cx);
    CG_InitMarkPolys(cx);
    CG_ClearParticles(cx);

    // make sure the "3 frags left" warnings play again
    cx.cg.fraglimitWarnings = 0;

    cx.cg.timelimitWarnings = 0;

    cx.cg.intermissionStarted = qfalse;

    cx.cgs.voteTime = 0;

    cx.cg.mapRestart = qtrue;

    CG_StartMusic(cx);

    trap_S_ClearLoopingSounds(true);

    // we really should clear more parts of cg here and stop sounds

    // play the "fight" sound if this is a restart without warmup
    if cx.cg.warmup == 0
    /* && cgs.gametype == GT_TOURNAMENT */
    {
        trap_S_StartLocalSound(cx.cgs.media.countFightSound, CHAN_ANNOUNCER as c_int);
        CG_CenterPrint(cx, c"FIGHT!", 120, GIANTCHAR_WIDTH as c_int * 2);
    }
    #[cfg(missionpack)]
    {
        if cx.cv.cg_singlePlayerActive.integer != 0 {
            trap_Cvar_Set(c"ui_matchStartTime", &va!(c"%i", cx.cg.time));
            if cx.cv.cg_recordSPDemo.integer != 0 && cx.cv.cg_recordSPDemoName.string[0] != 0 {
                trap_SendConsoleCommand(&va!(
                    c"set g_synchronousclients 1 ; record %s \n",
                    cstr(&cx.cv.cg_recordSPDemoName.string),
                ));
            }
        }
    }
    trap_Cvar_Set(c"cg_thirdPerson", c"0");
}

#[cfg(missionpack)]
pub const MAX_VOICEFILESIZE: usize = 16384;
#[cfg(missionpack)]
pub const MAX_VOICEFILES: usize = 8;
#[cfg(missionpack)]
pub const MAX_VOICECHATS: usize = 64;
#[cfg(missionpack)]
pub const MAX_VOICESOUNDS: usize = 64;
#[cfg(missionpack)]
pub const MAX_CHATSIZE: usize = 64;
#[cfg(missionpack)]
pub const MAX_HEADMODELS: usize = 64;

#[cfg(missionpack)]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct voiceChat_t {
    pub id: [c_char; 64],
    pub numSounds: c_int,
    pub sounds: [sfxHandle_t; MAX_VOICESOUNDS],
    pub chats: [[c_char; MAX_CHATSIZE]; MAX_VOICESOUNDS],
}

#[cfg(missionpack)]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct voiceChatList_t {
    pub name: [c_char; 64],
    pub gender: c_int,
    pub numVoiceChats: c_int,
    pub voiceChats: [voiceChat_t; MAX_VOICECHATS],
}

#[cfg(missionpack)]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct headModelVoiceChat_t {
    pub headmodel: [c_char; 64],
    pub voiceChatNum: c_int,
}

#[cfg(missionpack)]
/// CG_ParseVoiceChats: `compress` is !cg_buildScript.integer (the C read
/// the cvar here)
pub fn CG_ParseVoiceChats(
    filename: &CStr,
    voiceChatList: &mut voiceChatList_t,
    maxVoiceChats: c_int,
    compress: bool,
) -> c_int {
    let mut f: fileHandle_t = 0;
    let mut buf = [0 as c_char; MAX_VOICEFILESIZE];

    let len = trap_FS_FOpenFile(filename, Some(&mut f), FS_READ);
    if f == 0 {
        trap_Print(&va!(c"^1voice chat file not found: %s\n", filename));
        return qfalse as c_int;
    }
    if len >= MAX_VOICEFILESIZE as c_int {
        trap_Print(&va!(
            c"^1voice chat file too large: %s is %i, max allowed is %i",
            filename,
            len,
            MAX_VOICEFILESIZE as c_int,
        ));
        trap_FS_FCloseFile(f);
        return qfalse as c_int;
    }

    trap_FS_Read(&mut buf[..len as usize], f);
    buf[len as usize] = 0;
    trap_FS_FCloseFile(f);

    let mut p: Option<&[c_char]> = Some(&buf[..len as usize]);

    com_sprintf!(&mut voiceChatList.name, c"%s", filename);
    let mut i: c_int = 0;
    while i < maxVoiceChats {
        voiceChatList.voiceChats[i as usize].id[0] = 0;
        i += 1;
    }
    let mut token = COM_ParseExt(&mut p, true);
    if token.is_empty() {
        return qtrue as c_int;
    }
    if Q_stricmp(&token, c"female") == 0 {
        voiceChatList.gender = GENDER_FEMALE as c_int;
    } else if Q_stricmp(&token, c"male") == 0 {
        voiceChatList.gender = GENDER_MALE as c_int;
    } else if Q_stricmp(&token, c"neuter") == 0 {
        voiceChatList.gender = GENDER_NEUTER as c_int;
    } else {
        trap_Print(&va!(c"^1expected gender not found in voice chat file: %s\n", filename));
        return qfalse as c_int;
    }

    voiceChatList.numVoiceChats = 0;
    loop {
        token = COM_ParseExt(&mut p, true);
        if token.is_empty() {
            return qtrue as c_int;
        }
        let vc = &mut voiceChatList.voiceChats[voiceChatList.numVoiceChats as usize];
        com_sprintf!(&mut vc.id, c"%s", &token);
        token = COM_ParseExt(&mut p, true);
        if Q_stricmp(&token, c"{") != 0 {
            trap_Print(&va!(c"^1expected { found %s in voice chat file: %s\n", &token, filename));
            return qfalse as c_int;
        }
        vc.numSounds = 0;
        loop {
            token = COM_ParseExt(&mut p, true);
            if token.is_empty() {
                return qtrue as c_int;
            }
            if Q_stricmp(&token, c"}") == 0 {
                break;
            }
            let sound = trap_S_RegisterSound(&token, compress);
            vc.sounds[vc.numSounds as usize] = sound;
            token = COM_ParseExt(&mut p, true);
            if token.is_empty() {
                return qtrue as c_int;
            }
            com_sprintf!(&mut vc.chats[vc.numSounds as usize], c"%s", &token);
            if sound != 0 {
                vc.numSounds += 1;
            }
            if vc.numSounds >= MAX_VOICESOUNDS as c_int {
                break;
            }
        }
        voiceChatList.numVoiceChats += 1;
        if voiceChatList.numVoiceChats >= maxVoiceChats {
            return qtrue as c_int;
        }
    }
}

#[cfg(missionpack)]
/// CG_LoadVoiceChats
pub fn CG_LoadVoiceChats(mut cx: Cx) {
    let size = trap_MemoryRemaining();
    let files = [
        c"scripts/female1.voice",
        c"scripts/female2.voice",
        c"scripts/female3.voice",
        c"scripts/male1.voice",
        c"scripts/male2.voice",
        c"scripts/male3.voice",
        c"scripts/male4.voice",
        c"scripts/male5.voice",
    ];
    let compress = cx.cv.cg_buildScript.integer == 0;
    for (k, f) in files.iter().enumerate() {
        CG_ParseVoiceChats(f, &mut cx.voiceChatLists[k], MAX_VOICECHATS as c_int, compress);
    }
    cg_printf!(c"voice chat memory size = %d\n", size.wrapping_sub(trap_MemoryRemaining()));
}

#[cfg(missionpack)]
/// CG_HeadModelVoiceChats
pub fn CG_HeadModelVoiceChats(cx: Cx, filename: &CStr) -> c_int {
    let mut f: fileHandle_t = 0;
    let mut buf = [0 as c_char; MAX_VOICEFILESIZE];

    let len = trap_FS_FOpenFile(filename, Some(&mut f), FS_READ);
    if f == 0 {
        //trap_Print( va( "voice chat file not found: %s\n", filename ) );
        return -1;
    }
    if len >= MAX_VOICEFILESIZE as c_int {
        trap_Print(&va!(
            c"^1voice chat file too large: %s is %i, max allowed is %i",
            filename,
            len,
            MAX_VOICEFILESIZE as c_int,
        ));
        trap_FS_FCloseFile(f);
        return -1;
    }

    trap_FS_Read(&mut buf[..len as usize], f);
    buf[len as usize] = 0;
    trap_FS_FCloseFile(f);

    let mut p: Option<&[c_char]> = Some(&buf[..len as usize]);

    let token = COM_ParseExt(&mut p, true);
    if token.is_empty() {
        return -1;
    }

    for i in 0..MAX_VOICEFILES {
        if Q_stricmp(&token, cstr(&cx.voiceChatLists[i].name)) == 0 {
            return i as c_int;
        }
    }

    //FIXME: maybe try to load the .voice file which name is stored in token?

    -1
}

#[cfg(missionpack)]
/// CG_GetVoiceChat: the sound and the chat text of `id`, if the list has it
pub fn CG_GetVoiceChat(voiceChatList: &voiceChatList_t, id: &CStr) -> Option<(sfxHandle_t, CString)> {
    let mut i: c_int = 0;
    while i < voiceChatList.numVoiceChats {
        let vc = &voiceChatList.voiceChats[i as usize];
        if Q_stricmp(id, cstr(&vc.id)) == 0 {
            let mut rnd = c_ftoi(random() * vc.numSounds as f32);
            // past the arrays in the C (see the module comment)
            if rnd >= MAX_VOICESOUNDS as c_int {
                rnd = MAX_VOICESOUNDS as c_int - 1;
            }
            return Some((vc.sounds[rnd as usize], CString::from(cstr(&vc.chats[rnd as usize]))));
        }
        i += 1;
    }
    None
}

#[cfg(missionpack)]
/// CG_VoiceChatListForClient: the number of the list in cx.voiceChatLists
pub fn CG_VoiceChatListForClient(mut cx: Cx, mut clientNum: c_int) -> usize {
    let mut filename = [0 as c_char; MAX_QPATH as usize];
    let mut headModelName = [0 as c_char; MAX_QPATH as usize];

    if clientNum < 0 || clientNum >= MAX_CLIENTS as c_int {
        clientNum = 0;
    }
    let ci = clientNum as usize;

    for k in 0..2 {
        let hm = &cx.cgs.clientinfo[ci].headModelName;
        let starred = hm[0] == b'*' as c_char;
        let name = cstr(&hm[starred as usize..]);
        if k == 0 {
            com_sprintf!(&mut headModelName, c"%s/%s", name, cstr(&cx.cgs.clientinfo[ci].headSkinName));
        } else {
            com_sprintf!(&mut headModelName, c"%s", name);
        }
        // find the voice file for the head model the client uses
        let mut i = 0;
        while i < MAX_HEADMODELS {
            if Q_stricmp(cstr(&cx.headModelVoiceChat[i].headmodel), cstr(&headModelName)) == 0 {
                break;
            }
            i += 1;
        }
        if i < MAX_HEADMODELS {
            return cx.headModelVoiceChat[i].voiceChatNum as usize;
        }
        // find a <headmodelname>.vc file
        for i in 0..MAX_HEADMODELS {
            if cx.headModelVoiceChat[i].headmodel[0] == 0 {
                com_sprintf!(&mut filename, c"scripts/%s.vc", cstr(&headModelName));
                let voiceChatNum = CG_HeadModelVoiceChats(cx, cstr(&filename));
                if voiceChatNum == -1 {
                    break;
                }
                let h = &mut cx.headModelVoiceChat[i];
                com_sprintf!(&mut h.headmodel, c"%s", cstr(&headModelName));
                h.voiceChatNum = voiceChatNum;
                return h.voiceChatNum as usize;
            }
        }
    }
    let mut gender = cx.cgs.clientinfo[ci].gender as c_int;
    for _k in 0..2 {
        // just pick the first with the right gender
        for i in 0..MAX_VOICEFILES {
            if cx.voiceChatLists[i].name[0] != 0 {
                if cx.voiceChatLists[i].gender == gender {
                    // store this head model with voice chat for future reference
                    for j in 0..MAX_HEADMODELS {
                        let h = &mut cx.headModelVoiceChat[j];
                        if h.headmodel[0] == 0 {
                            com_sprintf!(&mut h.headmodel, c"%s", cstr(&headModelName));
                            h.voiceChatNum = i as c_int;
                            break;
                        }
                    }
                    return i;
                }
            }
        }
        // fall back to male gender because we don't have neuter in the mission pack
        if gender == GENDER_MALE as c_int {
            break;
        }
        gender = GENDER_MALE as c_int;
    }
    // store this head model with voice chat for future reference
    for j in 0..MAX_HEADMODELS {
        let h = &mut cx.headModelVoiceChat[j];
        if h.headmodel[0] == 0 {
            com_sprintf!(&mut h.headmodel, c"%s", cstr(&headModelName));
            h.voiceChatNum = 0;
            break;
        }
    }
    // just return the first voice chat list
    0
}

#[cfg(missionpack)]
pub const MAX_VOICECHATBUFFER: c_int = 32;

#[cfg(missionpack)]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct bufferedVoiceChat_t {
    pub clientNum: c_int,
    pub snd: sfxHandle_t,
    pub voiceOnly: c_int,
    pub cmd: [c_char; MAX_SAY_TEXT as usize],
    pub message: [c_char; MAX_SAY_TEXT as usize],
}

#[cfg(missionpack)]
#[allow(unsafe_code)]
/// CG_PlayVoiceChat
pub fn CG_PlayVoiceChat(mut cx: Cx, vchat: &bufferedVoiceChat_t) {
    #[cfg(missionpack)]
    {
        // if we are going into the intermission, don't start any voices
        if cx.cg.intermissionStarted != 0 {
            return;
        }

        if cx.cv.cg_noVoiceChats.integer == 0 {
            trap_S_StartLocalSound(vchat.snd, CHAN_VOICE as c_int);
            if vchat.clientNum != cx.cg.snap().ps.clientNum {
                let orderTask = CG_ValidOrder(cstr(&vchat.cmd));
                if orderTask > 0 {
                    cx.cgs.acceptOrderTime = cx.cg.time.wrapping_add(5000);
                    Q_strncpyz(&mut cx.cgs.acceptVoice, cstr(&vchat.cmd));
                    cx.cgs.acceptTask = orderTask;
                    cx.cgs.acceptLeader = vchat.clientNum;
                }
                // see if this was an order
                // SAFETY: cg_newdraw's (missionpack) function takes the state it is given
                unsafe { CG_ShowResponseHead(cx) };
            }
        }
        if vchat.voiceOnly == 0 && cx.cv.cg_noVoiceText.integer == 0 {
            CG_AddToTeamChat(cx, cstr(&vchat.message));
            cg_printf!(c"%s\n", cstr(&vchat.message));
        }
        let slot = cx.cg.voiceChatBufferOut as usize;
        cx.voiceChatBuffer[slot].snd = 0;
    }
}

/// CG_PlayBufferedVoiceChats
#[cfg_attr(not(missionpack), allow(unused_mut, unused_variables))]
pub fn CG_PlayBufferedVoiceChats(mut cx: Cx) {
    #[cfg(missionpack)]
    {
        if cx.cg.voiceChatTime < cx.cg.time {
            if cx.cg.voiceChatBufferOut != cx.cg.voiceChatBufferIn
                && cx.voiceChatBuffer[cx.cg.voiceChatBufferOut as usize].snd != 0
            {
                //
                let slot = cx.cg.voiceChatBufferOut as usize;
                let vchat = cx.voiceChatBuffer[slot];
                CG_PlayVoiceChat(cx, &vchat);
                //
                cx.cg.voiceChatBufferOut = (cx.cg.voiceChatBufferOut + 1) % MAX_VOICECHATBUFFER;
                cx.cg.voiceChatTime = cx.cg.time.wrapping_add(1000);
            }
        }
    }
}

#[cfg(missionpack)]
/// CG_AddBufferedVoiceChat
pub fn CG_AddBufferedVoiceChat(mut cx: Cx, vchat: &bufferedVoiceChat_t) {
    #[cfg(missionpack)]
    {
        // if we are going into the intermission, don't start any voices
        if cx.cg.intermissionStarted != 0 {
            return;
        }

        let slot = cx.cg.voiceChatBufferIn as usize;
        cx.voiceChatBuffer[slot] = *vchat;
        cx.cg.voiceChatBufferIn = (cx.cg.voiceChatBufferIn + 1) % MAX_VOICECHATBUFFER;
        if cx.cg.voiceChatBufferIn == cx.cg.voiceChatBufferOut {
            let slot = cx.cg.voiceChatBufferOut as usize;
            let vchat = cx.voiceChatBuffer[slot];
            CG_PlayVoiceChat(cx, &vchat);
            // past the ring in the C (see the module comment)
            cx.cg.voiceChatBufferOut = (cx.cg.voiceChatBufferOut + 1) % MAX_VOICECHATBUFFER;
        }
    }
}

#[cfg(missionpack)]
/// CG_VoiceChatLocal
pub fn CG_VoiceChatLocal(
    mut cx: Cx,
    mode: c_int,
    voiceOnly: qboolean,
    clientNum: c_int,
    color: c_int,
    cmd: &CStr,
) {
    #[cfg(missionpack)]
    {
        let mut clientNum = clientNum;

        // if we are going into the intermission, don't start any voices
        if cx.cg.intermissionStarted != 0 {
            return;
        }

        if clientNum < 0 || clientNum >= MAX_CLIENTS as c_int {
            clientNum = 0;
        }
        let ci = clientNum as usize;

        cx.cgs.currentVoiceClient = clientNum;

        let voiceChatList = CG_VoiceChatListForClient(cx, clientNum);

        if let Some((snd, chat)) = CG_GetVoiceChat(&cx.voiceChatLists[voiceChatList], cmd) {
            //
            if mode == SAY_TEAM as c_int || cx.cv.cg_teamChatsOnly.integer == 0 {
                let mut vchat = bufferedVoiceChat_t {
                    clientNum: 0,
                    snd: 0,
                    voiceOnly: 0,
                    cmd: [0; MAX_SAY_TEXT as usize],
                    message: [0; MAX_SAY_TEXT as usize],
                };
                vchat.clientNum = clientNum;
                vchat.snd = snd;
                vchat.voiceOnly = voiceOnly as c_int;
                Q_strncpyz(&mut vchat.cmd, cmd);
                let fmt = if mode == SAY_TELL as c_int {
                    c"[%s]: %c%c%s"
                } else if mode == SAY_TEAM as c_int {
                    c"(%s): %c%c%s"
                } else {
                    c"%s: %c%c%s"
                };
                com_sprintf!(
                    &mut vchat.message,
                    fmt,
                    cstr(&cx.cgs.clientinfo[ci].name),
                    Q_COLOR_ESCAPE as c_int,
                    color,
                    &chat,
                );
                CG_AddBufferedVoiceChat(cx, &vchat);
            }
        }
    }
}

/// CG_VoiceChat
#[cfg_attr(not(missionpack), allow(unused_variables))]
pub fn CG_VoiceChat(cx: Cx, mode: c_int) {
    #[cfg(missionpack)]
    {
        let voiceOnly = argi(cx, 1);
        let clientNum = argi(cx, 2);
        let color = argi(cx, 3);
        let cmd = CG_Argv(cx, 4);

        if cx.cv.cg_noTaunt.integer != 0 {
            if cmd.as_c_str() == vc(VOICECHAT_KILLINSULT)
                || cmd.as_c_str() == vc(VOICECHAT_TAUNT)
                || cmd.as_c_str() == vc(VOICECHAT_DEATHINSULT)
                || cmd.as_c_str() == vc(VOICECHAT_KILLGAUNTLET)
                || cmd.as_c_str() == vc(VOICECHAT_PRAISE)
            {
                return;
            }
        }

        CG_VoiceChatLocal(cx, mode, voiceOnly as qboolean, clientNum, color, &cmd);
    }
    #[cfg(not(missionpack))]
    let _ = mode;
}

/// CG_RemoveChatEscapeChar
fn CG_RemoveChatEscapeChar(text: &mut [c_char]) {
    let mut l = 0usize;
    let mut i = 0usize;
    while text[i] != 0 {
        if text[i] != 0x19 {
            text[l] = text[i];
            l += 1;
        }
        i += 1;
    }
    text[l] = 0;
}

/// CG_ServerCommand: the string has been tokenized and can be retrieved
/// with Cmd_Argc() / Cmd_Argv()
fn CG_ServerCommand(mut cx: Cx) {
    let mut text = [0 as c_char; MAX_SAY_TEXT as usize];

    // CG_Argv's one buffer: every CG_Argv call below changes what cmd holds
    // (here, only the remapShader's, which is kept)
    let mut cmd = CG_Argv(cx, 0);

    if cmd.as_bytes().is_empty() {
        // server claimed the command
        return;
    }

    if cmd.as_c_str() == c"cp" {
        let a1 = CG_Argv(cx, 1);
        CG_CenterPrint(cx, &a1, CENTERPRINT_Y, BIGCHAR_WIDTH as c_int);
        return;
    }

    if cmd.as_c_str() == c"cs" {
        CG_ConfigStringModified(cx);
        return;
    }

    if cmd.as_c_str() == c"print" {
        cg_printf!(c"%s", &CG_Argv(cx, 1));
        #[cfg(missionpack)]
        {
            let cmd = CG_Argv(cx, 1); // yes, this is obviously a hack, but so is the way we hear about
                                      // votes passing or failing
            if Q_stricmpn(&cmd, c"vote failed", 11) == 0 || Q_stricmpn(&cmd, c"team vote failed", 16) == 0 {
                trap_S_StartLocalSound(cx.cgs.media.voteFailed, CHAN_ANNOUNCER as c_int);
            } else if Q_stricmpn(&cmd, c"vote passed", 11) == 0 || Q_stricmpn(&cmd, c"team vote passed", 16) == 0 {
                trap_S_StartLocalSound(cx.cgs.media.votePassed, CHAN_ANNOUNCER as c_int);
            }
        }
        return;
    }

    if cmd.as_c_str() == c"chat" {
        if cx.cv.cg_teamChatsOnly.integer == 0 {
            trap_S_StartLocalSound(cx.cgs.media.talkSound, CHAN_LOCAL_SOUND as c_int);
            Q_strncpyz(&mut text, &CG_Argv(cx, 1));
            CG_RemoveChatEscapeChar(&mut text);
            cg_printf!(c"%s\n", cstr(&text));
        }
        return;
    }

    if cmd.as_c_str() == c"tchat" {
        trap_S_StartLocalSound(cx.cgs.media.talkSound, CHAN_LOCAL_SOUND as c_int);
        Q_strncpyz(&mut text, &CG_Argv(cx, 1));
        CG_RemoveChatEscapeChar(&mut text);
        CG_AddToTeamChat(cx, cstr(&text));
        cg_printf!(c"%s\n", cstr(&text));
        return;
    }
    if cmd.as_c_str() == c"vchat" {
        CG_VoiceChat(cx, SAY_ALL as c_int);
        return;
    }

    if cmd.as_c_str() == c"vtchat" {
        CG_VoiceChat(cx, SAY_TEAM as c_int);
        return;
    }

    if cmd.as_c_str() == c"vtell" {
        CG_VoiceChat(cx, SAY_TELL as c_int);
        return;
    }

    if cmd.as_c_str() == c"scores" {
        CG_ParseScores(cx);
        return;
    }

    if cmd.as_c_str() == c"tinfo" {
        CG_ParseTeamInfo(cx);
        return;
    }

    if cmd.as_c_str() == c"map_restart" {
        CG_MapRestart(cx);
        return;
    }

    if Q_stricmp(&cmd, c"remapShader") == 0 {
        if trap_Argc() == 4 {
            // left to right (see the module comment)
            let a1 = CG_Argv(cx, 1);
            let a2 = CG_Argv(cx, 2);
            let a3 = CG_Argv(cx, 3);
            trap_R_RemapShader(&a1, &a2, &a3);
            cmd = a3;
        }
    }

    // loaddeferred can be both a servercmd and a consolecmd
    if cmd.as_c_str() == c"loaddefered" {
        // FIXME: spelled wrong, but not changing for demo
        CG_LoadDeferredPlayers(cx);
        return;
    }

    // clientLevelShot is sent before taking a special screenshot for
    // the menu system during development
    if cmd.as_c_str() == c"clientLevelShot" {
        cx.cg.levelShot = qtrue;
        return;
    }

    cg_printf!(c"Unknown client game command: %s\n", &cmd);
}

/// CG_ExecuteNewServerCommands: execute all of the server commands that
/// were received along with this this snapshot.
pub fn CG_ExecuteNewServerCommands(mut cx: Cx, latestSequence: c_int) {
    while cx.cgs.serverCommandSequence < latestSequence {
        cx.cgs.serverCommandSequence = cx.cgs.serverCommandSequence.wrapping_add(1);
        if trap_GetServerCommand(cx.cgs.serverCommandSequence) {
            CG_ServerCommand(cx);
        }
    }
}
