//! What the SDL layer and linux_qgl.c call in the rest of the engine: q3vk,
//! the platform layer and q3shared by Rust path; the renderer's globals,
//! the client's and qcommon by name, with the C's signatures.

use std::ffi::{c_char, c_int};

pub use crate::sys::*;
pub use q3shared::cvar::{CvarCell, CvarRef};

// the C's enums as the ints the C passes
pub const PRINT_ALL: c_int = crate::sys::PRINT_ALL as c_int;
pub const PRINT_WARNING: c_int = crate::sys::PRINT_WARNING as c_int;
pub const ERR_FATAL: c_int = crate::sys::ERR_FATAL as c_int;
pub const EXEC_APPEND: c_int = crate::sys::EXEC_APPEND as c_int;

pub const qfalse: c_int = 0;
pub const qtrue: c_int = 1;

/// qvk.h's `QVK_DRIVER_NAME`
pub const QVK_DRIVER_NAME: &std::ffi::CStr = c"vulkan";

// the Vulkan backend (rust/q3vk); its Init is qvk.h's qvk_init_t
pub use q3vk::{qvk_init, qvk_set_swap_interval, qvk_shutdown, qvk_swap_buffers, Init as qvk_init_t};
// the platform layer (unix_main.c, linux_signals.c, linux_common.c)
pub use q3platform::linux_common::Com_Memset;
pub use q3platform::linux_signals::InitSig;
pub use q3platform::unix_main::Sys_QueEvent;
// q_shared.c (q3shared)
pub use q3shared::q_shared::{Q_stricmp, Q_strlwr, Q_strncpyz};

// The renderer's cvars (tr_init.c's `cvar_t *r_mode` ...): a CvarCell has
// the layout of a `cvar_t *`, and only Cvar_Get's result is stored there.
unsafe extern "C" {
    pub safe static r_mode: CvarCell;
    pub safe static r_fullscreen: CvarCell;
    pub safe static r_allowExtensions: CvarCell;
    pub safe static r_ext_compressed_textures: CvarCell;
    pub safe static r_ext_multitexture: CvarCell;
    pub safe static r_ext_compiled_vertex_array: CvarCell;
    pub safe static r_ext_texture_env_add: CvarCell;
    pub safe static r_glDriver: CvarCell;
    pub safe static r_swapInterval: CvarCell;
    pub safe static r_logFile: CvarCell;
}

// What the SDL layer calls in crates that depend on it or are linked
// beside it, resolved by name at link time (the renderer, the client and
// qcommon in quake3; q3ref-platform's shim and shim_sdl.c in the tests).
extern "C" {
    // the renderer (tr_init.c)
    pub static mut glConfig: glconfig_t;
    pub static mut glState: glstate_t;
    pub static mut ri: refimport_t;
    pub fn R_GetModeInfo(width: *mut c_int, height: *mut c_int, windowAspect: *mut f32, mode: c_int) -> c_int;

    // the client (cl_main.c) and sound (snd_dma.c)
    pub static mut cls: clientStatic_t;
    pub static mut dma: dma_t;

    // qcommon
    pub fn Cvar_Get(var_name: *const c_char, value: *const c_char, flags: c_int) -> *mut cvar_t;
    pub fn Cvar_VariableValue(var_name: *const c_char) -> f32;
    pub fn Cbuf_ExecuteText(exec_when: c_int, text: *const c_char);
}

/// `assert(e)`: on in debug builds (no NDEBUG), as in the C
#[inline]
/// ri_printf!'s formatting: into a MAXPRINTMSG (4096) buffer, as the
/// engine's CL_RefPrintf formats
pub unsafe fn ri_printf_fmt(level: c_int, f: q3shared::Fmt) {
    let mut msg = [0 as c_char; 4096];
    f(msg.as_mut_ptr(), msg.len());
    (ri.Printf.unwrap())(level, msg.as_ptr());
}

/// ri_error!'s formatting: into a MAXPRINTMSG (4096) buffer, as the
/// engine's Com_Error formats
pub unsafe fn ri_error_fmt(level: c_int, f: q3shared::Fmt) -> ! {
    let mut msg = [0 as c_char; 4096];
    f(msg.as_mut_ptr(), msg.len());
    (ri.Error.unwrap())(level, msg.as_ptr());
    std::process::abort()
}

pub fn c_assert(e: bool, what: &str) {
    if cfg!(debug_assertions) && !e {
        eprintln!("Assertion `{what}' failed.");
        unsafe { libc::abort() };
    }
}
