//! ui_sppostgame.c: the single player postgame menu (podium, awards,
//! scoreboard).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const MAX_SCOREBOARD_CLIENTS: c_int = 8;

const AWARD_PRESENTATION_TIME: c_int = 2000;

const ART_MENU0: &CStr = c"menu/art/menu_0";
const ART_MENU1: &CStr = c"menu/art/menu_1";
const ART_REPLAY0: &CStr = c"menu/art/replay_0";
const ART_REPLAY1: &CStr = c"menu/art/replay_1";
const ART_NEXT0: &CStr = c"menu/art/next_0";
const ART_NEXT1: &CStr = c"menu/art/next_1";

const ID_AGAIN: c_int = 10;
const ID_NEXT: c_int = 11;
const ID_MENU: c_int = 12;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct postgameMenuInfo_t {
    pub menu: menuframework_s,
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
q3zero::zeroable!(postgameMenuInfo_t);
menu_items! { postgameMenuInfo_t { item_again: Bitmap, item_next: Bitmap, item_menu: Bitmap } }

pub static ui_medalNames: [&CStr; 6] = [
    c"Accuracy",
    c"Impressive",
    c"Excellent",
    c"Gauntlet",
    c"Frags",
    c"Perfect",
];
pub static ui_medalPicNames: [&CStr; 6] = [
    c"menu/medals/medal_accuracy",
    c"menu/medals/medal_impressive",
    c"menu/medals/medal_excellent",
    c"menu/medals/medal_gauntlet",
    c"menu/medals/medal_frags",
    c"menu/medals/medal_victory",
];
pub static ui_medalSounds: [&CStr; 6] = [
    c"sound/feedback/accuracy.wav",
    c"sound/feedback/impressive_a.wav",
    c"sound/feedback/excellent_a.wav",
    c"sound/feedback/gauntlet.wav",
    c"sound/feedback/frags.wav",
    c"sound/feedback/perfect.wav",
];

/*
=================
UI_SPPostgameMenu_AgainEvent
=================
*/
fn UI_SPPostgameMenu_AgainEvent(ui: &mut Ui, _m: &mut dyn MenuItems, _ptr: ItemId, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }
    UI_PopMenu(ui);
    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"map_restart 0\n");
}

/*
=================
UI_SPPostgameMenu_NextEvent
=================
*/
fn UI_SPPostgameMenu_NextEvent(ui: &mut Ui, m: &mut dyn MenuItems, _ptr: ItemId, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }

    UI_PopMenu(ui);

    let p = m.state::<postgameMenuInfo_t>();

    // handle specially if we just won the training map
    let mut level = if p.won == 0 { 0 } else { p.level.wrapping_add(1) };
    let levelSet = level / ARENAS_PER_TIER;

    let mut currentLevel = UI_GetCurrentGame(ui);
    if currentLevel == -1 {
        currentLevel = p.level;
    }
    let currentSet = currentLevel / ARENAS_PER_TIER;

    if levelSet > currentSet || levelSet == UI_GetNumSPTiers(ui) {
        level = currentLevel;
    }

    let Some(arenaInfo) = UI_GetArenaInfoByNumber(ui, level).map(|a| a.to_owned()) else {
        return;
    };

    UI_SPArena_Start(ui, &arenaInfo);
}

/*
=================
UI_SPPostgameMenu_MenuEvent
=================
*/
fn UI_SPPostgameMenu_MenuEvent(ui: &mut Ui, _m: &mut dyn MenuItems, _ptr: ItemId, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }
    UI_PopMenu(ui);
    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"disconnect; levelselect\n");
}

/*
=================
UI_SPPostgameMenu_MenuKey
=================
*/
fn UI_SPPostgameMenu_MenuKey(ui: &mut Ui, m: &mut dyn MenuItems, key: c_int) -> sfxHandle_t {
    let p = m.state::<postgameMenuInfo_t>();

    if ui.uis.realtime < p.ignoreKeysTime {
        return 0;
    }

    if p.phase == 1 {
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"abort_podium\n");
        p.phase = 2;
        p.starttime = ui.uis.realtime;
        p.ignoreKeysTime = ui.uis.realtime.wrapping_add(250);
        return 0;
    }

    if p.phase == 2 {
        p.phase = 3;
        p.starttime = ui.uis.realtime;
        p.ignoreKeysTime = ui.uis.realtime.wrapping_add(250);
        return 0;
    }

    if key == K_ESCAPE as c_int || key == K_MOUSE2 as c_int {
        return 0;
    }

    Menu_DefaultKey(ui, m, key)
}

static medalLocations: [c_int; 6] = [144, 448, 88, 504, 32, 560];

fn UI_SPPostgameMenu_DrawAwardsMedals(ui: &mut Ui, p: &postgameMenuInfo_t, max: c_int) {
    let mut buf = [0 as c_char; 16];

    for n in 0..max as usize {
        let x = medalLocations[n];
        let y = 64;
        let medal = p.awardsEarned[n];
        let amount = p.awardsLevels[n];

        UI_DrawNamedPic(ui, x as f32, y as f32, 48.0, 48.0, ui_medalPicNames[medal as usize]);

        if medal == AWARD_ACCURACY as c_int {
            com_sprintf!(&mut buf, c"%i%%", amount);
        } else {
            if amount == 1 {
                continue;
            }
            com_sprintf!(&mut buf, c"%i", amount);
        }

        UI_DrawString(ui, x + 24, y + 52, &cstr(&buf), UI_CENTER, &color_yellow);
    }
}

fn UI_SPPostgameMenu_DrawAwardsPresentation(ui: &mut Ui, p: &mut postgameMenuInfo_t, timer: c_int) {
    let mut color: vec4_t = [0.0; 4];

    let awardNum = timer / AWARD_PRESENTATION_TIME;
    let atimer = timer % AWARD_PRESENTATION_TIME;

    color[0] = 1.0;
    color[1] = 1.0;
    color[2] = 1.0;
    color[3] = (AWARD_PRESENTATION_TIME - atimer) as f32 / AWARD_PRESENTATION_TIME as f32;
    let earned = p.awardsEarned[awardNum as usize];
    UI_DrawProportionalString(ui, 320, 64, ui_medalNames[earned as usize], UI_CENTER, &color);

    UI_SPPostgameMenu_DrawAwardsMedals(ui, p, awardNum + 1);

    let played = &mut p.playedSound[awardNum as usize];
    if *played == 0 {
        *played = qtrue;
        trap_S_StartLocalSound(trap_S_RegisterSound(ui_medalSounds[earned as usize], false), CHAN_ANNOUNCER as c_int);
    }
}

/*
=================
UI_SPPostgameMenu_MenuDrawScoreLine
=================
*/
fn UI_SPPostgameMenu_MenuDrawScoreLine(ui: &mut Ui, p: &postgameMenuInfo_t, mut n: c_int, y: c_int) {
    let mut name = [0 as c_char; 64];
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];

    if n > p.numClients.wrapping_add(1) {
        n = n.wrapping_sub(p.numClients.wrapping_add(2));
    }

    if n >= p.numClients {
        return;
    }

    let mut rank = p.ranks[n as usize];
    if rank & RANK_TIED_FLAG != 0 {
        UI_DrawString(ui, 640 - 31 * SMALLCHAR_WIDTH, y, c"(tie)", UI_LEFT | UI_SMALLFONT, &color_white);
        rank &= !RANK_TIED_FLAG;
    }
    trap_GetConfigString(CS_PLAYERS.wrapping_add(p.clientNums[n as usize]), &mut info);
    Q_strncpyz(&mut name, &Info_ValueForKey(&cstr(&info), c"n"));
    Q_CleanStr(&mut name);

    UI_DrawString(
        ui,
        640 - 25 * SMALLCHAR_WIDTH,
        y,
        &va!(c"#%i: %-16s %2i", rank.wrapping_add(1), cstr(&name), p.scores[n as usize]),
        UI_LEFT | UI_SMALLFONT,
        &color_white,
    );
}

/*
=================
UI_SPPostgameMenu_MenuDraw
=================
*/
fn UI_SPPostgameMenu_MenuDraw(ui: &mut Ui, m: &mut dyn MenuItems) {
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];
    let p = m.state::<postgameMenuInfo_t>();

    trap_GetConfigString(CS_SYSTEMINFO, &mut info);
    let serverId = atoi(&Info_ValueForKey(&cstr(&info), c"sv_serverid"));
    if serverId != p.serverId {
        UI_PopMenu(ui);
        return;
    }

    // phase 1
    if p.numClients > 2 {
        UI_DrawProportionalString(ui, 510, 480 - 64 - PROP_HEIGHT, &cstr(&p.placeNames[2]), UI_CENTER, &color_white);
    }
    UI_DrawProportionalString(ui, 130, 480 - 64 - PROP_HEIGHT, &cstr(&p.placeNames[1]), UI_CENTER, &color_white);
    UI_DrawProportionalString(ui, 320, 480 - 64 - 2 * PROP_HEIGHT, &cstr(&p.placeNames[0]), UI_CENTER, &color_white);

    if p.phase == 1 {
        let timer = ui.uis.realtime.wrapping_sub(p.starttime);

        if timer >= 1000 && p.winnerSound != 0 {
            trap_S_StartLocalSound(p.winnerSound, CHAN_ANNOUNCER as c_int);
            p.winnerSound = 0;
        }

        if timer < 5000 {
            return;
        }
        p.phase = 2;
        p.starttime = ui.uis.realtime;
    }

    // phase 2
    if p.phase == 2 {
        let timer = ui.uis.realtime.wrapping_sub(p.starttime);
        if timer >= p.numAwards.wrapping_mul(AWARD_PRESENTATION_TIME) {
            if timer < 5000 {
                return;
            }

            p.phase = 3;
            p.starttime = ui.uis.realtime;
        } else {
            UI_SPPostgameMenu_DrawAwardsPresentation(ui, p, timer);
        }
    }

    // phase 3
    if p.phase == 3 {
        if ui.uis.demoversion != 0 {
            if p.won == 1 && UI_ShowTierVideo(8) != 0 {
                trap_Cvar_Set(c"nextmap", c"");
                trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"disconnect; cinematic demoEnd.RoQ\n");
                return;
            }
        } else if p.won > -1 && UI_ShowTierVideo(p.won.wrapping_add(1)) != 0 {
            if p.won == p.lastTier {
                trap_Cvar_Set(c"nextmap", c"");
                trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"disconnect; cinematic end.RoQ\n");
                return;
            }

            trap_Cvar_SetValue(c"ui_spSelection", p.won.wrapping_mul(ARENAS_PER_TIER) as f32);
            trap_Cvar_Set(c"nextmap", c"levelselect");
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, &va!(c"disconnect; cinematic tier%i.RoQ\n", p.won.wrapping_add(1)));
            return;
        }

        p.item_again.generic.flags &= !QMF_INACTIVE;
        p.item_next.generic.flags &= !QMF_INACTIVE;
        p.item_menu.generic.flags &= !QMF_INACTIVE;

        UI_SPPostgameMenu_DrawAwardsMedals(ui, p, p.numAwards);

        Menu_Draw(ui, m);
    }

    // draw the scoreboard
    if trap_Cvar_VariableValue(c"ui_spScoreboard") == 0.0 {
        return;
    }

    let p = m.state::<postgameMenuInfo_t>();
    let timer = ui.uis.realtime.wrapping_sub(p.scoreboardtime);
    let n = if p.numClients <= 3 { 0 } else { c_rem(timer / 1500, p.numClients.wrapping_add(2)) };

    UI_SPPostgameMenu_MenuDrawScoreLine(ui, p, n, 0);
    UI_SPPostgameMenu_MenuDrawScoreLine(ui, p, n.wrapping_add(1), SMALLCHAR_HEIGHT);
    UI_SPPostgameMenu_MenuDrawScoreLine(ui, p, n.wrapping_add(2), 2 * SMALLCHAR_HEIGHT);
}

/*
=================
UI_SPPostgameMenu_Cache
=================
*/
pub fn UI_SPPostgameMenu_Cache() {
    let buildscript: qboolean = c_ftoi(trap_Cvar_VariableValue(c"com_buildscript")) as qboolean;

    trap_R_RegisterShaderNoMip(ART_MENU0);
    trap_R_RegisterShaderNoMip(ART_MENU1);
    trap_R_RegisterShaderNoMip(ART_REPLAY0);
    trap_R_RegisterShaderNoMip(ART_REPLAY1);
    trap_R_RegisterShaderNoMip(ART_NEXT0);
    trap_R_RegisterShaderNoMip(ART_NEXT1);
    for n in 0..6 {
        trap_R_RegisterShaderNoMip(ui_medalPicNames[n]);
        trap_S_RegisterSound(ui_medalSounds[n], false);
    }

    if buildscript != 0 {
        trap_S_RegisterSound(c"music/loss.wav", false);
        trap_S_RegisterSound(c"music/win.wav", false);
        trap_S_RegisterSound(c"sound/player/announce/youwin.wav", false);
    }
}

/*
=================
UI_SPPostgameMenu_Init
=================
*/
fn UI_SPPostgameMenu_Init(ui: &mut Ui, p: &mut postgameMenuInfo_t) {
    p.menu.wrapAround = qtrue;
    p.menu.key = Some(UI_SPPostgameMenu_MenuKey);
    p.menu.draw = Some(UI_SPPostgameMenu_MenuDraw);
    p.ignoreKeysTime = ui.uis.realtime.wrapping_add(1500);

    UI_SPPostgameMenu_Cache();

    p.item_menu.generic.type_ = MTYPE_BITMAP;
    p.item_menu.generic.name = ItemStr::Static(ART_MENU0);
    p.item_menu.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS | QMF_INACTIVE;
    p.item_menu.generic.x = 0;
    p.item_menu.generic.y = 480 - 64;
    p.item_menu.generic.callback = Some(UI_SPPostgameMenu_MenuEvent);
    p.item_menu.generic.id = ID_MENU;
    p.item_menu.width = 128;
    p.item_menu.height = 64;
    p.item_menu.focuspic = Some(ART_MENU1);

    p.item_again.generic.type_ = MTYPE_BITMAP;
    p.item_again.generic.name = ItemStr::Static(ART_REPLAY0);
    p.item_again.generic.flags = QMF_CENTER_JUSTIFY | QMF_PULSEIFFOCUS | QMF_INACTIVE;
    p.item_again.generic.x = 320;
    p.item_again.generic.y = 480 - 64;
    p.item_again.generic.callback = Some(UI_SPPostgameMenu_AgainEvent);
    p.item_again.generic.id = ID_AGAIN;
    p.item_again.width = 128;
    p.item_again.height = 64;
    p.item_again.focuspic = Some(ART_REPLAY1);

    p.item_next.generic.type_ = MTYPE_BITMAP;
    p.item_next.generic.name = ItemStr::Static(ART_NEXT0);
    p.item_next.generic.flags = QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS | QMF_INACTIVE;
    p.item_next.generic.x = 640;
    p.item_next.generic.y = 480 - 64;
    p.item_next.generic.callback = Some(UI_SPPostgameMenu_NextEvent);
    p.item_next.generic.id = ID_NEXT;
    p.item_next.width = 128;
    p.item_next.height = 64;
    p.item_next.focuspic = Some(ART_NEXT1);

    Menu_AddItem(p, postgameMenuInfo_t::item_menu);
    Menu_AddItem(p, postgameMenuInfo_t::item_again);
    Menu_AddItem(p, postgameMenuInfo_t::item_next);
}

fn Prepname(p: &mut postgameMenuInfo_t, index: c_int) {
    let mut name = [0 as c_char; 64];
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];

    trap_GetConfigString(CS_PLAYERS.wrapping_add(p.clientNums[index as usize]), &mut info);
    Q_strncpyz(&mut name, &Info_ValueForKey(&cstr(&info), c"n"));
    Q_CleanStr(&mut name);
    let mut len = cstr(&name).to_bytes().len();

    while len != 0 && UI_ProportionalStringWidth(&cstr(&name)) > 256 {
        len -= 1;
        name[len] = 0;
    }

    Q_strncpyz(&mut p.placeNames[index as usize], &cstr(&name));
}

/*
=================
UI_SPPostgameMenu_f
=================
*/
pub fn UI_SPPostgameMenu_f(ui: &mut Ui) {
    let mut awardValues = [0 as c_int; 6];
    let mut map = [0 as c_char; MAX_QPATH as usize];
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];
    let mut arenainfo = [0 as c_char; MAX_INFO_VALUE as usize];

    let mut postgameMenuInfo_box: Box<postgameMenuInfo_t> = Box::new(q3zero::zeroed());
    let p = &mut *postgameMenuInfo_box;

    trap_GetConfigString(CS_SYSTEMINFO, &mut info);
    p.serverId = atoi(&Info_ValueForKey(&cstr(&info), c"sv_serverid"));

    trap_GetConfigString(CS_SERVERINFO, &mut info);
    Q_strncpyz(&mut map, &Info_ValueForKey(&cstr(&info), c"mapname"));
    let Some(arena) = UI_GetArenaInfoByMap(ui, &cstr(&map)) else {
        // the C built the menu in its static: a postgame menu on the
        // stack is left as far as this got
        ui.try_with_menu::<postgameMenuInfo_t, _>(|_, live| *live = *p);
        return;
    };
    Q_strncpyz(&mut arenainfo, &arena);

    p.level = atoi(&Info_ValueForKey(&cstr(&arenainfo), c"num"));

    p.numClients = atoi(&UI_Argv(1));
    let playerClientNum = atoi(&UI_Argv(2));
    let mut playerGameRank = 8; // in case they ended game as a spectator

    if p.numClients > MAX_SCOREBOARD_CLIENTS {
        p.numClients = MAX_SCOREBOARD_CLIENTS;
    }

    for n in 0..p.numClients {
        let i = n as usize;
        p.clientNums[i] = atoi(&UI_Argv(8 + n * 3 + 1));
        p.ranks[i] = atoi(&UI_Argv(8 + n * 3 + 2));
        p.scores[i] = atoi(&UI_Argv(8 + n * 3 + 3));

        if p.clientNums[i] == playerClientNum {
            playerGameRank = (p.ranks[i] & !RANK_TIED_FLAG).wrapping_add(1);
        }
    }

    UI_SetBestScore(p.level, playerGameRank);

    // process award stats and prepare presentation data
    awardValues[AWARD_ACCURACY as usize] = atoi(&UI_Argv(3));
    awardValues[AWARD_IMPRESSIVE as usize] = atoi(&UI_Argv(4));
    awardValues[AWARD_EXCELLENT as usize] = atoi(&UI_Argv(5));
    awardValues[AWARD_GAUNTLET as usize] = atoi(&UI_Argv(6));
    awardValues[AWARD_FRAGS as usize] = atoi(&UI_Argv(7));
    awardValues[AWARD_PERFECT as usize] = atoi(&UI_Argv(8));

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
        p.won = UI_TierCompleted(ui, p.level);
    } else {
        p.won = -1;
    }

    p.starttime = ui.uis.realtime;
    p.scoreboardtime = ui.uis.realtime;

    trap_Key_SetCatcher(KEYCATCH_UI);
    ui.clear_menus();

    UI_SPPostgameMenu_Init(ui, p);
    UI_PushMenu(ui, Menu::from(postgameMenuInfo_box));

    ui.with_menu::<postgameMenuInfo_t, _>(|ui, p| {
        if playerGameRank == 1 {
            Menu_SetCursorToItem(ui, p, postgameMenuInfo_t::item_next);
        } else {
            Menu_SetCursorToItem(ui, p, postgameMenuInfo_t::item_again);
        }

        Prepname(p, 0);
        Prepname(p, 1);
        Prepname(p, 2);

        if playerGameRank != 1 {
            p.winnerSound =
                trap_S_RegisterSound(&va!(c"sound/player/announce/%s_wins.wav", cstr(&p.placeNames[0])), false);
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"music music/loss\n");
        } else {
            p.winnerSound = trap_S_RegisterSound(c"sound/player/announce/youwin.wav", false);
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"music music/win\n");
        }

        p.phase = 1;

        p.lastTier = UI_GetNumSPTiers(ui);
        if UI_GetSpecialArenaInfo(ui, c"final").is_some() {
            p.lastTier += 1;
        }
    });
}
