//! code/ui/ui_syscalls.c (the q3_ui module is built with the new ui's
//! syscalls file, as id's builds are): the ui module's side of the engine
//! interface. The engine hands dllEntry its system call
//! function (id's variadic `intptr_t syscall(intptr_t, ...)`, VM_DllSyscall
//! in code/qcommon/vm.c; here a Rust function taking the 16 arguments as an
//! array), and every trap_ function passes its call number and arguments
//! through it.
//!
//! Each argument goes out as an `intptr_t`: ints sign-extended, pointers as
//! they are, floats as their bits (PASSFLOAT). The C passes ints as ints to
//! the variadic, which leaves the upper half of the register unspecified,
//! and the arguments a call does not take are garbage; the engine reads
//! only the low 32 bits of those ints, and only the arguments the call
//! takes, so the two agree. A float result comes back as its bits in the
//! low 32 bits.
//!
//! Every trap_ function of the C file is here, also those q3_ui does not
//! call (they are in the C module too).
//!
//! The trap_ functions are a typed, safe layer: strings in as `&CStr`,
//! out-buffers as `&mut [c_char]` (their length is the size the engine
//! gets), structs by reference, `bool` for qboolean. Only this file knows
//! the int encoding; every call passes the engine the same values as the
//! C's. The display context (ui_shared_h.rs) takes C-ABI callbacks: those
//! are in `dc`, under the C's trap_ names, which the lockstep test compares.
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

pub extern "C-unwind" fn PASSFLOAT(x: f32) -> c_int {
    let floatTemp: f32 = x;
    floatTemp.to_bits() as c_int
}

// ---- turning the module's C-style data into the trap layer's types ----

/// The NUL-terminated string at the start of a char array (to its first
/// NUL). Panics on an unterminated array, which the C would read past.
pub fn cstr(a: &[c_char]) -> &CStr {
    // SAFETY: c_char and u8 have the same size and alignment
    let b = unsafe { std::slice::from_raw_parts(a.as_ptr() as *const u8, a.len()) };
    match CStr::from_bytes_until_nul(b) {
        Ok(s) => s,
        Err(_) => panic!("unterminated string"),
    }
}

/// The C string at p.
///
/// # Safety
/// p is non-null and points to a NUL-terminated string that outlives 'a.
pub unsafe fn cstr_ptr<'a>(p: *const c_char) -> &'a CStr {
    CStr::from_ptr(p)
}

/// The out-buffer of n chars at p.
///
/// # Safety
/// p is non-null and points to n writable chars that outlive 'a.
pub unsafe fn cbuf<'a>(p: *mut c_char, n: c_int) -> &'a mut [c_char] {
    std::slice::from_raw_parts_mut(p, n as usize)
}

/// A char array's bytes (for trap_FS_Read/trap_FS_Write).
pub fn cbytes_mut(a: &mut [c_char]) -> &mut [u8] {
    // SAFETY: c_char and u8 have the same size and alignment
    unsafe { std::slice::from_raw_parts_mut(a.as_mut_ptr() as *mut u8, a.len()) }
}

/// A plain-data value's bytes (for trap_FS_Read/trap_FS_Write).
///
/// # Safety
/// Every byte pattern is a valid T (ints, floats and arrays of them).
pub unsafe fn pod_bytes_mut<T>(t: &mut T) -> &mut [u8] {
    std::slice::from_raw_parts_mut(t as *mut T as *mut u8, size_of::<T>())
}

/// The vec4_t at p, None for NULL (trap_R_SetColor's colours).
///
/// # Safety
/// p is NULL or points to 4 floats that outlive 'a.
pub unsafe fn v4<'a>(p: *const f32) -> Option<&'a vec4_t> {
    (p as *const vec4_t).as_ref()
}

fn opt_str(s: Option<&CStr>) -> isize {
    s.map_or(0, |s| s.as_ptr() as isize)
}

// ---- the traps ----

/// The engine call, every trap's one unsafe step: the engine reads and
/// writes only what the arguments describe (the wrappers pass it valid
/// strings, and buffers with their lengths).
macro_rules! sys {
    ($($a:expr),+ $(,)?) => {
        unsafe { syscall!($($a),+) }
    };
}

pub fn trap_Print(string: &CStr) {
    sys!(UI_PRINT as isize, string.as_ptr() as isize);
}

pub fn trap_Error(string: &CStr) {
    sys!(UI_ERROR as isize, string.as_ptr() as isize);
}

pub fn trap_Milliseconds() -> c_int {
    sys!(UI_MILLISECONDS as isize) as c_int
}

/// The C passes NULL for a cvar it only creates.
pub fn trap_Cvar_Register(cvar: Option<&mut vmCvar_t>, var_name: &CStr, value: &CStr, flags: c_int) {
    let cvar = cvar.map_or(null_mut(), |c| c as *mut vmCvar_t);
    sys!(UI_CVAR_REGISTER as isize, cvar as isize, var_name.as_ptr() as isize, value.as_ptr() as isize, flags as isize);
}

pub fn trap_Cvar_Update(cvar: &mut vmCvar_t) {
    sys!(UI_CVAR_UPDATE as isize, cvar as *mut vmCvar_t as isize);
}

pub fn trap_Cvar_Set(var_name: &CStr, value: &CStr) {
    sys!(UI_CVAR_SET as isize, var_name.as_ptr() as isize, value.as_ptr() as isize);
}

pub fn trap_Cvar_VariableValue(var_name: &CStr) -> f32 {
    let temp: c_int = sys!(UI_CVAR_VARIABLEVALUE as isize, var_name.as_ptr() as isize) as c_int;
    f32::from_bits(temp as u32)
}

pub fn trap_Cvar_VariableStringBuffer(var_name: &CStr, buffer: &mut [c_char]) {
    sys!(
        UI_CVAR_VARIABLESTRINGBUFFER as isize,
        var_name.as_ptr() as isize,
        buffer.as_mut_ptr() as isize,
        buffer.len() as c_int as isize
    );
}

pub fn trap_Cvar_SetValue(var_name: &CStr, value: f32) {
    sys!(UI_CVAR_SETVALUE as isize, var_name.as_ptr() as isize, PASSFLOAT(value) as isize);
}

pub fn trap_Cvar_Reset(name: &CStr) {
    sys!(UI_CVAR_RESET as isize, name.as_ptr() as isize);
}

pub fn trap_Argc() -> c_int {
    sys!(UI_ARGC as isize) as c_int
}

pub fn trap_Argv(n: c_int, buffer: &mut [c_char]) {
    sys!(UI_ARGV as isize, n as isize, buffer.as_mut_ptr() as isize, buffer.len() as c_int as isize);
}

pub fn trap_Cmd_ExecuteText(exec_when: c_int, text: &CStr) {
    sys!(UI_CMD_EXECUTETEXT as isize, exec_when as isize, text.as_ptr() as isize);
}

/// With no handle (None) the engine only answers the file's length.
pub fn trap_FS_FOpenFile(qpath: &CStr, f: Option<&mut fileHandle_t>, mode: fsMode_t) -> c_int {
    let f = f.map_or(null_mut(), |f| f as *mut fileHandle_t);
    sys!(UI_FS_FOPENFILE as isize, qpath.as_ptr() as isize, f as isize, mode as c_int as isize) as c_int
}

pub fn trap_FS_Read(buffer: &mut [u8], f: fileHandle_t) {
    sys!(UI_FS_READ as isize, buffer.as_mut_ptr() as isize, buffer.len() as c_int as isize, f as isize);
}

pub fn trap_FS_Write(buffer: &[u8], f: fileHandle_t) {
    sys!(UI_FS_WRITE as isize, buffer.as_ptr() as isize, buffer.len() as c_int as isize, f as isize);
}

pub fn trap_FS_FCloseFile(f: fileHandle_t) {
    sys!(UI_FS_FCLOSEFILE as isize, f as isize);
}

pub fn trap_FS_GetFileList(path: &CStr, extension: &CStr, listbuf: &mut [c_char]) -> c_int {
    sys!(
        UI_FS_GETFILELIST as isize,
        path.as_ptr() as isize,
        extension.as_ptr() as isize,
        listbuf.as_mut_ptr() as isize,
        listbuf.len() as c_int as isize
    ) as c_int
}

pub fn trap_FS_Seek(f: fileHandle_t, offset: c_long, origin: c_int) -> c_int {
    sys!(UI_FS_SEEK as isize, f as isize, offset as isize, origin as isize) as c_int
}

pub fn trap_R_RegisterModel(name: &CStr) -> qhandle_t {
    sys!(UI_R_REGISTERMODEL as isize, name.as_ptr() as isize) as qhandle_t
}

pub fn trap_R_RegisterSkin(name: &CStr) -> qhandle_t {
    sys!(UI_R_REGISTERSKIN as isize, name.as_ptr() as isize) as qhandle_t
}

pub fn trap_R_RegisterFont(fontName: &CStr, pointSize: c_int, font: &mut fontInfo_t) {
    sys!(UI_R_REGISTERFONT as isize, fontName.as_ptr() as isize, pointSize as isize, font as *mut fontInfo_t as isize);
}

pub fn trap_R_RegisterShaderNoMip(name: &CStr) -> qhandle_t {
    sys!(UI_R_REGISTERSHADERNOMIP as isize, name.as_ptr() as isize) as qhandle_t
}

// also the display context's clearScene
pub extern "C-unwind" fn trap_R_ClearScene() {
    sys!(UI_R_CLEARSCENE as isize);
}

pub fn trap_R_AddRefEntityToScene(re: &refEntity_t) {
    sys!(UI_R_ADDREFENTITYTOSCENE as isize, re as *const refEntity_t as isize);
}

pub fn trap_R_AddPolyToScene(hShader: qhandle_t, verts: &[polyVert_t]) {
    sys!(UI_R_ADDPOLYTOSCENE as isize, hShader as isize, verts.len() as c_int as isize, verts.as_ptr() as isize);
}

pub fn trap_R_AddLightToScene(org: &vec3_t, intensity: f32, r: f32, g: f32, b: f32) {
    sys!(
        UI_R_ADDLIGHTTOSCENE as isize,
        org.as_ptr() as isize,
        PASSFLOAT(intensity) as isize,
        PASSFLOAT(r) as isize,
        PASSFLOAT(g) as isize,
        PASSFLOAT(b) as isize
    );
}

pub fn trap_R_RenderScene(fd: &refdef_t) {
    sys!(UI_R_RENDERSCENE as isize, fd as *const refdef_t as isize);
}

/// None: white (NULL in the C)
pub fn trap_R_SetColor(rgba: Option<&vec4_t>) {
    let rgba = rgba.map_or(null(), |c| c.as_ptr());
    sys!(UI_R_SETCOLOR as isize, rgba as isize);
}

// also the display context's drawStretchPic
pub extern "C-unwind" fn trap_R_DrawStretchPic(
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
    sys!(
        UI_R_DRAWSTRETCHPIC as isize,
        PASSFLOAT(x) as isize,
        PASSFLOAT(y) as isize,
        PASSFLOAT(w) as isize,
        PASSFLOAT(h) as isize,
        PASSFLOAT(s1) as isize,
        PASSFLOAT(t1) as isize,
        PASSFLOAT(s2) as isize,
        PASSFLOAT(t2) as isize,
        hShader as isize
    );
}

pub fn trap_R_ModelBounds(model: clipHandle_t, mins: &mut vec3_t, maxs: &mut vec3_t) {
    sys!(UI_R_MODELBOUNDS as isize, model as isize, mins.as_mut_ptr() as isize, maxs.as_mut_ptr() as isize);
}

pub fn trap_UpdateScreen() {
    sys!(UI_UPDATESCREEN as isize);
}

pub fn trap_CM_LerpTag(
    tag: &mut orientation_t,
    mod_: clipHandle_t,
    startFrame: c_int,
    endFrame: c_int,
    frac: f32,
    tagName: &CStr,
) -> c_int {
    sys!(
        UI_CM_LERPTAG as isize,
        tag as *mut orientation_t as isize,
        mod_ as isize,
        startFrame as isize,
        endFrame as isize,
        PASSFLOAT(frac) as isize,
        tagName.as_ptr() as isize
    ) as c_int
}

// also the display context's startLocalSound
pub extern "C-unwind" fn trap_S_StartLocalSound(sfx: sfxHandle_t, channelNum: c_int) {
    sys!(UI_S_STARTLOCALSOUND as isize, sfx as isize, channelNum as isize);
}

pub fn trap_S_RegisterSound(sample: &CStr, compressed: bool) -> sfxHandle_t {
    sys!(UI_S_REGISTERSOUND as isize, sample.as_ptr() as isize, compressed as isize) as sfxHandle_t
}

pub fn trap_Key_KeynumToStringBuf(keynum: c_int, buf: &mut [c_char]) {
    sys!(UI_KEY_KEYNUMTOSTRINGBUF as isize, keynum as isize, buf.as_mut_ptr() as isize, buf.len() as c_int as isize);
}

pub fn trap_Key_GetBindingBuf(keynum: c_int, buf: &mut [c_char]) {
    sys!(UI_KEY_GETBINDINGBUF as isize, keynum as isize, buf.as_mut_ptr() as isize, buf.len() as c_int as isize);
}

pub fn trap_Key_SetBinding(keynum: c_int, binding: &CStr) {
    sys!(UI_KEY_SETBINDING as isize, keynum as isize, binding.as_ptr() as isize);
}

pub fn trap_Key_IsDown(keynum: c_int) -> bool {
    sys!(UI_KEY_ISDOWN as isize, keynum as isize) as qboolean != 0
}

pub fn trap_Key_GetOverstrikeMode() -> bool {
    sys!(UI_KEY_GETOVERSTRIKEMODE as isize) as qboolean != 0
}

pub fn trap_Key_SetOverstrikeMode(state: bool) {
    sys!(UI_KEY_SETOVERSTRIKEMODE as isize, state as isize);
}

pub fn trap_Key_ClearStates() {
    sys!(UI_KEY_CLEARSTATES as isize);
}

pub fn trap_Key_GetCatcher() -> c_int {
    sys!(UI_KEY_GETCATCHER as isize) as c_int
}

pub fn trap_Key_SetCatcher(catcher: c_int) {
    sys!(UI_KEY_SETCATCHER as isize, catcher as isize);
}

pub fn trap_GetClipboardData(buf: &mut [c_char]) {
    sys!(UI_GETCLIPBOARDDATA as isize, buf.as_mut_ptr() as isize, buf.len() as c_int as isize);
}

pub fn trap_GetClientState(state: &mut uiClientState_t) {
    sys!(UI_GETCLIENTSTATE as isize, state as *mut uiClientState_t as isize);
}

pub fn trap_GetGlconfig(glconfig: &mut glconfig_t) {
    sys!(UI_GETGLCONFIG as isize, glconfig as *mut glconfig_t as isize);
}

pub fn trap_GetConfigString(index: c_int, buff: &mut [c_char]) -> c_int {
    sys!(UI_GETCONFIGSTRING as isize, index as isize, buff.as_mut_ptr() as isize, buff.len() as c_int as isize) as c_int
}

pub fn trap_LAN_GetServerCount(source: c_int) -> c_int {
    sys!(UI_LAN_GETSERVERCOUNT as isize, source as isize) as c_int
}

pub fn trap_LAN_GetServerAddressString(source: c_int, n: c_int, buf: &mut [c_char]) {
    sys!(
        UI_LAN_GETSERVERADDRESSSTRING as isize,
        source as isize,
        n as isize,
        buf.as_mut_ptr() as isize,
        buf.len() as c_int as isize
    );
}

pub fn trap_LAN_GetServerInfo(source: c_int, n: c_int, buf: &mut [c_char]) {
    sys!(
        UI_LAN_GETSERVERINFO as isize,
        source as isize,
        n as isize,
        buf.as_mut_ptr() as isize,
        buf.len() as c_int as isize
    );
}

pub fn trap_LAN_GetServerPing(source: c_int, n: c_int) -> c_int {
    sys!(UI_LAN_GETSERVERPING as isize, source as isize, n as isize) as c_int
}

pub fn trap_LAN_GetPingQueueCount() -> c_int {
    sys!(UI_LAN_GETPINGQUEUECOUNT as isize) as c_int
}

/// None, None: the C's (NULL, NULL, 0), which resets the status queries.
pub fn trap_LAN_ServerStatus(serverAddress: Option<&CStr>, serverStatus: Option<&mut [c_char]>) -> c_int {
    let (p, n) = serverStatus.map_or((null_mut(), 0), |b| (b.as_mut_ptr(), b.len() as c_int));
    sys!(UI_LAN_SERVERSTATUS as isize, opt_str(serverAddress), p as isize, n as isize) as c_int
}

pub fn trap_LAN_SaveCachedServers() {
    sys!(UI_LAN_SAVECACHEDSERVERS as isize);
}

pub fn trap_LAN_LoadCachedServers() {
    sys!(UI_LAN_LOADCACHEDSERVERS as isize);
}

pub fn trap_LAN_ResetPings(n: c_int) {
    sys!(UI_LAN_RESETPINGS as isize, n as isize);
}

pub fn trap_LAN_ClearPing(n: c_int) {
    sys!(UI_LAN_CLEARPING as isize, n as isize);
}

pub fn trap_LAN_GetPing(n: c_int, buf: &mut [c_char], pingtime: &mut c_int) {
    sys!(
        UI_LAN_GETPING as isize,
        n as isize,
        buf.as_mut_ptr() as isize,
        buf.len() as c_int as isize,
        pingtime as *mut c_int as isize
    );
}

pub fn trap_LAN_GetPingInfo(n: c_int, buf: &mut [c_char]) {
    sys!(UI_LAN_GETPINGINFO as isize, n as isize, buf.as_mut_ptr() as isize, buf.len() as c_int as isize);
}

pub fn trap_LAN_MarkServerVisible(source: c_int, n: c_int, visible: bool) {
    sys!(UI_LAN_MARKSERVERVISIBLE as isize, source as isize, n as isize, visible as isize);
}

pub fn trap_LAN_ServerIsVisible(source: c_int, n: c_int) -> c_int {
    sys!(UI_LAN_SERVERISVISIBLE as isize, source as isize, n as isize) as c_int
}

pub fn trap_LAN_UpdateVisiblePings(source: c_int) -> bool {
    sys!(UI_LAN_UPDATEVISIBLEPINGS as isize, source as isize) as qboolean != 0
}

pub fn trap_LAN_AddServer(source: c_int, name: &CStr, addr: &CStr) -> c_int {
    sys!(UI_LAN_ADDSERVER as isize, source as isize, name.as_ptr() as isize, addr.as_ptr() as isize) as c_int
}

pub fn trap_LAN_RemoveServer(source: c_int, addr: &CStr) {
    sys!(UI_LAN_REMOVESERVER as isize, source as isize, addr.as_ptr() as isize);
}

pub fn trap_LAN_CompareServers(source: c_int, sortKey: c_int, sortDir: c_int, s1: c_int, s2: c_int) -> c_int {
    sys!(UI_LAN_COMPARESERVERS as isize, source as isize, sortKey as isize, sortDir as isize, s1 as isize, s2 as isize)
        as c_int
}

pub fn trap_MemoryRemaining() -> c_int {
    sys!(UI_MEMORY_REMAINING as isize) as c_int
}

pub fn trap_GetCDKey(buf: &mut [c_char]) {
    sys!(UI_GET_CDKEY as isize, buf.as_mut_ptr() as isize, buf.len() as c_int as isize);
}

pub fn trap_SetCDKey(buf: &CStr) {
    sys!(UI_SET_CDKEY as isize, buf.as_ptr() as isize);
}

pub fn trap_PC_AddGlobalDefine(define: &CStr) -> c_int {
    sys!(UI_PC_ADD_GLOBAL_DEFINE as isize, define.as_ptr() as isize) as c_int
}

pub fn trap_PC_LoadSource(filename: &CStr) -> c_int {
    sys!(UI_PC_LOAD_SOURCE as isize, filename.as_ptr() as isize) as c_int
}

pub fn trap_PC_FreeSource(handle: c_int) -> c_int {
    sys!(UI_PC_FREE_SOURCE as isize, handle as isize) as c_int
}

// ui_shared (q3uishared) calls this one and trap_PC_SourceFileAndLine in
// both q3ui-mp and q3cgame-mp: its call shapes fit both crates' wrappers
pub fn trap_PC_ReadToken(handle: c_int, pc_token: &mut pc_token_t) -> c_int {
    sys!(UI_PC_READ_TOKEN as isize, handle as isize, pc_token as *mut pc_token_t as isize) as c_int
}

/// # Safety
/// filename has room for the engine's file name (MAX_QPATH chars).
pub fn trap_PC_SourceFileAndLine(handle: c_int, filename: *mut c_char, line: &mut c_int) -> c_int {
    syscall!(UI_PC_SOURCE_FILE_AND_LINE as isize, handle as isize, filename as isize, line as *mut c_int as isize)
        as c_int
}

// also the display context's stopBackgroundTrack
pub extern "C-unwind" fn trap_S_StopBackgroundTrack() {
    sys!(UI_S_STOPBACKGROUNDTRACK as isize);
}

pub fn trap_S_StartBackgroundTrack(intro: &CStr, loop_: &CStr) {
    sys!(UI_S_STARTBACKGROUNDTRACK as isize, intro.as_ptr() as isize, loop_.as_ptr() as isize);
}

pub fn trap_RealTime(qtime: &mut qtime_t) -> c_int {
    sys!(UI_REAL_TIME as isize, qtime as *mut qtime_t as isize) as c_int
}

pub fn trap_CIN_PlayCinematic(
    arg0: &CStr,
    xpos: c_int,
    ypos: c_int,
    width: c_int,
    height: c_int,
    bits: c_int,
) -> c_int {
    sys!(
        UI_CIN_PLAYCINEMATIC as isize,
        arg0.as_ptr() as isize,
        xpos as isize,
        ypos as isize,
        width as isize,
        height as isize,
        bits as isize
    ) as c_int
}

pub fn trap_CIN_StopCinematic(handle: c_int) -> e_status {
    sys!(UI_CIN_STOPCINEMATIC as isize, handle as isize) as e_status
}

pub fn trap_CIN_RunCinematic(handle: c_int) -> e_status {
    sys!(UI_CIN_RUNCINEMATIC as isize, handle as isize) as e_status
}

pub fn trap_CIN_DrawCinematic(handle: c_int) {
    sys!(UI_CIN_DRAWCINEMATIC as isize, handle as isize);
}

pub fn trap_CIN_SetExtents(handle: c_int, x: c_int, y: c_int, w: c_int, h: c_int) {
    sys!(UI_CIN_SETEXTENTS as isize, handle as isize, x as isize, y as isize, w as isize, h as isize);
}

pub fn trap_R_RemapShader(oldShader: &CStr, newShader: &CStr, timeOffset: &CStr) {
    sys!(
        UI_R_REMAP_SHADER as isize,
        oldShader.as_ptr() as isize,
        newShader.as_ptr() as isize,
        timeOffset.as_ptr() as isize
    );
}

/// chksum None: NULL in the C (no checksum to check)
pub fn trap_VerifyCDKey(key: &CStr, chksum: Option<&CStr>) -> bool {
    sys!(UI_VERIFY_CDKEY as isize, key.as_ptr() as isize, opt_str(chksum)) as qboolean != 0
}

pub fn trap_SetPbClStatus(status: c_int) {
    sys!(UI_SET_PBCLSTATUS as isize, status as isize);
}

/// The display context's (ui_shared_h.rs) C-ABI callbacks that take
/// pointers or qboolean, under the C's names (the lockstep test compares
/// the display context's function pointers by name). ui_shared passes them
/// valid strings and buffers, as the C does.
pub mod dc {
    use super::*;

    pub unsafe extern "C-unwind" fn trap_R_RegisterShaderNoMip(name: *const c_char) -> qhandle_t {
        super::trap_R_RegisterShaderNoMip(cstr_ptr(name))
    }
    pub unsafe extern "C-unwind" fn trap_R_RegisterModel(name: *const c_char) -> qhandle_t {
        super::trap_R_RegisterModel(cstr_ptr(name))
    }
    pub unsafe extern "C-unwind" fn trap_R_ModelBounds(model: clipHandle_t, mins: *mut vec_t, maxs: *mut vec_t) {
        super::trap_R_ModelBounds(model, &mut *(mins as *mut vec3_t), &mut *(maxs as *mut vec3_t))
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
        super::trap_R_RegisterFont(cstr_ptr(fontName), pointSize, &mut *font)
    }
    pub unsafe extern "C-unwind" fn trap_Cvar_Set(var_name: *const c_char, value: *const c_char) {
        super::trap_Cvar_Set(cstr_ptr(var_name), cstr_ptr(value))
    }
    pub unsafe extern "C-unwind" fn trap_Cvar_VariableStringBuffer(
        var_name: *const c_char,
        buffer: *mut c_char,
        bufsize: c_int,
    ) {
        super::trap_Cvar_VariableStringBuffer(cstr_ptr(var_name), cbuf(buffer, bufsize))
    }
    pub unsafe extern "C-unwind" fn trap_Cvar_VariableValue(var_name: *const c_char) -> f32 {
        super::trap_Cvar_VariableValue(cstr_ptr(var_name))
    }
    pub unsafe extern "C-unwind" fn trap_Key_SetOverstrikeMode(state: qboolean) {
        super::trap_Key_SetOverstrikeMode(state != 0)
    }
    pub unsafe extern "C-unwind" fn trap_Key_GetOverstrikeMode() -> qboolean {
        super::trap_Key_GetOverstrikeMode() as qboolean
    }
    pub unsafe extern "C-unwind" fn trap_Key_SetBinding(keynum: c_int, binding: *const c_char) {
        super::trap_Key_SetBinding(keynum, cstr_ptr(binding))
    }
    pub unsafe extern "C-unwind" fn trap_Key_GetBindingBuf(keynum: c_int, buf: *mut c_char, buflen: c_int) {
        super::trap_Key_GetBindingBuf(keynum, cbuf(buf, buflen))
    }
    pub unsafe extern "C-unwind" fn trap_Key_KeynumToStringBuf(keynum: c_int, buf: *mut c_char, buflen: c_int) {
        super::trap_Key_KeynumToStringBuf(keynum, cbuf(buf, buflen))
    }
    pub unsafe extern "C-unwind" fn trap_Cmd_ExecuteText(exec_when: c_int, text: *const c_char) {
        super::trap_Cmd_ExecuteText(exec_when, cstr_ptr(text))
    }
    pub unsafe extern "C-unwind" fn trap_S_RegisterSound(sample: *const c_char, compressed: qboolean) -> sfxHandle_t {
        super::trap_S_RegisterSound(cstr_ptr(sample), compressed != 0)
    }
    pub unsafe extern "C-unwind" fn trap_S_StartBackgroundTrack(intro: *const c_char, loop_: *const c_char) {
        super::trap_S_StartBackgroundTrack(cstr_ptr(intro), cstr_ptr(loop_))
    }
}
