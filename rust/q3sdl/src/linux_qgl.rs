//! linux_qgl.c's role: QGL_Init accepts only the Vulkan backend
//! (rust/q3vk), whose GL the renderer calls directly. There is no
//! r_logFile GL call log.
#![allow(non_upper_case_globals)]

use std::ffi::{c_char, c_int, c_void};

use crate::engine::*;
use crate::sdl_glimp::win;

/// QGL_Shutdown (the extensions stay as they were: QGL_Init clears them,
/// as in the C)
pub unsafe fn QGL_Shutdown() {
    win!().glw_state.OpenGLLib = std::ptr::null_mut();
}

/// QGL_Init: the renderer draws on the Vulkan backend. `dllname` must be
/// its name (r_glDriver "vulkan"): there is no OpenGL in this build.
pub unsafe fn QGL_Init(dllname: *const c_char) -> c_int {
    // only the Vulkan backend (rust/q3vk), whose GL functions are in the
    // executable; the device comes later, with the window
    if Q_stricmp(dllname, QVK_DRIVER_NAME.as_ptr()) != 0 {
        ri_printf!(PRINT_ALL, c"QGL_Init: no OpenGL in this build, only %s\n".as_ptr(), QVK_DRIVER_NAME.as_ptr());
        return qfalse;
    }
    // non-NULL: "a driver is loaded" (sdl_glimp.rs reads it)
    win!().glw_state.OpenGLLib = 1 as *mut c_void;
    q3vk::set_extensions(false, false);
    qtrue
}

