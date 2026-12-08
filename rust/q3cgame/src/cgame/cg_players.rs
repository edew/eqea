//! cg_players.c: not ported yet. The C file is compiled into the module (build.rs,
//! `C_FILES`); these are the functions and globals it defines that the
//! headers declare (bindgen, from cg_local.h), for the Rust modules to call.
//! Porting the file replaces this module with the port.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

unsafe extern "C" {
    /// cg_player.c
    ///
    pub fn CG_Player(cent: *mut centity_t);
    pub fn CG_ResetPlayerEntity(cent: *mut centity_t);
    pub fn CG_AddRefEntityWithPowerups(
        ent: *mut refEntity_t,
        state: *mut entityState_t,
        team: c_int,
    );
    pub fn CG_NewClientInfo(clientNum: c_int);
    pub fn CG_CustomSound(
        clientNum: c_int,
        soundName: *const c_char,
    ) -> sfxHandle_t;
    pub fn CG_LoadDeferredPlayers();
}
