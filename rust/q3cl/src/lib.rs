//! Quake III Arena's client and sound code (code/client), ported from C one
//! file at a time, under the C's names. The engine above it (q3engine) calls
//! the client's functions in [`host`] and [`events`], and the client calls the
//! platform layer and the renderer through `qcommon::host` (shared.rs) and
//! the server (q3sv) directly.
//!
//! # The client's state: the convention every client file follows
//!
//! There is no mutable static and no `&'static` mutable accessor. The client's
//! globals are a few structs, each in a `q3shared::global::Global`:
//! - `types::ClState`: cls, cl, clc, the ping and server status lists, the
//!   renderer's entry points, the debug graph ... (types.rs). Entered with
//!   `types::enter()`, which gives a `types::ClGuard`.
//! - the console (cl_console.rs `CON`), keys (cl_keys.rs `KEYS`), input
//!   (cl_input.rs `INPUT`), cinematics (cl_cin.rs `CIN`) and sound (snd_dma.rs
//!   `SOUND`): each its own Global, entered at its own entry points.
//! - the cgame and ui VM handles: `types::cgvm()`, `types::uivm()` (not in
//!   ClState, since the state is released across calls into them).
//!
//! An entry point (a function of host.rs, a command handler, a
//! cgame/ui syscall) enters the state once (`let mut g = enter();`) and
//! passes it down as the first parameter: `cl: &mut ClState` for a function
//! that cannot come back into the client, `g: &mut ClGuard` for one that can
//! (it derefs to ClState; `f(&mut g)` coerces where a callee takes only
//! `&mut ClState`). What the C pointed at (`cl.snap` in `cl.snapshots`,
//! `cls.globalServers[i]`) is named by index.
//!
//! Entering twice panics, so the state is never held across a call that can
//! re-enter the client:
//! - VM calls into cgame or ui (`vm_call`, `vm_call_native`: the module's
//!   traps come back into cl_cgame.rs / cl_ui.rs, which enter the state);
//! - `Cmd_ExecuteString`, `Cbuf_Execute`, `Cbuf_ExecuteText(EXEC_NOW, ..)` (the
//!   commands are handlers that enter);
//! - `Com_EventLoop`, `FS_Restart`, and the server's frame/shutdown when they
//!   call the client back (`map_loading`, `disconnect` ...).
//!
//! Wrap them in `g.released(|| ...)`: the borrow checker rejects a `&mut
//! ClState` (or anything borrowed from it) alive across it. Console output
//! (`Com_Printf`, `Com_DPrintf`) is safe anywhere: CL_ConsolePrint enters
//! only the console, and reads realtime, keyCatchers and state through
//! `types::mirror_realtime()` and friends (kept in step by the guard when it
//! is entered, released or dropped, and by CL_Frame). A renderer callback
//! ([`host`]'s RefImp) must not enter ClState; the renderer's entry points
//! (`cl.re`, a `Copy` of a `&'static dyn`) are called with no borrow of
//! ClState live that its callbacks could need.
//!
//! Part of the GPL Quake III Arena source port: GNU General Public License,
//! version 2 or later. The C it replaces is Copyright (C) 1999-2005 Id
//! Software, Inc.
#![forbid(unsafe_code)]
#![deny(unused_must_use)]
#![allow(
    non_snake_case,
    non_upper_case_globals,
    non_camel_case_types,
    reason = "a faithful port: the C's names"
)]

#[macro_use]
extern crate qcommon;

#[macro_use]
extern crate q3shared;

pub(crate) mod shared;
pub mod types;

pub mod events;
pub mod host;
pub mod statehash;

pub(crate) mod cl_cgame;
pub(crate) mod cl_cin;
pub(crate) mod cl_console;
pub(crate) mod cl_input;
pub(crate) mod cl_keys;
pub(crate) mod cl_main;
pub(crate) mod cl_net_chan;
pub(crate) mod cl_parse;
pub(crate) mod cl_scrn;
pub(crate) mod cl_ui;
pub(crate) mod roq;
pub(crate) mod snd_dma;
pub(crate) mod snd_mem;
pub(crate) mod snd_mix;
