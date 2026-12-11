//! cg_syscalls.c: the cgame module's side of the engine interface. id's
//! module passed each call to the engine's variadic `syscall` as a number
//! and intptr_t arguments; here the engine hands the module its imports,
//! q3shared's CgameImports trait (VM_Create, through ENTRY), and every
//! trap_ function calls its method. An import's error is raised (the
//! client's call into the module catches it).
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
use q3shared::error::OrRaise;
use q3shared::modules::{CgameImports, Slot};

/// The client's imports, from VM_Create on
static IMPORTS: Slot<dyn CgameImports> = Slot::new();

/// The engine gives the module its imports (VM_Create, through ENTRY)
pub(crate) fn set_imports(imports: &'static &'static dyn CgameImports) {
    IMPORTS.set(imports);
}

#[inline(always)]
fn imports() -> &'static dyn CgameImports {
    IMPORTS.get()
}

pub use std::ffi::CStr;

#[inline(always)]
pub unsafe fn cstr<'a>(p: *const c_char) -> &'a CStr {
    debug_assert!(!p.is_null());
    CStr::from_ptr(p)
}
/// The vec3_t at `p` (not NULL).
#[inline(always)]
pub unsafe fn vec3<'a>(p: *const vec_t) -> &'a vec3_t {
    &*(p as *const vec3_t)
}
#[inline(always)]
pub unsafe fn vec3_mut<'a>(p: *mut vec_t) -> &'a mut vec3_t {
    &mut *(p as *mut vec3_t)
}
/// The vec3_t at `p`, or None for NULL.
#[inline(always)]
pub unsafe fn vec3_opt<'a>(p: *const vec_t) -> Option<&'a vec3_t> {
    (p as *const vec3_t).as_ref()
}
/// The vec4_t at `p`, or None for NULL.
#[inline(always)]
pub unsafe fn vec4_opt<'a>(p: *const vec_t) -> Option<&'a vec4_t> {
    (p as *const vec4_t).as_ref()
}
/// The `n` chars at `p`, an out-buffer of the C's size `n`.
#[inline(always)]
pub unsafe fn buf_mut<'a>(p: *mut c_char, n: c_int) -> &'a mut [c_char] {
    std::slice::from_raw_parts_mut(p, n as usize)
}

pub fn trap_Print(text: &CStr) {
    imports().Print(text).or_raise()
}

pub fn trap_Error(text: &CStr) {
    imports().Error(text).or_raise()
}

pub fn trap_Milliseconds() -> c_int {
    imports().Milliseconds().or_raise()
}

pub fn trap_Cvar_Register(vmCvar: Option<&mut vmCvar_t>, varName: &CStr, defaultValue: &CStr, flags: c_int) {
    imports().Cvar_Register(vmCvar, varName, defaultValue, flags).or_raise()
}

pub fn trap_Cvar_Update(vmCvar: &mut vmCvar_t) {
    imports().Cvar_Update(vmCvar).or_raise()
}

pub fn trap_Cvar_Set(var_name: &CStr, value: &CStr) {
    imports().Cvar_Set(var_name, value).or_raise()
}

pub fn trap_Cvar_VariableStringBuffer(var_name: &CStr, buffer: &mut [c_char]) {
    imports().Cvar_VariableStringBuffer(var_name, buffer).or_raise()
}

pub fn trap_Argc() -> c_int {
    imports().Argc().or_raise()
}

pub fn trap_Argv(n: c_int, buffer: &mut [c_char]) {
    imports().Argv(n, buffer).or_raise()
}

pub fn trap_Args(buffer: &mut [c_char]) {
    imports().Args(buffer).or_raise()
}

/// `f` None asks only for the length (the C's NULL).
pub fn trap_FS_FOpenFile(qpath: &CStr, f: Option<&mut fileHandle_t>, mode: fsMode_t) -> c_int {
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

pub fn trap_FS_Seek(f: fileHandle_t, offset: c_long, origin: c_int) -> c_int {
    imports().FS_Seek(f, offset, origin).or_raise()
}

pub fn trap_SendConsoleCommand(text: &CStr) {
    imports().SendConsoleCommand(text).or_raise()
}

pub fn trap_AddCommand(cmdName: &CStr) {
    imports().AddCommand(cmdName).or_raise()
}

pub fn trap_RemoveCommand(cmdName: &CStr) {
    imports().RemoveCommand(cmdName).or_raise()
}

pub fn trap_SendClientCommand(text: &CStr) {
    imports().SendClientCommand(text).or_raise()
}

pub fn trap_UpdateScreen() {
    imports().UpdateScreen().or_raise()
}

pub fn trap_CM_LoadMap(mapname: &CStr) {
    imports().CM_LoadMap(mapname).or_raise()
}

pub fn trap_CM_NumInlineModels() -> c_int {
    imports().CM_NumInlineModels().or_raise()
}

pub fn trap_CM_InlineModel(index: c_int) -> clipHandle_t {
    imports().CM_InlineModel(index).or_raise()
}

pub fn trap_CM_TempBoxModel(mins: &vec3_t, maxs: &vec3_t) -> clipHandle_t {
    imports().CM_TempBoxModel(mins, maxs).or_raise()
}

pub fn trap_CM_TempCapsuleModel(mins: &vec3_t, maxs: &vec3_t) -> clipHandle_t {
    imports().CM_TempCapsuleModel(mins, maxs).or_raise()
}

pub fn trap_CM_PointContents(p: &vec3_t, model: clipHandle_t) -> c_int {
    imports().CM_PointContents(p, model).or_raise()
}

pub fn trap_CM_TransformedPointContents(p: &vec3_t, model: clipHandle_t, origin: &vec3_t, angles: &vec3_t) -> c_int {
    imports().CM_TransformedPointContents(p, model, origin, angles).or_raise()
}

/// `mins`/`maxs` None is the C's NULL (a point trace).
pub fn trap_CM_BoxTrace(
    results: &mut trace_t,
    start: &vec3_t,
    end: &vec3_t,
    mins: Option<&vec3_t>,
    maxs: Option<&vec3_t>,
    model: clipHandle_t,
    brushmask: c_int,
) {
    imports().CM_BoxTrace(results, start, end, mins, maxs, model, brushmask).or_raise()
}

pub fn trap_CM_CapsuleTrace(
    results: &mut trace_t,
    start: &vec3_t,
    end: &vec3_t,
    mins: Option<&vec3_t>,
    maxs: Option<&vec3_t>,
    model: clipHandle_t,
    brushmask: c_int,
) {
    imports().CM_CapsuleTrace(results, start, end, mins, maxs, model, brushmask).or_raise()
}

pub fn trap_CM_TransformedBoxTrace(
    results: &mut trace_t,
    start: &vec3_t,
    end: &vec3_t,
    mins: Option<&vec3_t>,
    maxs: Option<&vec3_t>,
    model: clipHandle_t,
    brushmask: c_int,
    origin: &vec3_t,
    angles: &vec3_t,
) {
    imports().CM_TransformedBoxTrace(results, start, end, mins, maxs, model, brushmask, origin, angles).or_raise()
}

pub fn trap_CM_TransformedCapsuleTrace(
    results: &mut trace_t,
    start: &vec3_t,
    end: &vec3_t,
    mins: Option<&vec3_t>,
    maxs: Option<&vec3_t>,
    model: clipHandle_t,
    brushmask: c_int,
    origin: &vec3_t,
    angles: &vec3_t,
) {
    imports().CM_TransformedCapsuleTrace(results, start, end, mins, maxs, model, brushmask, origin, angles).or_raise()
}

/// numPoints, maxPoints and maxFragments are the slices' lengths.
pub fn trap_CM_MarkFragments(
    points: &[vec3_t],
    projection: &vec3_t,
    pointBuffer: &mut [vec3_t],
    fragmentBuffer: &mut [markFragment_t],
) -> c_int {
    imports().CM_MarkFragments(points, projection, pointBuffer, fragmentBuffer).or_raise()
}

/// `origin` None is the C's NULL (the entity's own origin).
pub fn trap_S_StartSound(origin: Option<&vec3_t>, entityNum: c_int, entchannel: c_int, sfx: sfxHandle_t) {
    imports().S_StartSound(origin, entityNum, entchannel, sfx).or_raise()
}

pub fn trap_S_StartLocalSound(sfx: sfxHandle_t, channelNum: c_int) {
    imports().S_StartLocalSound(sfx, channelNum).or_raise()
}

pub fn trap_S_ClearLoopingSounds(killall: bool) {
    imports().S_ClearLoopingSounds(killall).or_raise()
}

pub fn trap_S_AddLoopingSound(entityNum: c_int, origin: &vec3_t, velocity: &vec3_t, sfx: sfxHandle_t) {
    imports().S_AddLoopingSound(entityNum, origin, velocity, sfx).or_raise()
}

pub fn trap_S_AddRealLoopingSound(entityNum: c_int, origin: &vec3_t, velocity: &vec3_t, sfx: sfxHandle_t) {
    imports().S_AddRealLoopingSound(entityNum, origin, velocity, sfx).or_raise()
}

pub fn trap_S_StopLoopingSound(entityNum: c_int) {
    imports().S_StopLoopingSound(entityNum).or_raise()
}

pub fn trap_S_UpdateEntityPosition(entityNum: c_int, origin: &vec3_t) {
    imports().S_UpdateEntityPosition(entityNum, origin).or_raise()
}

pub fn trap_S_Respatialize(entityNum: c_int, origin: &vec3_t, axis: &[vec3_t; 3], inwater: c_int) {
    imports().S_Respatialize(entityNum, origin, axis, inwater).or_raise()
}

pub fn trap_S_RegisterSound(sample: &CStr, compressed: bool) -> sfxHandle_t {
    imports().S_RegisterSound(sample, compressed).or_raise()
}

pub fn trap_S_StartBackgroundTrack(intro: &CStr, loop_: &CStr) {
    imports().S_StartBackgroundTrack(intro, loop_).or_raise()
}

pub fn trap_R_LoadWorldMap(mapname: &CStr) {
    imports().R_LoadWorldMap(mapname).or_raise()
}

pub fn trap_R_RegisterModel(name: &CStr) -> qhandle_t {
    imports().R_RegisterModel(name).or_raise()
}

pub fn trap_R_RegisterSkin(name: &CStr) -> qhandle_t {
    imports().R_RegisterSkin(name).or_raise()
}

pub fn trap_R_RegisterShader(name: &CStr) -> qhandle_t {
    imports().R_RegisterShader(name).or_raise()
}

pub fn trap_R_RegisterShaderNoMip(name: &CStr) -> qhandle_t {
    imports().R_RegisterShaderNoMip(name).or_raise()
}

pub fn trap_R_RegisterFont(fontName: &CStr, pointSize: c_int, font: &mut fontInfo_t) {
    imports().R_RegisterFont(fontName, pointSize, font).or_raise()
}

pub fn trap_R_ClearScene() {
    imports().R_ClearScene().or_raise()
}

pub fn trap_R_AddRefEntityToScene(re: &refEntity_t) {
    imports().R_AddRefEntityToScene(re).or_raise()
}

/// numVerts is the slice's length.
pub fn trap_R_AddPolyToScene(hShader: qhandle_t, verts: &[polyVert_t]) {
    imports().R_AddPolyToScene(hShader, verts).or_raise()
}

pub fn trap_R_AddLightToScene(org: &vec3_t, intensity: f32, r: f32, g: f32, b: f32) {
    imports().R_AddLightToScene(org, intensity, r, g, b).or_raise()
}

pub fn trap_R_AddAdditiveLightToScene(org: &vec3_t, intensity: f32, r: f32, g: f32, b: f32) {
    imports().R_AddAdditiveLightToScene(org, intensity, r, g, b).or_raise()
}

pub fn trap_R_RenderScene(fd: &refdef_t) {
    imports().R_RenderScene(fd).or_raise()
}

/// `rgba` None is the C's NULL (back to white).
pub fn trap_R_SetColor(rgba: Option<&vec4_t>) {
    imports().R_SetColor(rgba).or_raise()
}

pub fn trap_R_DrawStretchPic(x: f32, y: f32, w: f32, h: f32, s1: f32, t1: f32, s2: f32, t2: f32, hShader: qhandle_t) {
    imports().R_DrawStretchPic(x, y, w, h, s1, t1, s2, t2, hShader).or_raise()
}

pub fn trap_R_ModelBounds(model: clipHandle_t, mins: &mut vec3_t, maxs: &mut vec3_t) {
    imports().R_ModelBounds(model, mins, maxs).or_raise()
}

pub fn trap_R_LerpTag(
    tag: &mut orientation_t,
    mod_: clipHandle_t,
    startFrame: c_int,
    endFrame: c_int,
    frac: f32,
    tagName: &CStr,
) -> c_int {
    imports().R_LerpTag(tag, mod_, startFrame, endFrame, frac, tagName).or_raise()
}

pub fn trap_R_RemapShader(oldShader: &CStr, newShader: &CStr, timeOffset: &CStr) {
    imports().R_RemapShader(oldShader, newShader, timeOffset).or_raise()
}

pub fn trap_GetGlconfig(glconfig: &mut glconfig_t) {
    imports().GetGlconfig(glconfig).or_raise()
}

pub fn trap_GetGameState(gamestate: &mut gameState_t) {
    imports().GetGameState(gamestate).or_raise()
}

pub fn trap_GetCurrentSnapshotNumber(snapshotNumber: &mut c_int, serverTime: &mut c_int) {
    imports().GetCurrentSnapshotNumber(snapshotNumber, serverTime).or_raise()
}

pub fn trap_GetSnapshot(snapshotNumber: c_int, snapshot: &mut snapshot_t) -> bool {
    imports().GetSnapshot(snapshotNumber, snapshot).or_raise()
}

pub fn trap_GetServerCommand(serverCommandNumber: c_int) -> bool {
    imports().GetServerCommand(serverCommandNumber).or_raise()
}

pub fn trap_GetCurrentCmdNumber() -> c_int {
    imports().GetCurrentCmdNumber().or_raise()
}

pub fn trap_GetUserCmd(cmdNumber: c_int, ucmd: &mut usercmd_t) -> bool {
    imports().GetUserCmd(cmdNumber, ucmd).or_raise()
}

pub fn trap_SetUserCmdValue(stateValue: c_int, sensitivityScale: f32) {
    imports().SetUserCmdValue(stateValue, sensitivityScale).or_raise()
}

pub fn trap_MemoryRemaining() -> c_int {
    imports().MemoryRemaining().or_raise()
}

pub fn trap_Key_IsDown(keynum: c_int) -> bool {
    imports().Key_IsDown(keynum).or_raise()
}

pub fn trap_Key_GetCatcher() -> c_int {
    imports().Key_GetCatcher().or_raise()
}

pub fn trap_Key_SetCatcher(catcher: c_int) {
    imports().Key_SetCatcher(catcher).or_raise()
}

pub fn trap_Key_GetKey(binding: &CStr) -> c_int {
    imports().Key_GetKey(binding).or_raise()
}

pub fn trap_PC_AddGlobalDefine(define: &CStr) -> c_int {
    imports().PC_AddGlobalDefine(define).or_raise()
}

pub fn trap_PC_LoadSource(filename: &CStr) -> c_int {
    imports().PC_LoadSource(filename).or_raise()
}

pub fn trap_PC_FreeSource(handle: c_int) -> c_int {
    imports().PC_FreeSource(handle).or_raise()
}

// ui_shared (q3uishared, compiled into q3cgame-mp and q3ui-mp) calls these
// two with these shapes: `trap_PC_ReadToken(handle, &mut token) == 0` and
// `trap_PC_SourceFileAndLine(handle, filename.as_mut_ptr(), &mut line)`.

pub fn trap_PC_ReadToken(handle: c_int, pc_token: &mut pc_token_t) -> c_int {
    imports().PC_ReadToken(handle, pc_token).or_raise()
}

/// `filename` takes up to MAX_QPATH chars (the engine's botlib copies the
/// source's name with strcpy).
pub unsafe fn trap_PC_SourceFileAndLine(handle: c_int, filename: *mut c_char, line: &mut c_int) -> c_int {
    imports().PC_SourceFileAndLine(handle, filename, line).or_raise()
}

pub fn trap_S_StopBackgroundTrack() {
    imports().S_StopBackgroundTrack().or_raise()
}

pub fn trap_RealTime(qtime: &mut qtime_t) -> c_int {
    imports().RealTime(qtime).or_raise()
}

// q3bg's bg_pmove (shared with q3game) calls it with a raw pointer
pub unsafe fn trap_SnapVector(v: *mut f32) {
    imports().SnapVector(&mut *(v as *mut vec3_t)).or_raise()
}

pub fn trap_CIN_PlayCinematic(
    arg0: &CStr,
    xpos: c_int,
    ypos: c_int,
    width: c_int,
    height: c_int,
    bits: c_int,
) -> c_int {
    imports().CIN_PlayCinematic(arg0, xpos, ypos, width, height, bits).or_raise()
}

pub fn trap_CIN_StopCinematic(handle: c_int) -> e_status {
    imports().CIN_StopCinematic(handle).or_raise()
}

pub fn trap_CIN_RunCinematic(handle: c_int) -> e_status {
    imports().CIN_RunCinematic(handle).or_raise()
}

pub fn trap_CIN_DrawCinematic(handle: c_int) {
    imports().CIN_DrawCinematic(handle).or_raise()
}

pub fn trap_CIN_SetExtents(handle: c_int, x: c_int, y: c_int, w: c_int, h: c_int) {
    imports().CIN_SetExtents(handle, x, y, w, h).or_raise()
}

pub fn trap_GetEntityToken(buffer: &mut [c_char]) -> bool {
    imports().GetEntityToken(buffer).or_raise()
}

pub fn trap_R_inPVS(p1: &vec3_t, p2: &vec3_t) -> bool {
    imports().R_inPVS(p1, p2).or_raise()
}

/// The display context's callbacks (ui_shared's displayContextDef_t) that
/// are traps: C-ABI adapters with the traps' names and the C's raw
/// signatures.
#[cfg(missionpack)]
pub mod dc {
    use super::*;

    pub unsafe extern "C-unwind" fn trap_R_RegisterShaderNoMip(name: *const c_char) -> qhandle_t {
        super::trap_R_RegisterShaderNoMip(cstr(name))
    }
    pub unsafe extern "C-unwind" fn trap_R_SetColor(rgba: *const vec_t) {
        super::trap_R_SetColor(vec4_opt(rgba))
    }
    pub unsafe extern "C-unwind" fn trap_R_DrawStretchPic(
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        s1: f32,
        t1: f32,
        s2: f32,
        t2: f32,
        hShader: qhandle_t,
    ) {
        super::trap_R_DrawStretchPic(x, y, w, h, s1, t1, s2, t2, hShader)
    }
    pub unsafe extern "C-unwind" fn trap_R_RegisterModel(name: *const c_char) -> qhandle_t {
        super::trap_R_RegisterModel(cstr(name))
    }
    pub unsafe extern "C-unwind" fn trap_R_ModelBounds(model: clipHandle_t, mins: *mut vec_t, maxs: *mut vec_t) {
        super::trap_R_ModelBounds(model, vec3_mut(mins), vec3_mut(maxs))
    }
    pub unsafe extern "C-unwind" fn trap_R_ClearScene() {
        super::trap_R_ClearScene()
    }
    pub unsafe extern "C-unwind" fn trap_R_AddRefEntityToScene(re: *const refEntity_t) {
        super::trap_R_AddRefEntityToScene(&*re)
    }
    pub unsafe extern "C-unwind" fn trap_R_RenderScene(fd: *const refdef_t) {
        super::trap_R_RenderScene(&*fd)
    }
    pub unsafe extern "C-unwind" fn trap_R_RegisterFont(
        fontName: *const c_char,
        pointSize: c_int,
        font: *mut fontInfo_t,
    ) {
        super::trap_R_RegisterFont(cstr(fontName), pointSize, &mut *font)
    }
    pub unsafe extern "C-unwind" fn trap_Cvar_Set(var_name: *const c_char, value: *const c_char) {
        super::trap_Cvar_Set(cstr(var_name), cstr(value))
    }
    pub unsafe extern "C-unwind" fn trap_Cvar_VariableStringBuffer(
        var_name: *const c_char,
        buffer: *mut c_char,
        bufsize: c_int,
    ) {
        super::trap_Cvar_VariableStringBuffer(cstr(var_name), buf_mut(buffer, bufsize))
    }
    pub unsafe extern "C-unwind" fn trap_S_StartLocalSound(sfx: sfxHandle_t, channelNum: c_int) {
        super::trap_S_StartLocalSound(sfx, channelNum)
    }
    pub unsafe extern "C-unwind" fn trap_S_RegisterSound(sample: *const c_char, compressed: qboolean) -> sfxHandle_t {
        super::trap_S_RegisterSound(cstr(sample), compressed != 0)
    }
    pub unsafe extern "C-unwind" fn trap_S_StartBackgroundTrack(intro: *const c_char, loop_: *const c_char) {
        super::trap_S_StartBackgroundTrack(cstr(intro), cstr(loop_))
    }
    pub unsafe extern "C-unwind" fn trap_S_StopBackgroundTrack() {
        super::trap_S_StopBackgroundTrack()
    }
}
