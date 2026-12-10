//! linux_qgl.c's role: QGL_Init picks the Vulkan backend (rust/q3vk), whose
//! [`q3vk::Gl`] the renderer calls directly, and r_logFile's GL call log.
//!
//! Logging: QGL_EnableLogging makes [`LOGGED`] the GL the renderer calls
//! ([`q3vk::set_gl`]); it writes each core call (its name and arguments)
//! to gl.log, then makes it on q3vk. One generic printer ([`log_call`])
//! serves every function. The extension functions are not logged, as in
//! the C.
#![allow(non_upper_case_globals)]

use std::ffi::{c_char, c_int, c_void};
use std::fmt::Write;

use q3vk::{Gl, VULKAN};

use crate::engine::*;
use crate::sdl_glimp::win;

extern "C" {
    fn asctime(tm: *const libc::tm) -> *mut c_char;
}

/// An argument of a logged GL call, as gl.log shows it
trait GlArg {
    fn put(&self, s: &mut String);
}
macro_rules! gl_arg_display {
    ($($t:ty)*) => {$(
        impl GlArg for $t {
            fn put(&self, s: &mut String) {
                let _ = write!(s, "{}", self);
            }
        }
    )*};
}
gl_arg_display!(u8 i32 u32 f32 f64);
impl<T> GlArg for *const T {
    fn put(&self, s: &mut String) {
        let _ = write!(s, "{:p}", *self);
    }
}
impl<T> GlArg for *mut T {
    fn put(&self, s: &mut String) {
        let _ = write!(s, "{:p}", *self);
    }
}

/// Writes `glName( arg, arg )` to gl.log
unsafe fn log_call(name: &str, args: &[&dyn GlArg]) {
    if win!().glw_state.log_fp.is_null() {
        return;
    }
    let mut s = String::with_capacity(64);
    s.push_str("gl");
    s.push_str(name);
    s.push('(');
    for (i, a) in args.iter().enumerate() {
        s.push_str(if i == 0 { " " } else { ", " });
        a.put(&mut s);
    }
    s.push_str(if args.is_empty() { ")\n" } else { " )\n" });
    libc::fwrite(s.as_ptr() as *const c_void, 1, s.len(), win!().glw_state.log_fp);
}

/// The r_logFile logger: logs each core call, then makes it on q3vk
pub struct Logged;
pub static LOGGED: Logged = Logged;

macro_rules! logged {
    ($( [$($u:tt)?] $name:ident ( $($a:ident : $t:ty),* ) $(-> $r:ty)? ; )*) => {
        #[allow(non_snake_case)]
        impl Gl for Logged {
            $(
                $($u)? fn $name(&self, $($a: $t),*) $(-> $r)? {
                    unsafe { log_call(stringify!($name), &[$(&$a as &dyn GlArg),*]) };
                    #[allow(unused_unsafe)]
                    unsafe { VULKAN.$name($($a),*) }
                }
            )*
            fn ActiveTextureARB(&self, texture: u32) {
                VULKAN.ActiveTextureARB(texture)
            }
            fn ClientActiveTextureARB(&self, texture: u32) {
                VULKAN.ClientActiveTextureARB(texture)
            }
            fn MultiTexCoord2fARB(&self, texture: u32, s: f32, t: f32) {
                VULKAN.MultiTexCoord2fARB(texture, s, t)
            }
            fn LockArraysEXT(&self, first: i32, count: i32) {
                VULKAN.LockArraysEXT(first, count)
            }
            fn UnlockArraysEXT(&self) {
                VULKAN.UnlockArraysEXT()
            }
            fn multitexture(&self) -> bool {
                VULKAN.multitexture()
            }
            fn compiled_vertex_arrays(&self) -> bool {
                VULKAN.compiled_vertex_arrays()
            }
        }
    };
}
q3vk::gl_functions!(logged);

/// QGL_Shutdown: the renderer's calls go to q3vk unlogged (the extensions
/// stay as they were: QGL_Init clears them, as in the C)
pub unsafe fn QGL_Shutdown() {
    win!().glw_state.OpenGLLib = std::ptr::null_mut();
    q3vk::set_gl(&VULKAN);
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
    q3vk::set_gl(&VULKAN);
    q3vk::set_extensions(false, false);
    qtrue
}


/// r_logFile: each call with `enable` counts r_logFile down by one frame
/// while logging; at 0 (or with `enable` 0) logging stops. The first
/// enable opens fs_basepath/gl.log.
pub unsafe fn QGL_EnableLogging(mut enable: c_int) {
    // bk001205 - fixed for new countdown

    // return if we're already active
    if win!().logEnabled != 0 && enable != 0 {
        // decrement log counter and stop if it has reached 0
        (ri.Cvar_Set.unwrap())(c"r_logFile".as_ptr(), va!(c"%d".as_ptr(), r_logFile.get().integer().wrapping_sub(1)));
        if r_logFile.get().integer() != 0 {
            return;
        }
        enable = qfalse;
    }

    // return if we're already disabled
    if enable == 0 && win!().logEnabled == 0 {
        return;
    }

    win!().logEnabled = enable;

    if enable != 0 && win!().glw_state.log_fp.is_null() {
        let mut aclock: libc::time_t = 0;
        let mut buffer = [0 as c_char; 1024];

        libc::time(&mut aclock);
        let newtime = libc::localtime(&aclock);

        let basedir = (ri.Cvar_Get.unwrap())(c"fs_basepath".as_ptr(), c"".as_ptr(), 0); // FIXME: userdir?
        c_assert(!basedir.is_null(), "basedir");
        com_sprintf!(buffer.as_mut_ptr(), 1024, c"%s/gl.log".as_ptr(), (*basedir).string);
        win!().glw_state.log_fp = libc::fopen(buffer.as_ptr(), c"wt".as_ptr());
        c_assert(!win!().glw_state.log_fp.is_null(), "glw_state.log_fp");
        ri_printf!(PRINT_ALL, c"QGL_EnableLogging(%d): writing %s\n".as_ptr(), r_logFile.get().integer(), buffer.as_ptr());

        libc::fprintf(win!().glw_state.log_fp, c"%s\n".as_ptr(), asctime(newtime));
    }

    q3vk::set_gl(if enable != 0 { &LOGGED } else { &VULKAN });
}
