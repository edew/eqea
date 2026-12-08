//! g_public.h: generated from code/game/g_public.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's; rust/q3ref-game checks
//! them against the C. C enums are `c_int` constants. Functions are
//! `extern "C"` until their C file is ported: a port removes its functions
//! from the extern block. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const GAME_API_VERSION: i32 = 8;
pub const SVF_NOCLIENT: i32 = 1;
pub const SVF_CLIENTMASK: i32 = 2;
pub const SVF_BOT: i32 = 8;
pub const SVF_BROADCAST: i32 = 32;
pub const SVF_PORTAL: i32 = 64;
pub const SVF_USE_CURRENT_ORIGIN: i32 = 128;
pub const SVF_SINGLECLIENT: i32 = 256;
pub const SVF_NOSERVERINFO: i32 = 512;
pub const SVF_CAPSULE: i32 = 1024;
pub const SVF_NOTSINGLECLIENT: i32 = 2048;
///===============================================================
#[repr(C)]
#[derive(Copy, Clone)]
pub struct entityShared_t {
    /// communicated by server to clients
    pub s: entityState_t,
    /// qfalse if not in any good cluster
    pub linked: qboolean,
    pub linkcount: c_int,
    /// SVF_NOCLIENT, SVF_BROADCAST, etc
    pub svFlags: c_int,
    /// only send to this client when SVF_SINGLECLIENT is set
    /// if SVF_CLIENTMASK is set, use bitmask for clients to send to (maxclients must be <= 32, up to the mod to enforce this)
    pub singleClient: c_int,
    /// if false, assume an explicit mins / maxs bounding box
    pub bmodel: qboolean,
    /// only set by trap_SetBrushModel
    pub mins: vec3_t,
    /// only set by trap_SetBrushModel
    pub maxs: vec3_t,
    /// CONTENTS_TRIGGER, CONTENTS_SOLID, CONTENTS_BODY, etc
    pub contents: c_int,
    /// derived from mins/maxs and origin + rotation
    pub absmin: vec3_t,
    /// derived from mins/maxs and origin + rotation
    pub absmax: vec3_t,
    /// currentOrigin will be used for all collision detection and world linking.
    /// it will not necessarily be the same as the trajectory evaluation for the current
    /// time, because each entity must be moved one at a time after time is advanced
    /// to avoid simultanious collision issues
    pub currentOrigin: vec3_t,
    pub currentAngles: vec3_t,
    /// when a trace call is made and passEntityNum != ENTITYNUM_NONE,
    /// an ent will be excluded from testing if:
    /// ent->s.number == passEntityNum	(don't interact with self)
    /// ent->s.ownerNum = passEntityNum	(don't interact with your own missiles)
    /// entity[ent->s.ownerNum].ownerNum = passEntityNum	(don't interact with other missiles from owner)
    pub ownerNum: c_int,
}
/// the server looks at a sharedEntity, which is the start of the game's gentity_t structure
#[repr(C)]
#[derive(Copy, Clone)]
pub struct sharedEntity_t {
    /// communicated by server to clients
    pub s: entityState_t,
    /// shared by both the server system and game
    pub r: entityShared_t,
}
/// ( const char *string );
pub const G_PRINT: gameImport_t = 0;
/// ( const char *string );
pub const G_ERROR: gameImport_t = 1;
/// ( void );
pub const G_MILLISECONDS: gameImport_t = 2;
/// ( vmCvar_t *vmCvar, const char *varName, const char *defaultValue, int flags );
pub const G_CVAR_REGISTER: gameImport_t = 3;
/// ( vmCvar_t *vmCvar );
pub const G_CVAR_UPDATE: gameImport_t = 4;
/// ( const char *var_name, const char *value );
pub const G_CVAR_SET: gameImport_t = 5;
/// ( const char *var_name );
pub const G_CVAR_VARIABLE_INTEGER_VALUE: gameImport_t = 6;
/// ( const char *var_name, char *buffer, int bufsize );
pub const G_CVAR_VARIABLE_STRING_BUFFER: gameImport_t = 7;
/// ( void );
pub const G_ARGC: gameImport_t = 8;
/// ( int n, char *buffer, int bufferLength );
pub const G_ARGV: gameImport_t = 9;
/// ( const char *qpath, fileHandle_t *file, fsMode_t mode );
pub const G_FS_FOPEN_FILE: gameImport_t = 10;
/// ( void *buffer, int len, fileHandle_t f );
pub const G_FS_READ: gameImport_t = 11;
/// ( const void *buffer, int len, fileHandle_t f );
pub const G_FS_WRITE: gameImport_t = 12;
/// ( fileHandle_t f );
pub const G_FS_FCLOSE_FILE: gameImport_t = 13;
/// ( const char *text );
pub const G_SEND_CONSOLE_COMMAND: gameImport_t = 14;
/// ( gentity_t *gEnts, int numGEntities, int sizeofGEntity_t,
pub const G_LOCATE_GAME_DATA: gameImport_t = 15;
/// ( int clientNum, const char *reason );
pub const G_DROP_CLIENT: gameImport_t = 16;
/// ( int clientNum, const char *fmt, ... );
pub const G_SEND_SERVER_COMMAND: gameImport_t = 17;
/// ( int num, const char *string );
pub const G_SET_CONFIGSTRING: gameImport_t = 18;
/// ( int num, char *buffer, int bufferSize );
pub const G_GET_CONFIGSTRING: gameImport_t = 19;
/// ( int num, char *buffer, int bufferSize );
pub const G_GET_USERINFO: gameImport_t = 20;
/// ( int num, const char *buffer );
pub const G_SET_USERINFO: gameImport_t = 21;
/// ( char *buffer, int bufferSize );
pub const G_GET_SERVERINFO: gameImport_t = 22;
/// ( gentity_t *ent, const char *name );
pub const G_SET_BRUSH_MODEL: gameImport_t = 23;
/// ( trace_t *results, const vec3_t start, const vec3_t mins, const vec3_t maxs, const vec3_t end, int passEntityNum, int contentmask );
pub const G_TRACE: gameImport_t = 24;
/// ( const vec3_t point, int passEntityNum );
pub const G_POINT_CONTENTS: gameImport_t = 25;
/// ( const vec3_t p1, const vec3_t p2 );
pub const G_IN_PVS: gameImport_t = 26;
/// ( const vec3_t p1, const vec3_t p2 );
pub const G_IN_PVS_IGNORE_PORTALS: gameImport_t = 27;
/// ( gentity_t *ent, qboolean open );
pub const G_ADJUST_AREA_PORTAL_STATE: gameImport_t = 28;
/// ( int area1, int area2 );
pub const G_AREAS_CONNECTED: gameImport_t = 29;
/// ( gentity_t *ent );
pub const G_LINKENTITY: gameImport_t = 30;
/// ( gentity_t *ent );
pub const G_UNLINKENTITY: gameImport_t = 31;
/// ( const vec3_t mins, const vec3_t maxs, gentity_t **list, int maxcount );
pub const G_ENTITIES_IN_BOX: gameImport_t = 32;
/// ( const vec3_t mins, const vec3_t maxs, const gentity_t *ent );
pub const G_ENTITY_CONTACT: gameImport_t = 33;
/// ( void );
pub const G_BOT_ALLOCATE_CLIENT: gameImport_t = 34;
/// ( int clientNum );
pub const G_BOT_FREE_CLIENT: gameImport_t = 35;
/// ( int clientNum, usercmd_t *cmd )
pub const G_GET_USERCMD: gameImport_t = 36;
/// qboolean ( char *buffer, int bufferSize )
pub const G_GET_ENTITY_TOKEN: gameImport_t = 37;
/// Retrieves the next string token from the entity spawn text, returning
/// false when all tokens have been parsed.
/// This should only be done at GAME_INIT time.
pub const G_FS_GETFILELIST: gameImport_t = 38;
/// Retrieves the next string token from the entity spawn text, returning
/// false when all tokens have been parsed.
/// This should only be done at GAME_INIT time.
pub const G_DEBUG_POLYGON_CREATE: gameImport_t = 39;
/// Retrieves the next string token from the entity spawn text, returning
/// false when all tokens have been parsed.
/// This should only be done at GAME_INIT time.
pub const G_DEBUG_POLYGON_DELETE: gameImport_t = 40;
/// Retrieves the next string token from the entity spawn text, returning
/// false when all tokens have been parsed.
/// This should only be done at GAME_INIT time.
pub const G_REAL_TIME: gameImport_t = 41;
/// Retrieves the next string token from the entity spawn text, returning
/// false when all tokens have been parsed.
/// This should only be done at GAME_INIT time.
pub const G_SNAPVECTOR: gameImport_t = 42;
/// ( trace_t *results, const vec3_t start, const vec3_t mins, const vec3_t maxs, const vec3_t end, int passEntityNum, int contentmask );
pub const G_TRACECAPSULE: gameImport_t = 43;
/// ( const vec3_t mins, const vec3_t maxs, const gentity_t *ent );
pub const G_ENTITY_CONTACTCAPSULE: gameImport_t = 44;
/// 1.32
pub const G_FS_SEEK: gameImport_t = 45;
/// ( void );
pub const BOTLIB_SETUP: gameImport_t = 200;
/// ( void );
pub const BOTLIB_SHUTDOWN: gameImport_t = 201;
pub const BOTLIB_LIBVAR_SET: gameImport_t = 202;
pub const BOTLIB_LIBVAR_GET: gameImport_t = 203;
pub const BOTLIB_PC_ADD_GLOBAL_DEFINE: gameImport_t = 204;
pub const BOTLIB_START_FRAME: gameImport_t = 205;
pub const BOTLIB_LOAD_MAP: gameImport_t = 206;
pub const BOTLIB_UPDATENTITY: gameImport_t = 207;
pub const BOTLIB_TEST: gameImport_t = 208;
/// ( int client, int ent );
pub const BOTLIB_GET_SNAPSHOT_ENTITY: gameImport_t = 209;
/// ( int client, char *message, int size );
pub const BOTLIB_GET_CONSOLE_MESSAGE: gameImport_t = 210;
/// ( int client, usercmd_t *ucmd );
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
///
/// system traps provided by the main engine
///
pub type gameImport_t = c_int;
/// ( int levelTime, int randomSeed, int restart );
pub const GAME_INIT: gameExport_t = 0;
/// (void);
pub const GAME_SHUTDOWN: gameExport_t = 1;
/// ( int clientNum, qboolean firstTime, qboolean isBot );
pub const GAME_CLIENT_CONNECT: gameExport_t = 2;
/// ( int clientNum );
pub const GAME_CLIENT_BEGIN: gameExport_t = 3;
/// ( int clientNum );
pub const GAME_CLIENT_USERINFO_CHANGED: gameExport_t = 4;
/// ( int clientNum );
pub const GAME_CLIENT_DISCONNECT: gameExport_t = 5;
/// ( int clientNum );
pub const GAME_CLIENT_COMMAND: gameExport_t = 6;
/// ( int clientNum );
pub const GAME_CLIENT_THINK: gameExport_t = 7;
/// ( int levelTime );
pub const GAME_RUN_FRAME: gameExport_t = 8;
/// ( void );
pub const GAME_CONSOLE_COMMAND: gameExport_t = 9;
/// ( int time );
pub const BOTAI_START_FRAME: gameExport_t = 10;
///
/// functions exported by the game subsystem
///
pub type gameExport_t = c_int;
