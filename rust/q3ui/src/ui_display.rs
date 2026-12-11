//! ui_display.c: the display options menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ART_FRAMEL: &CStr = c"menu/art/frame2_l";
const ART_FRAMER: &CStr = c"menu/art/frame1_r";
const ART_BACK0: &CStr = c"menu/art/back_0";
const ART_BACK1: &CStr = c"menu/art/back_1";

const ID_GRAPHICS: c_int = 10;
const ID_DISPLAY: c_int = 11;
const ID_SOUND: c_int = 12;
const ID_NETWORK: c_int = 13;
const ID_BRIGHTNESS: c_int = 14;
const ID_SCREENSIZE: c_int = 15;
const ID_BACK: c_int = 16;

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
q3zero::zeroable!(displayOptionsInfo_t);
menu_items! { displayOptionsInfo_t { banner: Text, framel: Bitmap, framer: Bitmap, graphics: Text, display: Text, sound: Text, network: Text, brightness: Slider, screensize: Slider, back: Bitmap } }

/*
=================
UI_DisplayOptionsMenu_Event
=================
*/
fn UI_DisplayOptionsMenu_Event(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, event: c_int) {
    let displayOptionsInfo = m.state::<displayOptionsInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    match displayOptionsInfo.item(id).common().id {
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
            trap_Cvar_SetValue(c"r_gamma", displayOptionsInfo.brightness.curvalue / 10.0f32);
        }

        ID_SCREENSIZE => {
            trap_Cvar_SetValue(c"cg_viewsize", displayOptionsInfo.screensize.curvalue * 10.0);
        }

        ID_BACK => UI_PopMenu(ui),
        _ => {}
    }
}

/// One of the GRAPHICS / DISPLAY / SOUND / NETWORK tabs.
fn UI_DisplayOptionsMenu_Tab(t: &mut menutext_s, flags: c_uint, id: c_int, y: c_int, string: &'static CStr) {
    t.generic.type_ = MTYPE_PTEXT;
    t.generic.flags = flags;
    t.generic.id = id;
    t.generic.callback = Some(UI_DisplayOptionsMenu_Event);
    t.generic.x = 216;
    t.generic.y = y;
    t.string = ItemStr::Static(string);
    t.style = UI_RIGHT;
    t.color = Some(&color_red);
}

/*
===============
UI_DisplayOptionsMenu_Init
===============
*/
fn UI_DisplayOptionsMenu_Init(ui: &mut Ui) -> Box<displayOptionsInfo_t> {
    let mut y: c_int;

    let mut displayOptionsInfo: Box<displayOptionsInfo_t> = Box::new(q3zero::zeroed());

    UI_DisplayOptionsMenu_Cache(ui);
    let m = &mut *displayOptionsInfo;
    m.menu.wrapAround = qtrue;
    m.menu.fullscreen = qtrue;

    m.banner.generic.type_ = MTYPE_BTEXT;
    m.banner.generic.flags = QMF_CENTER_JUSTIFY;
    m.banner.generic.x = 320;
    m.banner.generic.y = 16;
    m.banner.string = ItemStr::Static(c"SYSTEM SETUP");
    m.banner.color = Some(&color_white);
    m.banner.style = UI_CENTER;

    m.framel.generic.type_ = MTYPE_BITMAP;
    m.framel.generic.name = ItemStr::Static(ART_FRAMEL);
    m.framel.generic.flags = QMF_INACTIVE;
    m.framel.generic.x = 0;
    m.framel.generic.y = 78;
    m.framel.width = 256;
    m.framel.height = 329;

    m.framer.generic.type_ = MTYPE_BITMAP;
    m.framer.generic.name = ItemStr::Static(ART_FRAMER);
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
        c"GRAPHICS",
    );
    UI_DisplayOptionsMenu_Tab(&mut m.display, QMF_RIGHT_JUSTIFY, ID_DISPLAY, 240 - PROP_HEIGHT, c"DISPLAY");
    UI_DisplayOptionsMenu_Tab(&mut m.sound, QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS, ID_SOUND, 240, c"SOUND");
    UI_DisplayOptionsMenu_Tab(
        &mut m.network,
        QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS,
        ID_NETWORK,
        240 + PROP_HEIGHT,
        c"NETWORK",
    );

    y = 240 - 1 * (BIGCHAR_HEIGHT + 2);
    m.brightness.generic.type_ = MTYPE_SLIDER;
    m.brightness.generic.name = ItemStr::Static(c"Brightness:");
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
    m.screensize.generic.name = ItemStr::Static(c"Screen Size:");
    m.screensize.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    m.screensize.generic.callback = Some(UI_DisplayOptionsMenu_Event);
    m.screensize.generic.id = ID_SCREENSIZE;
    m.screensize.generic.x = 400;
    m.screensize.generic.y = y;
    m.screensize.minvalue = 3.0;
    m.screensize.maxvalue = 10.0;

    m.back.generic.type_ = MTYPE_BITMAP;
    m.back.generic.name = ItemStr::Static(ART_BACK0);
    m.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.back.generic.callback = Some(UI_DisplayOptionsMenu_Event);
    m.back.generic.id = ID_BACK;
    m.back.generic.x = 0;
    m.back.generic.y = 480 - 64;
    m.back.width = 128;
    m.back.height = 64;
    m.back.focuspic = Some(ART_BACK1);

    Menu_AddItem(m, displayOptionsInfo_t::banner);
    Menu_AddItem(m, displayOptionsInfo_t::framel);
    Menu_AddItem(m, displayOptionsInfo_t::framer);
    Menu_AddItem(m, displayOptionsInfo_t::graphics);
    Menu_AddItem(m, displayOptionsInfo_t::display);
    Menu_AddItem(m, displayOptionsInfo_t::sound);
    Menu_AddItem(m, displayOptionsInfo_t::network);
    Menu_AddItem(m, displayOptionsInfo_t::brightness);
    Menu_AddItem(m, displayOptionsInfo_t::screensize);
    Menu_AddItem(m, displayOptionsInfo_t::back);

    m.brightness.curvalue = trap_Cvar_VariableValue(c"r_gamma") * 10.0;
    m.screensize.curvalue = trap_Cvar_VariableValue(c"cg_viewsize") / 10.0;

    displayOptionsInfo
}

/*
===============
UI_DisplayOptionsMenu_Cache
===============
*/
pub fn UI_DisplayOptionsMenu_Cache(_ui: &mut Ui) {
    trap_R_RegisterShaderNoMip(ART_FRAMEL);
    trap_R_RegisterShaderNoMip(ART_FRAMER);
    trap_R_RegisterShaderNoMip(ART_BACK0);
    trap_R_RegisterShaderNoMip(ART_BACK1);
}

/*
===============
UI_DisplayOptionsMenu
===============
*/
pub fn UI_DisplayOptionsMenu(ui: &mut Ui) {
    let displayOptionsInfo = UI_DisplayOptionsMenu_Init(ui);
    UI_PushMenu(ui, Menu::from(displayOptionsInfo));
    ui.with_top(|ui, m| Menu_SetCursorToItem(ui, m, displayOptionsInfo_t::display));
}
