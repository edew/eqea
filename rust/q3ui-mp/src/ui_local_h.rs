//! code/ui/ui_local.h (missionpack): the ui module's own declarations (uiInfo_t,
//! the cvars, the functions of each C file).
//!
//! Generated from the C header with bindgen 0.73 (-DMISSIONPACK; once, then
//! kept here as source), so the layouts are the C's. C enums are `c_int`
//! with one constant per enumerator. The extern block declares what the C
//! files not yet ported define; a port removes its names from it. Many
//! declarations are q3_ui's, left in the header by id, with no definition.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const RCOLUMN_OFFSET: i32 = 16;
pub const LCOLUMN_OFFSET: i32 = -16;
pub const SLIDER_RANGE: i32 = 10;
pub const MAX_EDIT_LINE: i32 = 256;
pub const MAX_MENUDEPTH: i32 = 8;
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
pub const UI_NUMFX: i32 = 7;
pub const MAX_HEADS: i32 = 64;
pub const MAX_ALIASES: i32 = 64;
pub const MAX_HEADNAME: i32 = 32;
pub const MAX_TEAMS: i32 = 64;
pub const MAX_GAMETYPES: i32 = 16;
pub const MAX_MAPS: i32 = 128;
pub const MAX_SPMAPS: i32 = 16;
pub const PLAYERS_PER_TEAM: i32 = 5;
pub const MAX_ADDRESSLENGTH: i32 = 64;
pub const MAX_HOSTNAMELENGTH: i32 = 22;
pub const MAX_MAPNAMELENGTH: i32 = 16;
pub const MAX_STATUSLENGTH: i32 = 64;
pub const MAX_LISTBOXWIDTH: i32 = 59;
pub const UI_FONT_THRESHOLD: f64 = 0.1;
pub const MAX_DISPLAY_SERVERS: i32 = 2048;
pub const MAX_SERVERSTATUS_LINES: i32 = 128;
pub const MAX_SERVERSTATUS_TEXT: i32 = 1024;
pub const MAX_FOUNDPLAYER_SERVERS: i32 = 16;
pub const TEAM_MEMBERS: i32 = 5;
pub const GAMES_ALL: i32 = 0;
pub const GAMES_FFA: i32 = 1;
pub const GAMES_TEAMPLAY: i32 = 2;
pub const GAMES_TOURNEY: i32 = 3;
pub const GAMES_CTF: i32 = 4;
pub const MAPS_PER_TIER: i32 = 3;
pub const MAX_TIERS: i32 = 16;
pub const MAX_MODS: i32 = 64;
pub const MAX_DEMOS: i32 = 256;
pub const MAX_MOVIES: i32 = 256;
pub const MAX_PLAYERMODELS: i32 = 256;
pub const ASSET_BACKGROUND: &[u8; 13] = b"uiBackground\0";
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _tag_menuframework {
    pub cursor: c_int,
    pub cursor_prev: c_int,
    pub nitems: c_int,
    pub items: [*mut c_void; 96usize],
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
    pub animations: [animation_t; 37usize],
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
/// this is only used in the old ui, the new ui has it's own version
#[repr(C)]
#[derive(Copy, Clone)]
pub struct uiStatic_t {
    pub frametime: c_int,
    pub realtime: c_int,
    pub cursorx: c_int,
    pub cursory: c_int,
    pub glconfig: glconfig_t,
    pub debug: qboolean,
    pub whiteShader: qhandle_t,
    pub menuBackShader: qhandle_t,
    pub menuBackShader2: qhandle_t,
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
#[repr(C)]
#[derive(Copy, Clone)]
pub struct characterInfo {
    pub name: *const c_char,
    pub imageName: *const c_char,
    pub headImage: qhandle_t,
    pub base: *const c_char,
    pub active: qboolean,
    pub reference: c_int,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct aliasInfo {
    pub name: *const c_char,
    pub ai: *const c_char,
    pub action: *const c_char,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct teamInfo {
    pub teamName: *const c_char,
    pub imageName: *const c_char,
    pub teamMembers: [*const c_char; 5usize],
    pub teamIcon: qhandle_t,
    pub teamIcon_Metal: qhandle_t,
    pub teamIcon_Name: qhandle_t,
    pub cinematic: c_int,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct gameTypeInfo {
    pub gameType: *const c_char,
    pub gtEnum: c_int,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct mapInfo {
    pub mapName: *const c_char,
    pub mapLoadName: *const c_char,
    pub imageName: *const c_char,
    pub opponentName: *const c_char,
    pub teamMembers: c_int,
    pub typeBits: c_int,
    pub cinematic: c_int,
    pub timeToBeat: [c_int; 16usize],
    pub levelShot: qhandle_t,
    pub active: qboolean,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tierInfo {
    pub tierName: *const c_char,
    pub maps: [*const c_char; 3usize],
    pub gameTypes: [c_int; 3usize],
    pub mapHandles: [qhandle_t; 3usize],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct serverFilter_s {
    pub description: *const c_char,
    pub basedir: *const c_char,
}
pub type serverFilter_t = serverFilter_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct pinglist_t {
    pub adrstr: [c_char; 64usize],
    pub start: c_int,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct serverStatus_s {
    pub pingList: [pinglist_t; 32usize],
    pub numqueriedservers: c_int,
    pub currentping: c_int,
    pub nextpingtime: c_int,
    pub maxservers: c_int,
    pub refreshtime: c_int,
    pub numServers: c_int,
    pub sortKey: c_int,
    pub sortDir: c_int,
    pub lastCount: c_int,
    pub refreshActive: qboolean,
    pub currentServer: c_int,
    pub displayServers: [c_int; 2048usize],
    pub numDisplayServers: c_int,
    pub numPlayersOnServers: c_int,
    pub nextDisplayRefresh: c_int,
    pub nextSortTime: c_int,
    pub currentServerPreview: qhandle_t,
    pub currentServerCinematic: c_int,
    pub motdLen: c_int,
    pub motdWidth: c_int,
    pub motdPaintX: c_int,
    pub motdPaintX2: c_int,
    pub motdOffset: c_int,
    pub motdTime: c_int,
    pub motd: [c_char; 1024usize],
}
pub type serverStatus_t = serverStatus_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct pendingServer_t {
    pub adrstr: [c_char; 64usize],
    pub name: [c_char; 64usize],
    pub startTime: c_int,
    pub serverNum: c_int,
    pub valid: qboolean,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct pendingServerStatus_t {
    pub num: c_int,
    pub server: [pendingServer_t; 16usize],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct serverStatusInfo_t {
    pub address: [c_char; 64usize],
    pub lines: [[*mut c_char; 4usize]; 128usize],
    pub text: [c_char; 1024usize],
    pub pings: [c_char; 192usize],
    pub numLines: c_int,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct modInfo_t {
    pub modName: *const c_char,
    pub modDescr: *const c_char,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct uiInfo_t {
    pub uiDC: displayContextDef_t,
    pub newHighScoreTime: c_int,
    pub newBestTime: c_int,
    pub showPostGameTime: c_int,
    pub newHighScore: qboolean,
    pub demoAvailable: qboolean,
    pub soundHighScore: qboolean,
    pub characterCount: c_int,
    pub botIndex: c_int,
    pub characterList: [characterInfo; 64usize],
    pub aliasCount: c_int,
    pub aliasList: [aliasInfo; 64usize],
    pub teamCount: c_int,
    pub teamList: [teamInfo; 64usize],
    pub numGameTypes: c_int,
    pub gameTypes: [gameTypeInfo; 16usize],
    pub numJoinGameTypes: c_int,
    pub joinGameTypes: [gameTypeInfo; 16usize],
    pub redBlue: c_int,
    pub playerCount: c_int,
    pub myTeamCount: c_int,
    pub teamIndex: c_int,
    pub playerRefresh: c_int,
    pub playerIndex: c_int,
    pub playerNumber: c_int,
    pub teamLeader: qboolean,
    pub playerNames: [[c_char; 32usize]; 64usize],
    pub teamNames: [[c_char; 32usize]; 64usize],
    pub teamClientNums: [c_int; 64usize],
    pub mapCount: c_int,
    pub mapList: [mapInfo; 128usize],
    pub tierCount: c_int,
    pub tierList: [tierInfo; 16usize],
    pub skillIndex: c_int,
    pub modList: [modInfo_t; 64usize],
    pub modCount: c_int,
    pub modIndex: c_int,
    pub demoList: [*const c_char; 256usize],
    pub demoCount: c_int,
    pub demoIndex: c_int,
    pub movieList: [*const c_char; 256usize],
    pub movieCount: c_int,
    pub movieIndex: c_int,
    pub previewMovie: c_int,
    pub serverStatus: serverStatus_t,
    /// for the showing the status of a server
    pub serverStatusAddress: [c_char; 64usize],
    pub serverStatusInfo: serverStatusInfo_t,
    pub nextServerStatusRefresh: c_int,
    /// to retrieve the status of server to find a player
    pub pendingServerStatus: pendingServerStatus_t,
    pub findPlayerName: [c_char; 1024usize],
    pub foundPlayerServerAddresses: [[c_char; 64usize]; 16usize],
    pub foundPlayerServerNames: [[c_char; 64usize]; 16usize],
    pub currentFoundPlayerServer: c_int,
    pub numFoundPlayerServers: c_int,
    pub nextFindPlayerRefresh: c_int,
    pub currentCrosshair: c_int,
    pub startPostGameTime: c_int,
    pub newHighScoreSound: sfxHandle_t,
    pub q3HeadCount: c_int,
    pub q3HeadNames: [[c_char; 64usize]; 256usize],
    pub q3HeadIcons: [qhandle_t; 256usize],
    pub q3SelectedHead: c_int,
    pub effectsColor: c_int,
    pub inGameLoad: qboolean,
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
/// for tracking sp game info in Team Arena
#[repr(C)]
#[derive(Copy, Clone)]
pub struct postGameInfo_s {
    pub score: c_int,
    pub redScore: c_int,
    pub blueScore: c_int,
    pub perfects: c_int,
    pub accuracy: c_int,
    pub impressives: c_int,
    pub excellents: c_int,
    pub defends: c_int,
    pub assists: c_int,
    pub gauntlets: c_int,
    pub captures: c_int,
    pub time: c_int,
    pub timeBonus: c_int,
    pub shutoutBonus: c_int,
    pub skillBonus: c_int,
    pub baseScore: c_int,
}
/// for tracking sp game info in Team Arena
pub type postGameInfo_t = postGameInfo_s;
extern "C" {
    /// global display context
    pub static mut ui_ffa_fraglimit: vmCvar_t;
    pub static mut ui_ffa_timelimit: vmCvar_t;
    pub static mut ui_tourney_fraglimit: vmCvar_t;
    pub static mut ui_tourney_timelimit: vmCvar_t;
    pub static mut ui_team_fraglimit: vmCvar_t;
    pub static mut ui_team_timelimit: vmCvar_t;
    pub static mut ui_team_friendly: vmCvar_t;
    pub static mut ui_ctf_capturelimit: vmCvar_t;
    pub static mut ui_ctf_timelimit: vmCvar_t;
    pub static mut ui_ctf_friendly: vmCvar_t;
    pub static mut ui_arenasFile: vmCvar_t;
    pub static mut ui_botsFile: vmCvar_t;
    pub static mut ui_spScores1: vmCvar_t;
    pub static mut ui_spScores2: vmCvar_t;
    pub static mut ui_spScores3: vmCvar_t;
    pub static mut ui_spScores4: vmCvar_t;
    pub static mut ui_spScores5: vmCvar_t;
    pub static mut ui_spAwards: vmCvar_t;
    pub static mut ui_spVideos: vmCvar_t;
    pub static mut ui_spSkill: vmCvar_t;
    pub static mut ui_spSelection: vmCvar_t;
    pub static mut ui_browserMaster: vmCvar_t;
    pub static mut ui_browserGameType: vmCvar_t;
    pub static mut ui_browserSortKey: vmCvar_t;
    pub static mut ui_browserShowFull: vmCvar_t;
    pub static mut ui_browserShowEmpty: vmCvar_t;
    pub static mut ui_brassTime: vmCvar_t;
    pub static mut ui_drawCrosshair: vmCvar_t;
    pub static mut ui_drawCrosshairNames: vmCvar_t;
    pub static mut ui_marks: vmCvar_t;
    pub static mut ui_server1: vmCvar_t;
    pub static mut ui_server2: vmCvar_t;
    pub static mut ui_server3: vmCvar_t;
    pub static mut ui_server4: vmCvar_t;
    pub static mut ui_server5: vmCvar_t;
    pub static mut ui_server6: vmCvar_t;
    pub static mut ui_server7: vmCvar_t;
    pub static mut ui_server8: vmCvar_t;
    pub static mut ui_server9: vmCvar_t;
    pub static mut ui_server10: vmCvar_t;
    pub static mut ui_server11: vmCvar_t;
    pub static mut ui_server12: vmCvar_t;
    pub static mut ui_server13: vmCvar_t;
    pub static mut ui_server14: vmCvar_t;
    pub static mut ui_server15: vmCvar_t;
    pub static mut ui_server16: vmCvar_t;
    pub static mut ui_cdkey: vmCvar_t;
    pub static mut ui_cdkeychecked: vmCvar_t;
    pub static mut ui_captureLimit: vmCvar_t;
    pub static mut ui_fragLimit: vmCvar_t;
    pub static mut ui_gameType: vmCvar_t;
    pub static mut ui_netGameType: vmCvar_t;
    pub static mut ui_actualNetGameType: vmCvar_t;
    pub static mut ui_joinGameType: vmCvar_t;
    pub static mut ui_netSource: vmCvar_t;
    pub static mut ui_serverFilterType: vmCvar_t;
    pub static mut ui_dedicated: vmCvar_t;
    pub static mut ui_opponentName: vmCvar_t;
    pub static mut ui_menuFiles: vmCvar_t;
    pub static mut ui_currentTier: vmCvar_t;
    pub static mut ui_currentMap: vmCvar_t;
    pub static mut ui_currentNetMap: vmCvar_t;
    pub static mut ui_mapIndex: vmCvar_t;
    pub static mut ui_currentOpponent: vmCvar_t;
    pub static mut ui_selectedPlayer: vmCvar_t;
    pub static mut ui_selectedPlayerName: vmCvar_t;
    pub static mut ui_lastServerRefresh_0: vmCvar_t;
    pub static mut ui_lastServerRefresh_1: vmCvar_t;
    pub static mut ui_lastServerRefresh_2: vmCvar_t;
    pub static mut ui_lastServerRefresh_3: vmCvar_t;
    pub static mut ui_singlePlayerActive: vmCvar_t;
    pub static mut ui_scoreAccuracy: vmCvar_t;
    pub static mut ui_scoreImpressives: vmCvar_t;
    pub static mut ui_scoreExcellents: vmCvar_t;
    pub static mut ui_scoreDefends: vmCvar_t;
    pub static mut ui_scoreAssists: vmCvar_t;
    pub static mut ui_scoreGauntlets: vmCvar_t;
    pub static mut ui_scoreScore: vmCvar_t;
    pub static mut ui_scorePerfect: vmCvar_t;
    pub static mut ui_scoreTeam: vmCvar_t;
    pub static mut ui_scoreBase: vmCvar_t;
    pub static mut ui_scoreTimeBonus: vmCvar_t;
    pub static mut ui_scoreSkillBonus: vmCvar_t;
    pub static mut ui_scoreShutoutBonus: vmCvar_t;
    pub static mut ui_scoreTime: vmCvar_t;
    pub static mut ui_smallFont: vmCvar_t;
    pub static mut ui_bigFont: vmCvar_t;
    pub static mut ui_serverStatusTimeOut: vmCvar_t;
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
    /// ui_main.c
    ///
    pub fn UI_Report();
    pub fn UI_Load();
    pub fn UI_LoadMenus(menuFile: *const c_char, reset: qboolean);
    pub fn _UI_SetActiveMenu(menu: uiMenuCommand_t);
    pub fn UI_AdjustTimeByGame(time: c_int) -> c_int;
    pub fn UI_ShowPostGame(newHigh: qboolean);
    pub fn UI_ClearScores();
    pub fn UI_LoadArenas();
    ///
    /// ui_menu.c
    ///
    pub fn MainMenu_Cache();
    pub fn UI_MainMenu();
    pub fn UI_RegisterCvars();
    pub fn UI_UpdateCvars();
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
    pub fn UI_PlayerInfo_SetModel(
        pi: *mut playerInfo_t,
        model: *const c_char,
        headmodel: *const c_char,
        teamName: *mut c_char,
    );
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
        headName: *const c_char,
        teamName: *const c_char,
    ) -> qboolean;
    pub static mut uiInfo: uiInfo_t;
    pub fn UI_Init();
    pub fn UI_Shutdown();
    pub fn UI_KeyEvent(key: c_int);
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
    pub fn UI_DrawTopBottom(x: f32, y: f32, w: f32, h: f32);
    pub fn UI_DrawSides(x: f32, y: f32, w: f32, h: f32);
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
    pub fn UI_LoadBestScores(map: *const c_char, game: c_int);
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
    pub fn UI_LoadBots();
    pub fn UI_GetBotNameByNumber(num: c_int) -> *mut c_char;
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
