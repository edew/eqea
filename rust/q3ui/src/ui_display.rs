//! ui_display.c: the display options menu.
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
const ID_BRIGHTNESS: c_int = 14;
const ID_SCREENSIZE: c_int = 15;
const ID_BACK: c_int = 16;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct displayOptionsInfo_t {
    pub menu: menuframework_s,

    banner: menutext_s,
    framel: menubitmap_s,
    framer: menubitmap_s,

    graphics: menutext_s,
    display: menutext_s,
    sound: menutext_s,
    network: menutext_s,

    brightness: menuslider_s,
    screensize: menuslider_s,

    back: menubitmap_s,
}

/*
=================
UI_DisplayOptionsMenu_Event
=================
*/
unsafe fn UI_DisplayOptionsMenu_Event(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let displayOptionsInfo: *mut displayOptionsInfo_t = ui.menu::<displayOptionsInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    match (*(ptr as *mut menucommon_s)).id {
        ID_GRAPHICS => {
            UI_PopMenu(ui);
            UI_GraphicsOptionsMenu(ui);
        }

        ID_DISPLAY => {}

        ID_SOUND => {
            UI_PopMenu(ui);
            UI_SoundOptionsMenu(ui);
        }

        ID_NETWORK => {
            UI_PopMenu(ui);
            UI_NetworkOptionsMenu(ui);
        }

        ID_BRIGHTNESS => {
            trap_Cvar_SetValue(c"r_gamma", (*displayOptionsInfo).brightness.curvalue / 10.0f32);
        }

        ID_SCREENSIZE => {
            trap_Cvar_SetValue(c"cg_viewsize", (*displayOptionsInfo).screensize.curvalue * 10.0);
        }

        ID_BACK => UI_PopMenu(ui),
        _ => {}
    }
}

/// One of the GRAPHICS / DISPLAY / SOUND / NETWORK tabs.
unsafe fn UI_DisplayOptionsMenu_Tab(t: *mut menutext_s, flags: c_uint, id: c_int, y: c_int, string: *const c_char) {
    (*t).generic.type_ = MTYPE_PTEXT;
    (*t).generic.flags = flags;
    (*t).generic.id = id;
    (*t).generic.callback = Some(UI_DisplayOptionsMenu_Event);
    (*t).generic.x = 216;
    (*t).generic.y = y;
    (*t).string = string as *mut c_char;
    (*t).style = UI_RIGHT;
    (*t).color = color_red.as_ptr().cast_mut();
}

/*
===============
UI_DisplayOptionsMenu_Init
===============
*/
unsafe fn UI_DisplayOptionsMenu_Init(ui: &mut Ui) -> Box<displayOptionsInfo_t> {
    let mut y: c_int;

    let mut displayOptionsInfo_box: Box<displayOptionsInfo_t> = Box::<displayOptionsInfo_t>::new_zeroed().assume_init();
    let displayOptionsInfo: *mut displayOptionsInfo_t = &mut *displayOptionsInfo_box;

    UI_DisplayOptionsMenu_Cache();
    let m = &mut (*displayOptionsInfo);
    m.menu.wrapAround = qtrue;
    m.menu.fullscreen = qtrue;

    m.banner.generic.type_ = MTYPE_BTEXT;
    m.banner.generic.flags = QMF_CENTER_JUSTIFY;
    m.banner.generic.x = 320;
    m.banner.generic.y = 16;
    m.banner.string = c!("SYSTEM SETUP") as *mut c_char;
    m.banner.color = color_white.as_ptr().cast_mut();
    m.banner.style = UI_CENTER;

    m.framel.generic.type_ = MTYPE_BITMAP;
    m.framel.generic.name = ART_FRAMEL;
    m.framel.generic.flags = QMF_INACTIVE;
    m.framel.generic.x = 0;
    m.framel.generic.y = 78;
    m.framel.width = 256;
    m.framel.height = 329;

    m.framer.generic.type_ = MTYPE_BITMAP;
    m.framer.generic.name = ART_FRAMER;
    m.framer.generic.flags = QMF_INACTIVE;
    m.framer.generic.x = 376;
    m.framer.generic.y = 76;
    m.framer.width = 256;
    m.framer.height = 334;

    UI_DisplayOptionsMenu_Tab(
        &mut m.graphics,
        QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS,
        ID_GRAPHICS,
        240 - 2 * PROP_HEIGHT,
        c!("GRAPHICS"),
    );
    UI_DisplayOptionsMenu_Tab(&mut m.display, QMF_RIGHT_JUSTIFY, ID_DISPLAY, 240 - PROP_HEIGHT, c!("DISPLAY"));
    UI_DisplayOptionsMenu_Tab(&mut m.sound, QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS, ID_SOUND, 240, c!("SOUND"));
    UI_DisplayOptionsMenu_Tab(
        &mut m.network,
        QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS,
        ID_NETWORK,
        240 + PROP_HEIGHT,
        c!("NETWORK"),
    );

    y = 240 - 1 * (BIGCHAR_HEIGHT + 2);
    m.brightness.generic.type_ = MTYPE_SLIDER;
    m.brightness.generic.name = c!("Brightness:");
    m.brightness.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    m.brightness.generic.callback = Some(UI_DisplayOptionsMenu_Event);
    m.brightness.generic.id = ID_BRIGHTNESS;
    m.brightness.generic.x = 400;
    m.brightness.generic.y = y;
    m.brightness.minvalue = 5.0;
    m.brightness.maxvalue = 20.0;
    if ui.uis.glconfig.deviceSupportsGamma == 0 {
        m.brightness.generic.flags |= QMF_GRAYED;
    }

    y += BIGCHAR_HEIGHT + 2;
    m.screensize.generic.type_ = MTYPE_SLIDER;
    m.screensize.generic.name = c!("Screen Size:");
    m.screensize.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    m.screensize.generic.callback = Some(UI_DisplayOptionsMenu_Event);
    m.screensize.generic.id = ID_SCREENSIZE;
    m.screensize.generic.x = 400;
    m.screensize.generic.y = y;
    m.screensize.minvalue = 3.0;
    m.screensize.maxvalue = 10.0;

    m.back.generic.type_ = MTYPE_BITMAP;
    m.back.generic.name = ART_BACK0;
    m.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.back.generic.callback = Some(UI_DisplayOptionsMenu_Event);
    m.back.generic.id = ID_BACK;
    m.back.generic.x = 0;
    m.back.generic.y = 480 - 64;
    m.back.width = 128;
    m.back.height = 64;
    m.back.focuspic = ART_BACK1 as *mut c_char;

    Menu_AddItem(&mut m.menu, addr_of_mut!(m.banner) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.framel) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.framer) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.graphics) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.display) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.sound) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.network) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.brightness) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.screensize) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.back) as *mut c_void);

    m.brightness.curvalue = trap_Cvar_VariableValue(c"r_gamma") * 10.0;
    m.screensize.curvalue = trap_Cvar_VariableValue(c"cg_viewsize") / 10.0;

    displayOptionsInfo_box
}

/*
===============
UI_DisplayOptionsMenu_Cache
===============
*/
pub unsafe fn UI_DisplayOptionsMenu_Cache() {
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FRAMEL));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FRAMER));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK1));
}

/*
===============
UI_DisplayOptionsMenu
===============
*/
pub unsafe fn UI_DisplayOptionsMenu(ui: &mut Ui) {
    let mut displayOptionsInfo_box = UI_DisplayOptionsMenu_Init(ui);
    let displayOptionsInfo: *mut displayOptionsInfo_t = &raw mut *displayOptionsInfo_box;
    UI_PushMenu(ui, Menu::from(displayOptionsInfo_box));
    Menu_SetCursorToItem(
        ui,
        &mut (*displayOptionsInfo).menu,
        addr_of_mut!((*displayOptionsInfo).display) as *mut c_void,
    );
}
