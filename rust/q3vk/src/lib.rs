//! q3vk: the Vulkan backend for the Quake III Arena renderer.
//!
//! The renderer is written against OpenGL 1.x. This library provides the
//! subset of GL it calls, the [`Gl`] trait, implemented on Vulkan with ash
//! ([`Vulkan`]). The renderer calls whatever [`gl`] returns: [`VULKAN`], or
//! what [`set_gl`] put there (the platform layer's r_logFile logger, the
//! tests' recorder). The platform layer (rust/q3sdl) calls [`qvk_init`]
//! once it has a window, says which extensions the renderer may use with
//! [`set_extensions`], sets the gamma ramp with [`qvk_set_gamma`], and
//! calls [`qvk_swap_buffers`] at the end of each frame.
//!
//! Part of the GPL Quake III Arena source port.
//! Licensed under the GNU General Public License, version 2 or later.

// GL entry points have the arity GL gives them
#![allow(clippy::too_many_arguments)]

use std::cell::UnsafeCell;
use std::ffi::{c_char, c_int, c_void, CString};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};

mod gl;
mod vk;

/// What the window system gives the backend. Mirrors qvk_init_t in qvk.h.
#[repr(C)]
pub struct Init {
    /// Console print; the string ends in a newline.
    pub print: extern "C" fn(*const c_char),
    /// Create a VkSurfaceKHR for the window on the given VkInstance; returns
    /// nonzero on success.
    pub create_surface: extern "C" fn(instance: u64, surface: *mut u64) -> c_int,
    /// Instance extensions the window system needs for its surface.
    pub instance_extensions: *const *const c_char,
    pub num_instance_extensions: u32,
    /// The size the renderer draws at.
    pub width: c_int,
    pub height: c_int,
    /// Khronos validation: 0 off, 1 on, anything else on in debug builds.
    pub validation: c_int,
    pub swap_interval: c_int,
}

static PRINT: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static VALIDATION_ERRORS: AtomicU32 = AtomicU32::new(0);

pub(crate) fn log(s: &str) {
    let p = PRINT.load(Ordering::Relaxed);
    if p.is_null() {
        eprint!("{s}");
        return;
    }
    let f: extern "C" fn(*const c_char) = unsafe { std::mem::transmute(p) };
    let c = CString::new(s.replace('\0', " ")).unwrap();
    f(c.as_ptr());
}

pub(crate) fn count_validation_error() {
    VALIDATION_ERRORS.fetch_add(1, Ordering::Relaxed);
}

/// Bring up Vulkan for the window. Returns nonzero on success.
///
/// # Safety
/// `init` must point to a valid [`Init`] whose extension array holds
/// `num_instance_extensions` NUL-terminated strings.
pub unsafe fn qvk_init(init: *const Init) -> c_int {
    let init = &*init;
    PRINT.store(init.print as *mut c_void, Ordering::Relaxed);
    match vk::Vk::new(init) {
        Ok(v) => {
            gl::install(v);
            1
        }
        Err(e) => {
            log(&format!("q3vk: {e}\n"));
            0
        }
    }
}

/// Tear everything down; the window may be destroyed afterwards.
pub fn qvk_shutdown() {
    unsafe { gl::uninstall() };
    let n = VALIDATION_ERRORS.load(Ordering::Relaxed);
    log(&format!("q3vk: shut down, validation failures: {n}\n"));
}

/// Finish the frame drawn since the last call: it is submitted now and
/// reaches the window at the next call, so it draws while the next frame is
/// built.
pub fn qvk_swap_buffers() {
    unsafe { gl::swap_buffers() };
}

pub fn qvk_set_swap_interval(interval: c_int) {
    unsafe { gl::set_swap_interval(interval) };
}

/// GLimp_SetGamma: the 256-entry ramps each colour channel goes through
/// when a frame is shown, as a display's hardware gamma ramp. Read-backs
/// (glReadPixels) see the frame before the ramp. Nothing happens before
/// [`qvk_init`].
///
/// # Safety
/// Each pointer must point to 256 bytes.
pub unsafe fn qvk_set_gamma(red: *const u8, green: *const u8, blue: *const u8) {
    gl::set_gamma(&*(red as *const [u8; 256]), &*(green as *const [u8; 256]), &*(blue as *const [u8; 256]));
}

/// The GL 1.1 functions the renderer calls, for macros that need the
/// list: `gl_functions!(m)` expands to `m! { [unsafe?] Name(arg: type, ..)
/// -> ret; .. }`. The ones that take pointers are `unsafe`. The extensions
/// (multitexture, compiled vertex arrays) are [`Gl`]'s own methods.
#[macro_export]
macro_rules! gl_functions {
    ($m:ident) => {
        $m! {
            [] AlphaFunc(func: u32, ref_: f32);
            [] ArrayElement(i: i32);
            [] Begin(mode: u32);
            [] BindTexture(target: u32, texture: u32);
            [] BlendFunc(sfactor: u32, dfactor: u32);
            [] Clear(mask: u32);
            [] ClearColor(red: f32, green: f32, blue: f32, alpha: f32);
            [] ClearDepth(depth: f64);
            [] ClearStencil(s: i32);
            [unsafe] ClipPlane(plane: u32, equation: *const f64);
            [] Color3f(red: f32, green: f32, blue: f32);
            [] Color4f(red: f32, green: f32, blue: f32, alpha: f32);
            [unsafe] Color4ubv(v: *const u8);
            [] ColorMask(red: u8, green: u8, blue: u8, alpha: u8);
            [unsafe] ColorPointer(size: i32, type_: u32, stride: i32, pointer: *const ::std::ffi::c_void);
            [] CullFace(mode: u32);
            [unsafe] DeleteTextures(n: i32, textures: *const u32);
            [] DepthFunc(func: u32);
            [] DepthMask(flag: u8);
            [] DepthRange(zNear: f64, zFar: f64);
            [] Disable(cap: u32);
            [] DisableClientState(array: u32);
            [] DrawBuffer(mode: u32);
            [unsafe] DrawElements(mode: u32, count: i32, type_: u32, indices: *const ::std::ffi::c_void);
            [] Enable(cap: u32);
            [] EnableClientState(array: u32);
            [] End();
            [] Finish();
            [] GetError() -> u32;
            [unsafe] GetIntegerv(pname: u32, params: *mut i32);
            [] LineWidth(width: f32);
            [] LoadIdentity();
            [unsafe] LoadMatrixf(m: *const f32);
            [] MatrixMode(mode: u32);
            [] Ortho(left: f64, right: f64, bottom: f64, top: f64, zNear: f64, zFar: f64);
            [] PolygonMode(face: u32, mode: u32);
            [] PolygonOffset(factor: f32, units: f32);
            [] PopMatrix();
            [] PushMatrix();
            [unsafe] ReadPixels(x: i32, y: i32, width: i32, height: i32, format: u32, type_: u32, pixels: *mut ::std::ffi::c_void);
            [] Scissor(x: i32, y: i32, width: i32, height: i32);
            [] ShadeModel(mode: u32);
            [] StencilFunc(func: u32, ref_: i32, mask: u32);
            [] StencilMask(mask: u32);
            [] StencilOp(fail: u32, zfail: u32, zpass: u32);
            [] TexCoord2f(s: f32, t: f32);
            [unsafe] TexCoord2fv(v: *const f32);
            [unsafe] TexCoordPointer(size: i32, type_: u32, stride: i32, pointer: *const ::std::ffi::c_void);
            [] TexEnvf(target: u32, pname: u32, param: f32);
            [unsafe] TexImage2D(target: u32, level: i32, internalformat: i32, width: i32, height: i32, border: i32, format: u32, type_: u32, pixels: *const ::std::ffi::c_void);
            [] TexParameterf(target: u32, pname: u32, param: f32);
            [unsafe] TexParameterfv(target: u32, pname: u32, params: *const f32);
            [unsafe] TexSubImage2D(target: u32, level: i32, xoffset: i32, yoffset: i32, width: i32, height: i32, format: u32, type_: u32, pixels: *const ::std::ffi::c_void);
            [] Translatef(x: f32, y: f32, z: f32);
            [] Vertex2f(x: f32, y: f32);
            [] Vertex3f(x: f32, y: f32, z: f32);
            [unsafe] Vertex3fv(v: *const f32);
            [unsafe] VertexPointer(size: i32, type_: u32, stride: i32, pointer: *const ::std::ffi::c_void);
            [] Viewport(x: i32, y: i32, width: i32, height: i32);
        }
    };
}

macro_rules! gl_trait {
    ($( [$($u:tt)?] $name:ident ( $($a:ident : $t:ty),* ) $(-> $r:ty)? ; )*) => {
        /// The GL the renderer draws with: the 59 core functions it calls
        /// (named as in GL, without the gl prefix), the 5 extension ones,
        /// and whether the extensions are there.
        #[allow(non_snake_case)]
        pub trait Gl {
            $( $($u)? fn $name(&self, $($a: $t),*) $(-> $r)?; )*
            fn ActiveTextureARB(&self, texture: u32);
            fn ClientActiveTextureARB(&self, texture: u32);
            fn MultiTexCoord2fARB(&self, texture: u32, s: f32, t: f32);
            fn LockArraysEXT(&self, first: i32, count: i32);
            fn UnlockArraysEXT(&self);
            /// GL_ARB_multitexture: the three *ARB functions may be called
            fn multitexture(&self) -> bool;
            /// GL_EXT_compiled_vertex_array: Lock/UnlockArraysEXT may be called
            fn compiled_vertex_arrays(&self) -> bool;
        }
    };
}
gl_functions!(gl_trait);

/// GL on Vulkan: does nothing before [`qvk_init`] and after
/// [`qvk_shutdown`] (glGetError returns GL_NO_ERROR)
pub struct Vulkan;
pub static VULKAN: Vulkan = Vulkan;

static MULTITEXTURE: AtomicBool = AtomicBool::new(false);
static COMPILED_VERTEX_ARRAYS: AtomicBool = AtomicBool::new(false);

/// Which of [`VULKAN`]'s extensions the renderer may use (GLW_InitExtensions
/// decides, from r_ext_* and the extension string)
pub fn set_extensions(multitexture: bool, compiled_vertex_arrays: bool) {
    MULTITEXTURE.store(multitexture, Ordering::Relaxed);
    COMPILED_VERTEX_ARRAYS.store(compiled_vertex_arrays, Ordering::Relaxed);
}

struct Current(UnsafeCell<&'static dyn Gl>);
// SAFETY: only the renderer's thread draws and switches the GL.
unsafe impl Sync for Current {}
static CURRENT: Current = Current(UnsafeCell::new(&VULKAN));

/// The GL the renderer calls
#[inline]
pub fn gl() -> &'static dyn Gl {
    unsafe { *CURRENT.0.get() }
}

/// Makes `g` the GL the renderer calls (from the renderer's thread)
pub fn set_gl(g: &'static dyn Gl) {
    unsafe { *CURRENT.0.get() = g }
}

pub use gl::get_string;
