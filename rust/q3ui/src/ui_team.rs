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
struct teammain_t {
    menu: menuframework_s,
    frame: menubitmap_s,
    joinred: menutext_s,
    joinblue: menutext_s,
    joingame: menutext_s,
    spectate: menutext_s,
}

static mut s_teammain: teammain_t = unsafe { std::mem::zeroed() };

/*
===============
TeamMain_MenuEvent
===============
*/
unsafe extern "C" fn TeamMain_MenuEvent(ptr: *mut c_void, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }

    match (*(ptr as *mut menucommon_s)).id {
        ID_JOINRED => {
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("cmd team red\n"));
            UI_ForceMenuOff();
        }

        ID_JOINBLUE => {
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("cmd team blue\n"));
            UI_ForceMenuOff();
        }

        ID_JOINGAME => {
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("cmd team free\n"));
            UI_ForceMenuOff();
        }

        ID_SPECTATE => {
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("cmd team spectator\n"));
            UI_ForceMenuOff();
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
    (*t).color = colorRed.as_mut_ptr();
}

/*
===============
TeamMain_MenuInit
===============
*/
#[no_mangle]
pub unsafe extern "C" fn TeamMain_MenuInit() {
    let mut y: c_int;
    let gametype: c_int;
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];

    s_teammain = std::mem::zeroed();

    TeamMain_Cache();

    let m = &mut s_teammain;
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

    trap_GetConfigString(CS_SERVERINFO as c_int, info.as_mut_ptr(), MAX_INFO_STRING as c_int);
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
}

/*
===============
TeamMain_Cache
===============
*/
#[no_mangle]
pub unsafe extern "C" fn TeamMain_Cache() {
    trap_R_RegisterShaderNoMip(TEAMMAIN_FRAME);
}

/*
===============
UI_TeamMainMenu
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_TeamMainMenu() {
    TeamMain_MenuInit();
    UI_PushMenu(&mut s_teammain.menu);
}
