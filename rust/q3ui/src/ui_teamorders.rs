//! ui_teamorders.c: the team orders menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_FRAME: *const c_char = c!("menu/art/addbotframe");
const ART_BACK0: *const c_char = c!("menu/art/back_0");
const ART_BACK1: *const c_char = c!("menu/art/back_1");

const ID_LIST_BOTS: c_int = 10;
const ID_LIST_CTF_ORDERS: c_int = 11;
const ID_LIST_TEAM_ORDERS: c_int = 12;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct teamOrdersMenuInfo_t {
    pub menu: menuframework_s,
    banner: menutext_s,
    frame: menubitmap_s,
    list: menulist_s,
    back: menubitmap_s,

    gametype: c_int,
    numBots: c_int,
    selectedBot: c_int,
    bots: [*mut c_char; 9],
    botNames: [[c_char; 16]; 9],
}

const NUM_CTF_ORDERS: c_int = 7;
#[used]
static ctfOrders: Table<[*const c_char; 8]> = Table([
    c!("I Am the Leader"),
    c!("Defend the Base"),
    c!("Follow Me"),
    c!("Get Enemy Flag"),
    c!("Camp Here"),
    c!("Report"),
    c!("I Relinquish Command"),
    null(),
]);
#[used]
static ctfMessages: Table<[*const c_char; 8]> = Table([
    c!("i am the leader"),
    c!("%s defend the base"),
    c!("%s follow me"),
    c!("%s get enemy flag"),
    c!("%s camp here"),
    c!("%s report"),
    c!("i stop being the leader"),
    null(),
]);

const NUM_TEAM_ORDERS: c_int = 6;
#[used]
static teamOrders: Table<[*const c_char; 7]> = Table([
    c!("I Am the Leader"),
    c!("Follow Me"),
    c!("Roam"),
    c!("Camp Here"),
    c!("Report"),
    c!("I Relinquish Command"),
    null(),
]);
#[used]
static teamMessages: Table<[*const c_char; 7]> = Table([
    c!("i am the leader"),
    c!("%s follow me"),
    c!("%s roam"),
    c!("%s camp here"),
    c!("%s report"),
    c!("i stop being the leader"),
    null(),
]);

/*
===============
UI_TeamOrdersMenu_BackEvent
===============
*/
fn UI_TeamOrdersMenu_BackEvent(ui: &mut Ui, _ptr: *mut c_void, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }
    UI_PopMenu(ui);
}

/*
===============
UI_TeamOrdersMenu_SetList
===============
*/
unsafe fn UI_TeamOrdersMenu_SetList(teamOrdersMenuInfo: *mut teamOrdersMenuInfo_t, id: c_int) {
    let t = &mut *addr_of_mut!((*teamOrdersMenuInfo));
    match id {
        ID_LIST_CTF_ORDERS => {
            t.list.generic.id = id;
            t.list.numitems = NUM_CTF_ORDERS;
            t.list.itemnames = ctfOrders.as_ptr().cast_mut();
        }
        ID_LIST_TEAM_ORDERS => {
            t.list.generic.id = id;
            t.list.numitems = NUM_TEAM_ORDERS;
            t.list.itemnames = teamOrders.as_ptr().cast_mut();
        }
        // default: ID_LIST_BOTS
        _ => {
            t.list.generic.id = id;
            t.list.numitems = t.numBots;
            t.list.itemnames = t.bots.as_mut_ptr() as *mut *const c_char;
        }
    }

    t.list.generic.bottom = t.list.generic.top + t.list.numitems * PROP_HEIGHT;
}

/*
=================
UI_TeamOrdersMenu_Key
=================
*/
pub unsafe fn UI_TeamOrdersMenu_Key(ui: &mut Ui, key: c_int) -> sfxHandle_t {
    let teamOrdersMenuInfo: *mut teamOrdersMenuInfo_t = ui.menu::<teamOrdersMenuInfo_t>();
    let l = Menu_ItemAtCursor(addr_of_mut!((*teamOrdersMenuInfo).menu)) as *mut menulist_s;
    if l != addr_of_mut!((*teamOrdersMenuInfo).list) {
        return Menu_DefaultKey(ui, addr_of_mut!((*teamOrdersMenuInfo).menu), key);
    }
    let l = &mut *l;

    match key as keyNum_t {
        K_MOUSE1 => {
            let x = l.generic.left;
            let y = l.generic.top;
            if UI_CursorInRect(ui, x, y, l.generic.right - x, l.generic.bottom - y) != 0 {
                let index = (ui.uis.cursory - y) / PROP_HEIGHT;
                l.oldvalue = l.curvalue;
                l.curvalue = index;

                if let Some(cb) = l.generic.callback {
                    cb(ui, l as *mut menulist_s as *mut c_void, QM_ACTIVATED);
                    return ui.qm.menu_move_sound;
                }
            }
            return ui.qm.menu_null_sound;
        }

        K_KP_UPARROW | K_UPARROW => {
            l.oldvalue = l.curvalue;

            if l.curvalue == 0 {
                l.curvalue = l.numitems - 1;
            } else {
                l.curvalue -= 1;
            }
            return ui.qm.menu_move_sound;
        }

        K_KP_DOWNARROW | K_DOWNARROW => {
            l.oldvalue = l.curvalue;

            if l.curvalue == l.numitems - 1 {
                l.curvalue = 0;
            } else {
                l.curvalue += 1;
            }
            return ui.qm.menu_move_sound;
        }
        _ => {}
    }

    Menu_DefaultKey(ui, addr_of_mut!((*teamOrdersMenuInfo).menu), key)
}

/*
=================
UI_TeamOrdersMenu_ListDraw
=================
*/
unsafe fn UI_TeamOrdersMenu_ListDraw(ui: &mut Ui, self_: *mut c_void) {
    let l = &mut *(self_ as *mut menulist_s);

    let hasfocus = (*l.generic.parent).cursor == l.generic.menuPosition;

    let x = 320; //l->generic.x;
    let mut y = l.generic.y;
    for i in 0..l.numitems {
        let mut style = UI_LEFT | UI_SMALLFONT | UI_CENTER;
        let color;
        if i == l.curvalue {
            color = color_yellow.as_ptr().cast_mut();
            if hasfocus {
                style |= UI_PULSE;
            }
        } else {
            color = color_orange.as_ptr().cast_mut();
        }

        UI_DrawProportionalString(ui, x, y, *l.itemnames.offset(i as isize), style, color);
        y += PROP_HEIGHT;
    }
}

/*
===============
UI_TeamOrdersMenu_ListEvent
===============
*/
unsafe fn UI_TeamOrdersMenu_ListEvent(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let teamOrdersMenuInfo: *mut teamOrdersMenuInfo_t = ui.menu::<teamOrdersMenuInfo_t>();
    let mut message = [0 as c_char; 256];

    if event != QM_ACTIVATED {
        return;
    }

    let id = (*(ptr as *mut menulist_s)).generic.id;
    let selection = (*(ptr as *mut menulist_s)).curvalue;
    let t = &mut *addr_of_mut!((*teamOrdersMenuInfo));

    if id == ID_LIST_BOTS {
        t.selectedBot = selection;
        if t.gametype == GT_CTF as c_int {
            UI_TeamOrdersMenu_SetList(teamOrdersMenuInfo, ID_LIST_CTF_ORDERS);
        } else {
            UI_TeamOrdersMenu_SetList(teamOrdersMenuInfo, ID_LIST_TEAM_ORDERS);
        }
        return;
    }

    // a click on the bottom edge selects one past the list, as in the C
    let name = t.botNames.as_ptr().offset(t.selectedBot as isize) as *const c_char;
    if id == ID_LIST_CTF_ORDERS {
        com_sprintf!(
            message.as_mut_ptr(),
            message.len() as c_int,
            *ctfMessages.as_ptr().offset(selection as isize),
            name
        );
    } else {
        com_sprintf!(
            message.as_mut_ptr(),
            message.len() as c_int,
            *teamMessages.as_ptr().offset(selection as isize),
            name
        );
    }

    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, cstr_ptr(va!(c!("say_team \"%s\"\n"), message.as_ptr())));
    UI_PopMenu(ui);
}

/*
===============
UI_TeamOrdersMenu_BuildBotList
===============
*/
unsafe fn UI_TeamOrdersMenu_BuildBotList(teamOrdersMenuInfo: *mut teamOrdersMenuInfo_t) {
    let mut cs: uiClientState_t = std::mem::zeroed();
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];
    let t = &mut *addr_of_mut!((*teamOrdersMenuInfo));

    for n in 0..9 {
        t.bots[n] = t.botNames[n].as_mut_ptr();
    }

    trap_GetClientState(&mut cs);

    Q_strncpyz(t.botNames[0].as_mut_ptr(), c!("Everyone"), 16);
    t.numBots = 1;

    trap_GetConfigString(CS_SERVERINFO, &mut info);
    let numPlayers = atoi(Info_ValueForKey(info.as_ptr(), c!("sv_maxclients")));
    t.gametype = atoi(Info_ValueForKey(info.as_ptr(), c!("g_gametype")));

    let mut n: c_int = 0;
    while n < numPlayers && t.numBots < 9 {
        trap_GetConfigString(CS_PLAYERS.wrapping_add(n), &mut info[..MAX_INFO_STRING as usize]);

        // reset every pass, as id's C does: no bot's team byte equals it
        let mut playerTeam = TEAM_SPECTATOR as c_char; // bk001204 = possible uninit use

        if n == cs.clientNum {
            playerTeam = *Info_ValueForKey(info.as_ptr(), c!("t"));
            let _ = playerTeam;
            n += 1;
            continue;
        }

        let isBot = atoi(Info_ValueForKey(info.as_ptr(), c!("skill")));
        if isBot == 0 {
            n += 1;
            continue;
        }

        let botTeam = *Info_ValueForKey(info.as_ptr(), c!("t"));
        if botTeam != playerTeam {
            n += 1;
            continue;
        }

        let nb = t.numBots as usize;
        Q_strncpyz(t.botNames[nb].as_mut_ptr(), Info_ValueForKey(info.as_ptr(), c!("n")), 16);
        Q_CleanStr(t.botNames[nb].as_mut_ptr());

        t.numBots += 1;
        n += 1;
    }
}

/*
===============
UI_TeamOrdersMenu_Init
===============
*/
unsafe fn UI_TeamOrdersMenu_Init() -> Box<teamOrdersMenuInfo_t> {
    UI_TeamOrdersMenu_Cache();

    let mut teamOrdersMenuInfo_box: Box<teamOrdersMenuInfo_t> = Box::<teamOrdersMenuInfo_t>::new_zeroed().assume_init();
    let teamOrdersMenuInfo: *mut teamOrdersMenuInfo_t = &mut *teamOrdersMenuInfo_box;
    let t = &mut *addr_of_mut!((*teamOrdersMenuInfo));
    t.menu.fullscreen = qfalse;
    t.menu.key = Some(UI_TeamOrdersMenu_Key);

    UI_TeamOrdersMenu_BuildBotList(teamOrdersMenuInfo);

    t.banner.generic.type_ = MTYPE_BTEXT;
    t.banner.generic.x = 320;
    t.banner.generic.y = 16;
    t.banner.string = c!("TEAM ORDERS") as *mut c_char;
    t.banner.color = color_white.as_ptr().cast_mut();
    t.banner.style = UI_CENTER;

    t.frame.generic.type_ = MTYPE_BITMAP;
    t.frame.generic.flags = QMF_INACTIVE;
    t.frame.generic.name = ART_FRAME as *mut c_char;
    t.frame.generic.x = 320 - 233;
    t.frame.generic.y = 240 - 166;
    t.frame.width = 466;
    t.frame.height = 332;

    t.list.generic.type_ = MTYPE_SCROLLLIST;
    t.list.generic.flags = QMF_PULSEIFFOCUS;
    t.list.generic.ownerdraw = Some(UI_TeamOrdersMenu_ListDraw);
    t.list.generic.callback = Some(UI_TeamOrdersMenu_ListEvent);
    t.list.generic.x = 320 - 64;
    t.list.generic.y = 120;

    t.back.generic.type_ = MTYPE_BITMAP;
    t.back.generic.name = ART_BACK0 as *mut c_char;
    t.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    t.back.generic.callback = Some(UI_TeamOrdersMenu_BackEvent);
    t.back.generic.x = 0;
    t.back.generic.y = 480 - 64;
    t.back.width = 128;
    t.back.height = 64;
    t.back.focuspic = ART_BACK1 as *mut c_char;

    Menu_AddItem(&mut t.menu, addr_of_mut!(t.banner) as *mut c_void);
    Menu_AddItem(&mut t.menu, addr_of_mut!(t.frame) as *mut c_void);
    Menu_AddItem(&mut t.menu, addr_of_mut!(t.list) as *mut c_void);
    Menu_AddItem(&mut t.menu, addr_of_mut!(t.back) as *mut c_void);

    t.list.generic.left = 220;
    t.list.generic.top = t.list.generic.y;
    t.list.generic.right = 420;
    UI_TeamOrdersMenu_SetList(teamOrdersMenuInfo, ID_LIST_BOTS);

    teamOrdersMenuInfo_box
}

/*
=================
UI_TeamOrdersMenu_Cache
=================
*/
pub unsafe fn UI_TeamOrdersMenu_Cache() {
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FRAME));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK1));
}

/*
===============
UI_TeamOrdersMenu
===============
*/
pub unsafe fn UI_TeamOrdersMenu(ui: &mut Ui) {
    let teamOrdersMenuInfo_box = UI_TeamOrdersMenu_Init();
    UI_PushMenu(ui, Menu::from(teamOrdersMenuInfo_box));
}

/*
===============
UI_TeamOrdersMenu_f
===============
*/
pub unsafe fn UI_TeamOrdersMenu_f(ui: &mut Ui) {
    let mut cs: uiClientState_t = std::mem::zeroed();
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];

    // make sure it's a team game
    trap_GetConfigString(CS_SERVERINFO, &mut info);
    // the C sets its static's gametype (the init sets it again): only a
    // team orders menu on the stack sees it
    let gametype = atoi(Info_ValueForKey(info.as_ptr(), c!("g_gametype")));
    if let Some(t) = ui.find_menu::<teamOrdersMenuInfo_t>() {
        (*t).gametype = gametype;
    }
    if gametype < GT_TEAM as c_int {
        return;
    }

    // not available to spectators
    trap_GetClientState(&mut cs);
    trap_GetConfigString(CS_PLAYERS.wrapping_add(cs.clientNum), &mut info[..MAX_INFO_STRING as usize]);
    let team = atoi(Info_ValueForKey(info.as_ptr(), c!("t")));
    if team == TEAM_SPECTATOR as c_int {
        return;
    }

    UI_TeamOrdersMenu(ui);
}
