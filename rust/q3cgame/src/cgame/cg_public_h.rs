//! cg_public.h: generated from code/cgame/cg_public.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's; rust/q3ref-cgame checks
//! them against the C. C enums are `c_int` constants. Where baseq3 and
//! missionpack differ, the items carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const CMD_BACKUP: i32 = 64;
pub const CMD_MASK: i32 = 63;
pub const MAX_ENTITIES_IN_SNAPSHOT: i32 = 256;
pub const CGAME_IMPORT_API_VERSION: i32 = 4;
/// Snapshots are generated at regular time intervals by the server,
/// but they may not be sent if a client's rate level is exceeded, or
/// they may be dropped by the network.
#[repr(C)]
#[derive(Copy, Clone)]
pub struct snapshot_t {
    /// SNAPFLAG_RATE_DELAYED, etc
    pub snapFlags: c_int,
    pub ping: c_int,
    /// server time the message is valid for (in msec)
    pub serverTime: c_int,
    /// portalarea visibility bits
    pub areamask: [byte; 32usize],
    /// complete information about the current player at this time
    pub ps: playerState_t,
    /// all of the entities that need to be presented
    pub numEntities: c_int,
    /// at the time of this snapshot
    pub entities: [entityState_t; 256usize],
    /// text based server commands to execute when this
    pub numServerCommands: c_int,
    /// snapshot becomes current
    pub serverCommandSequence: c_int,
}
pub const CGAME_EVENT_NONE: _bindgen_ty_3 = 0;
pub const CGAME_EVENT_TEAMMENU: _bindgen_ty_3 = 1;
pub const CGAME_EVENT_SCOREBOARD: _bindgen_ty_3 = 2;
pub const CGAME_EVENT_EDITHUD: _bindgen_ty_3 = 3;
pub type _bindgen_ty_3 = c_int;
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
/// 1.32
pub const CG_FS_SEEK: cgameImport_t = 89;
///CG_LOADCAMERA,
///CG_STARTCAMERA,
///CG_GETCAMERAINFO,
pub const CG_MEMSET: cgameImport_t = 100;
///CG_LOADCAMERA,
///CG_STARTCAMERA,
///CG_GETCAMERAINFO,
pub const CG_MEMCPY: cgameImport_t = 101;
///CG_LOADCAMERA,
///CG_STARTCAMERA,
///CG_GETCAMERAINFO,
pub const CG_STRNCPY: cgameImport_t = 102;
///CG_LOADCAMERA,
///CG_STARTCAMERA,
///CG_GETCAMERAINFO,
pub const CG_SIN: cgameImport_t = 103;
///CG_LOADCAMERA,
///CG_STARTCAMERA,
///CG_GETCAMERAINFO,
pub const CG_COS: cgameImport_t = 104;
///CG_LOADCAMERA,
///CG_STARTCAMERA,
///CG_GETCAMERAINFO,
pub const CG_ATAN2: cgameImport_t = 105;
///CG_LOADCAMERA,
///CG_STARTCAMERA,
///CG_GETCAMERAINFO,
pub const CG_SQRT: cgameImport_t = 106;
///CG_LOADCAMERA,
///CG_STARTCAMERA,
///CG_GETCAMERAINFO,
pub const CG_FLOOR: cgameImport_t = 107;
///CG_LOADCAMERA,
///CG_STARTCAMERA,
///CG_GETCAMERAINFO,
pub const CG_CEIL: cgameImport_t = 108;
///CG_LOADCAMERA,
///CG_STARTCAMERA,
///CG_GETCAMERAINFO,
pub const CG_TESTPRINTINT: cgameImport_t = 109;
///CG_LOADCAMERA,
///CG_STARTCAMERA,
///CG_GETCAMERAINFO,
pub const CG_TESTPRINTFLOAT: cgameImport_t = 110;
///CG_LOADCAMERA,
///CG_STARTCAMERA,
///CG_GETCAMERAINFO,
pub const CG_ACOS: cgameImport_t = 111;
pub type cgameImport_t = c_int;
pub const CG_INIT: cgameExport_t = 0;
///	void CG_Init( int serverMessageNum, int serverCommandSequence, int clientNum )
/// called when the level loads or when the renderer is restarted
/// all media should be registered at this time
/// cgame will display loading status by calling SCR_Update, which
/// will call CG_DrawInformation during the loading process
/// reliableCommandSequence will be 0 on fresh loads, but higher for
/// demos, tourney restarts, or vid_restarts
pub const CG_SHUTDOWN: cgameExport_t = 1;
///	void (*CG_Shutdown)( void );
/// oportunity to flush and close any open files
pub const CG_CONSOLE_COMMAND: cgameExport_t = 2;
///	qboolean (*CG_ConsoleCommand)( void );
/// a console command has been issued locally that is not recognized by the
/// main game system.
/// use Cmd_Argc() / Cmd_Argv() to read the command, return qfalse if the
/// command is not known to the game
pub const CG_DRAW_ACTIVE_FRAME: cgameExport_t = 3;
///	void (*CG_DrawActiveFrame)( int serverTime, stereoFrame_t stereoView, qboolean demoPlayback );
/// Generates and draws a game scene and status information at the given time.
/// If demoPlayback is set, local movement prediction will not be enabled
pub const CG_CROSSHAIR_PLAYER: cgameExport_t = 4;
///	int (*CG_CrosshairPlayer)( void );
pub const CG_LAST_ATTACKER: cgameExport_t = 5;
///	int (*CG_LastAttacker)( void );
pub const CG_KEY_EVENT: cgameExport_t = 6;
///	void	(*CG_KeyEvent)( int key, qboolean down );
pub const CG_MOUSE_EVENT: cgameExport_t = 7;
///	void	(*CG_MouseEvent)( int dx, int dy );
pub const CG_EVENT_HANDLING: cgameExport_t = 8;
///==================================================================
///
///functions exported to the main executable
///
///==================================================================
pub type cgameExport_t = c_int;
