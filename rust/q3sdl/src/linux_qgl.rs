//! The qgl* function pointers the renderer calls (linux_qgl.c's role),
//! bound by QGL_Init to the GL functions of the Vulkan backend (rust/q3vk,
//! through `qvk_get_proc_address`), and the GL call log (r_logFile).
//!
//! Only the GL functions q3vk implements are here (`q3vk::gl::proc_address`):
//! the 64 core ones in [`gl_functions!`]'s table, and the 5 extension ones
//! (multitexture, compiled vertex arrays) that GLW_InitExtensions binds.
//! id's linux_qgl.c had 347 entries for the GL drivers of 1999; the renderer
//! calls 65 of them.
//!
//! The pointers stay `#[no_mangle]` globals: the renderer reaches them by
//! name, and its tests (rust/q3ref-renderer's support.c) define their own
//! recording ones in their place.
//!
//! Logging: QGL_EnableLogging points each core pointer at a wrapper that
//! writes the call (its name and arguments) to gl.log, then makes it. One
//! generic printer ([`log_call`]) serves every wrapper. The extension
//! functions are not logged, as in the C.
#![allow(non_upper_case_globals)]

use std::ffi::{c_char, c_int, c_void};
use std::fmt::Write;
use std::mem::transmute;

use crate::engine::*;
use crate::sdl_glimp::glw_state;

pub type GLenum = u32;
pub type GLboolean = u8;
pub type GLbitfield = u32;
pub type GLint = i32;
pub type GLsizei = i32;
pub type GLubyte = u8;
pub type GLuint = u32;
pub type GLfloat = f32;
pub type GLclampf = f32;
pub type GLdouble = f64;
pub type GLclampd = f64;
pub type GLvoid = c_void;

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

/// Writes `name( arg, arg )` to gl.log
unsafe fn log_call(name: &str, args: &[&dyn GlArg]) {
    if glw_state.log_fp.is_null() {
        return;
    }
    let mut s = String::with_capacity(64);
    s.push_str(name);
    s.push('(');
    for (i, a) in args.iter().enumerate() {
        s.push_str(if i == 0 { " " } else { ", " });
        a.put(&mut s);
    }
    s.push_str(if args.is_empty() { ")\n" } else { " )\n" });
    libc::fwrite(s.as_ptr() as *const c_void, 1, s.len(), glw_state.log_fp);
}

/// The table: for each `qglName(args) -> ret`, the `#[no_mangle]` pointer
/// `qglName`, and a module `qglName` with the backend's function (`DLL`) and
/// the logging wrapper (`log`).
macro_rules! gl_functions {
    ($( $q:ident ( $($a:ident : $t:ty),* ) $(-> $r:ty)? ; )*) => {
        $(
            #[no_mangle]
            pub static mut $q: Option<unsafe extern "C" fn($($t),*) $(-> $r)?> = None;
            pub mod $q {
                #[allow(unused_imports)]
                use super::*;
                /// the backend's function, as QGL_Init bound it
                pub static mut DLL: Option<unsafe extern "C" fn($($t),*) $(-> $r)?> = None;
                pub unsafe extern "C" fn log($($a: $t),*) $(-> $r)? {
                    super::log_call(&stringify!($q)[1..], &[$(&$a as &dyn super::GlArg),*]);
                    (DLL.unwrap())($($a),*)
                }
            }
        )*

        /// the number of core entries
        pub const QGL_COUNT: usize = [$(stringify!($q)),*].len();

        /// binds every core pointer to the backend's function (NULL if it
        /// has none)
        unsafe fn bind_all() {
            $(
                $q::DLL = transmute(GPA(concat!(stringify!($q), "\0").as_ptr().add(1) as *const c_char));
                $q = $q::DLL;
            )*
        }

        unsafe fn clear_all() {
            $( $q = None; )*
        }

        /// the core pointers at the logging wrappers (`on`) or at the
        /// backend's functions
        unsafe fn set_logging(on: bool) {
            $(
                let dll = $q::DLL;
                $q = if on && dll.is_some() { Some($q::log) } else { dll };
            )*
        }

        /// Every core entry: (name, qgl pointer, the backend's function).
        pub unsafe fn qgl_table() -> Vec<(&'static str, *const c_void, *const c_void)> {
            vec![$(
                (stringify!($q), transmute::<_, *const c_void>($q), transmute::<_, *const c_void>($q::DLL)),
            )*]
        }
    };
}

gl_functions! {
    qglAlphaFunc(func: GLenum, ref_: GLclampf);
    qglArrayElement(i: GLint);
    qglBegin(mode: GLenum);
    qglBindTexture(target: GLenum, texture: GLuint);
    qglBlendFunc(sfactor: GLenum, dfactor: GLenum);
    qglCallList(list: GLuint);
    qglClear(mask: GLbitfield);
    qglClearColor(red: GLclampf, green: GLclampf, blue: GLclampf, alpha: GLclampf);
    qglClearDepth(depth: GLclampd);
    qglClearStencil(s: GLint);
    qglClipPlane(plane: GLenum, equation: *const GLdouble);
    qglColor3f(red: GLfloat, green: GLfloat, blue: GLfloat);
    qglColor4f(red: GLfloat, green: GLfloat, blue: GLfloat, alpha: GLfloat);
    qglColor4ubv(v: *const GLubyte);
    qglColorMask(red: GLboolean, green: GLboolean, blue: GLboolean, alpha: GLboolean);
    qglColorPointer(size: GLint, type_: GLenum, stride: GLsizei, pointer: *const GLvoid);
    qglCullFace(mode: GLenum);
    qglDeleteTextures(n: GLsizei, textures: *const GLuint);
    qglDepthFunc(func: GLenum);
    qglDepthMask(flag: GLboolean);
    qglDepthRange(zNear: GLclampd, zFar: GLclampd);
    qglDisable(cap: GLenum);
    qglDisableClientState(array: GLenum);
    qglDrawBuffer(mode: GLenum);
    qglDrawElements(mode: GLenum, count: GLsizei, type_: GLenum, indices: *const GLvoid);
    qglEnable(cap: GLenum);
    qglEnableClientState(array: GLenum);
    qglEnd();
    qglFinish();
    qglFlush();
    qglGetError() -> GLenum;
    qglGetIntegerv(pname: GLenum, params: *mut GLint);
    qglGetString(name: GLenum) -> *const GLubyte;
    qglLineWidth(width: GLfloat);
    qglLoadIdentity();
    qglLoadMatrixf(m: *const GLfloat);
    qglMatrixMode(mode: GLenum);
    qglOrtho(left: GLdouble, right: GLdouble, bottom: GLdouble, top: GLdouble, zNear: GLdouble, zFar: GLdouble);
    qglPolygonMode(face: GLenum, mode: GLenum);
    qglPolygonOffset(factor: GLfloat, units: GLfloat);
    qglPopMatrix();
    qglPushMatrix();
    qglReadPixels(x: GLint, y: GLint, width: GLsizei, height: GLsizei, format: GLenum, type_: GLenum, pixels: *mut GLvoid);
    qglScissor(x: GLint, y: GLint, width: GLsizei, height: GLsizei);
    qglShadeModel(mode: GLenum);
    qglStencilFunc(func: GLenum, ref_: GLint, mask: GLuint);
    qglStencilMask(mask: GLuint);
    qglStencilOp(fail: GLenum, zfail: GLenum, zpass: GLenum);
    qglTexCoord2f(s: GLfloat, t: GLfloat);
    qglTexCoord2fv(v: *const GLfloat);
    qglTexCoordPointer(size: GLint, type_: GLenum, stride: GLsizei, pointer: *const GLvoid);
    qglTexEnvf(target: GLenum, pname: GLenum, param: GLfloat);
    qglTexImage2D(target: GLenum, level: GLint, internalformat: GLint, width: GLsizei, height: GLsizei, border: GLint, format: GLenum, type_: GLenum, pixels: *const GLvoid);
    qglTexParameterf(target: GLenum, pname: GLenum, param: GLfloat);
    qglTexParameterfv(target: GLenum, pname: GLenum, params: *const GLfloat);
    qglTexParameteri(target: GLenum, pname: GLenum, param: GLint);
    qglTexSubImage2D(target: GLenum, level: GLint, xoffset: GLint, yoffset: GLint, width: GLsizei, height: GLsizei, format: GLenum, type_: GLenum, pixels: *const GLvoid);
    qglTranslatef(x: GLfloat, y: GLfloat, z: GLfloat);
    qglVertex2f(x: GLfloat, y: GLfloat);
    qglVertex3f(x: GLfloat, y: GLfloat, z: GLfloat);
    qglVertex3fv(v: *const GLfloat);
    qglVertexPointer(size: GLint, type_: GLenum, stride: GLsizei, pointer: *const GLvoid);
    qglViewport(x: GLint, y: GLint, width: GLsizei, height: GLsizei);
}

// the extensions, bound by GLW_InitExtensions (sdl_glimp.rs) when the
// cvars allow them
#[no_mangle]
pub static mut qglMultiTexCoord2fARB: Option<unsafe extern "C" fn(GLenum, GLfloat, GLfloat)> = None;
#[no_mangle]
pub static mut qglActiveTextureARB: Option<unsafe extern "C" fn(GLenum)> = None;
#[no_mangle]
pub static mut qglClientActiveTextureARB: Option<unsafe extern "C" fn(GLenum)> = None;
#[no_mangle]
pub static mut qglLockArraysEXT: Option<unsafe extern "C" fn(c_int, c_int)> = None;
#[no_mangle]
pub static mut qglUnlockArraysEXT: Option<unsafe extern "C" fn()> = None;

/// QGL_Shutdown: clears the core pointers (not the extensions', which
/// QGL_Init clears, as in the C)
#[no_mangle]
pub unsafe extern "C" fn QGL_Shutdown() {
    glw_state.OpenGLLib = std::ptr::null_mut();
    clear_all();
}

/// the Vulkan backend resolves the GL names it implements
#[allow(non_snake_case)]
unsafe fn GPA(a: *const c_char) -> *const c_void {
    qvk_get_proc_address(a)
}

/// QGL_Init: binds the qgl pointers to the Vulkan backend. `dllname` must
/// be its name (r_glDriver "vulkan"): there is no OpenGL in this build.
#[no_mangle]
pub unsafe extern "C" fn QGL_Init(dllname: *const c_char) -> c_int {
    // only the Vulkan backend (rust/q3vk), whose GL functions are in the
    // executable; the device comes later, with the window
    if Q_stricmp(dllname, QVK_DRIVER_NAME.as_ptr()) != 0 {
        (ri.Printf.unwrap())(PRINT_ALL, c"QGL_Init: no OpenGL in this build, only %s\n".as_ptr(), QVK_DRIVER_NAME.as_ptr());
        return qfalse;
    }
    // non-NULL: "a driver is loaded" (sdl_glimp.rs reads it)
    glw_state.OpenGLLib = 1 as *mut c_void;

    bind_all();

    qglLockArraysEXT = None;
    qglUnlockArraysEXT = None;
    qglActiveTextureARB = None;
    qglClientActiveTextureARB = None;
    qglMultiTexCoord2fARB = None;

    qtrue
}

static mut isEnabled: c_int = 0; // init

/// r_logFile: each call with `enable` counts r_logFile down by one frame
/// while logging; at 0 (or with `enable` 0) logging stops. The first
/// enable opens fs_basepath/gl.log.
#[no_mangle]
pub unsafe extern "C" fn QGL_EnableLogging(mut enable: c_int) {
    // bk001205 - fixed for new countdown

    // return if we're already active
    if isEnabled != 0 && enable != 0 {
        // decrement log counter and stop if it has reached 0
        (ri.Cvar_Set.unwrap())(c"r_logFile".as_ptr(), va(c"%d".as_ptr(), (*r_logFile).integer.wrapping_sub(1)));
        if (*r_logFile).integer != 0 {
            return;
        }
        enable = qfalse;
    }

    // return if we're already disabled
    if enable == 0 && isEnabled == 0 {
        return;
    }

    isEnabled = enable;

    if enable != 0 && glw_state.log_fp.is_null() {
        let mut aclock: libc::time_t = 0;
        let mut buffer = [0 as c_char; 1024];

        libc::time(&mut aclock);
        let newtime = libc::localtime(&aclock);

        let basedir = (ri.Cvar_Get.unwrap())(c"fs_basepath".as_ptr(), c"".as_ptr(), 0); // FIXME: userdir?
        c_assert(!basedir.is_null(), "basedir");
        Com_sprintf(buffer.as_mut_ptr(), 1024, c"%s/gl.log".as_ptr(), (*basedir).string);
        glw_state.log_fp = libc::fopen(buffer.as_ptr(), c"wt".as_ptr());
        c_assert(!glw_state.log_fp.is_null(), "glw_state.log_fp");
        (ri.Printf.unwrap())(PRINT_ALL, c"QGL_EnableLogging(%d): writing %s\n".as_ptr(), (*r_logFile).integer, buffer.as_ptr());

        libc::fprintf(glw_state.log_fp, c"%s\n".as_ptr(), asctime(newtime));
    }

    set_logging(enable != 0);
}
