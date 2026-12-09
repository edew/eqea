//! q3platform: Quake III Arena's Unix platform layer, ported from C.
//!
//! - [`unix_main`]: unix_main.c (main, Sys_Init/Quit/Error/Print, the tty
//!   console and its history, Sys_LoadDll/UnloadDll, the event queue, the
//!   stream file stubs)
//! - [`unix_net`]: unix_net.c (UDP sockets, address conversion)
//! - [`unix_shared`]: unix_shared.c (time, directory listing, paths)
//! - [`linux_common`]: linux_common.c (Com_Memcpy, Com_Memset)
//! - [`linux_signals`]: linux_signals.c (InitSig)
//!
//! Every function the remaining C calls keeps its C name and signature
//! (`#[no_mangle] extern "C"`), as do the globals the C reads. What differs
//! between the client and the dedicated server (`DEDICATED` in the C) is
//! decided at run time by `Q3_DEDICATED_BUILD`, which the q3client and
//! q3server crates define (0 and 1).
//!
//! `NDEBUG` in the C is `not(debug_assertions)` here: CMake's Release
//! builds compile the C with -DNDEBUG and cargo with --release, its Debug
//! builds neither.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types, clippy::missing_safety_doc)]

pub mod sys {
    //! The engine's C structs (bindgen, from code/game/q_shared.h and
    //! code/qcommon/qcommon.h as rust/q3headers writes them).
    #![allow(non_snake_case, non_upper_case_globals, non_camel_case_types, dead_code)]
    #![allow(clippy::all)]
    include!(concat!(env!("OUT_DIR"), "/sys.rs"));

    /// `MAX_OSPATH`: PATH_MAX, which q_shared.h gets from <limits.h>
    pub const MAX_OSPATH: usize = 4096;
    /// `MAX_QPATH`
    pub const MAX_QPATH: usize = 64;
}

pub mod engine;
pub mod linux_common;
pub mod linux_signals;
pub mod unix_main;
pub mod unix_net;
pub mod unix_shared;
