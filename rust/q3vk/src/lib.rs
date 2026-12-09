//! q3vk: the Vulkan backend for the Quake III Arena renderer.
//!
//! The renderer is written against OpenGL 1.x through function pointers
//! (qgl*). This library provides the subset of GL it calls, implemented on
//! Vulkan with ash, so `r_glDriver vulkan` swaps the backend without
//! touching the renderer. The C side calls [`qvk_init`] once it has a
//! window, resolves the GL entry points with [`qvk_get_proc_address`],
//! sets the gamma ramp with [`qvk_set_gamma`], and calls
//! [`qvk_swap_buffers`] at the end of each frame.
//!
//! Part of the GPL Quake III Arena source port.
//! Licensed under the GNU General Public License, version 2 or later.

// GL entry points have the arity GL gives them
#![allow(clippy::too_many_arguments)]

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

pub mod gl;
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
#[no_mangle]
pub unsafe extern "C" fn qvk_init(init: *const Init) -> c_int {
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
#[no_mangle]
pub extern "C" fn qvk_shutdown() {
    unsafe { gl::uninstall() };
    let n = VALIDATION_ERRORS.load(Ordering::Relaxed);
    log(&format!("q3vk: shut down, validation failures: {n}\n"));
}

/// Finish the frame drawn since the last call: it is submitted now and
/// reaches the window at the next call, so it draws while the next frame is
/// built.
#[no_mangle]
pub extern "C" fn qvk_swap_buffers() {
    unsafe { gl::swap_buffers() };
}

#[no_mangle]
pub extern "C" fn qvk_set_swap_interval(interval: c_int) {
    unsafe { gl::set_swap_interval(interval) };
}

/// GLimp_SetGamma: the 256-entry ramps each colour channel goes through
/// when a frame is shown, as a display's hardware gamma ramp. Read-backs
/// (glReadPixels) see the frame before the ramp. Nothing happens before
/// [`qvk_init`].
///
/// # Safety
/// Each pointer must point to 256 bytes.
#[no_mangle]
pub unsafe extern "C" fn qvk_set_gamma(red: *const u8, green: *const u8, blue: *const u8) {
    gl::set_gamma(&*(red as *const [u8; 256]), &*(green as *const [u8; 256]), &*(blue as *const [u8; 256]));
}

/// The address of a GL function by name, or NULL.
///
/// # Safety
/// `name` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn qvk_get_proc_address(name: *const c_char) -> *const c_void {
    if name.is_null() {
        return std::ptr::null();
    }
    gl::proc_address(CStr::from_ptr(name).to_bytes())
}

/// How many errors the validation layer has reported so far.
#[no_mangle]
pub extern "C" fn qvk_validation_errors() -> u32 {
    VALIDATION_ERRORS.load(Ordering::Relaxed)
}
