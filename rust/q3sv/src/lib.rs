//! Quake III Arena's server (code/server), ported from C one file per
//! module, under the C's names. The engine (qcommon, the client) calls the
//! server through q3host's Server, which [`host`] implements (including the
//! botlib's PC_* parser calls the client's cgame and ui make);
//! functions the engine or the VM hold as C function pointers (commands,
//! the game's system calls) are `extern "C"`; the rest is Rust. The botlib
//! is q3botlib's Rust interface: sv_bot.rs implements its imports. Items
//! the tests call are `pub`, the others `pub(crate)`.
//!
//! The structs and constants the server shares with the engine, the game
//! modules and the botlib (server.h, g_public.h, botlib.h ...) are
//! q3types'.
//!
//! What the C is undefined for (a buffer overrun, an out-of-range index
//! from the network or a module) stops at the bound instead; each case is
//! in its module's doc comment.
//!
//! Part of the GPL Quake III Arena source port: GNU General Public License,
//! version 2 or later. The C it replaces is Copyright (C) 1999-2005 Id
//! Software, Inc.
#![deny(unused_must_use)]
#![forbid(unsafe_code)]
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types, clippy::too_many_arguments)]

#[macro_use]
extern crate qcommon;

#[macro_use]
extern crate q3shared;

/// The C's `vsnprintf` of `SV_SendServerCommand`: the command formatted
/// into MAX_MSGLEN bytes (cut to fit, as snprintf does).
pub(crate) fn format_command(f: q3shared::Fmt) -> std::ffi::CString {
    let mut message = [0 as std::ffi::c_char; q3types::MAX_MSGLEN as usize];
    f(message.as_mut_ptr(), message.len());
    q3core::cstr_raw::cstr(&message).to_owned()
}

/// sv_main.c's `SV_SendServerCommand(cl, fmt, ...)` (the client a slot
/// number, `None` for the C's NULL: all of them): the command formatted
/// with libc's `snprintf` into MAX_MSGLEN bytes (the C's `vsnprintf`), then
/// sent by `sv_main::sv_send_server_command`. `$sv` is the server's state,
/// `$fmt` a `&CStr`, the arguments as C's `...` takes them (strings
/// `.as_ptr()`).
macro_rules! SV_SendServerCommand {
    ($sv:expr, $cl:expr, $fmt:expr $(, $a:expr)* $(,)?) => {{
        let cl: Option<usize> = $cl;
        let message = $crate::format_command(::q3shared::cfmt!($fmt.as_ptr() $(, $a)*));
        $crate::sv_main::sv_send_server_command($sv, cl, &message)
    }};
}

pub(crate) mod engine;
pub(crate) mod game_imports;
pub mod host;
pub(crate) mod state;
pub(crate) mod sv_bot;
pub(crate) mod sv_ccmds;
pub(crate) mod sv_client;
pub(crate) mod sv_game;
pub(crate) mod sv_init;
pub(crate) mod sv_main;
pub(crate) mod sv_net_chan;
pub(crate) mod sv_snapshot;
pub(crate) mod sv_world;
