//! What the SDL layer calls in the rest of the engine: q3vk, the platform
//! layer, the renderer's globals and q3shared by Rust path; qcommon through
//! q3host's Engine.

use std::ffi::{c_int, CStr, CString};

pub use crate::sys::*;
pub use q3shared::cvar::{CvarCell, CvarRef};
use q3shared::error::OrRaise;

// the C's enums as the ints the C passes
pub const PRINT_ALL: c_int = crate::sys::PRINT_ALL as c_int;
pub const ERR_FATAL: c_int = crate::sys::ERR_FATAL as c_int;
pub const EXEC_APPEND: c_int = crate::sys::EXEC_APPEND as c_int;

/// qvk.h's `QVK_DRIVER_NAME`
pub const QVK_DRIVER_NAME: &CStr = c"vulkan";

// the Vulkan backend (rust/q3vk); its Init is qvk.h's qvk_init_t
pub use q3vk::{qvk_init, qvk_set_swap_interval, qvk_shutdown, qvk_swap_buffers, Init as qvk_init_t};
// the platform layer (unix_main.c)
pub use q3platform::unix_main::Sys_QueEvent;
// q_shared.c (q3shared)
pub use q3shared::q_shared::{Q_stricmp, Q_strncpyz};

// The renderer's cvars (tr_init.c's `cvar_t *r_mode` ...) and R_GetModeInfo,
// by Rust path
pub use q3renderer::tr_init::{
    r_allowExtensions, r_ext_compressed_textures, r_ext_multitexture, r_ext_texture_env_add, r_fullscreen, r_glDriver,
    r_mode, r_swapInterval, R_GetModeInfo,
};

/// A C string from text; a NUL in it ends it, as it would in C
pub fn cs(s: &str) -> CString {
    let end = s.find('\0').unwrap_or(s.len());
    CString::new(&s[..end]).unwrap_or_default()
}

// qcommon, through q3host's Engine (q3sdl does not link qcommon), under
// the C names
pub fn Cvar_Get(var_name: &CStr, value: &CStr, flags: c_int) -> CvarRef {
    q3host::engine().cvar_get(var_name, value, flags).or_raise()
}
pub fn Cvar_VariableValue(var_name: &CStr) -> f32 {
    q3host::engine().cvar_variable_value(var_name)
}
pub fn Cbuf_ExecuteText(exec_when: c_int, text: &CStr) {
    q3host::engine().cbuf_execute_text(exec_when, text)
}

/// Com_Printf of text
pub fn com_print(msg: &str) {
    q3shared::q_shared::com_printf(&cs(msg));
}

/// The renderer's `ri.Printf(level, ...)` of text
pub fn ri_print(level: c_int, msg: &str) {
    q3renderer::ri().Printf(level, &cs(msg));
}

/// The renderer's `ri.Error(level, ...)` of text: does not return
pub fn ri_error(level: c_int, msg: &str) -> ! {
    q3renderer::ri().Error(level, &cs(msg));
    std::process::abort()
}
