//! What the platform layer calls in the rest of the engine (qcommon, the
//! client or null_client.c, the input code, q3shared), with the C's
//! signatures.

use std::ffi::{c_char, c_int, c_long, c_void};

use crate::sys::{cvar_t, field_t, msg_t, netadr_t};

pub type xcommand_t = Option<unsafe extern "C" fn()>;

extern "C" {
    // common.c
    pub fn Com_Printf(fmt: *const c_char, ...);
    pub fn Com_DPrintf(fmt: *const c_char, ...);
    pub fn Com_Error(code: c_int, fmt: *const c_char, ...) -> !;
    pub fn Com_Init(commandLine: *mut c_char);
    pub fn Com_Frame();
    pub fn Com_FilterPath(filter: *mut c_char, name: *mut c_char, casesensitive: c_int) -> c_int;
    pub fn CopyString(in_: *const c_char) -> *mut c_char;
    pub fn Z_Malloc(size: c_int) -> *mut c_void;
    pub fn Z_Free(ptr: *mut c_void);
    pub fn Field_Clear(edit: *mut field_t);
    pub fn Field_CompleteCommand(edit: *mut field_t);
    pub static mut com_dedicated: *mut cvar_t;
    /// 1 in q3ded, 0 in quake3: defined by the q3server and q3client crates
    pub static Q3_DEDICATED_BUILD: c_int;

    // cvar.c, cmd.c
    pub fn Cvar_Get(var_name: *const c_char, value: *const c_char, flags: c_int) -> *mut cvar_t;
    pub fn Cvar_Set(var_name: *const c_char, value: *const c_char);
    pub fn Cvar_SetValue(var_name: *const c_char, value: f32);
    pub fn Cvar_VariableString(var_name: *const c_char) -> *mut c_char;
    pub fn Cmd_AddCommand(cmd_name: *const c_char, function: xcommand_t);

    // files.c
    pub fn FS_Read(buffer: *mut c_void, len: c_int, f: c_int) -> c_int;
    pub fn FS_Seek(f: c_int, offset: c_long, origin: c_int) -> c_int;
    pub fn FS_BuildOSPath(base: *const c_char, game: *const c_char, qpath: *const c_char) -> *mut c_char;

    // msg.c, net_chan.c
    pub fn MSG_Init(buf: *mut msg_t, data: *mut u8, length: c_int);
    pub fn NET_AdrToString(a: netadr_t) -> *const c_char;

    // the client (cl_main.c, or null_client.c in q3ded)
    pub fn CL_Shutdown();
    // input (sdl_input.c, or null_input.c in q3ded)
    pub fn IN_Init();
    pub fn IN_Frame();
    pub fn IN_Shutdown();
    pub fn Sys_SendKeyEvents();
    // the window (sdl_glimp.c); q3ded never calls it (Q3_DEDICATED_BUILD)
    pub fn GLimp_Shutdown();

    // q_shared.c (q3shared)
    pub fn Com_sprintf(dest: *mut c_char, size: c_int, fmt: *const c_char, ...);
    pub fn va(format: *const c_char, ...) -> *mut c_char;
    pub fn Q_stricmp(s1: *const c_char, s2: *const c_char) -> c_int;
    pub fn Q_strncpyz(dest: *mut c_char, src: *const c_char, destsize: c_int);
    pub fn Q_strcat(dest: *mut c_char, size: c_int, src: *const c_char);
}

// libc pieces the libc crate does not declare
extern "C" {
    pub static mut stdout: *mut libc::FILE;
    pub static mut stderr: *mut libc::FILE;
    pub fn lrintf(x: f32) -> c_long;
    pub fn inet_addr(cp: *const c_char) -> u32;
    pub fn gethostbyname(name: *const c_char) -> *mut hostent;
}

/// `struct hostent` (netdb.h)
#[repr(C)]
pub struct hostent {
    pub h_name: *mut c_char,
    pub h_aliases: *mut *mut c_char,
    pub h_addrtype: c_int,
    pub h_length: c_int,
    pub h_addr_list: *mut *mut c_char,
}

/// `errno`
#[inline]
pub unsafe fn errno() -> c_int {
    *libc::__errno_location()
}

/// `ERR_FATAL` (q_shared.h's errorParm_t)
pub const ERR_FATAL: c_int = 0;
