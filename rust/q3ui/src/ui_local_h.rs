//! code/q3_ui/ui_local.h: the q3_ui types (menus, items, uiStatic_t, playerInfo_t) and the declarations of every q3_ui function and global. While a C file is not ported its functions and globals are declared here; porting it removes them.
//!
//! Generated from the C header with bindgen 0.73 (once, then kept here as
//! source), so the layouts are the C's. C enums are `c_int` with one
//! constant per enumerator.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/// ui_local.h redefines the API version to the old ui's
pub const UI_API_VERSION: i32 = 4;

pub const RCOLUMN_OFFSET: i32 = 16;
pub const LCOLUMN_OFFSET: i32 = -16;
pub const SLIDER_RANGE: i32 = 10;
pub const MAX_EDIT_LINE: i32 = 256;
pub const MAX_MENUDEPTH: i32 = 8;
pub const MAX_MENUITEMS: i32 = 64;
pub const MTYPE_NULL: i32 = 0;
pub const MTYPE_SLIDER: i32 = 1;
pub const MTYPE_ACTION: i32 = 2;
pub const MTYPE_SPINCONTROL: i32 = 3;
pub const MTYPE_FIELD: i32 = 4;
pub const MTYPE_RADIOBUTTON: i32 = 5;
pub const MTYPE_BITMAP: i32 = 6;
pub const MTYPE_TEXT: i32 = 7;
pub const MTYPE_SCROLLLIST: i32 = 8;
pub const MTYPE_PTEXT: i32 = 9;
pub const MTYPE_BTEXT: i32 = 10;
pub const QMF_BLINK: i32 = 1;
pub const QMF_SMALLFONT: i32 = 2;
pub const QMF_LEFT_JUSTIFY: i32 = 4;
pub const QMF_CENTER_JUSTIFY: i32 = 8;
pub const QMF_RIGHT_JUSTIFY: i32 = 16;
pub const QMF_NUMBERSONLY: i32 = 32;
pub const QMF_HIGHLIGHT: i32 = 64;
pub const QMF_HIGHLIGHT_IF_FOCUS: i32 = 128;
pub const QMF_PULSEIFFOCUS: i32 = 256;
pub const QMF_HASMOUSEFOCUS: i32 = 512;
pub const QMF_NOONOFFTEXT: i32 = 1024;
pub const QMF_MOUSEONLY: i32 = 2048;
pub const QMF_HIDDEN: i32 = 4096;
pub const QMF_GRAYED: i32 = 8192;
pub const QMF_INACTIVE: i32 = 16384;
pub const QMF_NODEFAULTINIT: i32 = 32768;
pub const QMF_OWNERDRAW: i32 = 65536;
pub const QMF_PULSE: i32 = 131072;
pub const QMF_LOWERCASE: i32 = 262144;
pub const QMF_UPPERCASE: i32 = 524288;
pub const QMF_SILENT: i32 = 1048576;
pub const QM_GOTFOCUS: i32 = 1;
pub const QM_LOSTFOCUS: i32 = 2;
pub const QM_ACTIVATED: i32 = 3;
pub const MAX_FAVORITESERVERS: i32 = 16;
pub type voidfunc_f = Option<unsafe extern "C" fn()>;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _tag_menuframework {
    pub cursor: c_int,
    pub cursor_prev: c_int,
    pub nitems: c_int,
    pub items: [*mut c_void; 64usize],
    pub draw: Option<unsafe extern "C" fn()>,
    pub key: Option<unsafe extern "C" fn(key: c_int) -> sfxHandle_t>,
    pub wrapAround: qboolean,
    pub fullscreen: qboolean,
    pub showlogo: qboolean,
}
pub type menuframework_s = _tag_menuframework;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct menucommon_s {
    pub type_: c_int,
    pub name: *const c_char,
    pub id: c_int,
    pub x: c_int,
    pub y: c_int,
    pub left: c_int,
    pub top: c_int,
    pub right: c_int,
    pub bottom: c_int,
    pub parent: *mut menuframework_s,
    pub menuPosition: c_int,
    pub flags: c_uint,
    pub callback: Option<
        unsafe extern "C" fn(self_: *mut c_void, event: c_int),
    >,
    pub statusbar: Option<unsafe extern "C" fn(self_: *mut c_void)>,
    pub ownerdraw: Option<unsafe extern "C" fn(self_: *mut c_void)>,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct mfield_t {
    pub cursor: c_int,
    pub scroll: c_int,
    pub widthInChars: c_int,
    pub buffer: [c_char; 256usize],
    pub maxchars: c_int,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct menufield_s {
    pub generic: menucommon_s,
    pub field: mfield_t,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct menuslider_s {
    pub generic: menucommon_s,
    pub minvalue: f32,
    pub maxvalue: f32,
    pub curvalue: f32,
    pub range: f32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct menulist_s {
    pub generic: menucommon_s,
    pub oldvalue: c_int,
    pub curvalue: c_int,
    pub numitems: c_int,
    pub top: c_int,
    pub itemnames: *mut *const c_char,
    pub width: c_int,
    pub height: c_int,
    pub columns: c_int,
    pub seperation: c_int,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct menuaction_s {
    pub generic: menucommon_s,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct menuradiobutton_s {
    pub generic: menucommon_s,
    pub curvalue: c_int,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct menubitmap_s {
    pub generic: menucommon_s,
    pub focuspic: *mut c_char,
    pub errorpic: *mut c_char,
    pub shader: qhandle_t,
    pub focusshader: qhandle_t,
    pub width: c_int,
    pub height: c_int,
    pub focuscolor: *mut f32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct menutext_s {
    pub generic: menucommon_s,
    pub string: *mut c_char,
    pub style: c_int,
    pub color: *mut f32,
}
///FIXME ripped from cg_local.h
#[repr(C)]
#[derive(Copy, Clone)]
pub struct lerpFrame_t {
    pub oldFrame: c_int,
    /// time when ->oldFrame was exactly on
    pub oldFrameTime: c_int,
    pub frame: c_int,
    /// time when ->frame will be exactly on
    pub frameTime: c_int,
    pub backlerp: f32,
    pub yawAngle: f32,
    pub yawing: qboolean,
    pub pitchAngle: f32,
    pub pitching: qboolean,
    /// may include ANIM_TOGGLEBIT
    pub animationNumber: c_int,
    pub animation: *mut animation_t,
    /// time when the first frame of the animation will be exact
    pub animationTime: c_int,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct playerInfo_t {
    /// model info
    pub legsModel: qhandle_t,
    pub legsSkin: qhandle_t,
    pub legs: lerpFrame_t,
    pub torsoModel: qhandle_t,
    pub torsoSkin: qhandle_t,
    pub torso: lerpFrame_t,
    pub headModel: qhandle_t,
    pub headSkin: qhandle_t,
    pub animations: [animation_t; 31usize],
    pub weaponModel: qhandle_t,
    pub barrelModel: qhandle_t,
    pub flashModel: qhandle_t,
    pub flashDlightColor: vec3_t,
    pub muzzleFlashTime: c_int,
    /// currently in use drawing parms
    pub viewAngles: vec3_t,
    pub moveAngles: vec3_t,
    pub currentWeapon: weapon_t,
    pub legsAnim: c_int,
    pub torsoAnim: c_int,
    /// animation vars
    pub weapon: weapon_t,
    pub lastWeapon: weapon_t,
    pub pendingWeapon: weapon_t,
    pub weaponTimer: c_int,
    pub pendingLegsAnim: c_int,
    pub torsoAnimationTimer: c_int,
    pub pendingTorsoAnim: c_int,
    pub legsAnimationTimer: c_int,
    pub chat: qboolean,
    pub newModel: qboolean,
    pub barrelSpinning: qboolean,
    pub barrelAngle: f32,
    pub barrelTime: c_int,
    pub realWeapon: c_int,
}
///
/// ui_atoms.c
///
#[repr(C)]
#[derive(Copy, Clone)]
pub struct uiStatic_t {
    pub frametime: c_int,
    pub realtime: c_int,
    pub cursorx: c_int,
    pub cursory: c_int,
    pub menusp: c_int,
    pub activemenu: *mut menuframework_s,
    pub stack: [*mut menuframework_s; 8usize],
    pub glconfig: glconfig_t,
    pub debug: qboolean,
    pub whiteShader: qhandle_t,
    pub menuBackShader: qhandle_t,
    pub menuBackNoLogoShader: qhandle_t,
    pub charset: qhandle_t,
    pub charsetProp: qhandle_t,
    pub charsetPropGlow: qhandle_t,
    pub charsetPropB: qhandle_t,
    pub cursor: qhandle_t,
    pub rb_on: qhandle_t,
    pub rb_off: qhandle_t,
    pub scale: f32,
    pub bias: f32,
    pub demoversion: qboolean,
    pub firstdraw: qboolean,
}
pub const AWARD_ACCURACY: awardType_t = 0;
pub const AWARD_IMPRESSIVE: awardType_t = 1;
pub const AWARD_EXCELLENT: awardType_t = 2;
pub const AWARD_GAUNTLET: awardType_t = 3;
pub const AWARD_FRAGS: awardType_t = 4;
pub const AWARD_PERFECT: awardType_t = 5;
///
/// ui_gameinfo.c
///
pub type awardType_t = c_int;
extern "C" {
    pub static mut ui_cdkey: vmCvar_t;
    pub fn Menu_Cache();
    pub fn Menu_Focus(m: *mut menucommon_s);
    pub fn Menu_AddItem(menu: *mut menuframework_s, item: *mut c_void);
    pub fn Menu_AdjustCursor(menu: *mut menuframework_s, dir: c_int);
    pub fn Menu_Draw(menu: *mut menuframework_s);
    pub fn Menu_ItemAtCursor(m: *mut menuframework_s) -> *mut c_void;
    pub fn Menu_ActivateItem(s: *mut menuframework_s, item: *mut menucommon_s) -> sfxHandle_t;
    pub fn Menu_SetCursor(s: *mut menuframework_s, cursor: c_int);
    pub fn Menu_SetCursorToItem(m: *mut menuframework_s, ptr: *mut c_void);
    pub fn Menu_DefaultKey(s: *mut menuframework_s, key: c_int) -> sfxHandle_t;
    pub fn Bitmap_Init(b: *mut menubitmap_s);
    pub fn Bitmap_Draw(b: *mut menubitmap_s);
    pub fn ScrollList_Draw(l: *mut menulist_s);
    pub fn ScrollList_Key(l: *mut menulist_s, key: c_int) -> sfxHandle_t;
    pub static mut menu_in_sound: sfxHandle_t;
    pub static mut menu_move_sound: sfxHandle_t;
    pub static mut menu_out_sound: sfxHandle_t;
    pub static mut menu_buzz_sound: sfxHandle_t;
    pub static mut menu_null_sound: sfxHandle_t;
    pub static mut weaponChangeSound: sfxHandle_t;
    pub static mut menu_text_color: vec4_t;
    pub static mut menu_grayed_color: vec4_t;
    pub static mut menu_dark_color: vec4_t;
    pub static mut menu_highlight_color: vec4_t;
    pub static mut menu_red_color: vec4_t;
    pub static mut menu_black_color: vec4_t;
    pub static mut menu_dim_color: vec4_t;
    pub static mut color_black: vec4_t;
    pub static mut color_white: vec4_t;
    pub static mut color_yellow: vec4_t;
    pub static mut color_blue: vec4_t;
    pub static mut color_orange: vec4_t;
    pub static mut color_red: vec4_t;
    pub static mut color_dim: vec4_t;
    pub static mut name_color: vec4_t;
    pub static mut list_color: vec4_t;
    pub static mut listbar_color: vec4_t;
    pub static mut text_color_disabled: vec4_t;
    pub static mut text_color_normal: vec4_t;
    pub static mut text_color_highlight: vec4_t;
    pub static mut ui_medalNames: [*mut c_char; 0usize];
    pub static mut ui_medalPicNames: [*mut c_char; 0usize];
    pub static mut ui_medalSounds: [*mut c_char; 0usize];
    ///
    /// ui_mfield.c
    ///
    pub fn MField_Clear(edit: *mut mfield_t);
    pub fn MField_KeyDownEvent(edit: *mut mfield_t, key: c_int);
    pub fn MField_CharEvent(edit: *mut mfield_t, ch: c_int);
    pub fn MField_Draw(
        edit: *mut mfield_t,
        x: c_int,
        y: c_int,
        style: c_int,
        color: *mut vec_t,
    );
    pub fn MenuField_Init(m: *mut menufield_s);
    pub fn MenuField_Draw(f: *mut menufield_s);
    pub fn MenuField_Key(m: *mut menufield_s, key: *mut c_int) -> sfxHandle_t;
    ///
    /// ui_menu.c
    ///
    pub fn MainMenu_Cache();
    pub fn UI_MainMenu();
    ///
    /// ui_credits.c
    ///
    pub fn UI_CreditMenu();
    ///
    /// ui_ingame.c
    ///
    pub fn InGame_Cache();
    pub fn UI_InGameMenu();
    ///
    /// ui_confirm.c
    ///
    pub fn ConfirmMenu_Cache();
    pub fn UI_ConfirmMenu(
        question: *const c_char,
        draw: Option<unsafe extern "C" fn()>,
        action: Option<unsafe extern "C" fn(result: qboolean)>,
    );
    pub fn UI_ConfirmMenu_Style(
        question: *const c_char,
        style: c_int,
        draw: Option<unsafe extern "C" fn()>,
        action: Option<unsafe extern "C" fn(result: qboolean)>,
    );
    pub fn UI_Message(lines: *mut *const c_char);
    ///
    /// ui_setup.c
    ///
    pub fn UI_SetupMenu_Cache();
    pub fn UI_SetupMenu();
    ///
    /// ui_team.c
    ///
    pub fn UI_TeamMainMenu();
    pub fn TeamMain_Cache();
    ///
    /// ui_connect.c
    ///
    pub fn UI_DrawConnectScreen(overlay: qboolean);
    ///
    /// ui_controls2.c
    ///
    pub fn UI_ControlsMenu();
    pub fn Controls_Cache();
    ///
    /// ui_demo2.c
    ///
    pub fn UI_DemosMenu();
    pub fn Demos_Cache();
    ///
    /// ui_cinematics.c
    ///
    pub fn UI_CinematicsMenu();
    pub fn UI_CinematicsMenu_f();
    pub fn UI_CinematicsMenu_Cache();
    ///
    /// ui_mods.c
    ///
    pub fn UI_ModsMenu();
    pub fn UI_ModsMenu_Cache();
    ///
    /// ui_cdkey.c
    ///
    pub fn UI_CDKeyMenu();
    pub fn UI_CDKeyMenu_Cache();
    pub fn UI_CDKeyMenu_f();
    ///
    /// ui_playermodel.c
    ///
    pub fn UI_PlayerModelMenu();
    pub fn PlayerModel_Cache();
    ///
    /// ui_playersettings.c
    ///
    pub fn UI_PlayerSettingsMenu();
    pub fn PlayerSettings_Cache();
    ///
    /// ui_preferences.c
    ///
    pub fn UI_PreferencesMenu();
    pub fn Preferences_Cache();
    ///
    /// ui_specifyleague.c
    ///
    pub fn UI_SpecifyLeagueMenu();
    pub fn SpecifyLeague_Cache();
    ///
    /// ui_specifyserver.c
    ///
    pub fn UI_SpecifyServerMenu();
    pub fn SpecifyServer_Cache();
    pub fn UI_ArenaServersMenu();
    pub fn ArenaServers_Cache();
    ///
    /// ui_startserver.c
    ///
    pub fn UI_StartServerMenu(multiplayer: qboolean);
    pub fn StartServer_Cache();
    pub fn ServerOptions_Cache();
    pub fn UI_BotSelectMenu(bot: *mut c_char);
    pub fn UI_BotSelectMenu_Cache();
    ///
    /// ui_serverinfo.c
    ///
    pub fn UI_ServerInfoMenu();
    pub fn ServerInfo_Cache();
    ///
    /// ui_video.c
    ///
    pub fn UI_GraphicsOptionsMenu();
    pub fn GraphicsOptions_Cache();
    pub fn DriverInfo_Cache();
    pub fn UI_DrawPlayer(
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        pi: *mut playerInfo_t,
        time: c_int,
    );
    pub fn UI_PlayerInfo_SetModel(pi: *mut playerInfo_t, model: *const c_char);
    pub fn UI_PlayerInfo_SetInfo(
        pi: *mut playerInfo_t,
        legsAnim: c_int,
        torsoAnim: c_int,
        viewAngles: *mut vec_t,
        moveAngles: *mut vec_t,
        weaponNum: weapon_t,
        chat: qboolean,
    );
    pub fn UI_RegisterClientModelname(
        pi: *mut playerInfo_t,
        modelSkinName: *const c_char,
    ) -> qboolean;
    pub fn UI_Init();
    pub fn UI_Shutdown();
    pub fn UI_KeyEvent(key: c_int, down: c_int);
    pub fn UI_MouseEvent(dx: c_int, dy: c_int);
    pub fn UI_Refresh(realtime: c_int);
    pub fn UI_ConsoleCommand(realTime: c_int) -> qboolean;
    pub fn UI_ClampCvar(min: f32, max: f32, value: f32) -> f32;
    pub fn UI_DrawNamedPic(
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        picname: *const c_char,
    );
    pub fn UI_DrawHandlePic(x: f32, y: f32, w: f32, h: f32, hShader: qhandle_t);
    pub fn UI_FillRect(x: f32, y: f32, width: f32, height: f32, color: *const f32);
    pub fn UI_DrawRect(x: f32, y: f32, width: f32, height: f32, color: *const f32);
    pub fn UI_UpdateScreen();
    pub fn UI_SetColor(rgba: *const f32);
    pub fn UI_LerpColor(a: *mut vec_t, b: *mut vec_t, c: *mut vec_t, t: f32);
    pub fn UI_DrawBannerString(
        x: c_int,
        y: c_int,
        str_: *const c_char,
        style: c_int,
        color: *mut vec_t,
    );
    pub fn UI_ProportionalSizeScale(style: c_int) -> f32;
    pub fn UI_DrawProportionalString(
        x: c_int,
        y: c_int,
        str_: *const c_char,
        style: c_int,
        color: *mut vec_t,
    );
    pub fn UI_DrawProportionalString_AutoWrapped(
        x: c_int,
        ystart: c_int,
        xmax: c_int,
        ystep: c_int,
        str_: *const c_char,
        style: c_int,
        color: *mut vec_t,
    );
    pub fn UI_ProportionalStringWidth(str_: *const c_char) -> c_int;
    pub fn UI_DrawString(
        x: c_int,
        y: c_int,
        str_: *const c_char,
        style: c_int,
        color: *mut vec_t,
    );
    pub fn UI_DrawChar(
        x: c_int,
        y: c_int,
        ch: c_int,
        style: c_int,
        color: *mut vec_t,
    );
    pub fn UI_CursorInRect(
        x: c_int,
        y: c_int,
        width: c_int,
        height: c_int,
    ) -> qboolean;
    pub fn UI_AdjustFrom640(x: *mut f32, y: *mut f32, w: *mut f32, h: *mut f32);
    pub fn UI_DrawTextBox(
        x: c_int,
        y: c_int,
        width: c_int,
        lines: c_int,
    );
    pub fn UI_IsFullscreen() -> qboolean;
    pub fn UI_SetActiveMenu(menu: uiMenuCommand_t);
    pub fn UI_PushMenu(menu: *mut menuframework_s);
    pub fn UI_PopMenu();
    pub fn UI_ForceMenuOff();
    pub fn UI_Argv(arg: c_int) -> *mut c_char;
    pub fn UI_Cvar_VariableString(var_name: *const c_char) -> *mut c_char;
    pub fn UI_StartDemoLoop();
    pub static mut m_entersound: qboolean;
    pub static mut uis: uiStatic_t;
    ///
    /// ui_spLevel.c
    ///
    pub fn UI_SPLevelMenu_Cache();
    pub fn UI_SPLevelMenu();
    pub fn UI_SPLevelMenu_f();
    pub fn UI_SPLevelMenu_ReInit();
    ///
    /// ui_spArena.c
    ///
    pub fn UI_SPArena_Start(arenaInfo: *const c_char);
    ///
    /// ui_spPostgame.c
    ///
    pub fn UI_SPPostgameMenu_Cache();
    pub fn UI_SPPostgameMenu_f();
    ///
    /// ui_spSkill.c
    ///
    pub fn UI_SPSkillMenu(arenaInfo: *const c_char);
    pub fn UI_SPSkillMenu_Cache();
    ///
    /// ui_addbots.c
    ///
    pub fn UI_AddBots_Cache();
    pub fn UI_AddBotsMenu();
    ///
    /// ui_removebots.c
    ///
    pub fn UI_RemoveBots_Cache();
    pub fn UI_RemoveBotsMenu();
    ///
    /// ui_teamorders.c
    ///
    pub fn UI_TeamOrdersMenu();
    pub fn UI_TeamOrdersMenu_f();
    pub fn UI_TeamOrdersMenu_Cache();
    ///
    /// ui_loadconfig.c
    ///
    pub fn UI_LoadConfig_Cache();
    pub fn UI_LoadConfigMenu();
    ///
    /// ui_saveconfig.c
    ///
    pub fn UI_SaveConfigMenu_Cache();
    pub fn UI_SaveConfigMenu();
    ///
    /// ui_display.c
    ///
    pub fn UI_DisplayOptionsMenu_Cache();
    pub fn UI_DisplayOptionsMenu();
    ///
    /// ui_sound.c
    ///
    pub fn UI_SoundOptionsMenu_Cache();
    pub fn UI_SoundOptionsMenu();
    ///
    /// ui_network.c
    ///
    pub fn UI_NetworkOptionsMenu_Cache();
    pub fn UI_NetworkOptionsMenu();
    pub fn UI_GetArenaInfoByNumber(num: c_int) -> *const c_char;
    pub fn UI_GetArenaInfoByMap(map: *const c_char) -> *const c_char;
    pub fn UI_GetSpecialArenaInfo(tag: *const c_char) -> *const c_char;
    pub fn UI_GetNumArenas() -> c_int;
    pub fn UI_GetNumSPArenas() -> c_int;
    pub fn UI_GetNumSPTiers() -> c_int;
    pub fn UI_GetBotInfoByNumber(num: c_int) -> *mut c_char;
    pub fn UI_GetBotInfoByName(name: *const c_char) -> *mut c_char;
    pub fn UI_GetNumBots() -> c_int;
    pub fn UI_GetBestScore(
        level: c_int,
        score: *mut c_int,
        skill: *mut c_int,
    );
    pub fn UI_SetBestScore(level: c_int, score: c_int);
    pub fn UI_TierCompleted(levelWon: c_int) -> c_int;
    pub fn UI_ShowTierVideo(tier: c_int) -> qboolean;
    pub fn UI_CanShowTierVideo(tier: c_int) -> qboolean;
    pub fn UI_GetCurrentGame() -> c_int;
    pub fn UI_NewGame();
    pub fn UI_LogAwardData(award: c_int, data: c_int);
    pub fn UI_GetAwardLevel(award: c_int) -> c_int;
    pub fn UI_SPUnlock_f();
    pub fn UI_SPUnlockMedals_f();
    pub fn UI_InitGameinfo();
    ///
    /// ui_rankings.c
    ///
    pub fn Rankings_DrawText(self_: *mut c_void);
    pub fn Rankings_DrawName(self_: *mut c_void);
    pub fn Rankings_DrawPassword(self_: *mut c_void);
    pub fn Rankings_Cache();
    pub fn UI_RankingsMenu();
    ///
    /// ui_login.c
    ///
    pub fn Login_Cache();
    pub fn UI_LoginMenu();
    ///
    /// ui_signup.c
    ///
    pub fn Signup_Cache();
    pub fn UI_SignupMenu();
    ///
    /// ui_rankstatus.c
    ///
    pub fn RankStatus_Cache();
    pub fn UI_RankStatusMenu();
}
