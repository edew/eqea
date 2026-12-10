//! cg_syscalls.c: the cgame module's side of the engine interface. The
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
//! the call takes, so the two agree. A result the C returns as an int is
//! the low 32 bits of the engine's.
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

// ---- the typed trap layer ----
//
// Every trap_ function below is safe and typed: strings are `&CStr`,
// out-buffers are slices (their length is the size the engine is given),
// vectors are `&vec3_t`, a pointer the C may pass as NULL is an `Option`,
// qboolean is `bool`. Only these functions (and `dc`, the display
// context's C-ABI callbacks) know the int encoding of the arguments; the
// values the engine sees are exactly the C's.

pub use std::ffi::CStr;

#[inline(always)]
fn ptr<T: ?Sized>(r: &T) -> isize {
    r as *const T as *const u8 as isize
}
#[inline(always)]
fn ptr_mut<T: ?Sized>(r: &mut T) -> isize {
    r as *mut T as *mut u8 as isize
}
#[inline(always)]
fn opt<T>(r: Option<&T>) -> isize {
    r.map_or(0, |r| r as *const T as isize)
}
#[inline(always)]
fn opt_mut<T>(r: Option<&mut T>) -> isize {
    r.map_or(0, |r| r as *mut T as isize)
}
#[inline(always)]
fn s(c: &CStr) -> isize {
    c.as_ptr() as isize
}
#[inline(always)]
fn f(x: f32) -> isize {
    PASSFLOAT(x) as isize
}
/// The size an out-buffer is given to the engine as: the slice's length.
#[inline(always)]
fn len<T>(b: &[T]) -> isize {
    b.len() as c_int as isize
}

// ---- for callers holding the C's raw pointers ----

/// The NUL-terminated string at `p` (not NULL).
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
    unsafe { syscall!(CG_PRINT as isize, s(text)) };
}

pub fn trap_Error(text: &CStr) {
    unsafe { syscall!(CG_ERROR as isize, s(text)) };
}

pub fn trap_Milliseconds() -> c_int {
    unsafe { syscall!(CG_MILLISECONDS as isize) as c_int }
}

pub fn trap_Cvar_Register(vmCvar: Option<&mut vmCvar_t>, varName: &CStr, defaultValue: &CStr, flags: c_int) {
    unsafe { syscall!(CG_CVAR_REGISTER as isize, opt_mut(vmCvar), s(varName), s(defaultValue), flags as isize) };
}

pub fn trap_Cvar_Update(vmCvar: &mut vmCvar_t) {
    unsafe { syscall!(CG_CVAR_UPDATE as isize, ptr_mut(vmCvar)) };
}

pub fn trap_Cvar_Set(var_name: &CStr, value: &CStr) {
    unsafe { syscall!(CG_CVAR_SET as isize, s(var_name), s(value)) };
}

pub fn trap_Cvar_VariableStringBuffer(var_name: &CStr, buffer: &mut [c_char]) {
    unsafe { syscall!(CG_CVAR_VARIABLESTRINGBUFFER as isize, s(var_name), ptr_mut(buffer), len(buffer)) };
}

pub fn trap_Argc() -> c_int {
    unsafe { syscall!(CG_ARGC as isize) as c_int }
}

pub fn trap_Argv(n: c_int, buffer: &mut [c_char]) {
    unsafe { syscall!(CG_ARGV as isize, n as isize, ptr_mut(buffer), len(buffer)) };
}

pub fn trap_Args(buffer: &mut [c_char]) {
    unsafe { syscall!(CG_ARGS as isize, ptr_mut(buffer), len(buffer)) };
}

/// `f` None asks only for the length (the C's NULL).
pub fn trap_FS_FOpenFile(qpath: &CStr, f: Option<&mut fileHandle_t>, mode: fsMode_t) -> c_int {
    unsafe { syscall!(CG_FS_FOPENFILE as isize, s(qpath), opt_mut(f), mode as c_int as isize) as c_int }
}

pub fn trap_FS_Read(buffer: &mut [c_char], f: fileHandle_t) {
    unsafe { syscall!(CG_FS_READ as isize, ptr_mut(buffer), len(buffer), f as isize) };
}

pub fn trap_FS_Write(buffer: &[c_char], f: fileHandle_t) {
    unsafe { syscall!(CG_FS_WRITE as isize, ptr(buffer), len(buffer), f as isize) };
}

pub fn trap_FS_FCloseFile(f: fileHandle_t) {
    unsafe { syscall!(CG_FS_FCLOSEFILE as isize, f as isize) };
}

pub fn trap_FS_Seek(f: fileHandle_t, offset: c_long, origin: c_int) -> c_int {
    unsafe { syscall!(CG_FS_SEEK as isize, f as isize, offset as isize, origin as isize) as c_int }
}

pub fn trap_SendConsoleCommand(text: &CStr) {
    unsafe { syscall!(CG_SENDCONSOLECOMMAND as isize, s(text)) };
}

pub fn trap_AddCommand(cmdName: &CStr) {
    unsafe { syscall!(CG_ADDCOMMAND as isize, s(cmdName)) };
}

pub fn trap_RemoveCommand(cmdName: &CStr) {
    unsafe { syscall!(CG_REMOVECOMMAND as isize, s(cmdName)) };
}

pub fn trap_SendClientCommand(text: &CStr) {
    unsafe { syscall!(CG_SENDCLIENTCOMMAND as isize, s(text)) };
}

pub fn trap_UpdateScreen() {
    unsafe { syscall!(CG_UPDATESCREEN as isize) };
}

pub fn trap_CM_LoadMap(mapname: &CStr) {
    unsafe { syscall!(CG_CM_LOADMAP as isize, s(mapname)) };
}

pub fn trap_CM_NumInlineModels() -> c_int {
    unsafe { syscall!(CG_CM_NUMINLINEMODELS as isize) as c_int }
}

pub fn trap_CM_InlineModel(index: c_int) -> clipHandle_t {
    unsafe { syscall!(CG_CM_INLINEMODEL as isize, index as isize) as clipHandle_t }
}

pub fn trap_CM_TempBoxModel(mins: &vec3_t, maxs: &vec3_t) -> clipHandle_t {
    unsafe { syscall!(CG_CM_TEMPBOXMODEL as isize, ptr(mins), ptr(maxs)) as clipHandle_t }
}

pub fn trap_CM_TempCapsuleModel(mins: &vec3_t, maxs: &vec3_t) -> clipHandle_t {
    unsafe { syscall!(CG_CM_TEMPCAPSULEMODEL as isize, ptr(mins), ptr(maxs)) as clipHandle_t }
}

pub fn trap_CM_PointContents(p: &vec3_t, model: clipHandle_t) -> c_int {
    unsafe { syscall!(CG_CM_POINTCONTENTS as isize, ptr(p), model as isize) as c_int }
}

pub fn trap_CM_TransformedPointContents(p: &vec3_t, model: clipHandle_t, origin: &vec3_t, angles: &vec3_t) -> c_int {
    unsafe {
        syscall!(CG_CM_TRANSFORMEDPOINTCONTENTS as isize, ptr(p), model as isize, ptr(origin), ptr(angles)) as c_int
    }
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
    unsafe {
        syscall!(
            CG_CM_BOXTRACE as isize,
            ptr_mut(results),
            ptr(start),
            ptr(end),
            opt(mins),
            opt(maxs),
            model as isize,
            brushmask as isize
        )
    };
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
    unsafe {
        syscall!(
            CG_CM_CAPSULETRACE as isize,
            ptr_mut(results),
            ptr(start),
            ptr(end),
            opt(mins),
            opt(maxs),
            model as isize,
            brushmask as isize
        )
    };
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
    unsafe {
        syscall!(
            CG_CM_TRANSFORMEDBOXTRACE as isize,
            ptr_mut(results),
            ptr(start),
            ptr(end),
            opt(mins),
            opt(maxs),
            model as isize,
            brushmask as isize,
            ptr(origin),
            ptr(angles)
        )
    };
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
    unsafe {
        syscall!(
            CG_CM_TRANSFORMEDCAPSULETRACE as isize,
            ptr_mut(results),
            ptr(start),
            ptr(end),
            opt(mins),
            opt(maxs),
            model as isize,
            brushmask as isize,
            ptr(origin),
            ptr(angles)
        )
    };
}

/// numPoints, maxPoints and maxFragments are the slices' lengths.
pub fn trap_CM_MarkFragments(
    points: &[vec3_t],
    projection: &vec3_t,
    pointBuffer: &mut [vec3_t],
    fragmentBuffer: &mut [markFragment_t],
) -> c_int {
    unsafe {
        syscall!(
            CG_CM_MARKFRAGMENTS as isize,
            len(points),
            ptr(points),
            ptr(projection),
            len(pointBuffer),
            ptr_mut(pointBuffer),
            len(fragmentBuffer),
            ptr_mut(fragmentBuffer)
        ) as c_int
    }
}

/// `origin` None is the C's NULL (the entity's own origin).
pub fn trap_S_StartSound(origin: Option<&vec3_t>, entityNum: c_int, entchannel: c_int, sfx: sfxHandle_t) {
    unsafe { syscall!(CG_S_STARTSOUND as isize, opt(origin), entityNum as isize, entchannel as isize, sfx as isize) };
}

pub fn trap_S_StartLocalSound(sfx: sfxHandle_t, channelNum: c_int) {
    unsafe { syscall!(CG_S_STARTLOCALSOUND as isize, sfx as isize, channelNum as isize) };
}

pub fn trap_S_ClearLoopingSounds(killall: bool) {
    unsafe { syscall!(CG_S_CLEARLOOPINGSOUNDS as isize, killall as c_int as isize) };
}

pub fn trap_S_AddLoopingSound(entityNum: c_int, origin: &vec3_t, velocity: &vec3_t, sfx: sfxHandle_t) {
    unsafe { syscall!(CG_S_ADDLOOPINGSOUND as isize, entityNum as isize, ptr(origin), ptr(velocity), sfx as isize) };
}

pub fn trap_S_AddRealLoopingSound(entityNum: c_int, origin: &vec3_t, velocity: &vec3_t, sfx: sfxHandle_t) {
    unsafe {
        syscall!(CG_S_ADDREALLOOPINGSOUND as isize, entityNum as isize, ptr(origin), ptr(velocity), sfx as isize)
    };
}

pub fn trap_S_StopLoopingSound(entityNum: c_int) {
    unsafe { syscall!(CG_S_STOPLOOPINGSOUND as isize, entityNum as isize) };
}

pub fn trap_S_UpdateEntityPosition(entityNum: c_int, origin: &vec3_t) {
    unsafe { syscall!(CG_S_UPDATEENTITYPOSITION as isize, entityNum as isize, ptr(origin)) };
}

pub fn trap_S_Respatialize(entityNum: c_int, origin: &vec3_t, axis: &[vec3_t; 3], inwater: c_int) {
    unsafe { syscall!(CG_S_RESPATIALIZE as isize, entityNum as isize, ptr(origin), ptr(axis), inwater as isize) };
}

pub fn trap_S_RegisterSound(sample: &CStr, compressed: bool) -> sfxHandle_t {
    unsafe { syscall!(CG_S_REGISTERSOUND as isize, s(sample), compressed as c_int as isize) as c_int }
}

pub fn trap_S_StartBackgroundTrack(intro: &CStr, loop_: &CStr) {
    unsafe { syscall!(CG_S_STARTBACKGROUNDTRACK as isize, s(intro), s(loop_)) };
}

pub fn trap_R_LoadWorldMap(mapname: &CStr) {
    unsafe { syscall!(CG_R_LOADWORLDMAP as isize, s(mapname)) };
}

pub fn trap_R_RegisterModel(name: &CStr) -> qhandle_t {
    unsafe { syscall!(CG_R_REGISTERMODEL as isize, s(name)) as qhandle_t }
}

pub fn trap_R_RegisterSkin(name: &CStr) -> qhandle_t {
    unsafe { syscall!(CG_R_REGISTERSKIN as isize, s(name)) as qhandle_t }
}

pub fn trap_R_RegisterShader(name: &CStr) -> qhandle_t {
    unsafe { syscall!(CG_R_REGISTERSHADER as isize, s(name)) as qhandle_t }
}

pub fn trap_R_RegisterShaderNoMip(name: &CStr) -> qhandle_t {
    unsafe { syscall!(CG_R_REGISTERSHADERNOMIP as isize, s(name)) as qhandle_t }
}

pub fn trap_R_RegisterFont(fontName: &CStr, pointSize: c_int, font: &mut fontInfo_t) {
    unsafe { syscall!(CG_R_REGISTERFONT as isize, s(fontName), pointSize as isize, ptr_mut(font)) };
}

pub fn trap_R_ClearScene() {
    unsafe { syscall!(CG_R_CLEARSCENE as isize) };
}

pub fn trap_R_AddRefEntityToScene(re: &refEntity_t) {
    unsafe { syscall!(CG_R_ADDREFENTITYTOSCENE as isize, ptr(re)) };
}

/// numVerts is the slice's length.
pub fn trap_R_AddPolyToScene(hShader: qhandle_t, verts: &[polyVert_t]) {
    unsafe { syscall!(CG_R_ADDPOLYTOSCENE as isize, hShader as isize, len(verts), ptr(verts)) };
}

pub fn trap_R_AddLightToScene(org: &vec3_t, intensity: f32, r: f32, g: f32, b: f32) {
    unsafe { syscall!(CG_R_ADDLIGHTTOSCENE as isize, ptr(org), f(intensity), f(r), f(g), f(b)) };
}

pub fn trap_R_AddAdditiveLightToScene(org: &vec3_t, intensity: f32, r: f32, g: f32, b: f32) {
    unsafe { syscall!(CG_R_ADDADDITIVELIGHTTOSCENE as isize, ptr(org), f(intensity), f(r), f(g), f(b)) };
}

pub fn trap_R_RenderScene(fd: &refdef_t) {
    unsafe { syscall!(CG_R_RENDERSCENE as isize, ptr(fd)) };
}

/// `rgba` None is the C's NULL (back to white).
pub fn trap_R_SetColor(rgba: Option<&vec4_t>) {
    unsafe { syscall!(CG_R_SETCOLOR as isize, opt(rgba)) };
}

pub fn trap_R_DrawStretchPic(x: f32, y: f32, w: f32, h: f32, s1: f32, t1: f32, s2: f32, t2: f32, hShader: qhandle_t) {
    unsafe {
        syscall!(CG_R_DRAWSTRETCHPIC as isize, f(x), f(y), f(w), f(h), f(s1), f(t1), f(s2), f(t2), hShader as isize)
    };
}

pub fn trap_R_ModelBounds(model: clipHandle_t, mins: &mut vec3_t, maxs: &mut vec3_t) {
    unsafe { syscall!(CG_R_MODELBOUNDS as isize, model as isize, ptr_mut(mins), ptr_mut(maxs)) };
}

pub fn trap_R_LerpTag(
    tag: &mut orientation_t,
    mod_: clipHandle_t,
    startFrame: c_int,
    endFrame: c_int,
    frac: f32,
    tagName: &CStr,
) -> c_int {
    unsafe {
        syscall!(
            CG_R_LERPTAG as isize,
            ptr_mut(tag),
            mod_ as isize,
            startFrame as isize,
            endFrame as isize,
            f(frac),
            s(tagName)
        ) as c_int
    }
}

pub fn trap_R_RemapShader(oldShader: &CStr, newShader: &CStr, timeOffset: &CStr) {
    unsafe { syscall!(CG_R_REMAP_SHADER as isize, s(oldShader), s(newShader), s(timeOffset)) };
}

pub fn trap_GetGlconfig(glconfig: &mut glconfig_t) {
    unsafe { syscall!(CG_GETGLCONFIG as isize, ptr_mut(glconfig)) };
}

pub fn trap_GetGameState(gamestate: &mut gameState_t) {
    unsafe { syscall!(CG_GETGAMESTATE as isize, ptr_mut(gamestate)) };
}

pub fn trap_GetCurrentSnapshotNumber(snapshotNumber: &mut c_int, serverTime: &mut c_int) {
    unsafe { syscall!(CG_GETCURRENTSNAPSHOTNUMBER as isize, ptr_mut(snapshotNumber), ptr_mut(serverTime)) };
}

pub fn trap_GetSnapshot(snapshotNumber: c_int, snapshot: &mut snapshot_t) -> bool {
    unsafe { syscall!(CG_GETSNAPSHOT as isize, snapshotNumber as isize, ptr_mut(snapshot)) as c_int != 0 }
}

pub fn trap_GetServerCommand(serverCommandNumber: c_int) -> bool {
    unsafe { syscall!(CG_GETSERVERCOMMAND as isize, serverCommandNumber as isize) as c_int != 0 }
}

pub fn trap_GetCurrentCmdNumber() -> c_int {
    unsafe { syscall!(CG_GETCURRENTCMDNUMBER as isize) as c_int }
}

pub fn trap_GetUserCmd(cmdNumber: c_int, ucmd: &mut usercmd_t) -> bool {
    unsafe { syscall!(CG_GETUSERCMD as isize, cmdNumber as isize, ptr_mut(ucmd)) as c_int != 0 }
}

pub fn trap_SetUserCmdValue(stateValue: c_int, sensitivityScale: f32) {
    unsafe { syscall!(CG_SETUSERCMDVALUE as isize, stateValue as isize, f(sensitivityScale)) };
}

pub fn trap_MemoryRemaining() -> c_int {
    unsafe { syscall!(CG_MEMORY_REMAINING as isize) as c_int }
}

pub fn trap_Key_IsDown(keynum: c_int) -> bool {
    unsafe { syscall!(CG_KEY_ISDOWN as isize, keynum as isize) as c_int != 0 }
}

pub fn trap_Key_GetCatcher() -> c_int {
    unsafe { syscall!(CG_KEY_GETCATCHER as isize) as c_int }
}

pub fn trap_Key_SetCatcher(catcher: c_int) {
    unsafe { syscall!(CG_KEY_SETCATCHER as isize, catcher as isize) };
}

pub fn trap_Key_GetKey(binding: &CStr) -> c_int {
    unsafe { syscall!(CG_KEY_GETKEY as isize, s(binding)) as c_int }
}

pub fn trap_PC_AddGlobalDefine(define: &CStr) -> c_int {
    unsafe { syscall!(CG_PC_ADD_GLOBAL_DEFINE as isize, s(define)) as c_int }
}

pub fn trap_PC_LoadSource(filename: &CStr) -> c_int {
    unsafe { syscall!(CG_PC_LOAD_SOURCE as isize, s(filename)) as c_int }
}

pub fn trap_PC_FreeSource(handle: c_int) -> c_int {
    unsafe { syscall!(CG_PC_FREE_SOURCE as isize, handle as isize) as c_int }
}

// ui_shared (q3uishared, compiled into q3cgame-mp and q3ui-mp) calls these
// two with these shapes: `trap_PC_ReadToken(handle, &mut token) == 0` and
// `trap_PC_SourceFileAndLine(handle, filename.as_mut_ptr(), &mut line)`.

pub fn trap_PC_ReadToken(handle: c_int, pc_token: &mut pc_token_t) -> c_int {
    unsafe { syscall!(CG_PC_READ_TOKEN as isize, handle as isize, ptr_mut(pc_token)) as c_int }
}

/// `filename` takes up to MAX_QPATH chars (the engine's botlib copies the
/// source's name with strcpy).
pub unsafe fn trap_PC_SourceFileAndLine(handle: c_int, filename: *mut c_char, line: &mut c_int) -> c_int {
    syscall!(CG_PC_SOURCE_FILE_AND_LINE as isize, handle as isize, filename as isize, ptr_mut(line)) as c_int
}

pub fn trap_S_StopBackgroundTrack() {
    unsafe { syscall!(CG_S_STOPBACKGROUNDTRACK as isize) };
}

pub fn trap_RealTime(qtime: &mut qtime_t) -> c_int {
    unsafe { syscall!(CG_REAL_TIME as isize, ptr_mut(qtime)) as c_int }
}

// q3bg's bg_pmove (shared with q3game) calls it with a raw pointer
pub unsafe fn trap_SnapVector(v: *mut f32) {
    syscall!(CG_SNAPVECTOR as isize, v as isize);
}

pub fn trap_CIN_PlayCinematic(
    arg0: &CStr,
    xpos: c_int,
    ypos: c_int,
    width: c_int,
    height: c_int,
    bits: c_int,
) -> c_int {
    unsafe {
        syscall!(
            CG_CIN_PLAYCINEMATIC as isize,
            s(arg0),
            xpos as isize,
            ypos as isize,
            width as isize,
            height as isize,
            bits as isize
        ) as c_int
    }
}

pub fn trap_CIN_StopCinematic(handle: c_int) -> e_status {
    unsafe { syscall!(CG_CIN_STOPCINEMATIC as isize, handle as isize) as e_status }
}

pub fn trap_CIN_RunCinematic(handle: c_int) -> e_status {
    unsafe { syscall!(CG_CIN_RUNCINEMATIC as isize, handle as isize) as e_status }
}

pub fn trap_CIN_DrawCinematic(handle: c_int) {
    unsafe { syscall!(CG_CIN_DRAWCINEMATIC as isize, handle as isize) };
}

pub fn trap_CIN_SetExtents(handle: c_int, x: c_int, y: c_int, w: c_int, h: c_int) {
    unsafe { syscall!(CG_CIN_SETEXTENTS as isize, handle as isize, x as isize, y as isize, w as isize, h as isize) };
}

pub fn trap_GetEntityToken(buffer: &mut [c_char]) -> bool {
    unsafe { syscall!(CG_GET_ENTITY_TOKEN as isize, ptr_mut(buffer), len(buffer)) as c_int != 0 }
}

pub fn trap_R_inPVS(p1: &vec3_t, p2: &vec3_t) -> bool {
    unsafe { syscall!(CG_R_INPVS as isize, ptr(p1), ptr(p2)) as c_int != 0 }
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
