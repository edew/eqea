//! ui_removebots.c: the remove bots menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_BACKGROUND: *const c_char = c!("menu/art/addbotframe");
const ART_BACK0: *const c_char = c!("menu/art/back_0");
const ART_BACK1: *const c_char = c!("menu/art/back_1");
const ART_DELETE0: *const c_char = c!("menu/art/delete_0");
const ART_DELETE1: *const c_char = c!("menu/art/delete_1");
const ART_ARROWS: *const c_char = c!("menu/art/arrows_vert_0");
const ART_ARROWUP: *const c_char = c!("menu/art/arrows_vert_top");
const ART_ARROWDOWN: *const c_char = c!("menu/art/arrows_vert_bot");

const ID_UP: c_int = 10;
const ID_DOWN: c_int = 11;
const ID_DELETE: c_int = 12;
const ID_BACK: c_int = 13;
const ID_BOTNAME0: c_int = 20;

#[repr(C)]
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

/*
=================
UI_RemoveBotsMenu_SetBotNames
=================
*/
unsafe fn UI_RemoveBotsMenu_SetBotNames(removeBotsMenuInfo: *mut removeBotsMenuInfo_t) {
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];
    let r = &mut *addr_of_mut!((*removeBotsMenuInfo));

    let mut n = 0;
    while n < 7 && r.baseBotNum + n < r.numBots {
        trap_GetConfigString(
            CS_PLAYERS + *r.botClientNums.as_ptr().offset((r.baseBotNum + n) as isize),
            &mut info[..MAX_INFO_STRING as usize],
        );
        Q_strncpyz(r.botnames[n as usize].as_mut_ptr(), Info_ValueForKey(info.as_ptr(), c!("n")), 32);
        Q_CleanStr(r.botnames[n as usize].as_mut_ptr());
        n += 1;
    }
}

/*
=================
UI_RemoveBotsMenu_DeleteEvent
=================
*/
unsafe fn UI_RemoveBotsMenu_DeleteEvent(ui: &mut Ui, _ptr: *mut c_void, event: c_int) {
    let removeBotsMenuInfo: *mut removeBotsMenuInfo_t = ui.menu::<removeBotsMenuInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    let r = &*addr_of!((*removeBotsMenuInfo));
    trap_Cmd_ExecuteText(
        EXEC_APPEND as c_int,
        cstr_ptr(va!(
            c!("clientkick %i\n"),
            *r.botClientNums.as_ptr().offset((r.baseBotNum + r.selectedBotNum) as isize),
        )),
    );
}

/*
=================
UI_RemoveBotsMenu_BotEvent
=================
*/
unsafe fn UI_RemoveBotsMenu_BotEvent(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let removeBotsMenuInfo: *mut removeBotsMenuInfo_t = ui.menu::<removeBotsMenuInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    let r = &mut *addr_of_mut!((*removeBotsMenuInfo));
    r.bots[r.selectedBotNum as usize].color = color_orange.as_ptr().cast_mut();
    r.selectedBotNum = (*(ptr as *mut menucommon_s)).id - ID_BOTNAME0;
    r.bots[r.selectedBotNum as usize].color = color_white.as_ptr().cast_mut();
}

/*
=================
UI_RemoveAddBotsMenu_BackEvent
=================
*/
fn UI_RemoveBotsMenu_BackEvent(ui: &mut Ui, _ptr: *mut c_void, event: c_int) {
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
unsafe fn UI_RemoveBotsMenu_UpEvent(ui: &mut Ui, _ptr: *mut c_void, event: c_int) {
    let removeBotsMenuInfo: *mut removeBotsMenuInfo_t = ui.menu::<removeBotsMenuInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    if (*removeBotsMenuInfo).baseBotNum > 0 {
        (*removeBotsMenuInfo).baseBotNum -= 1;
        UI_RemoveBotsMenu_SetBotNames(removeBotsMenuInfo);
    }
}

/*
=================
UI_RemoveBotsMenu_DownEvent
=================
*/
unsafe fn UI_RemoveBotsMenu_DownEvent(ui: &mut Ui, _ptr: *mut c_void, event: c_int) {
    let removeBotsMenuInfo: *mut removeBotsMenuInfo_t = ui.menu::<removeBotsMenuInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    if (*removeBotsMenuInfo).baseBotNum + 7 < (*removeBotsMenuInfo).numBots {
        (*removeBotsMenuInfo).baseBotNum += 1;
        UI_RemoveBotsMenu_SetBotNames(removeBotsMenuInfo);
    }
}

/*
=================
UI_RemoveBotsMenu_GetBots
=================
*/
unsafe fn UI_RemoveBotsMenu_GetBots(removeBotsMenuInfo: *mut removeBotsMenuInfo_t) {
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];
    let r = &mut *addr_of_mut!((*removeBotsMenuInfo));

    trap_GetConfigString(CS_SERVERINFO, &mut info);
    let numPlayers = atoi(Info_ValueForKey(info.as_ptr(), c!("sv_maxclients")));
    r.numBots = 0;

    let mut n = 0;
    while n < numPlayers {
        trap_GetConfigString(CS_PLAYERS.wrapping_add(n), &mut info[..MAX_INFO_STRING as usize]);

        let isBot = atoi(Info_ValueForKey(info.as_ptr(), c!("skill")));
        if isBot == 0 {
            n += 1;
            continue;
        }

        // Unbounded in C too: sv_maxclients past MAX_BOTS bots overruns.
        *r.botClientNums.as_mut_ptr().offset(r.numBots as isize) = n;
        r.numBots += 1;
        n += 1;
    }
}

/*
=================
UI_RemoveBots_Cache
=================
*/
pub unsafe fn UI_RemoveBots_Cache() {
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACKGROUND));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_DELETE0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_DELETE1));
}

/*
=================
UI_RemoveBotsMenu_Init
=================
*/
unsafe fn UI_RemoveBotsMenu_Init() -> Box<removeBotsMenuInfo_t> {
    let mut removeBotsMenuInfo_box: Box<removeBotsMenuInfo_t> = Box::<removeBotsMenuInfo_t>::new_zeroed().assume_init();
    let removeBotsMenuInfo: *mut removeBotsMenuInfo_t = &mut *removeBotsMenuInfo_box;
    let r = &mut *addr_of_mut!((*removeBotsMenuInfo));
    r.menu.fullscreen = qfalse;
    r.menu.wrapAround = qtrue;

    UI_RemoveBots_Cache();

    UI_RemoveBotsMenu_GetBots(removeBotsMenuInfo);
    UI_RemoveBotsMenu_SetBotNames(removeBotsMenuInfo);
    let count = if r.numBots < 7 { r.numBots } else { 7 };

    r.banner.generic.type_ = MTYPE_BTEXT;
    r.banner.generic.x = 320;
    r.banner.generic.y = 16;
    r.banner.string = c!("REMOVE BOTS") as *mut c_char;
    r.banner.color = color_white.as_ptr().cast_mut();
    r.banner.style = UI_CENTER;

    r.background.generic.type_ = MTYPE_BITMAP;
    r.background.generic.name = ART_BACKGROUND as *mut c_char;
    r.background.generic.flags = QMF_INACTIVE;
    r.background.generic.x = 320 - 233;
    r.background.generic.y = 240 - 166;
    r.background.width = 466;
    r.background.height = 332;

    r.arrows.generic.type_ = MTYPE_BITMAP;
    r.arrows.generic.name = ART_ARROWS as *mut c_char;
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
    r.up.focuspic = ART_ARROWUP as *mut c_char;

    r.down.generic.type_ = MTYPE_BITMAP;
    r.down.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    r.down.generic.x = 200;
    r.down.generic.y = 128 + 64;
    r.down.generic.id = ID_DOWN;
    r.down.generic.callback = Some(UI_RemoveBotsMenu_DownEvent);
    r.down.width = 64;
    r.down.height = 64;
    r.down.focuspic = ART_ARROWDOWN as *mut c_char;

    let mut y = 120;
    for n in 0..count {
        let b = &mut r.bots[n as usize];
        b.generic.type_ = MTYPE_PTEXT;
        b.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
        b.generic.id = ID_BOTNAME0 + n;
        b.generic.x = 320 - 56;
        b.generic.y = y;
        b.generic.callback = Some(UI_RemoveBotsMenu_BotEvent);
        b.string = r.botnames[n as usize].as_mut_ptr();
        b.color = color_orange.as_ptr().cast_mut();
        b.style = UI_LEFT | UI_SMALLFONT;
        y += 20;
    }

    r.delete.generic.type_ = MTYPE_BITMAP;
    r.delete.generic.name = ART_DELETE0 as *mut c_char;
    r.delete.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    r.delete.generic.id = ID_DELETE;
    r.delete.generic.callback = Some(UI_RemoveBotsMenu_DeleteEvent);
    r.delete.generic.x = 320 + 128 - 128;
    r.delete.generic.y = 256 + 128 - 64;
    r.delete.width = 128;
    r.delete.height = 64;
    r.delete.focuspic = ART_DELETE1 as *mut c_char;

    r.back.generic.type_ = MTYPE_BITMAP;
    r.back.generic.name = ART_BACK0 as *mut c_char;
    r.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    r.back.generic.id = ID_BACK;
    r.back.generic.callback = Some(UI_RemoveBotsMenu_BackEvent);
    r.back.generic.x = 320 - 128;
    r.back.generic.y = 256 + 128 - 64;
    r.back.width = 128;
    r.back.height = 64;
    r.back.focuspic = ART_BACK1 as *mut c_char;

    Menu_AddItem(&mut r.menu, addr_of_mut!(r.background) as *mut c_void);
    Menu_AddItem(&mut r.menu, addr_of_mut!(r.banner) as *mut c_void);
    Menu_AddItem(&mut r.menu, addr_of_mut!(r.arrows) as *mut c_void);
    Menu_AddItem(&mut r.menu, addr_of_mut!(r.up) as *mut c_void);
    Menu_AddItem(&mut r.menu, addr_of_mut!(r.down) as *mut c_void);
    for n in 0..count {
        Menu_AddItem(&mut r.menu, addr_of_mut!(r.bots[n as usize]) as *mut c_void);
    }
    Menu_AddItem(&mut r.menu, addr_of_mut!(r.delete) as *mut c_void);
    Menu_AddItem(&mut r.menu, addr_of_mut!(r.back) as *mut c_void);

    r.baseBotNum = 0;
    r.selectedBotNum = 0;
    r.bots[0].color = color_white.as_ptr().cast_mut();

    removeBotsMenuInfo_box
}

/*
=================
UI_RemoveBotsMenu
=================
*/
pub unsafe fn UI_RemoveBotsMenu(ui: &mut Ui) {
    let removeBotsMenuInfo_box = UI_RemoveBotsMenu_Init();
    UI_PushMenu(ui, Menu::from(removeBotsMenuInfo_box));
}
