//! the types and constants of `cgame/cg_public.h` (under code/).
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;

pub const CMD_BACKUP: i32 = 64;
pub const CMD_MASK: i32 = 63;
pub const MAX_ENTITIES_IN_SNAPSHOT: i32 = 256;
pub const CGAME_IMPORT_API_VERSION: i32 = 4;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct snapshot_t {
    pub snapFlags: ::core::ffi::c_int,
    pub ping: ::core::ffi::c_int,
    pub serverTime: ::core::ffi::c_int,
    pub areamask: [byte; 32usize],
    pub ps: playerState_t,
    pub numEntities: ::core::ffi::c_int,
    pub entities: [entityState_t; 256usize],
    pub numServerCommands: ::core::ffi::c_int,
    pub serverCommandSequence: ::core::ffi::c_int,
}
impl Default for snapshot_t {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub const CGAME_EVENT_NONE: ::core::ffi::c_uint = 0;
pub const CGAME_EVENT_TEAMMENU: ::core::ffi::c_uint = 1;
pub const CGAME_EVENT_SCOREBOARD: ::core::ffi::c_uint = 2;
pub const CGAME_EVENT_EDITHUD: ::core::ffi::c_uint = 3;
pub const CG_PRINT: cgameImport_t = 0;
pub const CG_ERROR: cgameImport_t = 1;
pub const CG_MILLISECONDS: cgameImport_t = 2;
pub const CG_CVAR_REGISTER: cgameImport_t = 3;
pub const CG_CVAR_UPDATE: cgameImport_t = 4;
pub const CG_CVAR_SET: cgameImport_t = 5;
pub const CG_CVAR_VARIABLESTRINGBUFFER: cgameImport_t = 6;
pub const CG_ARGC: cgameImport_t = 7;
pub const CG_ARGV: cgameImport_t = 8;
pub const CG_ARGS: cgameImport_t = 9;
pub const CG_FS_FOPENFILE: cgameImport_t = 10;
pub const CG_FS_READ: cgameImport_t = 11;
pub const CG_FS_WRITE: cgameImport_t = 12;
pub const CG_FS_FCLOSEFILE: cgameImport_t = 13;
pub const CG_SENDCONSOLECOMMAND: cgameImport_t = 14;
pub const CG_ADDCOMMAND: cgameImport_t = 15;
pub const CG_SENDCLIENTCOMMAND: cgameImport_t = 16;
pub const CG_UPDATESCREEN: cgameImport_t = 17;
pub const CG_CM_LOADMAP: cgameImport_t = 18;
pub const CG_CM_NUMINLINEMODELS: cgameImport_t = 19;
pub const CG_CM_INLINEMODEL: cgameImport_t = 20;
pub const CG_CM_LOADMODEL: cgameImport_t = 21;
pub const CG_CM_TEMPBOXMODEL: cgameImport_t = 22;
pub const CG_CM_POINTCONTENTS: cgameImport_t = 23;
pub const CG_CM_TRANSFORMEDPOINTCONTENTS: cgameImport_t = 24;
pub const CG_CM_BOXTRACE: cgameImport_t = 25;
pub const CG_CM_TRANSFORMEDBOXTRACE: cgameImport_t = 26;
pub const CG_CM_MARKFRAGMENTS: cgameImport_t = 27;
pub const CG_S_STARTSOUND: cgameImport_t = 28;
pub const CG_S_STARTLOCALSOUND: cgameImport_t = 29;
pub const CG_S_CLEARLOOPINGSOUNDS: cgameImport_t = 30;
pub const CG_S_ADDLOOPINGSOUND: cgameImport_t = 31;
pub const CG_S_UPDATEENTITYPOSITION: cgameImport_t = 32;
pub const CG_S_RESPATIALIZE: cgameImport_t = 33;
pub const CG_S_REGISTERSOUND: cgameImport_t = 34;
pub const CG_S_STARTBACKGROUNDTRACK: cgameImport_t = 35;
pub const CG_R_LOADWORLDMAP: cgameImport_t = 36;
pub const CG_R_REGISTERMODEL: cgameImport_t = 37;
pub const CG_R_REGISTERSKIN: cgameImport_t = 38;
pub const CG_R_REGISTERSHADER: cgameImport_t = 39;
pub const CG_R_CLEARSCENE: cgameImport_t = 40;
pub const CG_R_ADDREFENTITYTOSCENE: cgameImport_t = 41;
pub const CG_R_ADDPOLYTOSCENE: cgameImport_t = 42;
pub const CG_R_ADDLIGHTTOSCENE: cgameImport_t = 43;
pub const CG_R_RENDERSCENE: cgameImport_t = 44;
pub const CG_R_SETCOLOR: cgameImport_t = 45;
pub const CG_R_DRAWSTRETCHPIC: cgameImport_t = 46;
pub const CG_R_MODELBOUNDS: cgameImport_t = 47;
pub const CG_R_LERPTAG: cgameImport_t = 48;
pub const CG_GETGLCONFIG: cgameImport_t = 49;
pub const CG_GETGAMESTATE: cgameImport_t = 50;
pub const CG_GETCURRENTSNAPSHOTNUMBER: cgameImport_t = 51;
pub const CG_GETSNAPSHOT: cgameImport_t = 52;
pub const CG_GETSERVERCOMMAND: cgameImport_t = 53;
pub const CG_GETCURRENTCMDNUMBER: cgameImport_t = 54;
pub const CG_GETUSERCMD: cgameImport_t = 55;
pub const CG_SETUSERCMDVALUE: cgameImport_t = 56;
pub const CG_R_REGISTERSHADERNOMIP: cgameImport_t = 57;
pub const CG_MEMORY_REMAINING: cgameImport_t = 58;
pub const CG_R_REGISTERFONT: cgameImport_t = 59;
pub const CG_KEY_ISDOWN: cgameImport_t = 60;
pub const CG_KEY_GETCATCHER: cgameImport_t = 61;
pub const CG_KEY_SETCATCHER: cgameImport_t = 62;
pub const CG_KEY_GETKEY: cgameImport_t = 63;
pub const CG_PC_ADD_GLOBAL_DEFINE: cgameImport_t = 64;
pub const CG_PC_LOAD_SOURCE: cgameImport_t = 65;
pub const CG_PC_FREE_SOURCE: cgameImport_t = 66;
pub const CG_PC_READ_TOKEN: cgameImport_t = 67;
pub const CG_PC_SOURCE_FILE_AND_LINE: cgameImport_t = 68;
pub const CG_S_STOPBACKGROUNDTRACK: cgameImport_t = 69;
pub const CG_REAL_TIME: cgameImport_t = 70;
pub const CG_SNAPVECTOR: cgameImport_t = 71;
pub const CG_REMOVECOMMAND: cgameImport_t = 72;
pub const CG_R_LIGHTFORPOINT: cgameImport_t = 73;
pub const CG_CIN_PLAYCINEMATIC: cgameImport_t = 74;
pub const CG_CIN_STOPCINEMATIC: cgameImport_t = 75;
pub const CG_CIN_RUNCINEMATIC: cgameImport_t = 76;
pub const CG_CIN_DRAWCINEMATIC: cgameImport_t = 77;
pub const CG_CIN_SETEXTENTS: cgameImport_t = 78;
pub const CG_R_REMAP_SHADER: cgameImport_t = 79;
pub const CG_S_ADDREALLOOPINGSOUND: cgameImport_t = 80;
pub const CG_S_STOPLOOPINGSOUND: cgameImport_t = 81;
pub const CG_CM_TEMPCAPSULEMODEL: cgameImport_t = 82;
pub const CG_CM_CAPSULETRACE: cgameImport_t = 83;
pub const CG_CM_TRANSFORMEDCAPSULETRACE: cgameImport_t = 84;
pub const CG_R_ADDADDITIVELIGHTTOSCENE: cgameImport_t = 85;
pub const CG_GET_ENTITY_TOKEN: cgameImport_t = 86;
pub const CG_R_ADDPOLYSTOSCENE: cgameImport_t = 87;
pub const CG_R_INPVS: cgameImport_t = 88;
pub const CG_FS_SEEK: cgameImport_t = 89;
pub const CG_MEMSET: cgameImport_t = 100;
pub const CG_MEMCPY: cgameImport_t = 101;
pub const CG_STRNCPY: cgameImport_t = 102;
pub const CG_SIN: cgameImport_t = 103;
pub const CG_COS: cgameImport_t = 104;
pub const CG_ATAN2: cgameImport_t = 105;
pub const CG_SQRT: cgameImport_t = 106;
pub const CG_FLOOR: cgameImport_t = 107;
pub const CG_CEIL: cgameImport_t = 108;
pub const CG_TESTPRINTINT: cgameImport_t = 109;
pub const CG_TESTPRINTFLOAT: cgameImport_t = 110;
pub const CG_ACOS: cgameImport_t = 111;
pub type cgameImport_t = ::core::ffi::c_uint;
pub const CG_INIT: cgameExport_t = 0;
pub const CG_SHUTDOWN: cgameExport_t = 1;
pub const CG_CONSOLE_COMMAND: cgameExport_t = 2;
pub const CG_DRAW_ACTIVE_FRAME: cgameExport_t = 3;
pub const CG_CROSSHAIR_PLAYER: cgameExport_t = 4;
pub const CG_LAST_ATTACKER: cgameExport_t = 5;
pub const CG_KEY_EVENT: cgameExport_t = 6;
pub const CG_MOUSE_EVENT: cgameExport_t = 7;
pub const CG_EVENT_HANDLING: cgameExport_t = 8;
pub type cgameExport_t = ::core::ffi::c_uint;
