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

use std::ffi::{c_char, c_int, c_long, c_void};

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
pub use q3shared::{c, c_dtoi, c_ftoi};
pub use std::ptr::{addr_of, addr_of_mut, null, null_mut};

pub type xcommand_t = Option<unsafe extern "C" fn()>;
/// The QVM system call handlers' type (VM_Create)
pub type syscall_t = unsafe extern "C" fn(*mut isize) -> isize;

pub const QTRUE: c_int = 1;
pub const QFALSE: c_int = 0;

extern "C" {
    // ---- common.c (rust/qcommon) ----
    pub fn Com_Printf(fmt: *const c_char, ...);
    pub fn Com_DPrintf(fmt: *const c_char, ...);
    pub fn Com_Error(level: c_int, fmt: *const c_char, ...) -> !;
    pub fn Com_sprintf(dest: *mut c_char, size: c_int, fmt: *const c_char, ...);
    pub fn va(format: *const c_char, ...) -> *mut c_char;
    pub fn Com_Memset(dest: *mut c_void, val: c_int, count: usize);
    pub fn Com_Memcpy(dest: *mut c_void, src: *const c_void, count: usize);
    pub fn Com_Milliseconds() -> c_int;
    pub fn Com_EventLoop() -> c_int;
    pub fn Com_HashKey(string: *mut c_char, maxlen: c_int) -> c_int;
    pub fn Com_RealTime(qtime: *mut qtime_t) -> c_int;
    pub fn Com_TouchMemory();
    pub fn CopyString(in_: *const c_char) -> *mut c_char;
    pub fn Info_Print(s: *const c_char);
    pub fn Field_Clear(edit: *mut field_t);
    pub fn Field_CompleteCommand(edit: *mut field_t);
    pub fn Z_Malloc(size: c_int) -> *mut c_void;
    pub fn Z_TagMalloc(size: c_int, tag: c_int) -> *mut c_void;
    pub fn Z_Free(ptr: *mut c_void);
    pub fn S_Malloc(size: c_int) -> *mut c_void;
    pub fn Hunk_Alloc(size: c_int, preference: ha_pref) -> *mut c_void;
    pub fn Hunk_AllocateTempMemory(size: c_int) -> *mut c_void;
    pub fn Hunk_FreeTempMemory(buf: *mut c_void);
    pub fn Hunk_Clear();
    pub fn Hunk_ClearToMark();
    pub fn Hunk_MemoryRemaining() -> c_int;
    pub fn Hunk_CheckMark() -> c_int;

    pub static mut com_cl_running: *mut cvar_t;
    pub static mut com_sv_running: *mut cvar_t;
    pub static mut com_speeds: *mut cvar_t;
    pub static mut com_timescale: *mut cvar_t;
    pub static mut com_version: *mut cvar_t;
    pub static mut com_developer: *mut cvar_t;
    pub static mut com_dedicated: *mut cvar_t;
    pub static mut cl_paused: *mut cvar_t;
    pub static mut sv_paused: *mut cvar_t;
    pub static mut com_frameTime: c_int;
    pub static mut com_frameMsec: c_int;
    pub static mut time_frontend: c_int;
    pub static mut time_backend: c_int;
    pub static mut demo_protocols: [c_int; 0];
    pub static mut cvar_modifiedFlags: c_int;
    pub static mut cl_cdkey: [c_char; 34];

    // ---- cmd.c ----
    pub fn Cbuf_AddText(text: *const c_char);
    pub fn Cbuf_Execute();
    pub fn Cbuf_ExecuteText(exec_when: c_int, text: *const c_char);
    pub fn Cmd_AddCommand(cmd_name: *const c_char, function: xcommand_t);
    pub fn Cmd_RemoveCommand(cmd_name: *const c_char);
    pub fn Cmd_Argc() -> c_int;
    pub fn Cmd_Argv(arg: c_int) -> *mut c_char;
    pub fn Cmd_ArgvBuffer(arg: c_int, buffer: *mut c_char, bufferLength: c_int);
    pub fn Cmd_Args() -> *mut c_char;
    pub fn Cmd_ArgsFrom(arg: c_int) -> *mut c_char;
    pub fn Cmd_ArgsBuffer(buffer: *mut c_char, bufferLength: c_int);
    pub fn Cmd_Cmd() -> *mut c_char;
    pub fn Cmd_TokenizeString(text: *const c_char);

    // ---- cvar.c ----
    pub fn Cvar_Get(var_name: *const c_char, value: *const c_char, flags: c_int) -> *mut cvar_t;
    pub fn Cvar_Set(var_name: *const c_char, value: *const c_char);
    pub fn Cvar_SetValue(var_name: *const c_char, value: f32);
    pub fn Cvar_Reset(var_name: *const c_char);
    pub fn Cvar_VariableValue(var_name: *const c_char) -> f32;
    pub fn Cvar_VariableIntegerValue(var_name: *const c_char) -> c_int;
    pub fn Cvar_VariableString(var_name: *const c_char) -> *mut c_char;
    pub fn Cvar_VariableStringBuffer(var_name: *const c_char, buffer: *mut c_char, bufsize: c_int);
    pub fn Cvar_Register(vmCvar: *mut vmCvar_t, varName: *const c_char, defaultValue: *const c_char, flags: c_int);
    pub fn Cvar_Update(vmCvar: *mut vmCvar_t);
    pub fn Cvar_InfoString(bit: c_int) -> *mut c_char;
    pub fn Cvar_InfoStringBuffer(bit: c_int, buff: *mut c_char, buffsize: c_int);
    pub fn Cvar_SetCheatState();

    // ---- files.c ----
    pub fn FS_ReadFile(qpath: *const c_char, buffer: *mut *mut c_void) -> c_int;
    pub fn FS_FreeFile(buffer: *mut c_void);
    pub fn FS_WriteFile(qpath: *const c_char, buffer: *const c_void, size: c_int);
    pub fn FS_FOpenFileRead(qpath: *const c_char, file: *mut fileHandle_t, uniqueFILE: c_int) -> c_int;
    pub fn FS_FOpenFileWrite(qpath: *const c_char) -> fileHandle_t;
    pub fn FS_FOpenFileByMode(qpath: *const c_char, f: *mut fileHandle_t, mode: fsMode_t) -> c_int;
    pub fn FS_SV_FOpenFileRead(filename: *const c_char, fp: *mut fileHandle_t) -> c_int;
    pub fn FS_SV_FOpenFileWrite(filename: *const c_char) -> fileHandle_t;
    pub fn FS_SV_Rename(from: *const c_char, to: *const c_char);
    pub fn FS_FCloseFile(f: fileHandle_t);
    pub fn FS_Read(buffer: *mut c_void, len: c_int, f: fileHandle_t) -> c_int;
    pub fn FS_Read2(buffer: *mut c_void, len: c_int, f: fileHandle_t) -> c_int;
    pub fn FS_Write(buffer: *const c_void, len: c_int, f: fileHandle_t) -> c_int;
    pub fn FS_Seek(f: fileHandle_t, offset: c_long, origin: c_int) -> c_int;
    pub fn FS_FTell(f: fileHandle_t) -> c_int;
    pub fn FS_Printf(f: fileHandle_t, fmt: *const c_char, ...);
    pub fn FS_FileExists(file: *const c_char) -> c_int;
    pub fn FS_FileIsInPAK(filename: *const c_char, pChecksum: *mut c_int) -> c_int;
    pub fn FS_ListFiles(directory: *const c_char, extension: *const c_char, numfiles: *mut c_int) -> *mut *mut c_char;
    pub fn FS_FreeFileList(list: *mut *mut c_char);
    pub fn FS_GetFileList(path: *const c_char, extension: *const c_char, listbuf: *mut c_char, bufsize: c_int) -> c_int;
    pub fn FS_ClearPakReferences(flags: c_int);
    pub fn FS_ComparePaks(neededpaks: *mut c_char, len: c_int, dlstring: c_int) -> c_int;
    pub fn FS_ConditionalRestart(checksumFeed: c_int) -> c_int;
    pub fn FS_Restart(checksumFeed: c_int);
    pub fn FS_LoadedPakNames() -> *const c_char;
    pub fn FS_ReferencedPakNames() -> *const c_char;
    pub fn FS_ReferencedPakPureChecksums() -> *const c_char;
    pub fn FS_PureServerSetLoadedPaks(pakSums: *const c_char, pakNames: *const c_char);
    pub fn FS_PureServerSetReferencedPaks(pakSums: *const c_char, pakNames: *const c_char);

    // ---- msg.c ----
    pub fn MSG_Init(buf: *mut msg_t, data: *mut u8, length: c_int);
    pub fn MSG_Bitstream(buf: *mut msg_t);
    pub fn MSG_BeginReadingOOB(sb: *mut msg_t);
    pub fn MSG_ReadBits(msg: *mut msg_t, bits: c_int) -> c_int;
    pub fn MSG_ReadByte(sb: *mut msg_t) -> c_int;
    pub fn MSG_ReadShort(sb: *mut msg_t) -> c_int;
    pub fn MSG_ReadLong(sb: *mut msg_t) -> c_int;
    pub fn MSG_ReadString(sb: *mut msg_t) -> *mut c_char;
    pub fn MSG_ReadBigString(sb: *mut msg_t) -> *mut c_char;
    pub fn MSG_ReadStringLine(sb: *mut msg_t) -> *mut c_char;
    pub fn MSG_ReadData(sb: *mut msg_t, buffer: *mut c_void, size: c_int);
    pub fn MSG_ReadDeltaEntity(msg: *mut msg_t, from: *mut entityState_t, to: *mut entityState_t, number: c_int);
    pub fn MSG_ReadDeltaPlayerstate(msg: *mut msg_t, from: *mut playerState_t, to: *mut playerState_t);
    pub fn MSG_WriteByte(sb: *mut msg_t, c: c_int);
    pub fn MSG_WriteShort(sb: *mut msg_t, c: c_int);
    pub fn MSG_WriteLong(sb: *mut msg_t, c: c_int);
    pub fn MSG_WriteString(sb: *mut msg_t, s: *const c_char);
    pub fn MSG_WriteBigString(sb: *mut msg_t, s: *const c_char);
    pub fn MSG_WriteDeltaEntity(msg: *mut msg_t, from: *mut entityState_t, to: *mut entityState_t, force: c_int);
    pub fn MSG_WriteDeltaUsercmdKey(msg: *mut msg_t, key: c_int, from: *mut usercmd_t, to: *mut usercmd_t);

    // ---- net_chan.c ----
    pub fn Netchan_Setup(sock: netsrc_t, chan: *mut netchan_t, adr: netadr_t, qport: c_int);
    pub fn Netchan_Transmit(chan: *mut netchan_t, length: c_int, data: *const u8);
    pub fn Netchan_TransmitNextFragment(chan: *mut netchan_t);
    pub fn Netchan_Process(chan: *mut netchan_t, msg: *mut msg_t) -> c_int;
    pub fn NET_AdrToString(a: netadr_t) -> *const c_char;
    pub fn NET_CompareAdr(a: netadr_t, b: netadr_t) -> c_int;
    pub fn NET_CompareBaseAdr(a: netadr_t, b: netadr_t) -> c_int;
    pub fn NET_IsLocalAddress(adr: netadr_t) -> c_int;
    pub fn NET_StringToAdr(s: *const c_char, a: *mut netadr_t) -> c_int;
    pub fn NET_SendPacket(sock: netsrc_t, length: c_int, data: *const c_void, to: netadr_t);
    pub fn NET_OutOfBandPrint(net_socket: netsrc_t, adr: netadr_t, format: *const c_char, ...);
    pub fn NET_OutOfBandData(sock: netsrc_t, adr: netadr_t, format: *mut u8, len: c_int);

    // ---- vm.c ----
    pub fn VM_Create(module: *const c_char, systemCalls: syscall_t, interpret: vmInterpret_t) -> *mut vm_t;
    pub fn VM_Free(vm: *mut vm_t);
    pub fn VM_Call(vm: *mut vm_t, callNum: c_int, ...) -> isize;
    pub fn VM_ArgPtr(intValue: isize) -> *mut c_void;
    pub fn VM_Debug(level: c_int);

    // ---- cm_*.c ----
    pub fn CM_LoadMap(name: *const c_char, clientload: c_int, checksum: *mut c_int);
    pub fn CM_ClearMap();
    pub fn CM_InlineModel(index: c_int) -> clipHandle_t;
    pub fn CM_TempBoxModel(mins: *const f32, maxs: *const f32, capsule: c_int) -> clipHandle_t;
    pub fn CM_NumInlineModels() -> c_int;
    pub fn CM_PointContents(p: *const f32, model: clipHandle_t) -> c_int;
    pub fn CM_TransformedPointContents(p: *const f32, model: clipHandle_t, origin: *const f32, angles: *const f32) -> c_int;
    pub fn CM_BoxTrace(
        results: *mut trace_t, start: *const f32, end: *const f32, mins: *mut f32, maxs: *mut f32,
        model: clipHandle_t, brushmask: c_int, capsule: c_int,
    );
    pub fn CM_TransformedBoxTrace(
        results: *mut trace_t, start: *const f32, end: *const f32, mins: *mut f32, maxs: *mut f32,
        model: clipHandle_t, brushmask: c_int, origin: *const f32, angles: *const f32, capsule: c_int,
    );
    pub fn CM_DrawDebugSurface(drawPoly: Option<unsafe extern "C" fn(c_int, c_int, *mut f32)>);

    // ---- the platform layer ----
    pub fn Sys_Milliseconds() -> c_int;
    pub fn Sys_SnapVector(v: *mut f32);
    pub fn Sys_GetClipboardData() -> *mut c_char;
    pub fn Sys_IsLANAddress(adr: netadr_t) -> c_int;
    pub fn Sys_LowPhysicalMemory() -> c_int;
    pub fn Sys_ShowIP();
    pub fn Sys_BeginProfiling();
    pub fn Sys_BeginStreamedFile(f: fileHandle_t, readahead: c_int);
    pub fn Sys_EndStreamedFile(f: fileHandle_t);
    pub fn Sys_StreamedRead(buffer: *mut c_void, size: c_int, count: c_int, f: fileHandle_t) -> c_int;
    pub fn Snd_Memset(dest: *mut c_void, val: c_int, count: usize);
    pub fn SNDDMA_Init() -> c_int;
    pub fn SNDDMA_GetDMAPos() -> c_int;
    pub fn SNDDMA_Shutdown();
    pub fn SNDDMA_BeginPainting();
    pub fn SNDDMA_Submit();

    // ---- the server ----
    pub fn SV_Frame(msec: c_int);
    pub fn SV_Shutdown(finalmsg: *mut c_char);
    /// sv_bot.c's
    pub static mut botlib_export: *mut botlib_export_t;

    // ---- the renderer ----
    pub fn GetRefAPI(apiVersion: c_int, rimp: *mut refimport_t) -> *mut refexport_t;
    /// tr_init.c's, which cl_cin.c reads
    pub static mut glConfig: glconfig_t;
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
