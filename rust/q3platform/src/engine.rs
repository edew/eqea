//! What the platform layer calls in the rest of the engine: qcommon and
//! q3shared. (The client, input and the window are q3host's.)

use std::ffi::{c_int, CStr, CString};

use q3shared::cvar::CvarCell;
use q3shared::error::{ComResult, OrRaise};

use crate::sys::{field_t, msg_t, netadr_t};

// q_shared.c (q3shared)
pub use q3shared::q_shared::Q_stricmp;

// qcommon, through q3host's Engine (q3platform does not link qcommon).
// Under the C names, so the platform code reads as id's.
fn engine() -> &'static dyn q3host::Engine {
    q3host::engine()
}

pub fn Com_Init(command_line: &CStr) {
    engine().com_init(command_line)
}
pub fn Com_Frame() {
    engine().com_frame()
}
pub fn Com_FilterPath(filter: &CStr, name: &CStr, casesensitive: bool) -> bool {
    engine().com_filter_path(filter, name, casesensitive)
}
pub fn Field_Clear(edit: &mut field_t) {
    engine().field_clear(edit)
}
pub fn Field_CompleteCommand(edit: &mut field_t) {
    engine().field_complete_command(edit)
}
/// Cvar_Get; an error (Cvar_Get has none the C's callers see) is raised
pub fn Cvar_Get(var_name: &CStr, value: &CStr, flags: c_int) -> q3shared::cvar::CvarRef {
    let r: ComResult<_> = engine().cvar_get(var_name, value, flags);
    r.or_raise()
}
pub fn Cvar_Set(var_name: &CStr, value: &CStr) {
    engine().cvar_set(var_name, value)
}
pub fn Cvar_SetValue(var_name: &CStr, value: f32) {
    engine().cvar_set_value(var_name, value)
}
pub fn Cmd_AddCommand(cmd_name: &CStr, function: q3host::CmdFn) {
    engine().cmd_add_command(cmd_name, function)
}
pub fn MSG_Init(buf: &mut msg_t, length: c_int) {
    engine().msg_init(buf, length)
}
pub fn NET_AdrToString(a: netadr_t) -> CString {
    engine().net_adr_to_string(a)
}

/// Com_Printf of a formatted string (the C's `Com_Printf(fmt, ...)`)
pub fn com_print(s: &str) {
    q3shared::q_shared::com_printf(&CString::new(s).unwrap_or_default());
}

/// Com_DPrintf of a formatted string
pub fn com_dprint(s: &str) {
    q3shared::q_shared::com_dprintf(&CString::new(s).unwrap_or_default());
}

/// `ERR_FATAL` (q_shared.h's errorParm_t)
pub const ERR_FATAL: c_int = 0;

/// Com_Error(ERR_FATAL, ...) of a formatted string
pub fn com_fatal(s: &str) -> ! {
    q3shared::q_shared::com_error(ERR_FATAL, s.as_bytes())
}

/// common.c's `com_dedicated`, empty until Com_Init registers it.
pub fn com_dedicated() -> &'static CvarCell {
    engine().com_dedicated()
}
