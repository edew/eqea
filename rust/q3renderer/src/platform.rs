//! What the renderer reaches by symbol name rather than through
//! refimport_t or a Rust path: the GLimp_* functions, which rust/q3sdl
//! defines (sdl_glimp.rs), and the three engine functions id's renderer
//! calls directly, Com_Printf and CM_ClusterPVS (qcommon) and
//! Sys_LowPhysicalMemory (q3platform). (GL itself is a Rust call: [`qgl`].)
//!
//! They stay link-by-name because the comparison tests put their own
//! behind the same names (q3ref-renderer's support.c: GLimp_* filling
//! glConfig, Com_Printf into the log, a fixed PVS), shared
//! by the Rust and the C renderer in one test binary. The engine's three
//! are upward calls (qcommon and the platform layer are the renderer's
//! host); they go when the host interface does.
#![allow(non_snake_case, non_upper_case_globals, clippy::all)]

use crate::types::*;
use std::ffi::{c_char, c_int, c_uchar};

/// The GL the renderer draws with (rust/q3vk's, or what was put in its
/// place with [`q3vk::set_gl`]: r_logFile's logger, the tests' recorder)
pub use q3vk::{gl as qgl, Gl};

extern "C" {
    pub fn Com_Printf(msg: *const c_char, ...);
    pub fn CM_ClusterPVS(cluster: c_int) -> *mut byte;
    pub fn Sys_LowPhysicalMemory() -> qboolean;
    pub fn GLimp_Init();
    pub fn GLimp_Shutdown();
    pub fn GLimp_EndFrame();
    pub fn GLimp_LogComment(comment: *mut c_char);
    pub fn GLimp_SetGamma(
        red: *mut c_uchar,
        green: *mut c_uchar,
        blue: *mut c_uchar,
    );
}
