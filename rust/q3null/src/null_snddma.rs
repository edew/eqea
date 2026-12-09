//! null_snddma.c (snddma_null.c): no sound device; all other sound mixing
//! is portable.

use std::ffi::{c_char, c_int};

pub fn SNDDMA_Init() -> c_int {
    0
}

pub fn SNDDMA_GetDMAPos() -> c_int {
    0
}

pub fn SNDDMA_Shutdown() {}

pub fn SNDDMA_BeginPainting() {}

pub fn SNDDMA_Submit() {}

// bk001119 - added boolean flag, match client/snd_public.h
pub fn S_RegisterSound(_name: *const c_char, _compressed: c_int) -> c_int {
    0
}

pub fn S_StartLocalSound(_sfxHandle: c_int, _channelNum: c_int) {}

pub fn S_ClearSoundBuffer() {}
