//! q3null: the client, input and sound stubs q3ded installs instead of
//! the real ones (code/null: null_client.c, null_input.c, null_snddma.c),
//! ported from C, as q3host's Client ([`null_client::NULL_CLIENT`]) and
//! Devices ([`NULL_DEVICES`]: null input and sound, and a window shutdown
//! that does nothing, which linux_signals.c only calls in the client).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types, clippy::missing_safety_doc)]

use std::ffi::c_int;

pub mod null_client;
pub mod null_input;
pub mod null_snddma;

pub use null_client::NULL_CLIENT;

/// null_input.c and null_snddma.c as q3host's Devices
pub struct NullDevices;

pub static NULL_DEVICES: NullDevices = NullDevices;

impl q3host::Devices for NullDevices {
    unsafe fn in_init(&self) {
        null_input::IN_Init()
    }
    unsafe fn in_frame(&self) {
        null_input::IN_Frame()
    }
    unsafe fn in_shutdown(&self) {
        null_input::IN_Shutdown()
    }
    unsafe fn send_key_events(&self) {
        null_input::Sys_SendKeyEvents()
    }
    /// not in code/null: q3ded has no window
    unsafe fn glimp_shutdown(&self) {}
    unsafe fn snddma_init(&self) -> bool {
        null_snddma::SNDDMA_Init() != 0
    }
    unsafe fn snddma_get_dma_pos(&self) -> c_int {
        null_snddma::SNDDMA_GetDMAPos()
    }
    unsafe fn snddma_shutdown(&self) {
        null_snddma::SNDDMA_Shutdown()
    }
    unsafe fn snddma_begin_painting(&self) {
        null_snddma::SNDDMA_BeginPainting()
    }
    unsafe fn snddma_submit(&self) {
        null_snddma::SNDDMA_Submit()
    }
}
