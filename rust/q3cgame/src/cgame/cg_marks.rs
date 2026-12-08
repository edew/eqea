//! cg_marks.c: not ported yet. The C file is compiled into the module (build.rs,
//! `C_FILES`); these are the functions and globals it defines that the
//! headers declare (bindgen, from cg_local.h), for the Rust modules to call.
//! Porting the file replaces this module with the port.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

unsafe extern "C" {
    pub static mut cg_markPolys: [markPoly_t; 256usize];
    /// cg_marks.c
    ///
    pub fn CG_InitMarkPolys();
    pub fn CG_AddMarks();
    pub fn CG_ImpactMark(
        markShader: qhandle_t,
        origin: *const vec_t,
        dir: *const vec_t,
        orientation: f32,
        r: f32,
        g: f32,
        b: f32,
        a: f32,
        alphaFade: qboolean,
        radius: f32,
        temporary: qboolean,
    );
    pub fn CG_ClearParticles();
    pub fn CG_AddParticles();
    pub fn CG_ParticleSnow(
        pshader: qhandle_t,
        origin: *mut vec_t,
        origin2: *mut vec_t,
        turb: c_int,
        range: f32,
        snum: c_int,
    );
    pub fn CG_ParticleSmoke(pshader: qhandle_t, cent: *mut centity_t);
    pub fn CG_AddParticleShrapnel(le: *mut localEntity_t);
    pub fn CG_ParticleSnowFlurry(pshader: qhandle_t, cent: *mut centity_t);
    pub fn CG_ParticleBulletDebris(org: *mut vec_t, vel: *mut vec_t, duration: c_int);
    pub fn CG_ParticleSparks(
        org: *mut vec_t,
        vel: *mut vec_t,
        duration: c_int,
        x: f32,
        y: f32,
        speed: f32,
    );
    pub fn CG_ParticleDust(cent: *mut centity_t, origin: *mut vec_t, dir: *mut vec_t);
    pub fn CG_ParticleMisc(
        pshader: qhandle_t,
        origin: *mut vec_t,
        size: c_int,
        duration: c_int,
        alpha: f32,
    );
    pub fn CG_ParticleExplosion(
        animStr: *mut c_char,
        origin: *mut vec_t,
        vel: *mut vec_t,
        duration: c_int,
        sizeStart: c_int,
        sizeEnd: c_int,
    );
    pub static mut initparticles: qboolean;
    pub fn CG_NewParticleArea(num: c_int) -> c_int;
}
