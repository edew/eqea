//! What the platform layer calls in the rest of the engine: qcommon and
//! q3shared. (The client, input and the window are q3host's.)

use std::ffi::{c_char, c_int, c_void};

use q3shared::cvar::CvarCell;

use crate::sys::{cvar_t, field_t, msg_t, netadr_t, xcommand_t};

// q_shared.c (q3shared)
pub use q3shared::q_shared::Q_stricmp;

// qcommon, through q3host's Engine (q3platform does not link qcommon).
// Under the C names, so the platform code reads as id's.
fn engine() -> &'static dyn q3host::Engine {
    q3host::engine()
}

pub unsafe fn Com_Init(command_line: *mut c_char) {
    engine().com_init(command_line)
}
pub unsafe fn Com_Frame() {
    engine().com_frame()
}
pub unsafe fn Com_FilterPath(filter: *mut c_char, name: *mut c_char, casesensitive: c_int) -> c_int {
    engine().com_filter_path(filter, name, casesensitive)
}
pub unsafe fn CopyString(s: *const c_char) -> *mut c_char {
    engine().copy_string(s)
}
pub unsafe fn Z_Malloc(size: c_int) -> *mut c_void {
    engine().z_malloc(size)
}
pub unsafe fn Z_Free(ptr: *mut c_void) {
    engine().z_free(ptr)
}
pub unsafe fn Field_Clear(edit: *mut field_t) {
    engine().field_clear(edit)
}
pub unsafe fn Field_CompleteCommand(edit: *mut field_t) {
    engine().field_complete_command(edit)
}
pub unsafe fn Cvar_Get(var_name: *const c_char, value: *const c_char, flags: c_int) -> *mut cvar_t {
    engine().cvar_get(var_name, value, flags)
}
pub unsafe fn Cvar_Set(var_name: *const c_char, value: *const c_char) {
    engine().cvar_set(var_name, value)
}
pub unsafe fn Cvar_SetValue(var_name: *const c_char, value: f32) {
    engine().cvar_set_value(var_name, value)
}
pub unsafe fn Cmd_AddCommand(cmd_name: *const c_char, function: xcommand_t) {
    engine().cmd_add_command(cmd_name, function)
}
pub unsafe fn MSG_Init(buf: *mut msg_t, data: *mut u8, length: c_int) {
    engine().msg_init(buf, data, length)
}
pub unsafe fn NET_AdrToString(a: netadr_t) -> *const c_char {
    engine().net_adr_to_string(a)
}

/// `ERR_FATAL` (q_shared.h's errorParm_t)
pub const ERR_FATAL: c_int = 0;

/// common.c's `com_dedicated`, empty until Com_Init registers it.
pub fn com_dedicated() -> &'static CvarCell {
    engine().com_dedicated()
}
