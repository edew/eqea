//! code/ui/ui_syscalls.c (the q3_ui module is built with the new ui's
//! syscalls file, see CMakeLists.txt): the ui module's side of the engine
//! interface. The engine hands dllEntry its variadic
//! `intptr_t syscall(intptr_t, ...)` (VM_DllSyscall in code/qcommon/vm.c),
//! and every trap_ function passes its call number and arguments through it.
//!
//! Each argument goes out as an `intptr_t`: ints sign-extended, pointers as
//! they are, floats as their bits (PASSFLOAT). The C passes ints as ints to
//! the variadic, which leaves the upper half of the register unspecified;
//! the engine reads only the low 32 bits of those, so the two agree. A float
//! result comes back as its bits in the low 32 bits.
//!
//! Every trap_ function of the C file is here, also those q3_ui does not
//! call (they are in the C module too).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

type Syscall = unsafe extern "C" fn(arg: isize, ...) -> isize;

/// The C starts this at (intptr_t)-1, so a trap before dllEntry jumps to
/// address -1; here it aborts.
static mut syscall_: Option<Syscall> = None;

#[inline(always)]
unsafe fn syscall_fn() -> Syscall {
    match syscall_ {
        Some(f) => f,
        None => std::process::abort(),
    }
}

macro_rules! syscall {
    ($($a:expr),+ $(,)?) => { syscall_fn()($($a),+) };
}

#[no_mangle]
pub unsafe extern "C" fn dllEntry(syscallptr: Option<Syscall>) {
    syscall_ = syscallptr;
}

#[no_mangle]
pub extern "C" fn PASSFLOAT(x: f32) -> c_int {
    let floatTemp: f32 = x;
    floatTemp.to_bits() as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_Print(string: *const c_char) {
    syscall!(UI_PRINT as isize, string as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Error(string: *const c_char) {
    syscall!(UI_ERROR as isize, string as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Milliseconds() -> c_int {
    syscall!(UI_MILLISECONDS as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_Cvar_Register(cvar: *mut vmCvar_t, var_name: *const c_char, value: *const c_char, flags: c_int) {
    syscall!(UI_CVAR_REGISTER as isize, cvar as isize, var_name as isize, value as isize, flags as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Cvar_Update(cvar: *mut vmCvar_t) {
    syscall!(UI_CVAR_UPDATE as isize, cvar as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Cvar_Set(var_name: *const c_char, value: *const c_char) {
    syscall!(UI_CVAR_SET as isize, var_name as isize, value as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Cvar_VariableValue(var_name: *const c_char) -> f32 {
    let temp: c_int = syscall!(UI_CVAR_VARIABLEVALUE as isize, var_name as isize) as c_int;
    f32::from_bits(temp as u32)
}

#[no_mangle]
pub unsafe extern "C" fn trap_Cvar_VariableStringBuffer(var_name: *const c_char, buffer: *mut c_char, bufsize: c_int) {
    syscall!(UI_CVAR_VARIABLESTRINGBUFFER as isize, var_name as isize, buffer as isize, bufsize as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Cvar_SetValue(var_name: *const c_char, value: f32) {
    syscall!(UI_CVAR_SETVALUE as isize, var_name as isize, PASSFLOAT(value) as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Cvar_Reset(name: *const c_char) {
    syscall!(UI_CVAR_RESET as isize, name as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Cvar_Create(var_name: *const c_char, var_value: *const c_char, flags: c_int) {
    syscall!(UI_CVAR_CREATE as isize, var_name as isize, var_value as isize, flags as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Cvar_InfoStringBuffer(bit: c_int, buffer: *mut c_char, bufsize: c_int) {
    syscall!(UI_CVAR_INFOSTRINGBUFFER as isize, bit as isize, buffer as isize, bufsize as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Argc() -> c_int {
    syscall!(UI_ARGC as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_Argv(n: c_int, buffer: *mut c_char, bufferLength: c_int) {
    syscall!(UI_ARGV as isize, n as isize, buffer as isize, bufferLength as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Cmd_ExecuteText(exec_when: c_int, text: *const c_char) {
    syscall!(UI_CMD_EXECUTETEXT as isize, exec_when as isize, text as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_FS_FOpenFile(qpath: *const c_char, f: *mut fileHandle_t, mode: fsMode_t) -> c_int {
    syscall!(UI_FS_FOPENFILE as isize, qpath as isize, f as isize, mode as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_FS_Read(buffer: *mut c_void, len: c_int, f: fileHandle_t) {
    syscall!(UI_FS_READ as isize, buffer as isize, len as isize, f as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_FS_Write(buffer: *const c_void, len: c_int, f: fileHandle_t) {
    syscall!(UI_FS_WRITE as isize, buffer as isize, len as isize, f as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_FS_FCloseFile(f: fileHandle_t) {
    syscall!(UI_FS_FCLOSEFILE as isize, f as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_FS_GetFileList(path: *const c_char, extension: *const c_char, listbuf: *mut c_char, bufsize: c_int) -> c_int {
    syscall!(UI_FS_GETFILELIST as isize, path as isize, extension as isize, listbuf as isize, bufsize as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_FS_Seek(f: fileHandle_t, offset: c_long, origin: c_int) -> c_int {
    syscall!(UI_FS_SEEK as isize, f as isize, offset as isize, origin as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_RegisterModel(name: *const c_char) -> qhandle_t {
    syscall!(UI_R_REGISTERMODEL as isize, name as isize) as qhandle_t
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_RegisterSkin(name: *const c_char) -> qhandle_t {
    syscall!(UI_R_REGISTERSKIN as isize, name as isize) as qhandle_t
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_RegisterFont(fontName: *const c_char, pointSize: c_int, font: *mut fontInfo_t) {
    syscall!(UI_R_REGISTERFONT as isize, fontName as isize, pointSize as isize, font as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_RegisterShaderNoMip(name: *const c_char) -> qhandle_t {
    syscall!(UI_R_REGISTERSHADERNOMIP as isize, name as isize) as qhandle_t
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_ClearScene() {
    syscall!(UI_R_CLEARSCENE as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_AddRefEntityToScene(re: *const refEntity_t) {
    syscall!(UI_R_ADDREFENTITYTOSCENE as isize, re as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_AddPolyToScene(hShader: qhandle_t, numVerts: c_int, verts: *const polyVert_t) {
    syscall!(UI_R_ADDPOLYTOSCENE as isize, hShader as isize, numVerts as isize, verts as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_AddLightToScene(org: *const vec_t, intensity: f32, r: f32, g: f32, b: f32) {
    syscall!(UI_R_ADDLIGHTTOSCENE as isize, org as isize, PASSFLOAT(intensity) as isize, PASSFLOAT(r) as isize, PASSFLOAT(g) as isize, PASSFLOAT(b) as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_RenderScene(fd: *const refdef_t) {
    syscall!(UI_R_RENDERSCENE as isize, fd as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_SetColor(rgba: *const f32) {
    syscall!(UI_R_SETCOLOR as isize, rgba as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_DrawStretchPic(x: f32, y: f32, w: f32, h: f32, s1: f32, t1: f32, s2: f32, t2: f32, hShader: qhandle_t) {
    syscall!(UI_R_DRAWSTRETCHPIC as isize, PASSFLOAT(x) as isize, PASSFLOAT(y) as isize, PASSFLOAT(w) as isize, PASSFLOAT(h) as isize, PASSFLOAT(s1) as isize, PASSFLOAT(t1) as isize, PASSFLOAT(s2) as isize, PASSFLOAT(t2) as isize, hShader as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_ModelBounds(model: clipHandle_t, mins: *mut vec_t, maxs: *mut vec_t) {
    syscall!(UI_R_MODELBOUNDS as isize, model as isize, mins as isize, maxs as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_UpdateScreen() {
    syscall!(UI_UPDATESCREEN as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_CM_LerpTag(tag: *mut orientation_t, mod_: clipHandle_t, startFrame: c_int, endFrame: c_int, frac: f32, tagName: *const c_char) -> c_int {
    syscall!(UI_CM_LERPTAG as isize, tag as isize, mod_ as isize, startFrame as isize, endFrame as isize, PASSFLOAT(frac) as isize, tagName as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_S_StartLocalSound(sfx: sfxHandle_t, channelNum: c_int) {
    syscall!(UI_S_STARTLOCALSOUND as isize, sfx as isize, channelNum as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_S_RegisterSound(sample: *const c_char, compressed: qboolean) -> sfxHandle_t {
    syscall!(UI_S_REGISTERSOUND as isize, sample as isize, compressed as isize) as sfxHandle_t
}

#[no_mangle]
pub unsafe extern "C" fn trap_Key_KeynumToStringBuf(keynum: c_int, buf: *mut c_char, buflen: c_int) {
    syscall!(UI_KEY_KEYNUMTOSTRINGBUF as isize, keynum as isize, buf as isize, buflen as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Key_GetBindingBuf(keynum: c_int, buf: *mut c_char, buflen: c_int) {
    syscall!(UI_KEY_GETBINDINGBUF as isize, keynum as isize, buf as isize, buflen as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Key_SetBinding(keynum: c_int, binding: *const c_char) {
    syscall!(UI_KEY_SETBINDING as isize, keynum as isize, binding as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Key_IsDown(keynum: c_int) -> qboolean {
    syscall!(UI_KEY_ISDOWN as isize, keynum as isize) as qboolean
}

#[no_mangle]
pub unsafe extern "C" fn trap_Key_GetOverstrikeMode() -> qboolean {
    syscall!(UI_KEY_GETOVERSTRIKEMODE as isize) as qboolean
}

#[no_mangle]
pub unsafe extern "C" fn trap_Key_SetOverstrikeMode(state: qboolean) {
    syscall!(UI_KEY_SETOVERSTRIKEMODE as isize, state as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Key_ClearStates() {
    syscall!(UI_KEY_CLEARSTATES as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_Key_GetCatcher() -> c_int {
    syscall!(UI_KEY_GETCATCHER as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_Key_SetCatcher(catcher: c_int) {
    syscall!(UI_KEY_SETCATCHER as isize, catcher as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_GetClipboardData(buf: *mut c_char, bufsize: c_int) {
    syscall!(UI_GETCLIPBOARDDATA as isize, buf as isize, bufsize as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_GetClientState(state: *mut uiClientState_t) {
    syscall!(UI_GETCLIENTSTATE as isize, state as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_GetGlconfig(glconfig: *mut glconfig_t) {
    syscall!(UI_GETGLCONFIG as isize, glconfig as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_GetConfigString(index: c_int, buff: *mut c_char, buffsize: c_int) -> c_int {
    syscall!(UI_GETCONFIGSTRING as isize, index as isize, buff as isize, buffsize as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_LAN_GetServerCount(source: c_int) -> c_int {
    syscall!(UI_LAN_GETSERVERCOUNT as isize, source as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_LAN_GetServerAddressString(source: c_int, n: c_int, buf: *mut c_char, buflen: c_int) {
    syscall!(UI_LAN_GETSERVERADDRESSSTRING as isize, source as isize, n as isize, buf as isize, buflen as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_LAN_GetServerInfo(source: c_int, n: c_int, buf: *mut c_char, buflen: c_int) {
    syscall!(UI_LAN_GETSERVERINFO as isize, source as isize, n as isize, buf as isize, buflen as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_LAN_GetServerPing(source: c_int, n: c_int) -> c_int {
    syscall!(UI_LAN_GETSERVERPING as isize, source as isize, n as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_LAN_GetPingQueueCount() -> c_int {
    syscall!(UI_LAN_GETPINGQUEUECOUNT as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_LAN_ServerStatus(serverAddress: *const c_char, serverStatus: *mut c_char, maxLen: c_int) -> c_int {
    syscall!(UI_LAN_SERVERSTATUS as isize, serverAddress as isize, serverStatus as isize, maxLen as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_LAN_SaveCachedServers() {
    syscall!(UI_LAN_SAVECACHEDSERVERS as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_LAN_LoadCachedServers() {
    syscall!(UI_LAN_LOADCACHEDSERVERS as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_LAN_ResetPings(n: c_int) {
    syscall!(UI_LAN_RESETPINGS as isize, n as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_LAN_ClearPing(n: c_int) {
    syscall!(UI_LAN_CLEARPING as isize, n as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_LAN_GetPing(n: c_int, buf: *mut c_char, buflen: c_int, pingtime: *mut c_int) {
    syscall!(UI_LAN_GETPING as isize, n as isize, buf as isize, buflen as isize, pingtime as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_LAN_GetPingInfo(n: c_int, buf: *mut c_char, buflen: c_int) {
    syscall!(UI_LAN_GETPINGINFO as isize, n as isize, buf as isize, buflen as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_LAN_MarkServerVisible(source: c_int, n: c_int, visible: qboolean) {
    syscall!(UI_LAN_MARKSERVERVISIBLE as isize, source as isize, n as isize, visible as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_LAN_ServerIsVisible(source: c_int, n: c_int) -> c_int {
    syscall!(UI_LAN_SERVERISVISIBLE as isize, source as isize, n as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_LAN_UpdateVisiblePings(source: c_int) -> qboolean {
    syscall!(UI_LAN_UPDATEVISIBLEPINGS as isize, source as isize) as qboolean
}

#[no_mangle]
pub unsafe extern "C" fn trap_LAN_AddServer(source: c_int, name: *const c_char, addr: *const c_char) -> c_int {
    syscall!(UI_LAN_ADDSERVER as isize, source as isize, name as isize, addr as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_LAN_RemoveServer(source: c_int, addr: *const c_char) {
    syscall!(UI_LAN_REMOVESERVER as isize, source as isize, addr as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_LAN_CompareServers(source: c_int, sortKey: c_int, sortDir: c_int, s1: c_int, s2: c_int) -> c_int {
    syscall!(UI_LAN_COMPARESERVERS as isize, source as isize, sortKey as isize, sortDir as isize, s1 as isize, s2 as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_MemoryRemaining() -> c_int {
    syscall!(UI_MEMORY_REMAINING as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_GetCDKey(buf: *mut c_char, buflen: c_int) {
    syscall!(UI_GET_CDKEY as isize, buf as isize, buflen as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_SetCDKey(buf: *mut c_char) {
    syscall!(UI_SET_CDKEY as isize, buf as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_PC_AddGlobalDefine(define: *mut c_char) -> c_int {
    syscall!(UI_PC_ADD_GLOBAL_DEFINE as isize, define as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_PC_LoadSource(filename: *const c_char) -> c_int {
    syscall!(UI_PC_LOAD_SOURCE as isize, filename as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_PC_FreeSource(handle: c_int) -> c_int {
    syscall!(UI_PC_FREE_SOURCE as isize, handle as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_PC_ReadToken(handle: c_int, pc_token: *mut pc_token_t) -> c_int {
    syscall!(UI_PC_READ_TOKEN as isize, handle as isize, pc_token as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_PC_SourceFileAndLine(handle: c_int, filename: *mut c_char, line: *mut c_int) -> c_int {
    syscall!(UI_PC_SOURCE_FILE_AND_LINE as isize, handle as isize, filename as isize, line as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_S_StopBackgroundTrack() {
    syscall!(UI_S_STOPBACKGROUNDTRACK as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_S_StartBackgroundTrack(intro: *const c_char, loop_: *const c_char) {
    syscall!(UI_S_STARTBACKGROUNDTRACK as isize, intro as isize, loop_ as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_RealTime(qtime: *mut qtime_t) -> c_int {
    syscall!(UI_REAL_TIME as isize, qtime as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_CIN_PlayCinematic(arg0: *const c_char, xpos: c_int, ypos: c_int, width: c_int, height: c_int, bits: c_int) -> c_int {
    syscall!(UI_CIN_PLAYCINEMATIC as isize, arg0 as isize, xpos as isize, ypos as isize, width as isize, height as isize, bits as isize) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn trap_CIN_StopCinematic(handle: c_int) -> e_status {
    syscall!(UI_CIN_STOPCINEMATIC as isize, handle as isize) as e_status
}

#[no_mangle]
pub unsafe extern "C" fn trap_CIN_RunCinematic(handle: c_int) -> e_status {
    syscall!(UI_CIN_RUNCINEMATIC as isize, handle as isize) as e_status
}

#[no_mangle]
pub unsafe extern "C" fn trap_CIN_DrawCinematic(handle: c_int) {
    syscall!(UI_CIN_DRAWCINEMATIC as isize, handle as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_CIN_SetExtents(handle: c_int, x: c_int, y: c_int, w: c_int, h: c_int) {
    syscall!(UI_CIN_SETEXTENTS as isize, handle as isize, x as isize, y as isize, w as isize, h as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_R_RemapShader(oldShader: *const c_char, newShader: *const c_char, timeOffset: *const c_char) {
    syscall!(UI_R_REMAP_SHADER as isize, oldShader as isize, newShader as isize, timeOffset as isize);
}

#[no_mangle]
pub unsafe extern "C" fn trap_VerifyCDKey(key: *const c_char, chksum: *const c_char) -> qboolean {
    syscall!(UI_VERIFY_CDKEY as isize, key as isize, chksum as isize) as qboolean
}

#[no_mangle]
pub unsafe extern "C" fn trap_SetPbClStatus(status: c_int) {
    syscall!(UI_SET_PBCLSTATUS as isize, status as isize);
}

