//! ui_splevel.c: the single player level select menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_LEVELFRAME_FOCUS: *const c_char = c!("menu/art/maps_select");
const ART_LEVELFRAME_SELECTED: *const c_char = c!("menu/art/maps_selected");
const ART_ARROW: *const c_char = c!("menu/art/narrow_0");
const ART_ARROW_FOCUS: *const c_char = c!("menu/art/narrow_1");
const ART_MAP_UNKNOWN: *const c_char = c!("menu/art/unknownmap");
const ART_MAP_COMPLETE1: *const c_char = c!("menu/art/level_complete1");
const ART_MAP_COMPLETE2: *const c_char = c!("menu/art/level_complete2");
const ART_MAP_COMPLETE3: *const c_char = c!("menu/art/level_complete3");
const ART_MAP_COMPLETE4: *const c_char = c!("menu/art/level_complete4");
const ART_MAP_COMPLETE5: *const c_char = c!("menu/art/level_complete5");
const ART_BACK0: *const c_char = c!("menu/art/back_0");
const ART_BACK1: *const c_char = c!("menu/art/back_1");
const ART_FIGHT0: *const c_char = c!("menu/art/fight_0");
const ART_FIGHT1: *const c_char = c!("menu/art/fight_1");
const ART_RESET0: *const c_char = c!("menu/art/reset_0");
const ART_RESET1: *const c_char = c!("menu/art/reset_1");
const ART_CUSTOM0: *const c_char = c!("menu/art/skirmish_0");
const ART_CUSTOM1: *const c_char = c!("menu/art/skirmish_1");

const ID_LEFTARROW: c_int = 10;
const ID_PICTURE0: c_int = 11;
const ID_RIGHTARROW: c_int = 15;
const ID_PLAYERPIC: c_int = 16;
const ID_AWARD1: c_int = 17;
const ID_BACK: c_int = 23;
const ID_RESET: c_int = 24;
const ID_CUSTOM: c_int = 25;
const ID_NEXT: c_int = 26;

const PLAYER_Y: c_int = 314;
const AWARDS_Y: c_int = PLAYER_Y + 26;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct levelMenuInfo_t {
    pub menu: menuframework_s,
    item_banner: menutext_s,
    item_leftarrow: menubitmap_s,
    item_maps: [menubitmap_s; 4],
    item_rightarrow: menubitmap_s,
    item_player: menubitmap_s,
    item_awards: [menubitmap_s; 6],
    item_back: menubitmap_s,
    item_reset: menubitmap_s,
    item_custom: menubitmap_s,
    item_next: menubitmap_s,
    item_null: menubitmap_s,

    reinit: qboolean,

    selectedArenaInfo: *const c_char,
    numMaps: c_int,
    levelPicNames: [[c_char; MAX_QPATH as usize]; 4],
    levelNames: [[c_char; 16]; 4],
    levelScores: [c_int; 4],
    levelScoresSkill: [c_int; 4],
    levelSelectedPic: qhandle_t,
    levelFocusPic: qhandle_t,
    levelCompletePic: [qhandle_t; 5],

    playerModel: [c_char; MAX_QPATH as usize],
    playerPicName: [c_char; MAX_QPATH as usize],
    awardLevels: [c_int; 6],
    awardSounds: [sfxHandle_t; 6],

    numBots: c_int,
    botPics: [qhandle_t; 7],
    botNames: [[c_char; 10]; 7],
}

/// The level menu's tiers and selection, kept between visits
pub struct SpLevel {
    selectedArenaSet: c_int,
    selectedArena: c_int,
    currentSet: c_int,
    currentGame: c_int,
    trainingTier: c_int,
    finalTier: c_int,
    minTier: c_int,
    maxTier: c_int,
}

impl SpLevel {
    pub const fn new() -> SpLevel {
        SpLevel {
            selectedArenaSet: 0,
            selectedArena: 0,
            currentSet: 0,
            currentGame: 0,
            trainingTier: 0,
            finalTier: 0,
            minTier: 0,
            maxTier: 0,
        }
    }
}

/*
=================
PlayerIcon
=================
*/
unsafe fn PlayerIcon(modelAndSkin: *const c_char, iconName: *mut c_char, iconNameMaxSize: c_int) {
    let mut model = [0 as c_char; MAX_QPATH as usize];

    Q_strncpyz(model.as_mut_ptr(), modelAndSkin, model.len() as c_int);
    let mut skin: *const c_char = Q_strrchr(model.as_ptr(), b'/' as c_int);
    if !skin.is_null() {
        *(skin as *mut c_char) = 0;
        skin = skin.add(1);
    } else {
        skin = c!("default");
    }

    com_sprintf!(iconName, iconNameMaxSize, c!("models/players/%s/icon_%s.tga"), model.as_ptr(), skin);

    if trap_R_RegisterShaderNoMip(cstr_ptr(iconName)) == 0 && Q_stricmp(skin, c!("default")) != 0 {
        com_sprintf!(iconName, iconNameMaxSize, c!("models/players/%s/icon_default.tga"), model.as_ptr());
    }
}

/*
=================
PlayerIconhandle
=================
*/
unsafe fn PlayerIconHandle(modelAndSkin: *const c_char) -> qhandle_t {
    let mut iconName = [0 as c_char; MAX_QPATH as usize];

    PlayerIcon(modelAndSkin, iconName.as_mut_ptr(), iconName.len() as c_int);
    trap_R_RegisterShaderNoMip(cstr(&iconName))
}

/*
=================
UI_SPLevelMenu_SetBots
=================
*/
unsafe fn UI_SPLevelMenu_SetBots(ui: &mut Ui, levelMenuInfo: *mut levelMenuInfo_t) {
    let mut bots = [0 as c_char; MAX_INFO_STRING as usize];
    let l = &mut *addr_of_mut!((*levelMenuInfo));

    l.numBots = 0;
    if ui.sp.selectedArenaSet > ui.sp.currentSet {
        return;
    }

    Q_strncpyz(bots.as_mut_ptr(), Info_ValueForKey(l.selectedArenaInfo, c!("bots")), bots.len() as c_int);

    let mut p = bots.as_mut_ptr();
    while *p != 0 && l.numBots < 7 {
        //skip spaces
        while *p != 0 && *p == b' ' as c_char {
            p = p.add(1);
        }
        // (the C tests the pointer here, never null)

        // mark start of bot name
        let bot = p;

        // skip until space of null
        while *p != 0 && *p != b' ' as c_char {
            p = p.add(1);
        }
        if *p != 0 {
            *p = 0;
            p = p.add(1);
        }

        let nb = l.numBots as usize;
        let botInfo = UI_GetBotInfoByName(ui, bot);
        if !botInfo.is_null() {
            l.botPics[nb] = PlayerIconHandle(Info_ValueForKey(botInfo, c!("model")));
            Q_strncpyz(l.botNames[nb].as_mut_ptr(), Info_ValueForKey(botInfo, c!("name")), 10);
        } else {
            l.botPics[nb] = 0;
            Q_strncpyz(l.botNames[nb].as_mut_ptr(), bot, 10);
        }
        Q_CleanStr(l.botNames[nb].as_mut_ptr());
        l.numBots += 1;
    }
}

/*
=================
UI_SPLevelMenu_SetMenuItems
=================
*/
unsafe fn UI_SPLevelMenu_SetMenuArena(
    ui: &mut Ui,
    levelMenuInfo: *mut levelMenuInfo_t,
    n: c_int,
    level: c_int,
    arenaInfo: *const c_char,
) {
    let mut map = [0 as c_char; MAX_QPATH as usize];
    let l = &mut *addr_of_mut!((*levelMenuInfo));
    let n = n as usize;

    Q_strncpyz(map.as_mut_ptr(), Info_ValueForKey(arenaInfo, c!("map")), map.len() as c_int);

    Q_strncpyz(l.levelNames[n].as_mut_ptr(), map.as_ptr(), 16);
    Q_strupr(l.levelNames[n].as_mut_ptr());

    UI_GetBestScore(ui, level, &mut l.levelScores[n], &mut l.levelScoresSkill[n]);
    if l.levelScores[n] > 8 {
        l.levelScores[n] = 8;
    }

    strcpy(l.levelPicNames[n].as_mut_ptr(), va!(c!("levelshots/%s.tga"), map.as_ptr()));
    if trap_R_RegisterShaderNoMip(cstr(&l.levelPicNames[n])) == 0 {
        strcpy(l.levelPicNames[n].as_mut_ptr(), ART_MAP_UNKNOWN);
    }
    l.item_maps[n].shader = 0;
    if ui.sp.selectedArenaSet > ui.sp.currentSet {
        l.item_maps[n].generic.flags |= QMF_GRAYED;
    } else {
        l.item_maps[n].generic.flags &= !QMF_GRAYED;
    }

    l.item_maps[n].generic.flags &= !QMF_INACTIVE;
}

/// A special tier (training, final): one map, in the middle.
unsafe fn UI_SPLevelMenu_SetSpecial(ui: &mut Ui, levelMenuInfo: *mut levelMenuInfo_t, tag: *const c_char) {
    let l = &mut *addr_of_mut!((*levelMenuInfo));

    let arenaInfo = UI_GetSpecialArenaInfo(ui, tag);
    let level = atoi(Info_ValueForKey(arenaInfo, c!("num")));
    UI_SPLevelMenu_SetMenuArena(ui, levelMenuInfo, 0, level, arenaInfo);
    l.selectedArenaInfo = arenaInfo;

    l.item_maps[0].generic.x = 256;
    Bitmap_Init(&mut l.item_maps[0]);
    l.item_maps[0].generic.bottom += 32;
    l.numMaps = 1;

    l.item_maps[1].generic.flags |= QMF_INACTIVE;
    l.item_maps[2].generic.flags |= QMF_INACTIVE;
    l.item_maps[3].generic.flags |= QMF_INACTIVE;
    l.levelPicNames[1][0] = 0;
    l.levelPicNames[2][0] = 0;
    l.levelPicNames[3][0] = 0;
    l.item_maps[1].shader = 0;
    l.item_maps[2].shader = 0;
    l.item_maps[3].shader = 0;
}

unsafe fn UI_SPLevelMenu_SetMenuItems(ui: &mut Ui, levelMenuInfo: *mut levelMenuInfo_t) {
    let l = &mut *addr_of_mut!((*levelMenuInfo));

    if ui.sp.selectedArenaSet > ui.sp.currentSet {
        ui.sp.selectedArena = -1;
    } else if ui.sp.selectedArena == -1 {
        ui.sp.selectedArena = 0;
    }

    if ui.sp.selectedArenaSet == ui.sp.trainingTier || ui.sp.selectedArenaSet == ui.sp.finalTier {
        ui.sp.selectedArena = 0;
    }

    if ui.sp.selectedArena != -1 {
        trap_Cvar_SetValue(
            c"ui_spSelection",
            ui.sp.selectedArenaSet.wrapping_mul(ARENAS_PER_TIER).wrapping_add(ui.sp.selectedArena) as f32,
        );
    }

    if ui.sp.selectedArenaSet == ui.sp.trainingTier {
        UI_SPLevelMenu_SetSpecial(ui, levelMenuInfo, c!("training"));
    } else if ui.sp.selectedArenaSet == ui.sp.finalTier {
        UI_SPLevelMenu_SetSpecial(ui, levelMenuInfo, c!("final"));
    } else {
        l.item_maps[0].generic.x = 46;
        Bitmap_Init(&mut l.item_maps[0]);
        l.item_maps[0].generic.bottom += 18;
        l.numMaps = 4;

        for n in 0..4 {
            let level = ui.sp.selectedArenaSet.wrapping_mul(ARENAS_PER_TIER).wrapping_add(n);
            let arenaInfo = UI_GetArenaInfoByNumber(ui, level);
            UI_SPLevelMenu_SetMenuArena(ui, levelMenuInfo, n, level, arenaInfo);
        }

        if ui.sp.selectedArena != -1 {
            l.selectedArenaInfo = UI_GetArenaInfoByNumber(
                ui,
                ui.sp.selectedArenaSet.wrapping_mul(ARENAS_PER_TIER).wrapping_add(ui.sp.selectedArena),
            );
        }
    }

    // enable/disable arrows when they are valid/invalid
    if ui.sp.selectedArenaSet == ui.sp.minTier {
        l.item_leftarrow.generic.flags |= QMF_INACTIVE | QMF_HIDDEN;
    } else {
        l.item_leftarrow.generic.flags &= !(QMF_INACTIVE | QMF_HIDDEN);
    }

    if ui.sp.selectedArenaSet == ui.sp.maxTier {
        l.item_rightarrow.generic.flags |= QMF_INACTIVE | QMF_HIDDEN;
    } else {
        l.item_rightarrow.generic.flags &= !(QMF_INACTIVE | QMF_HIDDEN);
    }

    UI_SPLevelMenu_SetBots(ui, levelMenuInfo);
}

/*
=================
UI_SPLevelMenu_ResetEvent
=================
*/
unsafe fn UI_SPLevelMenu_ResetDraw(ui: &mut Ui) {
    let y = color_yellow.as_ptr().cast_mut();
    UI_DrawProportionalString(
        ui,
        SCREEN_WIDTH / 2,
        356 + PROP_HEIGHT * 0,
        c!("WARNING: This resets all of the"),
        UI_CENTER | UI_SMALLFONT,
        y,
    );
    UI_DrawProportionalString(
        ui,
        SCREEN_WIDTH / 2,
        356 + PROP_HEIGHT * 1,
        c!("single player game variables."),
        UI_CENTER | UI_SMALLFONT,
        y,
    );
    UI_DrawProportionalString(
        ui,
        SCREEN_WIDTH / 2,
        356 + PROP_HEIGHT * 2,
        c!("Do this only if you want to"),
        UI_CENTER | UI_SMALLFONT,
        y,
    );
    UI_DrawProportionalString(
        ui,
        SCREEN_WIDTH / 2,
        356 + PROP_HEIGHT * 3,
        c!("start over from the beginning."),
        UI_CENTER | UI_SMALLFONT,
        y,
    );
}

unsafe fn UI_SPLevelMenu_ResetAction(ui: &mut Ui, result: qboolean) {
    if result == 0 {
        return;
    }

    // clear game variables
    UI_NewGame();
    trap_Cvar_SetValue(c"ui_spSelection", -4.0);

    // make the level select menu re-initialize
    UI_PopMenu(ui);
    UI_SPLevelMenu(ui);
}

unsafe fn UI_SPLevelMenu_ResetEvent(ui: &mut Ui, _ptr: *mut c_void, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }

    UI_ConfirmMenu(ui, c!("RESET GAME?"), Some(UI_SPLevelMenu_ResetDraw), Some(UI_SPLevelMenu_ResetAction));
}

/*
=================
UI_SPLevelMenu_LevelEvent
=================
*/
unsafe fn UI_SPLevelMenu_LevelEvent(ui: &mut Ui, ptr: *mut c_void, notification: c_int) {
    let levelMenuInfo: *mut levelMenuInfo_t = ui.menu::<levelMenuInfo_t>();
    if notification != QM_ACTIVATED {
        return;
    }

    if ui.sp.selectedArenaSet == ui.sp.trainingTier || ui.sp.selectedArenaSet == ui.sp.finalTier {
        return;
    }

    ui.sp.selectedArena = (*(ptr as *mut menucommon_s)).id - ID_PICTURE0;
    (*levelMenuInfo).selectedArenaInfo = UI_GetArenaInfoByNumber(
        ui,
        ui.sp.selectedArenaSet.wrapping_mul(ARENAS_PER_TIER).wrapping_add(ui.sp.selectedArena),
    );
    UI_SPLevelMenu_SetBots(ui, levelMenuInfo);

    trap_Cvar_SetValue(
        c"ui_spSelection",
        ui.sp.selectedArenaSet.wrapping_mul(ARENAS_PER_TIER).wrapping_add(ui.sp.selectedArena) as f32,
    );
}

/*
=================
UI_SPLevelMenu_LeftArrowEvent
=================
*/
unsafe fn UI_SPLevelMenu_LeftArrowEvent(ui: &mut Ui, _ptr: *mut c_void, notification: c_int) {
    let levelMenuInfo: *mut levelMenuInfo_t = ui.menu::<levelMenuInfo_t>();
    if notification != QM_ACTIVATED {
        return;
    }

    if ui.sp.selectedArenaSet == ui.sp.minTier {
        return;
    }

    ui.sp.selectedArenaSet = ui.sp.selectedArenaSet.wrapping_sub(1);
    UI_SPLevelMenu_SetMenuItems(ui, levelMenuInfo);
}

/*
=================
UI_SPLevelMenu_RightArrowEvent
=================
*/
unsafe fn UI_SPLevelMenu_RightArrowEvent(ui: &mut Ui, _ptr: *mut c_void, notification: c_int) {
    let levelMenuInfo: *mut levelMenuInfo_t = ui.menu::<levelMenuInfo_t>();
    if notification != QM_ACTIVATED {
        return;
    }

    if ui.sp.selectedArenaSet == ui.sp.maxTier {
        return;
    }

    ui.sp.selectedArenaSet = ui.sp.selectedArenaSet.wrapping_add(1);
    UI_SPLevelMenu_SetMenuItems(ui, levelMenuInfo);
}

/*
=================
UI_SPLevelMenu_PlayerEvent
=================
*/
unsafe fn UI_SPLevelMenu_PlayerEvent(ui: &mut Ui, _ptr: *mut c_void, notification: c_int) {
    if notification != QM_ACTIVATED {
        return;
    }

    UI_PlayerSettingsMenu(ui);
}

/*
=================
UI_SPLevelMenu_AwardEvent
=================
*/
unsafe fn UI_SPLevelMenu_AwardEvent(ui: &mut Ui, ptr: *mut c_void, notification: c_int) {
    let levelMenuInfo: *mut levelMenuInfo_t = ui.menu::<levelMenuInfo_t>();
    if notification != QM_ACTIVATED {
        return;
    }

    let n = (*(ptr as *mut menucommon_s)).id - ID_AWARD1;
    trap_S_StartLocalSound((*levelMenuInfo).awardSounds[n as usize], CHAN_ANNOUNCER as c_int);
}

/*
=================
UI_SPLevelMenu_NextEvent
=================
*/
unsafe fn UI_SPLevelMenu_NextEvent(ui: &mut Ui, _ptr: *mut c_void, notification: c_int) {
    let levelMenuInfo: *mut levelMenuInfo_t = ui.menu::<levelMenuInfo_t>();
    if notification != QM_ACTIVATED {
        return;
    }

    if ui.sp.selectedArenaSet > ui.sp.currentSet {
        return;
    }

    if ui.sp.selectedArena == -1 {
        ui.sp.selectedArena = 0;
    }

    UI_SPSkillMenu(ui, (*levelMenuInfo).selectedArenaInfo);
}

/*
=================
UI_SPLevelMenu_BackEvent
=================
*/
fn UI_SPLevelMenu_BackEvent(ui: &mut Ui, _ptr: *mut c_void, notification: c_int) {
    if notification != QM_ACTIVATED {
        return;
    }

    if ui.sp.selectedArena == -1 {
        ui.sp.selectedArena = 0;
    }

    UI_PopMenu(ui);
}

/*
=================
UI_SPLevelMenu_CustomEvent
=================
*/
unsafe fn UI_SPLevelMenu_CustomEvent(ui: &mut Ui, _ptr: *mut c_void, notification: c_int) {
    if notification != QM_ACTIVATED {
        return;
    }

    UI_StartServerMenu(ui, qfalse);
}

/// The x of the count-th award: alternately right and left of the player.
fn award_x(count: c_int) -> c_int {
    if count & 1 != 0 {
        224 - (count - 1) / 2 * (48 + 16)
    } else {
        368 + count / 2 * (48 + 16)
    }
}

/*
=================
UI_SPLevelMenu_MenuDraw
=================
*/
unsafe fn UI_SPLevelMenu_MenuDraw(ui: &mut Ui) {
    let levelMenuInfo: *mut levelMenuInfo_t = ui.menu::<levelMenuInfo_t>();
    let mut color: vec4_t;
    let mut buf = [0 as c_char; MAX_INFO_VALUE as usize];
    let mut string = [0 as c_char; 64];
    let l = &mut *addr_of_mut!((*levelMenuInfo));

    if l.reinit != 0 {
        UI_PopMenu(ui);
        UI_SPLevelMenu(ui);
        return;
    }

    // draw player name
    trap_Cvar_VariableStringBuffer(c"name", &mut string[..32]);
    Q_CleanStr(string.as_mut_ptr());
    UI_DrawProportionalString(
        ui,
        320,
        PLAYER_Y,
        string.as_ptr(),
        UI_CENTER | UI_SMALLFONT,
        color_orange.as_ptr().cast_mut(),
    );

    // check for model changes
    trap_Cvar_VariableStringBuffer(c"model", &mut buf);
    if Q_stricmp(buf.as_ptr(), l.playerModel.as_ptr()) != 0 {
        Q_strncpyz(l.playerModel.as_mut_ptr(), buf.as_ptr(), l.playerModel.len() as c_int);
        PlayerIcon(l.playerModel.as_ptr(), l.playerPicName.as_mut_ptr(), l.playerPicName.len() as c_int);
        l.item_player.shader = 0;
    }

    // standard menu drawing
    Menu_Draw(ui, &mut l.menu);

    // draw player award levels
    let mut y = AWARDS_Y;
    let mut i = 0;
    for n in 0..6 {
        let level = l.awardLevels[n];
        if level > 0 {
            let x = award_x(i);
            i += 1;

            if level == 1 {
                continue;
            }

            if level >= 1000000 {
                com_sprintf!(string.as_mut_ptr(), string.len() as c_int, c!("%im"), level / 1000000);
            } else if level >= 1000 {
                com_sprintf!(string.as_mut_ptr(), string.len() as c_int, c!("%ik"), level / 1000);
            } else {
                com_sprintf!(string.as_mut_ptr(), string.len() as c_int, c!("%i"), level);
            }

            UI_DrawString(ui, x + 24, y + 48, string.as_ptr(), UI_CENTER, color_yellow.as_ptr().cast_mut());
        }
    }

    UI_DrawProportionalString(
        ui,
        18,
        38,
        va!(c!("Tier %i"), ui.sp.selectedArenaSet.wrapping_add(1)),
        UI_LEFT | UI_SMALLFONT,
        color_orange.as_ptr().cast_mut(),
    );

    for n in 0..l.numMaps as usize {
        let x = l.item_maps[n].generic.x;
        let y = l.item_maps[n].generic.y;
        UI_FillRect(ui, x as f32, (y + 96) as f32, 128.0, 18.0, color_black.as_ptr());
    }

    if ui.sp.selectedArenaSet > ui.sp.currentSet {
        UI_DrawProportionalString(
            ui,
            320,
            216,
            c!("ACCESS DENIED"),
            UI_CENTER | UI_BIGFONT,
            color_red.as_ptr().cast_mut(),
        );
        return;
    }

    // show levelshots for levels of current tier
    color = color_white; // Vector4Copy
    color[3] = (0.5 + 0.5 * ((ui.uis.realtime / PULSE_DIVISOR) as f64).sin()) as f32;
    for n in 0..l.numMaps {
        let nu = n as usize;
        let x = l.item_maps[nu].generic.x;
        let y = l.item_maps[nu].generic.y;

        UI_DrawString(
            ui,
            x + 64,
            y + 96,
            l.levelNames[nu].as_ptr(),
            UI_CENTER | UI_SMALLFONT,
            color_orange.as_ptr().cast_mut(),
        );

        if l.levelScores[nu] == 1 {
            UI_DrawHandlePic(
                ui,
                x as f32,
                y as f32,
                128.0,
                96.0,
                *l.levelCompletePic.as_ptr().offset(l.levelScoresSkill[nu] as isize - 1),
            );
        }

        let at_cursor = Menu_ItemAtCursor(&mut l.menu) == addr_of_mut!(l.item_maps[nu]) as *mut c_void;
        if n == ui.sp.selectedArena {
            if at_cursor {
                trap_R_SetColor(Some(&color));
            }
            UI_DrawHandlePic(ui, (x - 1) as f32, (y - 1) as f32, 130.0, (130 - 14) as f32, l.levelSelectedPic);
            trap_R_SetColor(None);
        } else if at_cursor {
            trap_R_SetColor(Some(&color));
            UI_DrawHandlePic(ui, (x - 31) as f32, (y - 30) as f32, 256.0, (256 - 27) as f32, l.levelFocusPic);
            trap_R_SetColor(None);
        }
    }

    // show map name and long name of selected level
    y = 192;
    Q_strncpyz(buf.as_mut_ptr(), Info_ValueForKey(l.selectedArenaInfo, c!("map")), 20);
    Q_strupr(buf.as_mut_ptr());
    com_sprintf!(
        string.as_mut_ptr(),
        string.len() as c_int,
        c!("%s: %s"),
        buf.as_ptr(),
        Info_ValueForKey(l.selectedArenaInfo, c!("longname")),
    );
    UI_DrawProportionalString(ui, 320, y, string.as_ptr(), UI_CENTER | UI_SMALLFONT, color_orange.as_ptr().cast_mut());

    //	fraglimit = atoi( Info_ValueForKey( levelMenuInfo.selectedArenaInfo, "fraglimit" ) );
    //	UI_DrawString( 18, 212, va("Frags %i", fraglimit) , UI_LEFT|UI_SMALLFONT, color_orange );

    // draw bot opponents
    y += 24;
    let pad = (7 - l.numBots) * (64 + 26) / 2;
    for n in 0..l.numBots {
        let x = 18 + pad + (64 + 26) * n;
        let nu = n as usize;
        if l.botPics[nu] != 0 {
            UI_DrawHandlePic(ui, x as f32, y as f32, 64.0, 64.0, l.botPics[nu]);
        } else {
            UI_FillRect(ui, x as f32, y as f32, 64.0, 64.0, color_black.as_ptr());
            UI_DrawProportionalString(ui, x + 22, y + 18, c!("?"), UI_BIGFONT, color_orange.as_ptr().cast_mut());
        }
        UI_DrawString(ui, x, y + 64, l.botNames[nu].as_ptr(), UI_SMALLFONT | UI_LEFT, color_orange.as_ptr().cast_mut());
    }
}

/*
=================
UI_SPLevelMenu_Cache
=================
*/
pub unsafe fn UI_SPLevelMenu_Cache(levelMenuInfo: *mut levelMenuInfo_t) {
    let l = &mut *addr_of_mut!((*levelMenuInfo));

    trap_R_RegisterShaderNoMip(cstr_ptr(ART_LEVELFRAME_FOCUS));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_LEVELFRAME_SELECTED));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_ARROW));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_ARROW_FOCUS));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_MAP_UNKNOWN));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_MAP_COMPLETE1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_MAP_COMPLETE2));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_MAP_COMPLETE3));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_MAP_COMPLETE4));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_MAP_COMPLETE5));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FIGHT0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FIGHT1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_RESET0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_RESET1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_CUSTOM0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_CUSTOM1));

    for n in 0..6 {
        trap_R_RegisterShaderNoMip(cstr_ptr(ui_medalPicNames[n]));
        l.awardSounds[n] = trap_S_RegisterSound(cstr_ptr(ui_medalSounds[n]), false);
    }

    l.levelSelectedPic = trap_R_RegisterShaderNoMip(cstr_ptr(ART_LEVELFRAME_SELECTED));
    l.levelFocusPic = trap_R_RegisterShaderNoMip(cstr_ptr(ART_LEVELFRAME_FOCUS));
    l.levelCompletePic[0] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_MAP_COMPLETE1));
    l.levelCompletePic[1] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_MAP_COMPLETE2));
    l.levelCompletePic[2] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_MAP_COMPLETE3));
    l.levelCompletePic[3] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_MAP_COMPLETE4));
    l.levelCompletePic[4] = trap_R_RegisterShaderNoMip(cstr_ptr(ART_MAP_COMPLETE5));
}

/*
=================
UI_SPLevelMenu_Init
=================
*/
unsafe fn UI_SPLevelMenu_Init(ui: &mut Ui) -> Box<levelMenuInfo_t> {
    let mut buf = [0 as c_char; MAX_QPATH as usize];

    let skill = c_ftoi(trap_Cvar_VariableValue(c"g_spSkill"));
    if !(1..=5).contains(&skill) {
        trap_Cvar_Set(c"g_spSkill", c"2");
    }

    let mut levelMenuInfo_box: Box<levelMenuInfo_t> = Box::<levelMenuInfo_t>::new_zeroed().assume_init();
    let levelMenuInfo: *mut levelMenuInfo_t = &mut *levelMenuInfo_box;
    let l = &mut *addr_of_mut!((*levelMenuInfo));
    l.menu.fullscreen = qtrue;
    l.menu.wrapAround = qtrue;
    l.menu.draw = Some(UI_SPLevelMenu_MenuDraw);

    UI_SPLevelMenu_Cache(levelMenuInfo);

    l.item_banner.generic.type_ = MTYPE_BTEXT;
    l.item_banner.generic.x = 320;
    l.item_banner.generic.y = 16;
    l.item_banner.string = c!("CHOOSE LEVEL") as *mut c_char;
    l.item_banner.color = color_red.as_ptr().cast_mut();
    l.item_banner.style = UI_CENTER;

    l.item_leftarrow.generic.type_ = MTYPE_BITMAP;
    l.item_leftarrow.generic.name = ART_ARROW as *mut c_char;
    l.item_leftarrow.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    l.item_leftarrow.generic.x = 18;
    l.item_leftarrow.generic.y = 64;
    l.item_leftarrow.generic.callback = Some(UI_SPLevelMenu_LeftArrowEvent);
    l.item_leftarrow.generic.id = ID_LEFTARROW;
    l.item_leftarrow.width = 16;
    l.item_leftarrow.height = 114;
    l.item_leftarrow.focuspic = ART_ARROW_FOCUS as *mut c_char;

    for (n, x) in [46, 186, 326, 466].into_iter().enumerate() {
        let m = &mut l.item_maps[n];
        m.generic.type_ = MTYPE_BITMAP;
        m.generic.name = l.levelPicNames[n].as_mut_ptr();
        m.generic.flags = QMF_LEFT_JUSTIFY;
        m.generic.x = x;
        m.generic.y = 64;
        m.generic.id = ID_PICTURE0 + n as c_int;
        m.generic.callback = Some(UI_SPLevelMenu_LevelEvent);
        m.width = 128;
        m.height = 96;
    }

    l.item_rightarrow.generic.type_ = MTYPE_BITMAP;
    l.item_rightarrow.generic.name = ART_ARROW as *mut c_char;
    l.item_rightarrow.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    l.item_rightarrow.generic.x = 606;
    l.item_rightarrow.generic.y = 64;
    l.item_rightarrow.generic.callback = Some(UI_SPLevelMenu_RightArrowEvent);
    l.item_rightarrow.generic.id = ID_RIGHTARROW;
    l.item_rightarrow.width = -16;
    l.item_rightarrow.height = 114;
    l.item_rightarrow.focuspic = ART_ARROW_FOCUS as *mut c_char;

    trap_Cvar_VariableStringBuffer(c"model", &mut l.playerModel);
    PlayerIcon(l.playerModel.as_ptr(), l.playerPicName.as_mut_ptr(), l.playerPicName.len() as c_int);
    l.item_player.generic.type_ = MTYPE_BITMAP;
    l.item_player.generic.name = l.playerPicName.as_mut_ptr();
    l.item_player.generic.flags = QMF_LEFT_JUSTIFY | QMF_MOUSEONLY;
    l.item_player.generic.x = 288;
    l.item_player.generic.y = AWARDS_Y;
    l.item_player.generic.id = ID_PLAYERPIC;
    l.item_player.generic.callback = Some(UI_SPLevelMenu_PlayerEvent);
    l.item_player.width = 64;
    l.item_player.height = 64;

    for n in 0..6 {
        l.awardLevels[n] = UI_GetAwardLevel(n as c_int);
    }
    l.awardLevels[AWARD_FRAGS as usize] = 100i32.wrapping_mul(l.awardLevels[AWARD_FRAGS as usize] / 100);

    let y = AWARDS_Y;
    let mut count = 0;
    for n in 0..6 {
        if l.awardLevels[n] != 0 {
            let x = award_x(count);
            let a = &mut l.item_awards[count as usize];
            a.generic.type_ = MTYPE_BITMAP;
            a.generic.name = ui_medalPicNames[n];
            a.generic.flags = QMF_LEFT_JUSTIFY | QMF_SILENT | QMF_MOUSEONLY;
            a.generic.x = x;
            a.generic.y = y;
            a.generic.id = ID_AWARD1 + n as c_int;
            a.generic.callback = Some(UI_SPLevelMenu_AwardEvent);
            a.width = 48;
            a.height = 48;
            count += 1;
        }
    }

    l.item_back.generic.type_ = MTYPE_BITMAP;
    l.item_back.generic.name = ART_BACK0 as *mut c_char;
    l.item_back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    l.item_back.generic.x = 0;
    l.item_back.generic.y = 480 - 64;
    l.item_back.generic.callback = Some(UI_SPLevelMenu_BackEvent);
    l.item_back.generic.id = ID_BACK;
    l.item_back.width = 128;
    l.item_back.height = 64;
    l.item_back.focuspic = ART_BACK1 as *mut c_char;

    l.item_reset.generic.type_ = MTYPE_BITMAP;
    l.item_reset.generic.name = ART_RESET0 as *mut c_char;
    l.item_reset.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    l.item_reset.generic.x = 170;
    l.item_reset.generic.y = 480 - 64;
    l.item_reset.generic.callback = Some(UI_SPLevelMenu_ResetEvent);
    l.item_reset.generic.id = ID_RESET;
    l.item_reset.width = 128;
    l.item_reset.height = 64;
    l.item_reset.focuspic = ART_RESET1 as *mut c_char;

    l.item_custom.generic.type_ = MTYPE_BITMAP;
    l.item_custom.generic.name = ART_CUSTOM0 as *mut c_char;
    l.item_custom.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    l.item_custom.generic.x = 342;
    l.item_custom.generic.y = 480 - 64;
    l.item_custom.generic.callback = Some(UI_SPLevelMenu_CustomEvent);
    l.item_custom.generic.id = ID_CUSTOM;
    l.item_custom.width = 128;
    l.item_custom.height = 64;
    l.item_custom.focuspic = ART_CUSTOM1 as *mut c_char;

    l.item_next.generic.type_ = MTYPE_BITMAP;
    l.item_next.generic.name = ART_FIGHT0 as *mut c_char;
    l.item_next.generic.flags = QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS;
    l.item_next.generic.x = 640;
    l.item_next.generic.y = 480 - 64;
    l.item_next.generic.callback = Some(UI_SPLevelMenu_NextEvent);
    l.item_next.generic.id = ID_NEXT;
    l.item_next.width = 128;
    l.item_next.height = 64;
    l.item_next.focuspic = ART_FIGHT1 as *mut c_char;

    l.item_null.generic.type_ = MTYPE_BITMAP;
    l.item_null.generic.flags = QMF_LEFT_JUSTIFY | QMF_MOUSEONLY | QMF_SILENT;
    l.item_null.generic.x = 0;
    l.item_null.generic.y = 0;
    l.item_null.width = 640;
    l.item_null.height = 480;

    Menu_AddItem(&mut l.menu, addr_of_mut!(l.item_banner) as *mut c_void);

    Menu_AddItem(&mut l.menu, addr_of_mut!(l.item_leftarrow) as *mut c_void);
    Menu_AddItem(&mut l.menu, addr_of_mut!(l.item_maps[0]) as *mut c_void);
    Menu_AddItem(&mut l.menu, addr_of_mut!(l.item_maps[1]) as *mut c_void);
    Menu_AddItem(&mut l.menu, addr_of_mut!(l.item_maps[2]) as *mut c_void);
    Menu_AddItem(&mut l.menu, addr_of_mut!(l.item_maps[3]) as *mut c_void);
    l.item_maps[0].generic.bottom += 18;
    l.item_maps[1].generic.bottom += 18;
    l.item_maps[2].generic.bottom += 18;
    l.item_maps[3].generic.bottom += 18;
    Menu_AddItem(&mut l.menu, addr_of_mut!(l.item_rightarrow) as *mut c_void);

    Menu_AddItem(&mut l.menu, addr_of_mut!(l.item_player) as *mut c_void);

    for n in 0..count as usize {
        Menu_AddItem(&mut l.menu, addr_of_mut!(l.item_awards[n]) as *mut c_void);
    }
    Menu_AddItem(&mut l.menu, addr_of_mut!(l.item_back) as *mut c_void);
    Menu_AddItem(&mut l.menu, addr_of_mut!(l.item_reset) as *mut c_void);
    Menu_AddItem(&mut l.menu, addr_of_mut!(l.item_custom) as *mut c_void);
    Menu_AddItem(&mut l.menu, addr_of_mut!(l.item_next) as *mut c_void);
    Menu_AddItem(&mut l.menu, addr_of_mut!(l.item_null) as *mut c_void);

    trap_Cvar_VariableStringBuffer(c"ui_spSelection", &mut buf);
    if buf[0] != 0 {
        let n = atoi(buf.as_ptr());
        ui.sp.selectedArenaSet = n / ARENAS_PER_TIER;
        ui.sp.selectedArena = n % ARENAS_PER_TIER;
    } else {
        ui.sp.selectedArenaSet = ui.sp.currentSet;
        ui.sp.selectedArena = ui.sp.currentGame;
    }

    UI_SPLevelMenu_SetMenuItems(ui, levelMenuInfo);

    levelMenuInfo_box
}

/*
=================
UI_SPLevelMenu
=================
*/
pub unsafe fn UI_SPLevelMenu(ui: &mut Ui) {
    let trainingLevel;

    ui.sp.trainingTier = -1;
    let arenaInfo = UI_GetSpecialArenaInfo(ui, c!("training"));
    if !arenaInfo.is_null() {
        ui.sp.minTier = ui.sp.trainingTier;
        trainingLevel = atoi(Info_ValueForKey(arenaInfo, c!("num")));
    } else {
        ui.sp.minTier = 0;
        trainingLevel = -2;
    }

    ui.sp.finalTier = UI_GetNumSPTiers(ui);
    let arenaInfo = UI_GetSpecialArenaInfo(ui, c!("final"));
    if !arenaInfo.is_null() {
        ui.sp.maxTier = ui.sp.finalTier;
    } else {
        ui.sp.maxTier = ui.sp.finalTier - 1;
        if ui.sp.maxTier < ui.sp.minTier {
            ui.sp.maxTier = ui.sp.minTier;
        }
    }

    let mut level = UI_GetCurrentGame(ui);
    if level == -1 {
        level = UI_GetNumSPArenas(ui) - 1;
        if ui.sp.maxTier == ui.sp.finalTier {
            level += 1;
        }
    }

    if level == trainingLevel {
        ui.sp.currentSet = -1;
        ui.sp.currentGame = 0;
    } else {
        ui.sp.currentSet = level / ARENAS_PER_TIER;
        ui.sp.currentGame = level % ARENAS_PER_TIER;
    }

    let mut levelMenuInfo_box = UI_SPLevelMenu_Init(ui);
    let levelMenuInfo: *mut levelMenuInfo_t = &raw mut *levelMenuInfo_box;
    UI_PushMenu(ui, Menu::from(levelMenuInfo_box));
    Menu_SetCursorToItem(
        ui,
        addr_of_mut!((*levelMenuInfo).menu),
        addr_of_mut!((*levelMenuInfo).item_next) as *mut c_void,
    );
}

/*
=================
UI_SPLevelMenu_f
=================
*/
pub unsafe fn UI_SPLevelMenu_f(ui: &mut Ui) {
    trap_Key_SetCatcher(KEYCATCH_UI);
    ui.clear_menus();
    UI_SPLevelMenu(ui);
}

/*
=================
UI_SPLevelMenu_ReInit
=================
*/
pub unsafe fn UI_SPLevelMenu_ReInit(ui: &mut Ui) {
    // the C sets its static's flag: only a level menu on the stack reads it
    if let Some(levelMenuInfo) = ui.find_menu::<levelMenuInfo_t>() {
        (*levelMenuInfo).reinit = qtrue;
    }
}
