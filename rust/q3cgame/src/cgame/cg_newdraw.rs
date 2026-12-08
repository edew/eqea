//! cg_newdraw.c: not ported yet. The C file is compiled into the module (build.rs,
//! `C_FILES`); these are the functions and globals it defines that the
//! headers declare (bindgen, from cg_local.h), for the Rust modules to call.
//! Porting the file replaces this module with the port.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

unsafe extern "C" {
    pub fn CG_OwnerDraw(
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        text_x: f32,
        text_y: f32,
        ownerDraw: c_int,
        ownerDrawFlags: c_int,
        align: c_int,
        special: f32,
        scale: f32,
        color: *mut vec_t,
        shader: qhandle_t,
        textStyle: c_int,
    );
    pub fn CG_SelectPrevPlayer();
    pub fn CG_SelectNextPlayer();
    pub fn CG_GetValue(ownerDraw: c_int) -> f32;
    pub fn CG_OwnerDrawVisible(flags: c_int) -> qboolean;
    pub fn CG_RunMenuScript(args: *mut *mut c_char);
    pub fn CG_ShowResponseHead();
    pub fn CG_SetPrintString(type_: c_int, p: *const c_char);
    pub fn CG_InitTeamChat();
    pub fn CG_GetTeamColor(color: *mut vec4_t);
    pub fn CG_GetGameStatusText() -> *const c_char;
    pub fn CG_GetKillerText() -> *const c_char;
    pub fn CG_CheckOrderPending();
    pub fn CG_GameTypeString() -> *const c_char;
    pub fn CG_YourTeamHasFlag() -> qboolean;
    pub fn CG_OtherTeamHasFlag() -> qboolean;
    pub fn CG_StatusHandle(task: c_int) -> qhandle_t;
}
