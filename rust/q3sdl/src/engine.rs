//! What the SDL layer calls in the rest of the engine: q3vk, the platform
//! layer, the renderer's globals and q3shared by Rust path; qcommon through
//! q3host's Engine, under the C's names.

use std::ffi::{c_char, c_int};

pub use crate::sys::*;
pub use q3shared::cvar::{CvarCell, CvarRef};

/// The renderer's `glConfig`, as a place
macro_rules! glConfig {
    () => {
        (*$crate::engine::GL_CONFIG.as_ptr())
    };
}
pub(crate) use glConfig;

/// The renderer's `ri`, as a place
macro_rules! ri {
    () => {
        (*$crate::engine::RI.as_ptr())
    };
}
pub(crate) use ri;

// the C's enums as the ints the C passes
pub const PRINT_ALL: c_int = crate::sys::PRINT_ALL as c_int;
pub const ERR_FATAL: c_int = crate::sys::ERR_FATAL as c_int;
pub const EXEC_APPEND: c_int = crate::sys::EXEC_APPEND as c_int;

pub const qfalse: c_int = 0;
pub const qtrue: c_int = 1;

/// qvk.h's `QVK_DRIVER_NAME`
pub const QVK_DRIVER_NAME: &std::ffi::CStr = c"vulkan";

// the Vulkan backend (rust/q3vk); its Init is qvk.h's qvk_init_t
pub use q3vk::{qvk_init, qvk_set_swap_interval, qvk_shutdown, qvk_swap_buffers, Init as qvk_init_t};
// the platform layer (unix_main.c)
pub use q3platform::unix_main::Sys_QueEvent;
// q_shared.c (q3shared)
pub use q3shared::q_shared::{Q_stricmp, Q_strlwr, Q_strncpyz};

// The renderer's cvars (tr_init.c's `cvar_t *r_mode` ...), glConfig, ri and
// R_GetModeInfo, by Rust path
pub use q3renderer::tr_init::{
    r_allowExtensions, r_ext_compressed_textures, r_ext_multitexture, r_ext_texture_env_add, r_fullscreen,
    r_glDriver, r_mode, r_swapInterval, R_GetModeInfo,
};
pub use q3renderer::tr_init::GL_CONFIG;
pub use q3renderer::ri as RI;

// qcommon, through q3host's Engine (q3sdl does not link qcommon), under
// the C names
pub unsafe fn Cvar_Get(var_name: *const c_char, value: *const c_char, flags: c_int) -> *mut cvar_t {
    q3host::engine().cvar_get(var_name, value, flags)
}
pub unsafe fn Cvar_VariableValue(var_name: *const c_char) -> f32 {
    q3host::engine().cvar_variable_value(var_name)
}
pub unsafe fn Cbuf_ExecuteText(exec_when: c_int, text: *const c_char) {
    q3host::engine().cbuf_execute_text(exec_when, text)
}

/// `assert(e)`: on in debug builds (no NDEBUG), as in the C
#[inline]
/// ri_printf!'s formatting: into a MAXPRINTMSG (4096) buffer, as the
/// engine's CL_RefPrintf formats
pub unsafe fn ri_printf_fmt(level: c_int, f: q3shared::Fmt) {
    let mut msg = [0 as c_char; 4096];
    f(msg.as_mut_ptr(), msg.len());
    (ri!().Printf.unwrap())(level, msg.as_ptr());
}

/// ri_error!'s formatting: into a MAXPRINTMSG (4096) buffer, as the
/// engine's Com_Error formats
pub unsafe fn ri_error_fmt(level: c_int, f: q3shared::Fmt) -> ! {
    let mut msg = [0 as c_char; 4096];
    f(msg.as_mut_ptr(), msg.len());
    (ri!().Error.unwrap())(level, msg.as_ptr());
    std::process::abort()
}
