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

const MAIN_BANNER_MODEL: &CStr = c"models/mapobjects/banner/banner5.md3";
const MAIN_MENU_VERTICAL_SPACING: c_int = 34;

q3zero::zeroable! {
#[derive(Copy, Clone)]
pub struct mainmenu_t {
    pub menu: menuframework_s,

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
}

q3zero::zeroable! {
#[derive(Copy, Clone)]
pub struct errorMessage_t {
    pub menu: menuframework_s,
    errorMessage: [c_char; 4096],
}
}

q3zero::zeroable! {
/// s_main and s_errorMessage: the state of both menus (Main_MenuDraw
/// draws either, reading both)
#[derive(Clone)]
pub struct MainMenus {
    pub main: mainmenu_t,
    pub error: errorMessage_t,
    /// whether this box is the error message's menu (Menu::ErrorMessage):
    /// its framework is `error.menu`, else `main.menu`
    pub isError: bool,
}
}

/// The main menu's items are mainmenu_t's (the error message's menu has none)
impl MenuItems for MainMenus {
    fn frame(&mut self) -> &mut menuframework_s {
        if self.isError {
            &mut self.error.menu
        } else {
            &mut self.main.menu
        }
    }
    fn item(&mut self, id: ItemId) -> ItemMut<'_> {
        self.main.item(id)
    }
    fn as_any(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

// mainmenu_t's items, by their ItemId constants (`mainmenu_t::singleplayer` ...)
menu_items! { mainmenu_t { singleplayer: Text, multiplayer: Text, setup: Text, demos: Text, cinematics: Text, teamArena: Text, mods: Text, exit: Text } }

/*
=================
MainMenu_ExitAction
=================
*/
fn MainMenu_ExitAction(ui: &mut Ui, result: qboolean) {
    if result == 0 {
        return;
    }
    UI_PopMenu(ui);
    UI_CreditMenu(ui);
}

/*
=================
Main_MenuEvent
=================
*/
pub fn Main_MenuEvent(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }

    match m.common(id).id {
        ID_SINGLEPLAYER => UI_SPLevelMenu(ui),

        ID_MULTIPLAYER => UI_ArenaServersMenu(ui),

        ID_SETUP => UI_SetupMenu(ui),

        ID_DEMOS => UI_DemosMenu(ui),

        ID_CINEMATICS => UI_CinematicsMenu(ui),

        ID_MODS => UI_ModsMenu(ui),

        ID_TEAMARENA => {
            trap_Cvar_Set(c"fs_game", c"missionpack");
            trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"vid_restart;");
        }

        ID_EXIT => UI_ConfirmMenu(ui, c"EXIT GAME?", None, Some(MainMenu_ExitAction)),
        _ => {}
    }
}

/*
===============
MainMenu_Cache
===============
*/
pub fn MainMenu_Cache(s_main: &mut mainmenu_t) {
    s_main.bannerModel = trap_R_RegisterModel(MAIN_BANNER_MODEL);
}

pub fn ErrorMessage_Key(ui: &mut Ui, _m: &mut dyn MenuItems, _key: c_int) -> sfxHandle_t {
    trap_Cvar_Set(c"com_errorMessage", c"");
    UI_MainMenu(ui);
    ui.qm.menu_null_sound
}

/*
===============
Main_MenuDraw
TTimo: this function is common to the main menu and errorMessage menu
===============
*/
fn Main_MenuDraw(ui: &mut Ui, m: &mut dyn MenuItems) {
    let mm = m.state::<MainMenus>();
    let bannerModel = mm.main.bannerModel;
    let errorMessage = cstr(&mm.error.errorMessage).to_owned();
    let mut refdef: refdef_t;
    let mut ent: refEntity_t;
    let mut origin: vec3_t = [0.0; 3];
    let mut adjust: f32;
    let mut x: f32;
    let mut y: f32;
    let mut w: f32;
    let mut h: f32;
    let color: vec4_t = [0.5, 0.0, 0.0, 1.0];

    // setup the refdef

    refdef = refdef_t::default();

    refdef.rdflags = RDF_NOWORLDMODEL as c_int;

    AxisClear(&mut refdef.viewaxis);

    x = 0.0;
    y = 0.0;
    w = 640.0;
    h = 120.0;
    UI_AdjustFrom640(ui, &mut x, &mut y, &mut w, &mut h);
    refdef.x = c_ftoi(x);
    refdef.y = c_ftoi(y);
    refdef.width = c_ftoi(w);
    refdef.height = c_ftoi(h);

    adjust = 0.0; // JDC: Kenneth asked me to stop this 1.0 * sin( (float)uis.realtime / 1000 );
    refdef.fov_x = 60.0 + adjust;
    refdef.fov_y = 19.6875 + adjust;

    refdef.time = ui.uis.realtime;

    origin[0] = 300.0;
    origin[1] = 0.0;
    origin[2] = -32.0;

    trap_R_ClearScene();

    // add the model

    ent = q3zero::zeroed();

    adjust = 5.0 * sin(ui.uis.realtime as f32 / 5000.0);
    let angles: vec3_t = [0.0, 180.0 + adjust, 0.0];
    AnglesToAxis(&angles, &mut ent.axis);
    ent.hModel = bannerModel;
    ent.origin = origin;
    ent.lightingOrigin = origin;
    ent.renderfx = (RF_LIGHTING_ORIGIN | RF_NOSHADOW) as c_int;
    ent.oldorigin = ent.origin;

    trap_R_AddRefEntityToScene(&ent);

    trap_R_RenderScene(&refdef);

    if !errorMessage.as_bytes().is_empty() {
        UI_DrawProportionalString_AutoWrapped(
            ui,
            320,
            192,
            600,
            20,
            &errorMessage,
            UI_CENTER | UI_SMALLFONT | UI_DROPSHADOW,
            &menu_text_color,
        );
    } else {
        // standard menu drawing
        Menu_Draw(ui, m);
    }

    if ui.uis.demoversion != 0 {
        UI_DrawProportionalString(
            ui,
            320,
            372,
            c"DEMO      FOR MATURE AUDIENCES      DEMO",
            UI_CENTER | UI_SMALLFONT,
            &color,
        );
        UI_DrawString(
            ui,
            320,
            400,
            c"Quake III Arena(c) 1999-2000, Id Software, Inc.  All Rights Reserved",
            UI_CENTER | UI_SMALLFONT,
            &color,
        );
    } else {
        UI_DrawString(
            ui,
            320,
            450,
            c"Quake III Arena(c) 1999-2000, Id Software, Inc.  All Rights Reserved",
            UI_CENTER | UI_SMALLFONT,
            &color,
        );
    }
}

/*
===============
UI_TeamArenaExists
===============
*/
fn UI_TeamArenaExists() -> bool {
    let mut dirlist = [0 as c_char; 2048];
    let mut dirptr: usize;
    let mut dirlen: usize;

    let numdirs: c_int = trap_FS_GetFileList(c"$modlist", c"", &mut dirlist);
    dirptr = 0;
    for _ in 0..numdirs {
        let dir = match dirlist.get(dirptr..) {
            Some(d) => cstr(d),
            None => break,
        };
        dirlen = dir.to_bytes().len() + 1;
        let desc = match dirlist.get(dirptr + dirlen..) {
            Some(d) => cstr(d),
            None => break,
        };
        if Q_stricmp(&dir, c"missionpack") == 0 {
            return true;
        }
        dirptr += dirlen + desc.to_bytes().len() + 1;
    }
    false
}

/// One of the main menu's entries.
fn MainMenu_Item(t: &mut menutext_s, y: c_int, id: c_int, string: &'static CStr, style: c_int) {
    t.generic.type_ = MTYPE_PTEXT;
    t.generic.flags = QMF_CENTER_JUSTIFY | QMF_PULSEIFFOCUS;
    t.generic.x = 320;
    t.generic.y = y;
    t.generic.id = id;
    t.generic.callback = Some(Main_MenuEvent);
    t.string = ItemStr::Static(string);
    t.color = Some(&color_red);
    t.style = style;
}

/*
===============
UI_MainMenu

The main menu only comes up when not in a game,
so make sure that the attract loop server is down
and that local cinematics are killed
===============
*/
pub fn UI_MainMenu(ui: &mut Ui) {
    let mut y: c_int;
    let mut teamArena = false;
    let style: c_int = UI_CENTER | UI_DROPSHADOW;

    trap_Cvar_Set(c"sv_killserver", c"1");

    if ui.uis.demoversion == 0 && ui.cv.ui_cdkeychecked.integer == 0 {
        let mut key = [0 as c_char; 17];

        trap_GetCDKey(&mut key);
        if !trap_VerifyCDKey(&cstr(&key), None) {
            UI_CDKeyMenu(ui);
            return;
        }
    }

    // zero set all our globals
    let mut mm: Box<MainMenus> = Box::new(q3zero::zeroed());

    // com_errorMessage would need that too
    MainMenu_Cache(&mut mm.main);

    trap_Cvar_VariableStringBuffer(c"com_errorMessage", &mut mm.error.errorMessage);
    if !cstr(&mm.error.errorMessage).to_bytes().is_empty() {
        mm.isError = true;
        mm.error.menu.draw = Some(Main_MenuDraw);
        mm.error.menu.key = Some(ErrorMessage_Key);
        mm.error.menu.fullscreen = qtrue;
        mm.error.menu.wrapAround = qtrue;
        mm.error.menu.showlogo = qtrue;

        trap_Key_SetCatcher(KEYCATCH_UI);
        ui.clear_menus();
        UI_PushMenu(ui, Menu::ErrorMessage(mm));

        return;
    }

    mm.main.menu.draw = Some(Main_MenuDraw);
    mm.main.menu.fullscreen = qtrue;
    mm.main.menu.wrapAround = qtrue;
    mm.main.menu.showlogo = qtrue;

    y = 134;
    MainMenu_Item(&mut mm.main.singleplayer, y, ID_SINGLEPLAYER, c"SINGLE PLAYER", style);

    y += MAIN_MENU_VERTICAL_SPACING;
    MainMenu_Item(&mut mm.main.multiplayer, y, ID_MULTIPLAYER, c"MULTIPLAYER", style);

    y += MAIN_MENU_VERTICAL_SPACING;
    MainMenu_Item(&mut mm.main.setup, y, ID_SETUP, c"SETUP", style);

    y += MAIN_MENU_VERTICAL_SPACING;
    MainMenu_Item(&mut mm.main.demos, y, ID_DEMOS, c"DEMOS", style);

    y += MAIN_MENU_VERTICAL_SPACING;
    MainMenu_Item(&mut mm.main.cinematics, y, ID_CINEMATICS, c"CINEMATICS", style);

    if UI_TeamArenaExists() {
        teamArena = true;
        y += MAIN_MENU_VERTICAL_SPACING;
        MainMenu_Item(&mut mm.main.teamArena, y, ID_TEAMARENA, c"TEAM ARENA", style);
    }

    y += MAIN_MENU_VERTICAL_SPACING;
    MainMenu_Item(&mut mm.main.mods, y, ID_MODS, c"MODS", style);

    y += MAIN_MENU_VERTICAL_SPACING;
    MainMenu_Item(&mut mm.main.exit, y, ID_EXIT, c"EXIT", style);

    Menu_AddItem(&mut *mm, mainmenu_t::singleplayer);
    Menu_AddItem(&mut *mm, mainmenu_t::multiplayer);
    Menu_AddItem(&mut *mm, mainmenu_t::setup);
    Menu_AddItem(&mut *mm, mainmenu_t::demos);
    Menu_AddItem(&mut *mm, mainmenu_t::cinematics);
    if teamArena {
        Menu_AddItem(&mut *mm, mainmenu_t::teamArena);
    }
    Menu_AddItem(&mut *mm, mainmenu_t::mods);
    Menu_AddItem(&mut *mm, mainmenu_t::exit);

    trap_Key_SetCatcher(KEYCATCH_UI);
    ui.clear_menus();
    UI_PushMenu(ui, Menu::Main(mm));
}
