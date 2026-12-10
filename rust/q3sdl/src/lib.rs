//! q3sdl: quake3's window, input and sound through SDL3, and the choice of
//! the GL the renderer calls. id's code had X11, GLX and OSS here
//! (linux_glimp.c, linux_joystick.c, linux_snd.c); this fork wrote an SDL3
//! layer in C and ported it the next day, and only the Rust is left:
//!
//! - [`sdl_glimp`]: sdl_glimp.c (the window, its Vulkan surface, the q3vk
//!   device; GLimp_*)
//! - [`sdl_input`]: sdl_input.c (keyboard, mouse, joystick; IN_*,
//!   Sys_SendKeyEvents)
//! - [`sdl_snd`]: sdl_snd.c (the sound ring through an SDL audio stream;
//!   SNDDMA_*)
//! - [`linux_qgl`]: code/unix/linux_qgl.c's role: QGL_Init accepts only
//!   q3vk's [`q3vk::Gl`], which the renderer calls directly
//!
//! SDL is called through sdl3-sys (the raw bindings), linked against the
//! system SDL3: each SDL call the C makes, in the same order. The safe sdl3
//! crate owns SDL's state through RAII handles (its subsystems quit when
//! dropped, its windows are destroyed with their handle), which cannot keep
//! the C's process-wide state (SDL_WasInit/SDL_InitSubSystem pairs, one
//! global window and audio stream, a C callback on the audio thread) with
//! the same calls in the same order.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![deny(unused_must_use)]
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types, clippy::missing_safety_doc)]

#[macro_use]
extern crate q3shared;

/// The renderer's `ri.Printf(level, fmt, ...)`
macro_rules! ri_printf {
    ($lvl:expr, $($t:tt)*) => {
        $crate::engine::ri_printf_fmt($lvl, q3shared::cfmt!($($t)*))
    };
}

/// The renderer's `ri.Error(level, fmt, ...)`: does not return
macro_rules! ri_error {
    ($lvl:expr, $($t:tt)*) => {
        $crate::engine::ri_error_fmt($lvl, q3shared::cfmt!($($t)*))
    };
}

pub mod sys {
    //! The engine's C structs and constants: q3types' (generated once from
    //! id's headers by bindgen, maintained by hand since), and the GL enums the
    //! window code passes to glGetString/glGetIntegerv (gl.h's values).
    pub use q3types::*;

    pub const GL_VENDOR: u32 = 0x1F00;
    pub const GL_RENDERER: u32 = 0x1F01;
    pub const GL_VERSION: u32 = 0x1F02;
    pub const GL_EXTENSIONS: u32 = 0x1F03;
    pub const GL_MAX_ACTIVE_TEXTURES_ARB: u32 = 0x84E2;
}

pub(crate) mod engine;
pub mod host;
pub(crate) mod linux_qgl;
pub(crate) mod sdl_glimp;
pub(crate) mod sdl_input;
pub(crate) mod sdl_snd;
