//! code/ui/ui_syscalls.c (the q3_ui module is built with the new ui's
//! syscalls file, as id's builds are): the ui module's side of the engine
//! interface. id's module passed each call to the engine's variadic
//! `syscall` as a number and intptr_t arguments; here the engine hands the
//! module its imports, q3shared's UiImports trait (VM_Create, through
//! ENTRY), and every trap_ function calls its method. An import's error is
//! raised (the client's call into the module catches it).
//!
//! Every trap_ function of the C file is here, also those q3_ui does not
//! call (they are in the C module too).
//!
//! The trap_ functions are a typed, safe layer: strings in as `&CStr`,
//! out-buffers as `&mut [c_char]` (their length is the size the engine
//! gets), structs by reference, `bool` for qboolean. The display context (ui_shared_h.rs) takes C-ABI callbacks: those
//! are in `dc`, under the C's trap_ names, which the lockstep test compares.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use std::ffi::CStr;

use q3shared::error::OrRaise;
use q3shared::modules::{Slot, UiImports};

/// The client's imports, from VM_Create on
static IMPORTS: Slot<dyn UiImports> = Slot::new();

/// The engine gives the module its imports (VM_Create, through ENTRY)
pub(crate) fn set_imports(imports: &'static &'static dyn UiImports) {
    IMPORTS.set(imports);
}

#[inline(always)]
fn imports() -> &'static dyn UiImports {
    IMPORTS.get()
}

// ---- turning the module's C-style data into the trap layer's types ----

/// A char array's bytes (for trap_FS_Read/trap_FS_Write)
pub use q3shared::q_shared::with_bytes_mut as cwith_bytes_mut;

pub fn trap_Print(string: &CStr) {
    imports().Print(string).or_raise()
}

pub fn trap_Error(string: &CStr) {
    imports().Error(string).or_raise()
}

#[cfg(missionpack)]
pub fn trap_Milliseconds() -> c_int {
    imports().Milliseconds().or_raise()
}

/// The C passes NULL for a cvar it only creates.
pub fn trap_Cvar_Register(cvar: Option<&mut vmCvar_t>, var_name: &CStr, value: &CStr, flags: c_int) {
    imports().Cvar_Register(cvar, var_name, value, flags).or_raise()
}

pub fn trap_Cvar_Update(cvar: &mut vmCvar_t) {
    imports().Cvar_Update(cvar).or_raise()
}

pub fn trap_Cvar_Set(var_name: &CStr, value: &CStr) {
    imports().Cvar_Set(var_name, value).or_raise()
}

pub fn trap_Cvar_VariableValue(var_name: &CStr) -> f32 {
    imports().Cvar_VariableValue(var_name).or_raise()
}

pub fn trap_Cvar_VariableStringBuffer(var_name: &CStr, buffer: &mut [c_char]) {
    imports().Cvar_VariableStringBuffer(var_name, buffer).or_raise()
}

pub fn trap_Cvar_SetValue(var_name: &CStr, value: f32) {
    imports().Cvar_SetValue(var_name, value).or_raise()
}

#[cfg(not(missionpack))]
pub fn trap_Cvar_Reset(name: &CStr) {
    imports().Cvar_Reset(name).or_raise()
}

#[cfg(missionpack)]
pub fn trap_Argc() -> c_int {
    imports().Argc().or_raise()
}

pub fn trap_Argv(n: c_int, buffer: &mut [c_char]) {
    imports().Argv(n, buffer).or_raise()
}

pub fn trap_Cmd_ExecuteText(exec_when: c_int, text: &CStr) {
    imports().Cmd_ExecuteText(exec_when, text).or_raise()
}

/// With no handle (None) the engine only answers the file's length.
pub fn trap_FS_FOpenFile(qpath: &CStr, f: Option<&mut fileHandle_t>, mode: fsMode_t) -> c_int {
    imports().FS_FOpenFile(qpath, f, mode).or_raise()
}

pub fn trap_FS_Read(buffer: &mut [u8], f: fileHandle_t) {
    imports().FS_Read(buffer, f).or_raise()
}

#[cfg(missionpack)]
pub fn trap_FS_Write(buffer: &[u8], f: fileHandle_t) {
    imports().FS_Write(buffer, f).or_raise()
}

pub fn trap_FS_FCloseFile(f: fileHandle_t) {
    imports().FS_FCloseFile(f).or_raise()
}

pub fn trap_FS_GetFileList(path: &CStr, extension: &CStr, listbuf: &mut [c_char]) -> c_int {
    imports().FS_GetFileList(path, extension, listbuf).or_raise()
}


pub fn trap_R_RegisterModel(name: &CStr) -> qhandle_t {
    imports().R_RegisterModel(name).or_raise()
}

pub fn trap_R_RegisterSkin(name: &CStr) -> qhandle_t {
    imports().R_RegisterSkin(name).or_raise()
}

#[cfg(missionpack)]
pub fn trap_R_RegisterFont(fontName: &CStr, pointSize: c_int, font: &mut fontInfo_t) {
    imports().R_RegisterFont(fontName, pointSize, font).or_raise()
}

pub fn trap_R_RegisterShaderNoMip(name: &CStr) -> qhandle_t {
    imports().R_RegisterShaderNoMip(name).or_raise()
}

// also the display context's clearScene
pub fn trap_R_ClearScene() {
    imports().R_ClearScene().or_raise()
}

pub fn trap_R_AddRefEntityToScene(re: &refEntity_t) {
    imports().R_AddRefEntityToScene(re).or_raise()
}


pub fn trap_R_AddLightToScene(org: &vec3_t, intensity: f32, r: f32, g: f32, b: f32) {
    imports().R_AddLightToScene(org, intensity, r, g, b).or_raise()
}

pub fn trap_R_RenderScene(fd: &refdef_t) {
    imports().R_RenderScene(fd).or_raise()
}

/// None: white (NULL in the C)
pub fn trap_R_SetColor(rgba: Option<&vec4_t>) {
    imports().R_SetColor(rgba).or_raise()
}

// also the display context's drawStretchPic
pub fn trap_R_DrawStretchPic(x: f32, y: f32, w: f32, h: f32, s1: f32, t1: f32, s2: f32, t2: f32, hShader: qhandle_t) {
    imports().R_DrawStretchPic(x, y, w, h, s1, t1, s2, t2, hShader).or_raise()
}

#[cfg(missionpack)]
pub fn trap_R_ModelBounds(model: clipHandle_t, mins: &mut vec3_t, maxs: &mut vec3_t) {
    imports().R_ModelBounds(model, mins, maxs).or_raise()
}


pub fn trap_CM_LerpTag(
    tag: &mut orientation_t,
    mod_: clipHandle_t,
    startFrame: c_int,
    endFrame: c_int,
    frac: f32,
    tagName: &CStr,
) -> c_int {
    imports().CM_LerpTag(tag, mod_, startFrame, endFrame, frac, tagName).or_raise()
}

// also the display context's startLocalSound
pub fn trap_S_StartLocalSound(sfx: sfxHandle_t, channelNum: c_int) {
    imports().S_StartLocalSound(sfx, channelNum).or_raise()
}

pub fn trap_S_RegisterSound(sample: &CStr, compressed: bool) -> sfxHandle_t {
    imports().S_RegisterSound(sample, compressed).or_raise()
}

pub fn trap_Key_KeynumToStringBuf(keynum: c_int, buf: &mut [c_char]) {
    imports().Key_KeynumToStringBuf(keynum, buf).or_raise()
}

pub fn trap_Key_GetBindingBuf(keynum: c_int, buf: &mut [c_char]) {
    imports().Key_GetBindingBuf(keynum, buf).or_raise()
}

pub fn trap_Key_SetBinding(keynum: c_int, binding: &CStr) {
    imports().Key_SetBinding(keynum, binding).or_raise()
}

#[cfg(not(missionpack))]
pub fn trap_Key_IsDown(keynum: c_int) -> bool {
    imports().Key_IsDown(keynum).or_raise()
}

pub fn trap_Key_GetOverstrikeMode() -> bool {
    imports().Key_GetOverstrikeMode().or_raise()
}

pub fn trap_Key_SetOverstrikeMode(state: bool) {
    imports().Key_SetOverstrikeMode(state).or_raise()
}

pub fn trap_Key_ClearStates() {
    imports().Key_ClearStates().or_raise()
}

pub fn trap_Key_GetCatcher() -> c_int {
    imports().Key_GetCatcher().or_raise()
}

pub fn trap_Key_SetCatcher(catcher: c_int) {
    imports().Key_SetCatcher(catcher).or_raise()
}

#[cfg(not(missionpack))]
pub fn trap_GetClipboardData(buf: &mut [c_char]) {
    imports().GetClipboardData(buf).or_raise()
}

pub fn trap_GetClientState(state: &mut uiClientState_t) {
    imports().GetClientState(state).or_raise()
}

pub fn trap_GetGlconfig(glconfig: &mut glconfig_t) {
    imports().GetGlconfig(glconfig).or_raise()
}

pub fn trap_GetConfigString(index: c_int, buff: &mut [c_char]) -> c_int {
    imports().GetConfigString(index, buff).or_raise()
}

pub fn trap_LAN_GetServerCount(source: c_int) -> c_int {
    imports().LAN_GetServerCount(source).or_raise()
}

pub fn trap_LAN_GetServerAddressString(source: c_int, n: c_int, buf: &mut [c_char]) {
    imports().LAN_GetServerAddressString(source, n, buf).or_raise()
}

#[cfg(missionpack)]
pub fn trap_LAN_GetServerInfo(source: c_int, n: c_int, buf: &mut [c_char]) {
    imports().LAN_GetServerInfo(source, n, buf).or_raise()
}

#[cfg(missionpack)]
pub fn trap_LAN_GetServerPing(source: c_int, n: c_int) -> c_int {
    imports().LAN_GetServerPing(source, n).or_raise()
}

#[cfg(not(missionpack))]
pub fn trap_LAN_GetPingQueueCount() -> c_int {
    imports().LAN_GetPingQueueCount().or_raise()
}

#[cfg(missionpack)]
/// None, None: the C's (NULL, NULL, 0), which resets the status queries.
pub fn trap_LAN_ServerStatus(serverAddress: Option<&CStr>, serverStatus: Option<&mut [c_char]>) -> c_int {
    imports().LAN_ServerStatus(serverAddress, serverStatus).or_raise()
}

#[cfg(missionpack)]
pub fn trap_LAN_SaveCachedServers() {
    imports().LAN_SaveCachedServers().or_raise()
}

#[cfg(missionpack)]
pub fn trap_LAN_LoadCachedServers() {
    imports().LAN_LoadCachedServers().or_raise()
}

#[cfg(missionpack)]
pub fn trap_LAN_ResetPings(n: c_int) {
    imports().LAN_ResetPings(n).or_raise()
}

#[cfg(not(missionpack))]
pub fn trap_LAN_ClearPing(n: c_int) {
    imports().LAN_ClearPing(n).or_raise()
}

#[cfg(not(missionpack))]
pub fn trap_LAN_GetPing(n: c_int, buf: &mut [c_char], pingtime: &mut c_int) {
    imports().LAN_GetPing(n, buf, pingtime).or_raise()
}

#[cfg(not(missionpack))]
pub fn trap_LAN_GetPingInfo(n: c_int, buf: &mut [c_char]) {
    imports().LAN_GetPingInfo(n, buf).or_raise()
}

#[cfg(missionpack)]
pub fn trap_LAN_MarkServerVisible(source: c_int, n: c_int, visible: bool) {
    imports().LAN_MarkServerVisible(source, n, visible).or_raise()
}

#[cfg(missionpack)]
pub fn trap_LAN_ServerIsVisible(source: c_int, n: c_int) -> c_int {
    imports().LAN_ServerIsVisible(source, n).or_raise()
}

#[cfg(missionpack)]
pub fn trap_LAN_UpdateVisiblePings(source: c_int) -> bool {
    imports().LAN_UpdateVisiblePings(source).or_raise()
}

#[cfg(missionpack)]
pub fn trap_LAN_AddServer(source: c_int, name: &CStr, addr: &CStr) -> c_int {
    imports().LAN_AddServer(source, name, addr).or_raise()
}

#[cfg(missionpack)]
pub fn trap_LAN_RemoveServer(source: c_int, addr: &CStr) {
    imports().LAN_RemoveServer(source, addr).or_raise()
}

#[cfg(missionpack)]
pub fn trap_LAN_CompareServers(source: c_int, sortKey: c_int, sortDir: c_int, s1: c_int, s2: c_int) -> c_int {
    imports().LAN_CompareServers(source, sortKey, sortDir, s1, s2).or_raise()
}

#[cfg(not(missionpack))]
pub fn trap_MemoryRemaining() -> c_int {
    imports().MemoryRemaining().or_raise()
}

pub fn trap_GetCDKey(buf: &mut [c_char]) {
    imports().GetCDKey(buf).or_raise()
}

pub fn trap_SetCDKey(buf: &CStr) {
    imports().SetCDKey(buf).or_raise()
}


#[cfg(missionpack)]
pub fn trap_PC_LoadSource(filename: &CStr) -> c_int {
    imports().PC_LoadSource(filename).or_raise()
}

#[cfg(missionpack)]
pub fn trap_PC_FreeSource(handle: c_int) -> c_int {
    imports().PC_FreeSource(handle).or_raise()
}

// ui_shared (q3uishared) calls this one and trap_PC_SourceFileAndLine in
// both q3ui-mp and q3cgame-mp: its call shapes fit both crates' wrappers
#[cfg(missionpack)]
pub fn trap_PC_ReadToken(handle: c_int, pc_token: &mut pc_token_t) -> c_int {
    imports().PC_ReadToken(handle, pc_token).or_raise()
}

#[cfg(missionpack)]
/// `filename`: room for the engine's file name (the C's MAX_QPATH chars)
pub fn trap_PC_SourceFileAndLine(handle: c_int, filename: &mut [c_char], line: &mut c_int) -> c_int {
    imports().PC_SourceFileAndLine(handle, filename, line).or_raise()
}

// also the display context's stopBackgroundTrack
#[cfg(missionpack)]
pub fn trap_S_StopBackgroundTrack() {
    imports().S_StopBackgroundTrack().or_raise()
}

#[cfg(missionpack)]
pub fn trap_S_StartBackgroundTrack(intro: &CStr, loop_: &CStr) {
    imports().S_StartBackgroundTrack(intro, loop_).or_raise()
}

#[cfg(missionpack)]
pub fn trap_RealTime(qtime: &mut qtime_t) -> c_int {
    imports().RealTime(qtime).or_raise()
}

#[cfg(missionpack)]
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

#[cfg(missionpack)]
pub fn trap_CIN_StopCinematic(handle: c_int) -> e_status {
    imports().CIN_StopCinematic(handle).or_raise()
}

#[cfg(missionpack)]
pub fn trap_CIN_RunCinematic(handle: c_int) -> e_status {
    imports().CIN_RunCinematic(handle).or_raise()
}

#[cfg(missionpack)]
pub fn trap_CIN_DrawCinematic(handle: c_int) {
    imports().CIN_DrawCinematic(handle).or_raise()
}

#[cfg(missionpack)]
pub fn trap_CIN_SetExtents(handle: c_int, x: c_int, y: c_int, w: c_int, h: c_int) {
    imports().CIN_SetExtents(handle, x, y, w, h).or_raise()
}

#[cfg(missionpack)]
pub fn trap_R_RemapShader(oldShader: &CStr, newShader: &CStr, timeOffset: &CStr) {
    imports().R_RemapShader(oldShader, newShader, timeOffset).or_raise()
}

/// chksum None: NULL in the C (no checksum to check)
pub fn trap_VerifyCDKey(key: &CStr, chksum: Option<&CStr>) -> bool {
    imports().VerifyCDKey(key, chksum).or_raise()
}

pub fn trap_SetPbClStatus(status: c_int) {
    imports().SetPbClStatus(status).or_raise()
}
