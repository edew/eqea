//! q_shared.h: the types, constants and macros every module shares with
//! the engine (playerState_t, entityState_t, usercmd_t, trace_t, ...).
//! The functions it declares are q_shared.c and q_math.c, which are in the
//! q3shared crate.
//!
//! The declarations were generated from the C header with bindgen 0.73
//! (once, then kept here as source), so the layouts are the C's; the
//! layout test in rust/q3ref-game checks them against the C. C enums are
//! `c_int` with one constant per enumerator (GCC makes an enum with no
//! negative enumerator `unsigned int`: where that matters the code says
//! so). The function-like macros and static inline functions are at the
//! end, written by hand.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const Q3_VERSION: &[u8; 9] = b"Q3 1.32b\0";
pub const MAX_TEAMNAME: i32 = 32;
pub const id386: i32 = 0;
pub const idppc: i32 = 0;
pub const idppc_altivec: i32 = 0;
pub const CPUSTRING: &[u8; 13] = b"linux-x86_64\0";
pub const PATH_SEP: u8 = 47u8;
pub const MAX_QINT: i32 = 2147483647;
pub const MIN_QINT: i32 = -2147483648;
pub const PITCH: i32 = 0;
pub const YAW: i32 = 1;
pub const ROLL: i32 = 2;
pub const MAX_STRING_CHARS: i32 = 1024;
pub const MAX_STRING_TOKENS: i32 = 1024;
pub const MAX_TOKEN_CHARS: i32 = 1024;
pub const MAX_INFO_STRING: i32 = 1024;
pub const MAX_INFO_KEY: i32 = 1024;
pub const MAX_INFO_VALUE: i32 = 1024;
pub const BIG_INFO_STRING: i32 = 8192;
pub const BIG_INFO_KEY: i32 = 8192;
pub const BIG_INFO_VALUE: i32 = 8192;
pub const MAX_QPATH: i32 = 64;
pub const MAX_OSPATH: i32 = 4096;
pub const MAX_NAME_LENGTH: i32 = 32;
pub const MAX_SAY_TEXT: i32 = 150;
pub const MAX_MAP_AREA_BYTES: i32 = 32;
pub const PROP_GAP_WIDTH: i32 = 3;
pub const PROP_SPACE_WIDTH: i32 = 8;
pub const PROP_HEIGHT: i32 = 27;
pub const PROP_SMALL_SIZE_SCALE: f64 = 0.75;
pub const BLINK_DIVISOR: i32 = 200;
pub const PULSE_DIVISOR: i32 = 75;
pub const UI_LEFT: i32 = 0;
pub const UI_CENTER: i32 = 1;
pub const UI_RIGHT: i32 = 2;
pub const UI_FORMATMASK: i32 = 7;
pub const UI_SMALLFONT: i32 = 16;
pub const UI_BIGFONT: i32 = 32;
pub const UI_GIANTFONT: i32 = 64;
pub const UI_DROPSHADOW: i32 = 2048;
pub const UI_BLINK: i32 = 4096;
pub const UI_INVERSE: i32 = 8192;
pub const UI_PULSE: i32 = 16384;
pub const CIN_system: i32 = 1;
pub const CIN_loop: i32 = 2;
pub const CIN_hold: i32 = 4;
pub const CIN_silent: i32 = 8;
pub const CIN_shader: i32 = 16;
pub const NUMVERTEXNORMALS: i32 = 162;
pub const SCREEN_WIDTH: i32 = 640;
pub const SCREEN_HEIGHT: i32 = 480;
pub const SMALLCHAR_WIDTH: i32 = 8;
pub const SMALLCHAR_HEIGHT: i32 = 16;
pub const BIGCHAR_WIDTH: i32 = 16;
pub const BIGCHAR_HEIGHT: i32 = 16;
pub const GIANTCHAR_WIDTH: i32 = 32;
pub const GIANTCHAR_HEIGHT: i32 = 48;
pub const Q_COLOR_ESCAPE: u8 = 94u8;
pub const COLOR_BLACK: u8 = 48u8;
pub const COLOR_RED: u8 = 49u8;
pub const COLOR_GREEN: u8 = 50u8;
pub const COLOR_YELLOW: u8 = 51u8;
pub const COLOR_BLUE: u8 = 52u8;
pub const COLOR_CYAN: u8 = 53u8;
pub const COLOR_MAGENTA: u8 = 54u8;
pub const COLOR_WHITE: u8 = 55u8;
pub const S_COLOR_BLACK: &[u8; 3] = b"^0\0";
pub const S_COLOR_RED: &[u8; 3] = b"^1\0";
pub const S_COLOR_GREEN: &[u8; 3] = b"^2\0";
pub const S_COLOR_YELLOW: &[u8; 3] = b"^3\0";
pub const S_COLOR_BLUE: &[u8; 3] = b"^4\0";
pub const S_COLOR_CYAN: &[u8; 3] = b"^5\0";
pub const S_COLOR_MAGENTA: &[u8; 3] = b"^6\0";
pub const S_COLOR_WHITE: &[u8; 3] = b"^7\0";
pub const nanmask: i32 = 2139095040;
pub const MAX_TOKENLENGTH: i32 = 1024;
pub const TT_STRING: i32 = 1;
pub const TT_LITERAL: i32 = 2;
pub const TT_NUMBER: i32 = 3;
pub const TT_NAME: i32 = 4;
pub const TT_PUNCTUATION: i32 = 5;
pub const CVAR_ARCHIVE: i32 = 1;
pub const CVAR_USERINFO: i32 = 2;
pub const CVAR_SERVERINFO: i32 = 4;
pub const CVAR_SYSTEMINFO: i32 = 8;
pub const CVAR_INIT: i32 = 16;
pub const CVAR_LATCH: i32 = 32;
pub const CVAR_ROM: i32 = 64;
pub const CVAR_USER_CREATED: i32 = 128;
pub const CVAR_TEMP: i32 = 256;
pub const CVAR_CHEAT: i32 = 512;
pub const CVAR_NORESTART: i32 = 1024;
pub const MAX_CVAR_VALUE_STRING: i32 = 256;
pub const PLANE_X: i32 = 0;
pub const PLANE_Y: i32 = 1;
pub const PLANE_Z: i32 = 2;
pub const PLANE_NON_AXIAL: i32 = 3;
pub const KEYCATCH_CONSOLE: i32 = 1;
pub const KEYCATCH_UI: i32 = 2;
pub const KEYCATCH_MESSAGE: i32 = 4;
pub const KEYCATCH_CGAME: i32 = 8;
pub const SNAPFLAG_RATE_DELAYED: i32 = 1;
pub const SNAPFLAG_NOT_ACTIVE: i32 = 2;
pub const SNAPFLAG_SERVERCOUNT: i32 = 4;
pub const MAX_CLIENTS: i32 = 64;
pub const MAX_LOCATIONS: i32 = 64;
pub const GENTITYNUM_BITS: i32 = 10;
pub const MAX_GENTITIES: i32 = 1024;
pub const ENTITYNUM_NONE: i32 = 1023;
pub const ENTITYNUM_WORLD: i32 = 1022;
pub const ENTITYNUM_MAX_NORMAL: i32 = 1022;
pub const MAX_MODELS: i32 = 256;
pub const MAX_SOUNDS: i32 = 256;
pub const MAX_CONFIGSTRINGS: i32 = 1024;
pub const CS_SERVERINFO: i32 = 0;
pub const CS_SYSTEMINFO: i32 = 1;
pub const RESERVED_CONFIGSTRINGS: i32 = 2;
pub const MAX_GAMESTATE_CHARS: i32 = 16000;
pub const MAX_STATS: i32 = 16;
pub const MAX_PERSISTANT: i32 = 16;
pub const MAX_POWERUPS: i32 = 16;
pub const MAX_WEAPONS: i32 = 16;
pub const MAX_PS_EVENTS: i32 = 2;
pub const PS_PMOVEFRAMECOUNTBITS: i32 = 6;
pub const BUTTON_ATTACK: i32 = 1;
pub const BUTTON_TALK: i32 = 2;
pub const BUTTON_USE_HOLDABLE: i32 = 4;
pub const BUTTON_GESTURE: i32 = 8;
pub const BUTTON_WALKING: i32 = 16;
pub const BUTTON_AFFIRMATIVE: i32 = 32;
pub const BUTTON_NEGATIVE: i32 = 64;
pub const BUTTON_GETFLAG: i32 = 128;
pub const BUTTON_GUARDBASE: i32 = 256;
pub const BUTTON_PATROL: i32 = 512;
pub const BUTTON_FOLLOWME: i32 = 1024;
pub const BUTTON_ANY: i32 = 2048;
pub const MOVE_RUN: i32 = 120;
pub const SOLID_BMODEL: i32 = 16777215;
pub const GLYPH_START: i32 = 0;
pub const GLYPH_END: i32 = 255;
pub const GLYPH_CHARSTART: i32 = 32;
pub const GLYPH_CHAREND: i32 = 127;
pub const GLYPHS_PER_FONT: i32 = 256;
pub const AS_LOCAL: i32 = 0;
pub const AS_MPLAYER: i32 = 1;
pub const AS_GLOBAL: i32 = 2;
pub const AS_FAVORITES: i32 = 3;
pub const MAX_GLOBAL_SERVERS: i32 = 4096;
pub const MAX_OTHER_SERVERS: i32 = 128;
pub const MAX_PINGREQUESTS: i32 = 32;
pub const MAX_SERVERSTATUSREQUESTS: i32 = 16;
pub const SAY_ALL: i32 = 0;
pub const SAY_TEAM: i32 = 1;
pub const SAY_TELL: i32 = 2;
pub const CDKEY_LEN: i32 = 16;
pub const CDCHKSUM_LEN: i32 = 2;
/// Reinterprets the bits of a float as an int and back.
#[repr(C)]
#[derive(Copy, Clone)]
pub union floatint_t {
    pub f: f32,
    pub i: c_int,
    pub ui: c_uint,
}
///=============================================================
pub type byte = c_uchar;
pub const qfalse: qboolean = 0;
pub const qtrue: qboolean = 1;
pub type qboolean = c_int;
pub type qhandle_t = c_int;
pub type sfxHandle_t = c_int;
pub type fileHandle_t = c_int;
pub type clipHandle_t = c_int;
/// don't return until completed, a VM should NEVER use this,
pub const EXEC_NOW: cbufExec_t = 0;
/// insert at current position, but don't run yet
pub const EXEC_INSERT: cbufExec_t = 1;
/// add to end of the command buffer (normal case)
pub const EXEC_APPEND: cbufExec_t = 2;
/// paramters for command buffer stuffing
pub type cbufExec_t = c_int;
pub const PRINT_ALL: printParm_t = 0;
/// only print when "developer 1"
pub const PRINT_DEVELOPER: printParm_t = 1;
pub const PRINT_WARNING: printParm_t = 2;
pub const PRINT_ERROR: printParm_t = 3;
/// print levels from renderer (FIXME: set up for game / cgame?)
pub type printParm_t = c_int;
/// exit the entire game with a popup window
pub const ERR_FATAL: errorParm_t = 0;
/// print to console and disconnect from game
pub const ERR_DROP: errorParm_t = 1;
/// don't kill server
pub const ERR_SERVERDISCONNECT: errorParm_t = 2;
/// client disconnected from the server
pub const ERR_DISCONNECT: errorParm_t = 3;
/// pop up the need-cd dialog
pub const ERR_NEED_CD: errorParm_t = 4;
/// parameters to the main Error routine
pub type errorParm_t = c_int;
pub const h_high: ha_pref = 0;
pub const h_low: ha_pref = 1;
pub const h_dontcare: ha_pref = 2;
pub type ha_pref = c_int;
///==============================================================
///
///MATHLIB
///
///==============================================================
pub type vec_t = f32;
pub type vec2_t = [vec_t; 2usize];
pub type vec3_t = [vec_t; 3usize];
pub type vec4_t = [vec_t; 4usize];
pub type vec5_t = [vec_t; 5usize];
pub type fixed4_t = c_int;
pub type fixed8_t = c_int;
pub type fixed16_t = c_int;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct pc_token_s {
    pub type_: c_int,
    pub subtype: c_int,
    pub intvalue: c_int,
    pub floatvalue: f32,
    pub string: [c_char; 1024usize],
}
pub type pc_token_t = pc_token_s;
pub const FS_READ: fsMode_t = 0;
pub const FS_WRITE: fsMode_t = 1;
pub const FS_APPEND: fsMode_t = 2;
pub const FS_APPEND_SYNC: fsMode_t = 3;
/// mode parm for FS_FOpenFile
pub type fsMode_t = c_int;
pub const FS_SEEK_CUR: fsOrigin_t = 0;
pub const FS_SEEK_END: fsOrigin_t = 1;
pub const FS_SEEK_SET: fsOrigin_t = 2;
pub type fsOrigin_t = c_int;
/// 64-bit integers for global rankings interface
/// implemented as a struct for qvm compatibility
#[repr(C)]
#[derive(Copy, Clone)]
pub struct qint64 {
    pub b0: byte,
    pub b1: byte,
    pub b2: byte,
    pub b3: byte,
    pub b4: byte,
    pub b5: byte,
    pub b6: byte,
    pub b7: byte,
}
/// nothing outside the Cvar_*() functions should modify these fields!
#[repr(C)]
#[derive(Copy, Clone)]
pub struct cvar_s {
    pub name: *mut c_char,
    pub string: *mut c_char,
    /// cvar_restart will reset to this value
    pub resetString: *mut c_char,
    /// for CVAR_LATCH vars
    pub latchedString: *mut c_char,
    pub flags: c_int,
    /// set each time the cvar is changed
    pub modified: qboolean,
    /// incremented each time the cvar is changed
    pub modificationCount: c_int,
    /// atof( string )
    pub value: f32,
    /// atoi( string )
    pub integer: c_int,
    pub next: *mut cvar_s,
    pub hashNext: *mut cvar_s,
}
/// nothing outside the Cvar_*() functions should modify these fields!
pub type cvar_t = cvar_s;
pub type cvarHandle_t = c_int;
/// the modules that run in the virtual machine can't access the cvar_t directly,
/// so they must ask for structured updates
#[repr(C)]
#[derive(Copy, Clone)]
pub struct vmCvar_t {
    pub handle: cvarHandle_t,
    pub modificationCount: c_int,
    pub value: f32,
    pub integer: c_int,
    pub string: [c_char; 256usize],
}
/// plane_t structure
/// !!! if this is changed, it must be changed in asm code too !!!
#[repr(C)]
#[derive(Copy, Clone)]
pub struct cplane_s {
    pub normal: vec3_t,
    pub dist: f32,
    /// for fast side tests: 0,1,2 = axial, 3 = nonaxial
    pub type_: byte,
    /// signx + (signy<<1) + (signz<<2), used as lookup during collision
    pub signbits: byte,
    pub pad: [byte; 2usize],
}
/// plane_t structure
/// !!! if this is changed, it must be changed in asm code too !!!
pub type cplane_t = cplane_s;
/// a trace is returned when a box is swept through the world
#[repr(C)]
#[derive(Copy, Clone)]
pub struct trace_t {
    /// if true, plane is not valid
    pub allsolid: qboolean,
    /// if true, the initial point was in a solid area
    pub startsolid: qboolean,
    /// time completed, 1.0 = didn't hit anything
    pub fraction: f32,
    /// final position
    pub endpos: vec3_t,
    /// surface normal at impact, transformed to world space
    pub plane: cplane_t,
    /// surface hit
    pub surfaceFlags: c_int,
    /// contents on other side of surface hit
    pub contents: c_int,
    /// entity the contacted sirface is a part of
    pub entityNum: c_int,
}
/// markfragments are returned by CM_MarkFragments()
#[repr(C)]
#[derive(Copy, Clone)]
pub struct markFragment_t {
    pub firstPoint: c_int,
    pub numPoints: c_int,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct orientation_t {
    pub origin: vec3_t,
    pub axis: [vec3_t; 3usize],
}
pub const CHAN_AUTO: soundChannel_t = 0;
/// menu sounds, etc
pub const CHAN_LOCAL: soundChannel_t = 1;
pub const CHAN_WEAPON: soundChannel_t = 2;
pub const CHAN_VOICE: soundChannel_t = 3;
pub const CHAN_ITEM: soundChannel_t = 4;
pub const CHAN_BODY: soundChannel_t = 5;
/// chat messages, etc
pub const CHAN_LOCAL_SOUND: soundChannel_t = 6;
/// announcer voices, etc
pub const CHAN_ANNOUNCER: soundChannel_t = 7;
/// sound channels
/// channel 0 never willingly overrides
/// other channels will allways override a playing sound on that channel
pub type soundChannel_t = c_int;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct gameState_t {
    pub stringOffsets: [c_int; 1024usize],
    pub stringData: [c_char; 16000usize],
    pub dataCount: c_int,
}
/// playerState_t is a full superset of entityState_t as it is used by players,
/// so if a playerState_t is transmitted, the entityState_t can be fully derived
/// from it.
#[repr(C)]
#[derive(Copy, Clone)]
pub struct playerState_s {
    /// cmd->serverTime of last executed command
    pub commandTime: c_int,
    pub pm_type: c_int,
    /// for view bobbing and footstep generation
    pub bobCycle: c_int,
    /// ducked, jump_held, etc
    pub pm_flags: c_int,
    pub pm_time: c_int,
    pub origin: vec3_t,
    pub velocity: vec3_t,
    pub weaponTime: c_int,
    pub gravity: c_int,
    pub speed: c_int,
    /// add to command angles to get view direction
    pub delta_angles: [c_int; 3usize],
    /// ENTITYNUM_NONE = in air
    pub groundEntityNum: c_int,
    /// don't change low priority animations until this runs out
    pub legsTimer: c_int,
    /// mask off ANIM_TOGGLEBIT
    pub legsAnim: c_int,
    /// don't change low priority animations until this runs out
    pub torsoTimer: c_int,
    /// mask off ANIM_TOGGLEBIT
    pub torsoAnim: c_int,
    /// a number 0 to 7 that represents the reletive angle
    pub movementDir: c_int,
    /// location of grapple to pull towards if PMF_GRAPPLE_PULL
    pub grapplePoint: vec3_t,
    /// copied to entityState_t->eFlags
    pub eFlags: c_int,
    /// pmove generated events
    pub eventSequence: c_int,
    pub events: [c_int; 2usize],
    pub eventParms: [c_int; 2usize],
    /// events set on player from another source
    pub externalEvent: c_int,
    pub externalEventParm: c_int,
    pub externalEventTime: c_int,
    /// ranges from 0 to MAX_CLIENTS-1
    pub clientNum: c_int,
    /// copied to entityState_t->weapon
    pub weapon: c_int,
    pub weaponstate: c_int,
    /// for fixed views
    pub viewangles: vec3_t,
    pub viewheight: c_int,
    /// when it changes, latch the other parms
    pub damageEvent: c_int,
    pub damageYaw: c_int,
    pub damagePitch: c_int,
    pub damageCount: c_int,
    pub stats: [c_int; 16usize],
    /// stats that aren't cleared on death
    pub persistant: [c_int; 16usize],
    /// level.time that the powerup runs out
    pub powerups: [c_int; 16usize],
    pub ammo: [c_int; 16usize],
    pub generic1: c_int,
    pub loopSound: c_int,
    /// jumppad entity hit this frame
    pub jumppad_ent: c_int,
    /// server to game info for scoreboard
    pub ping: c_int,
    /// FIXME: don't transmit over the network
    pub pmove_framecount: c_int,
    pub jumppad_frame: c_int,
    pub entityEventSequence: c_int,
}
/// playerState_t is a full superset of entityState_t as it is used by players,
/// so if a playerState_t is transmitted, the entityState_t can be fully derived
/// from it.
pub type playerState_t = playerState_s;
/// usercmd_t is sent to the server each client frame
#[repr(C)]
#[derive(Copy, Clone)]
pub struct usercmd_s {
    pub serverTime: c_int,
    pub angles: [c_int; 3usize],
    pub buttons: c_int,
    /// weapon
    pub weapon: byte,
    pub forwardmove: c_schar,
    pub rightmove: c_schar,
    pub upmove: c_schar,
}
/// usercmd_t is sent to the server each client frame
pub type usercmd_t = usercmd_s;
pub const TR_STATIONARY: trType_t = 0;
/// non-parametric, but interpolate between snapshots
pub const TR_INTERPOLATE: trType_t = 1;
pub const TR_LINEAR: trType_t = 2;
pub const TR_LINEAR_STOP: trType_t = 3;
/// value = base + sin( time / duration ) * delta
pub const TR_SINE: trType_t = 4;
pub const TR_GRAVITY: trType_t = 5;
pub type trType_t = c_int;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct trajectory_t {
    pub trType: trType_t,
    pub trTime: c_int,
    /// if non 0, trTime + trDuration = stop time
    pub trDuration: c_int,
    pub trBase: vec3_t,
    /// velocity, etc
    pub trDelta: vec3_t,
}
/// entityState_t is the information conveyed from the server
/// in an update message about entities that the client will
/// need to render in some way
/// Different eTypes may use the information in different ways
/// The messages are delta compressed, so it doesn't really matter if
/// the structure size is fairly large
#[repr(C)]
#[derive(Copy, Clone)]
pub struct entityState_s {
    /// entity index
    pub number: c_int,
    /// entityType_t
    pub eType: c_int,
    pub eFlags: c_int,
    /// for calculating position
    pub pos: trajectory_t,
    /// for calculating angles
    pub apos: trajectory_t,
    pub time: c_int,
    pub time2: c_int,
    pub origin: vec3_t,
    pub origin2: vec3_t,
    pub angles: vec3_t,
    pub angles2: vec3_t,
    /// shotgun sources, etc
    pub otherEntityNum: c_int,
    pub otherEntityNum2: c_int,
    /// -1 = in air
    pub groundEntityNum: c_int,
    /// r + (g<<8) + (b<<16) + (intensity<<24)
    pub constantLight: c_int,
    /// constantly loop this sound
    pub loopSound: c_int,
    pub modelindex: c_int,
    pub modelindex2: c_int,
    /// 0 to (MAX_CLIENTS - 1), for players and corpses
    pub clientNum: c_int,
    pub frame: c_int,
    /// for client side prediction, trap_linkentity sets this properly
    pub solid: c_int,
    /// impulse events -- muzzle flashes, footsteps, etc
    pub event: c_int,
    pub eventParm: c_int,
    /// bit flags
    pub powerups: c_int,
    /// determines weapon and flash model, etc
    pub weapon: c_int,
    /// mask off ANIM_TOGGLEBIT
    pub legsAnim: c_int,
    /// mask off ANIM_TOGGLEBIT
    pub torsoAnim: c_int,
    pub generic1: c_int,
}
/// entityState_t is the information conveyed from the server
/// in an update message about entities that the client will
/// need to render in some way
/// Different eTypes may use the information in different ways
/// The messages are delta compressed, so it doesn't really matter if
/// the structure size is fairly large
pub type entityState_t = entityState_s;
pub const CA_UNINITIALIZED: connstate_t = 0;
/// not talking to a server
pub const CA_DISCONNECTED: connstate_t = 1;
/// not used any more, was checking cd key
pub const CA_AUTHORIZING: connstate_t = 2;
/// sending request packets to the server
pub const CA_CONNECTING: connstate_t = 3;
/// sending challenge packets to the server
pub const CA_CHALLENGING: connstate_t = 4;
/// netchan_t established, getting gamestate
pub const CA_CONNECTED: connstate_t = 5;
/// only during cgame initialization, never during main loop
pub const CA_LOADING: connstate_t = 6;
/// got gamestate, waiting for first frame
pub const CA_PRIMED: connstate_t = 7;
/// game views should be displayed
pub const CA_ACTIVE: connstate_t = 8;
/// playing a cinematic or a static pic, not connected to a server
pub const CA_CINEMATIC: connstate_t = 9;
pub type connstate_t = c_int;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct glyphInfo_t {
    /// number of scan lines
    pub height: c_int,
    /// top of glyph in buffer
    pub top: c_int,
    /// bottom of glyph in buffer
    pub bottom: c_int,
    /// width for copying
    pub pitch: c_int,
    /// x adjustment
    pub xSkip: c_int,
    /// width of actual image
    pub imageWidth: c_int,
    /// height of actual image
    pub imageHeight: c_int,
    /// x offset in image where glyph starts
    pub s: f32,
    /// y offset in image where glyph starts
    pub t: f32,
    pub s2: f32,
    pub t2: f32,
    /// handle to the shader with the glyph
    pub glyph: qhandle_t,
    pub shaderName: [c_char; 32usize],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct fontInfo_t {
    pub glyphs: [glyphInfo_t; 256usize],
    pub glyphScale: f32,
    pub name: [c_char; 64usize],
}
/// real time
///=============================================
#[repr(C)]
#[derive(Copy, Clone)]
pub struct qtime_s {
    /// seconds after the minute - [0,59]
    pub tm_sec: c_int,
    /// minutes after the hour - [0,59]
    pub tm_min: c_int,
    /// hours since midnight - [0,23]
    pub tm_hour: c_int,
    /// day of the month - [1,31]
    pub tm_mday: c_int,
    /// months since January - [0,11]
    pub tm_mon: c_int,
    /// years since 1900
    pub tm_year: c_int,
    /// days since Sunday - [0,6]
    pub tm_wday: c_int,
    /// days since January 1 - [0,365]
    pub tm_yday: c_int,
    /// daylight savings time flag
    pub tm_isdst: c_int,
}
/// real time
///=============================================
pub type qtime_t = qtime_s;
pub const FMV_IDLE: e_status = 0;
/// play
pub const FMV_PLAY: e_status = 1;
/// all other conditions, i.e. stop/EOF/abort
pub const FMV_EOF: e_status = 2;
pub const FMV_ID_BLT: e_status = 3;
pub const FMV_ID_IDLE: e_status = 4;
pub const FMV_LOOPED: e_status = 5;
pub const FMV_ID_WAIT: e_status = 6;
/// cinematic states
pub type e_status = c_int;
pub const FLAG_ATBASE: _flag_status = 0;
/// CTF
pub const FLAG_TAKEN: _flag_status = 1;
/// One Flag CTF
pub const FLAG_TAKEN_RED: _flag_status = 2;
/// One Flag CTF
pub const FLAG_TAKEN_BLUE: _flag_status = 3;
pub const FLAG_DROPPED: _flag_status = 4;
pub type _flag_status = c_int;
pub use self::_flag_status as flagStatus_t;
// ---- the function-like macros and static inline functions ----------------

/// `random()`: rand() & 0x7fff over 0x7fff, in float. `rand` is the
/// including module's: libc's, or bg_lib.c's where the module emulates
/// the QVM (q3cgame)
#[inline]
pub unsafe fn random() -> f32 {
    (super::rand() & 0x7fff) as f32 / (0x7fff as f32)
}

/// `crandom()`: `2.0 * (random() - 0.5)`, in double
#[inline]
pub unsafe fn crandom() -> f64 {
    2.0 * (random() as f64 - 0.5)
}

#[inline(always)]
pub unsafe fn DotProduct(x: *const vec_t, y: *const vec_t) -> vec_t {
    *x * *y + *x.add(1) * *y.add(1) + *x.add(2) * *y.add(2)
}
#[inline(always)]
pub unsafe fn VectorSubtract(a: *const vec_t, b: *const vec_t, c: *mut vec_t) {
    *c = *a - *b;
    *c.add(1) = *a.add(1) - *b.add(1);
    *c.add(2) = *a.add(2) - *b.add(2);
}
#[inline(always)]
pub unsafe fn VectorAdd(a: *const vec_t, b: *const vec_t, c: *mut vec_t) {
    *c = *a + *b;
    *c.add(1) = *a.add(1) + *b.add(1);
    *c.add(2) = *a.add(2) + *b.add(2);
}
#[inline(always)]
pub unsafe fn VectorCopy(a: *const vec_t, b: *mut vec_t) {
    *b = *a;
    *b.add(1) = *a.add(1);
    *b.add(2) = *a.add(2);
}
/// `VectorScale(v, s, o)`: s is whatever type the caller passes; a float
/// here. Callers that pass a double must widen themselves.
#[inline(always)]
pub unsafe fn VectorScale(v: *const vec_t, s: vec_t, o: *mut vec_t) {
    *o = *v * s;
    *o.add(1) = *v.add(1) * s;
    *o.add(2) = *v.add(2) * s;
}
#[inline(always)]
pub unsafe fn VectorMA(v: *const vec_t, s: vec_t, b: *const vec_t, o: *mut vec_t) {
    *o = *v + *b * s;
    *o.add(1) = *v.add(1) + *b.add(1) * s;
    *o.add(2) = *v.add(2) + *b.add(2) * s;
}
#[inline(always)]
pub unsafe fn VectorClear(a: *mut vec_t) {
    *a.add(2) = 0.0;
    *a.add(1) = 0.0;
    *a = 0.0;
}
#[inline(always)]
pub unsafe fn VectorNegate(a: *const vec_t, b: *mut vec_t) {
    *b = -*a;
    *b.add(1) = -*a.add(1);
    *b.add(2) = -*a.add(2);
}
#[inline(always)]
pub unsafe fn VectorSet(v: *mut vec_t, x: vec_t, y: vec_t, z: vec_t) {
    *v = x;
    *v.add(1) = y;
    *v.add(2) = z;
}
#[inline(always)]
pub unsafe fn Vector4Copy(a: *const vec_t, b: *mut vec_t) {
    *b = *a;
    *b.add(1) = *a.add(1);
    *b.add(2) = *a.add(2);
    *b.add(3) = *a.add(3);
}
/// `SnapVector(v)`: each component through (int), as x86 converts
#[inline(always)]
pub unsafe fn SnapVector(v: *mut vec_t) {
    *v = q3shared::c_ftoi(*v) as vec_t;
    *v.add(1) = q3shared::c_ftoi(*v.add(1)) as vec_t;
    *v.add(2) = q3shared::c_ftoi(*v.add(2)) as vec_t;
}
#[inline(always)]
pub unsafe fn VectorCompare(v1: *const vec_t, v2: *const vec_t) -> c_int {
    if *v1 != *v2 || *v1.add(1) != *v2.add(1) || *v1.add(2) != *v2.add(2) {
        return 0;
    }
    1
}
/// `(vec_t)sqrt(v[0]*v[0] + v[1]*v[1] + v[2]*v[2])`: the sum in float, the
/// root in double
#[inline(always)]
pub unsafe fn VectorLength(v: *const vec_t) -> vec_t {
    ((*v * *v + *v.add(1) * *v.add(1) + *v.add(2) * *v.add(2)) as f64).sqrt() as vec_t
}
#[inline(always)]
pub unsafe fn VectorLengthSquared(v: *const vec_t) -> vec_t {
    *v * *v + *v.add(1) * *v.add(1) + *v.add(2) * *v.add(2)
}
#[inline(always)]
pub unsafe fn Distance(p1: *const vec_t, p2: *const vec_t) -> vec_t {
    let mut v: vec3_t = [0.0; 3];
    VectorSubtract(p2, p1, v.as_mut_ptr());
    VectorLength(v.as_ptr())
}
#[inline(always)]
pub unsafe fn DistanceSquared(p1: *const vec_t, p2: *const vec_t) -> vec_t {
    let mut v: vec3_t = [0.0; 3];
    VectorSubtract(p2, p1, v.as_mut_ptr());
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}
#[inline(always)]
pub unsafe fn VectorNormalizeFast(v: *mut vec_t) {
    let ilength = q3shared::q_math::Q_rsqrt(DotProduct(v, v));
    *v *= ilength;
    *v.add(1) *= ilength;
    *v.add(2) *= ilength;
}
#[inline(always)]
pub unsafe fn VectorInverse(v: *mut vec_t) {
    *v = -*v;
    *v.add(1) = -*v.add(1);
    *v.add(2) = -*v.add(2);
}
#[inline(always)]
pub unsafe fn CrossProduct(v1: *const vec_t, v2: *const vec_t, cross: *mut vec_t) {
    *cross = *v1.add(1) * *v2.add(2) - *v1.add(2) * *v2.add(1);
    *cross.add(1) = *v1.add(2) * *v2 - *v1 * *v2.add(2);
    *cross.add(2) = *v1 * *v2.add(1) - *v1.add(1) * *v2;
}
/// `ANGLE2SHORT(x)`: `((int)((x)*65536/360) & 65535)`, in float
#[inline(always)]
pub fn ANGLE2SHORT(x: f32) -> c_int {
    q3shared::c_ftoi(x * 65536.0 / 360.0) & 65535
}
/// `SHORT2ANGLE(x)`: `((x)*(360.0/65536))`, in double
#[inline(always)]
pub fn SHORT2ANGLE(x: c_int) -> f64 {
    x as f64 * (360.0 / 65536.0)
}
/// `DEG2RAD(a)`: `(((a) * M_PI) / 180.0F)`, in double
#[inline(always)]
pub fn DEG2RAD(a: f64) -> f64 {
    (a * q3shared::q_math::M_PI) / 180.0
}
/// `RAD2DEG(a)`: `(((a) * 180.0f) / M_PI)`, in double
#[inline(always)]
pub fn RAD2DEG(a: f64) -> f64 {
    (a * 180.0) / q3shared::q_math::M_PI
}
/// `ColorIndex(c)`: `(((c) - '0') & 7)`
#[inline(always)]
pub fn ColorIndex(c: c_int) -> c_int {
    (c - b'0' as c_int) & 7
}

// ---- functions q_shared.h declares that the module including it defines ----

unsafe extern "C" {
    /// Never returns (the engine longjmps out of the module).
    pub fn Com_Error(level: c_int, error: *const c_char, ...) -> !;
    pub fn Com_Printf(msg: *const c_char, ...);
}
