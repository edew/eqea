//! The server's C structs and constants, generated once by bindgen from
//! code/server/server.h and code/game/botlib.h and kept here as source: the
//! C (the client, the game modules through the syscall ABI, the botlib)
//! shares these layouts. The engine's own structs are qcommon::sys's. Its
//! generator (gen-types/) went once q3types (`cargo xtask gen-types`) had
//! every item q3sv uses; phase 2 W2 replaces this file with q3types'. The
//! layout checks compare each struct's size and field offsets with what the
//! compiler gave the C; the tests compare them with the oracle's C
//! (rust/q3ref-server).
#![allow(
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    dead_code
)]
#![allow(clippy::all)]

pub use qcommon::sys::*;

pub const MAX_TEAMNAME: i32 = 32;
pub const MAX_CANON: i32 = 255;
pub const MAX_INPUT: i32 = 255;
pub const MAX_QINT: i32 = 2147483647;
pub const MAX_STRING_CHARS: i32 = 1024;
pub const MAX_STRING_TOKENS: i32 = 1024;
pub const MAX_TOKEN_CHARS: i32 = 1024;
pub const MAX_INFO_STRING: i32 = 1024;
pub const MAX_INFO_KEY: i32 = 1024;
pub const MAX_INFO_VALUE: i32 = 1024;
pub const MAX_QPATH: i32 = 64;
pub const MAX_OSPATH: i32 = 4096;
pub const MAX_NAME_LENGTH: i32 = 32;
pub const MAX_SAY_TEXT: i32 = 150;
pub const MAX_MAP_AREA_BYTES: i32 = 32;
pub const S_COLOR_BLACK: &[u8; 3] = b"^0\0";
pub const S_COLOR_RED: &[u8; 3] = b"^1\0";
pub const S_COLOR_GREEN: &[u8; 3] = b"^2\0";
pub const S_COLOR_YELLOW: &[u8; 3] = b"^3\0";
pub const S_COLOR_BLUE: &[u8; 3] = b"^4\0";
pub const S_COLOR_CYAN: &[u8; 3] = b"^5\0";
pub const S_COLOR_MAGENTA: &[u8; 3] = b"^6\0";
pub const S_COLOR_WHITE: &[u8; 3] = b"^7\0";
pub const MAX_TOKENLENGTH: i32 = 1024;
pub const CVAR_ARCHIVE: i32 = 1;
pub const CVAR_USERINFO: i32 = 2;
pub const CVAR_SERVERINFO: i32 = 4;
pub const CVAR_SYSTEMINFO: i32 = 8;
pub const CVAR_INIT: i32 = 16;
pub const CVAR_LATCH: i32 = 32;
pub const CVAR_ROM: i32 = 64;
pub const CVAR_TEMP: i32 = 256;
pub const CVAR_CHEAT: i32 = 512;
pub const CVAR_NORESTART: i32 = 1024;
pub const MAX_CVAR_VALUE_STRING: i32 = 256;
pub const CONTENTS_SOLID: i32 = 1;
pub const CONTENTS_LAVA: i32 = 8;
pub const CONTENTS_SLIME: i32 = 16;
pub const CONTENTS_WATER: i32 = 32;
pub const CONTENTS_FOG: i32 = 64;
pub const CONTENTS_NOBOTCLIP: i32 = 512;
pub const CONTENTS_AREAPORTAL: i32 = 32768;
pub const CONTENTS_PLAYERCLIP: i32 = 65536;
pub const CONTENTS_MONSTERCLIP: i32 = 131072;
pub const CONTENTS_TELEPORTER: i32 = 262144;
pub const CONTENTS_JUMPPAD: i32 = 524288;
pub const CONTENTS_CLUSTERPORTAL: i32 = 1048576;
pub const CONTENTS_DONOTENTER: i32 = 2097152;
pub const CONTENTS_BOTCLIP: i32 = 4194304;
pub const CONTENTS_MOVER: i32 = 8388608;
pub const CONTENTS_ORIGIN: i32 = 16777216;
pub const CONTENTS_BODY: i32 = 33554432;
pub const CONTENTS_CORPSE: i32 = 67108864;
pub const CONTENTS_DETAIL: i32 = 134217728;
pub const CONTENTS_STRUCTURAL: i32 = 268435456;
pub const CONTENTS_TRANSLUCENT: i32 = 536870912;
pub const CONTENTS_TRIGGER: i32 = 1073741824;
pub const CONTENTS_NODROP: i64 = 2147483648;
pub const SNAPFLAG_RATE_DELAYED: i32 = 1;
pub const SNAPFLAG_NOT_ACTIVE: i32 = 2;
pub const SNAPFLAG_SERVERCOUNT: i32 = 4;
pub const MAX_CLIENTS: i32 = 64;
pub const MAX_LOCATIONS: i32 = 64;
pub const GENTITYNUM_BITS: i32 = 10;
pub const MAX_GENTITIES: i32 = 1024;
pub const ENTITYNUM_NONE: i32 = 1023;
pub const ENTITYNUM_WORLD: i32 = 1022;
pub const MAX_MODELS: i32 = 256;
pub const MAX_SOUNDS: i32 = 256;
pub const MAX_CONFIGSTRINGS: i32 = 1024;
pub const CS_SERVERINFO: i32 = 0;
pub const CS_SYSTEMINFO: i32 = 1;
pub const MAX_GAMESTATE_CHARS: i32 = 16000;
pub const MAX_STATS: i32 = 16;
pub const MAX_PERSISTANT: i32 = 16;
pub const MAX_POWERUPS: i32 = 16;
pub const MAX_WEAPONS: i32 = 16;
pub const MAX_PS_EVENTS: i32 = 2;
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
pub const SOLID_BMODEL: i32 = 16777215;
pub const MAX_GLOBAL_SERVERS: i32 = 4096;
pub const MAX_OTHER_SERVERS: i32 = 128;
pub const MAX_PINGREQUESTS: i32 = 32;
pub const MAX_SERVERSTATUSREQUESTS: i32 = 16;
pub const MAX_MAP_MODELS: i32 = 1024;
pub const MAX_MAP_BRUSHES: i32 = 32768;
pub const MAX_MAP_ENTITIES: i32 = 2048;
pub const MAX_MAP_ENTSTRING: i32 = 262144;
pub const MAX_MAP_SHADERS: i32 = 1024;
pub const MAX_MAP_AREAS: i32 = 256;
pub const MAX_MAP_FOGS: i32 = 256;
pub const MAX_MAP_PLANES: i32 = 131072;
pub const MAX_MAP_NODES: i32 = 131072;
pub const MAX_MAP_BRUSHSIDES: i32 = 131072;
pub const MAX_MAP_LEAFS: i32 = 131072;
pub const MAX_MAP_LEAFFACES: i32 = 131072;
pub const MAX_MAP_LEAFBRUSHES: i32 = 262144;
pub const MAX_MAP_PORTALS: i32 = 131072;
pub const MAX_MAP_LIGHTING: i32 = 8388608;
pub const MAX_MAP_LIGHTGRID: i32 = 8388608;
pub const MAX_MAP_VISIBILITY: i32 = 2097152;
pub const MAX_MAP_DRAW_SURFS: i32 = 131072;
pub const MAX_MAP_DRAW_VERTS: i32 = 524288;
pub const MAX_MAP_DRAW_INDEXES: i32 = 524288;
pub const MAX_KEY: i32 = 32;
pub const MAX_VALUE: i32 = 1024;
pub const MAX_WORLD_COORD: i32 = 131072;
pub const PACKET_BACKUP: i32 = 32;
pub const PACKET_MASK: i32 = 31;
pub const MAX_PACKET_USERCMDS: i32 = 32;
pub const PORT_ANY: i32 = -1;
pub const MAX_RELIABLE_COMMANDS: i32 = 64;
pub const MAX_MSGLEN: i32 = 16384;
pub const MAX_DOWNLOAD_WINDOW: i32 = 8;
pub const MAX_DOWNLOAD_BLKSIZE: i32 = 2048;
pub const PROTOCOL_VERSION: i32 = 68;
pub const MASTER_SERVER_NAME: &[u8; 23] = b"master.quake3arena.com\0";
pub const AUTHORIZE_SERVER_NAME: &[u8; 26] = b"authorize.quake3arena.com\0";
pub const PORT_MASTER: i32 = 27950;
pub const PORT_UPDATE: i32 = 27951;
pub const PORT_AUTHORIZE: i32 = 27952;
pub const PORT_SERVER: i32 = 27960;
pub const MAX_FILE_HANDLES: i32 = 64;
pub const BASEGAME: &[u8; 7] = b"baseq3\0";
pub const MAX_EDIT_LINE: i32 = 256;
pub const SV_ENCODE_START: i32 = 4;
pub const SV_DECODE_START: i32 = 12;
pub const GAME_API_VERSION: i32 = 8;
pub const SVF_NOCLIENT: i32 = 1;
pub const SVF_CLIENTMASK: i32 = 2;
pub const SVF_BOT: i32 = 8;
pub const SVF_BROADCAST: i32 = 32;
pub const SVF_PORTAL: i32 = 64;
pub const SVF_SINGLECLIENT: i32 = 256;
pub const SVF_NOSERVERINFO: i32 = 512;
pub const SVF_CAPSULE: i32 = 1024;
pub const SVF_NOTSINGLECLIENT: i32 = 2048;
pub const MAX_ITEMS: i32 = 256;
pub const CS_MUSIC: i32 = 2;
pub const CS_MESSAGE: i32 = 3;
pub const CS_MOTD: i32 = 4;
pub const CS_WARMUP: i32 = 5;
pub const CS_VOTE_TIME: i32 = 8;
pub const CS_VOTE_STRING: i32 = 9;
pub const CS_VOTE_YES: i32 = 10;
pub const CS_VOTE_NO: i32 = 11;
pub const CS_TEAMVOTE_TIME: i32 = 12;
pub const CS_TEAMVOTE_STRING: i32 = 14;
pub const CS_TEAMVOTE_YES: i32 = 16;
pub const CS_TEAMVOTE_NO: i32 = 18;
pub const CS_GAME_VERSION: i32 = 20;
pub const CS_LEVEL_START_TIME: i32 = 21;
pub const CS_INTERMISSION: i32 = 22;
pub const CS_FLAGSTATUS: i32 = 23;
pub const CS_SHADERSTATE: i32 = 24;
pub const CS_BOTINFO: i32 = 25;
pub const CS_ITEMS: i32 = 27;
pub const CS_MODELS: i32 = 32;
pub const CS_SOUNDS: i32 = 288;
pub const CS_PLAYERS: i32 = 544;
pub const CS_LOCATIONS: i32 = 608;
pub const CS_PARTICLES: i32 = 672;
pub const CS_MAX: i32 = 736;
pub const MAX_ITEM_MODELS: i32 = 4;
pub const MAX_ARENAS: i32 = 1024;
pub const MAX_ARENAS_TEXT: i32 = 8192;
pub const MAX_BOTS: i32 = 1024;
pub const MAX_BOTS_TEXT: i32 = 8192;
pub const MAX_ENT_CLUSTERS: i32 = 16;
pub const MAX_CHALLENGES: i32 = 1024;
pub const AUTHORIZE_TIMEOUT: i32 = 5000;
pub const MAX_MASTERS: i32 = 8;
pub const MAX_MASTER_SERVERS: i32 = 5;
pub const BOTLIB_API_VERSION: i32 = 2;
pub const PRT_MESSAGE: i32 = 1;
pub const PRT_WARNING: i32 = 2;
pub const PRT_ERROR: i32 = 3;
pub const PRT_FATAL: i32 = 4;
pub const PRT_EXIT: i32 = 5;
pub type fileHandle_t = ::std::ffi::c_int;
pub type clipHandle_t = ::std::ffi::c_int;
pub const EXEC_NOW: cbufExec_t = 0;
pub const EXEC_INSERT: cbufExec_t = 1;
pub const EXEC_APPEND: cbufExec_t = 2;
pub type cbufExec_t = ::std::ffi::c_uint;
pub const ERR_FATAL: errorParm_t = 0;
pub const ERR_DROP: errorParm_t = 1;
pub const ERR_SERVERDISCONNECT: errorParm_t = 2;
pub const ERR_DISCONNECT: errorParm_t = 3;
pub type errorParm_t = ::std::ffi::c_uint;
pub const h_high: ha_pref = 0;
pub const h_low: ha_pref = 1;
pub const h_dontcare: ha_pref = 2;
pub type ha_pref = ::std::ffi::c_uint;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct pc_token_s {
    pub type_: ::std::ffi::c_int,
    pub subtype: ::std::ffi::c_int,
    pub intvalue: ::std::ffi::c_int,
    pub floatvalue: f32,
    pub string: [::std::ffi::c_char; 1024usize],
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of pc_token_s"][::std::mem::size_of::<pc_token_s>() - 1040usize];
    ["Alignment of pc_token_s"][::std::mem::align_of::<pc_token_s>() - 4usize];
    ["Offset of field: pc_token_s::type_"][::std::mem::offset_of!(pc_token_s, type_) - 0usize];
    ["Offset of field: pc_token_s::subtype"][::std::mem::offset_of!(pc_token_s, subtype) - 4usize];
    ["Offset of field: pc_token_s::intvalue"]
        [::std::mem::offset_of!(pc_token_s, intvalue) - 8usize];
    ["Offset of field: pc_token_s::floatvalue"]
        [::std::mem::offset_of!(pc_token_s, floatvalue) - 12usize];
    ["Offset of field: pc_token_s::string"][::std::mem::offset_of!(pc_token_s, string) - 16usize];
};
impl Default for pc_token_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type pc_token_t = pc_token_s;
pub const FS_READ: fsMode_t = 0;
pub const FS_WRITE: fsMode_t = 1;
pub const FS_APPEND: fsMode_t = 2;
pub const FS_APPEND_SYNC: fsMode_t = 3;
pub type fsMode_t = ::std::ffi::c_uint;
pub const svc_bad: svc_ops_e = 0;
pub const svc_nop: svc_ops_e = 1;
pub const svc_gamestate: svc_ops_e = 2;
pub const svc_configstring: svc_ops_e = 3;
pub const svc_baseline: svc_ops_e = 4;
pub const svc_serverCommand: svc_ops_e = 5;
pub const svc_download: svc_ops_e = 6;
pub const svc_snapshot: svc_ops_e = 7;
pub const svc_EOF: svc_ops_e = 8;
pub type svc_ops_e = ::std::ffi::c_uint;
pub const clc_bad: clc_ops_e = 0;
pub const clc_nop: clc_ops_e = 1;
pub const clc_move: clc_ops_e = 2;
pub const clc_moveNoDelta: clc_ops_e = 3;
pub const clc_clientCommand: clc_ops_e = 4;
pub const clc_EOF: clc_ops_e = 5;
pub type clc_ops_e = ::std::ffi::c_uint;
pub const VMI_NATIVE: vmInterpret_t = 0;
pub const VMI_BYTECODE: vmInterpret_t = 1;
pub const VMI_COMPILED: vmInterpret_t = 2;
pub type vmInterpret_t = ::std::ffi::c_uint;
pub const TRAP_MEMSET: sharedTraps_t = 100;
pub const TRAP_MEMCPY: sharedTraps_t = 101;
pub const TRAP_STRNCPY: sharedTraps_t = 102;
pub const TRAP_SIN: sharedTraps_t = 103;
pub const TRAP_COS: sharedTraps_t = 104;
pub const TRAP_ATAN2: sharedTraps_t = 105;
pub const TRAP_SQRT: sharedTraps_t = 106;
pub const TRAP_MATRIXMULTIPLY: sharedTraps_t = 107;
pub const TRAP_ANGLEVECTORS: sharedTraps_t = 108;
pub const TRAP_PERPENDICULARVECTOR: sharedTraps_t = 109;
pub const TRAP_FLOOR: sharedTraps_t = 110;
pub const TRAP_CEIL: sharedTraps_t = 111;
pub const TRAP_TESTPRINTINT: sharedTraps_t = 112;
pub const TRAP_TESTPRINTFLOAT: sharedTraps_t = 113;
pub type sharedTraps_t = ::std::ffi::c_uint;
pub const TAG_FREE: memtag_t = 0;
pub const TAG_GENERAL: memtag_t = 1;
pub const TAG_BOTLIB: memtag_t = 2;
pub const TAG_RENDERER: memtag_t = 3;
pub const TAG_SMALL: memtag_t = 4;
pub const TAG_STATIC: memtag_t = 5;
pub type memtag_t = ::std::ffi::c_uint;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct entityShared_t {
    pub s: entityState_t,
    pub linked: qboolean,
    pub linkcount: ::std::ffi::c_int,
    pub svFlags: ::std::ffi::c_int,
    pub singleClient: ::std::ffi::c_int,
    pub bmodel: qboolean,
    pub mins: vec3_t,
    pub maxs: vec3_t,
    pub contents: ::std::ffi::c_int,
    pub absmin: vec3_t,
    pub absmax: vec3_t,
    pub currentOrigin: vec3_t,
    pub currentAngles: vec3_t,
    pub ownerNum: ::std::ffi::c_int,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of entityShared_t"][::std::mem::size_of::<entityShared_t>() - 308usize];
    ["Alignment of entityShared_t"][::std::mem::align_of::<entityShared_t>() - 4usize];
    ["Offset of field: entityShared_t::s"][::std::mem::offset_of!(entityShared_t, s) - 0usize];
    ["Offset of field: entityShared_t::linked"]
        [::std::mem::offset_of!(entityShared_t, linked) - 208usize];
    ["Offset of field: entityShared_t::linkcount"]
        [::std::mem::offset_of!(entityShared_t, linkcount) - 212usize];
    ["Offset of field: entityShared_t::svFlags"]
        [::std::mem::offset_of!(entityShared_t, svFlags) - 216usize];
    ["Offset of field: entityShared_t::singleClient"]
        [::std::mem::offset_of!(entityShared_t, singleClient) - 220usize];
    ["Offset of field: entityShared_t::bmodel"]
        [::std::mem::offset_of!(entityShared_t, bmodel) - 224usize];
    ["Offset of field: entityShared_t::mins"]
        [::std::mem::offset_of!(entityShared_t, mins) - 228usize];
    ["Offset of field: entityShared_t::maxs"]
        [::std::mem::offset_of!(entityShared_t, maxs) - 240usize];
    ["Offset of field: entityShared_t::contents"]
        [::std::mem::offset_of!(entityShared_t, contents) - 252usize];
    ["Offset of field: entityShared_t::absmin"]
        [::std::mem::offset_of!(entityShared_t, absmin) - 256usize];
    ["Offset of field: entityShared_t::absmax"]
        [::std::mem::offset_of!(entityShared_t, absmax) - 268usize];
    ["Offset of field: entityShared_t::currentOrigin"]
        [::std::mem::offset_of!(entityShared_t, currentOrigin) - 280usize];
    ["Offset of field: entityShared_t::currentAngles"]
        [::std::mem::offset_of!(entityShared_t, currentAngles) - 292usize];
    ["Offset of field: entityShared_t::ownerNum"]
        [::std::mem::offset_of!(entityShared_t, ownerNum) - 304usize];
};
impl Default for entityShared_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct sharedEntity_t {
    pub s: entityState_t,
    pub r: entityShared_t,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of sharedEntity_t"][::std::mem::size_of::<sharedEntity_t>() - 516usize];
    ["Alignment of sharedEntity_t"][::std::mem::align_of::<sharedEntity_t>() - 4usize];
    ["Offset of field: sharedEntity_t::s"][::std::mem::offset_of!(sharedEntity_t, s) - 0usize];
    ["Offset of field: sharedEntity_t::r"][::std::mem::offset_of!(sharedEntity_t, r) - 208usize];
};
impl Default for sharedEntity_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub const G_PRINT: gameImport_t = 0;
pub const G_ERROR: gameImport_t = 1;
pub const G_MILLISECONDS: gameImport_t = 2;
pub const G_CVAR_REGISTER: gameImport_t = 3;
pub const G_CVAR_UPDATE: gameImport_t = 4;
pub const G_CVAR_SET: gameImport_t = 5;
pub const G_CVAR_VARIABLE_INTEGER_VALUE: gameImport_t = 6;
pub const G_CVAR_VARIABLE_STRING_BUFFER: gameImport_t = 7;
pub const G_ARGC: gameImport_t = 8;
pub const G_ARGV: gameImport_t = 9;
pub const G_FS_FOPEN_FILE: gameImport_t = 10;
pub const G_FS_READ: gameImport_t = 11;
pub const G_FS_WRITE: gameImport_t = 12;
pub const G_FS_FCLOSE_FILE: gameImport_t = 13;
pub const G_SEND_CONSOLE_COMMAND: gameImport_t = 14;
pub const G_LOCATE_GAME_DATA: gameImport_t = 15;
pub const G_DROP_CLIENT: gameImport_t = 16;
pub const G_SEND_SERVER_COMMAND: gameImport_t = 17;
pub const G_SET_CONFIGSTRING: gameImport_t = 18;
pub const G_GET_CONFIGSTRING: gameImport_t = 19;
pub const G_GET_USERINFO: gameImport_t = 20;
pub const G_SET_USERINFO: gameImport_t = 21;
pub const G_GET_SERVERINFO: gameImport_t = 22;
pub const G_SET_BRUSH_MODEL: gameImport_t = 23;
pub const G_TRACE: gameImport_t = 24;
pub const G_POINT_CONTENTS: gameImport_t = 25;
pub const G_IN_PVS: gameImport_t = 26;
pub const G_IN_PVS_IGNORE_PORTALS: gameImport_t = 27;
pub const G_ADJUST_AREA_PORTAL_STATE: gameImport_t = 28;
pub const G_AREAS_CONNECTED: gameImport_t = 29;
pub const G_LINKENTITY: gameImport_t = 30;
pub const G_UNLINKENTITY: gameImport_t = 31;
pub const G_ENTITIES_IN_BOX: gameImport_t = 32;
pub const G_ENTITY_CONTACT: gameImport_t = 33;
pub const G_BOT_ALLOCATE_CLIENT: gameImport_t = 34;
pub const G_BOT_FREE_CLIENT: gameImport_t = 35;
pub const G_GET_USERCMD: gameImport_t = 36;
pub const G_GET_ENTITY_TOKEN: gameImport_t = 37;
pub const G_FS_GETFILELIST: gameImport_t = 38;
pub const G_DEBUG_POLYGON_CREATE: gameImport_t = 39;
pub const G_DEBUG_POLYGON_DELETE: gameImport_t = 40;
pub const G_REAL_TIME: gameImport_t = 41;
pub const G_SNAPVECTOR: gameImport_t = 42;
pub const G_TRACECAPSULE: gameImport_t = 43;
pub const G_ENTITY_CONTACTCAPSULE: gameImport_t = 44;
pub const G_FS_SEEK: gameImport_t = 45;
pub const BOTLIB_SETUP: gameImport_t = 200;
pub const BOTLIB_SHUTDOWN: gameImport_t = 201;
pub const BOTLIB_LIBVAR_SET: gameImport_t = 202;
pub const BOTLIB_LIBVAR_GET: gameImport_t = 203;
pub const BOTLIB_PC_ADD_GLOBAL_DEFINE: gameImport_t = 204;
pub const BOTLIB_START_FRAME: gameImport_t = 205;
pub const BOTLIB_LOAD_MAP: gameImport_t = 206;
pub const BOTLIB_UPDATENTITY: gameImport_t = 207;
pub const BOTLIB_TEST: gameImport_t = 208;
pub const BOTLIB_GET_SNAPSHOT_ENTITY: gameImport_t = 209;
pub const BOTLIB_GET_CONSOLE_MESSAGE: gameImport_t = 210;
pub const BOTLIB_USER_COMMAND: gameImport_t = 211;
pub const BOTLIB_AAS_ENABLE_ROUTING_AREA: gameImport_t = 300;
pub const BOTLIB_AAS_BBOX_AREAS: gameImport_t = 301;
pub const BOTLIB_AAS_AREA_INFO: gameImport_t = 302;
pub const BOTLIB_AAS_ENTITY_INFO: gameImport_t = 303;
pub const BOTLIB_AAS_INITIALIZED: gameImport_t = 304;
pub const BOTLIB_AAS_PRESENCE_TYPE_BOUNDING_BOX: gameImport_t = 305;
pub const BOTLIB_AAS_TIME: gameImport_t = 306;
pub const BOTLIB_AAS_POINT_AREA_NUM: gameImport_t = 307;
pub const BOTLIB_AAS_TRACE_AREAS: gameImport_t = 308;
pub const BOTLIB_AAS_POINT_CONTENTS: gameImport_t = 309;
pub const BOTLIB_AAS_NEXT_BSP_ENTITY: gameImport_t = 310;
pub const BOTLIB_AAS_VALUE_FOR_BSP_EPAIR_KEY: gameImport_t = 311;
pub const BOTLIB_AAS_VECTOR_FOR_BSP_EPAIR_KEY: gameImport_t = 312;
pub const BOTLIB_AAS_FLOAT_FOR_BSP_EPAIR_KEY: gameImport_t = 313;
pub const BOTLIB_AAS_INT_FOR_BSP_EPAIR_KEY: gameImport_t = 314;
pub const BOTLIB_AAS_AREA_REACHABILITY: gameImport_t = 315;
pub const BOTLIB_AAS_AREA_TRAVEL_TIME_TO_GOAL_AREA: gameImport_t = 316;
pub const BOTLIB_AAS_SWIMMING: gameImport_t = 317;
pub const BOTLIB_AAS_PREDICT_CLIENT_MOVEMENT: gameImport_t = 318;
pub const BOTLIB_EA_SAY: gameImport_t = 400;
pub const BOTLIB_EA_SAY_TEAM: gameImport_t = 401;
pub const BOTLIB_EA_COMMAND: gameImport_t = 402;
pub const BOTLIB_EA_ACTION: gameImport_t = 403;
pub const BOTLIB_EA_GESTURE: gameImport_t = 404;
pub const BOTLIB_EA_TALK: gameImport_t = 405;
pub const BOTLIB_EA_ATTACK: gameImport_t = 406;
pub const BOTLIB_EA_USE: gameImport_t = 407;
pub const BOTLIB_EA_RESPAWN: gameImport_t = 408;
pub const BOTLIB_EA_CROUCH: gameImport_t = 409;
pub const BOTLIB_EA_MOVE_UP: gameImport_t = 410;
pub const BOTLIB_EA_MOVE_DOWN: gameImport_t = 411;
pub const BOTLIB_EA_MOVE_FORWARD: gameImport_t = 412;
pub const BOTLIB_EA_MOVE_BACK: gameImport_t = 413;
pub const BOTLIB_EA_MOVE_LEFT: gameImport_t = 414;
pub const BOTLIB_EA_MOVE_RIGHT: gameImport_t = 415;
pub const BOTLIB_EA_SELECT_WEAPON: gameImport_t = 416;
pub const BOTLIB_EA_JUMP: gameImport_t = 417;
pub const BOTLIB_EA_DELAYED_JUMP: gameImport_t = 418;
pub const BOTLIB_EA_MOVE: gameImport_t = 419;
pub const BOTLIB_EA_VIEW: gameImport_t = 420;
pub const BOTLIB_EA_END_REGULAR: gameImport_t = 421;
pub const BOTLIB_EA_GET_INPUT: gameImport_t = 422;
pub const BOTLIB_EA_RESET_INPUT: gameImport_t = 423;
pub const BOTLIB_AI_LOAD_CHARACTER: gameImport_t = 500;
pub const BOTLIB_AI_FREE_CHARACTER: gameImport_t = 501;
pub const BOTLIB_AI_CHARACTERISTIC_FLOAT: gameImport_t = 502;
pub const BOTLIB_AI_CHARACTERISTIC_BFLOAT: gameImport_t = 503;
pub const BOTLIB_AI_CHARACTERISTIC_INTEGER: gameImport_t = 504;
pub const BOTLIB_AI_CHARACTERISTIC_BINTEGER: gameImport_t = 505;
pub const BOTLIB_AI_CHARACTERISTIC_STRING: gameImport_t = 506;
pub const BOTLIB_AI_ALLOC_CHAT_STATE: gameImport_t = 507;
pub const BOTLIB_AI_FREE_CHAT_STATE: gameImport_t = 508;
pub const BOTLIB_AI_QUEUE_CONSOLE_MESSAGE: gameImport_t = 509;
pub const BOTLIB_AI_REMOVE_CONSOLE_MESSAGE: gameImport_t = 510;
pub const BOTLIB_AI_NEXT_CONSOLE_MESSAGE: gameImport_t = 511;
pub const BOTLIB_AI_NUM_CONSOLE_MESSAGE: gameImport_t = 512;
pub const BOTLIB_AI_INITIAL_CHAT: gameImport_t = 513;
pub const BOTLIB_AI_REPLY_CHAT: gameImport_t = 514;
pub const BOTLIB_AI_CHAT_LENGTH: gameImport_t = 515;
pub const BOTLIB_AI_ENTER_CHAT: gameImport_t = 516;
pub const BOTLIB_AI_STRING_CONTAINS: gameImport_t = 517;
pub const BOTLIB_AI_FIND_MATCH: gameImport_t = 518;
pub const BOTLIB_AI_MATCH_VARIABLE: gameImport_t = 519;
pub const BOTLIB_AI_UNIFY_WHITE_SPACES: gameImport_t = 520;
pub const BOTLIB_AI_REPLACE_SYNONYMS: gameImport_t = 521;
pub const BOTLIB_AI_LOAD_CHAT_FILE: gameImport_t = 522;
pub const BOTLIB_AI_SET_CHAT_GENDER: gameImport_t = 523;
pub const BOTLIB_AI_SET_CHAT_NAME: gameImport_t = 524;
pub const BOTLIB_AI_RESET_GOAL_STATE: gameImport_t = 525;
pub const BOTLIB_AI_RESET_AVOID_GOALS: gameImport_t = 526;
pub const BOTLIB_AI_PUSH_GOAL: gameImport_t = 527;
pub const BOTLIB_AI_POP_GOAL: gameImport_t = 528;
pub const BOTLIB_AI_EMPTY_GOAL_STACK: gameImport_t = 529;
pub const BOTLIB_AI_DUMP_AVOID_GOALS: gameImport_t = 530;
pub const BOTLIB_AI_DUMP_GOAL_STACK: gameImport_t = 531;
pub const BOTLIB_AI_GOAL_NAME: gameImport_t = 532;
pub const BOTLIB_AI_GET_TOP_GOAL: gameImport_t = 533;
pub const BOTLIB_AI_GET_SECOND_GOAL: gameImport_t = 534;
pub const BOTLIB_AI_CHOOSE_LTG_ITEM: gameImport_t = 535;
pub const BOTLIB_AI_CHOOSE_NBG_ITEM: gameImport_t = 536;
pub const BOTLIB_AI_TOUCHING_GOAL: gameImport_t = 537;
pub const BOTLIB_AI_ITEM_GOAL_IN_VIS_BUT_NOT_VISIBLE: gameImport_t = 538;
pub const BOTLIB_AI_GET_LEVEL_ITEM_GOAL: gameImport_t = 539;
pub const BOTLIB_AI_AVOID_GOAL_TIME: gameImport_t = 540;
pub const BOTLIB_AI_INIT_LEVEL_ITEMS: gameImport_t = 541;
pub const BOTLIB_AI_UPDATE_ENTITY_ITEMS: gameImport_t = 542;
pub const BOTLIB_AI_LOAD_ITEM_WEIGHTS: gameImport_t = 543;
pub const BOTLIB_AI_FREE_ITEM_WEIGHTS: gameImport_t = 544;
pub const BOTLIB_AI_SAVE_GOAL_FUZZY_LOGIC: gameImport_t = 545;
pub const BOTLIB_AI_ALLOC_GOAL_STATE: gameImport_t = 546;
pub const BOTLIB_AI_FREE_GOAL_STATE: gameImport_t = 547;
pub const BOTLIB_AI_RESET_MOVE_STATE: gameImport_t = 548;
pub const BOTLIB_AI_MOVE_TO_GOAL: gameImport_t = 549;
pub const BOTLIB_AI_MOVE_IN_DIRECTION: gameImport_t = 550;
pub const BOTLIB_AI_RESET_AVOID_REACH: gameImport_t = 551;
pub const BOTLIB_AI_RESET_LAST_AVOID_REACH: gameImport_t = 552;
pub const BOTLIB_AI_REACHABILITY_AREA: gameImport_t = 553;
pub const BOTLIB_AI_MOVEMENT_VIEW_TARGET: gameImport_t = 554;
pub const BOTLIB_AI_ALLOC_MOVE_STATE: gameImport_t = 555;
pub const BOTLIB_AI_FREE_MOVE_STATE: gameImport_t = 556;
pub const BOTLIB_AI_INIT_MOVE_STATE: gameImport_t = 557;
pub const BOTLIB_AI_CHOOSE_BEST_FIGHT_WEAPON: gameImport_t = 558;
pub const BOTLIB_AI_GET_WEAPON_INFO: gameImport_t = 559;
pub const BOTLIB_AI_LOAD_WEAPON_WEIGHTS: gameImport_t = 560;
pub const BOTLIB_AI_ALLOC_WEAPON_STATE: gameImport_t = 561;
pub const BOTLIB_AI_FREE_WEAPON_STATE: gameImport_t = 562;
pub const BOTLIB_AI_RESET_WEAPON_STATE: gameImport_t = 563;
pub const BOTLIB_AI_GENETIC_PARENTS_AND_CHILD_SELECTION: gameImport_t = 564;
pub const BOTLIB_AI_INTERBREED_GOAL_FUZZY_LOGIC: gameImport_t = 565;
pub const BOTLIB_AI_MUTATE_GOAL_FUZZY_LOGIC: gameImport_t = 566;
pub const BOTLIB_AI_GET_NEXT_CAMP_SPOT_GOAL: gameImport_t = 567;
pub const BOTLIB_AI_GET_MAP_LOCATION_GOAL: gameImport_t = 568;
pub const BOTLIB_AI_NUM_INITIAL_CHATS: gameImport_t = 569;
pub const BOTLIB_AI_GET_CHAT_MESSAGE: gameImport_t = 570;
pub const BOTLIB_AI_REMOVE_FROM_AVOID_GOALS: gameImport_t = 571;
pub const BOTLIB_AI_PREDICT_VISIBLE_POSITION: gameImport_t = 572;
pub const BOTLIB_AI_SET_AVOID_GOAL_TIME: gameImport_t = 573;
pub const BOTLIB_AI_ADD_AVOID_SPOT: gameImport_t = 574;
pub const BOTLIB_AAS_ALTERNATIVE_ROUTE_GOAL: gameImport_t = 575;
pub const BOTLIB_AAS_PREDICT_ROUTE: gameImport_t = 576;
pub const BOTLIB_AAS_POINT_REACHABILITY_AREA_INDEX: gameImport_t = 577;
pub const BOTLIB_PC_LOAD_SOURCE: gameImport_t = 578;
pub const BOTLIB_PC_FREE_SOURCE: gameImport_t = 579;
pub const BOTLIB_PC_READ_TOKEN: gameImport_t = 580;
pub const BOTLIB_PC_SOURCE_FILE_AND_LINE: gameImport_t = 581;
pub type gameImport_t = ::std::ffi::c_uint;
pub const GAME_INIT: gameExport_t = 0;
pub const GAME_SHUTDOWN: gameExport_t = 1;
pub const GAME_CLIENT_CONNECT: gameExport_t = 2;
pub const GAME_CLIENT_BEGIN: gameExport_t = 3;
pub const GAME_CLIENT_USERINFO_CHANGED: gameExport_t = 4;
pub const GAME_CLIENT_DISCONNECT: gameExport_t = 5;
pub const GAME_CLIENT_COMMAND: gameExport_t = 6;
pub const GAME_CLIENT_THINK: gameExport_t = 7;
pub const GAME_RUN_FRAME: gameExport_t = 8;
pub const GAME_CONSOLE_COMMAND: gameExport_t = 9;
pub const BOTAI_START_FRAME: gameExport_t = 10;
pub type gameExport_t = ::std::ffi::c_uint;
pub const GT_FFA: gametype_t = 0;
pub const GT_TOURNAMENT: gametype_t = 1;
pub const GT_SINGLE_PLAYER: gametype_t = 2;
pub const GT_TEAM: gametype_t = 3;
pub const GT_CTF: gametype_t = 4;
pub const GT_1FCTF: gametype_t = 5;
pub const GT_OBELISK: gametype_t = 6;
pub const GT_HARVESTER: gametype_t = 7;
pub const GT_MAX_GAME_TYPE: gametype_t = 8;
pub type gametype_t = ::std::ffi::c_uint;
pub const PERS_SCORE: persEnum_t = 0;
pub const PERS_HITS: persEnum_t = 1;
pub const PERS_RANK: persEnum_t = 2;
pub const PERS_TEAM: persEnum_t = 3;
pub const PERS_SPAWN_COUNT: persEnum_t = 4;
pub const PERS_PLAYEREVENTS: persEnum_t = 5;
pub const PERS_ATTACKER: persEnum_t = 6;
pub const PERS_ATTACKEE_ARMOR: persEnum_t = 7;
pub const PERS_KILLED: persEnum_t = 8;
pub const PERS_IMPRESSIVE_COUNT: persEnum_t = 9;
pub const PERS_EXCELLENT_COUNT: persEnum_t = 10;
pub const PERS_DEFEND_COUNT: persEnum_t = 11;
pub const PERS_ASSIST_COUNT: persEnum_t = 12;
pub const PERS_GAUNTLET_FRAG_COUNT: persEnum_t = 13;
pub const PERS_CAPTURES: persEnum_t = 14;
pub type persEnum_t = ::std::ffi::c_uint;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct svEntity_s {
    pub worldSector: *mut worldSector_s,
    pub nextEntityInWorldSector: *mut svEntity_s,
    pub baseline: entityState_t,
    pub numClusters: ::std::ffi::c_int,
    pub clusternums: [::std::ffi::c_int; 16usize],
    pub lastCluster: ::std::ffi::c_int,
    pub areanum: ::std::ffi::c_int,
    pub areanum2: ::std::ffi::c_int,
    pub snapshotCounter: ::std::ffi::c_int,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of svEntity_s"][::std::mem::size_of::<svEntity_s>() - 312usize];
    ["Alignment of svEntity_s"][::std::mem::align_of::<svEntity_s>() - 8usize];
    ["Offset of field: svEntity_s::worldSector"]
        [::std::mem::offset_of!(svEntity_s, worldSector) - 0usize];
    ["Offset of field: svEntity_s::nextEntityInWorldSector"]
        [::std::mem::offset_of!(svEntity_s, nextEntityInWorldSector) - 8usize];
    ["Offset of field: svEntity_s::baseline"]
        [::std::mem::offset_of!(svEntity_s, baseline) - 16usize];
    ["Offset of field: svEntity_s::numClusters"]
        [::std::mem::offset_of!(svEntity_s, numClusters) - 224usize];
    ["Offset of field: svEntity_s::clusternums"]
        [::std::mem::offset_of!(svEntity_s, clusternums) - 228usize];
    ["Offset of field: svEntity_s::lastCluster"]
        [::std::mem::offset_of!(svEntity_s, lastCluster) - 292usize];
    ["Offset of field: svEntity_s::areanum"]
        [::std::mem::offset_of!(svEntity_s, areanum) - 296usize];
    ["Offset of field: svEntity_s::areanum2"]
        [::std::mem::offset_of!(svEntity_s, areanum2) - 300usize];
    ["Offset of field: svEntity_s::snapshotCounter"]
        [::std::mem::offset_of!(svEntity_s, snapshotCounter) - 304usize];
};
impl Default for svEntity_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type svEntity_t = svEntity_s;
pub const SS_DEAD: serverState_t = 0;
pub const SS_LOADING: serverState_t = 1;
pub const SS_GAME: serverState_t = 2;
pub type serverState_t = ::std::ffi::c_uint;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct server_t {
    pub state: serverState_t,
    pub restarting: qboolean,
    pub serverId: ::std::ffi::c_int,
    pub restartedServerId: ::std::ffi::c_int,
    pub checksumFeed: ::std::ffi::c_int,
    pub checksumFeedServerId: ::std::ffi::c_int,
    pub snapshotCounter: ::std::ffi::c_int,
    pub timeResidual: ::std::ffi::c_int,
    pub nextFrameTime: ::std::ffi::c_int,
    pub models: [*mut cmodel_s; 256usize],
    pub configstrings: [*mut ::std::ffi::c_char; 1024usize],
    pub svEntities: [svEntity_t; 1024usize],
    pub entityParsePoint: *mut ::std::ffi::c_char,
    pub gentities: *mut sharedEntity_t,
    pub gentitySize: ::std::ffi::c_int,
    pub num_entities: ::std::ffi::c_int,
    pub gameClients: *mut playerState_t,
    pub gameClientSize: ::std::ffi::c_int,
    pub restartTime: ::std::ffi::c_int,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of server_t"][::std::mem::size_of::<server_t>() - 329808usize];
    ["Alignment of server_t"][::std::mem::align_of::<server_t>() - 8usize];
    ["Offset of field: server_t::state"][::std::mem::offset_of!(server_t, state) - 0usize];
    ["Offset of field: server_t::restarting"]
        [::std::mem::offset_of!(server_t, restarting) - 4usize];
    ["Offset of field: server_t::serverId"][::std::mem::offset_of!(server_t, serverId) - 8usize];
    ["Offset of field: server_t::restartedServerId"]
        [::std::mem::offset_of!(server_t, restartedServerId) - 12usize];
    ["Offset of field: server_t::checksumFeed"]
        [::std::mem::offset_of!(server_t, checksumFeed) - 16usize];
    ["Offset of field: server_t::checksumFeedServerId"]
        [::std::mem::offset_of!(server_t, checksumFeedServerId) - 20usize];
    ["Offset of field: server_t::snapshotCounter"]
        [::std::mem::offset_of!(server_t, snapshotCounter) - 24usize];
    ["Offset of field: server_t::timeResidual"]
        [::std::mem::offset_of!(server_t, timeResidual) - 28usize];
    ["Offset of field: server_t::nextFrameTime"]
        [::std::mem::offset_of!(server_t, nextFrameTime) - 32usize];
    ["Offset of field: server_t::models"][::std::mem::offset_of!(server_t, models) - 40usize];
    ["Offset of field: server_t::configstrings"]
        [::std::mem::offset_of!(server_t, configstrings) - 2088usize];
    ["Offset of field: server_t::svEntities"]
        [::std::mem::offset_of!(server_t, svEntities) - 10280usize];
    ["Offset of field: server_t::entityParsePoint"]
        [::std::mem::offset_of!(server_t, entityParsePoint) - 329768usize];
    ["Offset of field: server_t::gentities"]
        [::std::mem::offset_of!(server_t, gentities) - 329776usize];
    ["Offset of field: server_t::gentitySize"]
        [::std::mem::offset_of!(server_t, gentitySize) - 329784usize];
    ["Offset of field: server_t::num_entities"]
        [::std::mem::offset_of!(server_t, num_entities) - 329788usize];
    ["Offset of field: server_t::gameClients"]
        [::std::mem::offset_of!(server_t, gameClients) - 329792usize];
    ["Offset of field: server_t::gameClientSize"]
        [::std::mem::offset_of!(server_t, gameClientSize) - 329800usize];
    ["Offset of field: server_t::restartTime"]
        [::std::mem::offset_of!(server_t, restartTime) - 329804usize];
};
impl Default for server_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct clientSnapshot_t {
    pub areabytes: ::std::ffi::c_int,
    pub areabits: [byte; 32usize],
    pub ps: playerState_t,
    pub num_entities: ::std::ffi::c_int,
    pub first_entity: ::std::ffi::c_int,
    pub messageSent: ::std::ffi::c_int,
    pub messageAcked: ::std::ffi::c_int,
    pub messageSize: ::std::ffi::c_int,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of clientSnapshot_t"][::std::mem::size_of::<clientSnapshot_t>() - 524usize];
    ["Alignment of clientSnapshot_t"][::std::mem::align_of::<clientSnapshot_t>() - 4usize];
    ["Offset of field: clientSnapshot_t::areabytes"]
        [::std::mem::offset_of!(clientSnapshot_t, areabytes) - 0usize];
    ["Offset of field: clientSnapshot_t::areabits"]
        [::std::mem::offset_of!(clientSnapshot_t, areabits) - 4usize];
    ["Offset of field: clientSnapshot_t::ps"]
        [::std::mem::offset_of!(clientSnapshot_t, ps) - 36usize];
    ["Offset of field: clientSnapshot_t::num_entities"]
        [::std::mem::offset_of!(clientSnapshot_t, num_entities) - 504usize];
    ["Offset of field: clientSnapshot_t::first_entity"]
        [::std::mem::offset_of!(clientSnapshot_t, first_entity) - 508usize];
    ["Offset of field: clientSnapshot_t::messageSent"]
        [::std::mem::offset_of!(clientSnapshot_t, messageSent) - 512usize];
    ["Offset of field: clientSnapshot_t::messageAcked"]
        [::std::mem::offset_of!(clientSnapshot_t, messageAcked) - 516usize];
    ["Offset of field: clientSnapshot_t::messageSize"]
        [::std::mem::offset_of!(clientSnapshot_t, messageSize) - 520usize];
};
impl Default for clientSnapshot_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub const CS_FREE: clientState_t = 0;
pub const CS_ZOMBIE: clientState_t = 1;
pub const CS_CONNECTED: clientState_t = 2;
pub const CS_PRIMED: clientState_t = 3;
pub const CS_ACTIVE: clientState_t = 4;
pub type clientState_t = ::std::ffi::c_uint;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct netchan_buffer_s {
    pub msg: msg_t,
    pub msgBuffer: [byte; 16384usize],
    pub next: *mut netchan_buffer_s,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of netchan_buffer_s"][::std::mem::size_of::<netchan_buffer_s>() - 16432usize];
    ["Alignment of netchan_buffer_s"][::std::mem::align_of::<netchan_buffer_s>() - 8usize];
    ["Offset of field: netchan_buffer_s::msg"]
        [::std::mem::offset_of!(netchan_buffer_s, msg) - 0usize];
    ["Offset of field: netchan_buffer_s::msgBuffer"]
        [::std::mem::offset_of!(netchan_buffer_s, msgBuffer) - 40usize];
    ["Offset of field: netchan_buffer_s::next"]
        [::std::mem::offset_of!(netchan_buffer_s, next) - 16424usize];
};
impl Default for netchan_buffer_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type netchan_buffer_t = netchan_buffer_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct client_s {
    pub state: clientState_t,
    pub userinfo: [::std::ffi::c_char; 1024usize],
    pub reliableCommands: [[::std::ffi::c_char; 1024usize]; 64usize],
    pub reliableSequence: ::std::ffi::c_int,
    pub reliableAcknowledge: ::std::ffi::c_int,
    pub reliableSent: ::std::ffi::c_int,
    pub messageAcknowledge: ::std::ffi::c_int,
    pub gamestateMessageNum: ::std::ffi::c_int,
    pub challenge: ::std::ffi::c_int,
    pub lastUsercmd: usercmd_t,
    pub lastMessageNum: ::std::ffi::c_int,
    pub lastClientCommand: ::std::ffi::c_int,
    pub lastClientCommandString: [::std::ffi::c_char; 1024usize],
    pub gentity: *mut sharedEntity_t,
    pub name: [::std::ffi::c_char; 32usize],
    pub downloadName: [::std::ffi::c_char; 64usize],
    pub download: fileHandle_t,
    pub downloadSize: ::std::ffi::c_int,
    pub downloadCount: ::std::ffi::c_int,
    pub downloadClientBlock: ::std::ffi::c_int,
    pub downloadCurrentBlock: ::std::ffi::c_int,
    pub downloadXmitBlock: ::std::ffi::c_int,
    pub downloadBlocks: [*mut ::std::ffi::c_uchar; 8usize],
    pub downloadBlockSize: [::std::ffi::c_int; 8usize],
    pub downloadEOF: qboolean,
    pub downloadSendTime: ::std::ffi::c_int,
    pub deltaMessage: ::std::ffi::c_int,
    pub nextReliableTime: ::std::ffi::c_int,
    pub lastPacketTime: ::std::ffi::c_int,
    pub lastConnectTime: ::std::ffi::c_int,
    pub nextSnapshotTime: ::std::ffi::c_int,
    pub rateDelayed: qboolean,
    pub timeoutCount: ::std::ffi::c_int,
    pub frames: [clientSnapshot_t; 32usize],
    pub ping: ::std::ffi::c_int,
    pub rate: ::std::ffi::c_int,
    pub snapshotMsec: ::std::ffi::c_int,
    pub pureAuthentic: ::std::ffi::c_int,
    pub gotCP: qboolean,
    pub netchan: netchan_t,
    pub netchan_start_queue: *mut netchan_buffer_t,
    pub netchan_end_queue: *mut *mut netchan_buffer_t,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of client_s"][::std::mem::size_of::<client_s>() - 117544usize];
    ["Alignment of client_s"][::std::mem::align_of::<client_s>() - 8usize];
    ["Offset of field: client_s::state"][::std::mem::offset_of!(client_s, state) - 0usize];
    ["Offset of field: client_s::userinfo"][::std::mem::offset_of!(client_s, userinfo) - 4usize];
    ["Offset of field: client_s::reliableCommands"]
        [::std::mem::offset_of!(client_s, reliableCommands) - 1028usize];
    ["Offset of field: client_s::reliableSequence"]
        [::std::mem::offset_of!(client_s, reliableSequence) - 66564usize];
    ["Offset of field: client_s::reliableAcknowledge"]
        [::std::mem::offset_of!(client_s, reliableAcknowledge) - 66568usize];
    ["Offset of field: client_s::reliableSent"]
        [::std::mem::offset_of!(client_s, reliableSent) - 66572usize];
    ["Offset of field: client_s::messageAcknowledge"]
        [::std::mem::offset_of!(client_s, messageAcknowledge) - 66576usize];
    ["Offset of field: client_s::gamestateMessageNum"]
        [::std::mem::offset_of!(client_s, gamestateMessageNum) - 66580usize];
    ["Offset of field: client_s::challenge"]
        [::std::mem::offset_of!(client_s, challenge) - 66584usize];
    ["Offset of field: client_s::lastUsercmd"]
        [::std::mem::offset_of!(client_s, lastUsercmd) - 66588usize];
    ["Offset of field: client_s::lastMessageNum"]
        [::std::mem::offset_of!(client_s, lastMessageNum) - 66612usize];
    ["Offset of field: client_s::lastClientCommand"]
        [::std::mem::offset_of!(client_s, lastClientCommand) - 66616usize];
    ["Offset of field: client_s::lastClientCommandString"]
        [::std::mem::offset_of!(client_s, lastClientCommandString) - 66620usize];
    ["Offset of field: client_s::gentity"][::std::mem::offset_of!(client_s, gentity) - 67648usize];
    ["Offset of field: client_s::name"][::std::mem::offset_of!(client_s, name) - 67656usize];
    ["Offset of field: client_s::downloadName"]
        [::std::mem::offset_of!(client_s, downloadName) - 67688usize];
    ["Offset of field: client_s::download"]
        [::std::mem::offset_of!(client_s, download) - 67752usize];
    ["Offset of field: client_s::downloadSize"]
        [::std::mem::offset_of!(client_s, downloadSize) - 67756usize];
    ["Offset of field: client_s::downloadCount"]
        [::std::mem::offset_of!(client_s, downloadCount) - 67760usize];
    ["Offset of field: client_s::downloadClientBlock"]
        [::std::mem::offset_of!(client_s, downloadClientBlock) - 67764usize];
    ["Offset of field: client_s::downloadCurrentBlock"]
        [::std::mem::offset_of!(client_s, downloadCurrentBlock) - 67768usize];
    ["Offset of field: client_s::downloadXmitBlock"]
        [::std::mem::offset_of!(client_s, downloadXmitBlock) - 67772usize];
    ["Offset of field: client_s::downloadBlocks"]
        [::std::mem::offset_of!(client_s, downloadBlocks) - 67776usize];
    ["Offset of field: client_s::downloadBlockSize"]
        [::std::mem::offset_of!(client_s, downloadBlockSize) - 67840usize];
    ["Offset of field: client_s::downloadEOF"]
        [::std::mem::offset_of!(client_s, downloadEOF) - 67872usize];
    ["Offset of field: client_s::downloadSendTime"]
        [::std::mem::offset_of!(client_s, downloadSendTime) - 67876usize];
    ["Offset of field: client_s::deltaMessage"]
        [::std::mem::offset_of!(client_s, deltaMessage) - 67880usize];
    ["Offset of field: client_s::nextReliableTime"]
        [::std::mem::offset_of!(client_s, nextReliableTime) - 67884usize];
    ["Offset of field: client_s::lastPacketTime"]
        [::std::mem::offset_of!(client_s, lastPacketTime) - 67888usize];
    ["Offset of field: client_s::lastConnectTime"]
        [::std::mem::offset_of!(client_s, lastConnectTime) - 67892usize];
    ["Offset of field: client_s::nextSnapshotTime"]
        [::std::mem::offset_of!(client_s, nextSnapshotTime) - 67896usize];
    ["Offset of field: client_s::rateDelayed"]
        [::std::mem::offset_of!(client_s, rateDelayed) - 67900usize];
    ["Offset of field: client_s::timeoutCount"]
        [::std::mem::offset_of!(client_s, timeoutCount) - 67904usize];
    ["Offset of field: client_s::frames"][::std::mem::offset_of!(client_s, frames) - 67908usize];
    ["Offset of field: client_s::ping"][::std::mem::offset_of!(client_s, ping) - 84676usize];
    ["Offset of field: client_s::rate"][::std::mem::offset_of!(client_s, rate) - 84680usize];
    ["Offset of field: client_s::snapshotMsec"]
        [::std::mem::offset_of!(client_s, snapshotMsec) - 84684usize];
    ["Offset of field: client_s::pureAuthentic"]
        [::std::mem::offset_of!(client_s, pureAuthentic) - 84688usize];
    ["Offset of field: client_s::gotCP"][::std::mem::offset_of!(client_s, gotCP) - 84692usize];
    ["Offset of field: client_s::netchan"][::std::mem::offset_of!(client_s, netchan) - 84696usize];
    ["Offset of field: client_s::netchan_start_queue"]
        [::std::mem::offset_of!(client_s, netchan_start_queue) - 117528usize];
    ["Offset of field: client_s::netchan_end_queue"]
        [::std::mem::offset_of!(client_s, netchan_end_queue) - 117536usize];
};
impl Default for client_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type client_t = client_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct challenge_t {
    pub adr: netadr_t,
    pub challenge: ::std::ffi::c_int,
    pub time: ::std::ffi::c_int,
    pub pingTime: ::std::ffi::c_int,
    pub firstTime: ::std::ffi::c_int,
    pub connected: qboolean,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of challenge_t"][::std::mem::size_of::<challenge_t>() - 40usize];
    ["Alignment of challenge_t"][::std::mem::align_of::<challenge_t>() - 4usize];
    ["Offset of field: challenge_t::adr"][::std::mem::offset_of!(challenge_t, adr) - 0usize];
    ["Offset of field: challenge_t::challenge"]
        [::std::mem::offset_of!(challenge_t, challenge) - 20usize];
    ["Offset of field: challenge_t::time"][::std::mem::offset_of!(challenge_t, time) - 24usize];
    ["Offset of field: challenge_t::pingTime"]
        [::std::mem::offset_of!(challenge_t, pingTime) - 28usize];
    ["Offset of field: challenge_t::firstTime"]
        [::std::mem::offset_of!(challenge_t, firstTime) - 32usize];
    ["Offset of field: challenge_t::connected"]
        [::std::mem::offset_of!(challenge_t, connected) - 36usize];
};
impl Default for challenge_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct serverStatic_t {
    pub initialized: qboolean,
    pub time: ::std::ffi::c_int,
    pub snapFlagServerBit: ::std::ffi::c_int,
    pub clients: *mut client_t,
    pub numSnapshotEntities: ::std::ffi::c_int,
    pub nextSnapshotEntities: ::std::ffi::c_int,
    pub snapshotEntities: *mut entityState_t,
    pub nextHeartbeatTime: ::std::ffi::c_int,
    pub challenges: [challenge_t; 1024usize],
    pub redirectAddress: netadr_t,
    pub authorizeAddress: netadr_t,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of serverStatic_t"][::std::mem::size_of::<serverStatic_t>() - 41048usize];
    ["Alignment of serverStatic_t"][::std::mem::align_of::<serverStatic_t>() - 8usize];
    ["Offset of field: serverStatic_t::initialized"]
        [::std::mem::offset_of!(serverStatic_t, initialized) - 0usize];
    ["Offset of field: serverStatic_t::time"]
        [::std::mem::offset_of!(serverStatic_t, time) - 4usize];
    ["Offset of field: serverStatic_t::snapFlagServerBit"]
        [::std::mem::offset_of!(serverStatic_t, snapFlagServerBit) - 8usize];
    ["Offset of field: serverStatic_t::clients"]
        [::std::mem::offset_of!(serverStatic_t, clients) - 16usize];
    ["Offset of field: serverStatic_t::numSnapshotEntities"]
        [::std::mem::offset_of!(serverStatic_t, numSnapshotEntities) - 24usize];
    ["Offset of field: serverStatic_t::nextSnapshotEntities"]
        [::std::mem::offset_of!(serverStatic_t, nextSnapshotEntities) - 28usize];
    ["Offset of field: serverStatic_t::snapshotEntities"]
        [::std::mem::offset_of!(serverStatic_t, snapshotEntities) - 32usize];
    ["Offset of field: serverStatic_t::nextHeartbeatTime"]
        [::std::mem::offset_of!(serverStatic_t, nextHeartbeatTime) - 40usize];
    ["Offset of field: serverStatic_t::challenges"]
        [::std::mem::offset_of!(serverStatic_t, challenges) - 44usize];
    ["Offset of field: serverStatic_t::redirectAddress"]
        [::std::mem::offset_of!(serverStatic_t, redirectAddress) - 41004usize];
    ["Offset of field: serverStatic_t::authorizeAddress"]
        [::std::mem::offset_of!(serverStatic_t, authorizeAddress) - 41024usize];
};
impl Default for serverStatic_t {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Debug)]
pub struct aas_clientmove_s {
    _unused: [u8; 0],
}
#[repr(C)]
#[derive(Debug)]
pub struct aas_entityinfo_s {
    _unused: [u8; 0],
}
#[repr(C)]
#[derive(Debug)]
pub struct aas_areainfo_s {
    _unused: [u8; 0],
}
#[repr(C)]
#[derive(Debug)]
pub struct aas_altroutegoal_s {
    _unused: [u8; 0],
}
#[repr(C)]
#[derive(Debug)]
pub struct aas_predictroute_s {
    _unused: [u8; 0],
}
#[repr(C)]
#[derive(Debug)]
pub struct bot_consolemessage_s {
    _unused: [u8; 0],
}
#[repr(C)]
#[derive(Debug)]
pub struct bot_match_s {
    _unused: [u8; 0],
}
#[repr(C)]
#[derive(Debug)]
pub struct bot_goal_s {
    _unused: [u8; 0],
}
#[repr(C)]
#[derive(Debug)]
pub struct bot_moveresult_s {
    _unused: [u8; 0],
}
#[repr(C)]
#[derive(Debug)]
pub struct bot_initmove_s {
    _unused: [u8; 0],
}
#[repr(C)]
#[derive(Debug)]
pub struct weaponinfo_s {
    _unused: [u8; 0],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bot_input_s {
    pub thinktime: f32,
    pub dir: vec3_t,
    pub speed: f32,
    pub viewangles: vec3_t,
    pub actionflags: ::std::ffi::c_int,
    pub weapon: ::std::ffi::c_int,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of bot_input_s"][::std::mem::size_of::<bot_input_s>() - 40usize];
    ["Alignment of bot_input_s"][::std::mem::align_of::<bot_input_s>() - 4usize];
    ["Offset of field: bot_input_s::thinktime"]
        [::std::mem::offset_of!(bot_input_s, thinktime) - 0usize];
    ["Offset of field: bot_input_s::dir"][::std::mem::offset_of!(bot_input_s, dir) - 4usize];
    ["Offset of field: bot_input_s::speed"][::std::mem::offset_of!(bot_input_s, speed) - 16usize];
    ["Offset of field: bot_input_s::viewangles"]
        [::std::mem::offset_of!(bot_input_s, viewangles) - 20usize];
    ["Offset of field: bot_input_s::actionflags"]
        [::std::mem::offset_of!(bot_input_s, actionflags) - 32usize];
    ["Offset of field: bot_input_s::weapon"][::std::mem::offset_of!(bot_input_s, weapon) - 36usize];
};
impl Default for bot_input_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type bot_input_t = bot_input_s;
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct bsp_surface_s {
    pub name: [::std::ffi::c_char; 16usize],
    pub flags: ::std::ffi::c_int,
    pub value: ::std::ffi::c_int,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of bsp_surface_s"][::std::mem::size_of::<bsp_surface_s>() - 24usize];
    ["Alignment of bsp_surface_s"][::std::mem::align_of::<bsp_surface_s>() - 4usize];
    ["Offset of field: bsp_surface_s::name"][::std::mem::offset_of!(bsp_surface_s, name) - 0usize];
    ["Offset of field: bsp_surface_s::flags"]
        [::std::mem::offset_of!(bsp_surface_s, flags) - 16usize];
    ["Offset of field: bsp_surface_s::value"]
        [::std::mem::offset_of!(bsp_surface_s, value) - 20usize];
};
pub type bsp_surface_t = bsp_surface_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bsp_trace_s {
    pub allsolid: qboolean,
    pub startsolid: qboolean,
    pub fraction: f32,
    pub endpos: vec3_t,
    pub plane: cplane_t,
    pub exp_dist: f32,
    pub sidenum: ::std::ffi::c_int,
    pub surface: bsp_surface_t,
    pub contents: ::std::ffi::c_int,
    pub ent: ::std::ffi::c_int,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of bsp_trace_s"][::std::mem::size_of::<bsp_trace_s>() - 84usize];
    ["Alignment of bsp_trace_s"][::std::mem::align_of::<bsp_trace_s>() - 4usize];
    ["Offset of field: bsp_trace_s::allsolid"]
        [::std::mem::offset_of!(bsp_trace_s, allsolid) - 0usize];
    ["Offset of field: bsp_trace_s::startsolid"]
        [::std::mem::offset_of!(bsp_trace_s, startsolid) - 4usize];
    ["Offset of field: bsp_trace_s::fraction"]
        [::std::mem::offset_of!(bsp_trace_s, fraction) - 8usize];
    ["Offset of field: bsp_trace_s::endpos"][::std::mem::offset_of!(bsp_trace_s, endpos) - 12usize];
    ["Offset of field: bsp_trace_s::plane"][::std::mem::offset_of!(bsp_trace_s, plane) - 24usize];
    ["Offset of field: bsp_trace_s::exp_dist"]
        [::std::mem::offset_of!(bsp_trace_s, exp_dist) - 44usize];
    ["Offset of field: bsp_trace_s::sidenum"]
        [::std::mem::offset_of!(bsp_trace_s, sidenum) - 48usize];
    ["Offset of field: bsp_trace_s::surface"]
        [::std::mem::offset_of!(bsp_trace_s, surface) - 52usize];
    ["Offset of field: bsp_trace_s::contents"]
        [::std::mem::offset_of!(bsp_trace_s, contents) - 76usize];
    ["Offset of field: bsp_trace_s::ent"][::std::mem::offset_of!(bsp_trace_s, ent) - 80usize];
};
impl Default for bsp_trace_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type bsp_trace_t = bsp_trace_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bot_entitystate_s {
    pub type_: ::std::ffi::c_int,
    pub flags: ::std::ffi::c_int,
    pub origin: vec3_t,
    pub angles: vec3_t,
    pub old_origin: vec3_t,
    pub mins: vec3_t,
    pub maxs: vec3_t,
    pub groundent: ::std::ffi::c_int,
    pub solid: ::std::ffi::c_int,
    pub modelindex: ::std::ffi::c_int,
    pub modelindex2: ::std::ffi::c_int,
    pub frame: ::std::ffi::c_int,
    pub event: ::std::ffi::c_int,
    pub eventParm: ::std::ffi::c_int,
    pub powerups: ::std::ffi::c_int,
    pub weapon: ::std::ffi::c_int,
    pub legsAnim: ::std::ffi::c_int,
    pub torsoAnim: ::std::ffi::c_int,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of bot_entitystate_s"][::std::mem::size_of::<bot_entitystate_s>() - 112usize];
    ["Alignment of bot_entitystate_s"][::std::mem::align_of::<bot_entitystate_s>() - 4usize];
    ["Offset of field: bot_entitystate_s::type_"]
        [::std::mem::offset_of!(bot_entitystate_s, type_) - 0usize];
    ["Offset of field: bot_entitystate_s::flags"]
        [::std::mem::offset_of!(bot_entitystate_s, flags) - 4usize];
    ["Offset of field: bot_entitystate_s::origin"]
        [::std::mem::offset_of!(bot_entitystate_s, origin) - 8usize];
    ["Offset of field: bot_entitystate_s::angles"]
        [::std::mem::offset_of!(bot_entitystate_s, angles) - 20usize];
    ["Offset of field: bot_entitystate_s::old_origin"]
        [::std::mem::offset_of!(bot_entitystate_s, old_origin) - 32usize];
    ["Offset of field: bot_entitystate_s::mins"]
        [::std::mem::offset_of!(bot_entitystate_s, mins) - 44usize];
    ["Offset of field: bot_entitystate_s::maxs"]
        [::std::mem::offset_of!(bot_entitystate_s, maxs) - 56usize];
    ["Offset of field: bot_entitystate_s::groundent"]
        [::std::mem::offset_of!(bot_entitystate_s, groundent) - 68usize];
    ["Offset of field: bot_entitystate_s::solid"]
        [::std::mem::offset_of!(bot_entitystate_s, solid) - 72usize];
    ["Offset of field: bot_entitystate_s::modelindex"]
        [::std::mem::offset_of!(bot_entitystate_s, modelindex) - 76usize];
    ["Offset of field: bot_entitystate_s::modelindex2"]
        [::std::mem::offset_of!(bot_entitystate_s, modelindex2) - 80usize];
    ["Offset of field: bot_entitystate_s::frame"]
        [::std::mem::offset_of!(bot_entitystate_s, frame) - 84usize];
    ["Offset of field: bot_entitystate_s::event"]
        [::std::mem::offset_of!(bot_entitystate_s, event) - 88usize];
    ["Offset of field: bot_entitystate_s::eventParm"]
        [::std::mem::offset_of!(bot_entitystate_s, eventParm) - 92usize];
    ["Offset of field: bot_entitystate_s::powerups"]
        [::std::mem::offset_of!(bot_entitystate_s, powerups) - 96usize];
    ["Offset of field: bot_entitystate_s::weapon"]
        [::std::mem::offset_of!(bot_entitystate_s, weapon) - 100usize];
    ["Offset of field: bot_entitystate_s::legsAnim"]
        [::std::mem::offset_of!(bot_entitystate_s, legsAnim) - 104usize];
    ["Offset of field: bot_entitystate_s::torsoAnim"]
        [::std::mem::offset_of!(bot_entitystate_s, torsoAnim) - 108usize];
};
impl Default for bot_entitystate_s {
    fn default() -> Self {
        let mut s = ::std::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::std::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type bot_entitystate_t = bot_entitystate_s;
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct botlib_import_s {
    pub Print: ::std::option::Option<
        unsafe extern "C" fn(type_: ::std::ffi::c_int, fmt: *mut ::std::ffi::c_char, ...),
    >,
    pub Trace: ::std::option::Option<
        unsafe extern "C" fn(
            trace: *mut bsp_trace_t,
            start: *mut vec_t,
            mins: *mut vec_t,
            maxs: *mut vec_t,
            end: *mut vec_t,
            passent: ::std::ffi::c_int,
            contentmask: ::std::ffi::c_int,
        ),
    >,
    pub EntityTrace: ::std::option::Option<
        unsafe extern "C" fn(
            trace: *mut bsp_trace_t,
            start: *mut vec_t,
            mins: *mut vec_t,
            maxs: *mut vec_t,
            end: *mut vec_t,
            entnum: ::std::ffi::c_int,
            contentmask: ::std::ffi::c_int,
        ),
    >,
    pub PointContents:
        ::std::option::Option<unsafe extern "C" fn(point: *mut vec_t) -> ::std::ffi::c_int>,
    pub inPVS: ::std::option::Option<
        unsafe extern "C" fn(p1: *mut vec_t, p2: *mut vec_t) -> ::std::ffi::c_int,
    >,
    pub BSPEntityData: ::std::option::Option<unsafe extern "C" fn() -> *mut ::std::ffi::c_char>,
    pub BSPModelMinsMaxsOrigin: ::std::option::Option<
        unsafe extern "C" fn(
            modelnum: ::std::ffi::c_int,
            angles: *mut vec_t,
            mins: *mut vec_t,
            maxs: *mut vec_t,
            origin: *mut vec_t,
        ),
    >,
    pub BotClientCommand: ::std::option::Option<
        unsafe extern "C" fn(client: ::std::ffi::c_int, command: *mut ::std::ffi::c_char),
    >,
    pub GetMemory: ::std::option::Option<
        unsafe extern "C" fn(size: ::std::ffi::c_int) -> *mut ::std::ffi::c_void,
    >,
    pub FreeMemory: ::std::option::Option<unsafe extern "C" fn(ptr: *mut ::std::ffi::c_void)>,
    pub AvailableMemory: ::std::option::Option<unsafe extern "C" fn() -> ::std::ffi::c_int>,
    pub HunkAlloc: ::std::option::Option<
        unsafe extern "C" fn(size: ::std::ffi::c_int) -> *mut ::std::ffi::c_void,
    >,
    pub FS_FOpenFile: ::std::option::Option<
        unsafe extern "C" fn(
            qpath: *const ::std::ffi::c_char,
            file: *mut fileHandle_t,
            mode: fsMode_t,
        ) -> ::std::ffi::c_int,
    >,
    pub FS_Read: ::std::option::Option<
        unsafe extern "C" fn(
            buffer: *mut ::std::ffi::c_void,
            len: ::std::ffi::c_int,
            f: fileHandle_t,
        ) -> ::std::ffi::c_int,
    >,
    pub FS_Write: ::std::option::Option<
        unsafe extern "C" fn(
            buffer: *const ::std::ffi::c_void,
            len: ::std::ffi::c_int,
            f: fileHandle_t,
        ) -> ::std::ffi::c_int,
    >,
    pub FS_FCloseFile: ::std::option::Option<unsafe extern "C" fn(f: fileHandle_t)>,
    pub FS_Seek: ::std::option::Option<
        unsafe extern "C" fn(
            f: fileHandle_t,
            offset: ::std::ffi::c_long,
            origin: ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
    pub DebugLineCreate: ::std::option::Option<unsafe extern "C" fn() -> ::std::ffi::c_int>,
    pub DebugLineDelete: ::std::option::Option<unsafe extern "C" fn(line: ::std::ffi::c_int)>,
    pub DebugLineShow: ::std::option::Option<
        unsafe extern "C" fn(
            line: ::std::ffi::c_int,
            start: *mut vec_t,
            end: *mut vec_t,
            color: ::std::ffi::c_int,
        ),
    >,
    pub DebugPolygonCreate: ::std::option::Option<
        unsafe extern "C" fn(
            color: ::std::ffi::c_int,
            numPoints: ::std::ffi::c_int,
            points: *mut vec3_t,
        ) -> ::std::ffi::c_int,
    >,
    pub DebugPolygonDelete: ::std::option::Option<unsafe extern "C" fn(id: ::std::ffi::c_int)>,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of botlib_import_s"][::std::mem::size_of::<botlib_import_s>() - 176usize];
    ["Alignment of botlib_import_s"][::std::mem::align_of::<botlib_import_s>() - 8usize];
    ["Offset of field: botlib_import_s::Print"]
        [::std::mem::offset_of!(botlib_import_s, Print) - 0usize];
    ["Offset of field: botlib_import_s::Trace"]
        [::std::mem::offset_of!(botlib_import_s, Trace) - 8usize];
    ["Offset of field: botlib_import_s::EntityTrace"]
        [::std::mem::offset_of!(botlib_import_s, EntityTrace) - 16usize];
    ["Offset of field: botlib_import_s::PointContents"]
        [::std::mem::offset_of!(botlib_import_s, PointContents) - 24usize];
    ["Offset of field: botlib_import_s::inPVS"]
        [::std::mem::offset_of!(botlib_import_s, inPVS) - 32usize];
    ["Offset of field: botlib_import_s::BSPEntityData"]
        [::std::mem::offset_of!(botlib_import_s, BSPEntityData) - 40usize];
    ["Offset of field: botlib_import_s::BSPModelMinsMaxsOrigin"]
        [::std::mem::offset_of!(botlib_import_s, BSPModelMinsMaxsOrigin) - 48usize];
    ["Offset of field: botlib_import_s::BotClientCommand"]
        [::std::mem::offset_of!(botlib_import_s, BotClientCommand) - 56usize];
    ["Offset of field: botlib_import_s::GetMemory"]
        [::std::mem::offset_of!(botlib_import_s, GetMemory) - 64usize];
    ["Offset of field: botlib_import_s::FreeMemory"]
        [::std::mem::offset_of!(botlib_import_s, FreeMemory) - 72usize];
    ["Offset of field: botlib_import_s::AvailableMemory"]
        [::std::mem::offset_of!(botlib_import_s, AvailableMemory) - 80usize];
    ["Offset of field: botlib_import_s::HunkAlloc"]
        [::std::mem::offset_of!(botlib_import_s, HunkAlloc) - 88usize];
    ["Offset of field: botlib_import_s::FS_FOpenFile"]
        [::std::mem::offset_of!(botlib_import_s, FS_FOpenFile) - 96usize];
    ["Offset of field: botlib_import_s::FS_Read"]
        [::std::mem::offset_of!(botlib_import_s, FS_Read) - 104usize];
    ["Offset of field: botlib_import_s::FS_Write"]
        [::std::mem::offset_of!(botlib_import_s, FS_Write) - 112usize];
    ["Offset of field: botlib_import_s::FS_FCloseFile"]
        [::std::mem::offset_of!(botlib_import_s, FS_FCloseFile) - 120usize];
    ["Offset of field: botlib_import_s::FS_Seek"]
        [::std::mem::offset_of!(botlib_import_s, FS_Seek) - 128usize];
    ["Offset of field: botlib_import_s::DebugLineCreate"]
        [::std::mem::offset_of!(botlib_import_s, DebugLineCreate) - 136usize];
    ["Offset of field: botlib_import_s::DebugLineDelete"]
        [::std::mem::offset_of!(botlib_import_s, DebugLineDelete) - 144usize];
    ["Offset of field: botlib_import_s::DebugLineShow"]
        [::std::mem::offset_of!(botlib_import_s, DebugLineShow) - 152usize];
    ["Offset of field: botlib_import_s::DebugPolygonCreate"]
        [::std::mem::offset_of!(botlib_import_s, DebugPolygonCreate) - 160usize];
    ["Offset of field: botlib_import_s::DebugPolygonDelete"]
        [::std::mem::offset_of!(botlib_import_s, DebugPolygonDelete) - 168usize];
};
pub type botlib_import_t = botlib_import_s;
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct aas_export_s {
    pub AAS_EntityInfo: ::std::option::Option<
        unsafe extern "C" fn(entnum: ::std::ffi::c_int, info: *mut aas_entityinfo_s),
    >,
    pub AAS_Initialized: ::std::option::Option<unsafe extern "C" fn() -> ::std::ffi::c_int>,
    pub AAS_PresenceTypeBoundingBox: ::std::option::Option<
        unsafe extern "C" fn(presencetype: ::std::ffi::c_int, mins: *mut vec_t, maxs: *mut vec_t),
    >,
    pub AAS_Time: ::std::option::Option<unsafe extern "C" fn() -> f32>,
    pub AAS_PointAreaNum:
        ::std::option::Option<unsafe extern "C" fn(point: *mut vec_t) -> ::std::ffi::c_int>,
    pub AAS_PointReachabilityAreaIndex:
        ::std::option::Option<unsafe extern "C" fn(point: *mut vec_t) -> ::std::ffi::c_int>,
    pub AAS_TraceAreas: ::std::option::Option<
        unsafe extern "C" fn(
            start: *mut vec_t,
            end: *mut vec_t,
            areas: *mut ::std::ffi::c_int,
            points: *mut vec3_t,
            maxareas: ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
    pub AAS_BBoxAreas: ::std::option::Option<
        unsafe extern "C" fn(
            absmins: *mut vec_t,
            absmaxs: *mut vec_t,
            areas: *mut ::std::ffi::c_int,
            maxareas: ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
    pub AAS_AreaInfo: ::std::option::Option<
        unsafe extern "C" fn(
            areanum: ::std::ffi::c_int,
            info: *mut aas_areainfo_s,
        ) -> ::std::ffi::c_int,
    >,
    pub AAS_PointContents:
        ::std::option::Option<unsafe extern "C" fn(point: *mut vec_t) -> ::std::ffi::c_int>,
    pub AAS_NextBSPEntity:
        ::std::option::Option<unsafe extern "C" fn(ent: ::std::ffi::c_int) -> ::std::ffi::c_int>,
    pub AAS_ValueForBSPEpairKey: ::std::option::Option<
        unsafe extern "C" fn(
            ent: ::std::ffi::c_int,
            key: *mut ::std::ffi::c_char,
            value: *mut ::std::ffi::c_char,
            size: ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
    pub AAS_VectorForBSPEpairKey: ::std::option::Option<
        unsafe extern "C" fn(
            ent: ::std::ffi::c_int,
            key: *mut ::std::ffi::c_char,
            v: *mut vec_t,
        ) -> ::std::ffi::c_int,
    >,
    pub AAS_FloatForBSPEpairKey: ::std::option::Option<
        unsafe extern "C" fn(
            ent: ::std::ffi::c_int,
            key: *mut ::std::ffi::c_char,
            value: *mut f32,
        ) -> ::std::ffi::c_int,
    >,
    pub AAS_IntForBSPEpairKey: ::std::option::Option<
        unsafe extern "C" fn(
            ent: ::std::ffi::c_int,
            key: *mut ::std::ffi::c_char,
            value: *mut ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
    pub AAS_AreaReachability: ::std::option::Option<
        unsafe extern "C" fn(areanum: ::std::ffi::c_int) -> ::std::ffi::c_int,
    >,
    pub AAS_AreaTravelTimeToGoalArea: ::std::option::Option<
        unsafe extern "C" fn(
            areanum: ::std::ffi::c_int,
            origin: *mut vec_t,
            goalareanum: ::std::ffi::c_int,
            travelflags: ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
    pub AAS_EnableRoutingArea: ::std::option::Option<
        unsafe extern "C" fn(
            areanum: ::std::ffi::c_int,
            enable: ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
    pub AAS_PredictRoute: ::std::option::Option<
        unsafe extern "C" fn(
            route: *mut aas_predictroute_s,
            areanum: ::std::ffi::c_int,
            origin: *mut vec_t,
            goalareanum: ::std::ffi::c_int,
            travelflags: ::std::ffi::c_int,
            maxareas: ::std::ffi::c_int,
            maxtime: ::std::ffi::c_int,
            stopevent: ::std::ffi::c_int,
            stopcontents: ::std::ffi::c_int,
            stoptfl: ::std::ffi::c_int,
            stopareanum: ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
    pub AAS_AlternativeRouteGoals: ::std::option::Option<
        unsafe extern "C" fn(
            start: *mut vec_t,
            startareanum: ::std::ffi::c_int,
            goal: *mut vec_t,
            goalareanum: ::std::ffi::c_int,
            travelflags: ::std::ffi::c_int,
            altroutegoals: *mut aas_altroutegoal_s,
            maxaltroutegoals: ::std::ffi::c_int,
            type_: ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
    pub AAS_Swimming:
        ::std::option::Option<unsafe extern "C" fn(origin: *mut vec_t) -> ::std::ffi::c_int>,
    pub AAS_PredictClientMovement: ::std::option::Option<
        unsafe extern "C" fn(
            move_: *mut aas_clientmove_s,
            entnum: ::std::ffi::c_int,
            origin: *mut vec_t,
            presencetype: ::std::ffi::c_int,
            onground: ::std::ffi::c_int,
            velocity: *mut vec_t,
            cmdmove: *mut vec_t,
            cmdframes: ::std::ffi::c_int,
            maxframes: ::std::ffi::c_int,
            frametime: f32,
            stopevent: ::std::ffi::c_int,
            stopareanum: ::std::ffi::c_int,
            visualize: ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of aas_export_s"][::std::mem::size_of::<aas_export_s>() - 176usize];
    ["Alignment of aas_export_s"][::std::mem::align_of::<aas_export_s>() - 8usize];
    ["Offset of field: aas_export_s::AAS_EntityInfo"]
        [::std::mem::offset_of!(aas_export_s, AAS_EntityInfo) - 0usize];
    ["Offset of field: aas_export_s::AAS_Initialized"]
        [::std::mem::offset_of!(aas_export_s, AAS_Initialized) - 8usize];
    ["Offset of field: aas_export_s::AAS_PresenceTypeBoundingBox"]
        [::std::mem::offset_of!(aas_export_s, AAS_PresenceTypeBoundingBox) - 16usize];
    ["Offset of field: aas_export_s::AAS_Time"]
        [::std::mem::offset_of!(aas_export_s, AAS_Time) - 24usize];
    ["Offset of field: aas_export_s::AAS_PointAreaNum"]
        [::std::mem::offset_of!(aas_export_s, AAS_PointAreaNum) - 32usize];
    ["Offset of field: aas_export_s::AAS_PointReachabilityAreaIndex"]
        [::std::mem::offset_of!(aas_export_s, AAS_PointReachabilityAreaIndex) - 40usize];
    ["Offset of field: aas_export_s::AAS_TraceAreas"]
        [::std::mem::offset_of!(aas_export_s, AAS_TraceAreas) - 48usize];
    ["Offset of field: aas_export_s::AAS_BBoxAreas"]
        [::std::mem::offset_of!(aas_export_s, AAS_BBoxAreas) - 56usize];
    ["Offset of field: aas_export_s::AAS_AreaInfo"]
        [::std::mem::offset_of!(aas_export_s, AAS_AreaInfo) - 64usize];
    ["Offset of field: aas_export_s::AAS_PointContents"]
        [::std::mem::offset_of!(aas_export_s, AAS_PointContents) - 72usize];
    ["Offset of field: aas_export_s::AAS_NextBSPEntity"]
        [::std::mem::offset_of!(aas_export_s, AAS_NextBSPEntity) - 80usize];
    ["Offset of field: aas_export_s::AAS_ValueForBSPEpairKey"]
        [::std::mem::offset_of!(aas_export_s, AAS_ValueForBSPEpairKey) - 88usize];
    ["Offset of field: aas_export_s::AAS_VectorForBSPEpairKey"]
        [::std::mem::offset_of!(aas_export_s, AAS_VectorForBSPEpairKey) - 96usize];
    ["Offset of field: aas_export_s::AAS_FloatForBSPEpairKey"]
        [::std::mem::offset_of!(aas_export_s, AAS_FloatForBSPEpairKey) - 104usize];
    ["Offset of field: aas_export_s::AAS_IntForBSPEpairKey"]
        [::std::mem::offset_of!(aas_export_s, AAS_IntForBSPEpairKey) - 112usize];
    ["Offset of field: aas_export_s::AAS_AreaReachability"]
        [::std::mem::offset_of!(aas_export_s, AAS_AreaReachability) - 120usize];
    ["Offset of field: aas_export_s::AAS_AreaTravelTimeToGoalArea"]
        [::std::mem::offset_of!(aas_export_s, AAS_AreaTravelTimeToGoalArea) - 128usize];
    ["Offset of field: aas_export_s::AAS_EnableRoutingArea"]
        [::std::mem::offset_of!(aas_export_s, AAS_EnableRoutingArea) - 136usize];
    ["Offset of field: aas_export_s::AAS_PredictRoute"]
        [::std::mem::offset_of!(aas_export_s, AAS_PredictRoute) - 144usize];
    ["Offset of field: aas_export_s::AAS_AlternativeRouteGoals"]
        [::std::mem::offset_of!(aas_export_s, AAS_AlternativeRouteGoals) - 152usize];
    ["Offset of field: aas_export_s::AAS_Swimming"]
        [::std::mem::offset_of!(aas_export_s, AAS_Swimming) - 160usize];
    ["Offset of field: aas_export_s::AAS_PredictClientMovement"]
        [::std::mem::offset_of!(aas_export_s, AAS_PredictClientMovement) - 168usize];
};
pub type aas_export_t = aas_export_s;
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct ea_export_s {
    pub EA_Command: ::std::option::Option<
        unsafe extern "C" fn(client: ::std::ffi::c_int, command: *mut ::std::ffi::c_char),
    >,
    pub EA_Say: ::std::option::Option<
        unsafe extern "C" fn(client: ::std::ffi::c_int, str_: *mut ::std::ffi::c_char),
    >,
    pub EA_SayTeam: ::std::option::Option<
        unsafe extern "C" fn(client: ::std::ffi::c_int, str_: *mut ::std::ffi::c_char),
    >,
    pub EA_Action: ::std::option::Option<
        unsafe extern "C" fn(client: ::std::ffi::c_int, action: ::std::ffi::c_int),
    >,
    pub EA_Gesture: ::std::option::Option<unsafe extern "C" fn(client: ::std::ffi::c_int)>,
    pub EA_Talk: ::std::option::Option<unsafe extern "C" fn(client: ::std::ffi::c_int)>,
    pub EA_Attack: ::std::option::Option<unsafe extern "C" fn(client: ::std::ffi::c_int)>,
    pub EA_Use: ::std::option::Option<unsafe extern "C" fn(client: ::std::ffi::c_int)>,
    pub EA_Respawn: ::std::option::Option<unsafe extern "C" fn(client: ::std::ffi::c_int)>,
    pub EA_MoveUp: ::std::option::Option<unsafe extern "C" fn(client: ::std::ffi::c_int)>,
    pub EA_MoveDown: ::std::option::Option<unsafe extern "C" fn(client: ::std::ffi::c_int)>,
    pub EA_MoveForward: ::std::option::Option<unsafe extern "C" fn(client: ::std::ffi::c_int)>,
    pub EA_MoveBack: ::std::option::Option<unsafe extern "C" fn(client: ::std::ffi::c_int)>,
    pub EA_MoveLeft: ::std::option::Option<unsafe extern "C" fn(client: ::std::ffi::c_int)>,
    pub EA_MoveRight: ::std::option::Option<unsafe extern "C" fn(client: ::std::ffi::c_int)>,
    pub EA_Crouch: ::std::option::Option<unsafe extern "C" fn(client: ::std::ffi::c_int)>,
    pub EA_SelectWeapon: ::std::option::Option<
        unsafe extern "C" fn(client: ::std::ffi::c_int, weapon: ::std::ffi::c_int),
    >,
    pub EA_Jump: ::std::option::Option<unsafe extern "C" fn(client: ::std::ffi::c_int)>,
    pub EA_DelayedJump: ::std::option::Option<unsafe extern "C" fn(client: ::std::ffi::c_int)>,
    pub EA_Move: ::std::option::Option<
        unsafe extern "C" fn(client: ::std::ffi::c_int, dir: *mut vec_t, speed: f32),
    >,
    pub EA_View: ::std::option::Option<
        unsafe extern "C" fn(client: ::std::ffi::c_int, viewangles: *mut vec_t),
    >,
    pub EA_EndRegular:
        ::std::option::Option<unsafe extern "C" fn(client: ::std::ffi::c_int, thinktime: f32)>,
    pub EA_GetInput: ::std::option::Option<
        unsafe extern "C" fn(client: ::std::ffi::c_int, thinktime: f32, input: *mut bot_input_t),
    >,
    pub EA_ResetInput: ::std::option::Option<unsafe extern "C" fn(client: ::std::ffi::c_int)>,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of ea_export_s"][::std::mem::size_of::<ea_export_s>() - 192usize];
    ["Alignment of ea_export_s"][::std::mem::align_of::<ea_export_s>() - 8usize];
    ["Offset of field: ea_export_s::EA_Command"]
        [::std::mem::offset_of!(ea_export_s, EA_Command) - 0usize];
    ["Offset of field: ea_export_s::EA_Say"][::std::mem::offset_of!(ea_export_s, EA_Say) - 8usize];
    ["Offset of field: ea_export_s::EA_SayTeam"]
        [::std::mem::offset_of!(ea_export_s, EA_SayTeam) - 16usize];
    ["Offset of field: ea_export_s::EA_Action"]
        [::std::mem::offset_of!(ea_export_s, EA_Action) - 24usize];
    ["Offset of field: ea_export_s::EA_Gesture"]
        [::std::mem::offset_of!(ea_export_s, EA_Gesture) - 32usize];
    ["Offset of field: ea_export_s::EA_Talk"]
        [::std::mem::offset_of!(ea_export_s, EA_Talk) - 40usize];
    ["Offset of field: ea_export_s::EA_Attack"]
        [::std::mem::offset_of!(ea_export_s, EA_Attack) - 48usize];
    ["Offset of field: ea_export_s::EA_Use"][::std::mem::offset_of!(ea_export_s, EA_Use) - 56usize];
    ["Offset of field: ea_export_s::EA_Respawn"]
        [::std::mem::offset_of!(ea_export_s, EA_Respawn) - 64usize];
    ["Offset of field: ea_export_s::EA_MoveUp"]
        [::std::mem::offset_of!(ea_export_s, EA_MoveUp) - 72usize];
    ["Offset of field: ea_export_s::EA_MoveDown"]
        [::std::mem::offset_of!(ea_export_s, EA_MoveDown) - 80usize];
    ["Offset of field: ea_export_s::EA_MoveForward"]
        [::std::mem::offset_of!(ea_export_s, EA_MoveForward) - 88usize];
    ["Offset of field: ea_export_s::EA_MoveBack"]
        [::std::mem::offset_of!(ea_export_s, EA_MoveBack) - 96usize];
    ["Offset of field: ea_export_s::EA_MoveLeft"]
        [::std::mem::offset_of!(ea_export_s, EA_MoveLeft) - 104usize];
    ["Offset of field: ea_export_s::EA_MoveRight"]
        [::std::mem::offset_of!(ea_export_s, EA_MoveRight) - 112usize];
    ["Offset of field: ea_export_s::EA_Crouch"]
        [::std::mem::offset_of!(ea_export_s, EA_Crouch) - 120usize];
    ["Offset of field: ea_export_s::EA_SelectWeapon"]
        [::std::mem::offset_of!(ea_export_s, EA_SelectWeapon) - 128usize];
    ["Offset of field: ea_export_s::EA_Jump"]
        [::std::mem::offset_of!(ea_export_s, EA_Jump) - 136usize];
    ["Offset of field: ea_export_s::EA_DelayedJump"]
        [::std::mem::offset_of!(ea_export_s, EA_DelayedJump) - 144usize];
    ["Offset of field: ea_export_s::EA_Move"]
        [::std::mem::offset_of!(ea_export_s, EA_Move) - 152usize];
    ["Offset of field: ea_export_s::EA_View"]
        [::std::mem::offset_of!(ea_export_s, EA_View) - 160usize];
    ["Offset of field: ea_export_s::EA_EndRegular"]
        [::std::mem::offset_of!(ea_export_s, EA_EndRegular) - 168usize];
    ["Offset of field: ea_export_s::EA_GetInput"]
        [::std::mem::offset_of!(ea_export_s, EA_GetInput) - 176usize];
    ["Offset of field: ea_export_s::EA_ResetInput"]
        [::std::mem::offset_of!(ea_export_s, EA_ResetInput) - 184usize];
};
pub type ea_export_t = ea_export_s;
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct ai_export_s {
    pub BotLoadCharacter: ::std::option::Option<
        unsafe extern "C" fn(charfile: *mut ::std::ffi::c_char, skill: f32) -> ::std::ffi::c_int,
    >,
    pub BotFreeCharacter: ::std::option::Option<unsafe extern "C" fn(character: ::std::ffi::c_int)>,
    pub Characteristic_Float: ::std::option::Option<
        unsafe extern "C" fn(character: ::std::ffi::c_int, index: ::std::ffi::c_int) -> f32,
    >,
    pub Characteristic_BFloat: ::std::option::Option<
        unsafe extern "C" fn(
            character: ::std::ffi::c_int,
            index: ::std::ffi::c_int,
            min: f32,
            max: f32,
        ) -> f32,
    >,
    pub Characteristic_Integer: ::std::option::Option<
        unsafe extern "C" fn(
            character: ::std::ffi::c_int,
            index: ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
    pub Characteristic_BInteger: ::std::option::Option<
        unsafe extern "C" fn(
            character: ::std::ffi::c_int,
            index: ::std::ffi::c_int,
            min: ::std::ffi::c_int,
            max: ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
    pub Characteristic_String: ::std::option::Option<
        unsafe extern "C" fn(
            character: ::std::ffi::c_int,
            index: ::std::ffi::c_int,
            buf: *mut ::std::ffi::c_char,
            size: ::std::ffi::c_int,
        ),
    >,
    pub BotAllocChatState: ::std::option::Option<unsafe extern "C" fn() -> ::std::ffi::c_int>,
    pub BotFreeChatState: ::std::option::Option<unsafe extern "C" fn(handle: ::std::ffi::c_int)>,
    pub BotQueueConsoleMessage: ::std::option::Option<
        unsafe extern "C" fn(
            chatstate: ::std::ffi::c_int,
            type_: ::std::ffi::c_int,
            message: *mut ::std::ffi::c_char,
        ),
    >,
    pub BotRemoveConsoleMessage: ::std::option::Option<
        unsafe extern "C" fn(chatstate: ::std::ffi::c_int, handle: ::std::ffi::c_int),
    >,
    pub BotNextConsoleMessage: ::std::option::Option<
        unsafe extern "C" fn(
            chatstate: ::std::ffi::c_int,
            cm: *mut bot_consolemessage_s,
        ) -> ::std::ffi::c_int,
    >,
    pub BotNumConsoleMessages: ::std::option::Option<
        unsafe extern "C" fn(chatstate: ::std::ffi::c_int) -> ::std::ffi::c_int,
    >,
    pub BotInitialChat: ::std::option::Option<
        unsafe extern "C" fn(
            chatstate: ::std::ffi::c_int,
            type_: *mut ::std::ffi::c_char,
            mcontext: ::std::ffi::c_int,
            var0: *mut ::std::ffi::c_char,
            var1: *mut ::std::ffi::c_char,
            var2: *mut ::std::ffi::c_char,
            var3: *mut ::std::ffi::c_char,
            var4: *mut ::std::ffi::c_char,
            var5: *mut ::std::ffi::c_char,
            var6: *mut ::std::ffi::c_char,
            var7: *mut ::std::ffi::c_char,
        ),
    >,
    pub BotNumInitialChats: ::std::option::Option<
        unsafe extern "C" fn(
            chatstate: ::std::ffi::c_int,
            type_: *mut ::std::ffi::c_char,
        ) -> ::std::ffi::c_int,
    >,
    pub BotReplyChat: ::std::option::Option<
        unsafe extern "C" fn(
            chatstate: ::std::ffi::c_int,
            message: *mut ::std::ffi::c_char,
            mcontext: ::std::ffi::c_int,
            vcontext: ::std::ffi::c_int,
            var0: *mut ::std::ffi::c_char,
            var1: *mut ::std::ffi::c_char,
            var2: *mut ::std::ffi::c_char,
            var3: *mut ::std::ffi::c_char,
            var4: *mut ::std::ffi::c_char,
            var5: *mut ::std::ffi::c_char,
            var6: *mut ::std::ffi::c_char,
            var7: *mut ::std::ffi::c_char,
        ) -> ::std::ffi::c_int,
    >,
    pub BotChatLength: ::std::option::Option<
        unsafe extern "C" fn(chatstate: ::std::ffi::c_int) -> ::std::ffi::c_int,
    >,
    pub BotEnterChat: ::std::option::Option<
        unsafe extern "C" fn(
            chatstate: ::std::ffi::c_int,
            client: ::std::ffi::c_int,
            sendto: ::std::ffi::c_int,
        ),
    >,
    pub BotGetChatMessage: ::std::option::Option<
        unsafe extern "C" fn(
            chatstate: ::std::ffi::c_int,
            buf: *mut ::std::ffi::c_char,
            size: ::std::ffi::c_int,
        ),
    >,
    pub StringContains: ::std::option::Option<
        unsafe extern "C" fn(
            str1: *mut ::std::ffi::c_char,
            str2: *mut ::std::ffi::c_char,
            casesensitive: ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
    pub BotFindMatch: ::std::option::Option<
        unsafe extern "C" fn(
            str_: *mut ::std::ffi::c_char,
            match_: *mut bot_match_s,
            context: ::std::ffi::c_ulong,
        ) -> ::std::ffi::c_int,
    >,
    pub BotMatchVariable: ::std::option::Option<
        unsafe extern "C" fn(
            match_: *mut bot_match_s,
            variable: ::std::ffi::c_int,
            buf: *mut ::std::ffi::c_char,
            size: ::std::ffi::c_int,
        ),
    >,
    pub UnifyWhiteSpaces:
        ::std::option::Option<unsafe extern "C" fn(string: *mut ::std::ffi::c_char)>,
    pub BotReplaceSynonyms: ::std::option::Option<
        unsafe extern "C" fn(string: *mut ::std::ffi::c_char, context: ::std::ffi::c_ulong),
    >,
    pub BotLoadChatFile: ::std::option::Option<
        unsafe extern "C" fn(
            chatstate: ::std::ffi::c_int,
            chatfile: *mut ::std::ffi::c_char,
            chatname: *mut ::std::ffi::c_char,
        ) -> ::std::ffi::c_int,
    >,
    pub BotSetChatGender: ::std::option::Option<
        unsafe extern "C" fn(chatstate: ::std::ffi::c_int, gender: ::std::ffi::c_int),
    >,
    pub BotSetChatName: ::std::option::Option<
        unsafe extern "C" fn(
            chatstate: ::std::ffi::c_int,
            name: *mut ::std::ffi::c_char,
            client: ::std::ffi::c_int,
        ),
    >,
    pub BotResetGoalState:
        ::std::option::Option<unsafe extern "C" fn(goalstate: ::std::ffi::c_int)>,
    pub BotResetAvoidGoals:
        ::std::option::Option<unsafe extern "C" fn(goalstate: ::std::ffi::c_int)>,
    pub BotRemoveFromAvoidGoals: ::std::option::Option<
        unsafe extern "C" fn(goalstate: ::std::ffi::c_int, number: ::std::ffi::c_int),
    >,
    pub BotPushGoal: ::std::option::Option<
        unsafe extern "C" fn(goalstate: ::std::ffi::c_int, goal: *mut bot_goal_s),
    >,
    pub BotPopGoal: ::std::option::Option<unsafe extern "C" fn(goalstate: ::std::ffi::c_int)>,
    pub BotEmptyGoalStack:
        ::std::option::Option<unsafe extern "C" fn(goalstate: ::std::ffi::c_int)>,
    pub BotDumpAvoidGoals:
        ::std::option::Option<unsafe extern "C" fn(goalstate: ::std::ffi::c_int)>,
    pub BotDumpGoalStack: ::std::option::Option<unsafe extern "C" fn(goalstate: ::std::ffi::c_int)>,
    pub BotGoalName: ::std::option::Option<
        unsafe extern "C" fn(
            number: ::std::ffi::c_int,
            name: *mut ::std::ffi::c_char,
            size: ::std::ffi::c_int,
        ),
    >,
    pub BotGetTopGoal: ::std::option::Option<
        unsafe extern "C" fn(
            goalstate: ::std::ffi::c_int,
            goal: *mut bot_goal_s,
        ) -> ::std::ffi::c_int,
    >,
    pub BotGetSecondGoal: ::std::option::Option<
        unsafe extern "C" fn(
            goalstate: ::std::ffi::c_int,
            goal: *mut bot_goal_s,
        ) -> ::std::ffi::c_int,
    >,
    pub BotChooseLTGItem: ::std::option::Option<
        unsafe extern "C" fn(
            goalstate: ::std::ffi::c_int,
            origin: *mut vec_t,
            inventory: *mut ::std::ffi::c_int,
            travelflags: ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
    pub BotChooseNBGItem: ::std::option::Option<
        unsafe extern "C" fn(
            goalstate: ::std::ffi::c_int,
            origin: *mut vec_t,
            inventory: *mut ::std::ffi::c_int,
            travelflags: ::std::ffi::c_int,
            ltg: *mut bot_goal_s,
            maxtime: f32,
        ) -> ::std::ffi::c_int,
    >,
    pub BotTouchingGoal: ::std::option::Option<
        unsafe extern "C" fn(origin: *mut vec_t, goal: *mut bot_goal_s) -> ::std::ffi::c_int,
    >,
    pub BotItemGoalInVisButNotVisible: ::std::option::Option<
        unsafe extern "C" fn(
            viewer: ::std::ffi::c_int,
            eye: *mut vec_t,
            viewangles: *mut vec_t,
            goal: *mut bot_goal_s,
        ) -> ::std::ffi::c_int,
    >,
    pub BotGetLevelItemGoal: ::std::option::Option<
        unsafe extern "C" fn(
            index: ::std::ffi::c_int,
            classname: *mut ::std::ffi::c_char,
            goal: *mut bot_goal_s,
        ) -> ::std::ffi::c_int,
    >,
    pub BotGetNextCampSpotGoal: ::std::option::Option<
        unsafe extern "C" fn(num: ::std::ffi::c_int, goal: *mut bot_goal_s) -> ::std::ffi::c_int,
    >,
    pub BotGetMapLocationGoal: ::std::option::Option<
        unsafe extern "C" fn(
            name: *mut ::std::ffi::c_char,
            goal: *mut bot_goal_s,
        ) -> ::std::ffi::c_int,
    >,
    pub BotAvoidGoalTime: ::std::option::Option<
        unsafe extern "C" fn(goalstate: ::std::ffi::c_int, number: ::std::ffi::c_int) -> f32,
    >,
    pub BotSetAvoidGoalTime: ::std::option::Option<
        unsafe extern "C" fn(
            goalstate: ::std::ffi::c_int,
            number: ::std::ffi::c_int,
            avoidtime: f32,
        ),
    >,
    pub BotInitLevelItems: ::std::option::Option<unsafe extern "C" fn()>,
    pub BotUpdateEntityItems: ::std::option::Option<unsafe extern "C" fn()>,
    pub BotLoadItemWeights: ::std::option::Option<
        unsafe extern "C" fn(
            goalstate: ::std::ffi::c_int,
            filename: *mut ::std::ffi::c_char,
        ) -> ::std::ffi::c_int,
    >,
    pub BotFreeItemWeights:
        ::std::option::Option<unsafe extern "C" fn(goalstate: ::std::ffi::c_int)>,
    pub BotInterbreedGoalFuzzyLogic: ::std::option::Option<
        unsafe extern "C" fn(
            parent1: ::std::ffi::c_int,
            parent2: ::std::ffi::c_int,
            child: ::std::ffi::c_int,
        ),
    >,
    pub BotSaveGoalFuzzyLogic: ::std::option::Option<
        unsafe extern "C" fn(goalstate: ::std::ffi::c_int, filename: *mut ::std::ffi::c_char),
    >,
    pub BotMutateGoalFuzzyLogic:
        ::std::option::Option<unsafe extern "C" fn(goalstate: ::std::ffi::c_int, range: f32)>,
    pub BotAllocGoalState:
        ::std::option::Option<unsafe extern "C" fn(client: ::std::ffi::c_int) -> ::std::ffi::c_int>,
    pub BotFreeGoalState: ::std::option::Option<unsafe extern "C" fn(handle: ::std::ffi::c_int)>,
    pub BotResetMoveState:
        ::std::option::Option<unsafe extern "C" fn(movestate: ::std::ffi::c_int)>,
    pub BotMoveToGoal: ::std::option::Option<
        unsafe extern "C" fn(
            result: *mut bot_moveresult_s,
            movestate: ::std::ffi::c_int,
            goal: *mut bot_goal_s,
            travelflags: ::std::ffi::c_int,
        ),
    >,
    pub BotMoveInDirection: ::std::option::Option<
        unsafe extern "C" fn(
            movestate: ::std::ffi::c_int,
            dir: *mut vec_t,
            speed: f32,
            type_: ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
    pub BotResetAvoidReach:
        ::std::option::Option<unsafe extern "C" fn(movestate: ::std::ffi::c_int)>,
    pub BotResetLastAvoidReach:
        ::std::option::Option<unsafe extern "C" fn(movestate: ::std::ffi::c_int)>,
    pub BotReachabilityArea: ::std::option::Option<
        unsafe extern "C" fn(
            origin: *mut vec_t,
            testground: ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
    pub BotMovementViewTarget: ::std::option::Option<
        unsafe extern "C" fn(
            movestate: ::std::ffi::c_int,
            goal: *mut bot_goal_s,
            travelflags: ::std::ffi::c_int,
            lookahead: f32,
            target: *mut vec_t,
        ) -> ::std::ffi::c_int,
    >,
    pub BotPredictVisiblePosition: ::std::option::Option<
        unsafe extern "C" fn(
            origin: *mut vec_t,
            areanum: ::std::ffi::c_int,
            goal: *mut bot_goal_s,
            travelflags: ::std::ffi::c_int,
            target: *mut vec_t,
        ) -> ::std::ffi::c_int,
    >,
    pub BotAllocMoveState: ::std::option::Option<unsafe extern "C" fn() -> ::std::ffi::c_int>,
    pub BotFreeMoveState: ::std::option::Option<unsafe extern "C" fn(handle: ::std::ffi::c_int)>,
    pub BotInitMoveState: ::std::option::Option<
        unsafe extern "C" fn(handle: ::std::ffi::c_int, initmove: *mut bot_initmove_s),
    >,
    pub BotAddAvoidSpot: ::std::option::Option<
        unsafe extern "C" fn(
            movestate: ::std::ffi::c_int,
            origin: *mut vec_t,
            radius: f32,
            type_: ::std::ffi::c_int,
        ),
    >,
    pub BotChooseBestFightWeapon: ::std::option::Option<
        unsafe extern "C" fn(
            weaponstate: ::std::ffi::c_int,
            inventory: *mut ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
    pub BotGetWeaponInfo: ::std::option::Option<
        unsafe extern "C" fn(
            weaponstate: ::std::ffi::c_int,
            weapon: ::std::ffi::c_int,
            weaponinfo: *mut weaponinfo_s,
        ),
    >,
    pub BotLoadWeaponWeights: ::std::option::Option<
        unsafe extern "C" fn(
            weaponstate: ::std::ffi::c_int,
            filename: *mut ::std::ffi::c_char,
        ) -> ::std::ffi::c_int,
    >,
    pub BotAllocWeaponState: ::std::option::Option<unsafe extern "C" fn() -> ::std::ffi::c_int>,
    pub BotFreeWeaponState:
        ::std::option::Option<unsafe extern "C" fn(weaponstate: ::std::ffi::c_int)>,
    pub BotResetWeaponState:
        ::std::option::Option<unsafe extern "C" fn(weaponstate: ::std::ffi::c_int)>,
    pub GeneticParentsAndChildSelection: ::std::option::Option<
        unsafe extern "C" fn(
            numranks: ::std::ffi::c_int,
            ranks: *mut f32,
            parent1: *mut ::std::ffi::c_int,
            parent2: *mut ::std::ffi::c_int,
            child: *mut ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of ai_export_s"][::std::mem::size_of::<ai_export_s>() - 600usize];
    ["Alignment of ai_export_s"][::std::mem::align_of::<ai_export_s>() - 8usize];
    ["Offset of field: ai_export_s::BotLoadCharacter"]
        [::std::mem::offset_of!(ai_export_s, BotLoadCharacter) - 0usize];
    ["Offset of field: ai_export_s::BotFreeCharacter"]
        [::std::mem::offset_of!(ai_export_s, BotFreeCharacter) - 8usize];
    ["Offset of field: ai_export_s::Characteristic_Float"]
        [::std::mem::offset_of!(ai_export_s, Characteristic_Float) - 16usize];
    ["Offset of field: ai_export_s::Characteristic_BFloat"]
        [::std::mem::offset_of!(ai_export_s, Characteristic_BFloat) - 24usize];
    ["Offset of field: ai_export_s::Characteristic_Integer"]
        [::std::mem::offset_of!(ai_export_s, Characteristic_Integer) - 32usize];
    ["Offset of field: ai_export_s::Characteristic_BInteger"]
        [::std::mem::offset_of!(ai_export_s, Characteristic_BInteger) - 40usize];
    ["Offset of field: ai_export_s::Characteristic_String"]
        [::std::mem::offset_of!(ai_export_s, Characteristic_String) - 48usize];
    ["Offset of field: ai_export_s::BotAllocChatState"]
        [::std::mem::offset_of!(ai_export_s, BotAllocChatState) - 56usize];
    ["Offset of field: ai_export_s::BotFreeChatState"]
        [::std::mem::offset_of!(ai_export_s, BotFreeChatState) - 64usize];
    ["Offset of field: ai_export_s::BotQueueConsoleMessage"]
        [::std::mem::offset_of!(ai_export_s, BotQueueConsoleMessage) - 72usize];
    ["Offset of field: ai_export_s::BotRemoveConsoleMessage"]
        [::std::mem::offset_of!(ai_export_s, BotRemoveConsoleMessage) - 80usize];
    ["Offset of field: ai_export_s::BotNextConsoleMessage"]
        [::std::mem::offset_of!(ai_export_s, BotNextConsoleMessage) - 88usize];
    ["Offset of field: ai_export_s::BotNumConsoleMessages"]
        [::std::mem::offset_of!(ai_export_s, BotNumConsoleMessages) - 96usize];
    ["Offset of field: ai_export_s::BotInitialChat"]
        [::std::mem::offset_of!(ai_export_s, BotInitialChat) - 104usize];
    ["Offset of field: ai_export_s::BotNumInitialChats"]
        [::std::mem::offset_of!(ai_export_s, BotNumInitialChats) - 112usize];
    ["Offset of field: ai_export_s::BotReplyChat"]
        [::std::mem::offset_of!(ai_export_s, BotReplyChat) - 120usize];
    ["Offset of field: ai_export_s::BotChatLength"]
        [::std::mem::offset_of!(ai_export_s, BotChatLength) - 128usize];
    ["Offset of field: ai_export_s::BotEnterChat"]
        [::std::mem::offset_of!(ai_export_s, BotEnterChat) - 136usize];
    ["Offset of field: ai_export_s::BotGetChatMessage"]
        [::std::mem::offset_of!(ai_export_s, BotGetChatMessage) - 144usize];
    ["Offset of field: ai_export_s::StringContains"]
        [::std::mem::offset_of!(ai_export_s, StringContains) - 152usize];
    ["Offset of field: ai_export_s::BotFindMatch"]
        [::std::mem::offset_of!(ai_export_s, BotFindMatch) - 160usize];
    ["Offset of field: ai_export_s::BotMatchVariable"]
        [::std::mem::offset_of!(ai_export_s, BotMatchVariable) - 168usize];
    ["Offset of field: ai_export_s::UnifyWhiteSpaces"]
        [::std::mem::offset_of!(ai_export_s, UnifyWhiteSpaces) - 176usize];
    ["Offset of field: ai_export_s::BotReplaceSynonyms"]
        [::std::mem::offset_of!(ai_export_s, BotReplaceSynonyms) - 184usize];
    ["Offset of field: ai_export_s::BotLoadChatFile"]
        [::std::mem::offset_of!(ai_export_s, BotLoadChatFile) - 192usize];
    ["Offset of field: ai_export_s::BotSetChatGender"]
        [::std::mem::offset_of!(ai_export_s, BotSetChatGender) - 200usize];
    ["Offset of field: ai_export_s::BotSetChatName"]
        [::std::mem::offset_of!(ai_export_s, BotSetChatName) - 208usize];
    ["Offset of field: ai_export_s::BotResetGoalState"]
        [::std::mem::offset_of!(ai_export_s, BotResetGoalState) - 216usize];
    ["Offset of field: ai_export_s::BotResetAvoidGoals"]
        [::std::mem::offset_of!(ai_export_s, BotResetAvoidGoals) - 224usize];
    ["Offset of field: ai_export_s::BotRemoveFromAvoidGoals"]
        [::std::mem::offset_of!(ai_export_s, BotRemoveFromAvoidGoals) - 232usize];
    ["Offset of field: ai_export_s::BotPushGoal"]
        [::std::mem::offset_of!(ai_export_s, BotPushGoal) - 240usize];
    ["Offset of field: ai_export_s::BotPopGoal"]
        [::std::mem::offset_of!(ai_export_s, BotPopGoal) - 248usize];
    ["Offset of field: ai_export_s::BotEmptyGoalStack"]
        [::std::mem::offset_of!(ai_export_s, BotEmptyGoalStack) - 256usize];
    ["Offset of field: ai_export_s::BotDumpAvoidGoals"]
        [::std::mem::offset_of!(ai_export_s, BotDumpAvoidGoals) - 264usize];
    ["Offset of field: ai_export_s::BotDumpGoalStack"]
        [::std::mem::offset_of!(ai_export_s, BotDumpGoalStack) - 272usize];
    ["Offset of field: ai_export_s::BotGoalName"]
        [::std::mem::offset_of!(ai_export_s, BotGoalName) - 280usize];
    ["Offset of field: ai_export_s::BotGetTopGoal"]
        [::std::mem::offset_of!(ai_export_s, BotGetTopGoal) - 288usize];
    ["Offset of field: ai_export_s::BotGetSecondGoal"]
        [::std::mem::offset_of!(ai_export_s, BotGetSecondGoal) - 296usize];
    ["Offset of field: ai_export_s::BotChooseLTGItem"]
        [::std::mem::offset_of!(ai_export_s, BotChooseLTGItem) - 304usize];
    ["Offset of field: ai_export_s::BotChooseNBGItem"]
        [::std::mem::offset_of!(ai_export_s, BotChooseNBGItem) - 312usize];
    ["Offset of field: ai_export_s::BotTouchingGoal"]
        [::std::mem::offset_of!(ai_export_s, BotTouchingGoal) - 320usize];
    ["Offset of field: ai_export_s::BotItemGoalInVisButNotVisible"]
        [::std::mem::offset_of!(ai_export_s, BotItemGoalInVisButNotVisible) - 328usize];
    ["Offset of field: ai_export_s::BotGetLevelItemGoal"]
        [::std::mem::offset_of!(ai_export_s, BotGetLevelItemGoal) - 336usize];
    ["Offset of field: ai_export_s::BotGetNextCampSpotGoal"]
        [::std::mem::offset_of!(ai_export_s, BotGetNextCampSpotGoal) - 344usize];
    ["Offset of field: ai_export_s::BotGetMapLocationGoal"]
        [::std::mem::offset_of!(ai_export_s, BotGetMapLocationGoal) - 352usize];
    ["Offset of field: ai_export_s::BotAvoidGoalTime"]
        [::std::mem::offset_of!(ai_export_s, BotAvoidGoalTime) - 360usize];
    ["Offset of field: ai_export_s::BotSetAvoidGoalTime"]
        [::std::mem::offset_of!(ai_export_s, BotSetAvoidGoalTime) - 368usize];
    ["Offset of field: ai_export_s::BotInitLevelItems"]
        [::std::mem::offset_of!(ai_export_s, BotInitLevelItems) - 376usize];
    ["Offset of field: ai_export_s::BotUpdateEntityItems"]
        [::std::mem::offset_of!(ai_export_s, BotUpdateEntityItems) - 384usize];
    ["Offset of field: ai_export_s::BotLoadItemWeights"]
        [::std::mem::offset_of!(ai_export_s, BotLoadItemWeights) - 392usize];
    ["Offset of field: ai_export_s::BotFreeItemWeights"]
        [::std::mem::offset_of!(ai_export_s, BotFreeItemWeights) - 400usize];
    ["Offset of field: ai_export_s::BotInterbreedGoalFuzzyLogic"]
        [::std::mem::offset_of!(ai_export_s, BotInterbreedGoalFuzzyLogic) - 408usize];
    ["Offset of field: ai_export_s::BotSaveGoalFuzzyLogic"]
        [::std::mem::offset_of!(ai_export_s, BotSaveGoalFuzzyLogic) - 416usize];
    ["Offset of field: ai_export_s::BotMutateGoalFuzzyLogic"]
        [::std::mem::offset_of!(ai_export_s, BotMutateGoalFuzzyLogic) - 424usize];
    ["Offset of field: ai_export_s::BotAllocGoalState"]
        [::std::mem::offset_of!(ai_export_s, BotAllocGoalState) - 432usize];
    ["Offset of field: ai_export_s::BotFreeGoalState"]
        [::std::mem::offset_of!(ai_export_s, BotFreeGoalState) - 440usize];
    ["Offset of field: ai_export_s::BotResetMoveState"]
        [::std::mem::offset_of!(ai_export_s, BotResetMoveState) - 448usize];
    ["Offset of field: ai_export_s::BotMoveToGoal"]
        [::std::mem::offset_of!(ai_export_s, BotMoveToGoal) - 456usize];
    ["Offset of field: ai_export_s::BotMoveInDirection"]
        [::std::mem::offset_of!(ai_export_s, BotMoveInDirection) - 464usize];
    ["Offset of field: ai_export_s::BotResetAvoidReach"]
        [::std::mem::offset_of!(ai_export_s, BotResetAvoidReach) - 472usize];
    ["Offset of field: ai_export_s::BotResetLastAvoidReach"]
        [::std::mem::offset_of!(ai_export_s, BotResetLastAvoidReach) - 480usize];
    ["Offset of field: ai_export_s::BotReachabilityArea"]
        [::std::mem::offset_of!(ai_export_s, BotReachabilityArea) - 488usize];
    ["Offset of field: ai_export_s::BotMovementViewTarget"]
        [::std::mem::offset_of!(ai_export_s, BotMovementViewTarget) - 496usize];
    ["Offset of field: ai_export_s::BotPredictVisiblePosition"]
        [::std::mem::offset_of!(ai_export_s, BotPredictVisiblePosition) - 504usize];
    ["Offset of field: ai_export_s::BotAllocMoveState"]
        [::std::mem::offset_of!(ai_export_s, BotAllocMoveState) - 512usize];
    ["Offset of field: ai_export_s::BotFreeMoveState"]
        [::std::mem::offset_of!(ai_export_s, BotFreeMoveState) - 520usize];
    ["Offset of field: ai_export_s::BotInitMoveState"]
        [::std::mem::offset_of!(ai_export_s, BotInitMoveState) - 528usize];
    ["Offset of field: ai_export_s::BotAddAvoidSpot"]
        [::std::mem::offset_of!(ai_export_s, BotAddAvoidSpot) - 536usize];
    ["Offset of field: ai_export_s::BotChooseBestFightWeapon"]
        [::std::mem::offset_of!(ai_export_s, BotChooseBestFightWeapon) - 544usize];
    ["Offset of field: ai_export_s::BotGetWeaponInfo"]
        [::std::mem::offset_of!(ai_export_s, BotGetWeaponInfo) - 552usize];
    ["Offset of field: ai_export_s::BotLoadWeaponWeights"]
        [::std::mem::offset_of!(ai_export_s, BotLoadWeaponWeights) - 560usize];
    ["Offset of field: ai_export_s::BotAllocWeaponState"]
        [::std::mem::offset_of!(ai_export_s, BotAllocWeaponState) - 568usize];
    ["Offset of field: ai_export_s::BotFreeWeaponState"]
        [::std::mem::offset_of!(ai_export_s, BotFreeWeaponState) - 576usize];
    ["Offset of field: ai_export_s::BotResetWeaponState"]
        [::std::mem::offset_of!(ai_export_s, BotResetWeaponState) - 584usize];
    ["Offset of field: ai_export_s::GeneticParentsAndChildSelection"]
        [::std::mem::offset_of!(ai_export_s, GeneticParentsAndChildSelection) - 592usize];
};
pub type ai_export_t = ai_export_s;
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct botlib_export_s {
    pub aas: aas_export_t,
    pub ea: ea_export_t,
    pub ai: ai_export_t,
    pub BotLibSetup: ::std::option::Option<unsafe extern "C" fn() -> ::std::ffi::c_int>,
    pub BotLibShutdown: ::std::option::Option<unsafe extern "C" fn() -> ::std::ffi::c_int>,
    pub BotLibVarSet: ::std::option::Option<
        unsafe extern "C" fn(
            var_name: *mut ::std::ffi::c_char,
            value: *mut ::std::ffi::c_char,
        ) -> ::std::ffi::c_int,
    >,
    pub BotLibVarGet: ::std::option::Option<
        unsafe extern "C" fn(
            var_name: *mut ::std::ffi::c_char,
            value: *mut ::std::ffi::c_char,
            size: ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
    pub PC_AddGlobalDefine: ::std::option::Option<
        unsafe extern "C" fn(string: *mut ::std::ffi::c_char) -> ::std::ffi::c_int,
    >,
    pub PC_LoadSourceHandle: ::std::option::Option<
        unsafe extern "C" fn(filename: *const ::std::ffi::c_char) -> ::std::ffi::c_int,
    >,
    pub PC_FreeSourceHandle:
        ::std::option::Option<unsafe extern "C" fn(handle: ::std::ffi::c_int) -> ::std::ffi::c_int>,
    pub PC_ReadTokenHandle: ::std::option::Option<
        unsafe extern "C" fn(
            handle: ::std::ffi::c_int,
            pc_token: *mut pc_token_t,
        ) -> ::std::ffi::c_int,
    >,
    pub PC_SourceFileAndLine: ::std::option::Option<
        unsafe extern "C" fn(
            handle: ::std::ffi::c_int,
            filename: *mut ::std::ffi::c_char,
            line: *mut ::std::ffi::c_int,
        ) -> ::std::ffi::c_int,
    >,
    pub BotLibStartFrame:
        ::std::option::Option<unsafe extern "C" fn(time: f32) -> ::std::ffi::c_int>,
    pub BotLibLoadMap: ::std::option::Option<
        unsafe extern "C" fn(mapname: *const ::std::ffi::c_char) -> ::std::ffi::c_int,
    >,
    pub BotLibUpdateEntity: ::std::option::Option<
        unsafe extern "C" fn(
            ent: ::std::ffi::c_int,
            state: *mut bot_entitystate_t,
        ) -> ::std::ffi::c_int,
    >,
    pub Test: ::std::option::Option<
        unsafe extern "C" fn(
            parm0: ::std::ffi::c_int,
            parm1: *mut ::std::ffi::c_char,
            parm2: *mut vec_t,
            parm3: *mut vec_t,
        ) -> ::std::ffi::c_int,
    >,
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of botlib_export_s"][::std::mem::size_of::<botlib_export_s>() - 1072usize];
    ["Alignment of botlib_export_s"][::std::mem::align_of::<botlib_export_s>() - 8usize];
    ["Offset of field: botlib_export_s::aas"]
        [::std::mem::offset_of!(botlib_export_s, aas) - 0usize];
    ["Offset of field: botlib_export_s::ea"]
        [::std::mem::offset_of!(botlib_export_s, ea) - 176usize];
    ["Offset of field: botlib_export_s::ai"]
        [::std::mem::offset_of!(botlib_export_s, ai) - 368usize];
    ["Offset of field: botlib_export_s::BotLibSetup"]
        [::std::mem::offset_of!(botlib_export_s, BotLibSetup) - 968usize];
    ["Offset of field: botlib_export_s::BotLibShutdown"]
        [::std::mem::offset_of!(botlib_export_s, BotLibShutdown) - 976usize];
    ["Offset of field: botlib_export_s::BotLibVarSet"]
        [::std::mem::offset_of!(botlib_export_s, BotLibVarSet) - 984usize];
    ["Offset of field: botlib_export_s::BotLibVarGet"]
        [::std::mem::offset_of!(botlib_export_s, BotLibVarGet) - 992usize];
    ["Offset of field: botlib_export_s::PC_AddGlobalDefine"]
        [::std::mem::offset_of!(botlib_export_s, PC_AddGlobalDefine) - 1000usize];
    ["Offset of field: botlib_export_s::PC_LoadSourceHandle"]
        [::std::mem::offset_of!(botlib_export_s, PC_LoadSourceHandle) - 1008usize];
    ["Offset of field: botlib_export_s::PC_FreeSourceHandle"]
        [::std::mem::offset_of!(botlib_export_s, PC_FreeSourceHandle) - 1016usize];
    ["Offset of field: botlib_export_s::PC_ReadTokenHandle"]
        [::std::mem::offset_of!(botlib_export_s, PC_ReadTokenHandle) - 1024usize];
    ["Offset of field: botlib_export_s::PC_SourceFileAndLine"]
        [::std::mem::offset_of!(botlib_export_s, PC_SourceFileAndLine) - 1032usize];
    ["Offset of field: botlib_export_s::BotLibStartFrame"]
        [::std::mem::offset_of!(botlib_export_s, BotLibStartFrame) - 1040usize];
    ["Offset of field: botlib_export_s::BotLibLoadMap"]
        [::std::mem::offset_of!(botlib_export_s, BotLibLoadMap) - 1048usize];
    ["Offset of field: botlib_export_s::BotLibUpdateEntity"]
        [::std::mem::offset_of!(botlib_export_s, BotLibUpdateEntity) - 1056usize];
    ["Offset of field: botlib_export_s::Test"]
        [::std::mem::offset_of!(botlib_export_s, Test) - 1064usize];
};
pub type botlib_export_t = botlib_export_s;
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct worldSector_s {
    pub _address: u8,
}
