//! What the platform layer calls in the rest of the engine: qcommon and
//! q3shared.

use std::ffi::{c_int, CString};

use q3shared::cvar::CvarCell;

// q_shared.c (q3shared)
pub use q3shared::q_shared::Q_stricmp;

// qcommon, called directly. Under the C names, so the platform code reads
// as id's. (Cvar_Get and the others raise the error the engine's returns.)
pub use qcommon::cmd::Cmd_AddCommand;
pub use qcommon::common::{Com_FilterPath, Field_Clear, Field_CompleteCommand};
pub use qcommon::net_chan::NET_AdrToString;
pub use qcommon::raising::{cvar_get as Cvar_Get, cvar_set as Cvar_Set, cvar_set_value as Cvar_SetValue};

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
