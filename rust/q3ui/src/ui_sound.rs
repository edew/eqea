//! ui_sound.c: the sound options menu.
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
const ID_EFFECTSVOLUME: c_int = 14;
const ID_MUSICVOLUME: c_int = 15;
const ID_QUALITY: c_int = 16;
//#define ID_A3D				17
const ID_BACK: c_int = 18;

static quality_items: Table<[*const c_char; 3]> = Table([c!("Low"), c!("High"), null()]);

#[repr(C)]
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


/*
=================
UI_SoundOptionsMenu_Event
=================
*/
unsafe fn UI_SoundOptionsMenu_Event(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let soundOptionsInfo: *mut soundOptionsInfo_t = ui.menu::<soundOptionsInfo_t>();
    if event != QM_ACTIVATED {
        return;
    }

    match (*(ptr as *mut menucommon_s)).id {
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
            trap_Cvar_SetValue(c"s_volume", (*soundOptionsInfo).sfxvolume.curvalue / 10.0);
        }

        ID_MUSICVOLUME => {
            trap_Cvar_SetValue(c"s_musicvolume", (*soundOptionsInfo).musicvolume.curvalue / 10.0);
        }

        ID_QUALITY => {
            if (*soundOptionsInfo).quality.curvalue != 0 {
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
unsafe fn UI_SoundOptionsMenu_Tab(t: *mut menutext_s, flags: c_uint, id: c_int, y: c_int, string: *const c_char) {
    (*t).generic.type_ = MTYPE_PTEXT;
    (*t).generic.flags = flags;
    (*t).generic.id = id;
    (*t).generic.callback = Some(UI_SoundOptionsMenu_Event);
    (*t).generic.x = 216;
    (*t).generic.y = y;
    (*t).string = string as *mut c_char;
    (*t).style = UI_RIGHT;
    (*t).color = color_red.as_ptr().cast_mut();
}

/*
===============
UI_SoundOptionsMenu_Init
===============
*/
unsafe fn UI_SoundOptionsMenu_Init() -> Box<soundOptionsInfo_t> {
    let mut y: c_int;

    let mut soundOptionsInfo_box: Box<soundOptionsInfo_t> = Box::<soundOptionsInfo_t>::new_zeroed().assume_init();
    let soundOptionsInfo: *mut soundOptionsInfo_t = &mut *soundOptionsInfo_box;

    UI_SoundOptionsMenu_Cache();
    let m = &mut (*soundOptionsInfo);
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

    UI_SoundOptionsMenu_Tab(
        &mut m.graphics,
        QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS,
        ID_GRAPHICS,
        240 - 2 * PROP_HEIGHT,
        c!("GRAPHICS"),
    );
    UI_SoundOptionsMenu_Tab(
        &mut m.display,
        QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS,
        ID_DISPLAY,
        240 - PROP_HEIGHT,
        c!("DISPLAY"),
    );
    UI_SoundOptionsMenu_Tab(&mut m.sound, QMF_RIGHT_JUSTIFY, ID_SOUND, 240, c!("SOUND"));
    UI_SoundOptionsMenu_Tab(
        &mut m.network,
        QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS,
        ID_NETWORK,
        240 + PROP_HEIGHT,
        c!("NETWORK"),
    );

    y = c_dtoi(240.0 - 1.5 * (BIGCHAR_HEIGHT + 2) as f64);
    m.sfxvolume.generic.type_ = MTYPE_SLIDER;
    m.sfxvolume.generic.name = c!("Effects Volume:");
    m.sfxvolume.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    m.sfxvolume.generic.callback = Some(UI_SoundOptionsMenu_Event);
    m.sfxvolume.generic.id = ID_EFFECTSVOLUME;
    m.sfxvolume.generic.x = 400;
    m.sfxvolume.generic.y = y;
    m.sfxvolume.minvalue = 0.0;
    m.sfxvolume.maxvalue = 10.0;

    y += BIGCHAR_HEIGHT + 2;
    m.musicvolume.generic.type_ = MTYPE_SLIDER;
    m.musicvolume.generic.name = c!("Music Volume:");
    m.musicvolume.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    m.musicvolume.generic.callback = Some(UI_SoundOptionsMenu_Event);
    m.musicvolume.generic.id = ID_MUSICVOLUME;
    m.musicvolume.generic.x = 400;
    m.musicvolume.generic.y = y;
    m.musicvolume.minvalue = 0.0;
    m.musicvolume.maxvalue = 10.0;

    y += BIGCHAR_HEIGHT + 2;
    m.quality.generic.type_ = MTYPE_SPINCONTROL;
    m.quality.generic.name = c!("Sound Quality:");
    m.quality.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    m.quality.generic.callback = Some(UI_SoundOptionsMenu_Event);
    m.quality.generic.id = ID_QUALITY;
    m.quality.generic.x = 400;
    m.quality.generic.y = y;
    m.quality.itemnames = quality_items.as_ptr().cast_mut();

    // (the A3D radio button, commented out)

    m.back.generic.type_ = MTYPE_BITMAP;
    m.back.generic.name = ART_BACK0;
    m.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.back.generic.callback = Some(UI_SoundOptionsMenu_Event);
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
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.sfxvolume) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.musicvolume) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.quality) as *mut c_void);
    //	Menu_AddItem( &soundOptionsInfo.menu, ( void * ) &soundOptionsInfo.a3d );
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.back) as *mut c_void);

    m.sfxvolume.curvalue = trap_Cvar_VariableValue(c"s_volume") * 10.0;
    m.musicvolume.curvalue = trap_Cvar_VariableValue(c"s_musicvolume") * 10.0;
    m.quality.curvalue = (trap_Cvar_VariableValue(c"s_compression") == 0.0) as c_int;
    //	soundOptionsInfo.a3d.curvalue = (int)trap_Cvar_VariableValue( "s_usingA3D" );

    soundOptionsInfo_box
}

/*
===============
UI_SoundOptionsMenu_Cache
===============
*/
pub unsafe fn UI_SoundOptionsMenu_Cache() {
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FRAMEL));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FRAMER));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK1));
}

/*
===============
UI_SoundOptionsMenu
===============
*/
pub unsafe fn UI_SoundOptionsMenu(ui: &mut Ui) {
    let mut soundOptionsInfo_box = UI_SoundOptionsMenu_Init();
    let soundOptionsInfo: *mut soundOptionsInfo_t = &raw mut *soundOptionsInfo_box;
    UI_PushMenu(ui, Menu::from(soundOptionsInfo_box));
    Menu_SetCursorToItem(ui, &mut (*soundOptionsInfo).menu, addr_of_mut!((*soundOptionsInfo).sound) as *mut c_void);
}
