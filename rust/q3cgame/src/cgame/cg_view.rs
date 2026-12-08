//! cg_view.c: not ported yet. The C file is compiled into the module (build.rs,
//! `C_FILES`); these are the functions and globals it defines that the
//! headers declare (bindgen, from cg_local.h), for the Rust modules to call.
//! Porting the file replaces this module with the port.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

unsafe extern "C" {
    /// cg_view.c
    ///
    pub fn CG_TestModel_f();
    pub fn CG_TestGun_f();
    pub fn CG_TestModelNextFrame_f();
    pub fn CG_TestModelPrevFrame_f();
    pub fn CG_TestModelNextSkin_f();
    pub fn CG_TestModelPrevSkin_f();
    pub fn CG_ZoomDown_f();
    pub fn CG_ZoomUp_f();
    pub fn CG_AddBufferedSound(sfx: sfxHandle_t);
    pub fn CG_DrawActiveFrame(
        serverTime: c_int,
        stereoView: stereoFrame_t,
        demoPlayback: qboolean,
    );
}
