//! ui_network.c: the network options menu.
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
const ID_RATE: c_int = 14;
const ID_BACK: c_int = 15;

static rate_items: &[&CStr] = &[c"<= 28.8K", c"33.6K", c"56K", c"ISDN", c"LAN/Cable/xDSL"];

#[derive(Copy, Clone)]
pub struct networkOptionsInfo_t {
    pub menu: menuframework_s,

    banner: menutext_s,
    framel: menubitmap_s,
    framer: menubitmap_s,

    graphics: menutext_s,
    display: menutext_s,
    sound: menutext_s,
    network: menutext_s,

    rate: menulist_s,

    back: menubitmap_s,
}
q3zero::zeroable!(networkOptionsInfo_t);
menu_items! { networkOptionsInfo_t { banner: Text, framel: Bitmap, framer: Bitmap, graphics: Text, display: Text, sound: Text, network: Text, rate: List, back: Bitmap } }

/*
=================
UI_NetworkOptionsMenu_Event
=================
*/
fn UI_NetworkOptionsMenu_Event(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, event: c_int) {
    let networkOptionsInfo = m.state::<networkOptionsInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    match networkOptionsInfo.item(id).common().id {
        ID_GRAPHICS => {
            UI_PopMenu(ui);
            UI_GraphicsOptionsMenu(ui);
        }

        ID_DISPLAY => {
            UI_PopMenu(ui);
            UI_DisplayOptionsMenu(ui);
        }

        ID_SOUND => {
            UI_PopMenu(ui);
            UI_SoundOptionsMenu(ui);
        }

        ID_NETWORK => {}

        ID_RATE => {
            if networkOptionsInfo.rate.curvalue == 0 {
                trap_Cvar_SetValue(c"rate", 2500.0);
            } else if networkOptionsInfo.rate.curvalue == 1 {
                trap_Cvar_SetValue(c"rate", 3000.0);
            } else if networkOptionsInfo.rate.curvalue == 2 {
                trap_Cvar_SetValue(c"rate", 4000.0);
            } else if networkOptionsInfo.rate.curvalue == 3 {
                trap_Cvar_SetValue(c"rate", 5000.0);
            } else if networkOptionsInfo.rate.curvalue == 4 {
                trap_Cvar_SetValue(c"rate", 25000.0);
            }
        }

        ID_BACK => UI_PopMenu(ui),
        _ => {}
    }
}

/// One of the GRAPHICS / DISPLAY / SOUND / NETWORK tabs.
fn UI_NetworkOptionsMenu_Tab(t: &mut menutext_s, flags: c_uint, id: c_int, y: c_int, string: &'static CStr) {
    t.generic.type_ = MTYPE_PTEXT;
    t.generic.flags = flags;
    t.generic.id = id;
    t.generic.callback = Some(UI_NetworkOptionsMenu_Event);
    t.generic.x = 216;
    t.generic.y = y;
    t.string = ItemStr::Static(string);
    t.style = UI_RIGHT;
    t.color = Some(&color_red);
}

/*
===============
UI_NetworkOptionsMenu_Init
===============
*/
fn UI_NetworkOptionsMenu_Init(ui: &mut Ui) -> Box<networkOptionsInfo_t> {
    let y: c_int;
    let rate: c_int;

    let mut networkOptionsInfo: Box<networkOptionsInfo_t> = Box::new(q3zero::zeroed());

    UI_NetworkOptionsMenu_Cache(ui);
    let m = &mut *networkOptionsInfo;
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

    UI_NetworkOptionsMenu_Tab(
        &mut m.graphics,
        QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS,
        ID_GRAPHICS,
        240 - 2 * PROP_HEIGHT,
        c"GRAPHICS",
    );
    UI_NetworkOptionsMenu_Tab(
        &mut m.display,
        QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS,
        ID_DISPLAY,
        240 - PROP_HEIGHT,
        c"DISPLAY",
    );
    UI_NetworkOptionsMenu_Tab(&mut m.sound, QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS, ID_SOUND, 240, c"SOUND");
    UI_NetworkOptionsMenu_Tab(&mut m.network, QMF_RIGHT_JUSTIFY, ID_NETWORK, 240 + PROP_HEIGHT, c"NETWORK");

    y = 240 - 1 * (BIGCHAR_HEIGHT + 2);
    m.rate.generic.type_ = MTYPE_SPINCONTROL;
    m.rate.generic.name = ItemStr::Static(c"Data Rate:");
    m.rate.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    m.rate.generic.callback = Some(UI_NetworkOptionsMenu_Event);
    m.rate.generic.id = ID_RATE;
    m.rate.generic.x = 400;
    m.rate.generic.y = y;
    m.rate.itemnames = ItemNames::Static(rate_items);

    m.back.generic.type_ = MTYPE_BITMAP;
    m.back.generic.name = ItemStr::Static(ART_BACK0);
    m.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.back.generic.callback = Some(UI_NetworkOptionsMenu_Event);
    m.back.generic.id = ID_BACK;
    m.back.generic.x = 0;
    m.back.generic.y = 480 - 64;
    m.back.width = 128;
    m.back.height = 64;
    m.back.focuspic = Some(ART_BACK1);

    // (the frames are set up but not added)
    Menu_AddItem(m, networkOptionsInfo_t::banner);
    Menu_AddItem(m, networkOptionsInfo_t::framel);
    Menu_AddItem(m, networkOptionsInfo_t::framer);
    Menu_AddItem(m, networkOptionsInfo_t::graphics);
    Menu_AddItem(m, networkOptionsInfo_t::display);
    Menu_AddItem(m, networkOptionsInfo_t::sound);
    Menu_AddItem(m, networkOptionsInfo_t::network);
    Menu_AddItem(m, networkOptionsInfo_t::rate);
    Menu_AddItem(m, networkOptionsInfo_t::back);

    rate = c_ftoi(trap_Cvar_VariableValue(c"rate"));
    if rate <= 2500 {
        m.rate.curvalue = 0;
    } else if rate <= 3000 {
        m.rate.curvalue = 1;
    } else if rate <= 4000 {
        m.rate.curvalue = 2;
    } else if rate <= 5000 {
        m.rate.curvalue = 3;
    } else {
        m.rate.curvalue = 4;
    }

    networkOptionsInfo
}

/*
===============
UI_NetworkOptionsMenu_Cache
===============
*/
pub fn UI_NetworkOptionsMenu_Cache(_ui: &mut Ui) {
    trap_R_RegisterShaderNoMip(ART_FRAMEL);
    trap_R_RegisterShaderNoMip(ART_FRAMER);
    trap_R_RegisterShaderNoMip(ART_BACK0);
    trap_R_RegisterShaderNoMip(ART_BACK1);
}

/*
===============
UI_NetworkOptionsMenu
===============
*/
pub fn UI_NetworkOptionsMenu(ui: &mut Ui) {
    let networkOptionsInfo = UI_NetworkOptionsMenu_Init(ui);
    UI_PushMenu(ui, Menu::from(networkOptionsInfo));
    ui.with_top(|ui, m| Menu_SetCursorToItem(ui, m, networkOptionsInfo_t::network));
}
