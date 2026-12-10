//! ui_setup.c: the setup menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const SETUP_MENU_VERTICAL_SPACING: c_int = 34;

const ART_BACK0: *const c_char = c!("menu/art/back_0");
const ART_BACK1: *const c_char = c!("menu/art/back_1");
const ART_FRAMEL: *const c_char = c!("menu/art/frame2_l");
const ART_FRAMER: *const c_char = c!("menu/art/frame1_r");

const ID_CUSTOMIZEPLAYER: c_int = 10;
const ID_CUSTOMIZECONTROLS: c_int = 11;
const ID_SYSTEMCONFIG: c_int = 12;
const ID_GAME: c_int = 13;
const ID_CDKEY: c_int = 14;
const ID_DEFAULTS: c_int = 17;
const ID_BACK: c_int = 18;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct setupMenuInfo_t {
    pub menu: menuframework_s,

    banner: menutext_s,
    framel: menubitmap_s,
    framer: menubitmap_s,
    setupplayer: menutext_s,
    setupcontrols: menutext_s,
    setupsystem: menutext_s,
    game: menutext_s,
    cdkey: menutext_s,
    //	menutext_s		load;
    //	menutext_s		save;
    defaults: menutext_s,
    back: menubitmap_s,
}

/*
=================
Setup_ResetDefaults_Action
=================
*/
fn Setup_ResetDefaults_Action(_ui: &mut Ui, result: qboolean) {
    if result == 0 {
        return;
    }
    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"exec default.cfg\n");
    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"cvar_restart\n");
    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"vid_restart\n");
}

/*
=================
Setup_ResetDefaults_Draw
=================
*/
unsafe fn Setup_ResetDefaults_Draw(ui: &mut Ui) {
    UI_DrawProportionalString(
        ui,
        SCREEN_WIDTH / 2,
        356 + PROP_HEIGHT * 0,
        c!("WARNING: This will reset *ALL*"),
        UI_CENTER | UI_SMALLFONT,
        color_yellow.as_ptr().cast_mut(),
    );
    UI_DrawProportionalString(
        ui,
        SCREEN_WIDTH / 2,
        356 + PROP_HEIGHT * 1,
        c!("options to their default values."),
        UI_CENTER | UI_SMALLFONT,
        color_yellow.as_ptr().cast_mut(),
    );
}

/*
===============
UI_SetupMenu_Event
===============
*/
unsafe fn UI_SetupMenu_Event(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }

    match (*(ptr as *mut menucommon_s)).id {
        ID_CUSTOMIZEPLAYER => UI_PlayerSettingsMenu(ui),

        ID_CUSTOMIZECONTROLS => UI_ControlsMenu(ui),

        ID_SYSTEMCONFIG => UI_GraphicsOptionsMenu(ui),

        ID_GAME => UI_PreferencesMenu(ui),

        ID_CDKEY => UI_CDKeyMenu(ui),

        //	case ID_LOAD: UI_LoadConfigMenu();
        //	case ID_SAVE: UI_SaveConfigMenu();
        ID_DEFAULTS => {
            UI_ConfirmMenu(ui, c!("SET TO DEFAULTS?"), Some(Setup_ResetDefaults_Draw), Some(Setup_ResetDefaults_Action))
        }

        ID_BACK => UI_PopMenu(ui),
        _ => {}
    }
}

/// One of the menu's entries.
unsafe fn UI_SetupMenu_Item(t: *mut menutext_s, y: c_int, id: c_int, string: *const c_char) {
    (*t).generic.type_ = MTYPE_PTEXT;
    (*t).generic.flags = QMF_CENTER_JUSTIFY | QMF_PULSEIFFOCUS;
    (*t).generic.x = 320;
    (*t).generic.y = y;
    (*t).generic.id = id;
    (*t).generic.callback = Some(UI_SetupMenu_Event);
    (*t).string = string as *mut c_char;
    (*t).color = color_red.as_ptr().cast_mut();
    (*t).style = UI_CENTER;
}

/*
===============
UI_SetupMenu_Init
===============
*/
unsafe fn UI_SetupMenu_Init() -> Box<setupMenuInfo_t> {
    let mut y: c_int;

    UI_SetupMenu_Cache();

    let mut setupMenuInfo_box: Box<setupMenuInfo_t> = Box::<setupMenuInfo_t>::new_zeroed().assume_init();
    let setupMenuInfo: *mut setupMenuInfo_t = &mut *setupMenuInfo_box;
    let m = &mut (*setupMenuInfo);
    m.menu.wrapAround = qtrue;
    m.menu.fullscreen = qtrue;

    m.banner.generic.type_ = MTYPE_BTEXT;
    m.banner.generic.x = 320;
    m.banner.generic.y = 16;
    m.banner.string = c!("SETUP") as *mut c_char;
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

    y = 134;
    UI_SetupMenu_Item(&mut m.setupplayer, y, ID_CUSTOMIZEPLAYER, c!("PLAYER"));

    y += SETUP_MENU_VERTICAL_SPACING;
    UI_SetupMenu_Item(&mut m.setupcontrols, y, ID_CUSTOMIZECONTROLS, c!("CONTROLS"));

    y += SETUP_MENU_VERTICAL_SPACING;
    UI_SetupMenu_Item(&mut m.setupsystem, y, ID_SYSTEMCONFIG, c!("SYSTEM"));

    y += SETUP_MENU_VERTICAL_SPACING;
    UI_SetupMenu_Item(&mut m.game, y, ID_GAME, c!("GAME OPTIONS"));

    y += SETUP_MENU_VERTICAL_SPACING;
    UI_SetupMenu_Item(&mut m.cdkey, y, ID_CDKEY, c!("CD Key"));

    if trap_Cvar_VariableValue(c"cl_paused") == 0.0 {
        // (#if 0: LOAD and SAVE)

        y += SETUP_MENU_VERTICAL_SPACING;
        UI_SetupMenu_Item(&mut m.defaults, y, ID_DEFAULTS, c!("DEFAULTS"));
    }

    m.back.generic.type_ = MTYPE_BITMAP;
    m.back.generic.name = ART_BACK0;
    m.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    m.back.generic.id = ID_BACK;
    m.back.generic.callback = Some(UI_SetupMenu_Event);
    m.back.generic.x = 0;
    m.back.generic.y = 480 - 64;
    m.back.width = 128;
    m.back.height = 64;
    m.back.focuspic = ART_BACK1 as *mut c_char;

    Menu_AddItem(&mut m.menu, addr_of_mut!(m.banner) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.framel) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.framer) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.setupplayer) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.setupcontrols) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.setupsystem) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.game) as *mut c_void);
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.cdkey) as *mut c_void);
    //	Menu_AddItem( &setupMenuInfo.menu, &setupMenuInfo.load );
    //	Menu_AddItem( &setupMenuInfo.menu, &setupMenuInfo.save );
    if trap_Cvar_VariableValue(c"cl_paused") == 0.0 {
        Menu_AddItem(&mut m.menu, addr_of_mut!(m.defaults) as *mut c_void);
    }
    Menu_AddItem(&mut m.menu, addr_of_mut!(m.back) as *mut c_void);

    setupMenuInfo_box
}

/*
=================
UI_SetupMenu_Cache
=================
*/
pub unsafe fn UI_SetupMenu_Cache() {
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FRAMEL));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FRAMER));
}

/*
===============
UI_SetupMenu
===============
*/
pub unsafe fn UI_SetupMenu(ui: &mut Ui) {
    let setupMenuInfo_box = UI_SetupMenu_Init();
    UI_PushMenu(ui, Menu::from(setupMenuInfo_box));
}
