//! g_syscalls.c: the game module's side of the engine interface. id's
//! module passed each call to the engine's variadic `syscall` as a number
//! and intptr_t arguments; here the engine hands the module its imports,
//! q3shared's GameImports trait (VM_Create, through ENTRY), and every
//! trap_ function calls its method. An import's error is raised (the
//! server's call into the module catches it).
//!
//! The trap_ functions are the module's typed, safe interface to the
//! engine: strings in are `&CStr`, out-buffers are slices (their length is
//! the size the C passes), vectors are `&vec3_t`, botlib structures are
//! typed references, qboolean is `bool`, and trap_Trace and
//! trap_GetUsercmd return their result. Callers that hold raw pointers
//! convert them with the unsafe helpers below (cs, ocs, v3, ov3, buf_mut).
//! Left raw (and unsafe): trap_LocateGameData (the engine keeps the
//! pointers), trap_SnapVector (bg_pmove.rs, shared with cgame, calls it),
//! and trap_UnifyWhiteSpaces / trap_BotReplaceSynonyms (the botlib rewrites
//! the string in place, up to MAX_MESSAGE_SIZE from where it starts).
//!
//! Found in the C: trap_BotMutateGoalFuzzyLogic passes its float `range`
//! to the variadic syscall without PASSFLOAT, so the engine read garbage
//! from an integer register (the botlib does not use the value). Here it
//! is the float.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use q3shared::error::OrRaise;
use std::ffi::CStr;

/// The server's imports, from VM_Create on
static IMPORTS: Slot<dyn GameImports> = Slot::new();

/// The engine gives the module its imports (VM_Create, through ENTRY)
pub(crate) fn set_imports(imports: &'static &'static dyn GameImports) {
    IMPORTS.set(imports);
}

#[inline(always)]
fn imports() -> &'static dyn GameImports {
    IMPORTS.get()
}

/// The server's part of an entity: the gentity_t starts with the
/// sharedEntity_t's fields (g_local.h)
#[inline(always)]
fn shared_mut(ent: &mut gentity_t) -> &mut sharedEntity_t {
    // SAFETY: gentity_t is #[repr(C)] and begins with sharedEntity_t's
    // fields, s and r (the layout test checks)
    unsafe { &mut *(ent as *mut gentity_t as *mut sharedEntity_t) }
}

#[inline(always)]
fn shared(ent: &gentity_t) -> &sharedEntity_t {
    // SAFETY: as for shared_mut
    unsafe { &*(ent as *const gentity_t as *const sharedEntity_t) }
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

pub fn trap_Printf(fmt: &CStr) {
    imports().Printf(fmt).or_raise()
}

pub fn trap_Error(fmt: &CStr) {
    imports().Error(fmt).or_raise()
}

pub fn trap_Milliseconds() -> c_int {
    imports().Milliseconds().or_raise()
}

pub fn trap_Argc() -> c_int {
    imports().Argc().or_raise()
}

pub fn trap_Argv(n_: c_int, buffer: &mut [c_char]) {
    imports().Argv(n_, buffer).or_raise()
}

pub fn trap_FS_FOpenFile(qpath: &CStr, f: &mut fileHandle_t, mode: fsMode_t) -> c_int {
    imports().FS_FOpenFile(qpath, f, mode).or_raise()
}

pub fn trap_FS_Read(buffer: &mut [c_char], f: fileHandle_t) {
    imports().FS_Read(buffer, f).or_raise()
}

pub fn trap_FS_Write(buffer: &[c_char], f: fileHandle_t) {
    imports().FS_Write(buffer, f).or_raise()
}

pub fn trap_FS_FCloseFile(f: fileHandle_t) {
    imports().FS_FCloseFile(f).or_raise()
}

pub fn trap_FS_GetFileList(path: &CStr, extension: &CStr, listbuf: &mut [c_char]) -> c_int {
    imports().FS_GetFileList(path, extension, listbuf).or_raise()
}

pub fn trap_SendConsoleCommand(exec_when: c_int, text: &CStr) {
    imports().SendConsoleCommand(exec_when, text).or_raise()
}

pub fn trap_Cvar_Register(cvar: Option<&mut vmCvar_t>, var_name: &CStr, value: &CStr, flags: c_int) {
    imports().Cvar_Register(cvar, var_name, value, flags).or_raise()
}

pub fn trap_Cvar_Update(cvar: &mut vmCvar_t) {
    imports().Cvar_Update(cvar).or_raise()
}

pub fn trap_Cvar_Set(var_name: &CStr, value: &CStr) {
    imports().Cvar_Set(var_name, value).or_raise()
}

pub fn trap_Cvar_VariableIntegerValue(var_name: &CStr) -> c_int {
    imports().Cvar_VariableIntegerValue(var_name).or_raise()
}

pub fn trap_Cvar_VariableStringBuffer(var_name: &CStr, buffer: &mut [c_char]) {
    imports().Cvar_VariableStringBuffer(var_name, buffer).or_raise()
}

/// The engine keeps the pointers: raw, as in C.
pub unsafe fn trap_LocateGameData(
    gEnts: *mut gentity_t,
    numGEntities: c_int,
    sizeofGEntity_t: c_int,
    clients: *mut playerState_t,
    sizeofGClient: c_int,
) {
    imports()
        .LocateGameData(gEnts as *mut sharedEntity_t, numGEntities, sizeofGEntity_t, clients, sizeofGClient)
        .or_raise()
}

/// Re-enters the module: the engine calls vmMain(GAME_CLIENT_DISCONNECT)
/// from inside it, which borrows the game state again. The caller lends its
/// `g` for the call (q3shared::global): the pointer escapes here, so
/// nothing of the state is assumed unchanged across it.
pub fn trap_DropClient(clientNum: c_int, reason: &CStr, g: &mut Game) {
    core::hint::black_box(g as *mut Game);
    imports().DropClient(clientNum, reason).or_raise()
}

pub fn trap_SendServerCommand(clientNum: c_int, text: &CStr) {
    imports().SendServerCommand(clientNum, text).or_raise()
}

/// NULL (None) sets the configstring to "" (SV_SetConfigstring)
pub fn trap_SetConfigstring<'a>(num: c_int, string: impl Into<Option<&'a CStr>>) {
    imports().SetConfigstring(num, string.into()).or_raise()
}

pub fn trap_GetConfigstring(num: c_int, buffer: &mut [c_char]) {
    imports().GetConfigstring(num, buffer).or_raise()
}

pub fn trap_GetUserinfo(num: c_int, buffer: &mut [c_char]) {
    imports().GetUserinfo(num, buffer).or_raise()
}

pub fn trap_SetUserinfo(num: c_int, buffer: &CStr) {
    imports().SetUserinfo(num, buffer).or_raise()
}

pub fn trap_GetServerinfo(buffer: &mut [c_char]) {
    imports().GetServerinfo(buffer).or_raise()
}

/// NULL (None) is an error (SV_SetBrushModel)
pub fn trap_SetBrushModel<'a>(ent: &mut gentity_t, name: impl Into<Option<&'a CStr>>) {
    imports().SetBrushModel(shared_mut(ent), name.into()).or_raise()
}

pub fn trap_Trace(
    start: &vec3_t,
    mins: Option<&vec3_t>,
    maxs: Option<&vec3_t>,
    end: &vec3_t,
    passEntityNum: c_int,
    contentmask: c_int,
) -> trace_t {
    imports().Trace(start, mins, maxs, end, passEntityNum, contentmask).or_raise()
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
    *results = trap_Trace(v3(start), ov3(mins), ov3(maxs), v3(end), passEntityNum, contentmask);
}

pub fn trap_PointContents(point: &vec3_t, passEntityNum: c_int) -> c_int {
    imports().PointContents(point, passEntityNum).or_raise()
}

/// trap_PointContents as pmove's callback (pmove_t.pointcontents)
pub unsafe extern "C-unwind" fn trap_PointContents_pm(point: *const vec_t, passEntityNum: c_int) -> c_int {
    trap_PointContents(v3(point), passEntityNum)
}

pub fn trap_InPVS(p1: &vec3_t, p2: &vec3_t) -> bool {
    imports().InPVS(p1, p2).or_raise()
}

pub fn trap_AdjustAreaPortalState(ent: &mut gentity_t, open: bool) {
    imports().AdjustAreaPortalState(shared_mut(ent), open).or_raise()
}

pub fn trap_LinkEntity(ent: &mut gentity_t) {
    imports().LinkEntity(shared_mut(ent)).or_raise()
}

pub fn trap_UnlinkEntity(ent: &mut gentity_t) {
    imports().UnlinkEntity(shared_mut(ent)).or_raise()
}

pub fn trap_EntitiesInBox(mins: &vec3_t, maxs: &vec3_t, list: &mut [c_int]) -> c_int {
    imports().EntitiesInBox(mins, maxs, list).or_raise()
}

pub fn trap_EntityContact(mins: &vec3_t, maxs: &vec3_t, ent: &gentity_t) -> bool {
    imports().EntityContact(mins, maxs, shared(ent)).or_raise()
}

pub fn trap_BotAllocateClient() -> c_int {
    imports().BotAllocateClient().or_raise()
}

pub fn trap_GetUsercmd(clientNum: c_int) -> usercmd_t {
    imports().GetUsercmd(clientNum).or_raise()
}

pub fn trap_GetEntityToken(buffer: &mut [c_char]) -> bool {
    imports().GetEntityToken(buffer).or_raise()
}

/// bg_pmove.rs (shared with cgame) calls it with a pointer
pub unsafe fn trap_SnapVector(v: *mut f32) {
    imports().SnapVector(&mut *(v as *mut vec3_t)).or_raise()
}

pub fn trap_BotLibSetup() -> c_int {
    imports().BotLibSetup().or_raise()
}

pub fn trap_BotLibShutdown() -> c_int {
    imports().BotLibShutdown().or_raise()
}

pub fn trap_BotLibVarSet(var_name: &CStr, value: &CStr) -> c_int {
    imports().BotLibVarSet(var_name, value).or_raise()
}

#[cfg_attr(not(missionpack), allow(dead_code))] // used by MISSIONPACK code only
pub fn trap_BotLibDefine(string: &CStr) -> c_int {
    imports().BotLibDefine(string).or_raise()
}

pub fn trap_BotLibStartFrame(time: f32) -> c_int {
    imports().BotLibStartFrame(time).or_raise()
}

pub fn trap_BotLibLoadMap(mapname: &CStr) -> c_int {
    imports().BotLibLoadMap(mapname).or_raise()
}

pub fn trap_BotLibUpdateEntity(ent: c_int, bue: Option<&bot_entitystate_t>) -> c_int {
    imports().BotLibUpdateEntity(ent, bue).or_raise()
}

pub fn trap_BotGetSnapshotEntity(clientNum: c_int, sequence: c_int) -> c_int {
    imports().BotGetSnapshotEntity(clientNum, sequence).or_raise()
}

pub fn trap_BotGetServerCommand(clientNum: c_int, message: &mut [c_char]) -> c_int {
    imports().BotGetServerCommand(clientNum, message).or_raise()
}

/// Re-enters the module (SV_ClientThink calls vmMain(GAME_CLIENT_THINK)):
/// the caller lends its `g`, as for trap_DropClient.
pub fn trap_BotUserCommand(clientNum: c_int, ucmd: &usercmd_t, g: &mut Game) {
    core::hint::black_box(g as *mut Game);
    imports().BotUserCommand(clientNum, ucmd).or_raise()
}

pub fn trap_AAS_EntityInfo(entnum: c_int, info: &mut aas_entityinfo_t) {
    imports().AAS_EntityInfo(entnum, info).or_raise()
}

pub fn trap_AAS_Initialized() -> c_int {
    imports().AAS_Initialized().or_raise()
}

pub fn trap_AAS_PresenceTypeBoundingBox(presencetype: c_int, mins: &mut vec3_t, maxs: &mut vec3_t) {
    imports().AAS_PresenceTypeBoundingBox(presencetype, mins, maxs).or_raise()
}

pub fn trap_AAS_Time() -> f32 {
    imports().AAS_Time().or_raise()
}

pub fn trap_AAS_PointAreaNum(point: &vec3_t) -> c_int {
    imports().AAS_PointAreaNum(point).or_raise()
}

/// `points`, when given, holds at least as many vectors as `areas` ints
pub fn trap_AAS_TraceAreas(start: &vec3_t, end: &vec3_t, areas: &mut [c_int], points: Option<&mut [vec3_t]>) -> c_int {
    if let Some(p) = &points {
        assert!(p.len() >= areas.len());
    }
    imports().AAS_TraceAreas(start, end, areas, points).or_raise()
}

pub fn trap_AAS_BBoxAreas(absmins: &vec3_t, absmaxs: &vec3_t, areas: &mut [c_int]) -> c_int {
    imports().AAS_BBoxAreas(absmins, absmaxs, areas).or_raise()
}

pub fn trap_AAS_AreaInfo(areanum: c_int, info: &mut aas_areainfo_t) -> c_int {
    imports().AAS_AreaInfo(areanum, info).or_raise()
}

pub fn trap_AAS_PointContents(point: &vec3_t) -> c_int {
    imports().AAS_PointContents(point).or_raise()
}

pub fn trap_AAS_NextBSPEntity(ent: c_int) -> c_int {
    imports().AAS_NextBSPEntity(ent).or_raise()
}

pub fn trap_AAS_ValueForBSPEpairKey(ent: c_int, key: &CStr, value: &mut [c_char]) -> c_int {
    imports().AAS_ValueForBSPEpairKey(ent, key, value).or_raise()
}

pub fn trap_AAS_VectorForBSPEpairKey(ent: c_int, key: &CStr, v: &mut vec3_t) -> c_int {
    imports().AAS_VectorForBSPEpairKey(ent, key, v).or_raise()
}

pub fn trap_AAS_FloatForBSPEpairKey(ent: c_int, key: &CStr, value: &mut f32) -> c_int {
    imports().AAS_FloatForBSPEpairKey(ent, key, value).or_raise()
}

pub fn trap_AAS_IntForBSPEpairKey(ent: c_int, key: &CStr, value: &mut c_int) -> c_int {
    imports().AAS_IntForBSPEpairKey(ent, key, value).or_raise()
}

pub fn trap_AAS_AreaReachability(areanum: c_int) -> c_int {
    imports().AAS_AreaReachability(areanum).or_raise()
}

pub fn trap_AAS_AreaTravelTimeToGoalArea(
    areanum: c_int,
    origin: &vec3_t,
    goalareanum: c_int,
    travelflags: c_int,
) -> c_int {
    imports().AAS_AreaTravelTimeToGoalArea(areanum, origin, goalareanum, travelflags).or_raise()
}

pub fn trap_AAS_EnableRoutingArea(areanum: c_int, enable: c_int) -> c_int {
    imports().AAS_EnableRoutingArea(areanum, enable).or_raise()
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
    imports()
        .AAS_PredictRoute(
            route,
            areanum,
            origin,
            goalareanum,
            travelflags,
            maxareas,
            maxtime,
            stopevent,
            stopcontents,
            stoptfl,
            stopareanum,
        )
        .or_raise()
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
    imports()
        .AAS_AlternativeRouteGoals(start, startareanum, goal, goalareanum, travelflags, altroutegoals, type_)
        .or_raise()
}

pub fn trap_AAS_Swimming(origin: &vec3_t) -> c_int {
    imports().AAS_Swimming(origin).or_raise()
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
    imports()
        .AAS_PredictClientMovement(
            move_,
            entnum,
            origin,
            presencetype,
            onground,
            velocity,
            cmdmove,
            cmdframes,
            maxframes,
            frametime,
            stopevent,
            stopareanum,
            visualize,
        )
        .or_raise()
}

pub fn trap_EA_SayTeam(client: c_int, str_: &CStr) {
    imports().EA_SayTeam(client, str_).or_raise()
}

pub fn trap_EA_Command(client: c_int, command: &CStr) {
    imports().EA_Command(client, command).or_raise()
}

pub fn trap_EA_Action(client: c_int, action: c_int) {
    imports().EA_Action(client, action).or_raise()
}

pub fn trap_EA_Gesture(client: c_int) {
    imports().EA_Gesture(client).or_raise()
}

pub fn trap_EA_Talk(client: c_int) {
    imports().EA_Talk(client).or_raise()
}

pub fn trap_EA_Attack(client: c_int) {
    imports().EA_Attack(client).or_raise()
}

pub fn trap_EA_Use(client: c_int) {
    imports().EA_Use(client).or_raise()
}

pub fn trap_EA_Respawn(client: c_int) {
    imports().EA_Respawn(client).or_raise()
}

pub fn trap_EA_Crouch(client: c_int) {
    imports().EA_Crouch(client).or_raise()
}

pub fn trap_EA_SelectWeapon(client: c_int, weapon: c_int) {
    imports().EA_SelectWeapon(client, weapon).or_raise()
}

pub fn trap_EA_View(client: c_int, viewangles: &vec3_t) {
    imports().EA_View(client, viewangles).or_raise()
}

pub fn trap_EA_GetInput(client: c_int, thinktime: f32, input: &mut bot_input_t) {
    imports().EA_GetInput(client, thinktime, input).or_raise()
}

pub fn trap_EA_ResetInput(client: c_int) {
    imports().EA_ResetInput(client).or_raise()
}

pub fn trap_BotLoadCharacter(charfile: &CStr, skill: f32) -> c_int {
    imports().BotLoadCharacter(charfile, skill).or_raise()
}

pub fn trap_BotFreeCharacter(character: c_int) {
    imports().BotFreeCharacter(character).or_raise()
}

pub fn trap_Characteristic_BFloat(character: c_int, index: c_int, min: f32, max: f32) -> f32 {
    imports().Characteristic_BFloat(character, index, min, max).or_raise()
}

pub fn trap_Characteristic_BInteger(character: c_int, index: c_int, min: c_int, max: c_int) -> c_int {
    imports().Characteristic_BInteger(character, index, min, max).or_raise()
}

pub fn trap_Characteristic_String(character: c_int, index: c_int, buf: &mut [c_char]) {
    imports().Characteristic_String(character, index, buf).or_raise()
}

pub fn trap_BotAllocChatState() -> c_int {
    imports().BotAllocChatState().or_raise()
}

pub fn trap_BotFreeChatState(handle: c_int) {
    imports().BotFreeChatState(handle).or_raise()
}

pub fn trap_BotQueueConsoleMessage(chatstate: c_int, type_: c_int, message: &CStr) {
    imports().BotQueueConsoleMessage(chatstate, type_, message).or_raise()
}

pub fn trap_BotRemoveConsoleMessage(chatstate: c_int, handle: c_int) {
    imports().BotRemoveConsoleMessage(chatstate, handle).or_raise()
}

pub fn trap_BotNextConsoleMessage(chatstate: c_int, cm: &mut bot_consolemessage_t) -> c_int {
    imports().BotNextConsoleMessage(chatstate, cm).or_raise()
}

pub fn trap_BotNumConsoleMessages(chatstate: c_int) -> c_int {
    imports().BotNumConsoleMessages(chatstate).or_raise()
}

pub fn trap_BotInitialChat(chatstate: c_int, type_: &CStr, mcontext: c_int, vars: [Option<&CStr>; 8]) {
    imports().BotInitialChat(chatstate, type_, mcontext, vars).or_raise()
}

pub fn trap_BotNumInitialChats(chatstate: c_int, type_: &CStr) -> c_int {
    imports().BotNumInitialChats(chatstate, type_).or_raise()
}

pub fn trap_BotReplyChat(
    chatstate: c_int,
    message: &CStr,
    mcontext: c_int,
    vcontext: c_int,
    vars: [Option<&CStr>; 8],
) -> c_int {
    imports().BotReplyChat(chatstate, message, mcontext, vcontext, vars).or_raise()
}

pub fn trap_BotEnterChat(chatstate: c_int, client: c_int, sendto: c_int) {
    imports().BotEnterChat(chatstate, client, sendto).or_raise()
}

pub fn trap_BotGetChatMessage(chatstate: c_int, buf: &mut [c_char]) {
    imports().BotGetChatMessage(chatstate, buf).or_raise()
}

pub fn trap_BotFindMatch(str_: &CStr, match_: &mut bot_match_t, context: c_ulong) -> c_int {
    imports().BotFindMatch(str_, match_, context).or_raise()
}

pub fn trap_BotMatchVariable(match_: &mut bot_match_t, variable: c_int, buf: &mut [c_char]) {
    imports().BotMatchVariable(match_, variable, buf).or_raise()
}

/// The botlib rewrites the string in place: raw, as in C.
pub unsafe fn trap_UnifyWhiteSpaces(string: *mut c_char) {
    imports().UnifyWhiteSpaces(string).or_raise()
}

/// The botlib rewrites the string in place (up to MAX_MESSAGE_SIZE): raw,
/// as in C.
pub unsafe fn trap_BotReplaceSynonyms(string: *mut c_char, context: c_ulong) {
    imports().BotReplaceSynonyms(string, context).or_raise()
}

pub fn trap_BotLoadChatFile(chatstate: c_int, chatfile: &CStr, chatname: &CStr) -> c_int {
    imports().BotLoadChatFile(chatstate, chatfile, chatname).or_raise()
}

pub fn trap_BotSetChatGender(chatstate: c_int, gender: c_int) {
    imports().BotSetChatGender(chatstate, gender).or_raise()
}

pub fn trap_BotSetChatName(chatstate: c_int, name: &CStr, client: c_int) {
    imports().BotSetChatName(chatstate, name, client).or_raise()
}

pub fn trap_BotResetGoalState(goalstate: c_int) {
    imports().BotResetGoalState(goalstate).or_raise()
}

pub fn trap_BotResetAvoidGoals(goalstate: c_int) {
    imports().BotResetAvoidGoals(goalstate).or_raise()
}

pub fn trap_BotRemoveFromAvoidGoals(goalstate: c_int, number: c_int) {
    imports().BotRemoveFromAvoidGoals(goalstate, number).or_raise()
}

pub fn trap_BotPushGoal(goalstate: c_int, goal: &bot_goal_t) {
    imports().BotPushGoal(goalstate, goal).or_raise()
}

pub fn trap_BotPopGoal(goalstate: c_int) {
    imports().BotPopGoal(goalstate).or_raise()
}

pub fn trap_BotEmptyGoalStack(goalstate: c_int) {
    imports().BotEmptyGoalStack(goalstate).or_raise()
}

pub fn trap_BotDumpAvoidGoals(goalstate: c_int) {
    imports().BotDumpAvoidGoals(goalstate).or_raise()
}

pub fn trap_BotDumpGoalStack(goalstate: c_int) {
    imports().BotDumpGoalStack(goalstate).or_raise()
}

pub fn trap_BotGoalName(number: c_int, name: &mut [c_char]) {
    imports().BotGoalName(number, name).or_raise()
}

pub fn trap_BotGetTopGoal(goalstate: c_int, goal: &mut bot_goal_t) -> c_int {
    imports().BotGetTopGoal(goalstate, goal).or_raise()
}

pub fn trap_BotGetSecondGoal(goalstate: c_int, goal: &mut bot_goal_t) -> c_int {
    imports().BotGetSecondGoal(goalstate, goal).or_raise()
}

pub fn trap_BotChooseLTGItem(goalstate: c_int, origin: &vec3_t, inventory: &[c_int], travelflags: c_int) -> c_int {
    imports().BotChooseLTGItem(goalstate, origin, inventory, travelflags).or_raise()
}

pub fn trap_BotChooseNBGItem(
    goalstate: c_int,
    origin: &vec3_t,
    inventory: &[c_int],
    travelflags: c_int,
    ltg: Option<&bot_goal_t>,
    maxtime: f32,
) -> c_int {
    imports().BotChooseNBGItem(goalstate, origin, inventory, travelflags, ltg, maxtime).or_raise()
}

pub fn trap_BotTouchingGoal(origin: &vec3_t, goal: &bot_goal_t) -> c_int {
    imports().BotTouchingGoal(origin, goal).or_raise()
}

pub fn trap_BotItemGoalInVisButNotVisible(
    viewer: c_int,
    eye: &vec3_t,
    viewangles: &vec3_t,
    goal: &bot_goal_t,
) -> c_int {
    imports().BotItemGoalInVisButNotVisible(viewer, eye, viewangles, goal).or_raise()
}

pub fn trap_BotGetLevelItemGoal(index: c_int, classname: &CStr, goal: &mut bot_goal_t) -> c_int {
    imports().BotGetLevelItemGoal(index, classname, goal).or_raise()
}

pub fn trap_BotGetNextCampSpotGoal(num: c_int, goal: &mut bot_goal_t) -> c_int {
    imports().BotGetNextCampSpotGoal(num, goal).or_raise()
}

pub fn trap_BotSetAvoidGoalTime(goalstate: c_int, number: c_int, avoidtime: f32) {
    imports().BotSetAvoidGoalTime(goalstate, number, avoidtime).or_raise()
}

pub fn trap_BotUpdateEntityItems() {
    imports().BotUpdateEntityItems().or_raise()
}

pub fn trap_BotLoadItemWeights(goalstate: c_int, filename: &CStr) -> c_int {
    imports().BotLoadItemWeights(goalstate, filename).or_raise()
}

pub fn trap_BotInterbreedGoalFuzzyLogic(parent1: c_int, parent2: c_int, child: c_int) {
    imports().BotInterbreedGoalFuzzyLogic(parent1, parent2, child).or_raise()
}

pub fn trap_BotSaveGoalFuzzyLogic(goalstate: c_int, filename: &CStr) {
    imports().BotSaveGoalFuzzyLogic(goalstate, filename).or_raise()
}

pub fn trap_BotMutateGoalFuzzyLogic(goalstate: c_int, range: f32) {
    imports().BotMutateGoalFuzzyLogic(goalstate, range).or_raise()
}

pub fn trap_BotAllocGoalState(state: c_int) -> c_int {
    imports().BotAllocGoalState(state).or_raise()
}

pub fn trap_BotFreeGoalState(handle: c_int) {
    imports().BotFreeGoalState(handle).or_raise()
}

pub fn trap_BotResetMoveState(movestate: c_int) {
    imports().BotResetMoveState(movestate).or_raise()
}

pub fn trap_BotAddAvoidSpot(movestate: c_int, origin: &vec3_t, radius: f32, type_: c_int) {
    imports().BotAddAvoidSpot(movestate, origin, radius, type_).or_raise()
}

pub fn trap_BotMoveToGoal(result: &mut bot_moveresult_t, movestate: c_int, goal: &bot_goal_t, travelflags: c_int) {
    imports().BotMoveToGoal(result, movestate, goal, travelflags).or_raise()
}

pub fn trap_BotMoveInDirection(movestate: c_int, dir: &vec3_t, speed: f32, type_: c_int) -> c_int {
    imports().BotMoveInDirection(movestate, dir, speed, type_).or_raise()
}

pub fn trap_BotResetAvoidReach(movestate: c_int) {
    imports().BotResetAvoidReach(movestate).or_raise()
}

pub fn trap_BotResetLastAvoidReach(movestate: c_int) {
    imports().BotResetLastAvoidReach(movestate).or_raise()
}

pub fn trap_BotMovementViewTarget(
    movestate: c_int,
    goal: &bot_goal_t,
    travelflags: c_int,
    lookahead: f32,
    target: &mut vec3_t,
) -> c_int {
    imports().BotMovementViewTarget(movestate, goal, travelflags, lookahead, target).or_raise()
}

pub fn trap_BotPredictVisiblePosition(
    origin: &vec3_t,
    areanum: c_int,
    goal: &bot_goal_t,
    travelflags: c_int,
    target: &mut vec3_t,
) -> c_int {
    imports().BotPredictVisiblePosition(origin, areanum, goal, travelflags, target).or_raise()
}

pub fn trap_BotAllocMoveState() -> c_int {
    imports().BotAllocMoveState().or_raise()
}

pub fn trap_BotFreeMoveState(handle: c_int) {
    imports().BotFreeMoveState(handle).or_raise()
}

pub fn trap_BotInitMoveState(handle: c_int, initmove: &bot_initmove_t) {
    imports().BotInitMoveState(handle, initmove).or_raise()
}

pub fn trap_BotChooseBestFightWeapon(weaponstate: c_int, inventory: &[c_int]) -> c_int {
    imports().BotChooseBestFightWeapon(weaponstate, inventory).or_raise()
}

pub fn trap_BotGetWeaponInfo(weaponstate: c_int, weapon: c_int, weaponinfo: &mut weaponinfo_t) {
    imports().BotGetWeaponInfo(weaponstate, weapon, weaponinfo).or_raise()
}

pub fn trap_BotLoadWeaponWeights(weaponstate: c_int, filename: &CStr) -> c_int {
    imports().BotLoadWeaponWeights(weaponstate, filename).or_raise()
}

pub fn trap_BotAllocWeaponState() -> c_int {
    imports().BotAllocWeaponState().or_raise()
}

pub fn trap_BotFreeWeaponState(weaponstate: c_int) {
    imports().BotFreeWeaponState(weaponstate).or_raise()
}

pub fn trap_BotResetWeaponState(weaponstate: c_int) {
    imports().BotResetWeaponState(weaponstate).or_raise()
}

pub fn trap_GeneticParentsAndChildSelection(
    ranks: &mut [f32],
    parent1: &mut c_int,
    parent2: &mut c_int,
    child: &mut c_int,
) -> c_int {
    imports().GeneticParentsAndChildSelection(ranks, parent1, parent2, child).or_raise()
}

// Not declared in g_local.h; defined in g_syscalls.c all the same.
