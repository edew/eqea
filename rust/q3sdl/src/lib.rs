//! q3sdl: quake3's window, input and sound, and the wgpu device the renderer
//! draws with. id's code had X11, GLX and OSS here (linux_glimp.c,
//! linux_joystick.c, linux_snd.c); this fork wrote an SDL3 layer in C, ported
//! it, and then replaced SDL with winit, cpal and gilrs. Two layers:
//!
//! - the devices, with no `unsafe` (`forbid(unsafe_code)`): [`window`]
//!   (winit's window and events driven from the engine's frame loop, gilrs'
//!   joysticks; the key numbers) and [`audio`] (cpal, a ring the card plays)
//! - the engine's side of them, which speaks the engine's raw-pointer
//!   interface (cvars, glConfig, the `dma_t` the mixer paints into) and so
//!   stays `unsafe` until that interface is safe: [`sdl_glimp`] (GLimp_*,
//!   the q3vk device), [`sdl_input`] (IN_*, Sys_SendKeyEvents), [`sdl_snd`]
//!   (SNDDMA_*), [`host`]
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
    //! id's headers by bindgen, maintained by hand since).
    pub use q3types::*;
}

#[forbid(unsafe_code)]
pub mod audio;
pub(crate) mod engine;
pub mod host;
pub mod sdl_glimp;
pub(crate) mod sdl_input;
pub(crate) mod sdl_snd;
#[forbid(unsafe_code)]
pub mod window;
