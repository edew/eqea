//! cg_syscalls.c: the cgame module's side of the engine interface. The
//! engine hands dllEntry its variadic `intptr_t syscall(intptr_t, ...)`
//! (VM_DllSyscall in code/qcommon/vm.c), and every trap_ function passes
//! its call number and arguments through it.
//!
//! Each argument goes out as an `intptr_t`: ints sign-extended, pointers
//! as they are, floats as their bits (PASSFLOAT). The C passes ints as
//! ints to the variadic, which leaves the upper half of the register
//! unspecified; the engine reads only the low 32 bits of those, so the two
//! agree. A result the C returns as an int is the low 32 bits of the
//! engine's.
//!
//! The functions the headers do not declare (trap_RemoveCommand,
//! trap_CM_TempCapsuleModel, trap_CM_CapsuleTrace,
//! trap_CM_TransformedCapsuleTrace, trap_R_AddAdditiveLightToScene,
//! trap_RealTime, trap_R_inPVS) are exported all the same, as the C
//! defines them with external linkage.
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
pub unsafe extern "C" fn trap_Print(fmt: *const c_char) {
    syscall!(CG_PRINT as isize, fmt as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Error(fmt: *const c_char) {
    syscall!(CG_ERROR as isize, fmt as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Milliseconds() -> c_int {
    syscall!(CG_MILLISECONDS as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_Cvar_Register(vmCvar: *mut vmCvar_t, varName: *const c_char, defaultValue: *const c_char, flags: c_int) {
    syscall!(CG_CVAR_REGISTER as isize, vmCvar as isize, varName as isize, defaultValue as isize, flags as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Cvar_Update(vmCvar: *mut vmCvar_t) {
    syscall!(CG_CVAR_UPDATE as isize, vmCvar as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Cvar_Set(var_name: *const c_char, value: *const c_char) {
    syscall!(CG_CVAR_SET as isize, var_name as isize, value as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Cvar_VariableStringBuffer(var_name: *const c_char, buffer: *mut c_char, bufsize: c_int) {
    syscall!(CG_CVAR_VARIABLESTRINGBUFFER as isize, var_name as isize, buffer as isize, bufsize as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Argc() -> c_int {
    syscall!(CG_ARGC as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_Argv(n: c_int, buffer: *mut c_char, bufferLength: c_int) {
    syscall!(CG_ARGV as isize, n as isize, buffer as isize, bufferLength as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Args(buffer: *mut c_char, bufferLength: c_int) {
    syscall!(CG_ARGS as isize, buffer as isize, bufferLength as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_FS_FOpenFile(qpath: *const c_char, f: *mut fileHandle_t, mode: fsMode_t) -> c_int {
    syscall!(CG_FS_FOPENFILE as isize, qpath as isize, f as isize, mode as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_FS_Read(buffer: *mut c_void, len: c_int, f: fileHandle_t) {
    syscall!(CG_FS_READ as isize, buffer as isize, len as isize, f as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_FS_Write(buffer: *const c_void, len: c_int, f: fileHandle_t) {
    syscall!(CG_FS_WRITE as isize, buffer as isize, len as isize, f as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_FS_FCloseFile(f: fileHandle_t) {
    syscall!(CG_FS_FCLOSEFILE as isize, f as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_FS_Seek(f: fileHandle_t, offset: c_long, origin: c_int) -> c_int {
    syscall!(CG_FS_SEEK as isize, f as isize, offset as isize, origin as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_SendConsoleCommand(text: *const c_char) {
    syscall!(CG_SENDCONSOLECOMMAND as isize, text as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_AddCommand(cmdName: *const c_char) {
    syscall!(CG_ADDCOMMAND as isize, cmdName as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_RemoveCommand(cmdName: *const c_char) {
    syscall!(CG_REMOVECOMMAND as isize, cmdName as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_SendClientCommand(s: *const c_char) {
    syscall!(CG_SENDCLIENTCOMMAND as isize, s as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_UpdateScreen() {
    syscall!(CG_UPDATESCREEN as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_CM_LoadMap(mapname: *const c_char) {
    syscall!(CG_CM_LOADMAP as isize, mapname as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_CM_NumInlineModels() -> c_int {
    syscall!(CG_CM_NUMINLINEMODELS as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_CM_InlineModel(index: c_int) -> clipHandle_t {
    syscall!(CG_CM_INLINEMODEL as isize, index as isize) as clipHandle_t
}

#[no_mangle]
pub unsafe extern "C" fn trap_CM_TempBoxModel(mins: *const vec_t, maxs: *const vec_t) -> clipHandle_t {
    syscall!(CG_CM_TEMPBOXMODEL as isize, mins as isize, maxs as isize) as clipHandle_t
}

#[no_mangle]
pub unsafe extern "C" fn trap_CM_TempCapsuleModel(mins: *const vec_t, maxs: *const vec_t) -> clipHandle_t {
    syscall!(CG_CM_TEMPCAPSULEMODEL as isize, mins as isize, maxs as isize) as clipHandle_t
}

#[no_mangle]
pub unsafe extern "C" fn trap_CM_PointContents(p: *const vec_t, model: clipHandle_t) -> c_int {
    syscall!(CG_CM_POINTCONTENTS as isize, p as isize, model as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_CM_TransformedPointContents(p: *const vec_t, model: clipHandle_t, origin: *const vec_t, angles: *const vec_t) -> c_int {
    syscall!(CG_CM_TRANSFORMEDPOINTCONTENTS as isize, p as isize, model as isize, origin as isize, angles as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_CM_BoxTrace(results: *mut trace_t, start: *const vec_t, end: *const vec_t, mins: *const vec_t, maxs: *const vec_t, model: clipHandle_t, brushmask: c_int) {
    syscall!(CG_CM_BOXTRACE as isize, results as isize, start as isize, end as isize, mins as isize, maxs as isize, model as isize, brushmask as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_CM_CapsuleTrace(results: *mut trace_t, start: *const vec_t, end: *const vec_t, mins: *const vec_t, maxs: *const vec_t, model: clipHandle_t, brushmask: c_int) {
    syscall!(CG_CM_CAPSULETRACE as isize, results as isize, start as isize, end as isize, mins as isize, maxs as isize, model as isize, brushmask as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_CM_TransformedBoxTrace(results: *mut trace_t, start: *const vec_t, end: *const vec_t, mins: *const vec_t, maxs: *const vec_t, model: clipHandle_t, brushmask: c_int, origin: *const vec_t, angles: *const vec_t) {
    syscall!(CG_CM_TRANSFORMEDBOXTRACE as isize, results as isize, start as isize, end as isize, mins as isize, maxs as isize, model as isize, brushmask as isize, origin as isize, angles as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_CM_TransformedCapsuleTrace(results: *mut trace_t, start: *const vec_t, end: *const vec_t, mins: *const vec_t, maxs: *const vec_t, model: clipHandle_t, brushmask: c_int, origin: *const vec_t, angles: *const vec_t) {
    syscall!(CG_CM_TRANSFORMEDCAPSULETRACE as isize, results as isize, start as isize, end as isize, mins as isize, maxs as isize, model as isize, brushmask as isize, origin as isize, angles as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_CM_MarkFragments(numPoints: c_int, points: *const vec3_t, projection: *const vec_t, maxPoints: c_int, pointBuffer: *mut vec_t, maxFragments: c_int, fragmentBuffer: *mut markFragment_t) -> c_int {
    syscall!(CG_CM_MARKFRAGMENTS as isize, numPoints as isize, points as isize, projection as isize, maxPoints as isize, pointBuffer as isize, maxFragments as isize, fragmentBuffer as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_S_StartSound(origin: *mut vec_t, entityNum: c_int, entchannel: c_int, sfx: sfxHandle_t) {
    syscall!(CG_S_STARTSOUND as isize, origin as isize, entityNum as isize, entchannel as isize, sfx as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_S_StartLocalSound(sfx: sfxHandle_t, channelNum: c_int) {
    syscall!(CG_S_STARTLOCALSOUND as isize, sfx as isize, channelNum as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_S_ClearLoopingSounds(killall: qboolean) {
    syscall!(CG_S_CLEARLOOPINGSOUNDS as isize, killall as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_S_AddLoopingSound(entityNum: c_int, origin: *const vec_t, velocity: *const vec_t, sfx: sfxHandle_t) {
    syscall!(CG_S_ADDLOOPINGSOUND as isize, entityNum as isize, origin as isize, velocity as isize, sfx as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_S_AddRealLoopingSound(entityNum: c_int, origin: *const vec_t, velocity: *const vec_t, sfx: sfxHandle_t) {
    syscall!(CG_S_ADDREALLOOPINGSOUND as isize, entityNum as isize, origin as isize, velocity as isize, sfx as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_S_StopLoopingSound(entityNum: c_int) {
    syscall!(CG_S_STOPLOOPINGSOUND as isize, entityNum as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_S_UpdateEntityPosition(entityNum: c_int, origin: *const vec_t) {
    syscall!(CG_S_UPDATEENTITYPOSITION as isize, entityNum as isize, origin as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_S_Respatialize(entityNum: c_int, origin: *const vec_t, axis: *mut vec3_t, inwater: c_int) {
    syscall!(CG_S_RESPATIALIZE as isize, entityNum as isize, origin as isize, axis as isize, inwater as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_S_RegisterSound(sample: *const c_char, compressed: qboolean) -> sfxHandle_t {
    syscall!(CG_S_REGISTERSOUND as isize, sample as isize, compressed as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_S_StartBackgroundTrack(intro: *const c_char, loop_: *const c_char) {
    syscall!(CG_S_STARTBACKGROUNDTRACK as isize, intro as isize, loop_ as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_LoadWorldMap(mapname: *const c_char) {
    syscall!(CG_R_LOADWORLDMAP as isize, mapname as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_RegisterModel(name: *const c_char) -> qhandle_t {
    syscall!(CG_R_REGISTERMODEL as isize, name as isize) as qhandle_t
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_RegisterSkin(name: *const c_char) -> qhandle_t {
    syscall!(CG_R_REGISTERSKIN as isize, name as isize) as qhandle_t
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_RegisterShader(name: *const c_char) -> qhandle_t {
    syscall!(CG_R_REGISTERSHADER as isize, name as isize) as qhandle_t
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_RegisterShaderNoMip(name: *const c_char) -> qhandle_t {
    syscall!(CG_R_REGISTERSHADERNOMIP as isize, name as isize) as qhandle_t
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_RegisterFont(fontName: *const c_char, pointSize: c_int, font: *mut fontInfo_t) {
    syscall!(CG_R_REGISTERFONT as isize, fontName as isize, pointSize as isize, font as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_ClearScene() {
    syscall!(CG_R_CLEARSCENE as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_AddRefEntityToScene(re: *const refEntity_t) {
    syscall!(CG_R_ADDREFENTITYTOSCENE as isize, re as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_AddPolyToScene(hShader: qhandle_t, numVerts: c_int, verts: *const polyVert_t) {
    syscall!(CG_R_ADDPOLYTOSCENE as isize, hShader as isize, numVerts as isize, verts as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_AddPolysToScene(hShader: qhandle_t, numVerts: c_int, verts: *const polyVert_t, num: c_int) {
    syscall!(CG_R_ADDPOLYSTOSCENE as isize, hShader as isize, numVerts as isize, verts as isize, num as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_LightForPoint(point: *mut vec_t, ambientLight: *mut vec_t, directedLight: *mut vec_t, lightDir: *mut vec_t) -> c_int {
    syscall!(CG_R_LIGHTFORPOINT as isize, point as isize, ambientLight as isize, directedLight as isize, lightDir as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_AddLightToScene(org: *const vec_t, intensity: f32, r: f32, g: f32, b: f32) {
    syscall!(CG_R_ADDLIGHTTOSCENE as isize, org as isize, PASSFLOAT(intensity) as isize, PASSFLOAT(r) as isize, PASSFLOAT(g) as isize, PASSFLOAT(b) as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_AddAdditiveLightToScene(org: *const vec_t, intensity: f32, r: f32, g: f32, b: f32) {
    syscall!(CG_R_ADDADDITIVELIGHTTOSCENE as isize, org as isize, PASSFLOAT(intensity) as isize, PASSFLOAT(r) as isize, PASSFLOAT(g) as isize, PASSFLOAT(b) as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_RenderScene(fd: *const refdef_t) {
    syscall!(CG_R_RENDERSCENE as isize, fd as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_SetColor(rgba: *const f32) {
    syscall!(CG_R_SETCOLOR as isize, rgba as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_DrawStretchPic(x: f32, y: f32, w: f32, h: f32, s1: f32, t1: f32, s2: f32, t2: f32, hShader: qhandle_t) {
    syscall!(CG_R_DRAWSTRETCHPIC as isize, PASSFLOAT(x) as isize, PASSFLOAT(y) as isize, PASSFLOAT(w) as isize, PASSFLOAT(h) as isize, PASSFLOAT(s1) as isize, PASSFLOAT(t1) as isize, PASSFLOAT(s2) as isize, PASSFLOAT(t2) as isize, hShader as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_ModelBounds(model: clipHandle_t, mins: *mut vec_t, maxs: *mut vec_t) {
    syscall!(CG_R_MODELBOUNDS as isize, model as isize, mins as isize, maxs as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_LerpTag(tag: *mut orientation_t, mod_: clipHandle_t, startFrame: c_int, endFrame: c_int, frac: f32, tagName: *const c_char) -> c_int {
    syscall!(CG_R_LERPTAG as isize, tag as isize, mod_ as isize, startFrame as isize, endFrame as isize, PASSFLOAT(frac) as isize, tagName as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_RemapShader(oldShader: *const c_char, newShader: *const c_char, timeOffset: *const c_char) {
    syscall!(CG_R_REMAP_SHADER as isize, oldShader as isize, newShader as isize, timeOffset as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_GetGlconfig(glconfig: *mut glconfig_t) {
    syscall!(CG_GETGLCONFIG as isize, glconfig as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_GetGameState(gamestate: *mut gameState_t) {
    syscall!(CG_GETGAMESTATE as isize, gamestate as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_GetCurrentSnapshotNumber(snapshotNumber: *mut c_int, serverTime: *mut c_int) {
    syscall!(CG_GETCURRENTSNAPSHOTNUMBER as isize, snapshotNumber as isize, serverTime as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_GetSnapshot(snapshotNumber: c_int, snapshot: *mut snapshot_t) -> qboolean {
    syscall!(CG_GETSNAPSHOT as isize, snapshotNumber as isize, snapshot as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_GetServerCommand(serverCommandNumber: c_int) -> qboolean {
    syscall!(CG_GETSERVERCOMMAND as isize, serverCommandNumber as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_GetCurrentCmdNumber() -> c_int {
    syscall!(CG_GETCURRENTCMDNUMBER as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_GetUserCmd(cmdNumber: c_int, ucmd: *mut usercmd_t) -> qboolean {
    syscall!(CG_GETUSERCMD as isize, cmdNumber as isize, ucmd as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_SetUserCmdValue(stateValue: c_int, sensitivityScale: f32) {
    syscall!(CG_SETUSERCMDVALUE as isize, stateValue as isize, PASSFLOAT(sensitivityScale) as isize);
}

#[no_mangle]
pub unsafe extern "C" fn testPrintInt(string: *mut c_char, i: c_int) {
    syscall!(CG_TESTPRINTINT as isize, string as isize, i as isize);
}

#[no_mangle]
pub unsafe extern "C" fn testPrintFloat(string: *mut c_char, f: f32) {
    syscall!(CG_TESTPRINTFLOAT as isize, string as isize, PASSFLOAT(f) as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_MemoryRemaining() -> c_int {
    syscall!(CG_MEMORY_REMAINING as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_Key_IsDown(keynum: c_int) -> qboolean {
    syscall!(CG_KEY_ISDOWN as isize, keynum as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_Key_GetCatcher() -> c_int {
    syscall!(CG_KEY_GETCATCHER as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_Key_SetCatcher(catcher: c_int) {
    syscall!(CG_KEY_SETCATCHER as isize, catcher as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Key_GetKey(binding: *const c_char) -> c_int {
    syscall!(CG_KEY_GETKEY as isize, binding as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_PC_AddGlobalDefine(define: *mut c_char) -> c_int {
    syscall!(CG_PC_ADD_GLOBAL_DEFINE as isize, define as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_PC_LoadSource(filename: *const c_char) -> c_int {
    syscall!(CG_PC_LOAD_SOURCE as isize, filename as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_PC_FreeSource(handle: c_int) -> c_int {
    syscall!(CG_PC_FREE_SOURCE as isize, handle as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_PC_ReadToken(handle: c_int, pc_token: *mut pc_token_t) -> c_int {
    syscall!(CG_PC_READ_TOKEN as isize, handle as isize, pc_token as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_PC_SourceFileAndLine(handle: c_int, filename: *mut c_char, line: *mut c_int) -> c_int {
    syscall!(CG_PC_SOURCE_FILE_AND_LINE as isize, handle as isize, filename as isize, line as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_S_StopBackgroundTrack() {
    syscall!(CG_S_STOPBACKGROUNDTRACK as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_RealTime(qtime: *mut qtime_t) -> c_int {
    syscall!(CG_REAL_TIME as isize, qtime as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_SnapVector(v: *mut f32) {
    syscall!(CG_SNAPVECTOR as isize, v as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_CIN_PlayCinematic(arg0: *const c_char, xpos: c_int, ypos: c_int, width: c_int, height: c_int, bits: c_int) -> c_int {
    syscall!(CG_CIN_PLAYCINEMATIC as isize, arg0 as isize, xpos as isize, ypos as isize, width as isize, height as isize, bits as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_CIN_StopCinematic(handle: c_int) -> e_status {
    syscall!(CG_CIN_STOPCINEMATIC as isize, handle as isize) as e_status
}

#[no_mangle]
pub unsafe extern "C" fn trap_CIN_RunCinematic(handle: c_int) -> e_status {
    syscall!(CG_CIN_RUNCINEMATIC as isize, handle as isize) as e_status
}

#[no_mangle]
pub unsafe extern "C" fn trap_CIN_DrawCinematic(handle: c_int) {
    syscall!(CG_CIN_DRAWCINEMATIC as isize, handle as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_CIN_SetExtents(handle: c_int, x: c_int, y: c_int, w: c_int, h: c_int) {
    syscall!(CG_CIN_SETEXTENTS as isize, handle as isize, x as isize, y as isize, w as isize, h as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_GetEntityToken(buffer: *mut c_char, bufferSize: c_int) -> qboolean {
    syscall!(CG_GET_ENTITY_TOKEN as isize, buffer as isize, bufferSize as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_inPVS(p1: *const vec_t, p2: *const vec_t) -> qboolean {
    syscall!(CG_R_INPVS as isize, p1 as isize, p2 as isize) as qboolean
}

