//! ui_sppostgame.c: the single player postgame menu (podium, awards,
//! scoreboard).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const MAX_SCOREBOARD_CLIENTS: c_int = 8;

const AWARD_PRESENTATION_TIME: c_int = 2000;

const ART_MENU0: *const c_char = c!("menu/art/menu_0");
const ART_MENU1: *const c_char = c!("menu/art/menu_1");
const ART_REPLAY0: *const c_char = c!("menu/art/replay_0");
const ART_REPLAY1: *const c_char = c!("menu/art/replay_1");
const ART_NEXT0: *const c_char = c!("menu/art/next_0");
const ART_NEXT1: *const c_char = c!("menu/art/next_1");

const ID_AGAIN: c_int = 10;
const ID_NEXT: c_int = 11;
const ID_MENU: c_int = 12;

#[repr(C)]
#[derive(Copy, Clone)]
struct postgameMenuInfo_t {
    menu: menuframework_s,
    item_again: menubitmap_s,
    item_next: menubitmap_s,
    item_menu: menubitmap_s,

    phase: c_int,
    ignoreKeysTime: c_int,
    starttime: c_int,
    scoreboardtime: c_int,
    serverId: c_int,

    clientNums: [c_int; MAX_SCOREBOARD_CLIENTS as usize],
    ranks: [c_int; MAX_SCOREBOARD_CLIENTS as usize],
    scores: [c_int; MAX_SCOREBOARD_CLIENTS as usize],

    placeNames: [[c_char; 64]; 3],

    level: c_int,
    numClients: c_int,
    won: c_int,
    numAwards: c_int,
    awardsEarned: [c_int; 6],
    awardsLevels: [c_int; 6],
    playedSound: [qboolean; 6],
    lastTier: c_int,
    winnerSound: sfxHandle_t,
}

static mut postgameMenuInfo: postgameMenuInfo_t = unsafe { std::mem::zeroed() };
static mut arenainfo: [c_char; MAX_INFO_VALUE as usize] = [0; MAX_INFO_VALUE as usize];

#[no_mangle]
#[used]
pub static mut ui_medalNames: [*mut c_char; 6] = [
    c!("Accuracy") as *mut c_char,
    c!("Impressive") as *mut c_char,
    c!("Excellent") as *mut c_char,
    c!("Gauntlet") as *mut c_char,
    c!("Frags") as *mut c_char,
    c!("Perfect") as *mut c_char,
];
#[no_mangle]
#[used]
pub static mut ui_medalPicNames: [*mut c_char; 6] = [
    c!("menu/medals/medal_accuracy") as *mut c_char,
    c!("menu/medals/medal_impressive") as *mut c_char,
    c!("menu/medals/medal_excellent") as *mut c_char,
    c!("menu/medals/medal_gauntlet") as *mut c_char,
    c!("menu/medals/medal_frags") as *mut c_char,
    c!("menu/medals/medal_victory") as *mut c_char,
];
#[no_mangle]
#[used]
pub static mut ui_medalSounds: [*mut c_char; 6] = [
    c!("sound/feedback/accuracy.wav") as *mut c_char,
    c!("sound/feedback/impressive_a.wav") as *mut c_char,
    c!("sound/feedback/excellent_a.wav") as *mut c_char,
    c!("sound/feedback/gauntlet.wav") as *mut c_char,
    c!("sound/feedback/frags.wav") as *mut c_char,
    c!("sound/feedback/perfect.wav") as *mut c_char,
];

/*
=================
UI_SPPostgameMenu_AgainEvent
=================
*/
unsafe extern "C" fn UI_SPPostgameMenu_AgainEvent(_ptr: *mut c_void, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }
    UI_PopMenu();
    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("map_restart 0\n"));
}

/*
=================
UI_SPPostgameMenu_NextEvent
=================
*/
unsafe extern "C" fn UI_SPPostgameMenu_NextEvent(_ptr: *mut c_void, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }

    UI_PopMenu();

    let p = &*addr_of!(postgameMenuInfo);

    // handle specially if we just won the training map
    let mut level = if p.won == 0 { 0 } else { p.level.wrapping_add(1) };
    let levelSet = level / ARENAS_PER_TIER;

    let mut currentLevel = UI_GetCurrentGame();
    if currentLevel == -1 {
        currentLevel = p.level;
    }
    let currentSet = currentLevel / ARENAS_PER_TIER;

    if levelSet > currentSet || levelSet == UI_GetNumSPTiers() {
        level = currentLevel;
    }

    let arenaInfo = UI_GetArenaInfoByNumber(level);
    if arenaInfo.is_null() {
        return;
    }

    UI_SPArena_Start(arenaInfo);
}

/*
=================
UI_SPPostgameMenu_MenuEvent
=================
*/
unsafe extern "C" fn UI_SPPostgameMenu_MenuEvent(_ptr: *mut c_void, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }
    UI_PopMenu();
    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("disconnect; levelselect\n"));
}

/*
=================
UI_SPPostgameMenu_MenuKey
=================
*/
unsafe extern "C" fn UI_SPPostgameMenu_MenuKey(key: c_int) -> sfxHandle_t {
    let p = &mut *addr_of_mut!(postgameMenuInfo);

    if uis.realtime < p.ignoreKeysTime {
        return 0;
    }

    if p.phase == 1 {
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("abort_podium\n"));
        p.phase = 2;
        p.starttime = uis.realtime;
        p.ignoreKeysTime = uis.realtime.wrapping_add(250);
        return 0;
    }

    if p.phase == 2 {
        p.phase = 3;
        p.starttime = uis.realtime;
        p.ignoreKeysTime = uis.realtime.wrapping_add(250);
        return 0;
    }

    if key == K_ESCAPE as c_int || key == K_MOUSE2 as c_int {
        return 0;
    }

    Menu_DefaultKey(&mut p.menu, key)
}

#[used]
static mut medalLocations: [c_int; 6] = [144, 448, 88, 504, 32, 560];

unsafe fn UI_SPPostgameMenu_DrawAwardsMedals(max: c_int) {
    let mut buf = [0 as c_char; 16];
    let p = &*addr_of!(postgameMenuInfo);

    for n in 0..max as isize {
        let x = *medalLocations.as_ptr().offset(n);
        let y = 64;
        let medal = *p.awardsEarned.as_ptr().offset(n);
        let amount = *p.awardsLevels.as_ptr().offset(n);

        UI_DrawNamedPic(x as f32, y as f32, 48.0, 48.0, *ui_medalPicNames.as_ptr().offset(medal as isize));

        if medal == AWARD_ACCURACY as c_int {
            Com_sprintf(buf.as_mut_ptr(), buf.len() as c_int, c!("%i%%"), amount);
        } else {
            if amount == 1 {
                continue;
            }
            Com_sprintf(buf.as_mut_ptr(), buf.len() as c_int, c!("%i"), amount);
        }

        UI_DrawString(x + 24, y + 52, buf.as_ptr(), UI_CENTER, color_yellow.as_mut_ptr());
    }
}

unsafe fn UI_SPPostgameMenu_DrawAwardsPresentation(timer: c_int) {
    let mut color: vec4_t = [0.0; 4];
    let p = &mut *addr_of_mut!(postgameMenuInfo);

    let awardNum = timer / AWARD_PRESENTATION_TIME;
    let atimer = timer % AWARD_PRESENTATION_TIME;

    color[0] = 1.0;
    color[1] = 1.0;
    color[2] = 1.0;
    color[3] = (AWARD_PRESENTATION_TIME - atimer) as f32 / AWARD_PRESENTATION_TIME as f32;
    let earned = *p.awardsEarned.as_ptr().offset(awardNum as isize);
    UI_DrawProportionalString(320, 64, *ui_medalNames.as_ptr().offset(earned as isize), UI_CENTER, color.as_mut_ptr());

    UI_SPPostgameMenu_DrawAwardsMedals(awardNum + 1);

    let played = p.playedSound.as_mut_ptr().offset(awardNum as isize);
    if *played == 0 {
        *played = qtrue;
        trap_S_StartLocalSound(
            trap_S_RegisterSound(*ui_medalSounds.as_ptr().offset(earned as isize), qfalse),
            CHAN_ANNOUNCER as c_int,
        );
    }
}

/*
=================
UI_SPPostgameMenu_MenuDrawScoreLine
=================
*/
unsafe fn UI_SPPostgameMenu_MenuDrawScoreLine(mut n: c_int, y: c_int) {
    let mut name = [0 as c_char; 64];
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];
    let p = &*addr_of!(postgameMenuInfo);

    if n > p.numClients.wrapping_add(1) {
        n = n.wrapping_sub(p.numClients.wrapping_add(2));
    }

    if n >= p.numClients {
        return;
    }

    let mut rank = *p.ranks.as_ptr().offset(n as isize);
    if rank & RANK_TIED_FLAG != 0 {
        UI_DrawString(640 - 31 * SMALLCHAR_WIDTH, y, c!("(tie)"), UI_LEFT | UI_SMALLFONT, color_white.as_mut_ptr());
        rank &= !RANK_TIED_FLAG;
    }
    trap_GetConfigString(
        CS_PLAYERS.wrapping_add(*p.clientNums.as_ptr().offset(n as isize)),
        info.as_mut_ptr(),
        MAX_INFO_STRING as c_int,
    );
    Q_strncpyz(name.as_mut_ptr(), Info_ValueForKey(info.as_ptr(), c!("n")), name.len() as c_int);
    Q_CleanStr(name.as_mut_ptr());

    UI_DrawString(
        640 - 25 * SMALLCHAR_WIDTH,
        y,
        va(c!("#%i: %-16s %2i"), rank.wrapping_add(1), name.as_ptr(), *p.scores.as_ptr().offset(n as isize)),
        UI_LEFT | UI_SMALLFONT,
        color_white.as_mut_ptr(),
    );
}

/*
=================
UI_SPPostgameMenu_MenuDraw
=================
*/
unsafe extern "C" fn UI_SPPostgameMenu_MenuDraw() {
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];
    let p = &mut *addr_of_mut!(postgameMenuInfo);

    trap_GetConfigString(CS_SYSTEMINFO, info.as_mut_ptr(), info.len() as c_int);
    let serverId = atoi(Info_ValueForKey(info.as_ptr(), c!("sv_serverid")));
    if serverId != p.serverId {
        UI_PopMenu();
        return;
    }

    // phase 1
    if p.numClients > 2 {
        UI_DrawProportionalString(510, 480 - 64 - PROP_HEIGHT, p.placeNames[2].as_ptr(), UI_CENTER, color_white.as_mut_ptr());
    }
    UI_DrawProportionalString(130, 480 - 64 - PROP_HEIGHT, p.placeNames[1].as_ptr(), UI_CENTER, color_white.as_mut_ptr());
    UI_DrawProportionalString(320, 480 - 64 - 2 * PROP_HEIGHT, p.placeNames[0].as_ptr(), UI_CENTER, color_white.as_mut_ptr());

    if p.phase == 1 {
        let timer = uis.realtime.wrapping_sub(p.starttime);

        if timer >= 1000 && p.winnerSound != 0 {
            trap_S_StartLocalSound(p.winnerSound, CHAN_ANNOUNCER as c_int);
            p.winnerSound = 0;
        }

        if timer < 5000 {
            return;
        }
        p.phase = 2;
        p.starttime = uis.realtime;
    }

    // phase 2
    if p.phase == 2 {
        let timer = uis.realtime.wrapping_sub(p.starttime);
        if timer >= p.numAwards.wrapping_mul(AWARD_PRESENTATION_TIME) {
            if timer < 5000 {
                return;
            }

            p.phase = 3;
            p.starttime = uis.realtime;
        } else {
            UI_SPPostgameMenu_DrawAwardsPresentation(timer);
        }
    }

    // phase 3
    if p.phase == 3 {
        if uis.demoversion != 0 {
            if p.won == 1 && UI_ShowTierVideo(8) != 0 {
                trap_Cvar_Set(c!("nextmap"), c!(""));
                trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("disconnect; cinematic demoEnd.RoQ\n"));
                return;
            }
        } else if p.won > -1 && UI_ShowTierVideo(p.won.wrapping_add(1)) != 0 {
            if p.won == p.lastTier {
                trap_Cvar_Set(c!("nextmap"), c!(""));
                trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("disconnect; cinematic end.RoQ\n"));
                return;
            }

            trap_Cvar_SetValue(c!("ui_spSelection"), p.won.wrapping_mul(ARENAS_PER_TIER) as f32);
            trap_Cvar_Set(c!("nextmap"), c!("levelselect"));
            trap_Cmd_ExecuteText(
                EXEC_APPEND as c_int,
                va(c!("disconnect; cinematic tier%i.RoQ\n"), p.won.wrapping_add(1)),
            );
            return;
        }

        p.item_again.generic.flags &= !QMF_INACTIVE;
        p.item_next.generic.flags &= !QMF_INACTIVE;
        p.item_menu.generic.flags &= !QMF_INACTIVE;

        UI_SPPostgameMenu_DrawAwardsMedals(p.numAwards);

        Menu_Draw(&mut p.menu);
    }

    // draw the scoreboard
    if trap_Cvar_VariableValue(c!("ui_spScoreboard")) == 0.0 {
        return;
    }

    let timer = uis.realtime.wrapping_sub(p.scoreboardtime);
    let n = if p.numClients <= 3 { 0 } else { c_rem(timer / 1500, p.numClients.wrapping_add(2)) };

    UI_SPPostgameMenu_MenuDrawScoreLine(n, 0);
    UI_SPPostgameMenu_MenuDrawScoreLine(n.wrapping_add(1), SMALLCHAR_HEIGHT);
    UI_SPPostgameMenu_MenuDrawScoreLine(n.wrapping_add(2), 2 * SMALLCHAR_HEIGHT);
}

/*
=================
UI_SPPostgameMenu_Cache
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_SPPostgameMenu_Cache() {
    let buildscript: qboolean = c_ftoi(trap_Cvar_VariableValue(c!("com_buildscript")));

    trap_R_RegisterShaderNoMip(ART_MENU0);
    trap_R_RegisterShaderNoMip(ART_MENU1);
    trap_R_RegisterShaderNoMip(ART_REPLAY0);
    trap_R_RegisterShaderNoMip(ART_REPLAY1);
    trap_R_RegisterShaderNoMip(ART_NEXT0);
    trap_R_RegisterShaderNoMip(ART_NEXT1);
    for n in 0..6 {
        trap_R_RegisterShaderNoMip(ui_medalPicNames[n]);
        trap_S_RegisterSound(ui_medalSounds[n], qfalse);
    }

    if buildscript != 0 {
        trap_S_RegisterSound(c!("music/loss.wav"), qfalse);
        trap_S_RegisterSound(c!("music/win.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/announce/youwin.wav"), qfalse);
    }
}

/*
=================
UI_SPPostgameMenu_Init
=================
*/
unsafe fn UI_SPPostgameMenu_Init() {
    let p = &mut *addr_of_mut!(postgameMenuInfo);
    p.menu.wrapAround = qtrue;
    p.menu.key = Some(UI_SPPostgameMenu_MenuKey);
    p.menu.draw = Some(UI_SPPostgameMenu_MenuDraw);
    p.ignoreKeysTime = uis.realtime.wrapping_add(1500);

    UI_SPPostgameMenu_Cache();

    p.item_menu.generic.type_ = MTYPE_BITMAP;
    p.item_menu.generic.name = ART_MENU0 as *mut c_char;
    p.item_menu.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS | QMF_INACTIVE;
    p.item_menu.generic.x = 0;
    p.item_menu.generic.y = 480 - 64;
    p.item_menu.generic.callback = Some(UI_SPPostgameMenu_MenuEvent);
    p.item_menu.generic.id = ID_MENU;
    p.item_menu.width = 128;
    p.item_menu.height = 64;
    p.item_menu.focuspic = ART_MENU1 as *mut c_char;

    p.item_again.generic.type_ = MTYPE_BITMAP;
    p.item_again.generic.name = ART_REPLAY0 as *mut c_char;
    p.item_again.generic.flags = QMF_CENTER_JUSTIFY | QMF_PULSEIFFOCUS | QMF_INACTIVE;
    p.item_again.generic.x = 320;
    p.item_again.generic.y = 480 - 64;
    p.item_again.generic.callback = Some(UI_SPPostgameMenu_AgainEvent);
    p.item_again.generic.id = ID_AGAIN;
    p.item_again.width = 128;
    p.item_again.height = 64;
    p.item_again.focuspic = ART_REPLAY1 as *mut c_char;

    p.item_next.generic.type_ = MTYPE_BITMAP;
    p.item_next.generic.name = ART_NEXT0 as *mut c_char;
    p.item_next.generic.flags = QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS | QMF_INACTIVE;
    p.item_next.generic.x = 640;
    p.item_next.generic.y = 480 - 64;
    p.item_next.generic.callback = Some(UI_SPPostgameMenu_NextEvent);
    p.item_next.generic.id = ID_NEXT;
    p.item_next.width = 128;
    p.item_next.height = 64;
    p.item_next.focuspic = ART_NEXT1 as *mut c_char;

    Menu_AddItem(&mut p.menu, addr_of_mut!(p.item_menu) as *mut c_void);
    Menu_AddItem(&mut p.menu, addr_of_mut!(p.item_again) as *mut c_void);
    Menu_AddItem(&mut p.menu, addr_of_mut!(p.item_next) as *mut c_void);
}

unsafe fn Prepname(index: c_int) {
    let mut name = [0 as c_char; 64];
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];
    let p = &mut *addr_of_mut!(postgameMenuInfo);

    trap_GetConfigString(
        CS_PLAYERS.wrapping_add(p.clientNums[index as usize]),
        info.as_mut_ptr(),
        MAX_INFO_STRING as c_int,
    );
    Q_strncpyz(name.as_mut_ptr(), Info_ValueForKey(info.as_ptr(), c!("n")), name.len() as c_int);
    Q_CleanStr(name.as_mut_ptr());
    let mut len = strlen(name.as_ptr());

    while len != 0 && UI_ProportionalStringWidth(name.as_ptr()) > 256 {
        len -= 1;
        name[len] = 0;
    }

    Q_strncpyz(p.placeNames[index as usize].as_mut_ptr(), name.as_ptr(), 64);
}

/*
=================
UI_SPPostgameMenu_f
=================
*/
#[no_mangle]
pub unsafe extern "C" fn UI_SPPostgameMenu_f() {
    let mut awardValues = [0 as c_int; 6];
    let mut map = [0 as c_char; MAX_QPATH as usize];
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];

    postgameMenuInfo = std::mem::zeroed();
    let p = &mut *addr_of_mut!(postgameMenuInfo);

    trap_GetConfigString(CS_SYSTEMINFO, info.as_mut_ptr(), info.len() as c_int);
    p.serverId = atoi(Info_ValueForKey(info.as_ptr(), c!("sv_serverid")));

    trap_GetConfigString(CS_SERVERINFO, info.as_mut_ptr(), info.len() as c_int);
    Q_strncpyz(map.as_mut_ptr(), Info_ValueForKey(info.as_ptr(), c!("mapname")), map.len() as c_int);
    let arena = UI_GetArenaInfoByMap(map.as_ptr());
    if arena.is_null() {
        return;
    }
    Q_strncpyz(arenainfo.as_mut_ptr(), arena, MAX_INFO_VALUE as c_int);

    p.level = atoi(Info_ValueForKey(arenainfo.as_ptr(), c!("num")));

    p.numClients = atoi(UI_Argv(1));
    let playerClientNum = atoi(UI_Argv(2));
    let mut playerGameRank = 8; // in case they ended game as a spectator

    if p.numClients > MAX_SCOREBOARD_CLIENTS {
        p.numClients = MAX_SCOREBOARD_CLIENTS;
    }

    for n in 0..p.numClients {
        let i = n as usize;
        p.clientNums[i] = atoi(UI_Argv(8 + n * 3 + 1));
        p.ranks[i] = atoi(UI_Argv(8 + n * 3 + 2));
        p.scores[i] = atoi(UI_Argv(8 + n * 3 + 3));

        if p.clientNums[i] == playerClientNum {
            playerGameRank = (p.ranks[i] & !RANK_TIED_FLAG).wrapping_add(1);
        }
    }

    UI_SetBestScore(p.level, playerGameRank);

    // process award stats and prepare presentation data
    awardValues[AWARD_ACCURACY as usize] = atoi(UI_Argv(3));
    awardValues[AWARD_IMPRESSIVE as usize] = atoi(UI_Argv(4));
    awardValues[AWARD_EXCELLENT as usize] = atoi(UI_Argv(5));
    awardValues[AWARD_GAUNTLET as usize] = atoi(UI_Argv(6));
    awardValues[AWARD_FRAGS as usize] = atoi(UI_Argv(7));
    awardValues[AWARD_PERFECT as usize] = atoi(UI_Argv(8));

    p.numAwards = 0;

    let earn = |p: &mut postgameMenuInfo_t, award: awardType_t, level: c_int| {
        p.awardsEarned[p.numAwards as usize] = award as c_int;
        p.awardsLevels[p.numAwards as usize] = level;
        p.numAwards += 1;
    };

    if awardValues[AWARD_ACCURACY as usize] >= 50 {
        UI_LogAwardData(AWARD_ACCURACY as c_int, 1);
        earn(p, AWARD_ACCURACY, awardValues[AWARD_ACCURACY as usize]);
    }

    if awardValues[AWARD_IMPRESSIVE as usize] != 0 {
        UI_LogAwardData(AWARD_IMPRESSIVE as c_int, awardValues[AWARD_IMPRESSIVE as usize]);
        earn(p, AWARD_IMPRESSIVE, awardValues[AWARD_IMPRESSIVE as usize]);
    }

    if awardValues[AWARD_EXCELLENT as usize] != 0 {
        UI_LogAwardData(AWARD_EXCELLENT as c_int, awardValues[AWARD_EXCELLENT as usize]);
        earn(p, AWARD_EXCELLENT, awardValues[AWARD_EXCELLENT as usize]);
    }

    if awardValues[AWARD_GAUNTLET as usize] != 0 {
        UI_LogAwardData(AWARD_GAUNTLET as c_int, awardValues[AWARD_GAUNTLET as usize]);
        earn(p, AWARD_GAUNTLET, awardValues[AWARD_GAUNTLET as usize]);
    }

    let oldFrags = UI_GetAwardLevel(AWARD_FRAGS as c_int) / 100;
    UI_LogAwardData(AWARD_FRAGS as c_int, awardValues[AWARD_FRAGS as usize]);
    let newFrags = UI_GetAwardLevel(AWARD_FRAGS as c_int) / 100;
    if newFrags > oldFrags {
        earn(p, AWARD_FRAGS, newFrags.wrapping_mul(100));
    }

    if awardValues[AWARD_PERFECT as usize] != 0 {
        UI_LogAwardData(AWARD_PERFECT as c_int, 1);
        earn(p, AWARD_PERFECT, 1);
    }

    if playerGameRank == 1 {
        p.won = UI_TierCompleted(p.level);
    } else {
        p.won = -1;
    }

    p.starttime = uis.realtime;
    p.scoreboardtime = uis.realtime;

    trap_Key_SetCatcher(KEYCATCH_UI);
    uis.menusp = 0;

    UI_SPPostgameMenu_Init();
    UI_PushMenu(&mut p.menu);

    if playerGameRank == 1 {
        Menu_SetCursorToItem(&mut p.menu, addr_of_mut!(p.item_next) as *mut c_void);
    } else {
        Menu_SetCursorToItem(&mut p.menu, addr_of_mut!(p.item_again) as *mut c_void);
    }

    Prepname(0);
    Prepname(1);
    Prepname(2);

    if playerGameRank != 1 {
        p.winnerSound =
            trap_S_RegisterSound(va(c!("sound/player/announce/%s_wins.wav"), p.placeNames[0].as_ptr()), qfalse);
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("music music/loss\n"));
    } else {
        p.winnerSound = trap_S_RegisterSound(c!("sound/player/announce/youwin.wav"), qfalse);
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("music music/win\n"));
    }

    p.phase = 1;

    p.lastTier = UI_GetNumSPTiers();
    if !UI_GetSpecialArenaInfo(c!("final")).is_null() {
        p.lastTier += 1;
    }
}
