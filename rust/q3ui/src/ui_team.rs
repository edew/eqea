//! ui_team.c: the team menu (join red / blue / game, spectate).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const TEAMMAIN_FRAME: *const c_char = c!("menu/art/cut_frame");

const ID_JOINRED: c_int = 100;
const ID_JOINBLUE: c_int = 101;
const ID_JOINGAME: c_int = 102;
const ID_SPECTATE: c_int = 103;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct teammain_t {
    pub menu: menuframework_s,
    frame: menubitmap_s,
    joinred: menutext_s,
    joinblue: menutext_s,
    joingame: menutext_s,
    spectate: menutext_s,
}

/*
===============
TeamMain_MenuEvent
===============
*/
unsafe fn TeamMain_MenuEvent(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }

    match (*(ptr as *mut menucommon_s)).id {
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
unsafe fn TeamMain_Item(t: *mut menutext_s, id: c_int, y: c_int, string: *const c_char) {
    (*t).generic.type_ = MTYPE_PTEXT;
    (*t).generic.flags = QMF_CENTER_JUSTIFY | QMF_PULSEIFFOCUS;
    (*t).generic.id = id;
    (*t).generic.callback = Some(TeamMain_MenuEvent);
    (*t).generic.x = 320;
    (*t).generic.y = y;
    (*t).string = string as *mut c_char;
    (*t).style = UI_CENTER | UI_SMALLFONT;
    (*t).color = colorRed.as_ptr().cast_mut();
}

/*
===============
TeamMain_MenuInit
===============
*/
pub unsafe fn TeamMain_MenuInit() -> Box<teammain_t> {
    let mut y: c_int;
    let gametype: c_int;
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];

    let mut s_teammain_box: Box<teammain_t> = Box::<teammain_t>::new_zeroed().assume_init();
    let s_teammain: *mut teammain_t = &mut *s_teammain_box;

    TeamMain_Cache();

    let m = &mut (*s_teammain);
    m.menu.wrapAround = qtrue;
    m.menu.fullscreen = qfalse;

    m.frame.generic.type_ = MTYPE_BITMAP;
    m.frame.generic.flags = QMF_INACTIVE;
    m.frame.generic.name = TEAMMAIN_FRAME;
    m.frame.generic.x = 142;
    m.frame.generic.y = 118;
    m.frame.width = 359;
    m.frame.height = 256;

    y = 194;
    TeamMain_Item(&mut m.joinred, ID_JOINRED, y, c!("JOIN RED"));
    y += 20;
    TeamMain_Item(&mut m.joinblue, ID_JOINBLUE, y, c!("JOIN BLUE"));
    y += 20;
    TeamMain_Item(&mut m.joingame, ID_JOINGAME, y, c!("JOIN GAME"));
    y += 20;
    TeamMain_Item(&mut m.spectate, ID_SPECTATE, y, c!("SPECTATE"));

    trap_GetConfigString(CS_SERVERINFO as c_int, &mut info[..MAX_INFO_STRING as usize]);
    gametype = atoi(Info_ValueForKey(info.as_ptr(), c!("g_gametype")));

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

    Menu_AddItem(&mut m.menu, addr_of_mut!(m.frame) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.joinred) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.joinblue) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.joingame) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.spectate) as *mut c_void);

    s_teammain_box
}

/*
===============
TeamMain_Cache
===============
*/
pub unsafe fn TeamMain_Cache() {
    trap_R_RegisterShaderNoMip(cstr_ptr(TEAMMAIN_FRAME));
}

/*
===============
UI_TeamMainMenu
===============
*/
pub unsafe fn UI_TeamMainMenu(ui: &mut Ui) {
    let s_teammain_box = TeamMain_MenuInit();
    UI_PushMenu(ui, Menu::from(s_teammain_box));
}
