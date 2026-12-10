//! the types and constants of `game/q_shared.h` (under code/).
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;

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
#[repr(C)]
#[derive(Copy, Clone)]
pub union floatint_t {
    pub f: f32,
    pub i: ::core::ffi::c_int,
    pub ui: ::core::ffi::c_uint,
}
impl Default for floatint_t {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type byte = ::core::ffi::c_uchar;
pub const qfalse: qboolean = 0;
pub const qtrue: qboolean = 1;
pub type qboolean = ::core::ffi::c_uint;
pub type qhandle_t = ::core::ffi::c_int;
pub type sfxHandle_t = ::core::ffi::c_int;
pub type fileHandle_t = ::core::ffi::c_int;
pub type clipHandle_t = ::core::ffi::c_int;
pub const EXEC_NOW: cbufExec_t = 0;
pub const EXEC_INSERT: cbufExec_t = 1;
pub const EXEC_APPEND: cbufExec_t = 2;
pub type cbufExec_t = ::core::ffi::c_uint;
pub const PRINT_ALL: printParm_t = 0;
pub const PRINT_DEVELOPER: printParm_t = 1;
pub const PRINT_WARNING: printParm_t = 2;
pub const PRINT_ERROR: printParm_t = 3;
pub type printParm_t = ::core::ffi::c_uint;
pub const ERR_FATAL: errorParm_t = 0;
pub const ERR_DROP: errorParm_t = 1;
pub const ERR_SERVERDISCONNECT: errorParm_t = 2;
pub const ERR_DISCONNECT: errorParm_t = 3;
pub const ERR_NEED_CD: errorParm_t = 4;
pub type errorParm_t = ::core::ffi::c_uint;
pub const h_high: ha_pref = 0;
pub const h_low: ha_pref = 1;
pub const h_dontcare: ha_pref = 2;
pub type ha_pref = ::core::ffi::c_uint;
pub type vec_t = f32;
pub type vec2_t = [vec_t; 2usize];
pub type vec3_t = [vec_t; 3usize];
pub type vec4_t = [vec_t; 4usize];
pub type vec5_t = [vec_t; 5usize];
pub type fixed4_t = ::core::ffi::c_int;
pub type fixed8_t = ::core::ffi::c_int;
pub type fixed16_t = ::core::ffi::c_int;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct pc_token_s {
    pub type_: ::core::ffi::c_int,
    pub subtype: ::core::ffi::c_int,
    pub intvalue: ::core::ffi::c_int,
    pub floatvalue: f32,
    pub string: [::core::ffi::c_char; 1024usize],
}
impl Default for pc_token_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type pc_token_t = pc_token_s;
pub const FS_READ: fsMode_t = 0;
pub const FS_WRITE: fsMode_t = 1;
pub const FS_APPEND: fsMode_t = 2;
pub const FS_APPEND_SYNC: fsMode_t = 3;
pub type fsMode_t = ::core::ffi::c_uint;
pub const FS_SEEK_CUR: fsOrigin_t = 0;
pub const FS_SEEK_END: fsOrigin_t = 1;
pub const FS_SEEK_SET: fsOrigin_t = 2;
pub type fsOrigin_t = ::core::ffi::c_uint;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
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
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct cvar_s {
    pub name: *mut ::core::ffi::c_char,
    pub string: *mut ::core::ffi::c_char,
    pub resetString: *mut ::core::ffi::c_char,
    pub latchedString: *mut ::core::ffi::c_char,
    pub flags: ::core::ffi::c_int,
    pub modified: qboolean,
    pub modificationCount: ::core::ffi::c_int,
    pub value: f32,
    pub integer: ::core::ffi::c_int,
    pub next: *mut cvar_s,
    pub hashNext: *mut cvar_s,
}
impl Default for cvar_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type cvar_t = cvar_s;
pub type cvarHandle_t = ::core::ffi::c_int;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct vmCvar_t {
    pub handle: cvarHandle_t,
    pub modificationCount: ::core::ffi::c_int,
    pub value: f32,
    pub integer: ::core::ffi::c_int,
    pub string: [::core::ffi::c_char; 256usize],
}
impl Default for vmCvar_t {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct cplane_s {
    pub normal: vec3_t,
    pub dist: f32,
    pub type_: byte,
    pub signbits: byte,
    pub pad: [byte; 2usize],
}
pub type cplane_t = cplane_s;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct trace_t {
    pub allsolid: qboolean,
    pub startsolid: qboolean,
    pub fraction: f32,
    pub endpos: vec3_t,
    pub plane: cplane_t,
    pub surfaceFlags: ::core::ffi::c_int,
    pub contents: ::core::ffi::c_int,
    pub entityNum: ::core::ffi::c_int,
}
impl Default for trace_t {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct markFragment_t {
    pub firstPoint: ::core::ffi::c_int,
    pub numPoints: ::core::ffi::c_int,
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct orientation_t {
    pub origin: vec3_t,
    pub axis: [vec3_t; 3usize],
}
pub const CHAN_AUTO: soundChannel_t = 0;
pub const CHAN_LOCAL: soundChannel_t = 1;
pub const CHAN_WEAPON: soundChannel_t = 2;
pub const CHAN_VOICE: soundChannel_t = 3;
pub const CHAN_ITEM: soundChannel_t = 4;
pub const CHAN_BODY: soundChannel_t = 5;
pub const CHAN_LOCAL_SOUND: soundChannel_t = 6;
pub const CHAN_ANNOUNCER: soundChannel_t = 7;
pub type soundChannel_t = ::core::ffi::c_uint;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct gameState_t {
    pub stringOffsets: [::core::ffi::c_int; 1024usize],
    pub stringData: [::core::ffi::c_char; 16000usize],
    pub dataCount: ::core::ffi::c_int,
}
impl Default for gameState_t {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct playerState_s {
    pub commandTime: ::core::ffi::c_int,
    pub pm_type: ::core::ffi::c_int,
    pub bobCycle: ::core::ffi::c_int,
    pub pm_flags: ::core::ffi::c_int,
    pub pm_time: ::core::ffi::c_int,
    pub origin: vec3_t,
    pub velocity: vec3_t,
    pub weaponTime: ::core::ffi::c_int,
    pub gravity: ::core::ffi::c_int,
    pub speed: ::core::ffi::c_int,
    pub delta_angles: [::core::ffi::c_int; 3usize],
    pub groundEntityNum: ::core::ffi::c_int,
    pub legsTimer: ::core::ffi::c_int,
    pub legsAnim: ::core::ffi::c_int,
    pub torsoTimer: ::core::ffi::c_int,
    pub torsoAnim: ::core::ffi::c_int,
    pub movementDir: ::core::ffi::c_int,
    pub grapplePoint: vec3_t,
    pub eFlags: ::core::ffi::c_int,
    pub eventSequence: ::core::ffi::c_int,
    pub events: [::core::ffi::c_int; 2usize],
    pub eventParms: [::core::ffi::c_int; 2usize],
    pub externalEvent: ::core::ffi::c_int,
    pub externalEventParm: ::core::ffi::c_int,
    pub externalEventTime: ::core::ffi::c_int,
    pub clientNum: ::core::ffi::c_int,
    pub weapon: ::core::ffi::c_int,
    pub weaponstate: ::core::ffi::c_int,
    pub viewangles: vec3_t,
    pub viewheight: ::core::ffi::c_int,
    pub damageEvent: ::core::ffi::c_int,
    pub damageYaw: ::core::ffi::c_int,
    pub damagePitch: ::core::ffi::c_int,
    pub damageCount: ::core::ffi::c_int,
    pub stats: [::core::ffi::c_int; 16usize],
    pub persistant: [::core::ffi::c_int; 16usize],
    pub powerups: [::core::ffi::c_int; 16usize],
    pub ammo: [::core::ffi::c_int; 16usize],
    pub generic1: ::core::ffi::c_int,
    pub loopSound: ::core::ffi::c_int,
    pub jumppad_ent: ::core::ffi::c_int,
    pub ping: ::core::ffi::c_int,
    pub pmove_framecount: ::core::ffi::c_int,
    pub jumppad_frame: ::core::ffi::c_int,
    pub entityEventSequence: ::core::ffi::c_int,
}
pub type playerState_t = playerState_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct usercmd_s {
    pub serverTime: ::core::ffi::c_int,
    pub angles: [::core::ffi::c_int; 3usize],
    pub buttons: ::core::ffi::c_int,
    pub weapon: byte,
    pub forwardmove: ::core::ffi::c_schar,
    pub rightmove: ::core::ffi::c_schar,
    pub upmove: ::core::ffi::c_schar,
}
pub type usercmd_t = usercmd_s;
pub const TR_STATIONARY: trType_t = 0;
pub const TR_INTERPOLATE: trType_t = 1;
pub const TR_LINEAR: trType_t = 2;
pub const TR_LINEAR_STOP: trType_t = 3;
pub const TR_SINE: trType_t = 4;
pub const TR_GRAVITY: trType_t = 5;
pub type trType_t = ::core::ffi::c_uint;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct trajectory_t {
    pub trType: trType_t,
    pub trTime: ::core::ffi::c_int,
    pub trDuration: ::core::ffi::c_int,
    pub trBase: vec3_t,
    pub trDelta: vec3_t,
}
impl Default for trajectory_t {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct entityState_s {
    pub number: ::core::ffi::c_int,
    pub eType: ::core::ffi::c_int,
    pub eFlags: ::core::ffi::c_int,
    pub pos: trajectory_t,
    pub apos: trajectory_t,
    pub time: ::core::ffi::c_int,
    pub time2: ::core::ffi::c_int,
    pub origin: vec3_t,
    pub origin2: vec3_t,
    pub angles: vec3_t,
    pub angles2: vec3_t,
    pub otherEntityNum: ::core::ffi::c_int,
    pub otherEntityNum2: ::core::ffi::c_int,
    pub groundEntityNum: ::core::ffi::c_int,
    pub constantLight: ::core::ffi::c_int,
    pub loopSound: ::core::ffi::c_int,
    pub modelindex: ::core::ffi::c_int,
    pub modelindex2: ::core::ffi::c_int,
    pub clientNum: ::core::ffi::c_int,
    pub frame: ::core::ffi::c_int,
    pub solid: ::core::ffi::c_int,
    pub event: ::core::ffi::c_int,
    pub eventParm: ::core::ffi::c_int,
    pub powerups: ::core::ffi::c_int,
    pub weapon: ::core::ffi::c_int,
    pub legsAnim: ::core::ffi::c_int,
    pub torsoAnim: ::core::ffi::c_int,
    pub generic1: ::core::ffi::c_int,
}
impl Default for entityState_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type entityState_t = entityState_s;
pub const CA_UNINITIALIZED: connstate_t = 0;
pub const CA_DISCONNECTED: connstate_t = 1;
pub const CA_AUTHORIZING: connstate_t = 2;
pub const CA_CONNECTING: connstate_t = 3;
pub const CA_CHALLENGING: connstate_t = 4;
pub const CA_CONNECTED: connstate_t = 5;
pub const CA_LOADING: connstate_t = 6;
pub const CA_PRIMED: connstate_t = 7;
pub const CA_ACTIVE: connstate_t = 8;
pub const CA_CINEMATIC: connstate_t = 9;
pub type connstate_t = ::core::ffi::c_uint;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct glyphInfo_t {
    pub height: ::core::ffi::c_int,
    pub top: ::core::ffi::c_int,
    pub bottom: ::core::ffi::c_int,
    pub pitch: ::core::ffi::c_int,
    pub xSkip: ::core::ffi::c_int,
    pub imageWidth: ::core::ffi::c_int,
    pub imageHeight: ::core::ffi::c_int,
    pub s: f32,
    pub t: f32,
    pub s2: f32,
    pub t2: f32,
    pub glyph: qhandle_t,
    pub shaderName: [::core::ffi::c_char; 32usize],
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct fontInfo_t {
    pub glyphs: [glyphInfo_t; 256usize],
    pub glyphScale: f32,
    pub name: [::core::ffi::c_char; 64usize],
}
impl Default for fontInfo_t {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct qtime_s {
    pub tm_sec: ::core::ffi::c_int,
    pub tm_min: ::core::ffi::c_int,
    pub tm_hour: ::core::ffi::c_int,
    pub tm_mday: ::core::ffi::c_int,
    pub tm_mon: ::core::ffi::c_int,
    pub tm_year: ::core::ffi::c_int,
    pub tm_wday: ::core::ffi::c_int,
    pub tm_yday: ::core::ffi::c_int,
    pub tm_isdst: ::core::ffi::c_int,
}
pub type qtime_t = qtime_s;
pub const FMV_IDLE: e_status = 0;
pub const FMV_PLAY: e_status = 1;
pub const FMV_EOF: e_status = 2;
pub const FMV_ID_BLT: e_status = 3;
pub const FMV_ID_IDLE: e_status = 4;
pub const FMV_LOOPED: e_status = 5;
pub const FMV_ID_WAIT: e_status = 6;
pub type e_status = ::core::ffi::c_uint;
pub const FLAG_ATBASE: _flag_status = 0;
pub const FLAG_TAKEN: _flag_status = 1;
pub const FLAG_TAKEN_RED: _flag_status = 2;
pub const FLAG_TAKEN_BLUE: _flag_status = 3;
pub const FLAG_DROPPED: _flag_status = 4;
pub type _flag_status = ::core::ffi::c_uint;
