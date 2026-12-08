//! bg_local.h: the Pmove internals shared by bg_pmove.c and bg_slidemove.c.
//!
//! Generated from the C header with bindgen 0.73 (once, then kept here as
//! source), so the layouts are the C's; rust/q3ref-game checks them
//! against the C. C enums are `c_int` constants. The functions it declares
//! are `extern "C"` until their C file is ported: a port removes its
//! functions from the extern block. Where baseq3 and missionpack differ,
//! the items carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const MIN_WALK_NORMAL: f64 = 0.7;
pub const STEPSIZE: i32 = 18;
pub const JUMP_VELOCITY: i32 = 270;
pub const TIMER_LAND: i32 = 130;
pub const TIMER_GESTURE: i32 = 2294;
pub const OVERCLIP: f64 = 1.001;
/// all of the locals will be zeroed before each
/// pmove, just to make damn sure we don't have
/// any differences when running on client or server
#[repr(C)]
#[derive(Copy, Clone)]
pub struct pml_t {
    pub forward: vec3_t,
    pub right: vec3_t,
    pub up: vec3_t,
    pub frametime: f32,
    pub msec: c_int,
    pub walking: qboolean,
    pub groundPlane: qboolean,
    pub groundTrace: trace_t,
    pub impactSpeed: f32,
    pub previous_origin: vec3_t,
    pub previous_velocity: vec3_t,
    pub previous_waterlevel: c_int,
}
unsafe extern "C" {
    pub static mut pm: *mut pmove_t;
    pub static mut pml: pml_t;
    /// movement parameters
    pub static mut pm_stopspeed: f32;
    pub static mut pm_duckScale: f32;
    pub static mut pm_swimScale: f32;
    pub static mut pm_wadeScale: f32;
    pub static mut pm_accelerate: f32;
    pub static mut pm_airaccelerate: f32;
    pub static mut pm_wateraccelerate: f32;
    pub static mut pm_flyaccelerate: f32;
    pub static mut pm_friction: f32;
    pub static mut pm_waterfriction: f32;
    pub static mut pm_flightfriction: f32;
    pub static mut c_pmove: c_int;
    pub fn PM_ClipVelocity(in_: *mut vec_t, normal: *mut vec_t, out: *mut vec_t, overbounce: f32);
    pub fn PM_AddTouchEnt(entityNum: c_int);
    pub fn PM_AddEvent(newEvent: c_int);
    pub fn PM_SlideMove(gravity: qboolean) -> qboolean;
    pub fn PM_StepSlideMove(gravity: qboolean);
}
