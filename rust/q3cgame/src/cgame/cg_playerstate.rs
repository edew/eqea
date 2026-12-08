//! cg_playerstate.c: not ported yet. The C file is compiled into the module (build.rs,
//! `C_FILES`); these are the functions and globals it defines that the
//! headers declare (bindgen, from cg_local.h), for the Rust modules to call.
//! Porting the file replaces this module with the port.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

unsafe extern "C" {
    /// cg_playerstate.c
    ///
    pub fn CG_Respawn();
    pub fn CG_TransitionPlayerState(ps: *mut playerState_t, ops: *mut playerState_t);
    pub fn CG_CheckChangedPredictableEvents(ps: *mut playerState_t);
}
