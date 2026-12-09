//! g_syscalls.c: the game module's side of the engine interface. The
//! engine hands dllEntry its variadic `intptr_t syscall(intptr_t, ...)`
//! (VM_DllSyscall in code/qcommon/vm.c), and every trap_ function passes
//! its call number and arguments through it.
//!
//! Each argument goes out as an `intptr_t`: ints sign-extended, pointers
//! as they are, floats as their bits (PASSFLOAT). The C passes ints as
//! ints to the variadic, which leaves the upper half of the register
//! unspecified; the engine reads only the low 32 bits of those, so the two
//! agree. A float result comes back as its bits in the low 32 bits.
//!
//! Found in the C:
//! - trap_BotMutateGoalFuzzyLogic passes its float `range` to the variadic
//!   syscall without PASSFLOAT: the C promotes it to a double (passed in an
//!   SSE register) where the engine reads an intptr_t (VMF(2)), which is
//!   undefined (on x86-64 the engine reads whatever is in the integer
//!   register; the 1.32 QVM passes the float's bits). The port passes
//!   PASSFLOAT(range), as every other float argument; the oracle's
//!   ub-patch 12 makes the C do the same. (The botlib does not use the
//!   value.)
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

type Syscall = unsafe extern "C" fn(arg: isize, ...) -> isize;

/// The C starts this at (intptr_t)-1, so a trap before dllEntry jumps to
/// address -1; here it aborts.
static mut syscallptr_: Option<Syscall> = None;

#[inline(always)]
unsafe fn syscall_fn() -> Syscall {
    match syscallptr_ {
        Some(f) => f,
        None => std::process::abort(),
    }
}

macro_rules! syscall {
    ($($a:expr),+ $(,)?) => { syscall_fn()($($a),+) };
}

#[no_mangle]
pub unsafe extern "C" fn dllEntry(syscallptr: Option<Syscall>) {
    syscallptr_ = syscallptr;
}

#[no_mangle]
pub extern "C" fn PASSFLOAT(x: f32) -> c_int {
    let floatTemp: f32 = x;
    floatTemp.to_bits() as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_Printf(fmt: *const c_char) {
    syscall!(G_PRINT as isize, fmt as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Error(fmt: *const c_char) {
    syscall!(G_ERROR as isize, fmt as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Milliseconds() -> c_int {
    syscall!(G_MILLISECONDS as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_Argc() -> c_int {
    syscall!(G_ARGC as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_Argv(n: c_int, buffer: *mut c_char, bufferLength: c_int) {
    syscall!(G_ARGV as isize, n as isize, buffer as isize, bufferLength as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_FS_FOpenFile(qpath: *const c_char, f: *mut fileHandle_t, mode: fsMode_t) -> c_int {
    syscall!(G_FS_FOPEN_FILE as isize, qpath as isize, f as isize, mode as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_FS_Read(buffer: *mut c_void, len: c_int, f: fileHandle_t) {
    syscall!(G_FS_READ as isize, buffer as isize, len as isize, f as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_FS_Write(buffer: *const c_void, len: c_int, f: fileHandle_t) {
    syscall!(G_FS_WRITE as isize, buffer as isize, len as isize, f as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_FS_FCloseFile(f: fileHandle_t) {
    syscall!(G_FS_FCLOSE_FILE as isize, f as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_FS_GetFileList(path: *const c_char, extension: *const c_char, listbuf: *mut c_char, bufsize: c_int) -> c_int {
    syscall!(G_FS_GETFILELIST as isize, path as isize, extension as isize, listbuf as isize, bufsize as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_FS_Seek(f: fileHandle_t, offset: c_long, origin: c_int) -> c_int {
    syscall!(G_FS_SEEK as isize, f as isize, offset as isize, origin as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_SendConsoleCommand(exec_when: c_int, text: *const c_char) {
    syscall!(G_SEND_CONSOLE_COMMAND as isize, exec_when as isize, text as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Cvar_Register(cvar: *mut vmCvar_t, var_name: *const c_char, value: *const c_char, flags: c_int) {
    syscall!(G_CVAR_REGISTER as isize, cvar as isize, var_name as isize, value as isize, flags as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Cvar_Update(cvar: *mut vmCvar_t) {
    syscall!(G_CVAR_UPDATE as isize, cvar as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Cvar_Set(var_name: *const c_char, value: *const c_char) {
    syscall!(G_CVAR_SET as isize, var_name as isize, value as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Cvar_VariableIntegerValue(var_name: *const c_char) -> c_int {
    syscall!(G_CVAR_VARIABLE_INTEGER_VALUE as isize, var_name as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_Cvar_VariableStringBuffer(var_name: *const c_char, buffer: *mut c_char, bufsize: c_int) {
    syscall!(G_CVAR_VARIABLE_STRING_BUFFER as isize, var_name as isize, buffer as isize, bufsize as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_LocateGameData(gEnts: *mut gentity_t, numGEntities: c_int, sizeofGEntity_t: c_int, clients: *mut playerState_t, sizeofGClient: c_int) {
    syscall!(G_LOCATE_GAME_DATA as isize, gEnts as isize, numGEntities as isize, sizeofGEntity_t as isize, clients as isize, sizeofGClient as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_DropClient(clientNum: c_int, reason: *const c_char) {
    syscall!(G_DROP_CLIENT as isize, clientNum as isize, reason as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_SendServerCommand(clientNum: c_int, text: *const c_char) {
    syscall!(G_SEND_SERVER_COMMAND as isize, clientNum as isize, text as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_SetConfigstring(num: c_int, string: *const c_char) {
    syscall!(G_SET_CONFIGSTRING as isize, num as isize, string as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_GetConfigstring(num: c_int, buffer: *mut c_char, bufferSize: c_int) {
    syscall!(G_GET_CONFIGSTRING as isize, num as isize, buffer as isize, bufferSize as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_GetUserinfo(num: c_int, buffer: *mut c_char, bufferSize: c_int) {
    syscall!(G_GET_USERINFO as isize, num as isize, buffer as isize, bufferSize as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_SetUserinfo(num: c_int, buffer: *const c_char) {
    syscall!(G_SET_USERINFO as isize, num as isize, buffer as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_GetServerinfo(buffer: *mut c_char, bufferSize: c_int) {
    syscall!(G_GET_SERVERINFO as isize, buffer as isize, bufferSize as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_SetBrushModel(ent: *mut gentity_t, name: *const c_char) {
    syscall!(G_SET_BRUSH_MODEL as isize, ent as isize, name as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Trace(results: *mut trace_t, start: *const vec_t, mins: *const vec_t, maxs: *const vec_t, end: *const vec_t, passEntityNum: c_int, contentmask: c_int) {
    syscall!(G_TRACE as isize, results as isize, start as isize, mins as isize, maxs as isize, end as isize, passEntityNum as isize, contentmask as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_PointContents(point: *const vec_t, passEntityNum: c_int) -> c_int {
    syscall!(G_POINT_CONTENTS as isize, point as isize, passEntityNum as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_InPVS(p1: *const vec_t, p2: *const vec_t) -> qboolean {
    syscall!(G_IN_PVS as isize, p1 as isize, p2 as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_InPVSIgnorePortals(p1: *const vec_t, p2: *const vec_t) -> qboolean {
    syscall!(G_IN_PVS_IGNORE_PORTALS as isize, p1 as isize, p2 as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_AdjustAreaPortalState(ent: *mut gentity_t, open: qboolean) {
    syscall!(G_ADJUST_AREA_PORTAL_STATE as isize, ent as isize, open as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_AreasConnected(area1: c_int, area2: c_int) -> qboolean {
    syscall!(G_AREAS_CONNECTED as isize, area1 as isize, area2 as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_LinkEntity(ent: *mut gentity_t) {
    syscall!(G_LINKENTITY as isize, ent as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_UnlinkEntity(ent: *mut gentity_t) {
    syscall!(G_UNLINKENTITY as isize, ent as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EntitiesInBox(mins: *const vec_t, maxs: *const vec_t, list: *mut c_int, maxcount: c_int) -> c_int {
    syscall!(G_ENTITIES_IN_BOX as isize, mins as isize, maxs as isize, list as isize, maxcount as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_EntityContact(mins: *const vec_t, maxs: *const vec_t, ent: *const gentity_t) -> qboolean {
    syscall!(G_ENTITY_CONTACT as isize, mins as isize, maxs as isize, ent as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotAllocateClient() -> c_int {
    syscall!(G_BOT_ALLOCATE_CLIENT as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotFreeClient(clientNum: c_int) {
    syscall!(G_BOT_FREE_CLIENT as isize, clientNum as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_GetUsercmd(clientNum: c_int, cmd: *mut usercmd_t) {
    syscall!(G_GET_USERCMD as isize, clientNum as isize, cmd as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_GetEntityToken(buffer: *mut c_char, bufferSize: c_int) -> qboolean {
    syscall!(G_GET_ENTITY_TOKEN as isize, buffer as isize, bufferSize as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_DebugPolygonCreate(color: c_int, numPoints: c_int, points: *mut vec3_t) -> c_int {
    syscall!(G_DEBUG_POLYGON_CREATE as isize, color as isize, numPoints as isize, points as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_DebugPolygonDelete(id: c_int) {
    syscall!(G_DEBUG_POLYGON_DELETE as isize, id as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_SnapVector(v: *mut f32) {
    syscall!(G_SNAPVECTOR as isize, v as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotLibSetup() -> c_int {
    syscall!(BOTLIB_SETUP as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotLibShutdown() -> c_int {
    syscall!(BOTLIB_SHUTDOWN as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotLibVarSet(var_name: *mut c_char, value: *mut c_char) -> c_int {
    syscall!(BOTLIB_LIBVAR_SET as isize, var_name as isize, value as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotLibVarGet(var_name: *mut c_char, value: *mut c_char, size: c_int) -> c_int {
    syscall!(BOTLIB_LIBVAR_GET as isize, var_name as isize, value as isize, size as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotLibDefine(string: *mut c_char) -> c_int {
    syscall!(BOTLIB_PC_ADD_GLOBAL_DEFINE as isize, string as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotLibStartFrame(time: f32) -> c_int {
    syscall!(BOTLIB_START_FRAME as isize, PASSFLOAT(time) as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotLibLoadMap(mapname: *const c_char) -> c_int {
    syscall!(BOTLIB_LOAD_MAP as isize, mapname as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotLibUpdateEntity(ent: c_int, bue: *mut c_void) -> c_int {
    syscall!(BOTLIB_UPDATENTITY as isize, ent as isize, bue as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotLibTest(parm0: c_int, parm1: *mut c_char, parm2: *mut vec_t, parm3: *mut vec_t) -> c_int {
    syscall!(BOTLIB_TEST as isize, parm0 as isize, parm1 as isize, parm2 as isize, parm3 as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotGetSnapshotEntity(clientNum: c_int, sequence: c_int) -> c_int {
    syscall!(BOTLIB_GET_SNAPSHOT_ENTITY as isize, clientNum as isize, sequence as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotGetServerCommand(clientNum: c_int, message: *mut c_char, size: c_int) -> c_int {
    syscall!(BOTLIB_GET_CONSOLE_MESSAGE as isize, clientNum as isize, message as isize, size as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotUserCommand(clientNum: c_int, ucmd: *mut usercmd_t) {
    syscall!(BOTLIB_USER_COMMAND as isize, clientNum as isize, ucmd as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_EntityInfo(entnum: c_int, info: *mut c_void) {
    syscall!(BOTLIB_AAS_ENTITY_INFO as isize, entnum as isize, info as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_Initialized() -> c_int {
    syscall!(BOTLIB_AAS_INITIALIZED as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_PresenceTypeBoundingBox(presencetype: c_int, mins: *mut vec_t, maxs: *mut vec_t) {
    syscall!(BOTLIB_AAS_PRESENCE_TYPE_BOUNDING_BOX as isize, presencetype as isize, mins as isize, maxs as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_Time() -> f32 {
    let temp: c_int = syscall!(BOTLIB_AAS_TIME as isize) as c_int;
    f32::from_bits(temp as u32)
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_PointAreaNum(point: *mut vec_t) -> c_int {
    syscall!(BOTLIB_AAS_POINT_AREA_NUM as isize, point as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_PointReachabilityAreaIndex(point: *mut vec_t) -> c_int {
    syscall!(BOTLIB_AAS_POINT_REACHABILITY_AREA_INDEX as isize, point as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_TraceAreas(start: *mut vec_t, end: *mut vec_t, areas: *mut c_int, points: *mut vec3_t, maxareas: c_int) -> c_int {
    syscall!(BOTLIB_AAS_TRACE_AREAS as isize, start as isize, end as isize, areas as isize, points as isize, maxareas as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_BBoxAreas(absmins: *mut vec_t, absmaxs: *mut vec_t, areas: *mut c_int, maxareas: c_int) -> c_int {
    syscall!(BOTLIB_AAS_BBOX_AREAS as isize, absmins as isize, absmaxs as isize, areas as isize, maxareas as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_AreaInfo(areanum: c_int, info: *mut c_void) -> c_int {
    syscall!(BOTLIB_AAS_AREA_INFO as isize, areanum as isize, info as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_PointContents(point: *mut vec_t) -> c_int {
    syscall!(BOTLIB_AAS_POINT_CONTENTS as isize, point as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_NextBSPEntity(ent: c_int) -> c_int {
    syscall!(BOTLIB_AAS_NEXT_BSP_ENTITY as isize, ent as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_ValueForBSPEpairKey(ent: c_int, key: *mut c_char, value: *mut c_char, size: c_int) -> c_int {
    syscall!(BOTLIB_AAS_VALUE_FOR_BSP_EPAIR_KEY as isize, ent as isize, key as isize, value as isize, size as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_VectorForBSPEpairKey(ent: c_int, key: *mut c_char, v: *mut vec_t) -> c_int {
    syscall!(BOTLIB_AAS_VECTOR_FOR_BSP_EPAIR_KEY as isize, ent as isize, key as isize, v as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_FloatForBSPEpairKey(ent: c_int, key: *mut c_char, value: *mut f32) -> c_int {
    syscall!(BOTLIB_AAS_FLOAT_FOR_BSP_EPAIR_KEY as isize, ent as isize, key as isize, value as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_IntForBSPEpairKey(ent: c_int, key: *mut c_char, value: *mut c_int) -> c_int {
    syscall!(BOTLIB_AAS_INT_FOR_BSP_EPAIR_KEY as isize, ent as isize, key as isize, value as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_AreaReachability(areanum: c_int) -> c_int {
    syscall!(BOTLIB_AAS_AREA_REACHABILITY as isize, areanum as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_AreaTravelTimeToGoalArea(areanum: c_int, origin: *mut vec_t, goalareanum: c_int, travelflags: c_int) -> c_int {
    syscall!(BOTLIB_AAS_AREA_TRAVEL_TIME_TO_GOAL_AREA as isize, areanum as isize, origin as isize, goalareanum as isize, travelflags as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_EnableRoutingArea(areanum: c_int, enable: c_int) -> c_int {
    syscall!(BOTLIB_AAS_ENABLE_ROUTING_AREA as isize, areanum as isize, enable as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_PredictRoute(route: *mut c_void, areanum: c_int, origin: *mut vec_t, goalareanum: c_int, travelflags: c_int, maxareas: c_int, maxtime: c_int, stopevent: c_int, stopcontents: c_int, stoptfl: c_int, stopareanum: c_int) -> c_int {
    syscall!(BOTLIB_AAS_PREDICT_ROUTE as isize, route as isize, areanum as isize, origin as isize, goalareanum as isize, travelflags as isize, maxareas as isize, maxtime as isize, stopevent as isize, stopcontents as isize, stoptfl as isize, stopareanum as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_AlternativeRouteGoals(start: *mut vec_t, startareanum: c_int, goal: *mut vec_t, goalareanum: c_int, travelflags: c_int, altroutegoals: *mut c_void, maxaltroutegoals: c_int, type_: c_int) -> c_int {
    syscall!(BOTLIB_AAS_ALTERNATIVE_ROUTE_GOAL as isize, start as isize, startareanum as isize, goal as isize, goalareanum as isize, travelflags as isize, altroutegoals as isize, maxaltroutegoals as isize, type_ as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_Swimming(origin: *mut vec_t) -> c_int {
    syscall!(BOTLIB_AAS_SWIMMING as isize, origin as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_AAS_PredictClientMovement(move_: *mut c_void, entnum: c_int, origin: *mut vec_t, presencetype: c_int, onground: c_int, velocity: *mut vec_t, cmdmove: *mut vec_t, cmdframes: c_int, maxframes: c_int, frametime: f32, stopevent: c_int, stopareanum: c_int, visualize: c_int) -> c_int {
    syscall!(BOTLIB_AAS_PREDICT_CLIENT_MOVEMENT as isize, move_ as isize, entnum as isize, origin as isize, presencetype as isize, onground as isize, velocity as isize, cmdmove as isize, cmdframes as isize, maxframes as isize, PASSFLOAT(frametime) as isize, stopevent as isize, stopareanum as isize, visualize as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_Say(client: c_int, str_: *mut c_char) {
    syscall!(BOTLIB_EA_SAY as isize, client as isize, str_ as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_SayTeam(client: c_int, str_: *mut c_char) {
    syscall!(BOTLIB_EA_SAY_TEAM as isize, client as isize, str_ as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_Command(client: c_int, command: *mut c_char) {
    syscall!(BOTLIB_EA_COMMAND as isize, client as isize, command as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_Action(client: c_int, action: c_int) {
    syscall!(BOTLIB_EA_ACTION as isize, client as isize, action as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_Gesture(client: c_int) {
    syscall!(BOTLIB_EA_GESTURE as isize, client as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_Talk(client: c_int) {
    syscall!(BOTLIB_EA_TALK as isize, client as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_Attack(client: c_int) {
    syscall!(BOTLIB_EA_ATTACK as isize, client as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_Use(client: c_int) {
    syscall!(BOTLIB_EA_USE as isize, client as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_Respawn(client: c_int) {
    syscall!(BOTLIB_EA_RESPAWN as isize, client as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_Crouch(client: c_int) {
    syscall!(BOTLIB_EA_CROUCH as isize, client as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_MoveUp(client: c_int) {
    syscall!(BOTLIB_EA_MOVE_UP as isize, client as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_MoveDown(client: c_int) {
    syscall!(BOTLIB_EA_MOVE_DOWN as isize, client as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_MoveForward(client: c_int) {
    syscall!(BOTLIB_EA_MOVE_FORWARD as isize, client as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_MoveBack(client: c_int) {
    syscall!(BOTLIB_EA_MOVE_BACK as isize, client as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_MoveLeft(client: c_int) {
    syscall!(BOTLIB_EA_MOVE_LEFT as isize, client as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_MoveRight(client: c_int) {
    syscall!(BOTLIB_EA_MOVE_RIGHT as isize, client as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_SelectWeapon(client: c_int, weapon: c_int) {
    syscall!(BOTLIB_EA_SELECT_WEAPON as isize, client as isize, weapon as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_Jump(client: c_int) {
    syscall!(BOTLIB_EA_JUMP as isize, client as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_DelayedJump(client: c_int) {
    syscall!(BOTLIB_EA_DELAYED_JUMP as isize, client as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_Move(client: c_int, dir: *mut vec_t, speed: f32) {
    syscall!(BOTLIB_EA_MOVE as isize, client as isize, dir as isize, PASSFLOAT(speed) as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_View(client: c_int, viewangles: *mut vec_t) {
    syscall!(BOTLIB_EA_VIEW as isize, client as isize, viewangles as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_EndRegular(client: c_int, thinktime: f32) {
    syscall!(BOTLIB_EA_END_REGULAR as isize, client as isize, PASSFLOAT(thinktime) as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_GetInput(client: c_int, thinktime: f32, input: *mut c_void) {
    syscall!(BOTLIB_EA_GET_INPUT as isize, client as isize, PASSFLOAT(thinktime) as isize, input as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EA_ResetInput(client: c_int) {
    syscall!(BOTLIB_EA_RESET_INPUT as isize, client as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotLoadCharacter(charfile: *mut c_char, skill: f32) -> c_int {
    syscall!(BOTLIB_AI_LOAD_CHARACTER as isize, charfile as isize, PASSFLOAT(skill) as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotFreeCharacter(character: c_int) {
    syscall!(BOTLIB_AI_FREE_CHARACTER as isize, character as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Characteristic_Float(character: c_int, index: c_int) -> f32 {
    let temp: c_int = syscall!(BOTLIB_AI_CHARACTERISTIC_FLOAT as isize, character as isize, index as isize) as c_int;
    f32::from_bits(temp as u32)
}

#[no_mangle]
pub unsafe extern "C" fn trap_Characteristic_BFloat(character: c_int, index: c_int, min: f32, max: f32) -> f32 {
    let temp: c_int = syscall!(BOTLIB_AI_CHARACTERISTIC_BFLOAT as isize, character as isize, index as isize, PASSFLOAT(min) as isize, PASSFLOAT(max) as isize) as c_int;
    f32::from_bits(temp as u32)
}

#[no_mangle]
pub unsafe extern "C" fn trap_Characteristic_Integer(character: c_int, index: c_int) -> c_int {
    syscall!(BOTLIB_AI_CHARACTERISTIC_INTEGER as isize, character as isize, index as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_Characteristic_BInteger(character: c_int, index: c_int, min: c_int, max: c_int) -> c_int {
    syscall!(BOTLIB_AI_CHARACTERISTIC_BINTEGER as isize, character as isize, index as isize, min as isize, max as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_Characteristic_String(character: c_int, index: c_int, buf: *mut c_char, size: c_int) {
    syscall!(BOTLIB_AI_CHARACTERISTIC_STRING as isize, character as isize, index as isize, buf as isize, size as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotAllocChatState() -> c_int {
    syscall!(BOTLIB_AI_ALLOC_CHAT_STATE as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotFreeChatState(handle: c_int) {
    syscall!(BOTLIB_AI_FREE_CHAT_STATE as isize, handle as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotQueueConsoleMessage(chatstate: c_int, type_: c_int, message: *mut c_char) {
    syscall!(BOTLIB_AI_QUEUE_CONSOLE_MESSAGE as isize, chatstate as isize, type_ as isize, message as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotRemoveConsoleMessage(chatstate: c_int, handle: c_int) {
    syscall!(BOTLIB_AI_REMOVE_CONSOLE_MESSAGE as isize, chatstate as isize, handle as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotNextConsoleMessage(chatstate: c_int, cm: *mut c_void) -> c_int {
    syscall!(BOTLIB_AI_NEXT_CONSOLE_MESSAGE as isize, chatstate as isize, cm as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotNumConsoleMessages(chatstate: c_int) -> c_int {
    syscall!(BOTLIB_AI_NUM_CONSOLE_MESSAGE as isize, chatstate as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotInitialChat(chatstate: c_int, type_: *mut c_char, mcontext: c_int, var0: *mut c_char, var1: *mut c_char, var2: *mut c_char, var3: *mut c_char, var4: *mut c_char, var5: *mut c_char, var6: *mut c_char, var7: *mut c_char) {
    syscall!(BOTLIB_AI_INITIAL_CHAT as isize, chatstate as isize, type_ as isize, mcontext as isize, var0 as isize, var1 as isize, var2 as isize, var3 as isize, var4 as isize, var5 as isize, var6 as isize, var7 as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotNumInitialChats(chatstate: c_int, type_: *mut c_char) -> c_int {
    syscall!(BOTLIB_AI_NUM_INITIAL_CHATS as isize, chatstate as isize, type_ as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotReplyChat(chatstate: c_int, message: *mut c_char, mcontext: c_int, vcontext: c_int, var0: *mut c_char, var1: *mut c_char, var2: *mut c_char, var3: *mut c_char, var4: *mut c_char, var5: *mut c_char, var6: *mut c_char, var7: *mut c_char) -> c_int {
    syscall!(BOTLIB_AI_REPLY_CHAT as isize, chatstate as isize, message as isize, mcontext as isize, vcontext as isize, var0 as isize, var1 as isize, var2 as isize, var3 as isize, var4 as isize, var5 as isize, var6 as isize, var7 as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotChatLength(chatstate: c_int) -> c_int {
    syscall!(BOTLIB_AI_CHAT_LENGTH as isize, chatstate as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotEnterChat(chatstate: c_int, client: c_int, sendto: c_int) {
    syscall!(BOTLIB_AI_ENTER_CHAT as isize, chatstate as isize, client as isize, sendto as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotGetChatMessage(chatstate: c_int, buf: *mut c_char, size: c_int) {
    syscall!(BOTLIB_AI_GET_CHAT_MESSAGE as isize, chatstate as isize, buf as isize, size as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_StringContains(str1: *mut c_char, str2: *mut c_char, casesensitive: c_int) -> c_int {
    syscall!(BOTLIB_AI_STRING_CONTAINS as isize, str1 as isize, str2 as isize, casesensitive as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotFindMatch(str_: *mut c_char, match_: *mut c_void, context: c_ulong) -> c_int {
    syscall!(BOTLIB_AI_FIND_MATCH as isize, str_ as isize, match_ as isize, context as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotMatchVariable(match_: *mut c_void, variable: c_int, buf: *mut c_char, size: c_int) {
    syscall!(BOTLIB_AI_MATCH_VARIABLE as isize, match_ as isize, variable as isize, buf as isize, size as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_UnifyWhiteSpaces(string: *mut c_char) {
    syscall!(BOTLIB_AI_UNIFY_WHITE_SPACES as isize, string as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotReplaceSynonyms(string: *mut c_char, context: c_ulong) {
    syscall!(BOTLIB_AI_REPLACE_SYNONYMS as isize, string as isize, context as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotLoadChatFile(chatstate: c_int, chatfile: *mut c_char, chatname: *mut c_char) -> c_int {
    syscall!(BOTLIB_AI_LOAD_CHAT_FILE as isize, chatstate as isize, chatfile as isize, chatname as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotSetChatGender(chatstate: c_int, gender: c_int) {
    syscall!(BOTLIB_AI_SET_CHAT_GENDER as isize, chatstate as isize, gender as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotSetChatName(chatstate: c_int, name: *mut c_char, client: c_int) {
    syscall!(BOTLIB_AI_SET_CHAT_NAME as isize, chatstate as isize, name as isize, client as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotResetGoalState(goalstate: c_int) {
    syscall!(BOTLIB_AI_RESET_GOAL_STATE as isize, goalstate as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotResetAvoidGoals(goalstate: c_int) {
    syscall!(BOTLIB_AI_RESET_AVOID_GOALS as isize, goalstate as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotRemoveFromAvoidGoals(goalstate: c_int, number: c_int) {
    syscall!(BOTLIB_AI_REMOVE_FROM_AVOID_GOALS as isize, goalstate as isize, number as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotPushGoal(goalstate: c_int, goal: *mut c_void) {
    syscall!(BOTLIB_AI_PUSH_GOAL as isize, goalstate as isize, goal as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotPopGoal(goalstate: c_int) {
    syscall!(BOTLIB_AI_POP_GOAL as isize, goalstate as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotEmptyGoalStack(goalstate: c_int) {
    syscall!(BOTLIB_AI_EMPTY_GOAL_STACK as isize, goalstate as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotDumpAvoidGoals(goalstate: c_int) {
    syscall!(BOTLIB_AI_DUMP_AVOID_GOALS as isize, goalstate as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotDumpGoalStack(goalstate: c_int) {
    syscall!(BOTLIB_AI_DUMP_GOAL_STACK as isize, goalstate as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotGoalName(number: c_int, name: *mut c_char, size: c_int) {
    syscall!(BOTLIB_AI_GOAL_NAME as isize, number as isize, name as isize, size as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotGetTopGoal(goalstate: c_int, goal: *mut c_void) -> c_int {
    syscall!(BOTLIB_AI_GET_TOP_GOAL as isize, goalstate as isize, goal as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotGetSecondGoal(goalstate: c_int, goal: *mut c_void) -> c_int {
    syscall!(BOTLIB_AI_GET_SECOND_GOAL as isize, goalstate as isize, goal as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotChooseLTGItem(goalstate: c_int, origin: *mut vec_t, inventory: *mut c_int, travelflags: c_int) -> c_int {
    syscall!(BOTLIB_AI_CHOOSE_LTG_ITEM as isize, goalstate as isize, origin as isize, inventory as isize, travelflags as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotChooseNBGItem(goalstate: c_int, origin: *mut vec_t, inventory: *mut c_int, travelflags: c_int, ltg: *mut c_void, maxtime: f32) -> c_int {
    syscall!(BOTLIB_AI_CHOOSE_NBG_ITEM as isize, goalstate as isize, origin as isize, inventory as isize, travelflags as isize, ltg as isize, PASSFLOAT(maxtime) as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotTouchingGoal(origin: *mut vec_t, goal: *mut c_void) -> c_int {
    syscall!(BOTLIB_AI_TOUCHING_GOAL as isize, origin as isize, goal as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotItemGoalInVisButNotVisible(viewer: c_int, eye: *mut vec_t, viewangles: *mut vec_t, goal: *mut c_void) -> c_int {
    syscall!(BOTLIB_AI_ITEM_GOAL_IN_VIS_BUT_NOT_VISIBLE as isize, viewer as isize, eye as isize, viewangles as isize, goal as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotGetLevelItemGoal(index: c_int, classname: *mut c_char, goal: *mut c_void) -> c_int {
    syscall!(BOTLIB_AI_GET_LEVEL_ITEM_GOAL as isize, index as isize, classname as isize, goal as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotGetNextCampSpotGoal(num: c_int, goal: *mut c_void) -> c_int {
    syscall!(BOTLIB_AI_GET_NEXT_CAMP_SPOT_GOAL as isize, num as isize, goal as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotGetMapLocationGoal(name: *mut c_char, goal: *mut c_void) -> c_int {
    syscall!(BOTLIB_AI_GET_MAP_LOCATION_GOAL as isize, name as isize, goal as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotAvoidGoalTime(goalstate: c_int, number: c_int) -> f32 {
    let temp: c_int = syscall!(BOTLIB_AI_AVOID_GOAL_TIME as isize, goalstate as isize, number as isize) as c_int;
    f32::from_bits(temp as u32)
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotSetAvoidGoalTime(goalstate: c_int, number: c_int, avoidtime: f32) {
    syscall!(BOTLIB_AI_SET_AVOID_GOAL_TIME as isize, goalstate as isize, number as isize, PASSFLOAT(avoidtime) as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotInitLevelItems() {
    syscall!(BOTLIB_AI_INIT_LEVEL_ITEMS as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotUpdateEntityItems() {
    syscall!(BOTLIB_AI_UPDATE_ENTITY_ITEMS as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotLoadItemWeights(goalstate: c_int, filename: *mut c_char) -> c_int {
    syscall!(BOTLIB_AI_LOAD_ITEM_WEIGHTS as isize, goalstate as isize, filename as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotFreeItemWeights(goalstate: c_int) {
    syscall!(BOTLIB_AI_FREE_ITEM_WEIGHTS as isize, goalstate as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotInterbreedGoalFuzzyLogic(parent1: c_int, parent2: c_int, child: c_int) {
    syscall!(BOTLIB_AI_INTERBREED_GOAL_FUZZY_LOGIC as isize, parent1 as isize, parent2 as isize, child as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotSaveGoalFuzzyLogic(goalstate: c_int, filename: *mut c_char) {
    syscall!(BOTLIB_AI_SAVE_GOAL_FUZZY_LOGIC as isize, goalstate as isize, filename as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotMutateGoalFuzzyLogic(goalstate: c_int, range: f32) {
    // (see "Found in the C": the bits, as the engine reads them)
    syscall!(BOTLIB_AI_MUTATE_GOAL_FUZZY_LOGIC as isize, goalstate as isize, PASSFLOAT(range) as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotAllocGoalState(state: c_int) -> c_int {
    syscall!(BOTLIB_AI_ALLOC_GOAL_STATE as isize, state as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotFreeGoalState(handle: c_int) {
    syscall!(BOTLIB_AI_FREE_GOAL_STATE as isize, handle as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotResetMoveState(movestate: c_int) {
    syscall!(BOTLIB_AI_RESET_MOVE_STATE as isize, movestate as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotAddAvoidSpot(movestate: c_int, origin: *mut vec_t, radius: f32, type_: c_int) {
    syscall!(BOTLIB_AI_ADD_AVOID_SPOT as isize, movestate as isize, origin as isize, PASSFLOAT(radius) as isize, type_ as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotMoveToGoal(result: *mut c_void, movestate: c_int, goal: *mut c_void, travelflags: c_int) {
    syscall!(BOTLIB_AI_MOVE_TO_GOAL as isize, result as isize, movestate as isize, goal as isize, travelflags as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotMoveInDirection(movestate: c_int, dir: *mut vec_t, speed: f32, type_: c_int) -> c_int {
    syscall!(BOTLIB_AI_MOVE_IN_DIRECTION as isize, movestate as isize, dir as isize, PASSFLOAT(speed) as isize, type_ as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotResetAvoidReach(movestate: c_int) {
    syscall!(BOTLIB_AI_RESET_AVOID_REACH as isize, movestate as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotResetLastAvoidReach(movestate: c_int) {
    syscall!(BOTLIB_AI_RESET_LAST_AVOID_REACH as isize, movestate as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotReachabilityArea(origin: *mut vec_t, testground: c_int) -> c_int {
    syscall!(BOTLIB_AI_REACHABILITY_AREA as isize, origin as isize, testground as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotMovementViewTarget(movestate: c_int, goal: *mut c_void, travelflags: c_int, lookahead: f32, target: *mut vec_t) -> c_int {
    syscall!(BOTLIB_AI_MOVEMENT_VIEW_TARGET as isize, movestate as isize, goal as isize, travelflags as isize, PASSFLOAT(lookahead) as isize, target as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotPredictVisiblePosition(origin: *mut vec_t, areanum: c_int, goal: *mut c_void, travelflags: c_int, target: *mut vec_t) -> c_int {
    syscall!(BOTLIB_AI_PREDICT_VISIBLE_POSITION as isize, origin as isize, areanum as isize, goal as isize, travelflags as isize, target as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotAllocMoveState() -> c_int {
    syscall!(BOTLIB_AI_ALLOC_MOVE_STATE as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotFreeMoveState(handle: c_int) {
    syscall!(BOTLIB_AI_FREE_MOVE_STATE as isize, handle as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotInitMoveState(handle: c_int, initmove: *mut c_void) {
    syscall!(BOTLIB_AI_INIT_MOVE_STATE as isize, handle as isize, initmove as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotChooseBestFightWeapon(weaponstate: c_int, inventory: *mut c_int) -> c_int {
    syscall!(BOTLIB_AI_CHOOSE_BEST_FIGHT_WEAPON as isize, weaponstate as isize, inventory as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotGetWeaponInfo(weaponstate: c_int, weapon: c_int, weaponinfo: *mut c_void) {
    syscall!(BOTLIB_AI_GET_WEAPON_INFO as isize, weaponstate as isize, weapon as isize, weaponinfo as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotLoadWeaponWeights(weaponstate: c_int, filename: *mut c_char) -> c_int {
    syscall!(BOTLIB_AI_LOAD_WEAPON_WEIGHTS as isize, weaponstate as isize, filename as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotAllocWeaponState() -> c_int {
    syscall!(BOTLIB_AI_ALLOC_WEAPON_STATE as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotFreeWeaponState(weaponstate: c_int) {
    syscall!(BOTLIB_AI_FREE_WEAPON_STATE as isize, weaponstate as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_BotResetWeaponState(weaponstate: c_int) {
    syscall!(BOTLIB_AI_RESET_WEAPON_STATE as isize, weaponstate as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_GeneticParentsAndChildSelection(numranks: c_int, ranks: *mut f32, parent1: *mut c_int, parent2: *mut c_int, child: *mut c_int) -> c_int {
    syscall!(BOTLIB_AI_GENETIC_PARENTS_AND_CHILD_SELECTION as isize, numranks as isize, ranks as isize, parent1 as isize, parent2 as isize, child as isize) as c_int
}

// Not declared in g_local.h; defined in g_syscalls.c all the same.

#[no_mangle]
pub unsafe extern "C" fn trap_TraceCapsule(results: *mut trace_t, start: *const vec_t, mins: *const vec_t, maxs: *const vec_t, end: *const vec_t, passEntityNum: c_int, contentmask: c_int) {
    syscall!(G_TRACECAPSULE as isize, results as isize, start as isize, mins as isize, maxs as isize, end as isize, passEntityNum as isize, contentmask as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_EntityContactCapsule(mins: *const vec_t, maxs: *const vec_t, ent: *const gentity_t) -> qboolean {
    syscall!(G_ENTITY_CONTACTCAPSULE as isize, mins as isize, maxs as isize, ent as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_RealTime(qtime: *mut qtime_t) -> c_int {
    syscall!(G_REAL_TIME as isize, qtime as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_PC_LoadSource(filename: *const c_char) -> c_int {
    syscall!(BOTLIB_PC_LOAD_SOURCE as isize, filename as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_PC_FreeSource(handle: c_int) -> c_int {
    syscall!(BOTLIB_PC_FREE_SOURCE as isize, handle as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_PC_ReadToken(handle: c_int, pc_token: *mut pc_token_t) -> c_int {
    syscall!(BOTLIB_PC_READ_TOKEN as isize, handle as isize, pc_token as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_PC_SourceFileAndLine(handle: c_int, filename: *mut c_char, line: *mut c_int) -> c_int {
    syscall!(BOTLIB_PC_SOURCE_FILE_AND_LINE as isize, handle as isize, filename as isize, line as isize) as c_int
}
