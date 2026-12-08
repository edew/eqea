//! be_ai_weap.h: generated from code/game/be_ai_weap.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's; rust/q3ref-game checks
//! them against the C. C enums are `c_int` constants. Functions are
//! `extern "C"` until their C file is ported: a port removes its functions
//! from the extern block. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const PFL_WINDOWDAMAGE: i32 = 1;
pub const PFL_RETURN: i32 = 2;
pub const WFL_FIRERELEASED: i32 = 1;
pub const DAMAGETYPE_IMPACT: i32 = 1;
pub const DAMAGETYPE_RADIAL: i32 = 2;
pub const DAMAGETYPE_VISIBLE: i32 = 4;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct projectileinfo_s {
    pub name: [c_char; 80usize],
    pub model: [c_char; 80usize],
    pub flags: c_int,
    pub gravity: f32,
    pub damage: c_int,
    pub radius: f32,
    pub visdamage: c_int,
    pub damagetype: c_int,
    pub healthinc: c_int,
    pub push: f32,
    pub detonation: f32,
    pub bounce: f32,
    pub bouncefric: f32,
    pub bouncestop: f32,
}
pub type projectileinfo_t = projectileinfo_s;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct weaponinfo_s {
    ///true if the weapon info is valid
    pub valid: c_int,
    ///number of the weapon
    pub number: c_int,
    pub name: [c_char; 80usize],
    pub model: [c_char; 80usize],
    pub level: c_int,
    pub weaponindex: c_int,
    pub flags: c_int,
    pub projectile: [c_char; 80usize],
    pub numprojectiles: c_int,
    pub hspread: f32,
    pub vspread: f32,
    pub speed: f32,
    pub acceleration: f32,
    pub recoil: vec3_t,
    pub offset: vec3_t,
    pub angleoffset: vec3_t,
    pub extrazvelocity: f32,
    pub ammoamount: c_int,
    pub ammoindex: c_int,
    pub activate: f32,
    pub reload: f32,
    pub spinup: f32,
    pub spindown: f32,
    ///pointer to the used projectile
    pub proj: projectileinfo_t,
}
pub type weaponinfo_t = weaponinfo_s;
