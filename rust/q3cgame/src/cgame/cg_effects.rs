//! cg_effects.c: not ported yet. The C file is compiled into the module (build.rs,
//! `C_FILES`); these are the functions and globals it defines that the
//! headers declare (bindgen, from cg_local.h), for the Rust modules to call.
//! Porting the file replaces this module with the port.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

unsafe extern "C" {
    /// cg_effects.c
    ///
    pub fn CG_SmokePuff(
        p: *const vec_t,
        vel: *const vec_t,
        radius: f32,
        r: f32,
        g: f32,
        b: f32,
        a: f32,
        duration: f32,
        startTime: c_int,
        fadeInTime: c_int,
        leFlags: c_int,
        hShader: qhandle_t,
    ) -> *mut localEntity_t;
    pub fn CG_BubbleTrail(start: *mut vec_t, end: *mut vec_t, spacing: f32);
    pub fn CG_SpawnEffect(org: *mut vec_t);
    #[cfg(missionpack)]
    pub fn CG_KamikazeEffect(org: *mut vec_t);
    #[cfg(missionpack)]
    pub fn CG_ObeliskExplode(org: *mut vec_t, entityNum: c_int);
    #[cfg(missionpack)]
    pub fn CG_ObeliskPain(org: *mut vec_t);
    #[cfg(missionpack)]
    pub fn CG_InvulnerabilityImpact(org: *mut vec_t, angles: *mut vec_t);
    #[cfg(missionpack)]
    pub fn CG_InvulnerabilityJuiced(org: *mut vec_t);
    #[cfg(missionpack)]
    pub fn CG_LightningBoltBeam(start: *mut vec_t, end: *mut vec_t);
    pub fn CG_ScorePlum(client: c_int, org: *mut vec_t, score: c_int);
    pub fn CG_GibPlayer(playerOrigin: *mut vec_t);
    pub fn CG_BigExplode(playerOrigin: *mut vec_t);
    pub fn CG_Bleed(origin: *mut vec_t, entityNum: c_int);
    pub fn CG_MakeExplosion(
        origin: *mut vec_t,
        dir: *mut vec_t,
        hModel: qhandle_t,
        shader: qhandle_t,
        msec: c_int,
        isSprite: qboolean,
    ) -> *mut localEntity_t;
}
