//! The client's devices as the platform layer and the client call them:
//! q3host's Devices, implemented by sdl_input.c's, sdl_glimp.c's and
//! sdl_snd.c's functions. quake3 installs [`DEVICES`].
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::c_int;

use q3types::dma_t;

use crate::{sdl_glimp, sdl_input, sdl_snd};

/// SDL's input, window and sound
pub struct Sdl;

pub static DEVICES: Sdl = Sdl;

impl q3host::Devices for Sdl {
    unsafe fn in_init(&self) {
        sdl_input::IN_Init()
    }
    unsafe fn in_frame(&self) {
        sdl_input::IN_Frame()
    }
    unsafe fn in_shutdown(&self) {
        sdl_input::IN_Shutdown()
    }
    unsafe fn send_key_events(&self) {
        sdl_input::Sys_SendKeyEvents()
    }
    unsafe fn glimp_shutdown(&self) {
        sdl_glimp::GLimp_Shutdown()
    }
    unsafe fn snddma_init(&self, dma: &mut dma_t) -> bool {
        sdl_snd::SNDDMA_Init(dma) != 0
    }
    unsafe fn snddma_get_dma_pos(&self) -> c_int {
        sdl_snd::SNDDMA_GetDMAPos()
    }
    unsafe fn snddma_shutdown(&self, dma: &mut dma_t) {
        sdl_snd::SNDDMA_Shutdown(dma)
    }
    unsafe fn snddma_begin_painting(&self) {
        sdl_snd::SNDDMA_BeginPainting()
    }
    unsafe fn snddma_submit(&self) {
        sdl_snd::SNDDMA_Submit()
    }
}
