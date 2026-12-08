//! The baseq3 user interface module (q3_ui), loaded by the engine with
//! `vm_ui 0` as uix86_64.so, ported from code/q3_ui one C file at a time.
//!
//! Conventions (as rust/q3game's; see rust/PORTING.md for the general rules):
//! - Every C file is one module with the C file's name; every C header is
//!   one module named after it with `_h` (ui_local.h is `ui_local_h`). Each
//!   module starts with `use super::*;`: this file re-exports every module,
//!   so the C's global names resolve as they do in C.
//! - A C function with external linkage is
//!   `#[no_mangle] pub unsafe extern "C" fn` with the C's name and
//!   signature; a `static` C function is a private `unsafe fn`. Globals
//!   with external linkage are `#[no_mangle] pub static mut`; a `static`
//!   global is a private `static mut` with the C's name (the lockstep test
//!   finds both by name in the symbol table). The engine needs only
//!   dllEntry and vmMain; the rest are exported so the C still in the
//!   module links against them.
//! - While a C file is not ported it is compiled into the module (build.rs
//!   lists them) and its functions and globals are the `extern "C"`
//!   declarations in ui_local_h. Porting a file removes them there.
//! - A variadic function defined here (Com_Printf, ...) is defined with
//!   `q3shared::variadic!` inside a private submodule, and Rust calls it
//!   through the header's `extern "C"` declaration, which stays.
//! - The headers shared with qagame and cgame (q_shared.h, bg_public.h) and
//!   bg_misc.c are rust/q3bg's, included by `#[path]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, static_mut_refs)]
#![allow(dead_code, unused_imports, unused_unsafe, clippy::all)]

pub use std::ffi::{c_char, c_double, c_float, c_int, c_long, c_schar, c_short, c_uchar, c_uint, c_ulong, c_ushort, c_void};
pub use std::ptr::{addr_of, addr_of_mut, null, null_mut};

pub use q3shared::libc::*;
pub use q3shared::q_math::*;
pub use q3shared::q_shared::*;
pub use q3shared::q_shared::{com_sprintf as Com_sprintf, va_ as va};
pub use q3shared::{c, c_dtoi, c_ftoi, VaList};

#[path = "../../q3bg/bg_public_h.rs"]
pub mod bg_public_h;
#[path = "../../q3bg/q_shared_h.rs"]
pub mod q_shared_h;
#[path = "../../q3bg/surfaceflags_h.rs"]
pub mod surfaceflags_h;
pub mod keycodes_h;
pub mod tr_types_h;
pub mod ui_local_h;
pub mod ui_public_h;

pub use bg_public_h::*;
pub use keycodes_h::*;
pub use q_shared_h::*;
pub use surfaceflags_h::*;
pub use tr_types_h::*;
pub use ui_local_h::*;
pub use ui_public_h::*;

// Names both q3shared and q_shared.h define: the header's, except the
// vector indexes, which are q3shared's usize.
pub use q3shared::q_math::{PITCH, ROLL, YAW};
pub use q3shared::q_shared::Q_COLOR_ESCAPE;
pub use q_shared_h::{
    BIG_INFO_KEY, BIG_INFO_STRING, BIG_INFO_VALUE, ERR_DROP, ERR_FATAL, MAX_INFO_KEY, MAX_INFO_STRING,
    MAX_INFO_VALUE, MAX_QPATH, MAX_TOKEN_CHARS, NUMVERTEXNORMALS,
};
// ui_local.h's #undef / #define of ui_public.h's
pub use ui_local_h::UI_API_VERSION;

// ---- the C files, ported ----
#[path = "../../q3bg/bg_misc.rs"]
pub mod bg_misc;
pub use bg_misc::*;
pub mod ui_main;
pub use ui_main::*;
pub mod ui_syscalls;
pub use ui_syscalls::*;
pub mod ui_atoms;
pub use ui_atoms::*;
pub mod ui_qmenu;
pub use ui_qmenu::*;

// ---- C integer division as x86-64 does it ----

extern "C" {
    fn raise(sig: c_int) -> c_int;
}

/// `a / b` for C ints: a zero divisor, or INT_MIN / -1, faults (SIGFPE) as
/// x86-64's idiv does in the C module, where Rust would panic.
#[inline]
pub fn c_div(a: c_int, b: c_int) -> c_int {
    if b == 0 || (a == c_int::MIN && b == -1) {
        unsafe { raise(8 /* SIGFPE */) };
    }
    a.wrapping_div(b)
}

/// `a % b` for C ints, faulting as `c_div` does.
#[inline]
pub fn c_rem(a: c_int, b: c_int) -> c_int {
    if b == 0 || (a == c_int::MIN && b == -1) {
        unsafe { raise(8 /* SIGFPE */) };
    }
    a.wrapping_rem(b)
}
pub mod ui_mfield;
pub use ui_mfield::*;
pub mod ui_menu;
pub use ui_menu::*;
pub mod ui_confirm;
pub use ui_confirm::*;
pub mod ui_credits;
pub use ui_credits::*;
pub mod ui_sparena;
pub use ui_sparena::*;
pub mod ui_cdkey;
pub use ui_cdkey::*;
pub mod ui_demo2;
pub use ui_demo2::*;
pub mod ui_cinematics;
pub use ui_cinematics::*;
pub mod ui_ingame;
pub use ui_ingame::*;
pub mod ui_setup;
pub use ui_setup::*;
pub mod ui_connect;
pub use ui_connect::*;

// ---- libc's qsort, which the C calls: same algorithm, same order of ties ----

extern "C" {
    pub fn qsort(
        base: *mut c_void,
        nmemb: usize,
        size: usize,
        compar: Option<unsafe extern "C" fn(*const c_void, *const c_void) -> c_int>,
    );
}
pub mod ui_display;
pub use ui_display::*;
pub mod ui_sound;
pub use ui_sound::*;
pub mod ui_network;
pub use ui_network::*;
pub mod ui_preferences;
pub use ui_preferences::*;
pub mod ui_team;
pub use ui_team::*;
pub mod ui_specifyserver;
pub use ui_specifyserver::*;
pub mod ui_serverinfo;
pub use ui_serverinfo::*;
pub mod ui_mods;
pub use ui_mods::*;
pub mod ui_spskill;
pub use ui_spskill::*;
pub mod ui_removebots;
pub use ui_removebots::*;
pub mod ui_addbots;
pub use ui_addbots::*;
pub mod ui_teamorders;
pub use ui_teamorders::*;
pub mod ui_playersettings;
pub use ui_playersettings::*;
pub mod ui_spreset;
pub use ui_spreset::*;
pub mod ui_saveconfig;
pub use ui_saveconfig::*;
pub mod ui_loadconfig;
pub use ui_loadconfig::*;
pub mod ui_options;
pub use ui_options::*;
pub mod ui_sppostgame;
pub use ui_sppostgame::*;
pub mod ui_gameinfo;
pub use ui_gameinfo::*;
pub mod ui_playermodel;
pub use ui_playermodel::*;
pub mod ui_splevel;
pub use ui_splevel::*;
pub mod ui_video;
pub use ui_video::*;
pub mod ui_players;
pub use ui_players::*;
pub mod ui_servers2;
pub use ui_servers2::*;
pub mod ui_controls2;
pub use ui_controls2::*;
pub mod ui_startserver;
pub use ui_startserver::*;
