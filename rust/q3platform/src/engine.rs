//! What the platform layer calls in the rest of the engine: qcommon and
//! q3shared. (The client, input and the window are q3host's.)

use std::ffi::{c_char, c_int, c_long, c_void};

use q3shared::cvar::CvarCell;

use crate::sys::{cvar_t, field_t, msg_t, netadr_t, xcommand_t};

// q_shared.c (q3shared)
pub use q3shared::q_shared::{Q_strcat, Q_stricmp, Q_strncpyz};

// qcommon, resolved by name at link time: q3platform's tests run the C
// oracle and the port against one logging shim of these functions
// (q3ref-platform's shim.c), which the C calls by name and which would
// clash with the real ones if q3platform linked qcommon.
extern "C" {
    // common.c
    pub fn Com_Init(commandLine: *mut c_char);
    pub fn Com_Frame();
    pub fn Com_FilterPath(filter: *mut c_char, name: *mut c_char, casesensitive: c_int) -> c_int;
    pub fn CopyString(in_: *const c_char) -> *mut c_char;
    pub fn Z_Malloc(size: c_int) -> *mut c_void;
    pub fn Z_Free(ptr: *mut c_void);
    pub fn Field_Clear(edit: *mut field_t);
    pub fn Field_CompleteCommand(edit: *mut field_t);
    #[link_name = "com_dedicated"]
    static COM_DEDICATED: CvarCell;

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

/// common.c's `com_dedicated` (a `cvar_t *`: CvarCell is transparent over
/// one), empty until Com_Init registers it.
pub fn com_dedicated() -> &'static CvarCell {
    // SAFETY: a static the engine (or the tests' shim.c) defines; its
    // contents are an atomic pointer
    unsafe { &COM_DEDICATED }
}
