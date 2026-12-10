//! cg_servercmds.c: reliably sequenced text commands sent by the server.
//! These are processed at snapshot transition time, so there will
//! definitely be a valid snapshot this frame. Also the configstring
//! updates and the missionpack's voice chats.
//!
//! Found in the C (ub-patches/08 for the oracle, so it does the same):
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
//!   and the patched C evaluate left to right.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

#[cfg(missionpack)]
#[repr(C)]
#[derive(Clone, Copy)]
pub struct orderTask_t {
    pub order: *const c_char,
    pub taskNum: c_int,
}

#[cfg(missionpack)]
struct Orders([orderTask_t; 9]);
#[cfg(missionpack)]
unsafe impl Sync for Orders {}

#[cfg(missionpack)]
static validOrders: Orders = Orders([
    orderTask_t { order: VOICECHAT_GETFLAG.as_ptr() as *const c_char, taskNum: TEAMTASK_OFFENSE as c_int },
    orderTask_t { order: VOICECHAT_OFFENSE.as_ptr() as *const c_char, taskNum: TEAMTASK_OFFENSE as c_int },
    orderTask_t { order: VOICECHAT_DEFEND.as_ptr() as *const c_char, taskNum: TEAMTASK_DEFENSE as c_int },
    orderTask_t { order: VOICECHAT_DEFENDFLAG.as_ptr() as *const c_char, taskNum: TEAMTASK_DEFENSE as c_int },
    orderTask_t { order: VOICECHAT_PATROL.as_ptr() as *const c_char, taskNum: TEAMTASK_PATROL as c_int },
    orderTask_t { order: VOICECHAT_CAMP.as_ptr() as *const c_char, taskNum: TEAMTASK_CAMP as c_int },
    orderTask_t { order: VOICECHAT_FOLLOWME.as_ptr() as *const c_char, taskNum: TEAMTASK_FOLLOW as c_int },
    orderTask_t { order: VOICECHAT_RETURNFLAG.as_ptr() as *const c_char, taskNum: TEAMTASK_RETRIEVE as c_int },
    orderTask_t { order: VOICECHAT_FOLLOWFLAGCARRIER.as_ptr() as *const c_char, taskNum: TEAMTASK_ESCORT as c_int },
]);

#[cfg(missionpack)]
unsafe fn CG_ValidOrder(p: *const c_char) -> c_int {
    for o in validOrders.0.iter() {
        if Q_stricmp(p, o.order) == 0 {
            return o.taskNum;
        }
    }
    -1
}

unsafe fn argi(cx: Cx, n: c_int) -> c_int {
    atoi(CG_Argv(cx, n))
}

/// CG_ParseScores
unsafe fn CG_ParseScores(mut cx: Cx) {
    cx.cg.numScores = argi(cx, 1);
    if cx.cg.numScores > MAX_CLIENTS as c_int {
        cx.cg.numScores = MAX_CLIENTS as c_int;
    }

    cx.cg.teamScores[0] = argi(cx, 2);
    cx.cg.teamScores[1] = argi(cx, 3);

    cx.cg.scores = std::mem::zeroed();
    let mut i: c_int = 0;
    while i < cx.cg.numScores {
        let s = addr_of_mut!(cx.cg.scores[i as usize]);
        let b = i * 14;
        (*s).client = argi(cx, b + 4);
        (*s).score = argi(cx, b + 5);
        (*s).ping = argi(cx, b + 6);
        (*s).time = argi(cx, b + 7);
        (*s).scoreFlags = argi(cx, b + 8);
        let powerups = argi(cx, b + 9);
        (*s).accuracy = argi(cx, b + 10);
        (*s).impressiveCount = argi(cx, b + 11);
        (*s).excellentCount = argi(cx, b + 12);
        (*s).guantletCount = argi(cx, b + 13);
        (*s).defendCount = argi(cx, b + 14);
        (*s).assistCount = argi(cx, b + 15);
        (*s).perfect = argi(cx, b + 16) as qboolean;
        (*s).captures = argi(cx, b + 17);

        if (*s).client < 0 || (*s).client >= MAX_CLIENTS as c_int {
            (*s).client = 0;
        }
        cx.cgs.clientinfo[(*s).client as usize].score = (*s).score;
        cx.cgs.clientinfo[(*s).client as usize].powerups = powerups;

        (*s).team = cx.cgs.clientinfo[(*s).client as usize].team;
        i += 1;
    }
    #[cfg(missionpack)]
    CG_SetScoreSelection(cx, null_mut());
}

/// CG_ParseTeamInfo
unsafe fn CG_ParseTeamInfo(mut cx: Cx) {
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

        let ci = addr_of_mut!(cx.cgs.clientinfo[client as usize]);
        (*ci).location = argi(cx, i * 6 + 3);
        (*ci).health = argi(cx, i * 6 + 4);
        (*ci).armor = argi(cx, i * 6 + 5);
        (*ci).curWeapon = argi(cx, i * 6 + 6);
        (*ci).powerups = argi(cx, i * 6 + 7);
        i += 1;
    }
}

/// CG_ParseServerinfo: this is called explicitly when the gamestate is
/// first received, and whenever the server updates any serverinfo flagged
/// cvars
pub unsafe extern "C" fn CG_ParseServerinfo(mut cx: Cx) {
    let info = CG_ConfigString(cx, CS_SERVERINFO as c_int);
    cx.cgs.gametype = atoi(Info_ValueForKey(info, c!("g_gametype"))) as gametype_t;
    trap_Cvar_Set(c"g_gametype", cstr(va!(c!("%i"), cx.cgs.gametype as c_int)));
    cx.cgs.dmflags = atoi(Info_ValueForKey(info, c!("dmflags")));
    cx.cgs.teamflags = atoi(Info_ValueForKey(info, c!("teamflags")));
    cx.cgs.fraglimit = atoi(Info_ValueForKey(info, c!("fraglimit")));
    cx.cgs.capturelimit = atoi(Info_ValueForKey(info, c!("capturelimit")));
    cx.cgs.timelimit = atoi(Info_ValueForKey(info, c!("timelimit")));
    cx.cgs.maxclients = atoi(Info_ValueForKey(info, c!("sv_maxclients")));
    let mapname = Info_ValueForKey(info, c!("mapname"));
    com_sprintf!(cx.cgs.mapname.as_mut_ptr(), cx.cgs.mapname.len() as c_int, c!("maps/%s.bsp"), mapname);
    Q_strncpyz(cx.cgs.redTeam.as_mut_ptr(), Info_ValueForKey(info, c!("g_redTeam")), cx.cgs.redTeam.len() as c_int);
    trap_Cvar_Set(c"g_redTeam", cstr(cx.cgs.redTeam.as_ptr()));
    Q_strncpyz(cx.cgs.blueTeam.as_mut_ptr(), Info_ValueForKey(info, c!("g_blueTeam")), cx.cgs.blueTeam.len() as c_int);
    trap_Cvar_Set(c"g_blueTeam", cstr(cx.cgs.blueTeam.as_ptr()));
}

/// CG_ParseWarmup
unsafe fn CG_ParseWarmup(mut cx: Cx) {
    let info = CG_ConfigString(cx, CS_WARMUP as c_int);

    let warmup = atoi(info);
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
pub unsafe extern "C" fn CG_SetConfigValues(mut cx: Cx) {
    cx.cgs.scores1 = atoi(CG_ConfigString(cx, CS_SCORES1 as c_int));
    cx.cgs.scores2 = atoi(CG_ConfigString(cx, CS_SCORES2 as c_int));
    cx.cgs.levelStartTime = atoi(CG_ConfigString(cx, CS_LEVEL_START_TIME as c_int));
    if cx.cgs.gametype == GT_CTF {
        let s = CG_ConfigString(cx, CS_FLAGSTATUS as c_int);
        cx.cgs.redflag = *s as c_int - '0' as c_int;
        cx.cgs.blueflag = *s.add(1) as c_int - '0' as c_int;
    } else {
        #[cfg(missionpack)]
        if cx.cgs.gametype == GT_1FCTF {
            let s = CG_ConfigString(cx, CS_FLAGSTATUS as c_int);
            cx.cgs.flagStatus = *s as c_int - '0' as c_int;
        }
    }
    cx.cg.warmup = atoi(CG_ConfigString(cx, CS_WARMUP as c_int));
}

/// strncpy(dest, src, len); dest[len] = 0, with len cut to the buffer
/// (see the module comment)
unsafe fn copy_part(dest: *mut c_char, size: usize, src: *const c_char, len: isize) {
    let len = if len < size as isize { len } else { size as isize - 1 };
    strncpy(dest, src, len as usize);
    *dest.offset(len) = 0;
}

/// CG_ShaderStateChanged
pub unsafe extern "C" fn CG_ShaderStateChanged(cx: Cx) {
    let mut originalShader = [0 as c_char; MAX_QPATH as usize];
    let mut newShader = [0 as c_char; MAX_QPATH as usize];
    let mut timeOffset = [0 as c_char; 16];

    let mut o = CG_ConfigString(cx, CS_SHADERSTATE as c_int);
    while !o.is_null() && *o != 0 {
        let mut n = strstr(o, c!("="));
        if !n.is_null() && *n != 0 {
            copy_part(originalShader.as_mut_ptr(), originalShader.len(), o, n.offset_from(o));
            n = n.add(1);
            let mut t = strstr(n, c!(":"));
            if !t.is_null() && *t != 0 {
                copy_part(newShader.as_mut_ptr(), newShader.len(), n, t.offset_from(n));
            } else {
                break;
            }
            t = t.add(1);
            o = strstr(t, c!("@"));
            if !o.is_null() {
                copy_part(timeOffset.as_mut_ptr(), timeOffset.len(), t, o.offset_from(t));
                o = o.add(1);
                trap_R_RemapShader(cstr(originalShader.as_ptr()), cstr(newShader.as_ptr()), cstr(timeOffset.as_ptr()));
            }
        } else {
            break;
        }
    }
}

/// CG_ConfigStringModified
unsafe fn CG_ConfigStringModified(mut cx: Cx) {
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
        cx.cgs.scores1 = atoi(str_);
    } else if num == CS_SCORES2 as c_int {
        cx.cgs.scores2 = atoi(str_);
    } else if num == CS_LEVEL_START_TIME as c_int {
        cx.cgs.levelStartTime = atoi(str_);
    } else if num == CS_VOTE_TIME as c_int {
        cx.cgs.voteTime = atoi(str_);
        cx.cgs.voteModified = qtrue;
    } else if num == CS_VOTE_YES as c_int {
        cx.cgs.voteYes = atoi(str_);
        cx.cgs.voteModified = qtrue;
    } else if num == CS_VOTE_NO as c_int {
        cx.cgs.voteNo = atoi(str_);
        cx.cgs.voteModified = qtrue;
    } else if num == CS_VOTE_STRING as c_int {
        Q_strncpyz(cx.cgs.voteString.as_mut_ptr(), str_, cx.cgs.voteString.len() as c_int);
        #[cfg(missionpack)]
        trap_S_StartLocalSound(cx.cgs.media.voteNow, CHAN_ANNOUNCER as c_int);
    } else if num >= CS_TEAMVOTE_TIME as c_int && num <= CS_TEAMVOTE_TIME as c_int + 1 {
        let k = (num - CS_TEAMVOTE_TIME as c_int) as usize;
        cx.cgs.teamVoteTime[k] = atoi(str_);
        cx.cgs.teamVoteModified[k] = qtrue;
    } else if num >= CS_TEAMVOTE_YES as c_int && num <= CS_TEAMVOTE_YES as c_int + 1 {
        let k = (num - CS_TEAMVOTE_YES as c_int) as usize;
        cx.cgs.teamVoteYes[k] = atoi(str_);
        cx.cgs.teamVoteModified[k] = qtrue;
    } else if num >= CS_TEAMVOTE_NO as c_int && num <= CS_TEAMVOTE_NO as c_int + 1 {
        let k = (num - CS_TEAMVOTE_NO as c_int) as usize;
        cx.cgs.teamVoteNo[k] = atoi(str_);
        cx.cgs.teamVoteModified[k] = qtrue;
    } else if num >= CS_TEAMVOTE_STRING as c_int && num <= CS_TEAMVOTE_STRING as c_int + 1 {
        let k = (num - CS_TEAMVOTE_STRING as c_int) as usize;
        // the C gives the size of both strings (see the module comment)
        let each = std::mem::size_of_val(&cx.cgs.teamVoteString[0]);
        let all = std::mem::size_of_val(&cx.cgs.teamVoteString);
        Q_strncpyz((addr_of_mut!(cx.cgs.teamVoteString) as *mut c_char).add(k * each), str_, (all - k * each) as c_int);
        #[cfg(missionpack)]
        trap_S_StartLocalSound(cx.cgs.media.voteNow, CHAN_ANNOUNCER as c_int);
    } else if num == CS_INTERMISSION as c_int {
        cx.cg.intermissionStarted = atoi(str_) as qboolean;
    } else if num >= CS_MODELS as c_int && num < CS_MODELS as c_int + MAX_MODELS as c_int {
        cx.cgs.gameModels[(num - CS_MODELS as c_int) as usize] = trap_R_RegisterModel(cstr(str_));
    } else if num >= CS_SOUNDS as c_int && num < CS_SOUNDS as c_int + MAX_MODELS as c_int {
        if *str_ != b'*' as c_char {
            // player specific sounds don't register here
            cx.cgs.gameSounds[(num - CS_SOUNDS as c_int) as usize] = trap_S_RegisterSound(cstr(str_), false);
        }
    } else if num >= CS_PLAYERS as c_int && num < CS_PLAYERS as c_int + MAX_CLIENTS as c_int {
        CG_NewClientInfo(cx, num - CS_PLAYERS as c_int);
        CG_BuildSpectatorString(cx);
    } else if num == CS_FLAGSTATUS as c_int {
        if cx.cgs.gametype == GT_CTF {
            // format is rb where its red/blue, 0 is at base, 1 is taken, 2 is dropped
            cx.cgs.redflag = *str_ as c_int - '0' as c_int;
            cx.cgs.blueflag = *str_.add(1) as c_int - '0' as c_int;
        } else {
            #[cfg(missionpack)]
            if cx.cgs.gametype == GT_1FCTF {
                cx.cgs.flagStatus = *str_ as c_int - '0' as c_int;
            }
        }
    } else if num == CS_SHADERSTATE as c_int {
        CG_ShaderStateChanged(cx);
    }
}

/// CG_AddToTeamChat
unsafe fn CG_AddToTeamChat(mut cx: Cx, mut str_: *const c_char) {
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

    let msgs = addr_of_mut!(cx.cgs.teamChatMsgs) as *mut [c_char; (TEAMCHAT_WIDTH * 3 + 1) as usize];
    let line = |pos: c_int| -> *mut c_char { (*msgs.offset((pos % chatHeight) as isize)).as_mut_ptr() };

    let mut len: c_int = 0;

    let mut p = line(cx.cgs.teamChatPos);
    *p = 0;

    let mut lastcolor: c_char = b'7' as c_char;

    let mut ls: *mut c_char = null_mut();
    while *str_ != 0 {
        if len > TEAMCHAT_WIDTH as c_int - 1 {
            if !ls.is_null() {
                str_ = str_.offset(-p.offset_from(ls));
                str_ = str_.add(1);
                p = p.offset(-p.offset_from(ls));
            }
            *p = 0;

            let slot = (cx.cgs.teamChatPos % chatHeight) as usize;
            cx.cgs.teamChatMsgTimes[slot] = cx.cg.time;

            cx.cgs.teamChatPos = cx.cgs.teamChatPos.wrapping_add(1);
            p = line(cx.cgs.teamChatPos);
            *p = 0;
            *p = Q_COLOR_ESCAPE as c_char;
            p = p.add(1);
            *p = lastcolor;
            p = p.add(1);
            len = 0;
            ls = null_mut();
        }

        if Q_IsColorString(str_) {
            *p = *str_;
            p = p.add(1);
            str_ = str_.add(1);
            lastcolor = *str_;
            *p = *str_;
            p = p.add(1);
            str_ = str_.add(1);
            continue;
        }
        if *str_ == b' ' as c_char {
            ls = p;
        }
        *p = *str_;
        p = p.add(1);
        str_ = str_.add(1);
        len += 1;
    }
    *p = 0;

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
unsafe fn CG_MapRestart(mut cx: Cx) {
    if cx.cv.cg_showmiss.integer != 0 {
        cg_printf!(c!("CG_MapRestart\n"));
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
        CG_CenterPrint(cx, c!("FIGHT!"), 120, GIANTCHAR_WIDTH as c_int * 2);
    }
    #[cfg(missionpack)]
    {
        if cx.cv.cg_singlePlayerActive.integer != 0 {
            trap_Cvar_Set(c"ui_matchStartTime", cstr(va!(c!("%i"), cx.cg.time)));
            if cx.cv.cg_recordSPDemo.integer != 0 && *cx.cv.cg_recordSPDemoName.string.as_ptr() != 0 {
                trap_SendConsoleCommand(cstr(va!(
                    c!("set g_synchronousclients 1 ; record %s \n"),
                    cx.cv.cg_recordSPDemoName.string.as_ptr(),
                )));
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
/// CG_ParseVoiceChats
pub unsafe extern "C" fn CG_ParseVoiceChats(
    cx: Cx,
    filename: *const c_char,
    voiceChatList: *mut voiceChatList_t,
    maxVoiceChats: c_int,
) -> c_int {
    let mut f: fileHandle_t = 0;
    let mut buf = [0 as c_char; MAX_VOICEFILESIZE];

    let mut compress = qtrue;
    if cx.cv.cg_buildScript.integer != 0 {
        compress = qfalse;
    }

    let len = trap_FS_FOpenFile(cstr(filename), Some(&mut f), FS_READ);
    if f == 0 {
        trap_Print(cstr(va!(c!("^1voice chat file not found: %s\n"), filename)));
        return qfalse as c_int;
    }
    if len >= MAX_VOICEFILESIZE as c_int {
        trap_Print(cstr(va!(
            c!("^1voice chat file too large: %s is %i, max allowed is %i"),
            filename,
            len,
            MAX_VOICEFILESIZE as c_int,
        )));
        trap_FS_FCloseFile(f);
        return qfalse as c_int;
    }

    trap_FS_Read(&mut buf[..len as usize], f);
    buf[len as usize] = 0;
    trap_FS_FCloseFile(f);

    let mut ptr = buf.as_mut_ptr();
    let p = &mut ptr as *mut *mut c_char;

    com_sprintf!((*voiceChatList).name.as_mut_ptr(), (*voiceChatList).name.len() as c_int, c!("%s"), filename);
    let voiceChats = (*voiceChatList).voiceChats.as_mut_ptr();
    let mut i: c_int = 0;
    while i < maxVoiceChats {
        (*voiceChats.offset(i as isize)).id[0] = 0;
        i += 1;
    }
    let mut token = COM_ParseExt(p, qtrue);
    if token.is_null() || *token == 0 {
        return qtrue as c_int;
    }
    if Q_stricmp(token, c!("female")) == 0 {
        (*voiceChatList).gender = GENDER_FEMALE as c_int;
    } else if Q_stricmp(token, c!("male")) == 0 {
        (*voiceChatList).gender = GENDER_MALE as c_int;
    } else if Q_stricmp(token, c!("neuter")) == 0 {
        (*voiceChatList).gender = GENDER_NEUTER as c_int;
    } else {
        trap_Print(cstr(va!(c!("^1expected gender not found in voice chat file: %s\n"), filename)));
        return qfalse as c_int;
    }

    (*voiceChatList).numVoiceChats = 0;
    loop {
        token = COM_ParseExt(p, qtrue);
        if token.is_null() || *token == 0 {
            return qtrue as c_int;
        }
        let vc = voiceChats.offset((*voiceChatList).numVoiceChats as isize);
        com_sprintf!((*vc).id.as_mut_ptr(), (*vc).id.len() as c_int, c!("%s"), token);
        token = COM_ParseExt(p, qtrue);
        if Q_stricmp(token, c!("{")) != 0 {
            trap_Print(cstr(va!(c!("^1expected { found %s in voice chat file: %s\n"), token, filename)));
            return qfalse as c_int;
        }
        (*vc).numSounds = 0;
        loop {
            token = COM_ParseExt(p, qtrue);
            if token.is_null() || *token == 0 {
                return qtrue as c_int;
            }
            if Q_stricmp(token, c!("}")) == 0 {
                break;
            }
            let sound = trap_S_RegisterSound(cstr(token), compress != 0);
            (*vc).sounds[(*vc).numSounds as usize] = sound;
            token = COM_ParseExt(p, qtrue);
            if token.is_null() || *token == 0 {
                return qtrue as c_int;
            }
            com_sprintf!((*vc).chats[(*vc).numSounds as usize].as_mut_ptr(), MAX_CHATSIZE as c_int, c!("%s"), token);
            if sound != 0 {
                (*vc).numSounds += 1;
            }
            if (*vc).numSounds >= MAX_VOICESOUNDS as c_int {
                break;
            }
        }
        (*voiceChatList).numVoiceChats += 1;
        if (*voiceChatList).numVoiceChats >= maxVoiceChats {
            return qtrue as c_int;
        }
    }
}

#[cfg(missionpack)]
/// CG_LoadVoiceChats
pub unsafe extern "C" fn CG_LoadVoiceChats(mut cx: Cx) {
    let size = trap_MemoryRemaining();
    let lists = addr_of_mut!(cx.voiceChatLists) as *mut voiceChatList_t;
    let files = [
        c!("scripts/female1.voice"),
        c!("scripts/female2.voice"),
        c!("scripts/female3.voice"),
        c!("scripts/male1.voice"),
        c!("scripts/male2.voice"),
        c!("scripts/male3.voice"),
        c!("scripts/male4.voice"),
        c!("scripts/male5.voice"),
    ];
    for (k, f) in files.iter().enumerate() {
        CG_ParseVoiceChats(cx, *f, lists.add(k), MAX_VOICECHATS as c_int);
    }
    cg_printf!(c!("voice chat memory size = %d\n"), size.wrapping_sub(trap_MemoryRemaining()));
}

#[cfg(missionpack)]
/// CG_HeadModelVoiceChats
pub unsafe extern "C" fn CG_HeadModelVoiceChats(cx: Cx, filename: *mut c_char) -> c_int {
    let mut f: fileHandle_t = 0;
    let mut buf = [0 as c_char; MAX_VOICEFILESIZE];

    let len = trap_FS_FOpenFile(cstr(filename), Some(&mut f), FS_READ);
    if f == 0 {
        //trap_Print( va( "voice chat file not found: %s\n", filename ) );
        return -1;
    }
    if len >= MAX_VOICEFILESIZE as c_int {
        trap_Print(cstr(va!(
            c!("^1voice chat file too large: %s is %i, max allowed is %i"),
            filename,
            len,
            MAX_VOICEFILESIZE as c_int,
        )));
        trap_FS_FCloseFile(f);
        return -1;
    }

    trap_FS_Read(&mut buf[..len as usize], f);
    buf[len as usize] = 0;
    trap_FS_FCloseFile(f);

    let mut ptr = buf.as_mut_ptr();

    let token = COM_ParseExt(&mut ptr, qtrue);
    if token.is_null() || *token == 0 {
        return -1;
    }

    for i in 0..MAX_VOICEFILES {
        if Q_stricmp(token, cx.voiceChatLists[i].name.as_ptr()) == 0 {
            return i as c_int;
        }
    }

    //FIXME: maybe try to load the .voice file which name is stored in token?

    -1
}

#[cfg(missionpack)]
/// CG_GetVoiceChat
pub unsafe extern "C" fn CG_GetVoiceChat(
    voiceChatList: *mut voiceChatList_t,
    id: *const c_char,
    snd: *mut sfxHandle_t,
    chat: *mut *mut c_char,
) -> c_int {
    let mut i: c_int = 0;
    while i < (*voiceChatList).numVoiceChats {
        let vc = addr_of_mut!((*voiceChatList).voiceChats[i as usize]);
        if Q_stricmp(id, (*vc).id.as_ptr()) == 0 {
            let mut rnd = c_ftoi(random() * (*vc).numSounds as f32);
            // past the arrays in the C (see the module comment)
            if rnd >= MAX_VOICESOUNDS as c_int {
                rnd = MAX_VOICESOUNDS as c_int - 1;
            }
            *snd = (*vc).sounds[rnd as usize];
            *chat = (*vc).chats[rnd as usize].as_mut_ptr();
            return qtrue as c_int;
        }
        i += 1;
    }
    qfalse as c_int
}

#[cfg(missionpack)]
/// CG_VoiceChatListForClient
pub unsafe extern "C" fn CG_VoiceChatListForClient(mut cx: Cx, mut clientNum: c_int) -> *mut voiceChatList_t {
    let mut filename = [0 as c_char; MAX_QPATH as usize];
    let mut headModelName = [0 as c_char; MAX_QPATH as usize];
    let lists = addr_of_mut!(cx.voiceChatLists) as *mut voiceChatList_t;
    let heads = addr_of_mut!(cx.headModelVoiceChat) as *mut headModelVoiceChat_t;

    if clientNum < 0 || clientNum >= MAX_CLIENTS as c_int {
        clientNum = 0;
    }
    let ci = addr_of_mut!(cx.cgs.clientinfo[clientNum as usize]);

    for k in 0..2 {
        let hm = (*ci).headModelName.as_ptr();
        let starred = *hm == b'*' as c_char;
        let name = if starred { hm.add(1) } else { hm };
        if k == 0 {
            com_sprintf!(
                headModelName.as_mut_ptr(),
                headModelName.len() as c_int,
                c!("%s/%s"),
                name,
                (*ci).headSkinName.as_ptr(),
            );
        } else {
            com_sprintf!(headModelName.as_mut_ptr(), headModelName.len() as c_int, c!("%s"), name);
        }
        // find the voice file for the head model the client uses
        let mut i = 0;
        while i < MAX_HEADMODELS {
            if Q_stricmp((*heads.add(i)).headmodel.as_ptr(), headModelName.as_ptr()) == 0 {
                break;
            }
            i += 1;
        }
        if i < MAX_HEADMODELS {
            return lists.offset((*heads.add(i)).voiceChatNum as isize);
        }
        // find a <headmodelname>.vc file
        for i in 0..MAX_HEADMODELS {
            let h = heads.add(i);
            if strlen((*h).headmodel.as_ptr()) == 0 {
                com_sprintf!(
                    filename.as_mut_ptr(),
                    filename.len() as c_int,
                    c!("scripts/%s.vc"),
                    headModelName.as_ptr(),
                );
                let voiceChatNum = CG_HeadModelVoiceChats(cx, filename.as_mut_ptr());
                if voiceChatNum == -1 {
                    break;
                }
                com_sprintf!(
                    (*h).headmodel.as_mut_ptr(),
                    (*h).headmodel.len() as c_int,
                    c!("%s"),
                    headModelName.as_ptr(),
                );
                (*h).voiceChatNum = voiceChatNum;
                return lists.offset((*h).voiceChatNum as isize);
            }
        }
    }
    let mut gender = (*ci).gender as c_int;
    for _k in 0..2 {
        // just pick the first with the right gender
        for i in 0..MAX_VOICEFILES {
            let l = lists.add(i);
            if strlen((*l).name.as_ptr()) != 0 {
                if (*l).gender == gender {
                    // store this head model with voice chat for future reference
                    for j in 0..MAX_HEADMODELS {
                        let h = heads.add(j);
                        if strlen((*h).headmodel.as_ptr()) == 0 {
                            com_sprintf!(
                                (*h).headmodel.as_mut_ptr(),
                                (*h).headmodel.len() as c_int,
                                c!("%s"),
                                headModelName.as_ptr(),
                            );
                            (*h).voiceChatNum = i as c_int;
                            break;
                        }
                    }
                    return l;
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
        let h = heads.add(j);
        if strlen((*h).headmodel.as_ptr()) == 0 {
            com_sprintf!(
                (*h).headmodel.as_mut_ptr(),
                (*h).headmodel.len() as c_int,
                c!("%s"),
                headModelName.as_ptr(),
            );
            (*h).voiceChatNum = 0;
            break;
        }
    }
    // just return the first voice chat list
    lists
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
/// CG_PlayVoiceChat
pub unsafe extern "C" fn CG_PlayVoiceChat(mut cx: Cx, vchat: *mut bufferedVoiceChat_t) {
    #[cfg(missionpack)]
    {
        // if we are going into the intermission, don't start any voices
        if cx.cg.intermissionStarted != 0 {
            return;
        }

        if cx.cv.cg_noVoiceChats.integer == 0 {
            trap_S_StartLocalSound((*vchat).snd, CHAN_VOICE as c_int);
            if (*vchat).clientNum != (*cx.cg.snap).ps.clientNum {
                let orderTask = CG_ValidOrder((*vchat).cmd.as_ptr());
                if orderTask > 0 {
                    cx.cgs.acceptOrderTime = cx.cg.time.wrapping_add(5000);
                    Q_strncpyz(
                        cx.cgs.acceptVoice.as_mut_ptr(),
                        (*vchat).cmd.as_ptr(),
                        cx.cgs.acceptVoice.len() as c_int,
                    );
                    cx.cgs.acceptTask = orderTask;
                    cx.cgs.acceptLeader = (*vchat).clientNum;
                }
                // see if this was an order
                CG_ShowResponseHead(cx);
            }
        }
        if (*vchat).voiceOnly == 0 && cx.cv.cg_noVoiceText.integer == 0 {
            CG_AddToTeamChat(cx, (*vchat).message.as_ptr());
            cg_printf!(c!("%s\n"), (*vchat).message.as_ptr());
        }
        let slot = cx.cg.voiceChatBufferOut as usize;
        cx.voiceChatBuffer[slot].snd = 0;
    }
}

/// CG_PlayBufferedVoiceChats
#[cfg_attr(not(missionpack), allow(unused_mut, unused_variables))]
pub unsafe extern "C" fn CG_PlayBufferedVoiceChats(mut cx: Cx) {
    #[cfg(missionpack)]
    {
        if cx.cg.voiceChatTime < cx.cg.time {
            if cx.cg.voiceChatBufferOut != cx.cg.voiceChatBufferIn
                && cx.voiceChatBuffer[cx.cg.voiceChatBufferOut as usize].snd != 0
            {
                //
                let slot = cx.cg.voiceChatBufferOut as usize;
                CG_PlayVoiceChat(cx, addr_of_mut!(cx.voiceChatBuffer[slot]));
                //
                cx.cg.voiceChatBufferOut = (cx.cg.voiceChatBufferOut + 1) % MAX_VOICECHATBUFFER;
                cx.cg.voiceChatTime = cx.cg.time.wrapping_add(1000);
            }
        }
    }
}

#[cfg(missionpack)]
/// CG_AddBufferedVoiceChat
pub unsafe extern "C" fn CG_AddBufferedVoiceChat(mut cx: Cx, vchat: *mut bufferedVoiceChat_t) {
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
            CG_PlayVoiceChat(cx, addr_of_mut!(cx.voiceChatBuffer[slot]));
            // past the ring in the C (see the module comment)
            cx.cg.voiceChatBufferOut = (cx.cg.voiceChatBufferOut + 1) % MAX_VOICECHATBUFFER;
        }
    }
}

#[cfg(missionpack)]
/// CG_VoiceChatLocal
pub unsafe extern "C" fn CG_VoiceChatLocal(
    mut cx: Cx,
    mode: c_int,
    voiceOnly: qboolean,
    clientNum: c_int,
    color: c_int,
    cmd: *const c_char,
) {
    #[cfg(missionpack)]
    {
        let mut clientNum = clientNum;
        let mut chat: *mut c_char = null_mut();
        let mut snd: sfxHandle_t = 0;
        let mut vchat: bufferedVoiceChat_t = std::mem::zeroed();

        // if we are going into the intermission, don't start any voices
        if cx.cg.intermissionStarted != 0 {
            return;
        }

        if clientNum < 0 || clientNum >= MAX_CLIENTS as c_int {
            clientNum = 0;
        }
        let ci = addr_of_mut!(cx.cgs.clientinfo[clientNum as usize]);

        cx.cgs.currentVoiceClient = clientNum;

        let voiceChatList = CG_VoiceChatListForClient(cx, clientNum);

        if CG_GetVoiceChat(voiceChatList, cmd, &mut snd, &mut chat) != 0 {
            //
            if mode == SAY_TEAM as c_int || cx.cv.cg_teamChatsOnly.integer == 0 {
                vchat.clientNum = clientNum;
                vchat.snd = snd;
                vchat.voiceOnly = voiceOnly as c_int;
                Q_strncpyz(vchat.cmd.as_mut_ptr(), cmd, vchat.cmd.len() as c_int);
                let fmt = if mode == SAY_TELL as c_int {
                    c!("[%s]: %c%c%s")
                } else if mode == SAY_TEAM as c_int {
                    c!("(%s): %c%c%s")
                } else {
                    c!("%s: %c%c%s")
                };
                com_sprintf!(
                    vchat.message.as_mut_ptr(),
                    vchat.message.len() as c_int,
                    fmt,
                    (*ci).name.as_ptr(),
                    Q_COLOR_ESCAPE as c_int,
                    color,
                    chat,
                );
                CG_AddBufferedVoiceChat(cx, &mut vchat);
            }
        }
    }
}

/// CG_VoiceChat
#[cfg_attr(not(missionpack), allow(unused_variables))]
pub unsafe extern "C" fn CG_VoiceChat(cx: Cx, mode: c_int) {
    #[cfg(missionpack)]
    {
        let voiceOnly = argi(cx, 1);
        let clientNum = argi(cx, 2);
        let color = argi(cx, 3);
        let cmd = CG_Argv(cx, 4);

        if cx.cv.cg_noTaunt.integer != 0 {
            if strcmp(cmd, VOICECHAT_KILLINSULT.as_ptr() as *const c_char) == 0
                || strcmp(cmd, VOICECHAT_TAUNT.as_ptr() as *const c_char) == 0
                || strcmp(cmd, VOICECHAT_DEATHINSULT.as_ptr() as *const c_char) == 0
                || strcmp(cmd, VOICECHAT_KILLGAUNTLET.as_ptr() as *const c_char) == 0
                || strcmp(cmd, VOICECHAT_PRAISE.as_ptr() as *const c_char) == 0
            {
                return;
            }
        }

        CG_VoiceChatLocal(cx, mode, voiceOnly as qboolean, clientNum, color, cmd);
    }
    #[cfg(not(missionpack))]
    let _ = mode;
}

/// CG_RemoveChatEscapeChar
unsafe fn CG_RemoveChatEscapeChar(text: *mut c_char) {
    let mut l = 0isize;
    let mut i = 0isize;
    while *text.offset(i) != 0 {
        if *text.offset(i) != 0x19 {
            *text.offset(l) = *text.offset(i);
            l += 1;
        }
        i += 1;
    }
    *text.offset(l) = 0;
}

/// CG_ServerCommand: the string has been tokenized and can be retrieved
/// with Cmd_Argc() / Cmd_Argv()
unsafe fn CG_ServerCommand(mut cx: Cx) {
    let mut text = [0 as c_char; MAX_SAY_TEXT as usize];
    let is = |cmd: *const c_char, s: *const c_char| strcmp(cmd, s) == 0;

    // CG_Argv's one buffer: every CG_Argv call below changes what cmd holds
    let cmd = CG_Argv(cx, 0);

    if *cmd == 0 {
        // server claimed the command
        return;
    }

    if is(cmd, c!("cp")) {
        CG_CenterPrint(cx, CG_Argv(cx, 1), CENTERPRINT_Y, BIGCHAR_WIDTH as c_int);
        return;
    }

    if is(cmd, c!("cs")) {
        CG_ConfigStringModified(cx);
        return;
    }

    if is(cmd, c!("print")) {
        cg_printf!(c!("%s"), CG_Argv(cx, 1));
        #[cfg(missionpack)]
        {
            let cmd = CG_Argv(cx, 1); // yes, this is obviously a hack, but so is the way we hear about
                                  // votes passing or failing
            if Q_stricmpn(cmd, c!("vote failed"), 11) == 0 || Q_stricmpn(cmd, c!("team vote failed"), 16) == 0 {
                trap_S_StartLocalSound(cx.cgs.media.voteFailed, CHAN_ANNOUNCER as c_int);
            } else if Q_stricmpn(cmd, c!("vote passed"), 11) == 0
                || Q_stricmpn(cmd, c!("team vote passed"), 16) == 0
            {
                trap_S_StartLocalSound(cx.cgs.media.votePassed, CHAN_ANNOUNCER as c_int);
            }
        }
        return;
    }

    if is(cmd, c!("chat")) {
        if cx.cv.cg_teamChatsOnly.integer == 0 {
            trap_S_StartLocalSound(cx.cgs.media.talkSound, CHAN_LOCAL_SOUND as c_int);
            Q_strncpyz(text.as_mut_ptr(), CG_Argv(cx, 1), MAX_SAY_TEXT as c_int);
            CG_RemoveChatEscapeChar(text.as_mut_ptr());
            cg_printf!(c!("%s\n"), text.as_ptr());
        }
        return;
    }

    if is(cmd, c!("tchat")) {
        trap_S_StartLocalSound(cx.cgs.media.talkSound, CHAN_LOCAL_SOUND as c_int);
        Q_strncpyz(text.as_mut_ptr(), CG_Argv(cx, 1), MAX_SAY_TEXT as c_int);
        CG_RemoveChatEscapeChar(text.as_mut_ptr());
        CG_AddToTeamChat(cx, text.as_ptr());
        cg_printf!(c!("%s\n"), text.as_ptr());
        return;
    }
    if is(cmd, c!("vchat")) {
        CG_VoiceChat(cx, SAY_ALL as c_int);
        return;
    }

    if is(cmd, c!("vtchat")) {
        CG_VoiceChat(cx, SAY_TEAM as c_int);
        return;
    }

    if is(cmd, c!("vtell")) {
        CG_VoiceChat(cx, SAY_TELL as c_int);
        return;
    }

    if is(cmd, c!("scores")) {
        CG_ParseScores(cx);
        return;
    }

    if is(cmd, c!("tinfo")) {
        CG_ParseTeamInfo(cx);
        return;
    }

    if is(cmd, c!("map_restart")) {
        CG_MapRestart(cx);
        return;
    }

    if Q_stricmp(cmd, c!("remapShader")) == 0 {
        if trap_Argc() == 4 {
            // left to right (see the module comment)
            let a1 = CG_Argv(cx, 1);
            let a2 = CG_Argv(cx, 2);
            let a3 = CG_Argv(cx, 3);
            trap_R_RemapShader(cstr(a1), cstr(a2), cstr(a3));
        }
    }

    // loaddeferred can be both a servercmd and a consolecmd
    if is(cmd, c!("loaddefered")) {
        // FIXME: spelled wrong, but not changing for demo
        CG_LoadDeferredPlayers(cx);
        return;
    }

    // clientLevelShot is sent before taking a special screenshot for
    // the menu system during development
    if is(cmd, c!("clientLevelShot")) {
        cx.cg.levelShot = qtrue;
        return;
    }

    cg_printf!(c!("Unknown client game command: %s\n"), cmd);
}

/// CG_ExecuteNewServerCommands: execute all of the server commands that
/// were received along with this this snapshot.
pub unsafe extern "C" fn CG_ExecuteNewServerCommands(mut cx: Cx, latestSequence: c_int) {
    while cx.cgs.serverCommandSequence < latestSequence {
        cx.cgs.serverCommandSequence = cx.cgs.serverCommandSequence.wrapping_add(1);
        if trap_GetServerCommand(cx.cgs.serverCommandSequence) {
            CG_ServerCommand(cx);
        }
    }
}
