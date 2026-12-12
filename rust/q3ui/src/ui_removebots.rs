//! ui_removebots.c: the remove bots menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_BACKGROUND: &CStr = c"menu/art/addbotframe";
const ART_BACK0: &CStr = c"menu/art/back_0";
const ART_BACK1: &CStr = c"menu/art/back_1";
const ART_DELETE0: &CStr = c"menu/art/delete_0";
const ART_DELETE1: &CStr = c"menu/art/delete_1";
const ART_ARROWS: &CStr = c"menu/art/arrows_vert_0";
const ART_ARROWUP: &CStr = c"menu/art/arrows_vert_top";
const ART_ARROWDOWN: &CStr = c"menu/art/arrows_vert_bot";

const ID_UP: c_int = 10;
const ID_DOWN: c_int = 11;
const ID_DELETE: c_int = 12;
const ID_BACK: c_int = 13;
const ID_BOTNAME0: c_int = 20;

#[derive(Copy, Clone)]
pub struct removeBotsMenuInfo_t {
    pub menu: menuframework_s,
    banner: menutext_s,
    background: menubitmap_s,
    arrows: menubitmap_s,
    up: menubitmap_s,
    down: menubitmap_s,
    bots: [menutext_s; 7],
    delete: menubitmap_s,
    back: menubitmap_s,
    numBots: c_int,
    baseBotNum: c_int,
    selectedBotNum: c_int,
    botnames: [[c_char; 32]; 7],
    botClientNums: [c_int; MAX_BOTS as usize],
}
q3zero::zeroable!(removeBotsMenuInfo_t);
menu_items! { removeBotsMenuInfo_t { banner: Text, background: Bitmap, arrows: Bitmap, up: Bitmap, down: Bitmap, bots: [Text], delete: Bitmap, back: Bitmap }
    /// ItemStr::Buf(0, n): the name of bot n
    fn buf(&self, _a: u16, b: u16) -> CString {
        cstr(&self.botnames[b as usize])
    }
}

/*
=================
UI_RemoveBotsMenu_SetBotNames
=================
*/
fn UI_RemoveBotsMenu_SetBotNames(r: &mut removeBotsMenuInfo_t) {
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];

    let mut n = 0;
    while n < 7 && r.baseBotNum + n < r.numBots {
        trap_GetConfigString(
            CS_PLAYERS as c_int + r.botClientNums[(r.baseBotNum + n) as usize],
            &mut info[..MAX_INFO_STRING as usize],
        );
        Q_strncpyz(&mut r.botnames[n as usize], &Info_ValueForKey(&cstr(&info), c"n"));
        Q_CleanStr(&mut r.botnames[n as usize]);
        n += 1;
    }
}

/*
=================
UI_RemoveBotsMenu_DeleteEvent
=================
*/
fn UI_RemoveBotsMenu_DeleteEvent(_ui: &mut Ui, m: &mut dyn MenuItems, _id: ItemId, event: c_int) {
    let r = m.state::<removeBotsMenuInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    trap_Cmd_ExecuteText(
        EXEC_APPEND as c_int,
        &va!(c"clientkick %i\n", r.botClientNums[(r.baseBotNum + r.selectedBotNum) as usize],),
    );
}

/*
=================
UI_RemoveBotsMenu_BotEvent
=================
*/
fn UI_RemoveBotsMenu_BotEvent(_ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, event: c_int) {
    let r = m.state::<removeBotsMenuInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    r.bots[r.selectedBotNum as usize].color = Some(&color_orange);
    r.selectedBotNum = r.item(id).common().id - ID_BOTNAME0;
    r.bots[r.selectedBotNum as usize].color = Some(&color_white);
}

/*
=================
UI_RemoveAddBotsMenu_BackEvent
=================
*/
fn UI_RemoveBotsMenu_BackEvent(ui: &mut Ui, _m: &mut dyn MenuItems, _id: ItemId, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }
    UI_PopMenu(ui);
}

/*
=================
UI_RemoveBotsMenu_UpEvent
=================
*/
fn UI_RemoveBotsMenu_UpEvent(_ui: &mut Ui, m: &mut dyn MenuItems, _id: ItemId, event: c_int) {
    let removeBotsMenuInfo = m.state::<removeBotsMenuInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    if removeBotsMenuInfo.baseBotNum > 0 {
        removeBotsMenuInfo.baseBotNum -= 1;
        UI_RemoveBotsMenu_SetBotNames(removeBotsMenuInfo);
    }
}

/*
=================
UI_RemoveBotsMenu_DownEvent
=================
*/
fn UI_RemoveBotsMenu_DownEvent(_ui: &mut Ui, m: &mut dyn MenuItems, _id: ItemId, event: c_int) {
    let removeBotsMenuInfo = m.state::<removeBotsMenuInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    if removeBotsMenuInfo.baseBotNum + 7 < removeBotsMenuInfo.numBots {
        removeBotsMenuInfo.baseBotNum += 1;
        UI_RemoveBotsMenu_SetBotNames(removeBotsMenuInfo);
    }
}

/*
=================
UI_RemoveBotsMenu_GetBots
=================
*/
fn UI_RemoveBotsMenu_GetBots(r: &mut removeBotsMenuInfo_t) {
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];

    trap_GetConfigString(CS_SERVERINFO as c_int, &mut info);
    let numPlayers = atoi(&Info_ValueForKey(&cstr(&info), c"sv_maxclients"));
    r.numBots = 0;

    let mut n = 0;
    while n < numPlayers {
        trap_GetConfigString((CS_PLAYERS as c_int).wrapping_add(n), &mut info[..MAX_INFO_STRING as usize]);

        let isBot = atoi(&Info_ValueForKey(&cstr(&info), c"skill"));
        if isBot == 0 {
            n += 1;
            continue;
        }

        // Unbounded in C: sv_maxclients past MAX_BOTS bots overran the array. Here the surplus are dropped.
        if (r.numBots as usize) < r.botClientNums.len() {
            r.botClientNums[r.numBots as usize] = n;
            r.numBots += 1;
        }
        n += 1;
    }
}

/*
=================
UI_RemoveBots_Cache
=================
*/
pub fn UI_RemoveBots_Cache(_ui: &mut Ui) {
    trap_R_RegisterShaderNoMip(ART_BACKGROUND);
    trap_R_RegisterShaderNoMip(ART_BACK0);
    trap_R_RegisterShaderNoMip(ART_BACK1);
    trap_R_RegisterShaderNoMip(ART_DELETE0);
    trap_R_RegisterShaderNoMip(ART_DELETE1);
}

/*
=================
UI_RemoveBotsMenu_Init
=================
*/
fn UI_RemoveBotsMenu_Init(ui: &mut Ui) -> Box<removeBotsMenuInfo_t> {
    let mut removeBotsMenuInfo: Box<removeBotsMenuInfo_t> = Box::new(q3zero::zeroed());
    let r = &mut *removeBotsMenuInfo;
    r.menu.fullscreen = qfalse;
    r.menu.wrapAround = qtrue;

    UI_RemoveBots_Cache(ui);

    UI_RemoveBotsMenu_GetBots(r);
    UI_RemoveBotsMenu_SetBotNames(r);
    let count = if r.numBots < 7 { r.numBots } else { 7 };

    r.banner.generic.type_ = MTYPE_BTEXT;
    r.banner.generic.x = 320;
    r.banner.generic.y = 16;
    r.banner.string = ItemStr::Static(c"REMOVE BOTS");
    r.banner.color = Some(&color_white);
    r.banner.style = UI_CENTER;

    r.background.generic.type_ = MTYPE_BITMAP;
    r.background.generic.name = ItemStr::Static(ART_BACKGROUND);
    r.background.generic.flags = QMF_INACTIVE;
    r.background.generic.x = 320 - 233;
    r.background.generic.y = 240 - 166;
    r.background.width = 466;
    r.background.height = 332;

    r.arrows.generic.type_ = MTYPE_BITMAP;
    r.arrows.generic.name = ItemStr::Static(ART_ARROWS);
    r.arrows.generic.flags = QMF_INACTIVE;
    r.arrows.generic.x = 200;
    r.arrows.generic.y = 128;
    r.arrows.width = 64;
    r.arrows.height = 128;

    r.up.generic.type_ = MTYPE_BITMAP;
    r.up.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    r.up.generic.x = 200;
    r.up.generic.y = 128;
    r.up.generic.id = ID_UP;
    r.up.generic.callback = Some(UI_RemoveBotsMenu_UpEvent);
    r.up.width = 64;
    r.up.height = 64;
    r.up.focuspic = Some(ART_ARROWUP);

    r.down.generic.type_ = MTYPE_BITMAP;
    r.down.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    r.down.generic.x = 200;
    r.down.generic.y = 128 + 64;
    r.down.generic.id = ID_DOWN;
    r.down.generic.callback = Some(UI_RemoveBotsMenu_DownEvent);
    r.down.width = 64;
    r.down.height = 64;
    r.down.focuspic = Some(ART_ARROWDOWN);

    let mut y = 120;
    for n in 0..count {
        let b = &mut r.bots[n as usize];
        b.generic.type_ = MTYPE_PTEXT;
        b.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
        b.generic.id = ID_BOTNAME0 + n;
        b.generic.x = 320 - 56;
        b.generic.y = y;
        b.generic.callback = Some(UI_RemoveBotsMenu_BotEvent);
        b.string = ItemStr::Buf(0, n as u16);
        b.color = Some(&color_orange);
        b.style = UI_LEFT | UI_SMALLFONT;
        y += 20;
    }

    r.delete.generic.type_ = MTYPE_BITMAP;
    r.delete.generic.name = ItemStr::Static(ART_DELETE0);
    r.delete.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    r.delete.generic.id = ID_DELETE;
    r.delete.generic.callback = Some(UI_RemoveBotsMenu_DeleteEvent);
    r.delete.generic.x = 320 + 128 - 128;
    r.delete.generic.y = 256 + 128 - 64;
    r.delete.width = 128;
    r.delete.height = 64;
    r.delete.focuspic = Some(ART_DELETE1);

    r.back.generic.type_ = MTYPE_BITMAP;
    r.back.generic.name = ItemStr::Static(ART_BACK0);
    r.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    r.back.generic.id = ID_BACK;
    r.back.generic.callback = Some(UI_RemoveBotsMenu_BackEvent);
    r.back.generic.x = 320 - 128;
    r.back.generic.y = 256 + 128 - 64;
    r.back.width = 128;
    r.back.height = 64;
    r.back.focuspic = Some(ART_BACK1);

    Menu_AddItem(r, removeBotsMenuInfo_t::background);
    Menu_AddItem(r, removeBotsMenuInfo_t::banner);
    Menu_AddItem(r, removeBotsMenuInfo_t::arrows);
    Menu_AddItem(r, removeBotsMenuInfo_t::up);
    Menu_AddItem(r, removeBotsMenuInfo_t::down);
    for n in 0..count {
        Menu_AddItem(r, removeBotsMenuInfo_t::bots.at(n as usize));
    }
    Menu_AddItem(r, removeBotsMenuInfo_t::delete);
    Menu_AddItem(r, removeBotsMenuInfo_t::back);

    r.baseBotNum = 0;
    r.selectedBotNum = 0;
    r.bots[0].color = Some(&color_white);

    removeBotsMenuInfo
}

/*
=================
UI_RemoveBotsMenu
=================
*/
pub fn UI_RemoveBotsMenu(ui: &mut Ui) {
    let removeBotsMenuInfo = UI_RemoveBotsMenu_Init(ui);
    UI_PushMenu(ui, Menu::from(removeBotsMenuInfo));
}
