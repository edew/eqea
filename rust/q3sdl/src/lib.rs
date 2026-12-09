//! q3sdl: quake3's window, input and sound through SDL3, and the qgl
//! function table the renderer calls. id's code had X11, GLX and OSS here
//! (linux_glimp.c, linux_joystick.c, linux_snd.c); this fork wrote an SDL3
//! layer in C and ported it the next day, and only the Rust is left:
//!
//! - [`sdl_glimp`]: sdl_glimp.c (the window, its Vulkan surface, the q3vk
//!   device; GLimp_*)
//! - [`sdl_input`]: sdl_input.c (keyboard, mouse, joystick; IN_*,
//!   Sys_SendKeyEvents)
//! - [`sdl_snd`]: sdl_snd.c (the sound ring through an SDL audio stream;
//!   SNDDMA_*)
//! - [`linux_qgl`]: the qgl* pointers (code/unix/linux_qgl.c's role, cut
//!   to the 69 GL functions rust/q3vk implements; QGL_Init binds them to
//!   q3vk's entry points) and the r_logFile call log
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
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types, clippy::missing_safety_doc)]

pub mod sys {
    //! The engine's C structs and constants (bindgen, from id's headers as
    //! rust/q3headers writes them, USE_SDL).
    #![allow(non_snake_case, non_upper_case_globals, non_camel_case_types, dead_code)]
    #![allow(clippy::all)]
    include!(concat!(env!("OUT_DIR"), "/sys.rs"));
}

pub mod engine;
pub mod linux_qgl;
pub mod sdl_glimp;
pub mod sdl_input;
pub mod sdl_snd;
