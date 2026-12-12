//! ui_team.c: the team menu (join red / blue / game, spectate).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const TEAMMAIN_FRAME: &CStr = c"menu/art/cut_frame";

const ID_JOINRED: c_int = 100;
const ID_JOINBLUE: c_int = 101;
const ID_JOINGAME: c_int = 102;
const ID_SPECTATE: c_int = 103;

#[derive(Copy, Clone)]
pub struct teammain_t {
    pub menu: menuframework_s,
    frame: menubitmap_s,
    joinred: menutext_s,
    joinblue: menutext_s,
    joingame: menutext_s,
    spectate: menutext_s,
}
q3zero::zeroable!(teammain_t);
menu_items! { teammain_t { frame: Bitmap, joinred: Text, joinblue: Text, joingame: Text, spectate: Text } }

/*
===============
TeamMain_MenuEvent
===============
*/
fn TeamMain_MenuEvent(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }

    match m.common(id).id {
        ID_JOINRED => {
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"cmd team red\n");
            UI_ForceMenuOff(ui);
        }

        ID_JOINBLUE => {
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"cmd team blue\n");
            UI_ForceMenuOff(ui);
        }

        ID_JOINGAME => {
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"cmd team free\n");
            UI_ForceMenuOff(ui);
        }

        ID_SPECTATE => {
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"cmd team spectator\n");
            UI_ForceMenuOff(ui);
        }
        _ => {}
    }
}

/// One of the menu's entries.
fn TeamMain_Item(t: &mut menutext_s, id: c_int, y: c_int, string: &'static CStr) {
    t.generic.type_ = MTYPE_PTEXT;
    t.generic.flags = QMF_CENTER_JUSTIFY | QMF_PULSEIFFOCUS;
    t.generic.id = id;
    t.generic.callback = Some(TeamMain_MenuEvent);
    t.generic.x = 320;
    t.generic.y = y;
    t.string = ItemStr::Static(string);
    t.style = UI_CENTER | UI_SMALLFONT;
    t.color = Some(&colorRed);
}

/*
===============
TeamMain_MenuInit
===============
*/
pub fn TeamMain_MenuInit(ui: &mut Ui) -> Box<teammain_t> {
    let mut y: c_int;
    let gametype: c_int;
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];

    let mut s_teammain: Box<teammain_t> = Box::new(q3zero::zeroed());

    TeamMain_Cache(ui);

    let m = &mut *s_teammain;
    m.menu.wrapAround = qtrue;
    m.menu.fullscreen = qfalse;

    m.frame.generic.type_ = MTYPE_BITMAP;
    m.frame.generic.flags = QMF_INACTIVE;
    m.frame.generic.name = ItemStr::Static(TEAMMAIN_FRAME);
    m.frame.generic.x = 142;
    m.frame.generic.y = 118;
    m.frame.width = 359;
    m.frame.height = 256;

    y = 194;
    TeamMain_Item(&mut m.joinred, ID_JOINRED, y, c"JOIN RED");
    y += 20;
    TeamMain_Item(&mut m.joinblue, ID_JOINBLUE, y, c"JOIN BLUE");
    y += 20;
    TeamMain_Item(&mut m.joingame, ID_JOINGAME, y, c"JOIN GAME");
    y += 20;
    TeamMain_Item(&mut m.spectate, ID_SPECTATE, y, c"SPECTATE");

    trap_GetConfigString(CS_SERVERINFO as c_int, &mut info[..MAX_INFO_STRING as usize]);
    gametype = atoi(&Info_ValueForKey(&cstr(&info), c"g_gametype"));

    // set initial states
    match gametype as gametype_t {
        GT_SINGLE_PLAYER | GT_FFA | GT_TOURNAMENT => {
            m.joinred.generic.flags |= QMF_GRAYED;
            m.joinblue.generic.flags |= QMF_GRAYED;
        }

        // default: GT_TEAM: GT_CTF:
        _ => {
            m.joingame.generic.flags |= QMF_GRAYED;
        }
    }

    Menu_AddItem(m, teammain_t::frame);
    Menu_AddItem(m, teammain_t::joinred);
    Menu_AddItem(m, teammain_t::joinblue);
    Menu_AddItem(m, teammain_t::joingame);
    Menu_AddItem(m, teammain_t::spectate);

    s_teammain
}

/*
===============
TeamMain_Cache
===============
*/
pub fn TeamMain_Cache(_ui: &mut Ui) {
    trap_R_RegisterShaderNoMip(TEAMMAIN_FRAME);
}

/*
===============
UI_TeamMainMenu
===============
*/
pub fn UI_TeamMainMenu(ui: &mut Ui) {
    let s_teammain = TeamMain_MenuInit(ui);
    UI_PushMenu(ui, Menu::from(s_teammain));
}
