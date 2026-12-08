//! code/ui/ui_public.h: the ui module's interface to the engine (the syscall numbers, the vmMain commands, uiClientState_t).
//!
//! Generated from the C header with bindgen 0.73 (once, then kept here as
//! source), so the layouts are the C's. C enums are `c_int` with one
//! constant per enumerator.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const UI_API_VERSION: i32 = 6;
pub const SORT_HOST: i32 = 0;
pub const SORT_MAP: i32 = 1;
pub const SORT_CLIENTS: i32 = 2;
pub const SORT_GAME: i32 = 3;
pub const SORT_PING: i32 = 4;
pub const SORT_PUNKBUSTER: i32 = 5;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct uiClientState_t {
    pub connState: connstate_t,
    pub connectPacketCount: c_int,
    pub clientNum: c_int,
    pub servername: [c_char; 1024usize],
    pub updateInfoString: [c_char; 1024usize],
    pub messageString: [c_char; 1024usize],
}
pub const UI_ERROR: uiImport_t = 0;
pub const UI_PRINT: uiImport_t = 1;
pub const UI_MILLISECONDS: uiImport_t = 2;
pub const UI_CVAR_SET: uiImport_t = 3;
pub const UI_CVAR_VARIABLEVALUE: uiImport_t = 4;
pub const UI_CVAR_VARIABLESTRINGBUFFER: uiImport_t = 5;
pub const UI_CVAR_SETVALUE: uiImport_t = 6;
pub const UI_CVAR_RESET: uiImport_t = 7;
pub const UI_CVAR_CREATE: uiImport_t = 8;
pub const UI_CVAR_INFOSTRINGBUFFER: uiImport_t = 9;
pub const UI_ARGC: uiImport_t = 10;
pub const UI_ARGV: uiImport_t = 11;
pub const UI_CMD_EXECUTETEXT: uiImport_t = 12;
pub const UI_FS_FOPENFILE: uiImport_t = 13;
pub const UI_FS_READ: uiImport_t = 14;
pub const UI_FS_WRITE: uiImport_t = 15;
pub const UI_FS_FCLOSEFILE: uiImport_t = 16;
pub const UI_FS_GETFILELIST: uiImport_t = 17;
pub const UI_R_REGISTERMODEL: uiImport_t = 18;
pub const UI_R_REGISTERSKIN: uiImport_t = 19;
pub const UI_R_REGISTERSHADERNOMIP: uiImport_t = 20;
pub const UI_R_CLEARSCENE: uiImport_t = 21;
pub const UI_R_ADDREFENTITYTOSCENE: uiImport_t = 22;
pub const UI_R_ADDPOLYTOSCENE: uiImport_t = 23;
pub const UI_R_ADDLIGHTTOSCENE: uiImport_t = 24;
pub const UI_R_RENDERSCENE: uiImport_t = 25;
pub const UI_R_SETCOLOR: uiImport_t = 26;
pub const UI_R_DRAWSTRETCHPIC: uiImport_t = 27;
pub const UI_UPDATESCREEN: uiImport_t = 28;
pub const UI_CM_LERPTAG: uiImport_t = 29;
pub const UI_CM_LOADMODEL: uiImport_t = 30;
pub const UI_S_REGISTERSOUND: uiImport_t = 31;
pub const UI_S_STARTLOCALSOUND: uiImport_t = 32;
pub const UI_KEY_KEYNUMTOSTRINGBUF: uiImport_t = 33;
pub const UI_KEY_GETBINDINGBUF: uiImport_t = 34;
pub const UI_KEY_SETBINDING: uiImport_t = 35;
pub const UI_KEY_ISDOWN: uiImport_t = 36;
pub const UI_KEY_GETOVERSTRIKEMODE: uiImport_t = 37;
pub const UI_KEY_SETOVERSTRIKEMODE: uiImport_t = 38;
pub const UI_KEY_CLEARSTATES: uiImport_t = 39;
pub const UI_KEY_GETCATCHER: uiImport_t = 40;
pub const UI_KEY_SETCATCHER: uiImport_t = 41;
pub const UI_GETCLIPBOARDDATA: uiImport_t = 42;
pub const UI_GETGLCONFIG: uiImport_t = 43;
pub const UI_GETCLIENTSTATE: uiImport_t = 44;
pub const UI_GETCONFIGSTRING: uiImport_t = 45;
pub const UI_LAN_GETPINGQUEUECOUNT: uiImport_t = 46;
pub const UI_LAN_CLEARPING: uiImport_t = 47;
pub const UI_LAN_GETPING: uiImport_t = 48;
pub const UI_LAN_GETPINGINFO: uiImport_t = 49;
pub const UI_CVAR_REGISTER: uiImport_t = 50;
pub const UI_CVAR_UPDATE: uiImport_t = 51;
pub const UI_MEMORY_REMAINING: uiImport_t = 52;
pub const UI_GET_CDKEY: uiImport_t = 53;
pub const UI_SET_CDKEY: uiImport_t = 54;
pub const UI_R_REGISTERFONT: uiImport_t = 55;
pub const UI_R_MODELBOUNDS: uiImport_t = 56;
pub const UI_PC_ADD_GLOBAL_DEFINE: uiImport_t = 57;
pub const UI_PC_LOAD_SOURCE: uiImport_t = 58;
pub const UI_PC_FREE_SOURCE: uiImport_t = 59;
pub const UI_PC_READ_TOKEN: uiImport_t = 60;
pub const UI_PC_SOURCE_FILE_AND_LINE: uiImport_t = 61;
pub const UI_S_STOPBACKGROUNDTRACK: uiImport_t = 62;
pub const UI_S_STARTBACKGROUNDTRACK: uiImport_t = 63;
pub const UI_REAL_TIME: uiImport_t = 64;
pub const UI_LAN_GETSERVERCOUNT: uiImport_t = 65;
pub const UI_LAN_GETSERVERADDRESSSTRING: uiImport_t = 66;
pub const UI_LAN_GETSERVERINFO: uiImport_t = 67;
pub const UI_LAN_MARKSERVERVISIBLE: uiImport_t = 68;
pub const UI_LAN_UPDATEVISIBLEPINGS: uiImport_t = 69;
pub const UI_LAN_RESETPINGS: uiImport_t = 70;
pub const UI_LAN_LOADCACHEDSERVERS: uiImport_t = 71;
pub const UI_LAN_SAVECACHEDSERVERS: uiImport_t = 72;
pub const UI_LAN_ADDSERVER: uiImport_t = 73;
pub const UI_LAN_REMOVESERVER: uiImport_t = 74;
pub const UI_CIN_PLAYCINEMATIC: uiImport_t = 75;
pub const UI_CIN_STOPCINEMATIC: uiImport_t = 76;
pub const UI_CIN_RUNCINEMATIC: uiImport_t = 77;
pub const UI_CIN_DRAWCINEMATIC: uiImport_t = 78;
pub const UI_CIN_SETEXTENTS: uiImport_t = 79;
pub const UI_R_REMAP_SHADER: uiImport_t = 80;
pub const UI_VERIFY_CDKEY: uiImport_t = 81;
pub const UI_LAN_SERVERSTATUS: uiImport_t = 82;
pub const UI_LAN_GETSERVERPING: uiImport_t = 83;
pub const UI_LAN_SERVERISVISIBLE: uiImport_t = 84;
pub const UI_LAN_COMPARESERVERS: uiImport_t = 85;
/// 1.32
pub const UI_FS_SEEK: uiImport_t = 86;
/// 1.32
pub const UI_SET_PBCLSTATUS: uiImport_t = 87;
/// 1.32
pub const UI_MEMSET: uiImport_t = 100;
/// 1.32
pub const UI_MEMCPY: uiImport_t = 101;
/// 1.32
pub const UI_STRNCPY: uiImport_t = 102;
/// 1.32
pub const UI_SIN: uiImport_t = 103;
/// 1.32
pub const UI_COS: uiImport_t = 104;
/// 1.32
pub const UI_ATAN2: uiImport_t = 105;
/// 1.32
pub const UI_SQRT: uiImport_t = 106;
/// 1.32
pub const UI_FLOOR: uiImport_t = 107;
/// 1.32
pub const UI_CEIL: uiImport_t = 108;
pub type uiImport_t = c_int;
pub const UIMENU_NONE: uiMenuCommand_t = 0;
pub const UIMENU_MAIN: uiMenuCommand_t = 1;
pub const UIMENU_INGAME: uiMenuCommand_t = 2;
pub const UIMENU_NEED_CD: uiMenuCommand_t = 3;
pub const UIMENU_BAD_CD_KEY: uiMenuCommand_t = 4;
pub const UIMENU_TEAM: uiMenuCommand_t = 5;
pub const UIMENU_POSTGAME: uiMenuCommand_t = 6;
pub type uiMenuCommand_t = c_int;
/// system reserved
pub const UI_GETAPIVERSION: uiExport_t = 0;
pub const UI_INIT: uiExport_t = 1;
///	void	UI_Init( void );
pub const UI_SHUTDOWN: uiExport_t = 2;
///	void	UI_Shutdown( void );
pub const UI_KEY_EVENT: uiExport_t = 3;
///	void	UI_KeyEvent( int key );
pub const UI_MOUSE_EVENT: uiExport_t = 4;
///	void	UI_MouseEvent( int dx, int dy );
pub const UI_REFRESH: uiExport_t = 5;
///	void	UI_Refresh( int time );
pub const UI_IS_FULLSCREEN: uiExport_t = 6;
///	qboolean UI_IsFullscreen( void );
pub const UI_SET_ACTIVE_MENU: uiExport_t = 7;
///	void	UI_SetActiveMenu( uiMenuCommand_t menu );
pub const UI_CONSOLE_COMMAND: uiExport_t = 8;
///	qboolean UI_ConsoleCommand( int realTime );
pub const UI_DRAW_CONNECT_SCREEN: uiExport_t = 9;
///	void	UI_DrawConnectScreen( qboolean overlay );
pub const UI_HASUNIQUECDKEY: uiExport_t = 10;
pub type uiExport_t = c_int;
