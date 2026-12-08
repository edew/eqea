//! cg_drawtools.c: not ported yet. The C file is compiled into the module (build.rs,
//! `C_FILES`); these are the functions and globals it defines that the
//! headers declare (bindgen, from cg_local.h), for the Rust modules to call.
//! Porting the file replaces this module with the port.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

unsafe extern "C" {
    /// cg_drawtools.c
    ///
    pub fn CG_AdjustFrom640(x: *mut f32, y: *mut f32, w: *mut f32, h: *mut f32);
    pub fn CG_FillRect(x: f32, y: f32, width: f32, height: f32, color: *const f32);
    pub fn CG_DrawPic(x: f32, y: f32, width: f32, height: f32, hShader: qhandle_t);
    pub fn CG_DrawStringExt(
        x: c_int,
        y: c_int,
        string: *const c_char,
        setColor: *const f32,
        forceColor: qboolean,
        shadow: qboolean,
        charWidth: c_int,
        charHeight: c_int,
        maxChars: c_int,
    );
    pub fn CG_DrawBigString(
        x: c_int,
        y: c_int,
        s: *const c_char,
        alpha: f32,
    );
    pub fn CG_DrawBigStringColor(
        x: c_int,
        y: c_int,
        s: *const c_char,
        color: *mut vec_t,
    );
    pub fn CG_DrawSmallString(
        x: c_int,
        y: c_int,
        s: *const c_char,
        alpha: f32,
    );
    pub fn CG_DrawSmallStringColor(
        x: c_int,
        y: c_int,
        s: *const c_char,
        color: *mut vec_t,
    );
    pub fn CG_DrawStrlen(str_: *const c_char) -> c_int;
    pub fn CG_FadeColor(startMsec: c_int, totalMsec: c_int) -> *mut f32;
    pub fn CG_TeamColor(team: c_int) -> *mut f32;
    pub fn CG_TileClear();
    pub fn CG_ColorForHealth(hcolor: *mut vec_t);
    pub fn CG_GetColorForHealth(
        health: c_int,
        armor: c_int,
        hcolor: *mut vec_t,
    );
    pub fn UI_DrawProportionalString(
        x: c_int,
        y: c_int,
        str_: *const c_char,
        style: c_int,
        color: *mut vec_t,
    );
    pub fn CG_DrawRect(x: f32, y: f32, width: f32, height: f32, size: f32, color: *const f32);
    pub fn CG_DrawSides(x: f32, y: f32, w: f32, h: f32, size: f32);
    pub fn CG_DrawTopBottom(x: f32, y: f32, w: f32, h: f32, size: f32);
}
