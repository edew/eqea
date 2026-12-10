//! the types and constants of `game/g_public.h` (under code/).
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;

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
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct entityShared_t {
    pub s: entityState_t,
    pub linked: qboolean,
    pub linkcount: ::core::ffi::c_int,
    pub svFlags: ::core::ffi::c_int,
    pub singleClient: ::core::ffi::c_int,
    pub bmodel: qboolean,
    pub mins: vec3_t,
    pub maxs: vec3_t,
    pub contents: ::core::ffi::c_int,
    pub absmin: vec3_t,
    pub absmax: vec3_t,
    pub currentOrigin: vec3_t,
    pub currentAngles: vec3_t,
    pub ownerNum: ::core::ffi::c_int,
}
impl Default for entityShared_t {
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
pub struct sharedEntity_t {
    pub s: entityState_t,
    pub r: entityShared_t,
}
impl Default for sharedEntity_t {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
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
pub type gameImport_t = ::core::ffi::c_uint;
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
pub type gameExport_t = ::core::ffi::c_uint;
