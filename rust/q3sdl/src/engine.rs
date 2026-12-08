//! What the SDL layer and linux_qgl.c call in the rest of the engine (the
//! renderer's globals, qcommon, the platform layer, q3shared, q3vk), with
//! the C's signatures.

use std::ffi::{c_char, c_int, c_uint, c_void};

pub use crate::sys::*;

// the C's enums as the ints the C passes
pub const PRINT_ALL: c_int = crate::sys::PRINT_ALL as c_int;
pub const PRINT_WARNING: c_int = crate::sys::PRINT_WARNING as c_int;
pub const ERR_FATAL: c_int = crate::sys::ERR_FATAL as c_int;
pub const EXEC_APPEND: c_int = crate::sys::EXEC_APPEND as c_int;

pub const qfalse: c_int = 0;
pub const qtrue: c_int = 1;

/// qvk.h's `QVK_DRIVER_NAME`
pub const QVK_DRIVER_NAME: &std::ffi::CStr = c"vulkan";

/// qvk.h's `qvk_init_t`
#[repr(C)]
pub struct qvk_init_t {
    /// console print; the string ends in a newline
    pub print: Option<unsafe extern "C" fn(msg: *const c_char)>,
    /// create a VkSurfaceKHR for the window on a VkInstance; nonzero on success
    pub create_surface: Option<unsafe extern "C" fn(instance: u64, surface: *mut u64) -> c_int>,
    /// instance extensions the window system needs
    pub instance_extensions: *const *const c_char,
    pub num_instance_extensions: c_uint,
    /// the size the renderer draws at
    pub width: c_int,
    pub height: c_int,
    /// Khronos validation: 0 off, 1 on, anything else on in debug builds
    pub validation: c_int,
    pub swap_interval: c_int,
}

extern "C" {
    // the renderer (tr_init.c)
    pub static mut glConfig: glconfig_t;
    pub static mut glState: glstate_t;
    pub static mut ri: refimport_t;
    pub static mut r_mode: *mut cvar_t;
    pub static mut r_fullscreen: *mut cvar_t;
    pub static mut r_allowExtensions: *mut cvar_t;
    pub static mut r_ext_compressed_textures: *mut cvar_t;
    pub static mut r_ext_multitexture: *mut cvar_t;
    pub static mut r_ext_compiled_vertex_array: *mut cvar_t;
    pub static mut r_ext_texture_env_add: *mut cvar_t;
    pub static mut r_glDriver: *mut cvar_t;
    pub static mut r_swapInterval: *mut cvar_t;
    pub static mut r_logFile: *mut cvar_t;
    pub fn R_GetModeInfo(width: *mut c_int, height: *mut c_int, windowAspect: *mut f32, mode: c_int) -> c_int;

    // the client (cl_main.c) and sound (snd_dma.c)
    pub static mut cls: clientStatic_t;
    pub static mut dma: dma_t;

    // qcommon
    pub fn Com_Printf(fmt: *const c_char, ...);
    pub fn Cvar_Get(var_name: *const c_char, value: *const c_char, flags: c_int) -> *mut cvar_t;
    pub fn Cvar_VariableValue(var_name: *const c_char) -> f32;
    pub fn Cbuf_ExecuteText(exec_when: c_int, text: *const c_char);

    // the platform layer (unix_main.c, linux_signals.c, linux_common.c)
    pub fn Sys_QueEvent(time: c_int, type_: sysEventType_t, value: c_int, value2: c_int, ptrLength: c_int, ptr: *mut c_void);
    pub fn InitSig();
    pub fn Com_Memset(dest: *mut c_void, val: c_int, count: usize);

    // q_shared.c (q3shared)
    pub fn Q_stricmp(s1: *const c_char, s2: *const c_char) -> c_int;
    pub fn Q_stricmpn(s1: *const c_char, s2: *const c_char, n: c_int) -> c_int;
    pub fn Q_strncpyz(dest: *mut c_char, src: *const c_char, destsize: c_int);
    pub fn Q_strlwr(s1: *mut c_char) -> *mut c_char;
    pub fn Com_sprintf(dest: *mut c_char, size: c_int, fmt: *const c_char, ...);
    pub fn va(format: *const c_char, ...) -> *mut c_char;

    // the Vulkan backend (rust/q3vk)
    pub fn qvk_init(init: *const qvk_init_t) -> c_int;
    pub fn qvk_shutdown();
    pub fn qvk_swap_buffers();
    pub fn qvk_set_swap_interval(interval: c_int);
    pub fn qvk_get_proc_address(name: *const c_char) -> *const c_void;
}

/// `assert(e)`: on in debug builds (no NDEBUG), as in the C
#[inline]
pub fn c_assert(e: bool, what: &str) {
    if cfg!(debug_assertions) && !e {
        eprintln!("Assertion `{what}' failed.");
        unsafe { libc::abort() };
    }
}
