//! What the renderer calls outside refimport_t: the window (GLimp_*, which
//! rust/q3sdl implements in sdl_glimp.rs) and CM_ClusterPVS (qcommon), as
//! the [`Platform`] trait. The executable sets it before GetRefAPI
//! ([`set_platform`]); the functions here keep the C names.
#![allow(non_snake_case, non_upper_case_globals, clippy::all)]

use crate::types::*;
use q3shared::modules::Slot;
use std::ffi::c_int;

/// The renderer's host beyond refimport_t
pub trait Platform: Sync {
    /// CM_ClusterPVS
    unsafe fn cm_cluster_pvs(&self, cluster: c_int) -> *mut byte;
    /// GLimp_Init
    unsafe fn glimp_init(&self);
    /// GLimp_Shutdown
    unsafe fn glimp_shutdown(&self);
    /// GLimp_EndFrame
    unsafe fn glimp_end_frame(&self);
    /// GLimp_SetGamma
    unsafe fn glimp_set_gamma(&self, red: *mut u8, green: *mut u8, blue: *mut u8);
}

static PLATFORM: Slot<dyn Platform> = Slot::new();

/// Sets the renderer's [`Platform`]: once, before GetRefAPI
pub fn set_platform(p: &'static &'static dyn Platform) {
    PLATFORM.set(p);
}

pub unsafe fn CM_ClusterPVS(cluster: c_int) -> *mut byte {
    PLATFORM.get().cm_cluster_pvs(cluster)
}
pub unsafe fn GLimp_Init() {
    PLATFORM.get().glimp_init()
}
pub unsafe fn GLimp_Shutdown() {
    PLATFORM.get().glimp_shutdown()
}
pub unsafe fn GLimp_EndFrame() {
    PLATFORM.get().glimp_end_frame()
}
pub unsafe fn GLimp_SetGamma(red: *mut u8, green: *mut u8, blue: *mut u8) {
    PLATFORM.get().glimp_set_gamma(red, green, blue)
}
