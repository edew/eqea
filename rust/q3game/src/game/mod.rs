//! The game module (qagame), baseq3 or missionpack, ported from code/game
//! one C file at a time. Built twice: by `q3game` (baseq3) and by
//! `q3game-mp` (Team Arena: `cfg(missionpack)`, the C's MISSIONPACK), which
//! both include this directory.
//!
//! Conventions (see rust/PORTING.md for the general rules):
//! - Every C file is one module with the C file's name; every C header is
//!   one module named after it with `_h` (g_local.h is `g_local_h`). Each
//!   module starts with `use super::*;`: this file re-exports every module,
//!   so the C's global names resolve as they do in C.
//! - A C function with external linkage is `pub unsafe extern "C" fn` with
//!   the C's name and signature; a `static` C function is a private
//!   `unsafe fn`. Globals with external linkage are `pub static mut`.
//!   Nothing is `#[no_mangle]` but dllEntry and vmMain (the engine dlsyms
//!   them; not with feature test-api): the comparison tests (rust/q3ref-game)
//!   link the module and take what they use by path, so rustc's dead-code
//!   lint sees the rest. Rust calls them by path.
//! - A variadic function defined here (G_Printf, ...) is defined with
//!   `q3shared::variadic!` inside a private submodule, under a name unique
//!   to the crate (`q3game_G_Printf`, cfg(module)), and Rust calls it
//!   through an `extern "C"` declaration linked to that name (g_local_h,
//!   ai_main_h, g_team), so both variants link into one test.
//! - Vectors are raw pointers (`*mut vec_t`), as in C: the macros of
//!   q_shared.h (VectorCopy, DotProduct, ...) are functions on pointers.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

pub use std::ffi::{c_char, c_double, c_float, c_int, c_long, c_schar, c_short, c_uchar, c_uint, c_ulong, c_ushort, c_void};
pub use std::ptr::{addr_of, addr_of_mut, null, null_mut};

pub use q3shared::libc::*;
pub use q3shared::q_math::*;
pub use q3shared::q_shared::*;
pub use q3shared::q_shared::{com_sprintf as Com_sprintf, va_ as va};
pub use q3shared::{c, c_dtoi, c_ftoi, VaList};

// The headers shared with cgame (and the bg_*.c ports, when done) live in
// rust/q3bg.
#[path = "../../../q3bg/bg_local_h.rs"]
pub mod bg_local_h;
#[path = "../../../q3bg/bg_public_h.rs"]
pub mod bg_public_h;
#[path = "../../../q3bg/q_shared_h.rs"]
pub mod q_shared_h;
// the engine's ABI headers (q_shared.h's types, surfaceflags.h, g_public.h,
// botlib.h and be_*.h): q3types'
pub use q3types::{botlib_h, g_public_h, surfaceflags_h};

pub mod ai_dmnet_h;
pub mod ai_dmq3_h;
pub mod ai_main_h;
pub mod chars_h;
pub mod g_local_h;
pub mod g_team_h;
pub mod inv_h;
pub mod match_h;
pub mod syn_h;

pub use ai_dmnet_h::*;
pub use ai_dmq3_h::*;
pub use ai_main_h::*;
pub use bg_local_h::*;
pub use botlib_h::*;
pub use g_public_h::*;
pub use bg_public_h::*;
pub use chars_h::*;
pub use g_local_h::*;
pub use g_team_h::*;
pub use inv_h::*;
pub use match_h::*;
pub use q_shared_h::*;
pub use surfaceflags_h::*;
pub use syn_h::*;

// Names both q3shared and q_shared.h define: the header's, except the
// vector indexes, which are q3shared's usize.
pub use q3shared::q_math::{PITCH, ROLL, YAW};
pub use q3shared::q_shared::Q_COLOR_ESCAPE;
pub use q_shared_h::{
    BIG_INFO_KEY, BIG_INFO_STRING, BIG_INFO_VALUE, ERR_DROP, ERR_FATAL, MAX_INFO_KEY, MAX_INFO_STRING,
    MAX_INFO_VALUE, MAX_QPATH, MAX_TOKEN_CHARS, NUMVERTEXNORMALS,
};

// ---- the C files, ported ----
#[path = "../../../q3bg/bg_misc.rs"]
pub mod bg_misc;
pub use bg_misc::*;
#[path = "../../../q3bg/bg_pmove.rs"]
pub mod bg_pmove;
pub use bg_pmove::*;
#[path = "../../../q3bg/bg_slidemove.rs"]
pub mod bg_slidemove;
pub use bg_slidemove::*;
pub mod g_arenas;
pub mod g_bot;
pub mod g_main;
pub mod g_mem;
pub mod g_session;
pub mod g_svcmds;
pub mod g_active;
pub use g_active::*;
pub mod g_client;
pub use g_client::*;
pub mod g_cmds;
pub use g_cmds::*;
pub mod g_spawn;
pub use g_spawn::*;
pub mod g_syscalls;
pub use g_arenas::*;
pub use g_bot::*;
pub use g_main::*;
pub use g_mem::*;
pub use g_session::*;
pub use g_svcmds::*;
pub use g_syscalls::*;
pub mod g_combat;
pub use g_combat::*;
pub mod g_items;
pub use g_items::*;
pub mod g_missile;
pub use g_missile::*;
pub mod g_weapon;
pub use g_weapon::*;
pub mod g_misc;
pub use g_misc::*;
pub mod g_mover;
pub use g_mover::*;
pub mod g_target;
pub use g_target::*;
pub mod g_trigger;
pub use g_trigger::*;
pub mod g_team;
pub use g_team::*;
pub mod g_utils;
pub use g_utils::*;
pub mod ai_dmnet;
pub use ai_dmnet::*;
pub mod ai_team;
pub use ai_team::*;

pub mod ai_dmq3;
pub use ai_dmq3::*;

pub mod ai_main;
pub use ai_main::*;
pub mod ai_chat;
pub use ai_chat::*;
pub mod ai_cmd;
pub use ai_cmd::*;
// the voice chat orders: only MISSIONPACK hears them (ai_main.c)
#[cfg_attr(not(missionpack), allow(dead_code))]
pub mod ai_vcmd;
pub use ai_vcmd::*;
