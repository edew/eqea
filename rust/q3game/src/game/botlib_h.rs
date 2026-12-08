//! botlib.h: generated from code/game/botlib.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's; rust/q3ref-game checks
//! them against the C. C enums are `c_int` constants. Functions are
//! `extern "C"` until their C file is ported: a port removes its functions
//! from the extern block. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const BOTLIB_API_VERSION: i32 = 2;
pub const BOTFILESBASEFOLDER: &[u8; 9] = b"botfiles\0";
pub const LINECOLOR_NONE: i32 = -1;
pub const LINECOLOR_RED: i32 = 1;
pub const LINECOLOR_GREEN: i32 = 2;
pub const LINECOLOR_BLUE: i32 = 3;
pub const LINECOLOR_YELLOW: i32 = 4;
pub const LINECOLOR_ORANGE: i32 = 5;
pub const PRT_MESSAGE: i32 = 1;
pub const PRT_WARNING: i32 = 2;
pub const PRT_ERROR: i32 = 3;
pub const PRT_FATAL: i32 = 4;
pub const PRT_EXIT: i32 = 5;
pub const CMS_NORMAL: i32 = 0;
pub const CMS_CHAT: i32 = 1;
pub const BLERR_NOERROR: i32 = 0;
pub const BLERR_LIBRARYNOTSETUP: i32 = 1;
pub const BLERR_INVALIDENTITYNUMBER: i32 = 2;
pub const BLERR_NOAASFILE: i32 = 3;
pub const BLERR_CANNOTOPENAASFILE: i32 = 4;
pub const BLERR_WRONGAASFILEID: i32 = 5;
pub const BLERR_WRONGAASFILEVERSION: i32 = 6;
pub const BLERR_CANNOTREADAASLUMP: i32 = 7;
pub const BLERR_CANNOTLOADICHAT: i32 = 8;
pub const BLERR_CANNOTLOADITEMWEIGHTS: i32 = 9;
pub const BLERR_CANNOTLOADITEMCONFIG: i32 = 10;
pub const BLERR_CANNOTLOADWEAPONWEIGHTS: i32 = 11;
pub const BLERR_CANNOTLOADWEAPONCONFIG: i32 = 12;
pub const ACTION_ATTACK: i32 = 1;
pub const ACTION_USE: i32 = 2;
pub const ACTION_RESPAWN: i32 = 8;
pub const ACTION_JUMP: i32 = 16;
pub const ACTION_MOVEUP: i32 = 32;
pub const ACTION_CROUCH: i32 = 128;
pub const ACTION_MOVEDOWN: i32 = 256;
pub const ACTION_MOVEFORWARD: i32 = 512;
pub const ACTION_MOVEBACK: i32 = 2048;
pub const ACTION_MOVELEFT: i32 = 4096;
pub const ACTION_MOVERIGHT: i32 = 8192;
pub const ACTION_DELAYEDJUMP: i32 = 32768;
pub const ACTION_TALK: i32 = 65536;
pub const ACTION_GESTURE: i32 = 131072;
pub const ACTION_WALK: i32 = 524288;
pub const ACTION_AFFIRMATIVE: i32 = 1048576;
pub const ACTION_NEGATIVE: i32 = 2097152;
pub const ACTION_GETFLAG: i32 = 8388608;
pub const ACTION_GUARDBASE: i32 = 16777216;
pub const ACTION_PATROL: i32 = 33554432;
pub const ACTION_FOLLOWME: i32 = 134217728;
///the bot input, will be converted to an usercmd_t
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bot_input_s {
    ///time since last output (in seconds)
    pub thinktime: f32,
    ///movement direction
    pub dir: vec3_t,
    ///speed in the range [0, 400]
    pub speed: f32,
    ///the view angles
    pub viewangles: vec3_t,
    ///one of the ACTION_? flags
    pub actionflags: c_int,
    ///weapon to use
    pub weapon: c_int,
}
///the bot input, will be converted to an usercmd_t
pub type bot_input_t = bot_input_s;
///bsp_trace_t hit surface
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bsp_surface_s {
    pub name: [c_char; 16usize],
    pub flags: c_int,
    pub value: c_int,
}
///bsp_trace_t hit surface
pub type bsp_surface_t = bsp_surface_s;
///remove the bsp_trace_s structure definition l8r on
///a trace is returned when a box is swept through the world
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bsp_trace_s {
    /// if true, plane is not valid
    pub allsolid: qboolean,
    /// if true, the initial point was in a solid area
    pub startsolid: qboolean,
    /// time completed, 1.0 = didn't hit anything
    pub fraction: f32,
    /// final position
    pub endpos: vec3_t,
    /// surface normal at impact
    pub plane: cplane_t,
    /// expanded plane distance
    pub exp_dist: f32,
    /// number of the brush side hit
    pub sidenum: c_int,
    /// the hit point surface
    pub surface: bsp_surface_t,
    /// contents on other side of surface hit
    pub contents: c_int,
    /// number of entity hit
    pub ent: c_int,
}
///remove the bsp_trace_s structure definition l8r on
///a trace is returned when a box is swept through the world
pub type bsp_trace_t = bsp_trace_s;
///entity state
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bot_entitystate_s {
    /// entity type
    pub type_: c_int,
    /// entity flags
    pub flags: c_int,
    /// origin of the entity
    pub origin: vec3_t,
    /// angles of the model
    pub angles: vec3_t,
    /// for lerping
    pub old_origin: vec3_t,
    /// bounding box minimums
    pub mins: vec3_t,
    /// bounding box maximums
    pub maxs: vec3_t,
    /// ground entity
    pub groundent: c_int,
    /// solid type
    pub solid: c_int,
    /// model used
    pub modelindex: c_int,
    /// weapons, CTF flags, etc
    pub modelindex2: c_int,
    /// model frame number
    pub frame: c_int,
    /// impulse events -- muzzle flashes, footsteps, etc
    pub event: c_int,
    /// even parameter
    pub eventParm: c_int,
    /// bit flags
    pub powerups: c_int,
    /// determines weapon and flash model, etc
    pub weapon: c_int,
    /// mask off ANIM_TOGGLEBIT
    pub legsAnim: c_int,
    /// mask off ANIM_TOGGLEBIT
    pub torsoAnim: c_int,
}
///entity state
pub type bot_entitystate_t = bot_entitystate_s;
///bot AI library exported functions
#[repr(C)]
#[derive(Copy, Clone)]
pub struct botlib_import_s {
    ///print messages from the bot library
    pub Print: Option<
        unsafe extern "C" fn(type_: c_int, fmt: *mut c_char, ...),
    >,
    ///trace a bbox through the world
    pub Trace: Option<
        unsafe extern "C" fn(
            trace: *mut bsp_trace_t,
            start: *mut vec_t,
            mins: *mut vec_t,
            maxs: *mut vec_t,
            end: *mut vec_t,
            passent: c_int,
            contentmask: c_int,
        ),
    >,
    ///trace a bbox against a specific entity
    pub EntityTrace: Option<
        unsafe extern "C" fn(
            trace: *mut bsp_trace_t,
            start: *mut vec_t,
            mins: *mut vec_t,
            maxs: *mut vec_t,
            end: *mut vec_t,
            entnum: c_int,
            contentmask: c_int,
        ),
    >,
    ///retrieve the contents at the given point
    pub PointContents:
        Option<unsafe extern "C" fn(point: *mut vec_t) -> c_int>,
    ///check if the point is in potential visible sight
    pub inPVS: Option<
        unsafe extern "C" fn(p1: *mut vec_t, p2: *mut vec_t) -> c_int,
    >,
    ///retrieve the BSP entity data lump
    pub BSPEntityData: Option<unsafe extern "C" fn() -> *mut c_char>,
    pub BSPModelMinsMaxsOrigin: Option<
        unsafe extern "C" fn(
            modelnum: c_int,
            angles: *mut vec_t,
            mins: *mut vec_t,
            maxs: *mut vec_t,
            origin: *mut vec_t,
        ),
    >,
    ///send a bot client command
    pub BotClientCommand: Option<
        unsafe extern "C" fn(client: c_int, command: *mut c_char),
    >,
    /// allocate from Zone
    pub GetMemory: Option<
        unsafe extern "C" fn(size: c_int) -> *mut c_void,
    >,
    /// free memory from Zone
    pub FreeMemory: Option<unsafe extern "C" fn(ptr: *mut c_void)>,
    /// available Zone memory
    pub AvailableMemory: Option<unsafe extern "C" fn() -> c_int>,
    /// allocate from hunk
    pub HunkAlloc: Option<
        unsafe extern "C" fn(size: c_int) -> *mut c_void,
    >,
    ///file system access
    pub FS_FOpenFile: Option<
        unsafe extern "C" fn(
            qpath: *const c_char,
            file: *mut fileHandle_t,
            mode: fsMode_t,
        ) -> c_int,
    >,
    pub FS_Read: Option<
        unsafe extern "C" fn(
            buffer: *mut c_void,
            len: c_int,
            f: fileHandle_t,
        ) -> c_int,
    >,
    pub FS_Write: Option<
        unsafe extern "C" fn(
            buffer: *const c_void,
            len: c_int,
            f: fileHandle_t,
        ) -> c_int,
    >,
    pub FS_FCloseFile: Option<unsafe extern "C" fn(f: fileHandle_t)>,
    pub FS_Seek: Option<
        unsafe extern "C" fn(
            f: fileHandle_t,
            offset: c_long,
            origin: c_int,
        ) -> c_int,
    >,
    ///debug visualisation stuff
    pub DebugLineCreate: Option<unsafe extern "C" fn() -> c_int>,
    pub DebugLineDelete: Option<unsafe extern "C" fn(line: c_int)>,
    pub DebugLineShow: Option<
        unsafe extern "C" fn(
            line: c_int,
            start: *mut vec_t,
            end: *mut vec_t,
            color: c_int,
        ),
    >,
    pub DebugPolygonCreate: Option<
        unsafe extern "C" fn(
            color: c_int,
            numPoints: c_int,
            points: *mut vec3_t,
        ) -> c_int,
    >,
    pub DebugPolygonDelete: Option<unsafe extern "C" fn(id: c_int)>,
}
///bot AI library exported functions
pub type botlib_import_t = botlib_import_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct aas_export_s {
    ///-----------------------------------
    /// be_aas_entity.h
    ///-----------------------------------
    pub AAS_EntityInfo: Option<
        unsafe extern "C" fn(entnum: c_int, info: *mut aas_entityinfo_s),
    >,
    ///-----------------------------------
    /// be_aas_main.h
    ///-----------------------------------
    pub AAS_Initialized: Option<unsafe extern "C" fn() -> c_int>,
    pub AAS_PresenceTypeBoundingBox: Option<
        unsafe extern "C" fn(presencetype: c_int, mins: *mut vec_t, maxs: *mut vec_t),
    >,
    pub AAS_Time: Option<unsafe extern "C" fn() -> f32>,
    ///--------------------------------------------
    /// be_aas_sample.c
    ///--------------------------------------------
    pub AAS_PointAreaNum:
        Option<unsafe extern "C" fn(point: *mut vec_t) -> c_int>,
    pub AAS_PointReachabilityAreaIndex:
        Option<unsafe extern "C" fn(point: *mut vec_t) -> c_int>,
    pub AAS_TraceAreas: Option<
        unsafe extern "C" fn(
            start: *mut vec_t,
            end: *mut vec_t,
            areas: *mut c_int,
            points: *mut vec3_t,
            maxareas: c_int,
        ) -> c_int,
    >,
    pub AAS_BBoxAreas: Option<
        unsafe extern "C" fn(
            absmins: *mut vec_t,
            absmaxs: *mut vec_t,
            areas: *mut c_int,
            maxareas: c_int,
        ) -> c_int,
    >,
    pub AAS_AreaInfo: Option<
        unsafe extern "C" fn(
            areanum: c_int,
            info: *mut aas_areainfo_s,
        ) -> c_int,
    >,
    ///--------------------------------------------
    /// be_aas_bspq3.c
    ///--------------------------------------------
    pub AAS_PointContents:
        Option<unsafe extern "C" fn(point: *mut vec_t) -> c_int>,
    pub AAS_NextBSPEntity:
        Option<unsafe extern "C" fn(ent: c_int) -> c_int>,
    pub AAS_ValueForBSPEpairKey: Option<
        unsafe extern "C" fn(
            ent: c_int,
            key: *mut c_char,
            value: *mut c_char,
            size: c_int,
        ) -> c_int,
    >,
    pub AAS_VectorForBSPEpairKey: Option<
        unsafe extern "C" fn(
            ent: c_int,
            key: *mut c_char,
            v: *mut vec_t,
        ) -> c_int,
    >,
    pub AAS_FloatForBSPEpairKey: Option<
        unsafe extern "C" fn(
            ent: c_int,
            key: *mut c_char,
            value: *mut f32,
        ) -> c_int,
    >,
    pub AAS_IntForBSPEpairKey: Option<
        unsafe extern "C" fn(
            ent: c_int,
            key: *mut c_char,
            value: *mut c_int,
        ) -> c_int,
    >,
    ///--------------------------------------------
    /// be_aas_reach.c
    ///--------------------------------------------
    pub AAS_AreaReachability:
        Option<unsafe extern "C" fn(areanum: c_int) -> c_int>,
    ///--------------------------------------------
    /// be_aas_route.c
    ///--------------------------------------------
    pub AAS_AreaTravelTimeToGoalArea: Option<
        unsafe extern "C" fn(
            areanum: c_int,
            origin: *mut vec_t,
            goalareanum: c_int,
            travelflags: c_int,
        ) -> c_int,
    >,
    pub AAS_EnableRoutingArea: Option<
        unsafe extern "C" fn(
            areanum: c_int,
            enable: c_int,
        ) -> c_int,
    >,
    pub AAS_PredictRoute: Option<
        unsafe extern "C" fn(
            route: *mut aas_predictroute_s,
            areanum: c_int,
            origin: *mut vec_t,
            goalareanum: c_int,
            travelflags: c_int,
            maxareas: c_int,
            maxtime: c_int,
            stopevent: c_int,
            stopcontents: c_int,
            stoptfl: c_int,
            stopareanum: c_int,
        ) -> c_int,
    >,
    ///--------------------------------------------
    /// be_aas_altroute.c
    ///--------------------------------------------
    pub AAS_AlternativeRouteGoals: Option<
        unsafe extern "C" fn(
            start: *mut vec_t,
            startareanum: c_int,
            goal: *mut vec_t,
            goalareanum: c_int,
            travelflags: c_int,
            altroutegoals: *mut aas_altroutegoal_s,
            maxaltroutegoals: c_int,
            type_: c_int,
        ) -> c_int,
    >,
    ///--------------------------------------------
    /// be_aas_move.c
    ///--------------------------------------------
    pub AAS_Swimming:
        Option<unsafe extern "C" fn(origin: *mut vec_t) -> c_int>,
    pub AAS_PredictClientMovement: Option<
        unsafe extern "C" fn(
            move_: *mut aas_clientmove_s,
            entnum: c_int,
            origin: *mut vec_t,
            presencetype: c_int,
            onground: c_int,
            velocity: *mut vec_t,
            cmdmove: *mut vec_t,
            cmdframes: c_int,
            maxframes: c_int,
            frametime: f32,
            stopevent: c_int,
            stopareanum: c_int,
            visualize: c_int,
        ) -> c_int,
    >,
}
pub type aas_export_t = aas_export_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct ea_export_s {
    ///ClientCommand elementary actions
    pub EA_Command: Option<
        unsafe extern "C" fn(client: c_int, command: *mut c_char),
    >,
    pub EA_Say: Option<
        unsafe extern "C" fn(client: c_int, str_: *mut c_char),
    >,
    pub EA_SayTeam: Option<
        unsafe extern "C" fn(client: c_int, str_: *mut c_char),
    >,
    pub EA_Action: Option<
        unsafe extern "C" fn(client: c_int, action: c_int),
    >,
    pub EA_Gesture: Option<unsafe extern "C" fn(client: c_int)>,
    pub EA_Talk: Option<unsafe extern "C" fn(client: c_int)>,
    pub EA_Attack: Option<unsafe extern "C" fn(client: c_int)>,
    pub EA_Use: Option<unsafe extern "C" fn(client: c_int)>,
    pub EA_Respawn: Option<unsafe extern "C" fn(client: c_int)>,
    pub EA_MoveUp: Option<unsafe extern "C" fn(client: c_int)>,
    pub EA_MoveDown: Option<unsafe extern "C" fn(client: c_int)>,
    pub EA_MoveForward: Option<unsafe extern "C" fn(client: c_int)>,
    pub EA_MoveBack: Option<unsafe extern "C" fn(client: c_int)>,
    pub EA_MoveLeft: Option<unsafe extern "C" fn(client: c_int)>,
    pub EA_MoveRight: Option<unsafe extern "C" fn(client: c_int)>,
    pub EA_Crouch: Option<unsafe extern "C" fn(client: c_int)>,
    pub EA_SelectWeapon: Option<
        unsafe extern "C" fn(client: c_int, weapon: c_int),
    >,
    pub EA_Jump: Option<unsafe extern "C" fn(client: c_int)>,
    pub EA_DelayedJump: Option<unsafe extern "C" fn(client: c_int)>,
    pub EA_Move: Option<
        unsafe extern "C" fn(client: c_int, dir: *mut vec_t, speed: f32),
    >,
    pub EA_View: Option<
        unsafe extern "C" fn(client: c_int, viewangles: *mut vec_t),
    >,
    ///send regular input to the server
    pub EA_EndRegular:
        Option<unsafe extern "C" fn(client: c_int, thinktime: f32)>,
    pub EA_GetInput: Option<
        unsafe extern "C" fn(client: c_int, thinktime: f32, input: *mut bot_input_t),
    >,
    pub EA_ResetInput: Option<unsafe extern "C" fn(client: c_int)>,
}
pub type ea_export_t = ea_export_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct ai_export_s {
    ///-----------------------------------
    /// be_ai_char.h
    ///-----------------------------------
    pub BotLoadCharacter: Option<
        unsafe extern "C" fn(charfile: *mut c_char, skill: f32) -> c_int,
    >,
    pub BotFreeCharacter: Option<unsafe extern "C" fn(character: c_int)>,
    pub Characteristic_Float: Option<
        unsafe extern "C" fn(character: c_int, index: c_int) -> f32,
    >,
    pub Characteristic_BFloat: Option<
        unsafe extern "C" fn(
            character: c_int,
            index: c_int,
            min: f32,
            max: f32,
        ) -> f32,
    >,
    pub Characteristic_Integer: Option<
        unsafe extern "C" fn(
            character: c_int,
            index: c_int,
        ) -> c_int,
    >,
    pub Characteristic_BInteger: Option<
        unsafe extern "C" fn(
            character: c_int,
            index: c_int,
            min: c_int,
            max: c_int,
        ) -> c_int,
    >,
    pub Characteristic_String: Option<
        unsafe extern "C" fn(
            character: c_int,
            index: c_int,
            buf: *mut c_char,
            size: c_int,
        ),
    >,
    ///-----------------------------------
    /// be_ai_chat.h
    ///-----------------------------------
    pub BotAllocChatState: Option<unsafe extern "C" fn() -> c_int>,
    pub BotFreeChatState: Option<unsafe extern "C" fn(handle: c_int)>,
    pub BotQueueConsoleMessage: Option<
        unsafe extern "C" fn(
            chatstate: c_int,
            type_: c_int,
            message: *mut c_char,
        ),
    >,
    pub BotRemoveConsoleMessage: Option<
        unsafe extern "C" fn(chatstate: c_int, handle: c_int),
    >,
    pub BotNextConsoleMessage: Option<
        unsafe extern "C" fn(
            chatstate: c_int,
            cm: *mut bot_consolemessage_s,
        ) -> c_int,
    >,
    pub BotNumConsoleMessages: Option<
        unsafe extern "C" fn(chatstate: c_int) -> c_int,
    >,
    pub BotInitialChat: Option<
        unsafe extern "C" fn(
            chatstate: c_int,
            type_: *mut c_char,
            mcontext: c_int,
            var0: *mut c_char,
            var1: *mut c_char,
            var2: *mut c_char,
            var3: *mut c_char,
            var4: *mut c_char,
            var5: *mut c_char,
            var6: *mut c_char,
            var7: *mut c_char,
        ),
    >,
    pub BotNumInitialChats: Option<
        unsafe extern "C" fn(
            chatstate: c_int,
            type_: *mut c_char,
        ) -> c_int,
    >,
    pub BotReplyChat: Option<
        unsafe extern "C" fn(
            chatstate: c_int,
            message: *mut c_char,
            mcontext: c_int,
            vcontext: c_int,
            var0: *mut c_char,
            var1: *mut c_char,
            var2: *mut c_char,
            var3: *mut c_char,
            var4: *mut c_char,
            var5: *mut c_char,
            var6: *mut c_char,
            var7: *mut c_char,
        ) -> c_int,
    >,
    pub BotChatLength: Option<
        unsafe extern "C" fn(chatstate: c_int) -> c_int,
    >,
    pub BotEnterChat: Option<
        unsafe extern "C" fn(
            chatstate: c_int,
            client: c_int,
            sendto: c_int,
        ),
    >,
    pub BotGetChatMessage: Option<
        unsafe extern "C" fn(
            chatstate: c_int,
            buf: *mut c_char,
            size: c_int,
        ),
    >,
    pub StringContains: Option<
        unsafe extern "C" fn(
            str1: *mut c_char,
            str2: *mut c_char,
            casesensitive: c_int,
        ) -> c_int,
    >,
    pub BotFindMatch: Option<
        unsafe extern "C" fn(
            str_: *mut c_char,
            match_: *mut bot_match_s,
            context: c_ulong,
        ) -> c_int,
    >,
    pub BotMatchVariable: Option<
        unsafe extern "C" fn(
            match_: *mut bot_match_s,
            variable: c_int,
            buf: *mut c_char,
            size: c_int,
        ),
    >,
    pub UnifyWhiteSpaces:
        Option<unsafe extern "C" fn(string: *mut c_char)>,
    pub BotReplaceSynonyms: Option<
        unsafe extern "C" fn(string: *mut c_char, context: c_ulong),
    >,
    pub BotLoadChatFile: Option<
        unsafe extern "C" fn(
            chatstate: c_int,
            chatfile: *mut c_char,
            chatname: *mut c_char,
        ) -> c_int,
    >,
    pub BotSetChatGender: Option<
        unsafe extern "C" fn(chatstate: c_int, gender: c_int),
    >,
    pub BotSetChatName: Option<
        unsafe extern "C" fn(
            chatstate: c_int,
            name: *mut c_char,
            client: c_int,
        ),
    >,
    ///-----------------------------------
    /// be_ai_goal.h
    ///-----------------------------------
    pub BotResetGoalState: Option<unsafe extern "C" fn(goalstate: c_int)>,
    pub BotResetAvoidGoals:
        Option<unsafe extern "C" fn(goalstate: c_int)>,
    pub BotRemoveFromAvoidGoals: Option<
        unsafe extern "C" fn(goalstate: c_int, number: c_int),
    >,
    pub BotPushGoal: Option<
        unsafe extern "C" fn(goalstate: c_int, goal: *mut bot_goal_s),
    >,
    pub BotPopGoal: Option<unsafe extern "C" fn(goalstate: c_int)>,
    pub BotEmptyGoalStack: Option<unsafe extern "C" fn(goalstate: c_int)>,
    pub BotDumpAvoidGoals: Option<unsafe extern "C" fn(goalstate: c_int)>,
    pub BotDumpGoalStack: Option<unsafe extern "C" fn(goalstate: c_int)>,
    pub BotGoalName: Option<
        unsafe extern "C" fn(
            number: c_int,
            name: *mut c_char,
            size: c_int,
        ),
    >,
    pub BotGetTopGoal: Option<
        unsafe extern "C" fn(
            goalstate: c_int,
            goal: *mut bot_goal_s,
        ) -> c_int,
    >,
    pub BotGetSecondGoal: Option<
        unsafe extern "C" fn(
            goalstate: c_int,
            goal: *mut bot_goal_s,
        ) -> c_int,
    >,
    pub BotChooseLTGItem: Option<
        unsafe extern "C" fn(
            goalstate: c_int,
            origin: *mut vec_t,
            inventory: *mut c_int,
            travelflags: c_int,
        ) -> c_int,
    >,
    pub BotChooseNBGItem: Option<
        unsafe extern "C" fn(
            goalstate: c_int,
            origin: *mut vec_t,
            inventory: *mut c_int,
            travelflags: c_int,
            ltg: *mut bot_goal_s,
            maxtime: f32,
        ) -> c_int,
    >,
    pub BotTouchingGoal: Option<
        unsafe extern "C" fn(origin: *mut vec_t, goal: *mut bot_goal_s) -> c_int,
    >,
    pub BotItemGoalInVisButNotVisible: Option<
        unsafe extern "C" fn(
            viewer: c_int,
            eye: *mut vec_t,
            viewangles: *mut vec_t,
            goal: *mut bot_goal_s,
        ) -> c_int,
    >,
    pub BotGetLevelItemGoal: Option<
        unsafe extern "C" fn(
            index: c_int,
            classname: *mut c_char,
            goal: *mut bot_goal_s,
        ) -> c_int,
    >,
    pub BotGetNextCampSpotGoal: Option<
        unsafe extern "C" fn(num: c_int, goal: *mut bot_goal_s) -> c_int,
    >,
    pub BotGetMapLocationGoal: Option<
        unsafe extern "C" fn(
            name: *mut c_char,
            goal: *mut bot_goal_s,
        ) -> c_int,
    >,
    pub BotAvoidGoalTime: Option<
        unsafe extern "C" fn(goalstate: c_int, number: c_int) -> f32,
    >,
    pub BotSetAvoidGoalTime: Option<
        unsafe extern "C" fn(goalstate: c_int, number: c_int, avoidtime: f32),
    >,
    pub BotInitLevelItems: Option<unsafe extern "C" fn()>,
    pub BotUpdateEntityItems: Option<unsafe extern "C" fn()>,
    pub BotLoadItemWeights: Option<
        unsafe extern "C" fn(
            goalstate: c_int,
            filename: *mut c_char,
        ) -> c_int,
    >,
    pub BotFreeItemWeights:
        Option<unsafe extern "C" fn(goalstate: c_int)>,
    pub BotInterbreedGoalFuzzyLogic: Option<
        unsafe extern "C" fn(
            parent1: c_int,
            parent2: c_int,
            child: c_int,
        ),
    >,
    pub BotSaveGoalFuzzyLogic: Option<
        unsafe extern "C" fn(goalstate: c_int, filename: *mut c_char),
    >,
    pub BotMutateGoalFuzzyLogic:
        Option<unsafe extern "C" fn(goalstate: c_int, range: f32)>,
    pub BotAllocGoalState:
        Option<unsafe extern "C" fn(client: c_int) -> c_int>,
    pub BotFreeGoalState: Option<unsafe extern "C" fn(handle: c_int)>,
    ///-----------------------------------
    /// be_ai_move.h
    ///-----------------------------------
    pub BotResetMoveState: Option<unsafe extern "C" fn(movestate: c_int)>,
    pub BotMoveToGoal: Option<
        unsafe extern "C" fn(
            result: *mut bot_moveresult_s,
            movestate: c_int,
            goal: *mut bot_goal_s,
            travelflags: c_int,
        ),
    >,
    pub BotMoveInDirection: Option<
        unsafe extern "C" fn(
            movestate: c_int,
            dir: *mut vec_t,
            speed: f32,
            type_: c_int,
        ) -> c_int,
    >,
    pub BotResetAvoidReach:
        Option<unsafe extern "C" fn(movestate: c_int)>,
    pub BotResetLastAvoidReach:
        Option<unsafe extern "C" fn(movestate: c_int)>,
    pub BotReachabilityArea: Option<
        unsafe extern "C" fn(origin: *mut vec_t, testground: c_int) -> c_int,
    >,
    pub BotMovementViewTarget: Option<
        unsafe extern "C" fn(
            movestate: c_int,
            goal: *mut bot_goal_s,
            travelflags: c_int,
            lookahead: f32,
            target: *mut vec_t,
        ) -> c_int,
    >,
    pub BotPredictVisiblePosition: Option<
        unsafe extern "C" fn(
            origin: *mut vec_t,
            areanum: c_int,
            goal: *mut bot_goal_s,
            travelflags: c_int,
            target: *mut vec_t,
        ) -> c_int,
    >,
    pub BotAllocMoveState: Option<unsafe extern "C" fn() -> c_int>,
    pub BotFreeMoveState: Option<unsafe extern "C" fn(handle: c_int)>,
    pub BotInitMoveState: Option<
        unsafe extern "C" fn(handle: c_int, initmove: *mut bot_initmove_s),
    >,
    pub BotAddAvoidSpot: Option<
        unsafe extern "C" fn(
            movestate: c_int,
            origin: *mut vec_t,
            radius: f32,
            type_: c_int,
        ),
    >,
    ///-----------------------------------
    /// be_ai_weap.h
    ///-----------------------------------
    pub BotChooseBestFightWeapon: Option<
        unsafe extern "C" fn(
            weaponstate: c_int,
            inventory: *mut c_int,
        ) -> c_int,
    >,
    pub BotGetWeaponInfo: Option<
        unsafe extern "C" fn(
            weaponstate: c_int,
            weapon: c_int,
            weaponinfo: *mut weaponinfo_s,
        ),
    >,
    pub BotLoadWeaponWeights: Option<
        unsafe extern "C" fn(
            weaponstate: c_int,
            filename: *mut c_char,
        ) -> c_int,
    >,
    pub BotAllocWeaponState: Option<unsafe extern "C" fn() -> c_int>,
    pub BotFreeWeaponState:
        Option<unsafe extern "C" fn(weaponstate: c_int)>,
    pub BotResetWeaponState:
        Option<unsafe extern "C" fn(weaponstate: c_int)>,
    ///-----------------------------------
    /// be_ai_gen.h
    ///-----------------------------------
    pub GeneticParentsAndChildSelection: Option<
        unsafe extern "C" fn(
            numranks: c_int,
            ranks: *mut f32,
            parent1: *mut c_int,
            parent2: *mut c_int,
            child: *mut c_int,
        ) -> c_int,
    >,
}
pub type ai_export_t = ai_export_s;
///bot AI library imported functions
#[repr(C)]
#[derive(Copy, Clone)]
pub struct botlib_export_s {
    ///Area Awareness System functions
    pub aas: aas_export_t,
    ///Elementary Action functions
    pub ea: ea_export_t,
    ///AI functions
    pub ai: ai_export_t,
    ///setup the bot library, returns BLERR_
    pub BotLibSetup: Option<unsafe extern "C" fn() -> c_int>,
    ///shutdown the bot library, returns BLERR_
    pub BotLibShutdown: Option<unsafe extern "C" fn() -> c_int>,
    ///sets a library variable returns BLERR_
    pub BotLibVarSet: Option<
        unsafe extern "C" fn(
            var_name: *mut c_char,
            value: *mut c_char,
        ) -> c_int,
    >,
    ///gets a library variable returns BLERR_
    pub BotLibVarGet: Option<
        unsafe extern "C" fn(
            var_name: *mut c_char,
            value: *mut c_char,
            size: c_int,
        ) -> c_int,
    >,
    ///sets a C-like define returns BLERR_
    pub PC_AddGlobalDefine: Option<
        unsafe extern "C" fn(string: *mut c_char) -> c_int,
    >,
    pub PC_LoadSourceHandle: Option<
        unsafe extern "C" fn(filename: *const c_char) -> c_int,
    >,
    pub PC_FreeSourceHandle:
        Option<unsafe extern "C" fn(handle: c_int) -> c_int>,
    pub PC_ReadTokenHandle: Option<
        unsafe extern "C" fn(
            handle: c_int,
            pc_token: *mut pc_token_t,
        ) -> c_int,
    >,
    pub PC_SourceFileAndLine: Option<
        unsafe extern "C" fn(
            handle: c_int,
            filename: *mut c_char,
            line: *mut c_int,
        ) -> c_int,
    >,
    ///start a frame in the bot library
    pub BotLibStartFrame:
        Option<unsafe extern "C" fn(time: f32) -> c_int>,
    ///load a new map in the bot library
    pub BotLibLoadMap: Option<
        unsafe extern "C" fn(mapname: *const c_char) -> c_int,
    >,
    ///entity updates
    pub BotLibUpdateEntity: Option<
        unsafe extern "C" fn(
            ent: c_int,
            state: *mut bot_entitystate_t,
        ) -> c_int,
    >,
    ///just for testing
    pub Test: Option<
        unsafe extern "C" fn(
            parm0: c_int,
            parm1: *mut c_char,
            parm2: *mut vec_t,
            parm3: *mut vec_t,
        ) -> c_int,
    >,
}
///bot AI library imported functions
pub type botlib_export_t = botlib_export_s;
