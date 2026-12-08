//! ui_options.c: the system setup menu (graphics, display, sound,
//! network). Nothing in q3_ui brings it up: ui_setup.c's own menu does it.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_FRAMEL: *const c_char = c!("menu/art/frame2_l");
const ART_FRAMER: *const c_char = c!("menu/art/frame1_r");
const ART_BACK0: *const c_char = c!("menu/art/back_0");
const ART_BACK1: *const c_char = c!("menu/art/back_1");

const ID_GRAPHICS: c_int = 10;
const ID_DISPLAY: c_int = 11;
const ID_SOUND: c_int = 12;
const ID_NETWORK: c_int = 13;
const ID_BACK: c_int = 14;

const VERTICAL_SPACING: c_int = 34;

#[repr(C)]
#[derive(Copy, Clone)]
struct optionsmenu_t {
    menu: menuframework_s,

    banner: menutext_s,
    framel: menubitmap_s,
    framer: menubitmap_s,

    graphics: menutext_s,
    display: menutext_s,
    sound: menutext_s,
    network: menutext_s,
    back: menubitmap_s,
}

static mut s_options: optionsmenu_t = unsafe { std::mem::zeroed() };

/*
=================
Options_Event
=================
*/
unsafe extern "C" fn Options_Event(ptr: *mut c_void, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }

    match (*(ptr as *mut menucommon_s)).id {
        ID_GRAPHICS => UI_GraphicsOptionsMenu(),
        ID_DISPLAY => UI_DisplayOptionsMenu(),
        ID_SOUND => UI_SoundOptionsMenu(),
        ID_NETWORK => UI_NetworkOptionsMenu(),
        ID_BACK => UI_PopMenu(),
        _ => {}
    }
}

/*
===============
SystemConfig_Cache
===============
*/
#[no_mangle]
pub unsafe extern "C" fn SystemConfig_Cache() {
    trap_R_RegisterShaderNoMip(ART_FRAMEL);
    trap_R_RegisterShaderNoMip(ART_FRAMER);
    trap_R_RegisterShaderNoMip(ART_BACK0);
    trap_R_RegisterShaderNoMip(ART_BACK1);
}

/// One of the menu's entries.
unsafe fn Options_Item(t: *mut menutext_s, id: c_int, y: c_int, string: *const c_char) {
    (*t).generic.type_ = MTYPE_PTEXT;
    (*t).generic.flags = QMF_CENTER_JUSTIFY | QMF_PULSEIFFOCUS;
    (*t).generic.callback = Some(Options_Event);
    (*t).generic.id = id;
    (*t).generic.x = 320;
    (*t).generic.y = y;
    (*t).string = string as *mut c_char;
    (*t).color = color_red.as_mut_ptr();
    (*t).style = UI_CENTER;
}

/*
===============
Options_MenuInit
===============
*/
#[no_mangle]
pub unsafe extern "C" fn Options_MenuInit() {
    let mut cstate: uiClientState_t = std::mem::zeroed();

    s_options = std::mem::zeroed();
    let s = &mut *addr_of_mut!(s_options);

    SystemConfig_Cache();
    s.menu.wrapAround = qtrue;

    trap_GetClientState(&mut cstate);
    if cstate.connState >= CA_CONNECTED {
        s.menu.fullscreen = qfalse;
    } else {
        s.menu.fullscreen = qtrue;
    }

    s.banner.generic.type_ = MTYPE_BTEXT;
    s.banner.generic.flags = QMF_CENTER_JUSTIFY;
    s.banner.generic.x = 320;
    s.banner.generic.y = 16;
    s.banner.string = c!("SYSTEM SETUP") as *mut c_char;
    s.banner.color = color_white.as_mut_ptr();
    s.banner.style = UI_CENTER;

    s.framel.generic.type_ = MTYPE_BITMAP;
    s.framel.generic.name = ART_FRAMEL as *mut c_char;
    s.framel.generic.flags = QMF_INACTIVE;
    s.framel.generic.x = 8;
    s.framel.generic.y = 76;
    s.framel.width = 256;
    s.framel.height = 334;

    s.framer.generic.type_ = MTYPE_BITMAP;
    s.framer.generic.name = ART_FRAMER as *mut c_char;
    s.framer.generic.flags = QMF_INACTIVE;
    s.framer.generic.x = 376;
    s.framer.generic.y = 76;
    s.framer.width = 256;
    s.framer.height = 334;

    let mut y = 168;
    Options_Item(&mut s.graphics, ID_GRAPHICS, y, c!("GRAPHICS"));
    y += VERTICAL_SPACING;
    Options_Item(&mut s.display, ID_DISPLAY, y, c!("DISPLAY"));
    y += VERTICAL_SPACING;
    Options_Item(&mut s.sound, ID_SOUND, y, c!("SOUND"));
    y += VERTICAL_SPACING;
    Options_Item(&mut s.network, ID_NETWORK, y, c!("NETWORK"));

    s.back.generic.type_ = MTYPE_BITMAP;
    s.back.generic.name = ART_BACK0 as *mut c_char;
    s.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    s.back.generic.callback = Some(Options_Event);
    s.back.generic.id = ID_BACK;
    s.back.generic.x = 0;
    s.back.generic.y = 480 - 64;
    s.back.width = 128;
    s.back.height = 64;
    s.back.focuspic = ART_BACK1 as *mut c_char;

    Menu_AddItem(&mut s.menu, addr_of_mut!(s.banner) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.framel) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.framer) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.graphics) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.display) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.sound) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.network) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.back) as *mut c_void);
}

/*
===============
UI_SystemConfigMenu
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_SystemConfigMenu() {
    Options_MenuInit();
    UI_PushMenu(addr_of_mut!(s_options.menu));
}
