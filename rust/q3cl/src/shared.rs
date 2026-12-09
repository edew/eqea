//! What every client module shares: the C types (types.rs), the engine
//! functions outside the client (qcommon, now rust/qcommon; the platform;
//! the server) as the C declares them in qcommon.h, the q_shared.c
//! routines (q3shared), libc, and the q_shared.h macros the C uses inline.
//!
//! Functions and globals of other client modules are reached through their
//! modules (`crate::cl_main::cls`), with the C's names.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(dead_code, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int, c_void};

pub use crate::types::*;
pub use q3shared::libc::*;
pub use q3shared::q_math::{
    vec3_origin, AngleMod, AngleNormalize180, AngleSubtract, AngleVectors, AnglesToAxis, AxisClear, ClampChar,
    LerpAngle, MatrixMultiply, PerpendicularVector, Q_acos, VectorNormalize, VectorRotate,
};
pub use q3shared::q_shared::{
    COM_DefaultExtension, COM_Parse, COM_SkipPath, COM_StripExtension, Info_NextPair, Info_RemoveKey,
    Info_SetValueForKey, Info_Validate, Info_ValueForKey, Q_CleanStr, Q_PrintStrlen, Q_isprint, Q_strcat,
    Q_stricmp, Q_stricmpn, Q_strlwr, Q_strncmp, Q_strncpyz, Q_strrchr, ShortSwap,
};
pub use q3shared::{c, c_dtoi, c_ftoi, FloatAsInt};
pub use std::ptr::{addr_of, addr_of_mut, null, null_mut};

/// The QVM system call handlers' type (VM_Create)
pub type syscall_t = unsafe extern "C" fn(*mut isize) -> isize;

pub const QTRUE: c_int = 1;
pub const QFALSE: c_int = 0;

// ---- qcommon (common.c, cmd.c, cvar.c, files.c, msg.c, net_chan.c, vm.c, cm_*.c)
pub use qcommon::cm::load::{CM_ClearMap, CM_InlineModel, CM_LoadMap, CM_NumInlineModels, CM_TempBoxModel};
pub use qcommon::cm::patch::CM_DrawDebugSurface;
pub use qcommon::cm::test::{CM_PointContents, CM_TransformedPointContents};
pub use qcommon::cm::trace::{CM_BoxTrace, CM_TransformedBoxTrace};
pub use qcommon::cmd::{
    Cbuf_AddText, Cbuf_Execute, Cbuf_ExecuteText, Cmd_AddCommand, Cmd_Argc, Cmd_Args, Cmd_ArgsBuffer, Cmd_ArgsFrom,
    Cmd_Argv, Cmd_ArgvBuffer, Cmd_Cmd, Cmd_RemoveCommand, Cmd_TokenizeString,
};
pub use qcommon::common::{
    cl_paused, com_cl_running, com_dedicated, com_developer, com_frameMsec, com_frameTime, com_speeds, com_sv_running,
    com_timescale, com_version, demo_protocols, sv_paused, time_backend, time_frontend, Com_DPrintf, Com_Error,
    Com_EventLoop, Com_HashKey, Com_Milliseconds, Com_Printf, Com_RealTime, CopyString, Field_Clear,
    Field_CompleteCommand, Hunk_Alloc, Hunk_AllocateTempMemory, Hunk_CheckMark, Hunk_Clear, Hunk_ClearToMark,
    Hunk_FreeTempMemory, Hunk_MemoryRemaining, Info_Print, S_Malloc, Z_Free, Z_Malloc, Z_TagMalloc,
};
pub use qcommon::cvar::{
    cvar_modifiedFlags, Cvar_Get, Cvar_InfoString, Cvar_InfoStringBuffer, Cvar_Register, Cvar_Reset, Cvar_Set,
    Cvar_SetCheatState, Cvar_SetValue, Cvar_Update, Cvar_VariableIntegerValue, Cvar_VariableString,
    Cvar_VariableStringBuffer, Cvar_VariableValue,
};
pub use qcommon::files::{
    fs_printf as FS_Printf, FS_ClearPakReferences, FS_ComparePaks, FS_ConditionalRestart, FS_FCloseFile, FS_FOpenFileByMode,
    FS_FOpenFileRead, FS_FOpenFileWrite, FS_FTell, FS_FileExists, FS_FileIsInPAK, FS_FreeFile, FS_FreeFileList,
    FS_GetFileList, FS_ListFiles, FS_LoadedPakNames, FS_PureServerSetLoadedPaks, FS_PureServerSetReferencedPaks,
    FS_Read, FS_Read2, FS_ReadFile, FS_ReferencedPakNames, FS_ReferencedPakPureChecksums, FS_Restart,
    FS_SV_FOpenFileRead, FS_SV_FOpenFileWrite, FS_SV_Rename, FS_Seek, FS_Write, FS_WriteFile,
};
pub use qcommon::msg::{
    MSG_BeginReadingOOB, MSG_Bitstream, MSG_Init, MSG_ReadBigString, MSG_ReadBits, MSG_ReadByte, MSG_ReadData,
    MSG_ReadDeltaEntity, MSG_ReadDeltaPlayerstate, MSG_ReadLong, MSG_ReadShort, MSG_ReadString, MSG_ReadStringLine,
    MSG_WriteBigString, MSG_WriteByte, MSG_WriteDeltaEntity, MSG_WriteDeltaUsercmdKey, MSG_WriteLong, MSG_WriteShort,
    MSG_WriteString,
};
pub use qcommon::net_chan::{
    NET_AdrToString, NET_CompareAdr, NET_CompareBaseAdr, NET_IsLocalAddress, NET_OutOfBandData, NET_OutOfBandPrint,
    NET_SendPacket, NET_StringToAdr, Netchan_Process, Netchan_Setup, Netchan_Transmit, Netchan_TransmitNextFragment,
};
pub use qcommon::vm::{VM_ArgPtr, VM_Call, VM_Create, VM_Debug, VM_Free};
pub use q3shared::q_shared::{com_sprintf as Com_sprintf, va_ as va};

// What the client calls above it (the platform layer, the sound device,
// the server and the renderer), through the host the executable installed
// (q3host's traits, `qcommon::host`), under the C's names.
use qcommon::host::{devices, platform, renderer, server};

/// the CD key (common.c's)
pub use qcommon::common::cl_cdkey;

// ---- the platform layer (unix_*.c, linux_common.c) ----
/// linux_common.c's: plain memset
pub unsafe fn Com_Memset(dest: *mut c_void, val: c_int, count: usize) {
    std::ptr::write_bytes(dest as *mut u8, val as u8, count)
}
/// linux_common.c's: plain memcpy
pub unsafe fn Com_Memcpy(dest: *mut c_void, src: *const c_void, count: usize) {
    std::ptr::copy_nonoverlapping(src as *const u8, dest as *mut u8, count)
}
pub unsafe fn Sys_Milliseconds() -> c_int {
    platform().milliseconds()
}
pub unsafe fn Sys_SnapVector(v: *mut f32) {
    platform().snap_vector(v)
}
pub unsafe fn Sys_GetClipboardData() -> *mut c_char {
    platform().get_clipboard_data()
}
pub unsafe fn Sys_IsLANAddress(adr: netadr_t) -> c_int {
    platform().is_lan_address(adr) as c_int
}
pub unsafe fn Sys_ShowIP() {
    platform().show_ip()
}
pub unsafe fn Sys_BeginProfiling() {
    platform().begin_profiling()
}
// ---- the sound device (sdl_snd.c, or null_snddma.c) ----
/// sdl_snd.c's: plain memset
pub unsafe fn Snd_Memset(dest: *mut c_void, val: c_int, count: usize) {
    std::ptr::write_bytes(dest as *mut u8, val as u8, count)
}
pub unsafe fn SNDDMA_Init() -> c_int {
    devices().snddma_init() as c_int
}
pub unsafe fn SNDDMA_GetDMAPos() -> c_int {
    devices().snddma_get_dma_pos()
}
pub unsafe fn SNDDMA_Shutdown() {
    devices().snddma_shutdown()
}
pub unsafe fn SNDDMA_BeginPainting() {
    devices().snddma_begin_painting()
}
pub unsafe fn SNDDMA_Submit() {
    devices().snddma_submit()
}

// ---- the server ----
pub unsafe fn SV_Frame(msec: c_int) {
    server().frame(msec)
}
pub unsafe fn SV_Shutdown(finalmsg: *mut c_char) {
    server().shutdown(finalmsg)
}

// ---- the renderer ----
pub unsafe fn GetRefAPI(apiVersion: c_int, rimp: *mut refimport_t) -> *mut refexport_t {
    renderer().get_ref_api(apiVersion, rimp)
}
/// tr_init.c's glConfig, which cl_cin.c reads
pub unsafe fn glConfig() -> *mut glconfig_t {
    renderer().glconfig()
}

extern "C" {
    /// sv_bot.c's, resolved by name until the botlib boundary is a Rust
    /// interface
    pub static mut botlib_export: *mut botlib_export_t;
}

/// A C string literal as `*mut c_char`, for the C's `char *` parameters.
#[macro_export]
macro_rules! cs {
    ($s:literal) => {
        concat!($s, "\0").as_ptr() as *mut std::ffi::c_char
    };
}

// ---- q_shared.h's inline vector macros ----

#[inline]
pub fn DotProduct(a: &vec3_t, b: &vec3_t) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
pub fn VectorSubtract(a: &vec3_t, b: &vec3_t, c: &mut vec3_t) {
    c[0] = a[0] - b[0];
    c[1] = a[1] - b[1];
    c[2] = a[2] - b[2];
}
#[inline]
pub fn VectorAdd(a: &vec3_t, b: &vec3_t, c: &mut vec3_t) {
    c[0] = a[0] + b[0];
    c[1] = a[1] + b[1];
    c[2] = a[2] + b[2];
}
#[inline]
pub fn VectorCopy(a: &vec3_t, b: &mut vec3_t) {
    b[0] = a[0];
    b[1] = a[1];
    b[2] = a[2];
}
#[inline]
pub fn VectorClear(a: &mut vec3_t) {
    a[0] = 0.0;
    a[1] = 0.0;
    a[2] = 0.0;
}
/// q_shared.h's inline VectorLengthSquared
#[inline]
pub fn VectorLengthSquared(v: &vec3_t) -> f32 {
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}
/// q_shared.h's inline DistanceSquared
#[inline]
pub fn DistanceSquared(p1: &vec3_t, p2: &vec3_t) -> f32 {
    let v = [p2[0] - p1[0], p2[1] - p1[1], p2[2] - p1[2]];
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}

/// `(unsigned)f` as gcc compiles it for x86-64: a 64-bit truncation
/// (cvttss2si) cut to 32 bits; NaN and out-of-range give 0.
#[inline]
pub fn c_ftou(f: f32) -> u32 {
    if f.is_nan() || !(-9.223372e18..9.223372e18).contains(&f) {
        0
    } else {
        (f as i64) as u32
    }
}

/// LittleShort/LittleLong: no swap on x86
#[inline]
pub fn LittleShort(l: i16) -> i16 {
    l
}
#[inline]
pub fn LittleLong(l: c_int) -> c_int {
    l
}

/// The C's `strcpy` into a fixed buffer of `size` bytes, stopping at the
/// bound where the C would overrun it (cut, still terminated).
pub unsafe fn strcpy_bounded(dest: *mut c_char, src: *const c_char, size: usize) {
    let n = strlen(src);
    if n < size {
        std::ptr::copy_nonoverlapping(src, dest, n + 1);
    } else if size > 0 {
        std::ptr::copy_nonoverlapping(src, dest, size - 1);
        *dest.add(size - 1) = 0;
    }
}

/// `cvar->integer` etc. of a cvar_t pointer
#[inline]
pub unsafe fn cv<'a>(c: *mut cvar_t) -> &'a cvar_t {
    &*c
}
