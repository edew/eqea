//! cg_ents.c: not ported yet. The C file is compiled into the module (build.rs,
//! `C_FILES`); these are the functions and globals it defines that the
//! headers declare (bindgen, from cg_local.h), for the Rust modules to call.
//! Porting the file replaces this module with the port.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

unsafe extern "C" {
    /// cg_ents.c
    ///
    pub fn CG_SetEntitySoundPosition(cent: *mut centity_t);
    pub fn CG_AddPacketEntities();
    pub fn CG_Beam(cent: *mut centity_t);
    pub fn CG_AdjustPositionForMover(
        in_: *const vec_t,
        moverNum: c_int,
        fromTime: c_int,
        toTime: c_int,
        out: *mut vec_t,
    );
    pub fn CG_PositionEntityOnTag(
        entity: *mut refEntity_t,
        parent: *const refEntity_t,
        parentModel: qhandle_t,
        tagName: *mut c_char,
    );
    pub fn CG_PositionRotatedEntityOnTag(
        entity: *mut refEntity_t,
        parent: *const refEntity_t,
        parentModel: qhandle_t,
        tagName: *mut c_char,
    );
}
