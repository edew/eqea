//! cg_event.c: not ported yet. The C file is compiled into the module (build.rs,
//! `C_FILES`); these are the functions and globals it defines that the
//! headers declare (bindgen, from cg_local.h), for the Rust modules to call.
//! Porting the file replaces this module with the port.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

unsafe extern "C" {
    /// cg_events.c
    ///
    pub fn CG_CheckEvents(cent: *mut centity_t);
    pub fn CG_PlaceString(rank: c_int) -> *const c_char;
    pub fn CG_EntityEvent(cent: *mut centity_t, position: *mut vec_t);
    pub fn CG_PainEvent(cent: *mut centity_t, health: c_int);
}
