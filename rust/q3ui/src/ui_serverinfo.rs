//! ui_serverinfo.c: the server info menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const SERVERINFO_FRAMEL: *const c_char = c!("menu/art/frame2_l");
const SERVERINFO_FRAMER: *const c_char = c!("menu/art/frame1_r");
const SERVERINFO_BACK0: *const c_char = c!("menu/art/back_0");
const SERVERINFO_BACK1: *const c_char = c!("menu/art/back_1");

#[used] // else LLVM may fold it into a lookup table and the C's array is gone
static serverinfo_artlist: Table<[*const c_char; 5]> =
    Table([SERVERINFO_FRAMEL, SERVERINFO_FRAMER, SERVERINFO_BACK0, SERVERINFO_BACK1, null()]);

const ID_ADD: c_int = 100;
const ID_BACK: c_int = 101;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct serverinfo_t {
    pub menu: menuframework_s,
    banner: menutext_s,
    framel: menubitmap_s,
    framer: menubitmap_s,
    back: menubitmap_s,
    add: menutext_s,
    info: [c_char; MAX_INFO_STRING as usize],
    numlines: c_int,
}

/*
=================
Favorites_Add

Add current server to favorites
=================
*/
pub unsafe fn Favorites_Add() {
    let mut adrstr = [0 as c_char; 128];
    let mut serverbuff = [0 as c_char; 128];
    let mut best: c_int;

    trap_Cvar_VariableStringBuffer(c"cl_currentServerAddress", &mut serverbuff);
    if serverbuff[0] == 0 {
        return;
    }

    best = 0;
    for i in 0..MAX_FAVORITESERVERS {
        trap_Cvar_VariableStringBuffer(cstr_ptr(va!(c!("server%d"), i + 1)), &mut adrstr);
        if Q_stricmp(serverbuff.as_ptr(), adrstr.as_ptr()) == 0 {
            // already in list
            return;
        }

        // use first empty or non-numeric available slot
        if (adrstr[0] < b'0' as c_char || adrstr[0] > b'9' as c_char) && best == 0 {
            best = i + 1;
        }
    }

    if best != 0 {
        trap_Cvar_Set(cstr_ptr(va!(c!("server%d"), best)), cstr(&serverbuff));
    }
}

/*
=================
ServerInfo_Event
=================
*/
unsafe fn ServerInfo_Event(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    match (*(ptr as *mut menucommon_s)).id {
        ID_ADD => {
            if event != QM_ACTIVATED {
                return;
            }

            Favorites_Add();
            UI_PopMenu(ui);
        }

        ID_BACK => {
            if event != QM_ACTIVATED {
                return;
            }

            UI_PopMenu(ui);
        }
        _ => {}
    }
}

/*
=================
ServerInfo_MenuDraw
=================
*/
unsafe fn ServerInfo_MenuDraw(ui: &mut Ui) {
    let s_serverinfo: *mut serverinfo_t = ui.menu::<serverinfo_t>();
    let mut s: *const c_char;
    let mut key = [0 as c_char; MAX_INFO_KEY as usize];
    let mut value = [0 as c_char; MAX_INFO_VALUE as usize];
    let mut y: c_int;

    y = SCREEN_HEIGHT / 2 - (*s_serverinfo).numlines * SMALLCHAR_HEIGHT / 2 - 20;
    s = (*s_serverinfo).info.as_ptr();
    while !s.is_null() {
        Info_NextPair(&mut s, key.as_mut_ptr(), value.as_mut_ptr());
        if key[0] == 0 {
            break;
        }

        Q_strcat(key.as_mut_ptr(), MAX_INFO_KEY as c_int, c!(":"));

        UI_DrawString(
            ui,
            c_dtoi(SCREEN_WIDTH as f64 * 0.50 - 8.0),
            y,
            key.as_ptr(),
            UI_RIGHT | UI_SMALLFONT,
            color_red.as_ptr().cast_mut(),
        );
        UI_DrawString(
            ui,
            c_dtoi(SCREEN_WIDTH as f64 * 0.50 + 8.0),
            y,
            value.as_ptr(),
            UI_LEFT | UI_SMALLFONT,
            text_color_normal.as_ptr().cast_mut(),
        );

        y += SMALLCHAR_HEIGHT;
    }

    Menu_Draw(ui, &mut (*s_serverinfo).menu);
}

/*
=================
ServerInfo_MenuKey
=================
*/
unsafe fn ServerInfo_MenuKey(ui: &mut Ui, key: c_int) -> sfxHandle_t {
    let s_serverinfo: *mut serverinfo_t = ui.menu::<serverinfo_t>();
    Menu_DefaultKey(ui, &mut (*s_serverinfo).menu, key)
}

/*
=================
ServerInfo_Cache
=================
*/
pub unsafe fn ServerInfo_Cache() {
    // touch all our pics
    let mut i = 0;
    while !serverinfo_artlist[i].is_null() {
        trap_R_RegisterShaderNoMip(cstr_ptr(serverinfo_artlist[i]));
        i += 1;
    }
}

/*
=================
UI_ServerInfoMenu
=================
*/
pub unsafe fn UI_ServerInfoMenu(ui: &mut Ui) {
    let mut s: *const c_char;
    let mut key = [0 as c_char; MAX_INFO_KEY as usize];
    let mut value = [0 as c_char; MAX_INFO_VALUE as usize];

    // zero set all our globals
    let mut s_serverinfo_box: Box<serverinfo_t> = Box::<serverinfo_t>::new_zeroed().assume_init();
    let s_serverinfo: *mut serverinfo_t = &mut *s_serverinfo_box;

    ServerInfo_Cache();

    let m = &mut (*s_serverinfo);
    m.menu.draw = Some(ServerInfo_MenuDraw);
    m.menu.key = Some(ServerInfo_MenuKey);
    m.menu.wrapAround = qtrue;
    m.menu.fullscreen = qtrue;

    m.banner.generic.type_ = MTYPE_BTEXT;
    m.banner.generic.x = 320;
    m.banner.generic.y = 16;
    m.banner.string = c!("SERVER INFO") as *mut c_char;
    m.banner.color = color_white.as_ptr().cast_mut();
    m.banner.style = UI_CENTER;

    m.framel.generic.type_ = MTYPE_BITMAP;
    m.framel.generic.name = SERVERINFO_FRAMEL;
    m.framel.generic.flags = QMF_INACTIVE;
    m.framel.generic.x = 0;
    m.framel.generic.y = 78;
    m.framel.width = 256;
    m.framel.height = 329;

    m.framer.generic.type_ = MTYPE_BITMAP;
    m.framer.generic.name = SERVERINFO_FRAMER;
    m.framer.generic.flags = QMF_INACTIVE;
    m.framer.generic.x = 376;
    m.framer.generic.y = 76;
    m.framer.width = 256;
    m.framer.height = 334;

    m.add.generic.type_ = MTYPE_PTEXT;
    m.add.generic.flags = QMF_CENTER_JUSTIFY | QMF_PULSEIFFOCUS;
    m.add.generic.callback = Some(ServerInfo_Event);
    m.add.generic.id = ID_ADD;
    m.add.generic.x = 320;
    m.add.generic.y = 371;
    m.add.string = c!("ADD TO FAVORITES") as *mut c_char;
    m.add.style = UI_CENTER | UI_SMALLFONT;
    m.add.color = color_red.as_ptr().cast_mut();
    if trap_Cvar_VariableValue(c"sv_running") != 0.0 {
        m.add.generic.flags |= QMF_GRAYED;
    }

    m.back.generic.type_ = MTYPE_BITMAP;
    m.back.generic.name = SERVERINFO_BACK0;
    m.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.back.generic.callback = Some(ServerInfo_Event);
    m.back.generic.id = ID_BACK;
    m.back.generic.x = 0;
    m.back.generic.y = 480 - 64;
    m.back.width = 128;
    m.back.height = 64;
    m.back.focuspic = SERVERINFO_BACK1 as *mut c_char;

    trap_GetConfigString(CS_SERVERINFO as c_int, &mut m.info[..MAX_INFO_STRING as usize]);

    m.numlines = 0;
    s = m.info.as_ptr();
    while !s.is_null() {
        Info_NextPair(&mut s, key.as_mut_ptr(), value.as_mut_ptr());
        if key[0] == 0 {
            break;
        }
        m.numlines += 1;
    }

    if m.numlines > 16 {
        m.numlines = 16;
    }

    Menu_AddItem(&mut m.menu, addr_of_mut!(m.banner) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.framel) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.framer) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.add) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.back) as *mut c_void);

    UI_PushMenu(ui, Menu::from(s_serverinfo_box));
}
