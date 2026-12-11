//! q3platform: Quake III Arena's Unix platform layer, ported from C.
//!
//! - [`unix_main`]: unix_main.c (main, Sys_Init/Quit/Error/Print, the tty
//!   console and its history, the event queue, the stream file stubs; no
//!   Sys_LoadDll: the game modules are linked in, see qcommon's VM_Create)
//! - [`unix_net`]: unix_net.c (UDP sockets, address conversion)
//! - [`unix_shared`]: unix_shared.c (time, directory listing, paths)
//! - [`linux_common`]: linux_common.c (Com_Memcpy, Com_Memset)
//! - [`modules`]: the game modules linked in (no .so): their q3host
//!   registry entries and their globals' reset (modules.ld)
//!
//! The engine reaches the platform layer through q3host's Platform, which
//! [`host`] implements, and the platform layer calls above it (the
//! client's CL_Shutdown, input, the window) through q3host's traits too.
//! What keeps its C name (`#[no_mangle]`): Com_Memcpy and Com_Memset (the renderer and
//! q3sdl call them by name), and the globals the tests read. What differs
//! between the client and the dedicated server (`DEDICATED` in the C) is
//! decided at run time by which client the executable installed
//! (`q3host::is_dedicated`).
//!
//! `NDEBUG` in the C is `not(debug_assertions)` here: CMake's Release
//! builds compile the C with -DNDEBUG and cargo with --release, its Debug
//! builds neither.
//!
//! No linux_signals.c: the signals keep their default actions, so a crash
//! or a SIGTERM ends the process with that signal's status.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![deny(unused_must_use)]
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types, clippy::missing_safety_doc)]

#[macro_use]
extern crate q3shared;

/// The engine's C structs and constants the platform layer uses: q3types'
/// (generated once from id's headers by bindgen, maintained by hand
/// since). Named
/// one by one: engine.rs declares the C's enums as the ints the C passes,
/// and a glob of q3types would make those names ambiguous.
pub mod sys {
    pub use q3types::{
        byte, cvar_s, cvar_t, field_t, msg_t, netadr_t, netadrtype_t, qboolean, qfalse, qtrue, sysEventType_t,
        sysEvent_t, xcommand_t, CPUID_GENERIC, MAX_EDIT_LINE, MAX_MSGLEN, MAX_OSPATH, MAX_QPATH, NA_BAD, NA_BOT,
        NA_BROADCAST, NA_BROADCAST_IPX, NA_IP, NA_IPX, NA_LOOPBACK, PORT_ANY, PORT_SERVER, SE_CHAR, SE_CONSOLE,
        SE_JOYSTICK_AXIS, SE_KEY, SE_MOUSE, SE_NONE, SE_PACKET,
    };
}

pub(crate) mod engine;
pub mod host;
pub mod linux_common;
pub mod modules;
pub mod unix_main;
pub(crate) mod unix_net;
pub(crate) mod unix_shared;
