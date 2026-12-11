//! code/ui/ui_local.h (missionpack): the ui module's own types and
//! constants (uiInfo_t and what it holds).
//!
//! Generated from the C header with bindgen 0.73 (-DMISSIONPACK; once, then
//! kept here as source), so the layouts are the C's. C enums are `c_int`
//! with one constant per enumerator. The q3_ui declarations id left in
//! the header (menu framework types, uiStatic_t, functions nothing defines)
//! and the constants nothing uses are left out.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const MAX_HEADS: i32 = 64;
pub const MAX_ALIASES: i32 = 64;
pub const MAX_TEAMS: i32 = 64;
pub const MAX_GAMETYPES: i32 = 16;
pub const MAX_MAPS: i32 = 128;
pub const PLAYERS_PER_TEAM: i32 = 5;
pub const MAX_DISPLAY_SERVERS: i32 = 2048;
pub const MAX_SERVERSTATUS_LINES: i32 = 128;
pub const MAX_FOUNDPLAYER_SERVERS: i32 = 16;
pub const TEAM_MEMBERS: i32 = 5;
pub const MAPS_PER_TIER: i32 = 3;
pub const MAX_MODS: i32 = 64;
pub const MAX_DEMOS: i32 = 256;
pub const MAX_MOVIES: i32 = 256;
pub const MAX_PLAYERMODELS: i32 = 256;
pub const ASSET_BACKGROUND: &[u8; 13] = b"uiBackground\0";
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
    /// in the playerInfo_t's animations
    pub animation: Idx,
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
/// The C's uiInfo_t. The lists whose length was a separate count are
/// Vecs; the others keep the C's arrays and counts.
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
    /// up to MAX_ALIASES
    pub aliasList: Vec<aliasInfo>,
    /// up to MAX_TEAMS
    pub teamList: Vec<teamInfo>,
    /// up to MAX_GAMETYPES
    pub gameTypes: Vec<gameTypeInfo>,
    /// up to MAX_GAMETYPES
    pub joinGameTypes: Vec<gameTypeInfo>,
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
    /// (nothing fills it, in the C too)
    pub tierList: Vec<tierInfo>,
    pub skillIndex: c_int,
    /// up to MAX_MODS
    pub modList: Vec<modInfo_t>,
    pub modIndex: c_int,
    /// up to MAX_DEMOS
    pub demoList: Vec<*const c_char>,
    pub demoIndex: c_int,
    /// up to MAX_MOVIES
    pub movieList: Vec<*const c_char>,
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
impl uiInfo_t {
    /// All zeros, the C's initial value, with the lists empty.
    pub const fn new() -> uiInfo_t {
        let mut u = std::mem::MaybeUninit::<uiInfo_t>::zeroed();
        let p = u.as_mut_ptr();
        // SAFETY: the rest is plain C data (numbers, arrays, nullable
        // pointers and Option<fn>), for which all zeros is valid
        unsafe {
            std::ptr::addr_of_mut!((*p).aliasList).write(Vec::new());
            std::ptr::addr_of_mut!((*p).teamList).write(Vec::new());
            std::ptr::addr_of_mut!((*p).gameTypes).write(Vec::new());
            std::ptr::addr_of_mut!((*p).joinGameTypes).write(Vec::new());
            std::ptr::addr_of_mut!((*p).tierList).write(Vec::new());
            std::ptr::addr_of_mut!((*p).modList).write(Vec::new());
            std::ptr::addr_of_mut!((*p).demoList).write(Vec::new());
            std::ptr::addr_of_mut!((*p).movieList).write(Vec::new());
            u.assume_init()
        }
    }
}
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
