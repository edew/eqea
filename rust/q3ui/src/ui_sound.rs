//! ui_sound.c: the sound options menu.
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
const ID_EFFECTSVOLUME: c_int = 14;
const ID_MUSICVOLUME: c_int = 15;
const ID_QUALITY: c_int = 16;
//#define ID_A3D				17
const ID_BACK: c_int = 18;

static quality_items: &[&CStr] = &[c"Low", c"High"];

#[derive(Copy, Clone)]
pub struct soundOptionsInfo_t {
    pub menu: menuframework_s,

    banner: menutext_s,
    framel: menubitmap_s,
    framer: menubitmap_s,

    graphics: menutext_s,
    display: menutext_s,
    sound: menutext_s,
    network: menutext_s,

    sfxvolume: menuslider_s,
    musicvolume: menuslider_s,
    quality: menulist_s,
    //	menuradiobutton_s	a3d;
    back: menubitmap_s,
}
q3zero::zeroable!(soundOptionsInfo_t);
menu_items! { soundOptionsInfo_t { banner: Text, framel: Bitmap, framer: Bitmap, graphics: Text, display: Text, sound: Text, network: Text, sfxvolume: Slider, musicvolume: Slider, quality: List, back: Bitmap } }

/*
=================
UI_SoundOptionsMenu_Event
=================
*/
fn UI_SoundOptionsMenu_Event(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, event: c_int) {
    let soundOptionsInfo = m.state::<soundOptionsInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    match soundOptionsInfo.item(id).common().id {
        ID_GRAPHICS => {
            UI_PopMenu(ui);
            UI_GraphicsOptionsMenu(ui);
        }

        ID_DISPLAY => {
            UI_PopMenu(ui);
            UI_DisplayOptionsMenu(ui);
        }

        ID_SOUND => {}

        ID_NETWORK => {
            UI_PopMenu(ui);
            UI_NetworkOptionsMenu(ui);
        }

        ID_EFFECTSVOLUME => {
            trap_Cvar_SetValue(c"s_volume", soundOptionsInfo.sfxvolume.curvalue / 10.0);
        }

        ID_MUSICVOLUME => {
            trap_Cvar_SetValue(c"s_musicvolume", soundOptionsInfo.musicvolume.curvalue / 10.0);
        }

        ID_QUALITY => {
            if soundOptionsInfo.quality.curvalue != 0 {
                trap_Cvar_SetValue(c"s_khz", 22.0);
                trap_Cvar_SetValue(c"s_compression", 0.0);
            } else {
                trap_Cvar_SetValue(c"s_khz", 11.0);
                trap_Cvar_SetValue(c"s_compression", 1.0);
            }
            UI_ForceMenuOff(ui);
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"snd_restart\n");
        }

        // (case ID_A3D, commented out)
        ID_BACK => UI_PopMenu(ui),
        _ => {}
    }
}

/// One of the GRAPHICS / DISPLAY / SOUND / NETWORK tabs.
fn UI_SoundOptionsMenu_Tab(t: &mut menutext_s, flags: c_uint, id: c_int, y: c_int, string: &'static CStr) {
    t.generic.type_ = MTYPE_PTEXT;
    t.generic.flags = flags;
    t.generic.id = id;
    t.generic.callback = Some(UI_SoundOptionsMenu_Event);
    t.generic.x = 216;
    t.generic.y = y;
    t.string = ItemStr::Static(string);
    t.style = UI_RIGHT;
    t.color = Some(&color_red);
}

/*
===============
UI_SoundOptionsMenu_Init
===============
*/
fn UI_SoundOptionsMenu_Init(ui: &mut Ui) -> Box<soundOptionsInfo_t> {
    let mut y: c_int;

    let mut soundOptionsInfo: Box<soundOptionsInfo_t> = Box::new(q3zero::zeroed());

    UI_SoundOptionsMenu_Cache(ui);
    let m = &mut *soundOptionsInfo;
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

    UI_SoundOptionsMenu_Tab(
        &mut m.graphics,
        QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS,
        ID_GRAPHICS,
        240 - 2 * PROP_HEIGHT,
        c"GRAPHICS",
    );
    UI_SoundOptionsMenu_Tab(
        &mut m.display,
        QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS,
        ID_DISPLAY,
        240 - PROP_HEIGHT,
        c"DISPLAY",
    );
    UI_SoundOptionsMenu_Tab(&mut m.sound, QMF_RIGHT_JUSTIFY, ID_SOUND, 240, c"SOUND");
    UI_SoundOptionsMenu_Tab(
        &mut m.network,
        QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS,
        ID_NETWORK,
        240 + PROP_HEIGHT,
        c"NETWORK",
    );

    y = c_dtoi(240.0 - 1.5 * (BIGCHAR_HEIGHT + 2) as f64);
    m.sfxvolume.generic.type_ = MTYPE_SLIDER;
    m.sfxvolume.generic.name = ItemStr::Static(c"Effects Volume:");
    m.sfxvolume.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    m.sfxvolume.generic.callback = Some(UI_SoundOptionsMenu_Event);
    m.sfxvolume.generic.id = ID_EFFECTSVOLUME;
    m.sfxvolume.generic.x = 400;
    m.sfxvolume.generic.y = y;
    m.sfxvolume.minvalue = 0.0;
    m.sfxvolume.maxvalue = 10.0;

    y += BIGCHAR_HEIGHT + 2;
    m.musicvolume.generic.type_ = MTYPE_SLIDER;
    m.musicvolume.generic.name = ItemStr::Static(c"Music Volume:");
    m.musicvolume.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    m.musicvolume.generic.callback = Some(UI_SoundOptionsMenu_Event);
    m.musicvolume.generic.id = ID_MUSICVOLUME;
    m.musicvolume.generic.x = 400;
    m.musicvolume.generic.y = y;
    m.musicvolume.minvalue = 0.0;
    m.musicvolume.maxvalue = 10.0;

    y += BIGCHAR_HEIGHT + 2;
    m.quality.generic.type_ = MTYPE_SPINCONTROL;
    m.quality.generic.name = ItemStr::Static(c"Sound Quality:");
    m.quality.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    m.quality.generic.callback = Some(UI_SoundOptionsMenu_Event);
    m.quality.generic.id = ID_QUALITY;
    m.quality.generic.x = 400;
    m.quality.generic.y = y;
    m.quality.itemnames = ItemNames::Static(quality_items);

    // (the A3D radio button, commented out)

    m.back.generic.type_ = MTYPE_BITMAP;
    m.back.generic.name = ItemStr::Static(ART_BACK0);
    m.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.back.generic.callback = Some(UI_SoundOptionsMenu_Event);
    m.back.generic.id = ID_BACK;
    m.back.generic.x = 0;
    m.back.generic.y = 480 - 64;
    m.back.width = 128;
    m.back.height = 64;
    m.back.focuspic = Some(ART_BACK1);

    Menu_AddItem(m, soundOptionsInfo_t::banner);
    Menu_AddItem(m, soundOptionsInfo_t::framel);
    Menu_AddItem(m, soundOptionsInfo_t::framer);
    Menu_AddItem(m, soundOptionsInfo_t::graphics);
    Menu_AddItem(m, soundOptionsInfo_t::display);
    Menu_AddItem(m, soundOptionsInfo_t::sound);
    Menu_AddItem(m, soundOptionsInfo_t::network);
    Menu_AddItem(m, soundOptionsInfo_t::sfxvolume);
    Menu_AddItem(m, soundOptionsInfo_t::musicvolume);
    Menu_AddItem(m, soundOptionsInfo_t::quality);
    //	Menu_AddItem( &soundOptionsInfo.menu, ( void * ) &soundOptionsInfo.a3d );
    Menu_AddItem(m, soundOptionsInfo_t::back);

    m.sfxvolume.curvalue = trap_Cvar_VariableValue(c"s_volume") * 10.0;
    m.musicvolume.curvalue = trap_Cvar_VariableValue(c"s_musicvolume") * 10.0;
    m.quality.curvalue = (trap_Cvar_VariableValue(c"s_compression") == 0.0) as c_int;
    //	soundOptionsInfo.a3d.curvalue = (int)trap_Cvar_VariableValue( "s_usingA3D" );

    soundOptionsInfo
}

/*
===============
UI_SoundOptionsMenu_Cache
===============
*/
pub fn UI_SoundOptionsMenu_Cache(_ui: &mut Ui) {
    trap_R_RegisterShaderNoMip(ART_FRAMEL);
    trap_R_RegisterShaderNoMip(ART_FRAMER);
    trap_R_RegisterShaderNoMip(ART_BACK0);
    trap_R_RegisterShaderNoMip(ART_BACK1);
}

/*
===============
UI_SoundOptionsMenu
===============
*/
pub fn UI_SoundOptionsMenu(ui: &mut Ui) {
    let soundOptionsInfo = UI_SoundOptionsMenu_Init(ui);
    UI_PushMenu(ui, Menu::from(soundOptionsInfo));
    ui.with_top(|ui, m| Menu_SetCursorToItem(ui, m, soundOptionsInfo_t::sound));
}
