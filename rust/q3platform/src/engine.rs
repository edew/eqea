//! What the platform layer calls in the rest of the engine: qcommon and
//! q3shared.

use std::ffi::{c_int, CStr, CString};

use q3shared::cvar::CvarCell;

use crate::sys::{field_t, msg_t, netadr_t};

// q_shared.c (q3shared)
pub use q3shared::q_shared::Q_stricmp;

// qcommon, called directly. Under the C names, so the platform code reads
// as id's.
pub fn Com_FilterPath(filter: &CStr, name: &CStr, casesensitive: bool) -> bool {
    qcommon::common::Com_FilterPath(filter, name, casesensitive as c_int) != 0
}
pub fn Field_Clear(edit: &mut field_t) {
    qcommon::common::Field_Clear(edit)
}
pub fn Field_CompleteCommand(edit: &mut field_t) {
    qcommon::common::Field_CompleteCommand(edit)
}
/// Cvar_Get; an error (Cvar_Get has none the C's callers see) is raised
pub fn Cvar_Get(var_name: &CStr, value: &CStr, flags: c_int) -> q3shared::cvar::CvarRef {
    qcommon::raising::cvar_get(var_name, value, flags)
}
pub fn Cvar_Set(var_name: &CStr, value: &CStr) {
    qcommon::raising::cvar_set(var_name, value)
}
pub fn Cvar_SetValue(var_name: &CStr, value: f32) {
    qcommon::raising::cvar_set_value(var_name, value)
}
pub fn Cmd_AddCommand(cmd_name: &CStr, function: qcommon::cmd::CmdFn) {
    qcommon::cmd::Cmd_AddCommand(cmd_name, function)
}
pub fn NET_AdrToString(a: netadr_t) -> CString {
    qcommon::net_chan::NET_AdrToString(a)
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
    &qcommon::common::com_dedicated
}
