//! What the renderer reaches by symbol name rather than through
//! refimport_t or a Rust path: the qgl* function pointers (qgl.h) and the
//! GLimp_* functions, which rust/q3sdl defines (linux_qgl.rs, sdl_glimp.rs:
//! GL on rust/q3vk), and the three engine functions id's renderer calls
//! directly, Com_Printf and CM_ClusterPVS (qcommon) and
//! Sys_LowPhysicalMemory (q3platform).
//!
//! They stay link-by-name because the comparison tests put their own
//! behind the same names (q3ref-renderer's support.c: a recording qgl,
//! GLimp_* filling glConfig, Com_Printf into the log, a fixed PVS), shared
//! by the Rust and the C renderer in one test binary. The engine's three
//! are upward calls (qcommon and the platform layer are the renderer's
//! host); they go when the host interface does.
#![allow(non_snake_case, non_upper_case_globals, clippy::all)]

use crate::types::*;
use std::ffi::{c_char, c_int, c_uchar};

extern "C" {
    pub fn Com_Printf(msg: *const c_char, ...);
    pub fn CM_ClusterPVS(cluster: c_int) -> *mut byte;
    pub fn Sys_LowPhysicalMemory() -> qboolean;
    pub static mut qglMultiTexCoord2fARB:
        ::std::option::Option<unsafe extern "C" fn(texture: GLenum, s: GLfloat, t: GLfloat)>;
    pub static mut qglActiveTextureARB:
        ::std::option::Option<unsafe extern "C" fn(texture: GLenum)>;
    pub static mut qglClientActiveTextureARB:
        ::std::option::Option<unsafe extern "C" fn(texture: GLenum)>;
    pub static mut qglLockArraysEXT:
        ::std::option::Option<unsafe extern "C" fn(arg1: GLint, arg2: GLint)>;
    pub static mut qglUnlockArraysEXT: ::std::option::Option<unsafe extern "C" fn()>;
    pub static mut qglAlphaFunc:
        ::std::option::Option<unsafe extern "C" fn(func: GLenum, ref_: GLclampf)>;
    pub static mut qglArrayElement: ::std::option::Option<unsafe extern "C" fn(i: GLint)>;
    pub static mut qglBegin: ::std::option::Option<unsafe extern "C" fn(mode: GLenum)>;
    pub static mut qglBindTexture:
        ::std::option::Option<unsafe extern "C" fn(target: GLenum, texture: GLuint)>;
    pub static mut qglBlendFunc:
        ::std::option::Option<unsafe extern "C" fn(sfactor: GLenum, dfactor: GLenum)>;
    pub static mut qglClear: ::std::option::Option<unsafe extern "C" fn(mask: GLbitfield)>;
    pub static mut qglClearColor: ::std::option::Option<
        unsafe extern "C" fn(red: GLclampf, green: GLclampf, blue: GLclampf, alpha: GLclampf),
    >;
    pub static mut qglClearDepth: ::std::option::Option<unsafe extern "C" fn(depth: GLclampd)>;
    pub static mut qglClearStencil: ::std::option::Option<unsafe extern "C" fn(s: GLint)>;
    pub static mut qglClipPlane:
        ::std::option::Option<unsafe extern "C" fn(plane: GLenum, equation: *const GLdouble)>;
    pub static mut qglColor3f:
        ::std::option::Option<unsafe extern "C" fn(red: GLfloat, green: GLfloat, blue: GLfloat)>;
    pub static mut qglColor4f: ::std::option::Option<
        unsafe extern "C" fn(red: GLfloat, green: GLfloat, blue: GLfloat, alpha: GLfloat),
    >;
    pub static mut qglColor4ubv: ::std::option::Option<unsafe extern "C" fn(v: *const GLubyte)>;
    pub static mut qglColorMask: ::std::option::Option<
        unsafe extern "C" fn(red: GLboolean, green: GLboolean, blue: GLboolean, alpha: GLboolean),
    >;
    pub static mut qglColorPointer: ::std::option::Option<
        unsafe extern "C" fn(size: GLint, type_: GLenum, stride: GLsizei, pointer: *const GLvoid),
    >;
    pub static mut qglCullFace: ::std::option::Option<unsafe extern "C" fn(mode: GLenum)>;
    pub static mut qglDeleteTextures:
        ::std::option::Option<unsafe extern "C" fn(n: GLsizei, textures: *const GLuint)>;
    pub static mut qglDepthFunc: ::std::option::Option<unsafe extern "C" fn(func: GLenum)>;
    pub static mut qglDepthMask: ::std::option::Option<unsafe extern "C" fn(flag: GLboolean)>;
    pub static mut qglDepthRange:
        ::std::option::Option<unsafe extern "C" fn(zNear: GLclampd, zFar: GLclampd)>;
    pub static mut qglDisable: ::std::option::Option<unsafe extern "C" fn(cap: GLenum)>;
    pub static mut qglDisableClientState:
        ::std::option::Option<unsafe extern "C" fn(array: GLenum)>;
    pub static mut qglDrawBuffer: ::std::option::Option<unsafe extern "C" fn(mode: GLenum)>;
    pub static mut qglDrawElements: ::std::option::Option<
        unsafe extern "C" fn(mode: GLenum, count: GLsizei, type_: GLenum, indices: *const GLvoid),
    >;
    pub static mut qglEnable: ::std::option::Option<unsafe extern "C" fn(cap: GLenum)>;
    pub static mut qglEnableClientState: ::std::option::Option<unsafe extern "C" fn(array: GLenum)>;
    pub static mut qglEnd: ::std::option::Option<unsafe extern "C" fn()>;
    pub static mut qglFinish: ::std::option::Option<unsafe extern "C" fn()>;
    pub static mut qglGetError: ::std::option::Option<unsafe extern "C" fn() -> GLenum>;
    pub static mut qglGetIntegerv:
        ::std::option::Option<unsafe extern "C" fn(pname: GLenum, params: *mut GLint)>;
    pub static mut qglLineWidth: ::std::option::Option<unsafe extern "C" fn(width: GLfloat)>;
    pub static mut qglLoadIdentity: ::std::option::Option<unsafe extern "C" fn()>;
    pub static mut qglLoadMatrixf: ::std::option::Option<unsafe extern "C" fn(m: *const GLfloat)>;
    pub static mut qglMatrixMode: ::std::option::Option<unsafe extern "C" fn(mode: GLenum)>;
    pub static mut qglOrtho: ::std::option::Option<
        unsafe extern "C" fn(
            left: GLdouble,
            right: GLdouble,
            bottom: GLdouble,
            top: GLdouble,
            zNear: GLdouble,
            zFar: GLdouble,
        ),
    >;
    pub static mut qglPolygonMode:
        ::std::option::Option<unsafe extern "C" fn(face: GLenum, mode: GLenum)>;
    pub static mut qglPolygonOffset:
        ::std::option::Option<unsafe extern "C" fn(factor: GLfloat, units: GLfloat)>;
    pub static mut qglPopMatrix: ::std::option::Option<unsafe extern "C" fn()>;
    pub static mut qglPushMatrix: ::std::option::Option<unsafe extern "C" fn()>;
    pub static mut qglReadPixels: ::std::option::Option<
        unsafe extern "C" fn(
            x: GLint,
            y: GLint,
            width: GLsizei,
            height: GLsizei,
            format: GLenum,
            type_: GLenum,
            pixels: *mut GLvoid,
        ),
    >;
    pub static mut qglScissor: ::std::option::Option<
        unsafe extern "C" fn(x: GLint, y: GLint, width: GLsizei, height: GLsizei),
    >;
    pub static mut qglShadeModel: ::std::option::Option<unsafe extern "C" fn(mode: GLenum)>;
    pub static mut qglStencilFunc:
        ::std::option::Option<unsafe extern "C" fn(func: GLenum, ref_: GLint, mask: GLuint)>;
    pub static mut qglStencilMask: ::std::option::Option<unsafe extern "C" fn(mask: GLuint)>;
    pub static mut qglStencilOp:
        ::std::option::Option<unsafe extern "C" fn(fail: GLenum, zfail: GLenum, zpass: GLenum)>;
    pub static mut qglTexCoord2f:
        ::std::option::Option<unsafe extern "C" fn(s: GLfloat, t: GLfloat)>;
    pub static mut qglTexCoord2fv: ::std::option::Option<unsafe extern "C" fn(v: *const GLfloat)>;
    pub static mut qglTexCoordPointer: ::std::option::Option<
        unsafe extern "C" fn(size: GLint, type_: GLenum, stride: GLsizei, pointer: *const GLvoid),
    >;
    pub static mut qglTexEnvf:
        ::std::option::Option<unsafe extern "C" fn(target: GLenum, pname: GLenum, param: GLfloat)>;
    pub static mut qglTexImage2D: ::std::option::Option<
        unsafe extern "C" fn(
            target: GLenum,
            level: GLint,
            internalformat: GLint,
            width: GLsizei,
            height: GLsizei,
            border: GLint,
            format: GLenum,
            type_: GLenum,
            pixels: *const GLvoid,
        ),
    >;
    pub static mut qglTexParameterf:
        ::std::option::Option<unsafe extern "C" fn(target: GLenum, pname: GLenum, param: GLfloat)>;
    pub static mut qglTexParameterfv: ::std::option::Option<
        unsafe extern "C" fn(target: GLenum, pname: GLenum, params: *const GLfloat),
    >;
    pub static mut qglTexSubImage2D: ::std::option::Option<
        unsafe extern "C" fn(
            target: GLenum,
            level: GLint,
            xoffset: GLint,
            yoffset: GLint,
            width: GLsizei,
            height: GLsizei,
            format: GLenum,
            type_: GLenum,
            pixels: *const GLvoid,
        ),
    >;
    pub static mut qglTranslatef:
        ::std::option::Option<unsafe extern "C" fn(x: GLfloat, y: GLfloat, z: GLfloat)>;
    pub static mut qglVertex2f: ::std::option::Option<unsafe extern "C" fn(x: GLfloat, y: GLfloat)>;
    pub static mut qglVertex3f:
        ::std::option::Option<unsafe extern "C" fn(x: GLfloat, y: GLfloat, z: GLfloat)>;
    pub static mut qglVertex3fv: ::std::option::Option<unsafe extern "C" fn(v: *const GLfloat)>;
    pub static mut qglVertexPointer: ::std::option::Option<
        unsafe extern "C" fn(size: GLint, type_: GLenum, stride: GLsizei, pointer: *const GLvoid),
    >;
    pub static mut qglViewport: ::std::option::Option<
        unsafe extern "C" fn(x: GLint, y: GLint, width: GLsizei, height: GLsizei),
    >;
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
