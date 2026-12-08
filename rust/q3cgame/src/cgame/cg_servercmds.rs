//! cg_servercmds.c: not ported yet. The C file is compiled into the module (build.rs,
//! `C_FILES`); these are the functions and globals it defines that the
//! headers declare (bindgen, from cg_local.h), for the Rust modules to call.
//! Porting the file replaces this module with the port.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

unsafe extern "C" {
    /// cg_servercmds.c
    ///
    pub fn CG_ExecuteNewServerCommands(latestSequence: c_int);
    pub fn CG_ParseServerinfo();
    pub fn CG_SetConfigValues();
    pub fn CG_LoadVoiceChats();
    pub fn CG_ShaderStateChanged();
    pub fn CG_VoiceChatLocal(
        mode: c_int,
        voiceOnly: qboolean,
        clientNum: c_int,
        color: c_int,
        cmd: *const c_char,
    );
    pub fn CG_PlayBufferedVoiceChats();
}
