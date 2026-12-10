//! the types and constants of `game/(botlib|be_aas|be_ai_[a-z]+|be_ea).h` (under code/).
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;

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
pub const MAX_STRINGFIELD: i32 = 80;
pub const TFL_INVALID: i32 = 1;
pub const TFL_WALK: i32 = 2;
pub const TFL_CROUCH: i32 = 4;
pub const TFL_BARRIERJUMP: i32 = 8;
pub const TFL_JUMP: i32 = 16;
pub const TFL_LADDER: i32 = 32;
pub const TFL_WALKOFFLEDGE: i32 = 128;
pub const TFL_SWIM: i32 = 256;
pub const TFL_WATERJUMP: i32 = 512;
pub const TFL_TELEPORT: i32 = 1024;
pub const TFL_ELEVATOR: i32 = 2048;
pub const TFL_ROCKETJUMP: i32 = 4096;
pub const TFL_BFGJUMP: i32 = 8192;
pub const TFL_GRAPPLEHOOK: i32 = 16384;
pub const TFL_DOUBLEJUMP: i32 = 32768;
pub const TFL_RAMPJUMP: i32 = 65536;
pub const TFL_STRAFEJUMP: i32 = 131072;
pub const TFL_JUMPPAD: i32 = 262144;
pub const TFL_AIR: i32 = 524288;
pub const TFL_WATER: i32 = 1048576;
pub const TFL_SLIME: i32 = 2097152;
pub const TFL_LAVA: i32 = 4194304;
pub const TFL_DONOTENTER: i32 = 8388608;
pub const TFL_FUNCBOB: i32 = 16777216;
pub const TFL_FLIGHT: i32 = 33554432;
pub const TFL_BRIDGE: i32 = 67108864;
pub const TFL_NOTTEAM1: i32 = 134217728;
pub const TFL_NOTTEAM2: i32 = 268435456;
pub const TFL_DEFAULT: i32 = 18616254;
pub const SE_HITGROUND: i32 = 1;
pub const SE_LEAVEGROUND: i32 = 2;
pub const SE_ENTERWATER: i32 = 4;
pub const SE_ENTERSLIME: i32 = 8;
pub const SE_ENTERLAVA: i32 = 16;
pub const SE_HITGROUNDDAMAGE: i32 = 32;
pub const SE_GAP: i32 = 64;
pub const SE_TOUCHJUMPPAD: i32 = 128;
pub const SE_TOUCHTELEPORTER: i32 = 256;
pub const SE_ENTERAREA: i32 = 512;
pub const SE_HITGROUNDAREA: i32 = 1024;
pub const SE_HITBOUNDINGBOX: i32 = 2048;
pub const SE_TOUCHCLUSTERPORTAL: i32 = 4096;
pub const ALTROUTEGOAL_ALL: i32 = 1;
pub const ALTROUTEGOAL_CLUSTERPORTALS: i32 = 2;
pub const ALTROUTEGOAL_VIEWPORTALS: i32 = 4;
pub const RSE_NONE: i32 = 0;
pub const RSE_NOROUTE: i32 = 1;
pub const RSE_USETRAVELTYPE: i32 = 2;
pub const RSE_ENTERCONTENTS: i32 = 4;
pub const RSE_ENTERAREA: i32 = 8;
pub const MAX_MESSAGE_SIZE: i32 = 256;
pub const MAX_CHATTYPE_NAME: i32 = 32;
pub const MAX_MATCHVARIABLES: i32 = 8;
pub const CHAT_GENDERLESS: i32 = 0;
pub const CHAT_GENDERFEMALE: i32 = 1;
pub const CHAT_GENDERMALE: i32 = 2;
pub const CHAT_ALL: i32 = 0;
pub const CHAT_TEAM: i32 = 1;
pub const CHAT_TELL: i32 = 2;
pub const MAX_AVOIDGOALS: i32 = 256;
pub const MAX_GOALSTACK: i32 = 8;
pub const GFL_NONE: i32 = 0;
pub const GFL_ITEM: i32 = 1;
pub const GFL_ROAM: i32 = 2;
pub const GFL_DROPPED: i32 = 4;
pub const MOVE_WALK: i32 = 1;
pub const MOVE_CROUCH: i32 = 2;
pub const MOVE_JUMP: i32 = 4;
pub const MOVE_GRAPPLE: i32 = 8;
pub const MOVE_ROCKETJUMP: i32 = 16;
pub const MOVE_BFGJUMP: i32 = 32;
pub const MFL_BARRIERJUMP: i32 = 1;
pub const MFL_ONGROUND: i32 = 2;
pub const MFL_SWIMMING: i32 = 4;
pub const MFL_AGAINSTLADDER: i32 = 8;
pub const MFL_WATERJUMP: i32 = 16;
pub const MFL_TELEPORTED: i32 = 32;
pub const MFL_GRAPPLEPULL: i32 = 64;
pub const MFL_ACTIVEGRAPPLE: i32 = 128;
pub const MFL_GRAPPLERESET: i32 = 256;
pub const MFL_WALK: i32 = 512;
pub const MOVERESULT_MOVEMENTVIEW: i32 = 1;
pub const MOVERESULT_SWIMVIEW: i32 = 2;
pub const MOVERESULT_WAITING: i32 = 4;
pub const MOVERESULT_MOVEMENTVIEWSET: i32 = 8;
pub const MOVERESULT_MOVEMENTWEAPON: i32 = 16;
pub const MOVERESULT_ONTOPOFOBSTACLE: i32 = 32;
pub const MOVERESULT_ONTOPOF_FUNCBOB: i32 = 64;
pub const MOVERESULT_ONTOPOF_ELEVATOR: i32 = 128;
pub const MOVERESULT_BLOCKEDBYAVOIDSPOT: i32 = 256;
pub const MAX_AVOIDREACH: i32 = 1;
pub const MAX_AVOIDSPOTS: i32 = 32;
pub const AVOID_CLEAR: i32 = 0;
pub const AVOID_ALWAYS: i32 = 1;
pub const AVOID_DONTBLOCK: i32 = 2;
pub const RESULTTYPE_ELEVATORUP: i32 = 1;
pub const RESULTTYPE_WAITFORFUNCBOBBING: i32 = 2;
pub const RESULTTYPE_BADGRAPPLEPATH: i32 = 4;
pub const RESULTTYPE_INSOLIDAREA: i32 = 8;
pub const PFL_WINDOWDAMAGE: i32 = 1;
pub const PFL_RETURN: i32 = 2;
pub const WFL_FIRERELEASED: i32 = 1;
pub const DAMAGETYPE_IMPACT: i32 = 1;
pub const DAMAGETYPE_RADIAL: i32 = 2;
pub const DAMAGETYPE_VISIBLE: i32 = 4;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct bot_input_s {
    pub thinktime: f32,
    pub dir: vec3_t,
    pub speed: f32,
    pub viewangles: vec3_t,
    pub actionflags: ::core::ffi::c_int,
    pub weapon: ::core::ffi::c_int,
}
pub type bot_input_t = bot_input_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct bsp_surface_s {
    pub name: [::core::ffi::c_char; 16usize],
    pub flags: ::core::ffi::c_int,
    pub value: ::core::ffi::c_int,
}
pub type bsp_surface_t = bsp_surface_s;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct bsp_trace_s {
    pub allsolid: qboolean,
    pub startsolid: qboolean,
    pub fraction: f32,
    pub endpos: vec3_t,
    pub plane: cplane_t,
    pub exp_dist: f32,
    pub sidenum: ::core::ffi::c_int,
    pub surface: bsp_surface_t,
    pub contents: ::core::ffi::c_int,
    pub ent: ::core::ffi::c_int,
}
impl Default for bsp_trace_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type bsp_trace_t = bsp_trace_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct bot_entitystate_s {
    pub type_: ::core::ffi::c_int,
    pub flags: ::core::ffi::c_int,
    pub origin: vec3_t,
    pub angles: vec3_t,
    pub old_origin: vec3_t,
    pub mins: vec3_t,
    pub maxs: vec3_t,
    pub groundent: ::core::ffi::c_int,
    pub solid: ::core::ffi::c_int,
    pub modelindex: ::core::ffi::c_int,
    pub modelindex2: ::core::ffi::c_int,
    pub frame: ::core::ffi::c_int,
    pub event: ::core::ffi::c_int,
    pub eventParm: ::core::ffi::c_int,
    pub powerups: ::core::ffi::c_int,
    pub weapon: ::core::ffi::c_int,
    pub legsAnim: ::core::ffi::c_int,
    pub torsoAnim: ::core::ffi::c_int,
}
pub type bot_entitystate_t = bot_entitystate_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct botlib_import_s {
    pub Print: ::core::option::Option<
        unsafe extern "C-unwind" fn(type_: ::core::ffi::c_int, fmt: *mut ::core::ffi::c_char, ...),
    >,
    pub Trace: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            trace: *mut bsp_trace_t,
            start: *mut vec_t,
            mins: *mut vec_t,
            maxs: *mut vec_t,
            end: *mut vec_t,
            passent: ::core::ffi::c_int,
            contentmask: ::core::ffi::c_int,
        ),
    >,
    pub EntityTrace: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            trace: *mut bsp_trace_t,
            start: *mut vec_t,
            mins: *mut vec_t,
            maxs: *mut vec_t,
            end: *mut vec_t,
            entnum: ::core::ffi::c_int,
            contentmask: ::core::ffi::c_int,
        ),
    >,
    pub PointContents: ::core::option::Option<unsafe extern "C-unwind" fn(point: *mut vec_t) -> ::core::ffi::c_int>,
    pub inPVS:
        ::core::option::Option<unsafe extern "C-unwind" fn(p1: *mut vec_t, p2: *mut vec_t) -> ::core::ffi::c_int>,
    pub BSPEntityData: ::core::option::Option<unsafe extern "C-unwind" fn() -> *mut ::core::ffi::c_char>,
    pub BSPModelMinsMaxsOrigin: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            modelnum: ::core::ffi::c_int,
            angles: *mut vec_t,
            mins: *mut vec_t,
            maxs: *mut vec_t,
            origin: *mut vec_t,
        ),
    >,
    pub BotClientCommand: ::core::option::Option<
        unsafe extern "C-unwind" fn(client: ::core::ffi::c_int, command: *mut ::core::ffi::c_char),
    >,
    pub GetMemory:
        ::core::option::Option<unsafe extern "C-unwind" fn(size: ::core::ffi::c_int) -> *mut ::core::ffi::c_void>,
    pub FreeMemory: ::core::option::Option<unsafe extern "C-unwind" fn(ptr: *mut ::core::ffi::c_void)>,
    pub AvailableMemory: ::core::option::Option<unsafe extern "C-unwind" fn() -> ::core::ffi::c_int>,
    pub HunkAlloc:
        ::core::option::Option<unsafe extern "C-unwind" fn(size: ::core::ffi::c_int) -> *mut ::core::ffi::c_void>,
    pub FS_FOpenFile: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            qpath: *const ::core::ffi::c_char,
            file: *mut fileHandle_t,
            mode: fsMode_t,
        ) -> ::core::ffi::c_int,
    >,
    pub FS_Read: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            buffer: *mut ::core::ffi::c_void,
            len: ::core::ffi::c_int,
            f: fileHandle_t,
        ) -> ::core::ffi::c_int,
    >,
    pub FS_Write: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            buffer: *const ::core::ffi::c_void,
            len: ::core::ffi::c_int,
            f: fileHandle_t,
        ) -> ::core::ffi::c_int,
    >,
    pub FS_FCloseFile: ::core::option::Option<unsafe extern "C-unwind" fn(f: fileHandle_t)>,
    pub FS_Seek: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            f: fileHandle_t,
            offset: ::core::ffi::c_long,
            origin: ::core::ffi::c_int,
        ) -> ::core::ffi::c_int,
    >,
    pub DebugLineCreate: ::core::option::Option<unsafe extern "C-unwind" fn() -> ::core::ffi::c_int>,
    pub DebugLineDelete: ::core::option::Option<unsafe extern "C-unwind" fn(line: ::core::ffi::c_int)>,
    pub DebugLineShow: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            line: ::core::ffi::c_int,
            start: *mut vec_t,
            end: *mut vec_t,
            color: ::core::ffi::c_int,
        ),
    >,
    pub DebugPolygonCreate: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            color: ::core::ffi::c_int,
            numPoints: ::core::ffi::c_int,
            points: *mut vec3_t,
        ) -> ::core::ffi::c_int,
    >,
    pub DebugPolygonDelete: ::core::option::Option<unsafe extern "C-unwind" fn(id: ::core::ffi::c_int)>,
}
pub type botlib_import_t = botlib_import_s;
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct aas_export_s {
    pub AAS_EntityInfo:
        ::core::option::Option<unsafe extern "C-unwind" fn(entnum: ::core::ffi::c_int, info: *mut aas_entityinfo_s)>,
    pub AAS_Initialized: ::core::option::Option<unsafe extern "C-unwind" fn() -> ::core::ffi::c_int>,
    pub AAS_PresenceTypeBoundingBox: ::core::option::Option<
        unsafe extern "C-unwind" fn(presencetype: ::core::ffi::c_int, mins: *mut vec_t, maxs: *mut vec_t),
    >,
    pub AAS_Time: ::core::option::Option<unsafe extern "C-unwind" fn() -> f32>,
    pub AAS_PointAreaNum: ::core::option::Option<unsafe extern "C-unwind" fn(point: *mut vec_t) -> ::core::ffi::c_int>,
    pub AAS_PointReachabilityAreaIndex:
        ::core::option::Option<unsafe extern "C-unwind" fn(point: *mut vec_t) -> ::core::ffi::c_int>,
    pub AAS_TraceAreas: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            start: *mut vec_t,
            end: *mut vec_t,
            areas: *mut ::core::ffi::c_int,
            points: *mut vec3_t,
            maxareas: ::core::ffi::c_int,
        ) -> ::core::ffi::c_int,
    >,
    pub AAS_BBoxAreas: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            absmins: *mut vec_t,
            absmaxs: *mut vec_t,
            areas: *mut ::core::ffi::c_int,
            maxareas: ::core::ffi::c_int,
        ) -> ::core::ffi::c_int,
    >,
    pub AAS_AreaInfo: ::core::option::Option<
        unsafe extern "C-unwind" fn(areanum: ::core::ffi::c_int, info: *mut aas_areainfo_s) -> ::core::ffi::c_int,
    >,
    pub AAS_PointContents: ::core::option::Option<unsafe extern "C-unwind" fn(point: *mut vec_t) -> ::core::ffi::c_int>,
    pub AAS_NextBSPEntity:
        ::core::option::Option<unsafe extern "C-unwind" fn(ent: ::core::ffi::c_int) -> ::core::ffi::c_int>,
    pub AAS_ValueForBSPEpairKey: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            ent: ::core::ffi::c_int,
            key: *mut ::core::ffi::c_char,
            value: *mut ::core::ffi::c_char,
            size: ::core::ffi::c_int,
        ) -> ::core::ffi::c_int,
    >,
    pub AAS_VectorForBSPEpairKey: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            ent: ::core::ffi::c_int,
            key: *mut ::core::ffi::c_char,
            v: *mut vec_t,
        ) -> ::core::ffi::c_int,
    >,
    pub AAS_FloatForBSPEpairKey: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            ent: ::core::ffi::c_int,
            key: *mut ::core::ffi::c_char,
            value: *mut f32,
        ) -> ::core::ffi::c_int,
    >,
    pub AAS_IntForBSPEpairKey: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            ent: ::core::ffi::c_int,
            key: *mut ::core::ffi::c_char,
            value: *mut ::core::ffi::c_int,
        ) -> ::core::ffi::c_int,
    >,
    pub AAS_AreaReachability:
        ::core::option::Option<unsafe extern "C-unwind" fn(areanum: ::core::ffi::c_int) -> ::core::ffi::c_int>,
    pub AAS_AreaTravelTimeToGoalArea: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            areanum: ::core::ffi::c_int,
            origin: *mut vec_t,
            goalareanum: ::core::ffi::c_int,
            travelflags: ::core::ffi::c_int,
        ) -> ::core::ffi::c_int,
    >,
    pub AAS_EnableRoutingArea: ::core::option::Option<
        unsafe extern "C-unwind" fn(areanum: ::core::ffi::c_int, enable: ::core::ffi::c_int) -> ::core::ffi::c_int,
    >,
    pub AAS_PredictRoute: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            route: *mut aas_predictroute_s,
            areanum: ::core::ffi::c_int,
            origin: *mut vec_t,
            goalareanum: ::core::ffi::c_int,
            travelflags: ::core::ffi::c_int,
            maxareas: ::core::ffi::c_int,
            maxtime: ::core::ffi::c_int,
            stopevent: ::core::ffi::c_int,
            stopcontents: ::core::ffi::c_int,
            stoptfl: ::core::ffi::c_int,
            stopareanum: ::core::ffi::c_int,
        ) -> ::core::ffi::c_int,
    >,
    pub AAS_AlternativeRouteGoals: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            start: *mut vec_t,
            startareanum: ::core::ffi::c_int,
            goal: *mut vec_t,
            goalareanum: ::core::ffi::c_int,
            travelflags: ::core::ffi::c_int,
            altroutegoals: *mut aas_altroutegoal_s,
            maxaltroutegoals: ::core::ffi::c_int,
            type_: ::core::ffi::c_int,
        ) -> ::core::ffi::c_int,
    >,
    pub AAS_Swimming: ::core::option::Option<unsafe extern "C-unwind" fn(origin: *mut vec_t) -> ::core::ffi::c_int>,
    pub AAS_PredictClientMovement: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            move_: *mut aas_clientmove_s,
            entnum: ::core::ffi::c_int,
            origin: *mut vec_t,
            presencetype: ::core::ffi::c_int,
            onground: ::core::ffi::c_int,
            velocity: *mut vec_t,
            cmdmove: *mut vec_t,
            cmdframes: ::core::ffi::c_int,
            maxframes: ::core::ffi::c_int,
            frametime: f32,
            stopevent: ::core::ffi::c_int,
            stopareanum: ::core::ffi::c_int,
            visualize: ::core::ffi::c_int,
        ) -> ::core::ffi::c_int,
    >,
}
pub type aas_export_t = aas_export_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct ea_export_s {
    pub EA_Command: ::core::option::Option<
        unsafe extern "C-unwind" fn(client: ::core::ffi::c_int, command: *mut ::core::ffi::c_char),
    >,
    pub EA_Say:
        ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int, str_: *mut ::core::ffi::c_char)>,
    pub EA_SayTeam:
        ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int, str_: *mut ::core::ffi::c_char)>,
    pub EA_Action:
        ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int, action: ::core::ffi::c_int)>,
    pub EA_Gesture: ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int)>,
    pub EA_Talk: ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int)>,
    pub EA_Attack: ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int)>,
    pub EA_Use: ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int)>,
    pub EA_Respawn: ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int)>,
    pub EA_MoveUp: ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int)>,
    pub EA_MoveDown: ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int)>,
    pub EA_MoveForward: ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int)>,
    pub EA_MoveBack: ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int)>,
    pub EA_MoveLeft: ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int)>,
    pub EA_MoveRight: ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int)>,
    pub EA_Crouch: ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int)>,
    pub EA_SelectWeapon:
        ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int, weapon: ::core::ffi::c_int)>,
    pub EA_Jump: ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int)>,
    pub EA_DelayedJump: ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int)>,
    pub EA_Move:
        ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int, dir: *mut vec_t, speed: f32)>,
    pub EA_View:
        ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int, viewangles: *mut vec_t)>,
    pub EA_EndRegular: ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int, thinktime: f32)>,
    pub EA_GetInput: ::core::option::Option<
        unsafe extern "C-unwind" fn(client: ::core::ffi::c_int, thinktime: f32, input: *mut bot_input_t),
    >,
    pub EA_ResetInput: ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int)>,
}
pub type ea_export_t = ea_export_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct ai_export_s {
    pub BotLoadCharacter: ::core::option::Option<
        unsafe extern "C-unwind" fn(charfile: *mut ::core::ffi::c_char, skill: f32) -> ::core::ffi::c_int,
    >,
    pub BotFreeCharacter: ::core::option::Option<unsafe extern "C-unwind" fn(character: ::core::ffi::c_int)>,
    pub Characteristic_Float: ::core::option::Option<
        unsafe extern "C-unwind" fn(character: ::core::ffi::c_int, index: ::core::ffi::c_int) -> f32,
    >,
    pub Characteristic_BFloat: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            character: ::core::ffi::c_int,
            index: ::core::ffi::c_int,
            min: f32,
            max: f32,
        ) -> f32,
    >,
    pub Characteristic_Integer: ::core::option::Option<
        unsafe extern "C-unwind" fn(character: ::core::ffi::c_int, index: ::core::ffi::c_int) -> ::core::ffi::c_int,
    >,
    pub Characteristic_BInteger: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            character: ::core::ffi::c_int,
            index: ::core::ffi::c_int,
            min: ::core::ffi::c_int,
            max: ::core::ffi::c_int,
        ) -> ::core::ffi::c_int,
    >,
    pub Characteristic_String: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            character: ::core::ffi::c_int,
            index: ::core::ffi::c_int,
            buf: *mut ::core::ffi::c_char,
            size: ::core::ffi::c_int,
        ),
    >,
    pub BotAllocChatState: ::core::option::Option<unsafe extern "C-unwind" fn() -> ::core::ffi::c_int>,
    pub BotFreeChatState: ::core::option::Option<unsafe extern "C-unwind" fn(handle: ::core::ffi::c_int)>,
    pub BotQueueConsoleMessage: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            chatstate: ::core::ffi::c_int,
            type_: ::core::ffi::c_int,
            message: *mut ::core::ffi::c_char,
        ),
    >,
    pub BotRemoveConsoleMessage:
        ::core::option::Option<unsafe extern "C-unwind" fn(chatstate: ::core::ffi::c_int, handle: ::core::ffi::c_int)>,
    pub BotNextConsoleMessage: ::core::option::Option<
        unsafe extern "C-unwind" fn(chatstate: ::core::ffi::c_int, cm: *mut bot_consolemessage_s) -> ::core::ffi::c_int,
    >,
    pub BotNumConsoleMessages:
        ::core::option::Option<unsafe extern "C-unwind" fn(chatstate: ::core::ffi::c_int) -> ::core::ffi::c_int>,
    pub BotInitialChat: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            chatstate: ::core::ffi::c_int,
            type_: *mut ::core::ffi::c_char,
            mcontext: ::core::ffi::c_int,
            var0: *mut ::core::ffi::c_char,
            var1: *mut ::core::ffi::c_char,
            var2: *mut ::core::ffi::c_char,
            var3: *mut ::core::ffi::c_char,
            var4: *mut ::core::ffi::c_char,
            var5: *mut ::core::ffi::c_char,
            var6: *mut ::core::ffi::c_char,
            var7: *mut ::core::ffi::c_char,
        ),
    >,
    pub BotNumInitialChats: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            chatstate: ::core::ffi::c_int,
            type_: *mut ::core::ffi::c_char,
        ) -> ::core::ffi::c_int,
    >,
    pub BotReplyChat: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            chatstate: ::core::ffi::c_int,
            message: *mut ::core::ffi::c_char,
            mcontext: ::core::ffi::c_int,
            vcontext: ::core::ffi::c_int,
            var0: *mut ::core::ffi::c_char,
            var1: *mut ::core::ffi::c_char,
            var2: *mut ::core::ffi::c_char,
            var3: *mut ::core::ffi::c_char,
            var4: *mut ::core::ffi::c_char,
            var5: *mut ::core::ffi::c_char,
            var6: *mut ::core::ffi::c_char,
            var7: *mut ::core::ffi::c_char,
        ) -> ::core::ffi::c_int,
    >,
    pub BotChatLength:
        ::core::option::Option<unsafe extern "C-unwind" fn(chatstate: ::core::ffi::c_int) -> ::core::ffi::c_int>,
    pub BotEnterChat: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            chatstate: ::core::ffi::c_int,
            client: ::core::ffi::c_int,
            sendto: ::core::ffi::c_int,
        ),
    >,
    pub BotGetChatMessage: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            chatstate: ::core::ffi::c_int,
            buf: *mut ::core::ffi::c_char,
            size: ::core::ffi::c_int,
        ),
    >,
    pub StringContains: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            str1: *mut ::core::ffi::c_char,
            str2: *mut ::core::ffi::c_char,
            casesensitive: ::core::ffi::c_int,
        ) -> ::core::ffi::c_int,
    >,
    pub BotFindMatch: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            str_: *mut ::core::ffi::c_char,
            match_: *mut bot_match_s,
            context: ::core::ffi::c_ulong,
        ) -> ::core::ffi::c_int,
    >,
    pub BotMatchVariable: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            match_: *mut bot_match_s,
            variable: ::core::ffi::c_int,
            buf: *mut ::core::ffi::c_char,
            size: ::core::ffi::c_int,
        ),
    >,
    pub UnifyWhiteSpaces: ::core::option::Option<unsafe extern "C-unwind" fn(string: *mut ::core::ffi::c_char)>,
    pub BotReplaceSynonyms: ::core::option::Option<
        unsafe extern "C-unwind" fn(string: *mut ::core::ffi::c_char, context: ::core::ffi::c_ulong),
    >,
    pub BotLoadChatFile: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            chatstate: ::core::ffi::c_int,
            chatfile: *mut ::core::ffi::c_char,
            chatname: *mut ::core::ffi::c_char,
        ) -> ::core::ffi::c_int,
    >,
    pub BotSetChatGender:
        ::core::option::Option<unsafe extern "C-unwind" fn(chatstate: ::core::ffi::c_int, gender: ::core::ffi::c_int)>,
    pub BotSetChatName: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            chatstate: ::core::ffi::c_int,
            name: *mut ::core::ffi::c_char,
            client: ::core::ffi::c_int,
        ),
    >,
    pub BotResetGoalState: ::core::option::Option<unsafe extern "C-unwind" fn(goalstate: ::core::ffi::c_int)>,
    pub BotResetAvoidGoals: ::core::option::Option<unsafe extern "C-unwind" fn(goalstate: ::core::ffi::c_int)>,
    pub BotRemoveFromAvoidGoals:
        ::core::option::Option<unsafe extern "C-unwind" fn(goalstate: ::core::ffi::c_int, number: ::core::ffi::c_int)>,
    pub BotPushGoal:
        ::core::option::Option<unsafe extern "C-unwind" fn(goalstate: ::core::ffi::c_int, goal: *mut bot_goal_s)>,
    pub BotPopGoal: ::core::option::Option<unsafe extern "C-unwind" fn(goalstate: ::core::ffi::c_int)>,
    pub BotEmptyGoalStack: ::core::option::Option<unsafe extern "C-unwind" fn(goalstate: ::core::ffi::c_int)>,
    pub BotDumpAvoidGoals: ::core::option::Option<unsafe extern "C-unwind" fn(goalstate: ::core::ffi::c_int)>,
    pub BotDumpGoalStack: ::core::option::Option<unsafe extern "C-unwind" fn(goalstate: ::core::ffi::c_int)>,
    pub BotGoalName: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            number: ::core::ffi::c_int,
            name: *mut ::core::ffi::c_char,
            size: ::core::ffi::c_int,
        ),
    >,
    pub BotGetTopGoal: ::core::option::Option<
        unsafe extern "C-unwind" fn(goalstate: ::core::ffi::c_int, goal: *mut bot_goal_s) -> ::core::ffi::c_int,
    >,
    pub BotGetSecondGoal: ::core::option::Option<
        unsafe extern "C-unwind" fn(goalstate: ::core::ffi::c_int, goal: *mut bot_goal_s) -> ::core::ffi::c_int,
    >,
    pub BotChooseLTGItem: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            goalstate: ::core::ffi::c_int,
            origin: *mut vec_t,
            inventory: *mut ::core::ffi::c_int,
            travelflags: ::core::ffi::c_int,
        ) -> ::core::ffi::c_int,
    >,
    pub BotChooseNBGItem: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            goalstate: ::core::ffi::c_int,
            origin: *mut vec_t,
            inventory: *mut ::core::ffi::c_int,
            travelflags: ::core::ffi::c_int,
            ltg: *mut bot_goal_s,
            maxtime: f32,
        ) -> ::core::ffi::c_int,
    >,
    pub BotTouchingGoal: ::core::option::Option<
        unsafe extern "C-unwind" fn(origin: *mut vec_t, goal: *mut bot_goal_s) -> ::core::ffi::c_int,
    >,
    pub BotItemGoalInVisButNotVisible: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            viewer: ::core::ffi::c_int,
            eye: *mut vec_t,
            viewangles: *mut vec_t,
            goal: *mut bot_goal_s,
        ) -> ::core::ffi::c_int,
    >,
    pub BotGetLevelItemGoal: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            index: ::core::ffi::c_int,
            classname: *mut ::core::ffi::c_char,
            goal: *mut bot_goal_s,
        ) -> ::core::ffi::c_int,
    >,
    pub BotGetNextCampSpotGoal: ::core::option::Option<
        unsafe extern "C-unwind" fn(num: ::core::ffi::c_int, goal: *mut bot_goal_s) -> ::core::ffi::c_int,
    >,
    pub BotGetMapLocationGoal: ::core::option::Option<
        unsafe extern "C-unwind" fn(name: *mut ::core::ffi::c_char, goal: *mut bot_goal_s) -> ::core::ffi::c_int,
    >,
    pub BotAvoidGoalTime: ::core::option::Option<
        unsafe extern "C-unwind" fn(goalstate: ::core::ffi::c_int, number: ::core::ffi::c_int) -> f32,
    >,
    pub BotSetAvoidGoalTime: ::core::option::Option<
        unsafe extern "C-unwind" fn(goalstate: ::core::ffi::c_int, number: ::core::ffi::c_int, avoidtime: f32),
    >,
    pub BotInitLevelItems: ::core::option::Option<unsafe extern "C-unwind" fn()>,
    pub BotUpdateEntityItems: ::core::option::Option<unsafe extern "C-unwind" fn()>,
    pub BotLoadItemWeights: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            goalstate: ::core::ffi::c_int,
            filename: *mut ::core::ffi::c_char,
        ) -> ::core::ffi::c_int,
    >,
    pub BotFreeItemWeights: ::core::option::Option<unsafe extern "C-unwind" fn(goalstate: ::core::ffi::c_int)>,
    pub BotInterbreedGoalFuzzyLogic: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            parent1: ::core::ffi::c_int,
            parent2: ::core::ffi::c_int,
            child: ::core::ffi::c_int,
        ),
    >,
    pub BotSaveGoalFuzzyLogic: ::core::option::Option<
        unsafe extern "C-unwind" fn(goalstate: ::core::ffi::c_int, filename: *mut ::core::ffi::c_char),
    >,
    pub BotMutateGoalFuzzyLogic:
        ::core::option::Option<unsafe extern "C-unwind" fn(goalstate: ::core::ffi::c_int, range: f32)>,
    pub BotAllocGoalState:
        ::core::option::Option<unsafe extern "C-unwind" fn(client: ::core::ffi::c_int) -> ::core::ffi::c_int>,
    pub BotFreeGoalState: ::core::option::Option<unsafe extern "C-unwind" fn(handle: ::core::ffi::c_int)>,
    pub BotResetMoveState: ::core::option::Option<unsafe extern "C-unwind" fn(movestate: ::core::ffi::c_int)>,
    pub BotMoveToGoal: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            result: *mut bot_moveresult_s,
            movestate: ::core::ffi::c_int,
            goal: *mut bot_goal_s,
            travelflags: ::core::ffi::c_int,
        ),
    >,
    pub BotMoveInDirection: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            movestate: ::core::ffi::c_int,
            dir: *mut vec_t,
            speed: f32,
            type_: ::core::ffi::c_int,
        ) -> ::core::ffi::c_int,
    >,
    pub BotResetAvoidReach: ::core::option::Option<unsafe extern "C-unwind" fn(movestate: ::core::ffi::c_int)>,
    pub BotResetLastAvoidReach: ::core::option::Option<unsafe extern "C-unwind" fn(movestate: ::core::ffi::c_int)>,
    pub BotReachabilityArea: ::core::option::Option<
        unsafe extern "C-unwind" fn(origin: *mut vec_t, testground: ::core::ffi::c_int) -> ::core::ffi::c_int,
    >,
    pub BotMovementViewTarget: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            movestate: ::core::ffi::c_int,
            goal: *mut bot_goal_s,
            travelflags: ::core::ffi::c_int,
            lookahead: f32,
            target: *mut vec_t,
        ) -> ::core::ffi::c_int,
    >,
    pub BotPredictVisiblePosition: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            origin: *mut vec_t,
            areanum: ::core::ffi::c_int,
            goal: *mut bot_goal_s,
            travelflags: ::core::ffi::c_int,
            target: *mut vec_t,
        ) -> ::core::ffi::c_int,
    >,
    pub BotAllocMoveState: ::core::option::Option<unsafe extern "C-unwind" fn() -> ::core::ffi::c_int>,
    pub BotFreeMoveState: ::core::option::Option<unsafe extern "C-unwind" fn(handle: ::core::ffi::c_int)>,
    pub BotInitMoveState:
        ::core::option::Option<unsafe extern "C-unwind" fn(handle: ::core::ffi::c_int, initmove: *mut bot_initmove_s)>,
    pub BotAddAvoidSpot: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            movestate: ::core::ffi::c_int,
            origin: *mut vec_t,
            radius: f32,
            type_: ::core::ffi::c_int,
        ),
    >,
    pub BotChooseBestFightWeapon: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            weaponstate: ::core::ffi::c_int,
            inventory: *mut ::core::ffi::c_int,
        ) -> ::core::ffi::c_int,
    >,
    pub BotGetWeaponInfo: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            weaponstate: ::core::ffi::c_int,
            weapon: ::core::ffi::c_int,
            weaponinfo: *mut weaponinfo_s,
        ),
    >,
    pub BotLoadWeaponWeights: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            weaponstate: ::core::ffi::c_int,
            filename: *mut ::core::ffi::c_char,
        ) -> ::core::ffi::c_int,
    >,
    pub BotAllocWeaponState: ::core::option::Option<unsafe extern "C-unwind" fn() -> ::core::ffi::c_int>,
    pub BotFreeWeaponState: ::core::option::Option<unsafe extern "C-unwind" fn(weaponstate: ::core::ffi::c_int)>,
    pub BotResetWeaponState: ::core::option::Option<unsafe extern "C-unwind" fn(weaponstate: ::core::ffi::c_int)>,
    pub GeneticParentsAndChildSelection: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            numranks: ::core::ffi::c_int,
            ranks: *mut f32,
            parent1: *mut ::core::ffi::c_int,
            parent2: *mut ::core::ffi::c_int,
            child: *mut ::core::ffi::c_int,
        ) -> ::core::ffi::c_int,
    >,
}
pub type ai_export_t = ai_export_s;
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct botlib_export_s {
    pub aas: aas_export_t,
    pub ea: ea_export_t,
    pub ai: ai_export_t,
    pub BotLibSetup: ::core::option::Option<unsafe extern "C-unwind" fn() -> ::core::ffi::c_int>,
    pub BotLibShutdown: ::core::option::Option<unsafe extern "C-unwind" fn() -> ::core::ffi::c_int>,
    pub BotLibVarSet: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            var_name: *mut ::core::ffi::c_char,
            value: *mut ::core::ffi::c_char,
        ) -> ::core::ffi::c_int,
    >,
    pub BotLibVarGet: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            var_name: *mut ::core::ffi::c_char,
            value: *mut ::core::ffi::c_char,
            size: ::core::ffi::c_int,
        ) -> ::core::ffi::c_int,
    >,
    pub PC_AddGlobalDefine:
        ::core::option::Option<unsafe extern "C-unwind" fn(string: *mut ::core::ffi::c_char) -> ::core::ffi::c_int>,
    pub PC_LoadSourceHandle:
        ::core::option::Option<unsafe extern "C-unwind" fn(filename: *const ::core::ffi::c_char) -> ::core::ffi::c_int>,
    pub PC_FreeSourceHandle:
        ::core::option::Option<unsafe extern "C-unwind" fn(handle: ::core::ffi::c_int) -> ::core::ffi::c_int>,
    pub PC_ReadTokenHandle: ::core::option::Option<
        unsafe extern "C-unwind" fn(handle: ::core::ffi::c_int, pc_token: *mut pc_token_t) -> ::core::ffi::c_int,
    >,
    pub PC_SourceFileAndLine: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            handle: ::core::ffi::c_int,
            filename: *mut ::core::ffi::c_char,
            line: *mut ::core::ffi::c_int,
        ) -> ::core::ffi::c_int,
    >,
    pub BotLibStartFrame: ::core::option::Option<unsafe extern "C-unwind" fn(time: f32) -> ::core::ffi::c_int>,
    pub BotLibLoadMap:
        ::core::option::Option<unsafe extern "C-unwind" fn(mapname: *const ::core::ffi::c_char) -> ::core::ffi::c_int>,
    pub BotLibUpdateEntity: ::core::option::Option<
        unsafe extern "C-unwind" fn(ent: ::core::ffi::c_int, state: *mut bot_entitystate_t) -> ::core::ffi::c_int,
    >,
    pub Test: ::core::option::Option<
        unsafe extern "C-unwind" fn(
            parm0: ::core::ffi::c_int,
            parm1: *mut ::core::ffi::c_char,
            parm2: *mut vec_t,
            parm3: *mut vec_t,
        ) -> ::core::ffi::c_int,
    >,
}
pub type botlib_export_t = botlib_export_s;
pub const SOLID_NOT: solid_t = 0;
pub const SOLID_TRIGGER: solid_t = 1;
pub const SOLID_BBOX: solid_t = 2;
pub const SOLID_BSP: solid_t = 3;
pub type solid_t = ::core::ffi::c_uint;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct aas_trace_s {
    pub startsolid: qboolean,
    pub fraction: f32,
    pub endpos: vec3_t,
    pub ent: ::core::ffi::c_int,
    pub lastarea: ::core::ffi::c_int,
    pub area: ::core::ffi::c_int,
    pub planenum: ::core::ffi::c_int,
}
impl Default for aas_trace_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type aas_trace_t = aas_trace_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct aas_entityinfo_s {
    pub valid: ::core::ffi::c_int,
    pub type_: ::core::ffi::c_int,
    pub flags: ::core::ffi::c_int,
    pub ltime: f32,
    pub update_time: f32,
    pub number: ::core::ffi::c_int,
    pub origin: vec3_t,
    pub angles: vec3_t,
    pub old_origin: vec3_t,
    pub lastvisorigin: vec3_t,
    pub mins: vec3_t,
    pub maxs: vec3_t,
    pub groundent: ::core::ffi::c_int,
    pub solid: ::core::ffi::c_int,
    pub modelindex: ::core::ffi::c_int,
    pub modelindex2: ::core::ffi::c_int,
    pub frame: ::core::ffi::c_int,
    pub event: ::core::ffi::c_int,
    pub eventParm: ::core::ffi::c_int,
    pub powerups: ::core::ffi::c_int,
    pub weapon: ::core::ffi::c_int,
    pub legsAnim: ::core::ffi::c_int,
    pub torsoAnim: ::core::ffi::c_int,
}
pub type aas_entityinfo_t = aas_entityinfo_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct aas_areainfo_s {
    pub contents: ::core::ffi::c_int,
    pub flags: ::core::ffi::c_int,
    pub presencetype: ::core::ffi::c_int,
    pub cluster: ::core::ffi::c_int,
    pub mins: vec3_t,
    pub maxs: vec3_t,
    pub center: vec3_t,
}
pub type aas_areainfo_t = aas_areainfo_s;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct aas_clientmove_s {
    pub endpos: vec3_t,
    pub endarea: ::core::ffi::c_int,
    pub velocity: vec3_t,
    pub trace: aas_trace_t,
    pub presencetype: ::core::ffi::c_int,
    pub stopevent: ::core::ffi::c_int,
    pub endcontents: ::core::ffi::c_int,
    pub time: f32,
    pub frames: ::core::ffi::c_int,
}
impl Default for aas_clientmove_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type aas_clientmove_t = aas_clientmove_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct aas_altroutegoal_s {
    pub origin: vec3_t,
    pub areanum: ::core::ffi::c_int,
    pub starttraveltime: ::core::ffi::c_ushort,
    pub goaltraveltime: ::core::ffi::c_ushort,
    pub extratraveltime: ::core::ffi::c_ushort,
}
pub type aas_altroutegoal_t = aas_altroutegoal_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct aas_predictroute_s {
    pub endpos: vec3_t,
    pub endarea: ::core::ffi::c_int,
    pub stopevent: ::core::ffi::c_int,
    pub endcontents: ::core::ffi::c_int,
    pub endtravelflags: ::core::ffi::c_int,
    pub numareas: ::core::ffi::c_int,
    pub time: ::core::ffi::c_int,
}
pub type aas_predictroute_t = aas_predictroute_s;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct bot_consolemessage_s {
    pub handle: ::core::ffi::c_int,
    pub time: f32,
    pub type_: ::core::ffi::c_int,
    pub message: [::core::ffi::c_char; 256usize],
    pub prev: *mut bot_consolemessage_s,
    pub next: *mut bot_consolemessage_s,
}
impl Default for bot_consolemessage_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type bot_consolemessage_t = bot_consolemessage_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct bot_matchvariable_s {
    pub offset: ::core::ffi::c_char,
    pub length: ::core::ffi::c_int,
}
pub type bot_matchvariable_t = bot_matchvariable_s;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct bot_match_s {
    pub string: [::core::ffi::c_char; 256usize],
    pub type_: ::core::ffi::c_int,
    pub subtype: ::core::ffi::c_int,
    pub variables: [bot_matchvariable_t; 8usize],
}
impl Default for bot_match_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type bot_match_t = bot_match_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct bot_goal_s {
    pub origin: vec3_t,
    pub areanum: ::core::ffi::c_int,
    pub mins: vec3_t,
    pub maxs: vec3_t,
    pub entitynum: ::core::ffi::c_int,
    pub number: ::core::ffi::c_int,
    pub flags: ::core::ffi::c_int,
    pub iteminfo: ::core::ffi::c_int,
}
pub type bot_goal_t = bot_goal_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct bot_initmove_s {
    pub origin: vec3_t,
    pub velocity: vec3_t,
    pub viewoffset: vec3_t,
    pub entitynum: ::core::ffi::c_int,
    pub client: ::core::ffi::c_int,
    pub thinktime: f32,
    pub presencetype: ::core::ffi::c_int,
    pub viewangles: vec3_t,
    pub or_moveflags: ::core::ffi::c_int,
}
pub type bot_initmove_t = bot_initmove_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct bot_moveresult_s {
    pub failure: ::core::ffi::c_int,
    pub type_: ::core::ffi::c_int,
    pub blocked: ::core::ffi::c_int,
    pub blockentity: ::core::ffi::c_int,
    pub traveltype: ::core::ffi::c_int,
    pub flags: ::core::ffi::c_int,
    pub weapon: ::core::ffi::c_int,
    pub movedir: vec3_t,
    pub ideal_viewangles: vec3_t,
}
pub type bot_moveresult_t = bot_moveresult_s;
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct bot_avoidspot_s {
    pub origin: vec3_t,
    pub radius: f32,
    pub type_: ::core::ffi::c_int,
}
pub type bot_avoidspot_t = bot_avoidspot_s;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct projectileinfo_s {
    pub name: [::core::ffi::c_char; 80usize],
    pub model: [::core::ffi::c_char; 80usize],
    pub flags: ::core::ffi::c_int,
    pub gravity: f32,
    pub damage: ::core::ffi::c_int,
    pub radius: f32,
    pub visdamage: ::core::ffi::c_int,
    pub damagetype: ::core::ffi::c_int,
    pub healthinc: ::core::ffi::c_int,
    pub push: f32,
    pub detonation: f32,
    pub bounce: f32,
    pub bouncefric: f32,
    pub bouncestop: f32,
}
impl Default for projectileinfo_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type projectileinfo_t = projectileinfo_s;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct weaponinfo_s {
    pub valid: ::core::ffi::c_int,
    pub number: ::core::ffi::c_int,
    pub name: [::core::ffi::c_char; 80usize],
    pub model: [::core::ffi::c_char; 80usize],
    pub level: ::core::ffi::c_int,
    pub weaponindex: ::core::ffi::c_int,
    pub flags: ::core::ffi::c_int,
    pub projectile: [::core::ffi::c_char; 80usize],
    pub numprojectiles: ::core::ffi::c_int,
    pub hspread: f32,
    pub vspread: f32,
    pub speed: f32,
    pub acceleration: f32,
    pub recoil: vec3_t,
    pub offset: vec3_t,
    pub angleoffset: vec3_t,
    pub extrazvelocity: f32,
    pub ammoamount: ::core::ffi::c_int,
    pub ammoindex: ::core::ffi::c_int,
    pub activate: f32,
    pub reload: f32,
    pub spinup: f32,
    pub spindown: f32,
    pub proj: projectileinfo_t,
}
impl Default for weaponinfo_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type weaponinfo_t = weaponinfo_s;
