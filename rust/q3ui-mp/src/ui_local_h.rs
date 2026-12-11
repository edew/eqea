//! code/ui/ui_local.h (missionpack): the ui module's own types and
//! constants (uiInfo_t and what it holds).
//!
//! Generated from the C header with bindgen 0.73 (-DMISSIONPACK; once, then
//! kept here as source), then made safe: the strings are the string pool's
//! handles, the lists Vecs. C enums are `c_int` with one constant per
//! enumerator. The q3_ui declarations id left in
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
q3zero::zeroable!(lerpFrame_t);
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
q3zero::zeroable!(playerInfo_t);
#[derive(Copy, Clone, Default)]
pub struct characterInfo {
    pub name: Option<PStr>,
    pub imageName: Option<PStr>,
    pub headImage: qhandle_t,
    pub base: Option<PStr>,
    pub active: qboolean,
    pub reference: c_int,
}
#[derive(Copy, Clone, Default)]
pub struct aliasInfo {
    pub name: Option<PStr>,
    pub ai: Option<PStr>,
    pub action: Option<PStr>,
}
#[derive(Copy, Clone, Default)]
pub struct teamInfo {
    pub teamName: Option<PStr>,
    pub imageName: Option<PStr>,
    pub teamMembers: [Option<PStr>; 5usize],
    pub teamIcon: qhandle_t,
    pub teamIcon_Metal: qhandle_t,
    pub teamIcon_Name: qhandle_t,
    pub cinematic: c_int,
}
#[derive(Copy, Clone, Default)]
pub struct gameTypeInfo {
    pub gameType: Option<PStr>,
    pub gtEnum: c_int,
}
#[derive(Copy, Clone, Default)]
pub struct mapInfo {
    pub mapName: Option<PStr>,
    pub mapLoadName: Option<PStr>,
    pub imageName: Option<PStr>,
    pub opponentName: Option<PStr>,
    pub teamMembers: c_int,
    pub typeBits: c_int,
    pub cinematic: c_int,
    pub timeToBeat: [c_int; 16usize],
    pub levelShot: qhandle_t,
    pub active: qboolean,
}
#[derive(Copy, Clone, Default)]
pub struct tierInfo {
    pub tierName: Option<PStr>,
    pub maps: [Option<PStr>; 3usize],
    pub gameTypes: [c_int; 3usize],
    pub mapHandles: [qhandle_t; 3usize],
}
#[derive(Copy, Clone)]
pub struct pinglist_t {
    pub adrstr: [c_char; 64usize],
    pub start: c_int,
}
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
q3zero::zeroable!(serverStatus_s);
pub type serverStatus_t = serverStatus_s;
#[derive(Copy, Clone)]
pub struct pendingServer_t {
    pub adrstr: [c_char; 64usize],
    pub name: [c_char; 64usize],
    pub startTime: c_int,
    pub serverNum: c_int,
    pub valid: qboolean,
}
#[derive(Copy, Clone)]
pub struct pendingServerStatus_t {
    pub num: c_int,
    pub server: [pendingServer_t; 16usize],
}
q3zero::zeroable!(pendingServerStatus_t);
/// A server's status: its cvars and players as the browser's lines (the
/// C's lines pointed into its text and pings buffers; they are owned
/// strings here, up to MAX_SERVERSTATUS_LINES of them)
#[derive(Clone)]
pub struct serverStatusInfo_t {
    pub address: [c_char; 64usize],
    pub lines: Vec<[CString; 4usize]>,
}
impl Default for serverStatusInfo_t {
    fn default() -> Self {
        serverStatusInfo_t { address: [0; 64], lines: Vec::new() }
    }
}
#[derive(Copy, Clone, Default)]
pub struct modInfo_t {
    pub modName: Option<PStr>,
    pub modDescr: Option<PStr>,
}
/// The C's uiInfo_t. The lists whose length was a separate count are
/// Vecs; the others keep the C's arrays and counts.
pub struct uiInfo_t {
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
    pub demoList: Vec<Option<PStr>>,
    pub demoIndex: c_int,
    /// up to MAX_MOVIES
    pub movieList: Vec<Option<PStr>>,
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
    pub fn new() -> uiInfo_t {
        uiInfo_t {
            newHighScoreTime: 0,
            newBestTime: 0,
            showPostGameTime: 0,
            newHighScore: qfalse,
            demoAvailable: qfalse,
            soundHighScore: qfalse,
            characterCount: 0,
            botIndex: 0,
            characterList: std::array::from_fn(|_| characterInfo::default()),
            aliasList: Vec::new(),
            teamList: Vec::new(),
            gameTypes: Vec::new(),
            joinGameTypes: Vec::new(),
            redBlue: 0,
            playerCount: 0,
            myTeamCount: 0,
            teamIndex: 0,
            playerRefresh: 0,
            playerIndex: 0,
            playerNumber: 0,
            teamLeader: qfalse,
            playerNames: [[0; 32]; 64],
            teamNames: [[0; 32]; 64],
            teamClientNums: [0; 64],
            mapCount: 0,
            mapList: std::array::from_fn(|_| mapInfo::default()),
            tierList: Vec::new(),
            skillIndex: 0,
            modList: Vec::new(),
            modIndex: 0,
            demoList: Vec::new(),
            demoIndex: 0,
            movieList: Vec::new(),
            movieIndex: 0,
            previewMovie: 0,
            serverStatus: q3zero::zeroed(),
            serverStatusAddress: [0; 64],
            serverStatusInfo: serverStatusInfo_t::default(),
            nextServerStatusRefresh: 0,
            pendingServerStatus: q3zero::zeroed(),
            findPlayerName: [0; 1024],
            foundPlayerServerAddresses: [[0; 64]; 16],
            foundPlayerServerNames: [[0; 64]; 16],
            currentFoundPlayerServer: 0,
            numFoundPlayerServers: 0,
            nextFindPlayerRefresh: 0,
            currentCrosshair: 0,
            startPostGameTime: 0,
            newHighScoreSound: 0,
            q3HeadCount: 0,
            q3HeadNames: [[0; 64]; 256],
            q3HeadIcons: [0; 256],
            q3SelectedHead: 0,
            effectsColor: 0,
            inGameLoad: qfalse,
        }
    }
}
/// for tracking sp game info in Team Arena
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
q3zero::zeroable!(postGameInfo_s);
/// for tracking sp game info in Team Arena
pub type postGameInfo_t = postGameInfo_s;
