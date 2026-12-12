//! ui_teamorders.c: the team orders menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_FRAME: &CStr = c"menu/art/addbotframe";
const ART_BACK0: &CStr = c"menu/art/back_0";
const ART_BACK1: &CStr = c"menu/art/back_1";

const ID_LIST_BOTS: c_int = 10;
const ID_LIST_CTF_ORDERS: c_int = 11;
const ID_LIST_TEAM_ORDERS: c_int = 12;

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
    botNames: [[c_char; 16]; 9],
}
q3zero::zeroable!(teamOrdersMenuInfo_t);
menu_items! { teamOrdersMenuInfo_t { banner: Text, frame: Bitmap, list: List, back: Bitmap }
    /// the list's names when it lists the bots: ItemNames::Buf(0)
    fn name(&self, _a: u16, i: usize) -> CString {
        cstr(&self.botNames[i])
    }
}

const NUM_CTF_ORDERS: c_int = 7;
static ctfOrders: &[&CStr] = &[
    c"I Am the Leader",
    c"Defend the Base",
    c"Follow Me",
    c"Get Enemy Flag",
    c"Camp Here",
    c"Report",
    c"I Relinquish Command",
];
static ctfMessages: &[&CStr] = &[
    c"i am the leader",
    c"%s defend the base",
    c"%s follow me",
    c"%s get enemy flag",
    c"%s camp here",
    c"%s report",
    c"i stop being the leader",
];

const NUM_TEAM_ORDERS: c_int = 6;
static teamOrders: &[&CStr] =
    &[c"I Am the Leader", c"Follow Me", c"Roam", c"Camp Here", c"Report", c"I Relinquish Command"];
static teamMessages: &[&CStr] = &[
    c"i am the leader",
    c"%s follow me",
    c"%s roam",
    c"%s camp here",
    c"%s report",
    c"i stop being the leader",
];

/*
===============
UI_TeamOrdersMenu_BackEvent
===============
*/
fn UI_TeamOrdersMenu_BackEvent(ui: &mut Ui, _m: &mut dyn MenuItems, _item: ItemId, event: c_int) {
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
fn UI_TeamOrdersMenu_SetList(t: &mut teamOrdersMenuInfo_t, id: c_int) {
    match id {
        ID_LIST_CTF_ORDERS => {
            t.list.generic.id = id;
            t.list.numitems = NUM_CTF_ORDERS;
            t.list.itemnames = ItemNames::Static(ctfOrders);
        }
        ID_LIST_TEAM_ORDERS => {
            t.list.generic.id = id;
            t.list.numitems = NUM_TEAM_ORDERS;
            t.list.itemnames = ItemNames::Static(teamOrders);
        }
        // default: ID_LIST_BOTS
        _ => {
            t.list.generic.id = id;
            t.list.numitems = t.numBots;
            t.list.itemnames = ItemNames::Buf(0);
        }
    }

    t.list.generic.bottom = t.list.generic.top + t.list.numitems * PROP_HEIGHT;
}

/*
=================
UI_TeamOrdersMenu_Key
=================
*/
pub fn UI_TeamOrdersMenu_Key(ui: &mut Ui, m: &mut dyn MenuItems, key: c_int) -> sfxHandle_t {
    if Menu_ItemAtCursor(m.frame()) != Some(teamOrdersMenuInfo_t::list) {
        return Menu_DefaultKey(ui, m, key);
    }
    let l = &mut m.state::<teamOrdersMenuInfo_t>().list;

    match key as keyNum_t {
        K_MOUSE1 => {
            let x = l.generic.left;
            let y = l.generic.top;
            if UI_CursorInRect(ui, x, y, l.generic.right - x, l.generic.bottom - y) != 0 {
                let index = (ui.uis.cursory - y) / PROP_HEIGHT;
                l.oldvalue = l.curvalue;
                l.curvalue = index;

                if let Some(cb) = l.generic.callback {
                    cb(ui, m, teamOrdersMenuInfo_t::list, QM_ACTIVATED);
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

    Menu_DefaultKey(ui, m, key)
}

/*
=================
UI_TeamOrdersMenu_ListDraw
=================
*/
fn UI_TeamOrdersMenu_ListDraw(ui: &mut Ui, m: &mut dyn MenuItems, self_: ItemId) {
    let l = *m.item(self_).list();

    let hasfocus = m.frame().cursor == l.generic.menuPosition;

    let x = 320; //l->generic.x;
    let mut y = l.generic.y;
    for i in 0..l.numitems {
        let mut style = UI_LEFT | UI_SMALLFONT | UI_CENTER;
        let color;
        if i == l.curvalue {
            color = &color_yellow;
            if hasfocus {
                style |= UI_PULSE;
            }
        } else {
            color = &color_orange;
        }

        UI_DrawProportionalString(ui, x, y, &m.item_name(l.itemnames, i as usize), style, color);
        y += PROP_HEIGHT;
    }
}

/*
===============
UI_TeamOrdersMenu_ListEvent
===============
*/
fn UI_TeamOrdersMenu_ListEvent(ui: &mut Ui, m: &mut dyn MenuItems, item: ItemId, event: c_int) {
    let t = m.state::<teamOrdersMenuInfo_t>();
    let mut message = [0 as c_char; 256];

    if event != QM_ACTIVATED {
        return;
    }

    let id = t.item(item).list().generic.id;
    let selection = t.item(item).list().curvalue;

    if id == ID_LIST_BOTS {
        t.selectedBot = selection;
        if t.gametype == GT_CTF as c_int {
            UI_TeamOrdersMenu_SetList(t, ID_LIST_CTF_ORDERS);
        } else {
            UI_TeamOrdersMenu_SetList(t, ID_LIST_TEAM_ORDERS);
        }
        return;
    }

    // a click on the bottom edge selects one past the list, and one past
    // the bots: the C reads past the tables there, here the format and the
    // name are empty
    let name = t.botNames.get(t.selectedBot as usize).copied().unwrap_or([0; 16]);
    let messages = if id == ID_LIST_CTF_ORDERS { ctfMessages } else { teamMessages };
    let fmt = messages.get(selection as usize).copied().unwrap_or(c"");
    com_sprintf!(&mut message, fmt, name);

    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, &va!(c"say_team \"%s\"\n", message));
    UI_PopMenu(ui);
}

/// the first character of a string (the C's `*s`)
fn first_char(s: &CStr) -> c_char {
    s.to_bytes_with_nul()[0] as c_char
}

/*
===============
UI_TeamOrdersMenu_BuildBotList
===============
*/
fn UI_TeamOrdersMenu_BuildBotList(t: &mut teamOrdersMenuInfo_t) {
    let mut cs: uiClientState_t = q3zero::zeroed();
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];

    trap_GetClientState(&mut cs);

    Q_strncpyz(&mut t.botNames[0], c"Everyone");
    t.numBots = 1;

    trap_GetConfigString(CS_SERVERINFO as c_int, &mut info);
    let numPlayers = atoi(&Info_ValueForKey(&cstr(&info), c"sv_maxclients"));
    t.gametype = atoi(&Info_ValueForKey(&cstr(&info), c"g_gametype"));

    let mut n: c_int = 0;
    while n < numPlayers && t.numBots < 9 {
        trap_GetConfigString((CS_PLAYERS as c_int).wrapping_add(n), &mut info[..MAX_INFO_STRING as usize]);

        // reset every pass, as id's C does: no bot's team byte equals it
        let mut playerTeam = TEAM_SPECTATOR as c_char; // bk001204 = possible uninit use

        if n == cs.clientNum {
            playerTeam = first_char(&Info_ValueForKey(&cstr(&info), c"t"));
            let _ = playerTeam;
            n += 1;
            continue;
        }

        let isBot = atoi(&Info_ValueForKey(&cstr(&info), c"skill"));
        if isBot == 0 {
            n += 1;
            continue;
        }

        let botTeam = first_char(&Info_ValueForKey(&cstr(&info), c"t"));
        if botTeam != playerTeam {
            n += 1;
            continue;
        }

        let nb = t.numBots as usize;
        Q_strncpyz(&mut t.botNames[nb], &Info_ValueForKey(&cstr(&info), c"n"));
        Q_CleanStr(&mut t.botNames[nb]);

        t.numBots += 1;
        n += 1;
    }
}

/*
===============
UI_TeamOrdersMenu_Init
===============
*/
fn UI_TeamOrdersMenu_Init(ui: &mut Ui) -> Box<teamOrdersMenuInfo_t> {
    UI_TeamOrdersMenu_Cache(ui);

    let mut teamOrdersMenuInfo: Box<teamOrdersMenuInfo_t> = Box::new(q3zero::zeroed());
    let t = &mut *teamOrdersMenuInfo;
    t.menu.fullscreen = qfalse;
    t.menu.key = Some(UI_TeamOrdersMenu_Key);

    UI_TeamOrdersMenu_BuildBotList(t);

    t.banner.generic.type_ = MTYPE_BTEXT;
    t.banner.generic.x = 320;
    t.banner.generic.y = 16;
    t.banner.string = ItemStr::Static(c"TEAM ORDERS");
    t.banner.color = Some(&color_white);
    t.banner.style = UI_CENTER;

    t.frame.generic.type_ = MTYPE_BITMAP;
    t.frame.generic.flags = QMF_INACTIVE;
    t.frame.generic.name = ItemStr::Static(ART_FRAME);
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
    t.back.generic.name = ItemStr::Static(ART_BACK0);
    t.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    t.back.generic.callback = Some(UI_TeamOrdersMenu_BackEvent);
    t.back.generic.x = 0;
    t.back.generic.y = 480 - 64;
    t.back.width = 128;
    t.back.height = 64;
    t.back.focuspic = Some(ART_BACK1);

    Menu_AddItem(t, teamOrdersMenuInfo_t::banner);
    Menu_AddItem(t, teamOrdersMenuInfo_t::frame);
    Menu_AddItem(t, teamOrdersMenuInfo_t::list);
    Menu_AddItem(t, teamOrdersMenuInfo_t::back);

    t.list.generic.left = 220;
    t.list.generic.top = t.list.generic.y;
    t.list.generic.right = 420;
    UI_TeamOrdersMenu_SetList(t, ID_LIST_BOTS);

    teamOrdersMenuInfo
}

/*
=================
UI_TeamOrdersMenu_Cache
=================
*/
pub fn UI_TeamOrdersMenu_Cache(_ui: &mut Ui) {
    trap_R_RegisterShaderNoMip(ART_FRAME);
    trap_R_RegisterShaderNoMip(ART_BACK0);
    trap_R_RegisterShaderNoMip(ART_BACK1);
}

/*
===============
UI_TeamOrdersMenu
===============
*/
pub fn UI_TeamOrdersMenu(ui: &mut Ui) {
    let teamOrdersMenuInfo = UI_TeamOrdersMenu_Init(ui);
    UI_PushMenu(ui, Menu::from(teamOrdersMenuInfo));
}

/*
===============
UI_TeamOrdersMenu_f
===============
*/
pub fn UI_TeamOrdersMenu_f(ui: &mut Ui) {
    let mut cs: uiClientState_t = q3zero::zeroed();
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];

    // make sure it's a team game
    trap_GetConfigString(CS_SERVERINFO as c_int, &mut info);
    // the C sets its static's gametype (the init sets it again): only a
    // team orders menu on the stack sees it
    let gametype = atoi(&Info_ValueForKey(&cstr(&info), c"g_gametype"));
    ui.try_with_menu::<teamOrdersMenuInfo_t, _>(|_, t| t.gametype = gametype);
    if gametype < GT_TEAM as c_int {
        return;
    }

    // not available to spectators
    trap_GetClientState(&mut cs);
    trap_GetConfigString((CS_PLAYERS as c_int).wrapping_add(cs.clientNum), &mut info[..MAX_INFO_STRING as usize]);
    let team = atoi(&Info_ValueForKey(&cstr(&info), c"t"));
    if team == TEAM_SPECTATOR as c_int {
        return;
    }

    UI_TeamOrdersMenu(ui);
}
