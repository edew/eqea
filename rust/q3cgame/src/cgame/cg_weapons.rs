//! cg_weapons.c: not ported yet. The C file is compiled into the module (build.rs,
//! `C_FILES`); these are the functions and globals it defines that the
//! headers declare (bindgen, from cg_local.h), for the Rust modules to call.
//! Porting the file replaces this module with the port.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

unsafe extern "C" {
    /// cg_weapons.c
    ///
    pub fn CG_NextWeapon_f();
    pub fn CG_PrevWeapon_f();
    pub fn CG_Weapon_f();
    pub fn CG_RegisterWeapon(weaponNum: c_int);
    pub fn CG_RegisterItemVisuals(itemNum: c_int);
    pub fn CG_FireWeapon(cent: *mut centity_t);
    pub fn CG_MissileHitWall(
        weapon: c_int,
        clientNum: c_int,
        origin: *mut vec_t,
        dir: *mut vec_t,
        soundType: impactSound_t,
    );
    pub fn CG_MissileHitPlayer(
        weapon: c_int,
        origin: *mut vec_t,
        dir: *mut vec_t,
        entityNum: c_int,
    );
    pub fn CG_ShotgunFire(es: *mut entityState_t);
    pub fn CG_Bullet(
        origin: *mut vec_t,
        sourceEntityNum: c_int,
        normal: *mut vec_t,
        flesh: qboolean,
        fleshEntityNum: c_int,
    );
    pub fn CG_RailTrail(ci: *mut clientInfo_t, start: *mut vec_t, end: *mut vec_t);
    pub fn CG_GrappleTrail(ent: *mut centity_t, wi: *const weaponInfo_t);
    pub fn CG_AddViewWeapon(ps: *mut playerState_t);
    pub fn CG_AddPlayerWeapon(
        parent: *mut refEntity_t,
        ps: *mut playerState_t,
        cent: *mut centity_t,
        team: c_int,
    );
    pub fn CG_DrawWeaponSelect();
    pub fn CG_OutOfAmmoChange();
}
