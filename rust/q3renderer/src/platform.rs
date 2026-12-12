//! What the renderer calls outside refimport_t: the window (GLimp_*, which
//! rust/q3sdl implements in sdl_glimp.rs) and CM_ClusterPVS (qcommon), as
//! the [`Platform`] trait. The executable sets it before GetRefAPI
//! ([`set_platform`]); the functions here keep the C names.
//!
//! The renderer calls these while it holds its state, so an implementation
//! must not call back into a renderer entry point; `glimp_init` fills in the
//! renderer's `glConfig`, which the renderer lends it.
#![allow(non_snake_case, non_upper_case_globals, clippy::all)]

use crate::types::*;
use q3shared::modules::Slot;
use std::ffi::c_int;

/// The renderer's host beyond refimport_t
pub trait Platform: Sync {
    /// CM_ClusterPVS: the visibility row (MAX_MAP_LEAFS / 8 bytes) of the
    /// collision map's cluster `cluster`
    fn cm_cluster_pvs(&self, cluster: c_int) -> Vec<u8>;
    /// GLimp_Init: makes the window and fills in `config` (vidWidth,
    /// vidHeight, windowAspect, colorBits, the strings, ...)
    fn glimp_init(&self, config: &mut glconfig_t);
    /// GLimp_Shutdown
    fn glimp_shutdown(&self);
    /// GLimp_EndFrame
    fn glimp_end_frame(&self);
    /// GLimp_SetGamma
    fn glimp_set_gamma(&self, red: &[u8; 256], green: &[u8; 256], blue: &[u8; 256]);
}

static PLATFORM: Slot<dyn Platform> = Slot::new();

/// Sets the renderer's [`Platform`]: once, before GetRefAPI
pub fn set_platform(p: &'static &'static dyn Platform) {
    PLATFORM.set(p);
}

pub fn CM_ClusterPVS(cluster: c_int) -> Vec<u8> {
    PLATFORM.get().cm_cluster_pvs(cluster)
}
pub fn GLimp_Init(config: &mut glconfig_t) {
    PLATFORM.get().glimp_init(config)
}
pub fn GLimp_Shutdown() {
    PLATFORM.get().glimp_shutdown()
}
pub fn GLimp_EndFrame() {
    PLATFORM.get().glimp_end_frame()
}
pub fn GLimp_SetGamma(red: &[u8; 256], green: &[u8; 256], blue: &[u8; 256]) {
    PLATFORM.get().glimp_set_gamma(red, green, blue)
}
