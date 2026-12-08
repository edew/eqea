//! cg_draw.c: not ported yet. The C file is compiled into the module (build.rs,
//! `C_FILES`); these are the functions and globals it defines that the
//! headers declare (bindgen, from cg_local.h), for the Rust modules to call.
//! Porting the file replaces this module with the port.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

unsafe extern "C" {
    /// cg_draw.c, cg_newDraw.c
    ///
    pub static mut sortedTeamPlayers: [c_int; 32usize];
    pub static mut numSortedTeamPlayers: c_int;
    // missionpack: cg_newdraw.rs
    #[cfg(not(missionpack))]
    pub static mut drawTeamOverlayModificationCount: c_int;
    pub static mut systemChat: [c_char; 256usize];
    pub static mut teamChat1: [c_char; 256usize];
    pub static mut teamChat2: [c_char; 256usize];
    pub fn CG_AddLagometerFrameInfo();
    pub fn CG_AddLagometerSnapshotInfo(snap: *mut snapshot_t);
    pub fn CG_CenterPrint(
        str_: *const c_char,
        y: c_int,
        charWidth: c_int,
    );
    pub fn CG_DrawHead(
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        clientNum: c_int,
        headAngles: *mut vec_t,
    );
    pub fn CG_DrawActive(stereoView: stereoFrame_t);
    pub fn CG_DrawFlagModel(
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        team: c_int,
        force2D: qboolean,
    );
    pub fn CG_DrawTeamBackground(
        x: c_int,
        y: c_int,
        w: c_int,
        h: c_int,
        alpha: f32,
        team: c_int,
    );
    pub fn CG_Text_Paint(
        x: f32,
        y: f32,
        scale: f32,
        color: *mut vec_t,
        text: *const c_char,
        adjust: f32,
        limit: c_int,
        style: c_int,
    );
    pub fn CG_Text_Width(
        text: *const c_char,
        scale: f32,
        limit: c_int,
    ) -> c_int;
    pub fn CG_Text_Height(
        text: *const c_char,
        scale: f32,
        limit: c_int,
    ) -> c_int;
    pub fn CG_Draw3DModel(
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        model: qhandle_t,
        skin: qhandle_t,
        origin: *mut vec_t,
        angles: *mut vec_t,
    );
    pub fn CG_Text_PaintChar(
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        scale: f32,
        s: f32,
        t: f32,
        s2: f32,
        t2: f32,
        hShader: qhandle_t,
    );
}
