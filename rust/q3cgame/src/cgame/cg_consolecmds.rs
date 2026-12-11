//! cg_consolecmds.c: text commands typed in at the local console, or
//! executed by a key binding: the scoreboard, view size, view position,
//! tells, and in missionpack the HUD, team orders and taunts; and the
//! commands the module registers with the client for tab completion.
//!
//! Found in the C:
//! - CG_NextOrder_f indexes sortedTeamPlayers[TEAM_MAXOVERLAY] with the
//!   cvar cg_currentSelectedPlayer unchecked. Out of range it is taken as
//!   no player here.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use std::ffi::{CStr, CString};

/// A NUL-terminated constant of menudef.h (a byte string) as a C string
#[cfg(missionpack)]
fn vc(b: &[u8]) -> &CStr {
    CStr::from_bytes_with_nul(b).unwrap()
}

pub fn CG_TargetCommand_f(cx: Cx) {
    let mut test = [0 as c_char; 4];

    let targetNum = CG_CrosshairPlayer(cx);
    if targetNum == 0 {
        return;
    }

    trap_Argv(1, &mut test[..4]);
    trap_SendConsoleCommand(&va!(c"gc %i %i", targetNum, atoi(cstr(&test))));
}

/// CG_SizeUp_f: keybinding command
fn CG_SizeUp_f(cx: Cx) {
    trap_Cvar_Set(c"cg_viewsize", &va!(c"%i", cx.cv.cg_viewsize.integer.wrapping_add(10)));
}

/// CG_SizeDown_f: keybinding command
fn CG_SizeDown_f(cx: Cx) {
    trap_Cvar_Set(c"cg_viewsize", &va!(c"%i", cx.cv.cg_viewsize.integer.wrapping_sub(10)));
}

/// CG_Viewpos_f: debugging command to print the current position
fn CG_Viewpos_f(cx: Cx) {
    cg_printf!(
        c"(%i %i %i) : %i\n",
        c_ftoi(cx.cg.refdef.vieworg[0]),
        c_ftoi(cx.cg.refdef.vieworg[1]),
        c_ftoi(cx.cg.refdef.vieworg[2]),
        c_ftoi(cx.cg.refdefViewAngles[YAW]),
    );
}

fn CG_ScoresDown_f(mut cx: Cx) {
    #[cfg(missionpack)]
    CG_BuildSpectatorString(cx);
    if cx.cg.scoresRequestTime.wrapping_add(2000) < cx.cg.time {
        // the scores are more than two seconds out of data,
        // so request new ones
        cx.cg.scoresRequestTime = cx.cg.time;
        trap_SendClientCommand(c"score");

        // leave the current scores up if they were already
        // displayed, but if this is the first hit, clear them out
        if cx.cg.showScores == 0 {
            cx.cg.showScores = qtrue;
            cx.cg.numScores = 0;
        }
    } else {
        // show the cached contents even if they just pressed if it
        // is within two seconds
        cx.cg.showScores = qtrue;
    }
}

fn CG_ScoresUp_f(mut cx: Cx) {
    if cx.cg.showScores != 0 {
        cx.cg.showScores = qfalse;
        cx.cg.scoreFadeTime = cx.cg.time;
    }
}

#[cfg(missionpack)]
#[allow(unsafe_code)]
fn CG_LoadHud_f(mut cx: Cx) {
    let mut buff = [0 as c_char; 1024];

    // SAFETY: ui_shared's menus (missionpack) are used from the module's one thread
    unsafe {
        String_Init();
        Menu_Reset();
    }

    trap_Cvar_VariableStringBuffer(c"cg_hudFiles", &mut buff);
    let mut hudSet: &CStr = cstr(&buff);
    if hudSet.is_empty() {
        hudSet = c"ui/hud.txt";
    }

    // SAFETY: as above
    unsafe { CG_LoadMenus(cx, hudSet) };
    cx.menuScoreboard = Idx::NONE;
}

#[cfg(missionpack)]
#[allow(unsafe_code)]
fn scroll_scores(cx: Cx, down: qboolean) {
    if cx.menuScoreboard.is_some() && cx.cg.scoreBoardShowing != 0 {
        // SAFETY: the menu is the one in ui_shared's table that cx.menuScoreboard names
        unsafe {
            let menu = menu_at(cx.menuScoreboard);
            Menu_ScrollFeeder(menu, FEEDER_SCOREBOARD, down);
            Menu_ScrollFeeder(menu, FEEDER_REDTEAM_LIST, down);
            Menu_ScrollFeeder(menu, FEEDER_BLUETEAM_LIST, down);
        }
    }
}

#[cfg(missionpack)]
fn CG_scrollScoresDown_f(cx: Cx) {
    scroll_scores(cx, qtrue);
}

#[cfg(missionpack)]
fn CG_scrollScoresUp_f(cx: Cx) {
    scroll_scores(cx, qfalse);
}

/// spWin and spLose: the single player camera orbit, a sound, a message
#[cfg(missionpack)]
fn sp_end(cx: Cx, sound: sfxHandle_t, text: &CStr) {
    trap_Cvar_Set(c"cg_cameraOrbit", c"2");
    trap_Cvar_Set(c"cg_cameraOrbitDelay", c"35");
    trap_Cvar_Set(c"cg_thirdPerson", c"1");
    trap_Cvar_Set(c"cg_thirdPersonAngle", c"0");
    trap_Cvar_Set(c"cg_thirdPersonRange", c"100");
    CG_AddBufferedSound(cx, sound);
    //trap_S_StartLocalSound(cgs.media.winnerSound, CHAN_ANNOUNCER);
    CG_CenterPrint(cx, text, CENTERPRINT_Y, 0);
}

#[cfg(missionpack)]
fn CG_spWin_f(cx: Cx) {
    sp_end(cx, cx.cgs.media.winnerSound, c"YOU WIN!");
}

#[cfg(missionpack)]
fn CG_spLose_f(cx: Cx) {
    sp_end(cx, cx.cgs.media.loserSound, c"YOU LOSE...");
}

/// tell_target and the others: "<verb> <client> <args>" to the server
fn tell(clientNum: c_int, verb: &CStr) {
    let mut command = [0 as c_char; 128];
    let mut message = [0 as c_char; 128];

    if clientNum == -1 {
        return;
    }

    trap_Args(&mut message[..128]);
    com_sprintf!(&mut command, c"%s %i %s", verb, clientNum, cstr(&message));
    trap_SendClientCommand(cstr(&command));
}

fn CG_TellTarget_f(cx: Cx) {
    tell(CG_CrosshairPlayer(cx), c"tell");
}

fn CG_TellAttacker_f(cx: Cx) {
    tell(CG_LastAttacker(cx), c"tell");
}

fn CG_VoiceTellTarget_f(cx: Cx) {
    tell(CG_CrosshairPlayer(cx), c"vtell");
}

fn CG_VoiceTellAttacker_f(cx: Cx) {
    tell(CG_LastAttacker(cx), c"vtell");
}

#[cfg(missionpack)]
#[allow(unsafe_code)]
fn CG_NextTeamMember_f(cx: Cx) {
    // SAFETY: cg_newdraw's (missionpack) function takes the state it is given
    unsafe { CG_SelectNextPlayer(cx) };
}

#[cfg(missionpack)]
#[allow(unsafe_code)]
fn CG_PrevTeamMember_f(cx: Cx) {
    // SAFETY: as above
    unsafe { CG_SelectPrevPlayer(cx) };
}

/// sortedTeamPlayers[i], or -1 (no player) out of range (see the module
/// doc)
#[cfg(missionpack)]
fn sorted_team_player(cx: Cx, i: c_int) -> c_int {
    if (i as c_uint) < TEAM_MAXOVERLAY as c_uint {
        cx.sortedTeamPlayers[i as usize]
    } else {
        -1
    }
}

// ASS U ME's enumeration order as far as task specific orders, OFFENSE is zero, CAMP is last
//
#[cfg(missionpack)]
#[allow(unsafe_code)]
fn CG_NextOrder_f(mut cx: Cx) {
    let ci = cx.cg.snap().ps.clientNum as usize;
    if cx.cgs.clientinfo[ci].teamLeader == 0
        && sorted_team_player(cx, cx.cv.cg_currentSelectedPlayer.integer) != cx.cg.snap().ps.clientNum
    {
        return;
    }
    if cx.cgs.currentOrder < TEAMTASK_CAMP as c_int {
        cx.cgs.currentOrder += 1;

        if cx.cgs.currentOrder == TEAMTASK_RETRIEVE as c_int {
            // SAFETY: cg_newdraw's function takes the state it is given
            if unsafe { CG_OtherTeamHasFlag(cx) } == 0 {
                cx.cgs.currentOrder += 1;
            }
        }

        if cx.cgs.currentOrder == TEAMTASK_ESCORT as c_int {
            // SAFETY: as above
            if unsafe { CG_YourTeamHasFlag(cx) } == 0 {
                cx.cgs.currentOrder += 1;
            }
        }
    } else {
        cx.cgs.currentOrder = TEAMTASK_OFFENSE as c_int;
    }
    cx.cgs.orderPending = qtrue;
    cx.cgs.orderTime = cx.cg.time.wrapping_add(3000);
}

#[cfg(missionpack)]
fn CG_ConfirmOrder_f(mut cx: Cx) {
    trap_SendConsoleCommand(&va!(c"cmd vtell %d %s\n", cx.cgs.acceptLeader, vc(VOICECHAT_YES)));
    trap_SendConsoleCommand(c"+button5; wait; -button5");
    if cx.cg.time < cx.cgs.acceptOrderTime {
        trap_SendClientCommand(&va!(c"teamtask %d\n", cx.cgs.acceptTask));
        cx.cgs.acceptOrderTime = 0;
    }
}

#[cfg(missionpack)]
fn CG_DenyOrder_f(mut cx: Cx) {
    trap_SendConsoleCommand(&va!(c"cmd vtell %d %s\n", cx.cgs.acceptLeader, vc(VOICECHAT_NO)));
    trap_SendConsoleCommand(c"+button6; wait; -button6");
    if cx.cg.time < cx.cgs.acceptOrderTime {
        cx.cgs.acceptOrderTime = 0;
    }
}

/// "cmd vsay_team <chat>", then "teamtask <task>" unless task is negative
#[cfg(missionpack)]
fn task(chat: &[u8], task: c_int) {
    trap_SendConsoleCommand(&va!(c"cmd vsay_team %s\n", vc(chat)));
    if task >= 0 {
        trap_SendClientCommand(&va!(c"teamtask %d\n", task));
    }
}

#[cfg(missionpack)]
fn CG_TaskOffense_f(cx: Cx) {
    if cx.cgs.gametype == GT_CTF || cx.cgs.gametype == GT_1FCTF {
        task(VOICECHAT_ONGETFLAG, TEAMTASK_OFFENSE as c_int);
    } else {
        task(VOICECHAT_ONOFFENSE, TEAMTASK_OFFENSE as c_int);
    }
}

#[cfg(missionpack)]
fn CG_TaskDefense_f(_cx: Cx) {
    task(VOICECHAT_ONDEFENSE, TEAMTASK_DEFENSE as c_int);
}

#[cfg(missionpack)]
fn CG_TaskPatrol_f(_cx: Cx) {
    task(VOICECHAT_ONPATROL, TEAMTASK_PATROL as c_int);
}

#[cfg(missionpack)]
fn CG_TaskCamp_f(_cx: Cx) {
    task(VOICECHAT_ONCAMPING, TEAMTASK_CAMP as c_int);
}

#[cfg(missionpack)]
fn CG_TaskFollow_f(_cx: Cx) {
    task(VOICECHAT_ONFOLLOW, TEAMTASK_FOLLOW as c_int);
}

#[cfg(missionpack)]
fn CG_TaskRetrieve_f(_cx: Cx) {
    task(VOICECHAT_ONRETURNFLAG, TEAMTASK_RETRIEVE as c_int);
}

#[cfg(missionpack)]
fn CG_TaskEscort_f(_cx: Cx) {
    task(VOICECHAT_ONFOLLOWCARRIER, TEAMTASK_ESCORT as c_int);
}

#[cfg(missionpack)]
fn CG_TaskOwnFlag_f(_cx: Cx) {
    task(VOICECHAT_IHAVEFLAG, -1);
}

#[cfg(missionpack)]
fn CG_TauntKillInsult_f(_cx: Cx) {
    trap_SendConsoleCommand(c"cmd vsay kill_insult\n");
}

#[cfg(missionpack)]
fn CG_TauntPraise_f(_cx: Cx) {
    trap_SendConsoleCommand(c"cmd vsay praise\n");
}

#[cfg(missionpack)]
fn CG_TauntTaunt_f(_cx: Cx) {
    trap_SendConsoleCommand(c"cmd vtaunt\n");
}

#[cfg(missionpack)]
fn CG_TauntDeathInsult_f(_cx: Cx) {
    trap_SendConsoleCommand(c"cmd vsay death_insult\n");
}

#[cfg(missionpack)]
fn CG_TauntGauntlet_f(_cx: Cx) {
    trap_SendConsoleCommand(c"cmd vsay kill_guantlet\n");
}

#[cfg(missionpack)]
fn CG_TaskSuicide_f(cx: Cx) {
    let mut command = [0 as c_char; 128];

    let clientNum = CG_CrosshairPlayer(cx);
    if clientNum == -1 {
        return;
    }

    com_sprintf!(&mut command, c"tell %i suicide", clientNum);
    trap_SendClientCommand(cstr(&command));
}

fn CG_StartOrbit_f(cx: Cx) {
    let mut var = [0 as c_char; MAX_TOKEN_CHARS as usize];

    trap_Cvar_VariableStringBuffer(c"developer", &mut var);
    if atoi(cstr(&var)) == 0 {
        return;
    }
    if cx.cv.cg_cameraOrbit.value != 0.0 {
        trap_Cvar_Set(c"cg_cameraOrbit", c"0");
        trap_Cvar_Set(c"cg_thirdPerson", c"0");
    } else {
        trap_Cvar_Set(c"cg_cameraOrbit", c"5");
        trap_Cvar_Set(c"cg_thirdPerson", c"1");
        trap_Cvar_Set(c"cg_thirdPersonAngle", c"0");
        trap_Cvar_Set(c"cg_thirdPersonRange", c"100");
    }
}

#[derive(Clone, Copy)]
struct consoleCommand_t {
    cmd: &'static CStr,
    function: fn(Cx),
}

const fn cmd(cmd: &'static CStr, function: fn(Cx)) -> consoleCommand_t {
    consoleCommand_t { cmd, function }
}

/// The commands, in the C's order: these, the missionpack ones, then
/// COMMANDS_END
static COMMANDS: [consoleCommand_t; 21] = [
    cmd(c"testgun", CG_TestGun_f),
    cmd(c"testmodel", CG_TestModel_f),
    cmd(c"nextframe", CG_TestModelNextFrame_f),
    cmd(c"prevframe", CG_TestModelPrevFrame_f),
    cmd(c"nextskin", CG_TestModelNextSkin_f),
    cmd(c"prevskin", CG_TestModelPrevSkin_f),
    cmd(c"viewpos", CG_Viewpos_f),
    cmd(c"+scores", CG_ScoresDown_f),
    cmd(c"-scores", CG_ScoresUp_f),
    cmd(c"+zoom", CG_ZoomDown_f),
    cmd(c"-zoom", CG_ZoomUp_f),
    cmd(c"sizeup", CG_SizeUp_f),
    cmd(c"sizedown", CG_SizeDown_f),
    cmd(c"weapnext", CG_NextWeapon_f),
    cmd(c"weapprev", CG_PrevWeapon_f),
    cmd(c"weapon", CG_Weapon_f),
    cmd(c"tell_target", CG_TellTarget_f),
    cmd(c"tell_attacker", CG_TellAttacker_f),
    cmd(c"vtell_target", CG_VoiceTellTarget_f),
    cmd(c"vtell_attacker", CG_VoiceTellAttacker_f),
    cmd(c"tcmd", CG_TargetCommand_f),
];

#[cfg(missionpack)]
static COMMANDS_MP: [consoleCommand_t; 24] = [
    cmd(c"loadhud", CG_LoadHud_f),
    cmd(c"nextTeamMember", CG_NextTeamMember_f),
    cmd(c"prevTeamMember", CG_PrevTeamMember_f),
    cmd(c"nextOrder", CG_NextOrder_f),
    cmd(c"confirmOrder", CG_ConfirmOrder_f),
    cmd(c"denyOrder", CG_DenyOrder_f),
    cmd(c"taskOffense", CG_TaskOffense_f),
    cmd(c"taskDefense", CG_TaskDefense_f),
    cmd(c"taskPatrol", CG_TaskPatrol_f),
    cmd(c"taskCamp", CG_TaskCamp_f),
    cmd(c"taskFollow", CG_TaskFollow_f),
    cmd(c"taskRetrieve", CG_TaskRetrieve_f),
    cmd(c"taskEscort", CG_TaskEscort_f),
    cmd(c"taskSuicide", CG_TaskSuicide_f),
    cmd(c"taskOwnFlag", CG_TaskOwnFlag_f),
    cmd(c"tauntKillInsult", CG_TauntKillInsult_f),
    cmd(c"tauntPraise", CG_TauntPraise_f),
    cmd(c"tauntTaunt", CG_TauntTaunt_f),
    cmd(c"tauntDeathInsult", CG_TauntDeathInsult_f),
    cmd(c"tauntGauntlet", CG_TauntGauntlet_f),
    cmd(c"spWin", CG_spWin_f),
    cmd(c"spLose", CG_spLose_f),
    cmd(c"scoresDown", CG_scrollScoresDown_f),
    cmd(c"scoresUp", CG_scrollScoresUp_f),
];
#[cfg(not(missionpack))]
static COMMANDS_MP: [consoleCommand_t; 0] = [];

static COMMANDS_END: [consoleCommand_t; 2] = [
    cmd(c"startOrbit", CG_StartOrbit_f),
    //{ "camera", CG_Camera_f },
    cmd(c"loaddeferred", CG_LoadDeferredPlayers),
];

fn commands() -> impl Iterator<Item = &'static consoleCommand_t> {
    COMMANDS.iter().chain(COMMANDS_MP.iter()).chain(COMMANDS_END.iter())
}

/// CG_ConsoleCommand: the string has been tokenized and can be retrieved
/// with Cmd_Argc() / Cmd_Argv()
pub fn CG_ConsoleCommand(cx: Cx) -> qboolean {
    let cmd = CG_Argv(cx, 0);

    for c in commands() {
        if Q_stricmp(&cmd, c.cmd) == 0 {
            (c.function)(cx);
            return qtrue;
        }
    }

    qfalse
}

/// CG_InitConsoleCommands: let the client system know about all of our
/// commands so it can perform tab completion
pub fn CG_InitConsoleCommands() {
    for c in commands() {
        trap_AddCommand(c.cmd);
    }

    //
    // the game server will interpret these commands, which will be automatically
    // forwarded to the server after they are not recognized locally
    //
    for name in [
        c"kill",
        c"say",
        c"say_team",
        c"tell",
        c"vsay",
        c"vsay_team",
        c"vtell",
        c"vtaunt",
        c"vosay",
        c"vosay_team",
        c"votell",
        c"give",
        c"god",
        c"notarget",
        c"noclip",
        c"team",
        c"follow",
        c"levelshot",
        c"addbot",
        c"setviewpos",
        c"callvote",
        c"vote",
        c"callteamvote",
        c"teamvote",
        c"stats",
        c"teamtask",
        c"loaddefered", // spelled wrong, but not changing for demo
    ] {
        trap_AddCommand(name);
    }
}
