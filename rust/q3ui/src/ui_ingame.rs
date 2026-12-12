//! ui_ingame.c: the in-game menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const INGAME_FRAME: &CStr = c"menu/art/addbotframe";
//#define INGAME_FRAME					"menu/art/cut_frame"
const INGAME_MENU_VERTICAL_SPACING: c_int = 28;

const ID_TEAM: c_int = 10;
const ID_ADDBOTS: c_int = 11;
const ID_REMOVEBOTS: c_int = 12;
const ID_SETUP: c_int = 13;
const ID_SERVERINFO: c_int = 14;
const ID_LEAVEARENA: c_int = 15;
const ID_RESTART: c_int = 16;
const ID_QUIT: c_int = 17;
const ID_RESUME: c_int = 18;
const ID_TEAMORDERS: c_int = 19;

#[derive(Copy, Clone)]
pub struct ingamemenu_t {
    pub menu: menuframework_s,

    frame: menubitmap_s,
    team: menutext_s,
    setup: menutext_s,
    server: menutext_s,
    leave: menutext_s,
    restart: menutext_s,
    addbots: menutext_s,
    removebots: menutext_s,
    teamorders: menutext_s,
    quit: menutext_s,
    resume: menutext_s,
}
q3zero::zeroable!(ingamemenu_t);
menu_items! { ingamemenu_t { frame: Bitmap, team: Text, setup: Text, server: Text, leave: Text, restart: Text, addbots: Text, removebots: Text, teamorders: Text, quit: Text, resume: Text } }

/*
=================
InGame_RestartAction
=================
*/
fn InGame_RestartAction(ui: &mut Ui, result: qboolean) {
    if result == 0 {
        return;
    }

    UI_PopMenu(ui);
    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"map_restart 0\n");
}

/*
=================
InGame_QuitAction
=================
*/
fn InGame_QuitAction(ui: &mut Ui, result: qboolean) {
    if result == 0 {
        return;
    }
    UI_PopMenu(ui);
    UI_CreditMenu(ui);
}

/*
=================
InGame_Event
=================
*/
pub fn InGame_Event(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, notification: c_int) {
    if notification != QM_ACTIVATED {
        return;
    }

    match m.common(id).id {
        ID_TEAM => UI_TeamMainMenu(ui),

        ID_SETUP => UI_SetupMenu(ui),

        ID_LEAVEARENA => trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"disconnect\n"),

        ID_RESTART => UI_ConfirmMenu(ui, c"RESTART ARENA?", None, Some(InGame_RestartAction)),

        ID_QUIT => UI_ConfirmMenu(ui, c"EXIT GAME?", None, Some(InGame_QuitAction)),

        ID_SERVERINFO => UI_ServerInfoMenu(ui),

        ID_ADDBOTS => UI_AddBotsMenu(ui),

        ID_REMOVEBOTS => UI_RemoveBotsMenu(ui),

        ID_TEAMORDERS => UI_TeamOrdersMenu(ui),

        ID_RESUME => UI_PopMenu(ui),
        _ => {}
    }
}

/// One of the menu's entries.
fn InGame_Item(t: &mut menutext_s, y: c_int, id: c_int, string: &'static CStr) {
    t.generic.type_ = MTYPE_PTEXT;
    t.generic.flags = QMF_CENTER_JUSTIFY | QMF_PULSEIFFOCUS;
    t.generic.x = 320;
    t.generic.y = y;
    t.generic.id = id;
    t.generic.callback = Some(InGame_Event);
    t.string = ItemStr::Static(string);
    t.color = Some(&color_red);
    t.style = UI_CENTER | UI_SMALLFONT;
}

/// !sv_running || !bot_enable || g_gametype == GT_SINGLE_PLAYER
fn InGame_NoBots() -> bool {
    trap_Cvar_VariableValue(c"sv_running") == 0.0
        || trap_Cvar_VariableValue(c"bot_enable") == 0.0
        || (trap_Cvar_VariableValue(c"g_gametype") == GT_SINGLE_PLAYER as f32)
}

/*
=================
InGame_MenuInit
=================
*/
pub fn InGame_MenuInit(ui: &mut Ui) -> Box<ingamemenu_t> {
    let mut y: c_int;
    let mut cs: uiClientState_t = q3zero::zeroed();
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];
    let team: c_int;

    let mut s_ingame: Box<ingamemenu_t> = Box::new(q3zero::zeroed());

    InGame_Cache(ui);

    let m = &mut *s_ingame;
    m.menu.wrapAround = qtrue;
    m.menu.fullscreen = qfalse;

    m.frame.generic.type_ = MTYPE_BITMAP;
    m.frame.generic.flags = QMF_INACTIVE;
    m.frame.generic.name = ItemStr::Static(INGAME_FRAME);
    m.frame.generic.x = 320 - 233; //142;
    m.frame.generic.y = 240 - 166; //118;
    m.frame.width = 466; //359;
    m.frame.height = 332; //256;

    //y = 96;
    y = 88;
    InGame_Item(&mut m.team, y, ID_TEAM, c"START");

    y += INGAME_MENU_VERTICAL_SPACING;
    InGame_Item(&mut m.addbots, y, ID_ADDBOTS, c"ADD BOTS");
    if InGame_NoBots() {
        m.addbots.generic.flags |= QMF_GRAYED;
    }

    y += INGAME_MENU_VERTICAL_SPACING;
    InGame_Item(&mut m.removebots, y, ID_REMOVEBOTS, c"REMOVE BOTS");
    if InGame_NoBots() {
        m.removebots.generic.flags |= QMF_GRAYED;
    }

    y += INGAME_MENU_VERTICAL_SPACING;
    InGame_Item(&mut m.teamorders, y, ID_TEAMORDERS, c"TEAM ORDERS");
    if !(trap_Cvar_VariableValue(c"g_gametype") >= GT_TEAM as f32) {
        m.teamorders.generic.flags |= QMF_GRAYED;
    } else {
        trap_GetClientState(&mut cs);
        trap_GetConfigString(CS_PLAYERS as c_int + cs.clientNum, &mut info[..MAX_INFO_STRING as usize]);
        team = atoi(&Info_ValueForKey(&cstr(&info), c"t"));
        if team == TEAM_SPECTATOR as c_int {
            m.teamorders.generic.flags |= QMF_GRAYED;
        }
    }

    y += INGAME_MENU_VERTICAL_SPACING;
    InGame_Item(&mut m.setup, y, ID_SETUP, c"SETUP");

    y += INGAME_MENU_VERTICAL_SPACING;
    InGame_Item(&mut m.server, y, ID_SERVERINFO, c"SERVER INFO");

    y += INGAME_MENU_VERTICAL_SPACING;
    InGame_Item(&mut m.restart, y, ID_RESTART, c"RESTART ARENA");
    if trap_Cvar_VariableValue(c"sv_running") == 0.0 {
        m.restart.generic.flags |= QMF_GRAYED;
    }

    y += INGAME_MENU_VERTICAL_SPACING;
    InGame_Item(&mut m.resume, y, ID_RESUME, c"RESUME GAME");

    y += INGAME_MENU_VERTICAL_SPACING;
    InGame_Item(&mut m.leave, y, ID_LEAVEARENA, c"LEAVE ARENA");

    y += INGAME_MENU_VERTICAL_SPACING;
    InGame_Item(&mut m.quit, y, ID_QUIT, c"EXIT GAME");

    Menu_AddItem(m, ingamemenu_t::frame);
    Menu_AddItem(m, ingamemenu_t::team);
    Menu_AddItem(m, ingamemenu_t::addbots);
    Menu_AddItem(m, ingamemenu_t::removebots);
    Menu_AddItem(m, ingamemenu_t::teamorders);
    Menu_AddItem(m, ingamemenu_t::setup);
    Menu_AddItem(m, ingamemenu_t::server);
    Menu_AddItem(m, ingamemenu_t::restart);
    Menu_AddItem(m, ingamemenu_t::resume);
    Menu_AddItem(m, ingamemenu_t::leave);
    Menu_AddItem(m, ingamemenu_t::quit);

    s_ingame
}

/*
=================
InGame_Cache
=================
*/
pub fn InGame_Cache(_ui: &mut Ui) {
    trap_R_RegisterShaderNoMip(INGAME_FRAME);
}

/*
=================
UI_InGameMenu
=================
*/
pub fn UI_InGameMenu(ui: &mut Ui) {
    // force as top level menu
    ui.clear_menus();

    // set menu cursor to a nice location
    ui.uis.cursorx = 319;
    ui.uis.cursory = 80;

    let s_ingame = InGame_MenuInit(ui);
    UI_PushMenu(ui, Menu::from(s_ingame));
}
