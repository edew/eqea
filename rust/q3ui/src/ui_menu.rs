//! ui_menu.c: the main menu.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const ID_SINGLEPLAYER: c_int = 10;
const ID_MULTIPLAYER: c_int = 11;
const ID_SETUP: c_int = 12;
const ID_DEMOS: c_int = 13;
const ID_CINEMATICS: c_int = 14;
const ID_TEAMARENA: c_int = 15;
const ID_MODS: c_int = 16;
const ID_EXIT: c_int = 17;

const MAIN_BANNER_MODEL: *const c_char = c!("models/mapobjects/banner/banner5.md3");
const MAIN_MENU_VERTICAL_SPACING: c_int = 34;

#[repr(C)]
#[derive(Copy, Clone)]
struct mainmenu_t {
    menu: menuframework_s,

    singleplayer: menutext_s,
    multiplayer: menutext_s,
    setup: menutext_s,
    demos: menutext_s,
    cinematics: menutext_s,
    teamArena: menutext_s,
    mods: menutext_s,
    exit: menutext_s,

    bannerModel: qhandle_t,
}

static mut s_main: mainmenu_t = unsafe { std::mem::zeroed() };

#[repr(C)]
#[derive(Copy, Clone)]
struct errorMessage_t {
    menu: menuframework_s,
    errorMessage: [c_char; 4096],
}

static mut s_errorMessage: errorMessage_t = unsafe { std::mem::zeroed() };

/*
=================
MainMenu_ExitAction
=================
*/
unsafe extern "C" fn MainMenu_ExitAction(result: qboolean) {
    if result == 0 {
        return;
    }
    UI_PopMenu();
    UI_CreditMenu();
}

/*
=================
Main_MenuEvent
=================
*/
#[no_mangle]
pub unsafe extern "C" fn Main_MenuEvent(ptr: *mut c_void, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }

    match (*(ptr as *mut menucommon_s)).id {
        ID_SINGLEPLAYER => UI_SPLevelMenu(),

        ID_MULTIPLAYER => UI_ArenaServersMenu(),

        ID_SETUP => UI_SetupMenu(),

        ID_DEMOS => UI_DemosMenu(),

        ID_CINEMATICS => UI_CinematicsMenu(),

        ID_MODS => UI_ModsMenu(),

        ID_TEAMARENA => {
            trap_Cvar_Set(c!("fs_game"), c!("missionpack"));
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c!("vid_restart;"));
        }

        ID_EXIT => UI_ConfirmMenu(c!("EXIT GAME?"), None, Some(MainMenu_ExitAction)),
        _ => {}
    }
}

/*
===============
MainMenu_Cache
===============
*/
#[no_mangle]
pub unsafe extern "C" fn MainMenu_Cache() {
    s_main.bannerModel = trap_R_RegisterModel(MAIN_BANNER_MODEL);
}

#[no_mangle]
pub unsafe extern "C" fn ErrorMessage_Key(_key: c_int) -> sfxHandle_t {
    trap_Cvar_Set(c!("com_errorMessage"), c!(""));
    UI_MainMenu();
    menu_null_sound
}

/*
===============
Main_MenuDraw
TTimo: this function is common to the main menu and errorMessage menu
===============
*/
unsafe extern "C" fn Main_MenuDraw() {
    let mut refdef: refdef_t;
    let mut ent: refEntity_t;
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    let mut adjust: f32;
    let mut x: f32;
    let mut y: f32;
    let mut w: f32;
    let mut h: f32;
    let mut color: vec4_t = [0.5, 0.0, 0.0, 1.0];

    // setup the refdef

    refdef = std::mem::zeroed();

    refdef.rdflags = RDF_NOWORLDMODEL as c_int;

    AxisClear(refdef.viewaxis.as_mut_ptr());

    x = 0.0;
    y = 0.0;
    w = 640.0;
    h = 120.0;
    UI_AdjustFrom640(&mut x, &mut y, &mut w, &mut h);
    refdef.x = c_ftoi(x);
    refdef.y = c_ftoi(y);
    refdef.width = c_ftoi(w);
    refdef.height = c_ftoi(h);

    adjust = 0.0; // JDC: Kenneth asked me to stop this 1.0 * sin( (float)uis.realtime / 1000 );
    refdef.fov_x = 60.0 + adjust;
    refdef.fov_y = (19.6875 + adjust as f64) as f32;

    refdef.time = uis.realtime;

    origin[0] = 300.0;
    origin[1] = 0.0;
    origin[2] = -32.0;

    trap_R_ClearScene();

    // add the model

    ent = std::mem::zeroed();

    adjust = (5.0 * ((uis.realtime as f32 / 5000.0) as f64).sin()) as f32;
    VectorSet(angles.as_mut_ptr(), 0.0, 180.0 + adjust, 0.0);
    AnglesToAxis(angles.as_ptr(), ent.axis.as_mut_ptr());
    ent.hModel = s_main.bannerModel;
    VectorCopy(origin.as_ptr(), ent.origin.as_mut_ptr());
    VectorCopy(origin.as_ptr(), ent.lightingOrigin.as_mut_ptr());
    ent.renderfx = (RF_LIGHTING_ORIGIN | RF_NOSHADOW) as c_int;
    VectorCopy(ent.origin.as_ptr(), ent.oldorigin.as_mut_ptr());

    trap_R_AddRefEntityToScene(&ent);

    trap_R_RenderScene(&refdef);

    if strlen(s_errorMessage.errorMessage.as_ptr()) != 0 {
        UI_DrawProportionalString_AutoWrapped(
            320,
            192,
            600,
            20,
            s_errorMessage.errorMessage.as_ptr(),
            UI_CENTER | UI_SMALLFONT | UI_DROPSHADOW,
            menu_text_color.as_mut_ptr(),
        );
    } else {
        // standard menu drawing
        Menu_Draw(&mut s_main.menu);
    }

    if uis.demoversion != 0 {
        UI_DrawProportionalString(
            320,
            372,
            c!("DEMO      FOR MATURE AUDIENCES      DEMO"),
            UI_CENTER | UI_SMALLFONT,
            color.as_mut_ptr(),
        );
        UI_DrawString(
            320,
            400,
            c!("Quake III Arena(c) 1999-2000, Id Software, Inc.  All Rights Reserved"),
            UI_CENTER | UI_SMALLFONT,
            color.as_mut_ptr(),
        );
    } else {
        UI_DrawString(
            320,
            450,
            c!("Quake III Arena(c) 1999-2000, Id Software, Inc.  All Rights Reserved"),
            UI_CENTER | UI_SMALLFONT,
            color.as_mut_ptr(),
        );
    }
}

/*
===============
UI_TeamArenaExists
===============
*/
unsafe fn UI_TeamArenaExists() -> bool {
    let numdirs: c_int;
    let mut dirlist = [0 as c_char; 2048];
    let mut dirptr: *mut c_char;
    let mut descptr: *mut c_char;
    let mut dirlen: c_int;

    numdirs = trap_FS_GetFileList(c!("$modlist"), c!(""), dirlist.as_mut_ptr(), dirlist.len() as c_int);
    dirptr = dirlist.as_mut_ptr();
    for _ in 0..numdirs {
        dirlen = strlen(dirptr) as c_int + 1;
        descptr = dirptr.offset(dirlen as isize);
        if Q_stricmp(dirptr, c!("missionpack")) == 0 {
            return true;
        }
        dirptr = dirptr.offset((dirlen + strlen(descptr) as c_int + 1) as isize);
    }
    false
}

/// One of the main menu's entries.
unsafe fn MainMenu_Item(t: *mut menutext_s, y: c_int, id: c_int, string: *const c_char, style: c_int) {
    (*t).generic.type_ = MTYPE_PTEXT;
    (*t).generic.flags = QMF_CENTER_JUSTIFY | QMF_PULSEIFFOCUS;
    (*t).generic.x = 320;
    (*t).generic.y = y;
    (*t).generic.id = id;
    (*t).generic.callback = Some(Main_MenuEvent);
    (*t).string = string as *mut c_char;
    (*t).color = color_red.as_mut_ptr();
    (*t).style = style;
}

/*
===============
UI_MainMenu

The main menu only comes up when not in a game,
so make sure that the attract loop server is down
and that local cinematics are killed
===============
*/
#[no_mangle]
pub unsafe extern "C" fn UI_MainMenu() {
    let mut y: c_int;
    let mut teamArena = false;
    let style: c_int = UI_CENTER | UI_DROPSHADOW;

    trap_Cvar_Set(c!("sv_killserver"), c!("1"));

    if uis.demoversion == 0 && ui_cdkeychecked.integer == 0 {
        let mut key = [0 as c_char; 17];

        trap_GetCDKey(key.as_mut_ptr(), key.len() as c_int);
        if trap_VerifyCDKey(key.as_ptr(), null()) == qfalse {
            UI_CDKeyMenu();
            return;
        }
    }

    s_main = std::mem::zeroed();
    s_errorMessage = std::mem::zeroed();

    // com_errorMessage would need that too
    MainMenu_Cache();

    trap_Cvar_VariableStringBuffer(
        c!("com_errorMessage"),
        s_errorMessage.errorMessage.as_mut_ptr(),
        s_errorMessage.errorMessage.len() as c_int,
    );
    if strlen(s_errorMessage.errorMessage.as_ptr()) != 0 {
        s_errorMessage.menu.draw = Some(Main_MenuDraw);
        s_errorMessage.menu.key = Some(ErrorMessage_Key);
        s_errorMessage.menu.fullscreen = qtrue;
        s_errorMessage.menu.wrapAround = qtrue;
        s_errorMessage.menu.showlogo = qtrue;

        trap_Key_SetCatcher(KEYCATCH_UI);
        uis.menusp = 0;
        UI_PushMenu(&mut s_errorMessage.menu);

        return;
    }

    s_main.menu.draw = Some(Main_MenuDraw);
    s_main.menu.fullscreen = qtrue;
    s_main.menu.wrapAround = qtrue;
    s_main.menu.showlogo = qtrue;

    y = 134;
    MainMenu_Item(&mut s_main.singleplayer, y, ID_SINGLEPLAYER, c!("SINGLE PLAYER"), style);

    y += MAIN_MENU_VERTICAL_SPACING;
    MainMenu_Item(&mut s_main.multiplayer, y, ID_MULTIPLAYER, c!("MULTIPLAYER"), style);

    y += MAIN_MENU_VERTICAL_SPACING;
    MainMenu_Item(&mut s_main.setup, y, ID_SETUP, c!("SETUP"), style);

    y += MAIN_MENU_VERTICAL_SPACING;
    MainMenu_Item(&mut s_main.demos, y, ID_DEMOS, c!("DEMOS"), style);

    y += MAIN_MENU_VERTICAL_SPACING;
    MainMenu_Item(&mut s_main.cinematics, y, ID_CINEMATICS, c!("CINEMATICS"), style);

    if UI_TeamArenaExists() {
        teamArena = true;
        y += MAIN_MENU_VERTICAL_SPACING;
        MainMenu_Item(&mut s_main.teamArena, y, ID_TEAMARENA, c!("TEAM ARENA"), style);
    }

    y += MAIN_MENU_VERTICAL_SPACING;
    MainMenu_Item(&mut s_main.mods, y, ID_MODS, c!("MODS"), style);

    y += MAIN_MENU_VERTICAL_SPACING;
    MainMenu_Item(&mut s_main.exit, y, ID_EXIT, c!("EXIT"), style);

    Menu_AddItem(&mut s_main.menu, addr_of_mut!(s_main.singleplayer) as *mut c_void);
    Menu_AddItem(&mut s_main.menu, addr_of_mut!(s_main.multiplayer) as *mut c_void);
    Menu_AddItem(&mut s_main.menu, addr_of_mut!(s_main.setup) as *mut c_void);
    Menu_AddItem(&mut s_main.menu, addr_of_mut!(s_main.demos) as *mut c_void);
    Menu_AddItem(&mut s_main.menu, addr_of_mut!(s_main.cinematics) as *mut c_void);
    if teamArena {
        Menu_AddItem(&mut s_main.menu, addr_of_mut!(s_main.teamArena) as *mut c_void);
    }
    Menu_AddItem(&mut s_main.menu, addr_of_mut!(s_main.mods) as *mut c_void);
    Menu_AddItem(&mut s_main.menu, addr_of_mut!(s_main.exit) as *mut c_void);

    trap_Key_SetCatcher(KEYCATCH_UI);
    uis.menusp = 0;
    UI_PushMenu(&mut s_main.menu);
}
