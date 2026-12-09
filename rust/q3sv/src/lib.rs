//! Quake III Arena's server (code/server), ported from C one file per
//! module, under the C's names. What the engine calls by name (qcommon's and
//! q3cl's link-time declarations: `SV_Init`, `SV_Frame`, `SV_PacketEvent`,
//! `SV_Shutdown`, `SV_ShutdownGameProgs`, `SV_GameCommand`,
//! `BotDrawDebugPolygons`, `botlib_export`) is `#[no_mangle]`; functions
//! the engine, the VM or the botlib hold as C function pointers (commands,
//! the game's system calls, the botlib imports) are `extern "C"`; the rest
//! is Rust. Items the tests call are `pub`, the others `pub(crate)`.
//!
//! The structs the server shares with C are in [`types`] (bindgen once,
//! from code/server/server.h and code/game/botlib.h, kept as source); the
//! engine's are qcommon::sys's.
//!
//! What the C is undefined for (a buffer overrun, an out-of-range index
//! from the network or a module) stops at the bound instead; each case is
//! in its module's doc comment.
//!
//! Part of the GPL Quake III Arena source port: GNU General Public License,
//! version 2 or later. The C it replaces is Copyright (C) 1999-2005 Id
//! Software, Inc.
#![allow(
    non_snake_case,
    non_upper_case_globals,
    non_camel_case_types,
    static_mut_refs,
    clippy::missing_safety_doc,
    clippy::too_many_arguments
)]

/// sv_main.c's `SV_SendServerCommand(cl, fmt, ...)`: the command formatted
/// with libc's `snprintf` into MAX_MSGLEN bytes (the C's `vsnprintf`), then
/// sent by `sv_main::sv_send_server_command`.
macro_rules! SV_SendServerCommand {
    ($cl:expr, $fmt:expr $(, $a:expr)* $(,)?) => {{
        let cl: *mut $crate::types::client_t = $cl;
        let mut message = [0 as std::ffi::c_char; $crate::types::MAX_MSGLEN as usize];
        q3shared::libc::snprintf(message.as_mut_ptr(), message.len(), $fmt $(, $a)*);
        $crate::sv_main::sv_send_server_command(cl, message.as_mut_ptr())
    }};
}

pub mod engine;
pub mod sv_bot;
pub mod sv_ccmds;
pub mod sv_client;
pub mod sv_game;
pub mod sv_init;
pub mod sv_main;
pub mod sv_net_chan;
pub mod sv_snapshot;
pub mod sv_world;
pub mod types;
