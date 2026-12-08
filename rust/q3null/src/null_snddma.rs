//! null_snddma.c (snddma_null.c): no sound device; all other sound mixing
//! is portable.

use std::ffi::{c_char, c_int};

#[no_mangle]
pub extern "C" fn SNDDMA_Init() -> c_int {
    0
}

#[no_mangle]
pub extern "C" fn SNDDMA_GetDMAPos() -> c_int {
    0
}

#[no_mangle]
pub extern "C" fn SNDDMA_Shutdown() {}

#[no_mangle]
pub extern "C" fn SNDDMA_BeginPainting() {}

#[no_mangle]
pub extern "C" fn SNDDMA_Submit() {}

// bk001119 - added boolean flag, match client/snd_public.h
#[no_mangle]
pub extern "C" fn S_RegisterSound(_name: *const c_char, _compressed: c_int) -> c_int {
    0
}

#[no_mangle]
pub extern "C" fn S_StartLocalSound(_sfxHandle: c_int, _channelNum: c_int) {}

#[no_mangle]
pub extern "C" fn S_ClearSoundBuffer() {}
