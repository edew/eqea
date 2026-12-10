//! g_syscalls.c: the game module's side of the engine interface. The
//! engine hands dllEntry its system call function (id's variadic
//! `intptr_t syscall(intptr_t, ...)`, VM_DllSyscall in code/qcommon/vm.c;
//! here a Rust function taking the 16 arguments as an array), and every
//! trap_ function passes its call number and arguments through it.
//!
//! Each argument goes out as an `intptr_t`: ints sign-extended, pointers
//! as they are, floats as their bits (PASSFLOAT). The C passes ints as
//! ints to the variadic, which leaves the upper half of the register
//! unspecified, and the arguments a call does not take are garbage; the
//! engine reads only the low 32 bits of those ints, and only the arguments
//! the call takes, so the two agree. A float result comes back as its bits
//! in the low 32 bits.
//!
//! Found in the C:
//! - trap_BotMutateGoalFuzzyLogic passes its float `range` to the variadic
//!   syscall without PASSFLOAT: the C promotes it to a double (passed in an
//!   SSE register) where the engine reads an intptr_t (VMF(2)), which is
//!   undefined (on x86-64 the engine reads whatever is in the integer
//!   register; the 1.32 QVM passes the float's bits). The port passes
//!   PASSFLOAT(range), as every other float argument. (The botlib does
//!   not use the value.)
//!
//! The trap_ functions are the module's typed, safe interface to the
//! engine, and the only code that knows the int encoding: strings in are
//! `&CStr`, out-buffers are slices (their length is the size the C
//! passes), vectors are `&vec3_t`, botlib structures are typed references,
//! qboolean is `bool`, and trap_Trace and trap_GetUsercmd return their
//! result. Each slice, reference and string passes to the engine as the
//! same pointer (and each length as the same int) the C passes, so the
//! syscall stream is the C's. Callers that hold raw pointers convert them
//! with the unsafe helpers below (cs, ocs, v3, ov3, buf_mut). Left raw (and
//! unsafe): trap_LocateGameData (the engine keeps the pointers),
//! trap_SnapVector (bg_pmove.rs, shared with cgame, calls it), and
//! trap_UnifyWhiteSpaces / trap_BotReplaceSynonyms (the botlib rewrites the
//! string in place, up to MAX_MESSAGE_SIZE from where it starts).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use std::ffi::CStr;

/// The engine's system call function (q3host's SyscallFn): the call number
/// and its arguments, the ones the call does not take 0.
type Syscall = unsafe fn(&[isize; MAX_SYSCALL_ARGS]) -> isize;

/// The engine's MAX_VMSYSCALL_ARGS: the call number and up to 15 arguments
const MAX_SYSCALL_ARGS: usize = q3types::MAX_VMSYSCALL_ARGS as usize;

/// The Syscall dllEntry got, as an address; 0 before dllEntry (the C
/// starts at (intptr_t)-1, so a trap then jumps to address -1; here it
/// aborts).
static SYSCALL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The call number and arguments, filled to MAX_SYSCALL_ARGS with 0
#[inline(always)]
fn syscall_args<const N: usize>(a: [isize; N]) -> [isize; MAX_SYSCALL_ARGS] {
    let mut args = [0; MAX_SYSCALL_ARGS];
    args[..N].copy_from_slice(&a);
    args
}

#[inline(always)]
fn syscall_fn() -> Syscall {
    match SYSCALL.load(std::sync::atomic::Ordering::Relaxed) {
        0 => std::process::abort(),
        // SAFETY: only dllEntry stores, and it stores a Syscall
        f => unsafe { std::mem::transmute::<usize, Syscall>(f) },
    }
}

/// `syscall!(num, args...)`: the system call, each argument an `isize` in
/// the int encoding (pointers as addresses, floats as PASSFLOAT's bits).
/// The engine reads the pointers the call takes: a wrapper passing one
/// makes it valid for what the call reads or writes there.
macro_rules! syscall {
    ($($a:expr),+ $(,)?) => {
        // SAFETY: the wrapper's pointer arguments are valid for the call
        unsafe { syscall_fn()(&syscall_args([$($a),+])) }
    };
}

/// The engine gives the module its system call function (VM_Create); the
/// engine reaches it through the crate root (q3host's NativeModule).
pub fn dllEntry(syscall: Syscall) {
    SYSCALL.store(syscall as usize, std::sync::atomic::Ordering::Relaxed);
}

// ---- the callers' conversions from raw pointers ----

/// A NUL-terminated string the caller holds by pointer, for a `&CStr`
/// parameter (the pointer passes to the engine unchanged).
#[inline(always)]
pub unsafe fn cs<'a>(p: *const c_char) -> &'a CStr {
    CStr::from_ptr(p)
}

/// `cs`, with NULL as None
#[inline(always)]
pub unsafe fn ocs<'a>(p: *const c_char) -> Option<&'a CStr> {
    if p.is_null() {
        None
    } else {
        Some(CStr::from_ptr(p))
    }
}

/// A vector the caller holds by pointer
#[inline(always)]
pub unsafe fn v3<'a>(p: *const vec_t) -> &'a vec3_t {
    &*(p as *const vec3_t)
}

/// `v3`, with NULL as None
#[inline(always)]
pub unsafe fn ov3<'a>(p: *const vec_t) -> Option<&'a vec3_t> {
    (p as *const vec3_t).as_ref()
}

/// An out-buffer the caller holds as pointer and size
#[inline(always)]
pub unsafe fn buf_mut<'a, T>(p: *mut T, n: c_int) -> &'a mut [T] {
    std::slice::from_raw_parts_mut(p, n as usize)
}

// ---- the int encoding ----

#[inline(always)]
fn s(x: &CStr) -> isize {
    x.as_ptr() as isize
}
#[inline(always)]
fn os(x: Option<&CStr>) -> isize {
    x.map_or(0, |x| x.as_ptr() as isize)
}
#[inline(always)]
fn r<T>(x: &T) -> isize {
    x as *const T as isize
}
#[inline(always)]
fn m<T>(x: &mut T) -> isize {
    x as *mut T as isize
}
#[inline(always)]
fn or<T>(x: Option<&T>) -> isize {
    x.map_or(0, |x| x as *const T as isize)
}
#[inline(always)]
fn sl<T>(x: &[T]) -> isize {
    x.as_ptr() as isize
}
#[inline(always)]
fn slm<T>(x: &mut [T]) -> isize {
    x.as_mut_ptr() as isize
}
/// a slice's length as the C's int size argument
#[inline(always)]
fn n<T>(x: &[T]) -> isize {
    x.len() as c_int as isize
}
#[inline(always)]
fn fl(x: f32) -> isize {
    PASSFLOAT(x) as isize
}
#[inline(always)]
fn sys(args: &[isize]) -> isize {
    // SAFETY: every pointer in args comes from a reference or slice live
    // for the call, with the size the engine is told
    unsafe {
        match args.len() {
            1 => syscall!(args[0]),
            2 => syscall!(args[0], args[1]),
            3 => syscall!(args[0], args[1], args[2]),
            4 => syscall!(args[0], args[1], args[2], args[3]),
            5 => syscall!(args[0], args[1], args[2], args[3], args[4]),
            6 => syscall!(args[0], args[1], args[2], args[3], args[4], args[5]),
            7 => syscall!(args[0], args[1], args[2], args[3], args[4], args[5], args[6]),
            8 => syscall!(args[0], args[1], args[2], args[3], args[4], args[5], args[6], args[7]),
            9 => syscall!(args[0], args[1], args[2], args[3], args[4], args[5], args[6], args[7], args[8]),
            10 => syscall!(args[0], args[1], args[2], args[3], args[4], args[5], args[6], args[7], args[8], args[9]),
            11 => syscall!(
                args[0], args[1], args[2], args[3], args[4], args[5], args[6], args[7], args[8], args[9], args[10]
            ),
            12 => syscall!(
                args[0], args[1], args[2], args[3], args[4], args[5], args[6], args[7], args[8], args[9], args[10],
                args[11]
            ),
            13 => syscall!(
                args[0], args[1], args[2], args[3], args[4], args[5], args[6], args[7], args[8], args[9], args[10],
                args[11], args[12]
            ),
            14 => syscall!(
                args[0], args[1], args[2], args[3], args[4], args[5], args[6], args[7], args[8], args[9], args[10],
                args[11], args[12], args[13]
            ),
            _ => unreachable!(),
        }
    }
}
macro_rules! call {
    ($($a:expr),+ $(,)?) => { sys(&[$($a as isize),+]) };
}

pub fn PASSFLOAT(x: f32) -> c_int {
    let floatTemp: f32 = x;
    floatTemp.to_bits() as c_int
}

pub fn trap_Printf(fmt: &CStr) {
    call!(G_PRINT, s(fmt));
}

pub fn trap_Error(fmt: &CStr) {
    call!(G_ERROR, s(fmt));
}

pub fn trap_Milliseconds() -> c_int {
    call!(G_MILLISECONDS) as c_int
}

pub fn trap_Argc() -> c_int {
    call!(G_ARGC) as c_int
}

pub fn trap_Argv(n_: c_int, buffer: &mut [c_char]) {
    call!(G_ARGV, n_, slm(buffer), n(buffer));
}

pub fn trap_FS_FOpenFile(qpath: &CStr, f: &mut fileHandle_t, mode: fsMode_t) -> c_int {
    call!(G_FS_FOPEN_FILE, s(qpath), m(f), mode as c_int) as c_int
}

pub fn trap_FS_Read(buffer: &mut [c_char], f: fileHandle_t) {
    call!(G_FS_READ, slm(buffer), n(buffer), f);
}

pub fn trap_FS_Write(buffer: &[c_char], f: fileHandle_t) {
    call!(G_FS_WRITE, sl(buffer), n(buffer), f);
}

pub fn trap_FS_FCloseFile(f: fileHandle_t) {
    call!(G_FS_FCLOSE_FILE, f);
}

pub fn trap_FS_GetFileList(path: &CStr, extension: &CStr, listbuf: &mut [c_char]) -> c_int {
    call!(G_FS_GETFILELIST, s(path), s(extension), slm(listbuf), n(listbuf)) as c_int
}

pub fn trap_SendConsoleCommand(exec_when: c_int, text: &CStr) {
    call!(G_SEND_CONSOLE_COMMAND, exec_when, s(text));
}

pub fn trap_Cvar_Register(cvar: Option<&mut vmCvar_t>, var_name: &CStr, value: &CStr, flags: c_int) {
    let cvar = cvar.map_or(0, |c| m(c));
    call!(G_CVAR_REGISTER, cvar, s(var_name), s(value), flags);
}

pub fn trap_Cvar_Update(cvar: &mut vmCvar_t) {
    call!(G_CVAR_UPDATE, m(cvar));
}

pub fn trap_Cvar_Set(var_name: &CStr, value: &CStr) {
    call!(G_CVAR_SET, s(var_name), s(value));
}

pub fn trap_Cvar_VariableIntegerValue(var_name: &CStr) -> c_int {
    call!(G_CVAR_VARIABLE_INTEGER_VALUE, s(var_name)) as c_int
}

pub fn trap_Cvar_VariableStringBuffer(var_name: &CStr, buffer: &mut [c_char]) {
    call!(G_CVAR_VARIABLE_STRING_BUFFER, s(var_name), slm(buffer), n(buffer));
}

/// The engine keeps the pointers: raw, as in C.
pub unsafe fn trap_LocateGameData(
    gEnts: *mut gentity_t,
    numGEntities: c_int,
    sizeofGEntity_t: c_int,
    clients: *mut playerState_t,
    sizeofGClient: c_int,
) {
    call!(G_LOCATE_GAME_DATA, gEnts, numGEntities, sizeofGEntity_t, clients, sizeofGClient);
}

/// Re-enters the module: the engine calls vmMain(GAME_CLIENT_DISCONNECT)
/// from inside it, which borrows the game state again. The caller lends its
/// `g` for the call (q3shared::global): the pointer escapes here, so
/// nothing of the state is assumed unchanged across it.
pub fn trap_DropClient(clientNum: c_int, reason: &CStr, g: &mut Game) {
    core::hint::black_box(g as *mut Game);
    call!(G_DROP_CLIENT, clientNum, s(reason));
}

pub fn trap_SendServerCommand(clientNum: c_int, text: &CStr) {
    call!(G_SEND_SERVER_COMMAND, clientNum, s(text));
}

/// NULL (None) sets the configstring to "" (SV_SetConfigstring)
pub fn trap_SetConfigstring<'a>(num: c_int, string: impl Into<Option<&'a CStr>>) {
    call!(G_SET_CONFIGSTRING, num, os(string.into()));
}

pub fn trap_GetConfigstring(num: c_int, buffer: &mut [c_char]) {
    call!(G_GET_CONFIGSTRING, num, slm(buffer), n(buffer));
}

pub fn trap_GetUserinfo(num: c_int, buffer: &mut [c_char]) {
    call!(G_GET_USERINFO, num, slm(buffer), n(buffer));
}

pub fn trap_SetUserinfo(num: c_int, buffer: &CStr) {
    call!(G_SET_USERINFO, num, s(buffer));
}

pub fn trap_GetServerinfo(buffer: &mut [c_char]) {
    call!(G_GET_SERVERINFO, slm(buffer), n(buffer));
}

/// NULL (None) is an error (SV_SetBrushModel)
pub fn trap_SetBrushModel<'a>(ent: &mut gentity_t, name: impl Into<Option<&'a CStr>>) {
    call!(G_SET_BRUSH_MODEL, m(ent), os(name.into()));
}

pub fn trap_Trace(
    start: &vec3_t,
    mins: Option<&vec3_t>,
    maxs: Option<&vec3_t>,
    end: &vec3_t,
    passEntityNum: c_int,
    contentmask: c_int,
) -> trace_t {
    // SAFETY: trace_t is plain old data; the engine writes all of it
    let mut results: trace_t = unsafe { core::mem::zeroed() };
    call!(G_TRACE, m(&mut results), r(start), or(mins), or(maxs), r(end), passEntityNum, contentmask);
    results
}

/// trap_Trace as pmove's trace callback (pmove_t.trace)
pub unsafe extern "C-unwind" fn trap_Trace_pm(
    results: *mut trace_t,
    start: *const vec_t,
    mins: *const vec_t,
    maxs: *const vec_t,
    end: *const vec_t,
    passEntityNum: c_int,
    contentmask: c_int,
) {
    call!(G_TRACE, results, start, mins, maxs, end, passEntityNum, contentmask);
}

pub fn trap_PointContents(point: &vec3_t, passEntityNum: c_int) -> c_int {
    call!(G_POINT_CONTENTS, r(point), passEntityNum) as c_int
}

/// trap_PointContents as pmove's callback (pmove_t.pointcontents)
pub unsafe extern "C-unwind" fn trap_PointContents_pm(point: *const vec_t, passEntityNum: c_int) -> c_int {
    call!(G_POINT_CONTENTS, point, passEntityNum) as c_int
}

pub fn trap_InPVS(p1: &vec3_t, p2: &vec3_t) -> bool {
    call!(G_IN_PVS, r(p1), r(p2)) as qboolean != 0
}

pub fn trap_AdjustAreaPortalState(ent: &mut gentity_t, open: bool) {
    call!(G_ADJUST_AREA_PORTAL_STATE, m(ent), open as c_int);
}

pub fn trap_LinkEntity(ent: &mut gentity_t) {
    call!(G_LINKENTITY, m(ent));
}

pub fn trap_UnlinkEntity(ent: &mut gentity_t) {
    call!(G_UNLINKENTITY, m(ent));
}

pub fn trap_EntitiesInBox(mins: &vec3_t, maxs: &vec3_t, list: &mut [c_int]) -> c_int {
    call!(G_ENTITIES_IN_BOX, r(mins), r(maxs), slm(list), n(list)) as c_int
}

pub fn trap_EntityContact(mins: &vec3_t, maxs: &vec3_t, ent: &gentity_t) -> bool {
    call!(G_ENTITY_CONTACT, r(mins), r(maxs), r(ent)) as qboolean != 0
}

pub fn trap_BotAllocateClient() -> c_int {
    call!(G_BOT_ALLOCATE_CLIENT) as c_int
}

pub fn trap_GetUsercmd(clientNum: c_int) -> usercmd_t {
    // SAFETY: usercmd_t is plain old data; the engine writes all of it
    let mut cmd: usercmd_t = unsafe { core::mem::zeroed() };
    call!(G_GET_USERCMD, clientNum, m(&mut cmd));
    cmd
}

pub fn trap_GetEntityToken(buffer: &mut [c_char]) -> bool {
    call!(G_GET_ENTITY_TOKEN, slm(buffer), n(buffer)) as qboolean != 0
}

/// bg_pmove.rs (shared with cgame) calls it with a pointer
pub unsafe fn trap_SnapVector(v: *mut f32) {
    call!(G_SNAPVECTOR, v);
}

pub fn trap_BotLibSetup() -> c_int {
    call!(BOTLIB_SETUP) as c_int
}

pub fn trap_BotLibShutdown() -> c_int {
    call!(BOTLIB_SHUTDOWN) as c_int
}

pub fn trap_BotLibVarSet(var_name: &CStr, value: &CStr) -> c_int {
    call!(BOTLIB_LIBVAR_SET, s(var_name), s(value)) as c_int
}

#[cfg_attr(not(missionpack), allow(dead_code))] // used by MISSIONPACK code only
pub fn trap_BotLibDefine(string: &CStr) -> c_int {
    call!(BOTLIB_PC_ADD_GLOBAL_DEFINE, s(string)) as c_int
}

pub fn trap_BotLibStartFrame(time: f32) -> c_int {
    call!(BOTLIB_START_FRAME, fl(time)) as c_int
}

pub fn trap_BotLibLoadMap(mapname: &CStr) -> c_int {
    call!(BOTLIB_LOAD_MAP, s(mapname)) as c_int
}

pub fn trap_BotLibUpdateEntity(ent: c_int, bue: Option<&bot_entitystate_t>) -> c_int {
    call!(BOTLIB_UPDATENTITY, ent, or(bue)) as c_int
}

pub fn trap_BotGetSnapshotEntity(clientNum: c_int, sequence: c_int) -> c_int {
    call!(BOTLIB_GET_SNAPSHOT_ENTITY, clientNum, sequence) as c_int
}

pub fn trap_BotGetServerCommand(clientNum: c_int, message: &mut [c_char]) -> c_int {
    call!(BOTLIB_GET_CONSOLE_MESSAGE, clientNum, slm(message), n(message)) as c_int
}

/// Re-enters the module (SV_ClientThink calls vmMain(GAME_CLIENT_THINK)):
/// the caller lends its `g`, as for trap_DropClient.
pub fn trap_BotUserCommand(clientNum: c_int, ucmd: &usercmd_t, g: &mut Game) {
    core::hint::black_box(g as *mut Game);
    call!(BOTLIB_USER_COMMAND, clientNum, r(ucmd));
}

pub fn trap_AAS_EntityInfo(entnum: c_int, info: &mut aas_entityinfo_t) {
    call!(BOTLIB_AAS_ENTITY_INFO, entnum, m(info));
}

pub fn trap_AAS_Initialized() -> c_int {
    call!(BOTLIB_AAS_INITIALIZED) as c_int
}

pub fn trap_AAS_PresenceTypeBoundingBox(presencetype: c_int, mins: &mut vec3_t, maxs: &mut vec3_t) {
    call!(BOTLIB_AAS_PRESENCE_TYPE_BOUNDING_BOX, presencetype, m(mins), m(maxs));
}

pub fn trap_AAS_Time() -> f32 {
    let temp: c_int = call!(BOTLIB_AAS_TIME) as c_int;
    f32::from_bits(temp as u32)
}

pub fn trap_AAS_PointAreaNum(point: &vec3_t) -> c_int {
    call!(BOTLIB_AAS_POINT_AREA_NUM, r(point)) as c_int
}

/// `points`, when given, holds at least as many vectors as `areas` ints
pub fn trap_AAS_TraceAreas(start: &vec3_t, end: &vec3_t, areas: &mut [c_int], points: Option<&mut [vec3_t]>) -> c_int {
    let points = match points {
        Some(p) => {
            assert!(p.len() >= areas.len());
            slm(p)
        }
        None => 0,
    };
    call!(BOTLIB_AAS_TRACE_AREAS, r(start), r(end), slm(areas), points, n(areas)) as c_int
}

pub fn trap_AAS_BBoxAreas(absmins: &vec3_t, absmaxs: &vec3_t, areas: &mut [c_int]) -> c_int {
    call!(BOTLIB_AAS_BBOX_AREAS, r(absmins), r(absmaxs), slm(areas), n(areas)) as c_int
}

pub fn trap_AAS_AreaInfo(areanum: c_int, info: &mut aas_areainfo_t) -> c_int {
    call!(BOTLIB_AAS_AREA_INFO, areanum, m(info)) as c_int
}

pub fn trap_AAS_PointContents(point: &vec3_t) -> c_int {
    call!(BOTLIB_AAS_POINT_CONTENTS, r(point)) as c_int
}

pub fn trap_AAS_NextBSPEntity(ent: c_int) -> c_int {
    call!(BOTLIB_AAS_NEXT_BSP_ENTITY, ent) as c_int
}

pub fn trap_AAS_ValueForBSPEpairKey(ent: c_int, key: &CStr, value: &mut [c_char]) -> c_int {
    call!(BOTLIB_AAS_VALUE_FOR_BSP_EPAIR_KEY, ent, s(key), slm(value), n(value)) as c_int
}

pub fn trap_AAS_VectorForBSPEpairKey(ent: c_int, key: &CStr, v: &mut vec3_t) -> c_int {
    call!(BOTLIB_AAS_VECTOR_FOR_BSP_EPAIR_KEY, ent, s(key), m(v)) as c_int
}

pub fn trap_AAS_FloatForBSPEpairKey(ent: c_int, key: &CStr, value: &mut f32) -> c_int {
    call!(BOTLIB_AAS_FLOAT_FOR_BSP_EPAIR_KEY, ent, s(key), m(value)) as c_int
}

pub fn trap_AAS_IntForBSPEpairKey(ent: c_int, key: &CStr, value: &mut c_int) -> c_int {
    call!(BOTLIB_AAS_INT_FOR_BSP_EPAIR_KEY, ent, s(key), m(value)) as c_int
}

pub fn trap_AAS_AreaReachability(areanum: c_int) -> c_int {
    call!(BOTLIB_AAS_AREA_REACHABILITY, areanum) as c_int
}

pub fn trap_AAS_AreaTravelTimeToGoalArea(
    areanum: c_int,
    origin: &vec3_t,
    goalareanum: c_int,
    travelflags: c_int,
) -> c_int {
    call!(BOTLIB_AAS_AREA_TRAVEL_TIME_TO_GOAL_AREA, areanum, r(origin), goalareanum, travelflags) as c_int
}

pub fn trap_AAS_EnableRoutingArea(areanum: c_int, enable: c_int) -> c_int {
    call!(BOTLIB_AAS_ENABLE_ROUTING_AREA, areanum, enable) as c_int
}

pub fn trap_AAS_PredictRoute(
    route: &mut aas_predictroute_t,
    areanum: c_int,
    origin: &vec3_t,
    goalareanum: c_int,
    travelflags: c_int,
    maxareas: c_int,
    maxtime: c_int,
    stopevent: c_int,
    stopcontents: c_int,
    stoptfl: c_int,
    stopareanum: c_int,
) -> c_int {
    call!(
        BOTLIB_AAS_PREDICT_ROUTE,
        m(route),
        areanum,
        r(origin),
        goalareanum,
        travelflags,
        maxareas,
        maxtime,
        stopevent,
        stopcontents,
        stoptfl,
        stopareanum
    ) as c_int
}

#[cfg_attr(not(missionpack), allow(dead_code))] // used by MISSIONPACK code only
pub fn trap_AAS_AlternativeRouteGoals(
    start: &vec3_t,
    startareanum: c_int,
    goal: &vec3_t,
    goalareanum: c_int,
    travelflags: c_int,
    altroutegoals: &mut [aas_altroutegoal_t],
    type_: c_int,
) -> c_int {
    call!(
        BOTLIB_AAS_ALTERNATIVE_ROUTE_GOAL,
        r(start),
        startareanum,
        r(goal),
        goalareanum,
        travelflags,
        slm(altroutegoals),
        n(altroutegoals),
        type_
    ) as c_int
}

pub fn trap_AAS_Swimming(origin: &vec3_t) -> c_int {
    call!(BOTLIB_AAS_SWIMMING, r(origin)) as c_int
}

pub fn trap_AAS_PredictClientMovement(
    move_: &mut aas_clientmove_t,
    entnum: c_int,
    origin: &vec3_t,
    presencetype: c_int,
    onground: c_int,
    velocity: &vec3_t,
    cmdmove: &vec3_t,
    cmdframes: c_int,
    maxframes: c_int,
    frametime: f32,
    stopevent: c_int,
    stopareanum: c_int,
    visualize: c_int,
) -> c_int {
    call!(
        BOTLIB_AAS_PREDICT_CLIENT_MOVEMENT,
        m(move_),
        entnum,
        r(origin),
        presencetype,
        onground,
        r(velocity),
        r(cmdmove),
        cmdframes,
        maxframes,
        fl(frametime),
        stopevent,
        stopareanum,
        visualize
    ) as c_int
}

pub fn trap_EA_SayTeam(client: c_int, str_: &CStr) {
    call!(BOTLIB_EA_SAY_TEAM, client, s(str_));
}

pub fn trap_EA_Command(client: c_int, command: &CStr) {
    call!(BOTLIB_EA_COMMAND, client, s(command));
}

pub fn trap_EA_Action(client: c_int, action: c_int) {
    call!(BOTLIB_EA_ACTION, client, action);
}

pub fn trap_EA_Gesture(client: c_int) {
    call!(BOTLIB_EA_GESTURE, client);
}

pub fn trap_EA_Talk(client: c_int) {
    call!(BOTLIB_EA_TALK, client);
}

pub fn trap_EA_Attack(client: c_int) {
    call!(BOTLIB_EA_ATTACK, client);
}

pub fn trap_EA_Use(client: c_int) {
    call!(BOTLIB_EA_USE, client);
}

pub fn trap_EA_Respawn(client: c_int) {
    call!(BOTLIB_EA_RESPAWN, client);
}

pub fn trap_EA_Crouch(client: c_int) {
    call!(BOTLIB_EA_CROUCH, client);
}

pub fn trap_EA_SelectWeapon(client: c_int, weapon: c_int) {
    call!(BOTLIB_EA_SELECT_WEAPON, client, weapon);
}

pub fn trap_EA_View(client: c_int, viewangles: &vec3_t) {
    call!(BOTLIB_EA_VIEW, client, r(viewangles));
}

pub fn trap_EA_GetInput(client: c_int, thinktime: f32, input: &mut bot_input_t) {
    call!(BOTLIB_EA_GET_INPUT, client, fl(thinktime), m(input));
}

pub fn trap_EA_ResetInput(client: c_int) {
    call!(BOTLIB_EA_RESET_INPUT, client);
}

pub fn trap_BotLoadCharacter(charfile: &CStr, skill: f32) -> c_int {
    call!(BOTLIB_AI_LOAD_CHARACTER, s(charfile), fl(skill)) as c_int
}

pub fn trap_BotFreeCharacter(character: c_int) {
    call!(BOTLIB_AI_FREE_CHARACTER, character);
}

pub fn trap_Characteristic_BFloat(character: c_int, index: c_int, min: f32, max: f32) -> f32 {
    let temp: c_int = call!(BOTLIB_AI_CHARACTERISTIC_BFLOAT, character, index, fl(min), fl(max)) as c_int;
    f32::from_bits(temp as u32)
}

pub fn trap_Characteristic_BInteger(character: c_int, index: c_int, min: c_int, max: c_int) -> c_int {
    call!(BOTLIB_AI_CHARACTERISTIC_BINTEGER, character, index, min, max) as c_int
}

pub fn trap_Characteristic_String(character: c_int, index: c_int, buf: &mut [c_char]) {
    call!(BOTLIB_AI_CHARACTERISTIC_STRING, character, index, slm(buf), n(buf));
}

pub fn trap_BotAllocChatState() -> c_int {
    call!(BOTLIB_AI_ALLOC_CHAT_STATE) as c_int
}

pub fn trap_BotFreeChatState(handle: c_int) {
    call!(BOTLIB_AI_FREE_CHAT_STATE, handle);
}

pub fn trap_BotQueueConsoleMessage(chatstate: c_int, type_: c_int, message: &CStr) {
    call!(BOTLIB_AI_QUEUE_CONSOLE_MESSAGE, chatstate, type_, s(message));
}

pub fn trap_BotRemoveConsoleMessage(chatstate: c_int, handle: c_int) {
    call!(BOTLIB_AI_REMOVE_CONSOLE_MESSAGE, chatstate, handle);
}

pub fn trap_BotNextConsoleMessage(chatstate: c_int, cm: &mut bot_consolemessage_t) -> c_int {
    call!(BOTLIB_AI_NEXT_CONSOLE_MESSAGE, chatstate, m(cm)) as c_int
}

pub fn trap_BotNumConsoleMessages(chatstate: c_int) -> c_int {
    call!(BOTLIB_AI_NUM_CONSOLE_MESSAGE, chatstate) as c_int
}

pub fn trap_BotInitialChat(chatstate: c_int, type_: &CStr, mcontext: c_int, vars: [Option<&CStr>; 8]) {
    let v = vars.map(os);
    call!(BOTLIB_AI_INITIAL_CHAT, chatstate, s(type_), mcontext, v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]);
}

pub fn trap_BotNumInitialChats(chatstate: c_int, type_: &CStr) -> c_int {
    call!(BOTLIB_AI_NUM_INITIAL_CHATS, chatstate, s(type_)) as c_int
}

pub fn trap_BotReplyChat(
    chatstate: c_int,
    message: &CStr,
    mcontext: c_int,
    vcontext: c_int,
    vars: [Option<&CStr>; 8],
) -> c_int {
    let v = vars.map(os);
    call!(
        BOTLIB_AI_REPLY_CHAT,
        chatstate,
        s(message),
        mcontext,
        vcontext,
        v[0],
        v[1],
        v[2],
        v[3],
        v[4],
        v[5],
        v[6],
        v[7]
    ) as c_int
}

pub fn trap_BotEnterChat(chatstate: c_int, client: c_int, sendto: c_int) {
    call!(BOTLIB_AI_ENTER_CHAT, chatstate, client, sendto);
}

pub fn trap_BotGetChatMessage(chatstate: c_int, buf: &mut [c_char]) {
    call!(BOTLIB_AI_GET_CHAT_MESSAGE, chatstate, slm(buf), n(buf));
}

pub fn trap_BotFindMatch(str_: &CStr, match_: &mut bot_match_t, context: c_ulong) -> c_int {
    call!(BOTLIB_AI_FIND_MATCH, s(str_), m(match_), context) as c_int
}

pub fn trap_BotMatchVariable(match_: &mut bot_match_t, variable: c_int, buf: &mut [c_char]) {
    call!(BOTLIB_AI_MATCH_VARIABLE, m(match_), variable, slm(buf), n(buf));
}

/// The botlib rewrites the string in place: raw, as in C.
pub unsafe fn trap_UnifyWhiteSpaces(string: *mut c_char) {
    call!(BOTLIB_AI_UNIFY_WHITE_SPACES, string);
}

/// The botlib rewrites the string in place (up to MAX_MESSAGE_SIZE): raw,
/// as in C.
pub unsafe fn trap_BotReplaceSynonyms(string: *mut c_char, context: c_ulong) {
    call!(BOTLIB_AI_REPLACE_SYNONYMS, string, context);
}

pub fn trap_BotLoadChatFile(chatstate: c_int, chatfile: &CStr, chatname: &CStr) -> c_int {
    call!(BOTLIB_AI_LOAD_CHAT_FILE, chatstate, s(chatfile), s(chatname)) as c_int
}

pub fn trap_BotSetChatGender(chatstate: c_int, gender: c_int) {
    call!(BOTLIB_AI_SET_CHAT_GENDER, chatstate, gender);
}

pub fn trap_BotSetChatName(chatstate: c_int, name: &CStr, client: c_int) {
    call!(BOTLIB_AI_SET_CHAT_NAME, chatstate, s(name), client);
}

pub fn trap_BotResetGoalState(goalstate: c_int) {
    call!(BOTLIB_AI_RESET_GOAL_STATE, goalstate);
}

pub fn trap_BotResetAvoidGoals(goalstate: c_int) {
    call!(BOTLIB_AI_RESET_AVOID_GOALS, goalstate);
}

pub fn trap_BotRemoveFromAvoidGoals(goalstate: c_int, number: c_int) {
    call!(BOTLIB_AI_REMOVE_FROM_AVOID_GOALS, goalstate, number);
}

pub fn trap_BotPushGoal(goalstate: c_int, goal: &bot_goal_t) {
    call!(BOTLIB_AI_PUSH_GOAL, goalstate, r(goal));
}

pub fn trap_BotPopGoal(goalstate: c_int) {
    call!(BOTLIB_AI_POP_GOAL, goalstate);
}

pub fn trap_BotEmptyGoalStack(goalstate: c_int) {
    call!(BOTLIB_AI_EMPTY_GOAL_STACK, goalstate);
}

pub fn trap_BotDumpAvoidGoals(goalstate: c_int) {
    call!(BOTLIB_AI_DUMP_AVOID_GOALS, goalstate);
}

pub fn trap_BotDumpGoalStack(goalstate: c_int) {
    call!(BOTLIB_AI_DUMP_GOAL_STACK, goalstate);
}

pub fn trap_BotGoalName(number: c_int, name: &mut [c_char]) {
    call!(BOTLIB_AI_GOAL_NAME, number, slm(name), n(name));
}

pub fn trap_BotGetTopGoal(goalstate: c_int, goal: &mut bot_goal_t) -> c_int {
    call!(BOTLIB_AI_GET_TOP_GOAL, goalstate, m(goal)) as c_int
}

pub fn trap_BotGetSecondGoal(goalstate: c_int, goal: &mut bot_goal_t) -> c_int {
    call!(BOTLIB_AI_GET_SECOND_GOAL, goalstate, m(goal)) as c_int
}

pub fn trap_BotChooseLTGItem(goalstate: c_int, origin: &vec3_t, inventory: &[c_int], travelflags: c_int) -> c_int {
    call!(BOTLIB_AI_CHOOSE_LTG_ITEM, goalstate, r(origin), sl(inventory), travelflags) as c_int
}

pub fn trap_BotChooseNBGItem(
    goalstate: c_int,
    origin: &vec3_t,
    inventory: &[c_int],
    travelflags: c_int,
    ltg: Option<&bot_goal_t>,
    maxtime: f32,
) -> c_int {
    call!(BOTLIB_AI_CHOOSE_NBG_ITEM, goalstate, r(origin), sl(inventory), travelflags, or(ltg), fl(maxtime)) as c_int
}

pub fn trap_BotTouchingGoal(origin: &vec3_t, goal: &bot_goal_t) -> c_int {
    call!(BOTLIB_AI_TOUCHING_GOAL, r(origin), r(goal)) as c_int
}

pub fn trap_BotItemGoalInVisButNotVisible(
    viewer: c_int,
    eye: &vec3_t,
    viewangles: &vec3_t,
    goal: &bot_goal_t,
) -> c_int {
    call!(BOTLIB_AI_ITEM_GOAL_IN_VIS_BUT_NOT_VISIBLE, viewer, r(eye), r(viewangles), r(goal)) as c_int
}

pub fn trap_BotGetLevelItemGoal(index: c_int, classname: &CStr, goal: &mut bot_goal_t) -> c_int {
    call!(BOTLIB_AI_GET_LEVEL_ITEM_GOAL, index, s(classname), m(goal)) as c_int
}

pub fn trap_BotGetNextCampSpotGoal(num: c_int, goal: &mut bot_goal_t) -> c_int {
    call!(BOTLIB_AI_GET_NEXT_CAMP_SPOT_GOAL, num, m(goal)) as c_int
}

pub fn trap_BotSetAvoidGoalTime(goalstate: c_int, number: c_int, avoidtime: f32) {
    call!(BOTLIB_AI_SET_AVOID_GOAL_TIME, goalstate, number, fl(avoidtime));
}

pub fn trap_BotUpdateEntityItems() {
    call!(BOTLIB_AI_UPDATE_ENTITY_ITEMS);
}

pub fn trap_BotLoadItemWeights(goalstate: c_int, filename: &CStr) -> c_int {
    call!(BOTLIB_AI_LOAD_ITEM_WEIGHTS, goalstate, s(filename)) as c_int
}

pub fn trap_BotInterbreedGoalFuzzyLogic(parent1: c_int, parent2: c_int, child: c_int) {
    call!(BOTLIB_AI_INTERBREED_GOAL_FUZZY_LOGIC, parent1, parent2, child);
}

pub fn trap_BotSaveGoalFuzzyLogic(goalstate: c_int, filename: &CStr) {
    call!(BOTLIB_AI_SAVE_GOAL_FUZZY_LOGIC, goalstate, s(filename));
}

pub fn trap_BotMutateGoalFuzzyLogic(goalstate: c_int, range: f32) {
    // (see "Found in the C": the bits, as the engine reads them)
    call!(BOTLIB_AI_MUTATE_GOAL_FUZZY_LOGIC, goalstate, fl(range));
}

pub fn trap_BotAllocGoalState(state: c_int) -> c_int {
    call!(BOTLIB_AI_ALLOC_GOAL_STATE, state) as c_int
}

pub fn trap_BotFreeGoalState(handle: c_int) {
    call!(BOTLIB_AI_FREE_GOAL_STATE, handle);
}

pub fn trap_BotResetMoveState(movestate: c_int) {
    call!(BOTLIB_AI_RESET_MOVE_STATE, movestate);
}

pub fn trap_BotAddAvoidSpot(movestate: c_int, origin: &vec3_t, radius: f32, type_: c_int) {
    call!(BOTLIB_AI_ADD_AVOID_SPOT, movestate, r(origin), fl(radius), type_);
}

pub fn trap_BotMoveToGoal(result: &mut bot_moveresult_t, movestate: c_int, goal: &bot_goal_t, travelflags: c_int) {
    call!(BOTLIB_AI_MOVE_TO_GOAL, m(result), movestate, r(goal), travelflags);
}

pub fn trap_BotMoveInDirection(movestate: c_int, dir: &vec3_t, speed: f32, type_: c_int) -> c_int {
    call!(BOTLIB_AI_MOVE_IN_DIRECTION, movestate, r(dir), fl(speed), type_) as c_int
}

pub fn trap_BotResetAvoidReach(movestate: c_int) {
    call!(BOTLIB_AI_RESET_AVOID_REACH, movestate);
}

pub fn trap_BotResetLastAvoidReach(movestate: c_int) {
    call!(BOTLIB_AI_RESET_LAST_AVOID_REACH, movestate);
}

pub fn trap_BotMovementViewTarget(
    movestate: c_int,
    goal: &bot_goal_t,
    travelflags: c_int,
    lookahead: f32,
    target: &mut vec3_t,
) -> c_int {
    call!(BOTLIB_AI_MOVEMENT_VIEW_TARGET, movestate, r(goal), travelflags, fl(lookahead), m(target)) as c_int
}

pub fn trap_BotPredictVisiblePosition(
    origin: &vec3_t,
    areanum: c_int,
    goal: &bot_goal_t,
    travelflags: c_int,
    target: &mut vec3_t,
) -> c_int {
    call!(BOTLIB_AI_PREDICT_VISIBLE_POSITION, r(origin), areanum, r(goal), travelflags, m(target)) as c_int
}

pub fn trap_BotAllocMoveState() -> c_int {
    call!(BOTLIB_AI_ALLOC_MOVE_STATE) as c_int
}

pub fn trap_BotFreeMoveState(handle: c_int) {
    call!(BOTLIB_AI_FREE_MOVE_STATE, handle);
}

pub fn trap_BotInitMoveState(handle: c_int, initmove: &bot_initmove_t) {
    call!(BOTLIB_AI_INIT_MOVE_STATE, handle, r(initmove));
}

pub fn trap_BotChooseBestFightWeapon(weaponstate: c_int, inventory: &[c_int]) -> c_int {
    call!(BOTLIB_AI_CHOOSE_BEST_FIGHT_WEAPON, weaponstate, sl(inventory)) as c_int
}

pub fn trap_BotGetWeaponInfo(weaponstate: c_int, weapon: c_int, weaponinfo: &mut weaponinfo_t) {
    call!(BOTLIB_AI_GET_WEAPON_INFO, weaponstate, weapon, m(weaponinfo));
}

pub fn trap_BotLoadWeaponWeights(weaponstate: c_int, filename: &CStr) -> c_int {
    call!(BOTLIB_AI_LOAD_WEAPON_WEIGHTS, weaponstate, s(filename)) as c_int
}

pub fn trap_BotAllocWeaponState() -> c_int {
    call!(BOTLIB_AI_ALLOC_WEAPON_STATE) as c_int
}

pub fn trap_BotFreeWeaponState(weaponstate: c_int) {
    call!(BOTLIB_AI_FREE_WEAPON_STATE, weaponstate);
}

pub fn trap_BotResetWeaponState(weaponstate: c_int) {
    call!(BOTLIB_AI_RESET_WEAPON_STATE, weaponstate);
}

pub fn trap_GeneticParentsAndChildSelection(
    ranks: &mut [f32],
    parent1: &mut c_int,
    parent2: &mut c_int,
    child: &mut c_int,
) -> c_int {
    call!(BOTLIB_AI_GENETIC_PARENTS_AND_CHILD_SELECTION, n(ranks), slm(ranks), m(parent1), m(parent2), m(child))
        as c_int
}

// Not declared in g_local.h; defined in g_syscalls.c all the same.
