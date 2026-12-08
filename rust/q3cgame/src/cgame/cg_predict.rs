//! cg_predict.c: not ported yet. The C file is compiled into the module (build.rs,
//! `C_FILES`); these are the functions and globals it defines that the
//! headers declare (bindgen, from cg_local.h), for the Rust modules to call.
//! Porting the file replaces this module with the port.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

unsafe extern "C" {
    /// cg_predict.c
    ///
    pub fn CG_BuildSolidList();
    pub fn CG_PointContents(
        point: *const vec_t,
        passEntityNum: c_int,
    ) -> c_int;
    pub fn CG_Trace(
        result: *mut trace_t,
        start: *const vec_t,
        mins: *const vec_t,
        maxs: *const vec_t,
        end: *const vec_t,
        skipNumber: c_int,
        mask: c_int,
    );
    pub fn CG_PredictPlayerState();
}
