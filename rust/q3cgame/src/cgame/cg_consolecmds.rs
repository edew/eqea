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

pub unsafe extern "C-unwind" fn CG_TargetCommand_f(cx: Cx) {
    let mut test = [0 as c_char; 4];

    let targetNum = CG_CrosshairPlayer(cx);
    if targetNum == 0 {
        return;
    }

    trap_Argv(1, &mut test[..4]);
    trap_SendConsoleCommand(cstr(va!(c!("gc %i %i"), targetNum, atoi(test.as_ptr()))));
}

/// CG_SizeUp_f: keybinding command
unsafe extern "C-unwind" fn CG_SizeUp_f(cx: Cx) {
    trap_Cvar_Set(c"cg_viewsize", cstr(va!(c!("%i"), cx.cv.cg_viewsize.integer.wrapping_add(10))));
}

/// CG_SizeDown_f: keybinding command
unsafe extern "C-unwind" fn CG_SizeDown_f(cx: Cx) {
    trap_Cvar_Set(c"cg_viewsize", cstr(va!(c!("%i"), cx.cv.cg_viewsize.integer.wrapping_sub(10))));
}

/// CG_Viewpos_f: debugging command to print the current position
unsafe extern "C-unwind" fn CG_Viewpos_f(cx: Cx) {
    cg_printf!(
        c!("(%i %i %i) : %i\n"),
        c_ftoi(cx.cg.refdef.vieworg[0]),
        c_ftoi(cx.cg.refdef.vieworg[1]),
        c_ftoi(cx.cg.refdef.vieworg[2]),
        c_ftoi(cx.cg.refdefViewAngles[YAW]),
    );
}

unsafe extern "C-unwind" fn CG_ScoresDown_f(mut cx: Cx) {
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

unsafe extern "C-unwind" fn CG_ScoresUp_f(mut cx: Cx) {
    if cx.cg.showScores != 0 {
        cx.cg.showScores = qfalse;
        cx.cg.scoreFadeTime = cx.cg.time;
    }
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_LoadHud_f(mut cx: Cx) {
    let mut buff = [0 as c_char; 1024];

    String_Init();
    Menu_Reset();

    trap_Cvar_VariableStringBuffer(c"cg_hudFiles", &mut buff);
    let mut hudSet: *const c_char = buff.as_ptr();
    if *hudSet == 0 {
        hudSet = c!("ui/hud.txt");
    }

    CG_LoadMenus(cx, hudSet);
    cx.menuScoreboard = Idx::NONE;
}

#[cfg(missionpack)]
unsafe fn scroll_scores(cx: Cx, down: qboolean) {
    if cx.menuScoreboard.is_some() && cx.cg.scoreBoardShowing != 0 {
        let menu = menu_at(cx.menuScoreboard);
        Menu_ScrollFeeder(menu, FEEDER_SCOREBOARD, down);
        Menu_ScrollFeeder(menu, FEEDER_REDTEAM_LIST, down);
        Menu_ScrollFeeder(menu, FEEDER_BLUETEAM_LIST, down);
    }
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_scrollScoresDown_f(cx: Cx) {
    scroll_scores(cx, qtrue);
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_scrollScoresUp_f(cx: Cx) {
    scroll_scores(cx, qfalse);
}

/// spWin and spLose: the single player camera orbit, a sound, a message
#[cfg(missionpack)]
unsafe fn sp_end(cx: Cx, sound: sfxHandle_t, text: *const c_char) {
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
unsafe extern "C-unwind" fn CG_spWin_f(cx: Cx) {
    sp_end(cx, cx.cgs.media.winnerSound, c!("YOU WIN!"));
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_spLose_f(cx: Cx) {
    sp_end(cx, cx.cgs.media.loserSound, c!("YOU LOSE..."));
}

/// tell_target and the others: "<verb> <client> <args>" to the server
unsafe fn tell(clientNum: c_int, verb: *const c_char) {
    let mut command = [0 as c_char; 128];
    let mut message = [0 as c_char; 128];

    if clientNum == -1 {
        return;
    }

    trap_Args(&mut message[..128]);
    com_sprintf!(command.as_mut_ptr(), 128, c!("%s %i %s"), verb, clientNum, message.as_ptr());
    trap_SendClientCommand(cstr(command.as_ptr()));
}

unsafe extern "C-unwind" fn CG_TellTarget_f(cx: Cx) {
    tell(CG_CrosshairPlayer(cx), c!("tell"));
}

unsafe extern "C-unwind" fn CG_TellAttacker_f(cx: Cx) {
    tell(CG_LastAttacker(cx), c!("tell"));
}

unsafe extern "C-unwind" fn CG_VoiceTellTarget_f(cx: Cx) {
    tell(CG_CrosshairPlayer(cx), c!("vtell"));
}

unsafe extern "C-unwind" fn CG_VoiceTellAttacker_f(cx: Cx) {
    tell(CG_LastAttacker(cx), c!("vtell"));
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_NextTeamMember_f(cx: Cx) {
    CG_SelectNextPlayer(cx);
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_PrevTeamMember_f(cx: Cx) {
    CG_SelectPrevPlayer(cx);
}

/// sortedTeamPlayers[i], or -1 (no player) out of range (see the module
/// doc)
#[cfg(missionpack)]
unsafe fn sorted_team_player(cx: Cx, i: c_int) -> c_int {
    if (i as c_uint) < TEAM_MAXOVERLAY as c_uint {
        (*addr_of!(cx.sortedTeamPlayers))[i as usize]
    } else {
        -1
    }
}

// ASS U ME's enumeration order as far as task specific orders, OFFENSE is zero, CAMP is last
//
#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_NextOrder_f(mut cx: Cx) {
    let ci = (addr_of_mut!(cx.cgs.clientinfo) as *mut clientInfo_t).offset(cx.cg.snap().ps.clientNum as isize);
    if !ci.is_null() {
        if (*ci).teamLeader == 0
            && sorted_team_player(cx, cx.cv.cg_currentSelectedPlayer.integer) != cx.cg.snap().ps.clientNum
        {
            return;
        }
    }
    if cx.cgs.currentOrder < TEAMTASK_CAMP as c_int {
        cx.cgs.currentOrder += 1;

        if cx.cgs.currentOrder == TEAMTASK_RETRIEVE as c_int {
            if CG_OtherTeamHasFlag(cx) == 0 {
                cx.cgs.currentOrder += 1;
            }
        }

        if cx.cgs.currentOrder == TEAMTASK_ESCORT as c_int {
            if CG_YourTeamHasFlag(cx) == 0 {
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
unsafe extern "C-unwind" fn CG_ConfirmOrder_f(mut cx: Cx) {
    trap_SendConsoleCommand(cstr(va!(c!("cmd vtell %d %s\n"), cx.cgs.acceptLeader, VOICECHAT_YES.as_ptr())));
    trap_SendConsoleCommand(c"+button5; wait; -button5");
    if cx.cg.time < cx.cgs.acceptOrderTime {
        trap_SendClientCommand(cstr(va!(c!("teamtask %d\n"), cx.cgs.acceptTask)));
        cx.cgs.acceptOrderTime = 0;
    }
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_DenyOrder_f(mut cx: Cx) {
    trap_SendConsoleCommand(cstr(va!(c!("cmd vtell %d %s\n"), cx.cgs.acceptLeader, VOICECHAT_NO.as_ptr())));
    trap_SendConsoleCommand(c"+button6; wait; -button6");
    if cx.cg.time < cx.cgs.acceptOrderTime {
        cx.cgs.acceptOrderTime = 0;
    }
}

/// "cmd vsay_team <chat>", then "teamtask <task>" unless task is negative
#[cfg(missionpack)]
unsafe fn task(chat: &[u8], task: c_int) {
    trap_SendConsoleCommand(cstr(va!(c!("cmd vsay_team %s\n"), chat.as_ptr())));
    if task >= 0 {
        trap_SendClientCommand(cstr(va!(c!("teamtask %d\n"), task)));
    }
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_TaskOffense_f(cx: Cx) {
    if cx.cgs.gametype == GT_CTF || cx.cgs.gametype == GT_1FCTF {
        task(VOICECHAT_ONGETFLAG, TEAMTASK_OFFENSE as c_int);
    } else {
        task(VOICECHAT_ONOFFENSE, TEAMTASK_OFFENSE as c_int);
    }
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_TaskDefense_f(_cx: Cx) {
    task(VOICECHAT_ONDEFENSE, TEAMTASK_DEFENSE as c_int);
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_TaskPatrol_f(_cx: Cx) {
    task(VOICECHAT_ONPATROL, TEAMTASK_PATROL as c_int);
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_TaskCamp_f(_cx: Cx) {
    task(VOICECHAT_ONCAMPING, TEAMTASK_CAMP as c_int);
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_TaskFollow_f(_cx: Cx) {
    task(VOICECHAT_ONFOLLOW, TEAMTASK_FOLLOW as c_int);
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_TaskRetrieve_f(_cx: Cx) {
    task(VOICECHAT_ONRETURNFLAG, TEAMTASK_RETRIEVE as c_int);
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_TaskEscort_f(_cx: Cx) {
    task(VOICECHAT_ONFOLLOWCARRIER, TEAMTASK_ESCORT as c_int);
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_TaskOwnFlag_f(_cx: Cx) {
    task(VOICECHAT_IHAVEFLAG, -1);
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_TauntKillInsult_f(_cx: Cx) {
    trap_SendConsoleCommand(c"cmd vsay kill_insult\n");
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_TauntPraise_f(_cx: Cx) {
    trap_SendConsoleCommand(c"cmd vsay praise\n");
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_TauntTaunt_f(_cx: Cx) {
    trap_SendConsoleCommand(c"cmd vtaunt\n");
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_TauntDeathInsult_f(_cx: Cx) {
    trap_SendConsoleCommand(c"cmd vsay death_insult\n");
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_TauntGauntlet_f(_cx: Cx) {
    trap_SendConsoleCommand(c"cmd vsay kill_guantlet\n");
}

#[cfg(missionpack)]
unsafe extern "C-unwind" fn CG_TaskSuicide_f(cx: Cx) {
    let mut command = [0 as c_char; 128];

    let clientNum = CG_CrosshairPlayer(cx);
    if clientNum == -1 {
        return;
    }

    com_sprintf!(command.as_mut_ptr(), 128, c!("tell %i suicide"), clientNum);
    trap_SendClientCommand(cstr(command.as_ptr()));
}

unsafe extern "C-unwind" fn CG_StartOrbit_f(cx: Cx) {
    let mut var = [0 as c_char; MAX_TOKEN_CHARS as usize];

    trap_Cvar_VariableStringBuffer(c"developer", &mut var);
    if atoi(var.as_ptr()) == 0 {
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
    cmd: &'static [u8],
    function: unsafe extern "C-unwind" fn(Cx),
}

const fn cmd(cmd: &'static [u8], function: unsafe extern "C-unwind" fn(Cx)) -> consoleCommand_t {
    consoleCommand_t { cmd, function }
}

/// The commands, in the C's order: these, the missionpack ones, then
/// COMMANDS_END
static COMMANDS: [consoleCommand_t; 21] = [
    cmd(b"testgun\0", CG_TestGun_f),
    cmd(b"testmodel\0", CG_TestModel_f),
    cmd(b"nextframe\0", CG_TestModelNextFrame_f),
    cmd(b"prevframe\0", CG_TestModelPrevFrame_f),
    cmd(b"nextskin\0", CG_TestModelNextSkin_f),
    cmd(b"prevskin\0", CG_TestModelPrevSkin_f),
    cmd(b"viewpos\0", CG_Viewpos_f),
    cmd(b"+scores\0", CG_ScoresDown_f),
    cmd(b"-scores\0", CG_ScoresUp_f),
    cmd(b"+zoom\0", CG_ZoomDown_f),
    cmd(b"-zoom\0", CG_ZoomUp_f),
    cmd(b"sizeup\0", CG_SizeUp_f),
    cmd(b"sizedown\0", CG_SizeDown_f),
    cmd(b"weapnext\0", CG_NextWeapon_f),
    cmd(b"weapprev\0", CG_PrevWeapon_f),
    cmd(b"weapon\0", CG_Weapon_f),
    cmd(b"tell_target\0", CG_TellTarget_f),
    cmd(b"tell_attacker\0", CG_TellAttacker_f),
    cmd(b"vtell_target\0", CG_VoiceTellTarget_f),
    cmd(b"vtell_attacker\0", CG_VoiceTellAttacker_f),
    cmd(b"tcmd\0", CG_TargetCommand_f),
];

#[cfg(missionpack)]
static COMMANDS_MP: [consoleCommand_t; 24] = [
    cmd(b"loadhud\0", CG_LoadHud_f),
    cmd(b"nextTeamMember\0", CG_NextTeamMember_f),
    cmd(b"prevTeamMember\0", CG_PrevTeamMember_f),
    cmd(b"nextOrder\0", CG_NextOrder_f),
    cmd(b"confirmOrder\0", CG_ConfirmOrder_f),
    cmd(b"denyOrder\0", CG_DenyOrder_f),
    cmd(b"taskOffense\0", CG_TaskOffense_f),
    cmd(b"taskDefense\0", CG_TaskDefense_f),
    cmd(b"taskPatrol\0", CG_TaskPatrol_f),
    cmd(b"taskCamp\0", CG_TaskCamp_f),
    cmd(b"taskFollow\0", CG_TaskFollow_f),
    cmd(b"taskRetrieve\0", CG_TaskRetrieve_f),
    cmd(b"taskEscort\0", CG_TaskEscort_f),
    cmd(b"taskSuicide\0", CG_TaskSuicide_f),
    cmd(b"taskOwnFlag\0", CG_TaskOwnFlag_f),
    cmd(b"tauntKillInsult\0", CG_TauntKillInsult_f),
    cmd(b"tauntPraise\0", CG_TauntPraise_f),
    cmd(b"tauntTaunt\0", CG_TauntTaunt_f),
    cmd(b"tauntDeathInsult\0", CG_TauntDeathInsult_f),
    cmd(b"tauntGauntlet\0", CG_TauntGauntlet_f),
    cmd(b"spWin\0", CG_spWin_f),
    cmd(b"spLose\0", CG_spLose_f),
    cmd(b"scoresDown\0", CG_scrollScoresDown_f),
    cmd(b"scoresUp\0", CG_scrollScoresUp_f),
];
#[cfg(not(missionpack))]
static COMMANDS_MP: [consoleCommand_t; 0] = [];

static COMMANDS_END: [consoleCommand_t; 2] = [
    cmd(b"startOrbit\0", CG_StartOrbit_f),
    //{ "camera", CG_Camera_f },
    cmd(b"loaddeferred\0", CG_LoadDeferredPlayers),
];

fn commands() -> impl Iterator<Item = &'static consoleCommand_t> {
    COMMANDS.iter().chain(COMMANDS_MP.iter()).chain(COMMANDS_END.iter())
}

/// CG_ConsoleCommand: the string has been tokenized and can be retrieved
/// with Cmd_Argc() / Cmd_Argv()
pub unsafe extern "C-unwind" fn CG_ConsoleCommand(cx: Cx) -> qboolean {
    let cmd = CG_Argv(cx, 0);

    for c in commands() {
        if Q_stricmp(cmd, c.cmd.as_ptr() as *const c_char) == 0 {
            (c.function)(cx);
            return qtrue;
        }
    }

    qfalse
}

/// CG_InitConsoleCommands: let the client system know about all of our
/// commands so it can perform tab completion
pub unsafe extern "C-unwind" fn CG_InitConsoleCommands() {
    for c in commands() {
        trap_AddCommand(cstr(c.cmd.as_ptr() as *const c_char));
    }

    //
    // the game server will interpret these commands, which will be automatically
    // forwarded to the server after they are not recognized locally
    //
    for name in [
        c!("kill"),
        c!("say"),
        c!("say_team"),
        c!("tell"),
        c!("vsay"),
        c!("vsay_team"),
        c!("vtell"),
        c!("vtaunt"),
        c!("vosay"),
        c!("vosay_team"),
        c!("votell"),
        c!("give"),
        c!("god"),
        c!("notarget"),
        c!("noclip"),
        c!("team"),
        c!("follow"),
        c!("levelshot"),
        c!("addbot"),
        c!("setviewpos"),
        c!("callvote"),
        c!("vote"),
        c!("callteamvote"),
        c!("teamvote"),
        c!("stats"),
        c!("teamtask"),
        c!("loaddefered"), // spelled wrong, but not changing for demo
    ] {
        trap_AddCommand(cstr(name));
    }
}
