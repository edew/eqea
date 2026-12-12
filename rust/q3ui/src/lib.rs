//! The baseq3 user interface module (q3_ui), linked into quake3 and run
//! with `vm_ui 0` (id's uix86_64.so), ported from code/q3_ui (all of it but four
//! menus nothing brings up; no C is left in the module).
//!
//! Conventions (as rust/q3cgame's):
//! - Every C file is one module with the C file's name; every C header is
//!   one module named after it with `_h` (ui_local.h is `ui_local_h`). Each
//!   module starts with `use super::*;`: this file re-exports every module
//!   inside the crate, so the C's global names resolve as they do in C.
//! - A C function is a safe `fn` with the C's name; a `static` C function
//!   is private. Nothing is `#[no_mangle]` (the engine links the module
//!   and calls ENTRY by path), so rustc's dead-code lint sees the rest.
//!   The module's state is one `Global<Ui>` (ui_atoms.rs), entered once in
//!   each UiExports method and passed down as `ui: &mut Ui`; each menu's
//!   state is a box on Ui's menu stack, and the framework (ui_qmenu.rs)
//!   names a menu's items by `ItemId` (ui_local_h.rs). The C's constant
//!   tables are immutable statics with the C's names.
//! - Strings in are `&CStr`, out-buffers `&mut [c_char]`, a string from a
//!   ring buffer (va, Info_ValueForKey, COM_Parse) a `CString`.
//! - A C variadic defined here (Com_Printf, Com_Error) is a call-site
//!   macro (com_printf! ...) that formats as the QVM does (q3shared's
//!   qvm_format!) and passes the CString to the function each names.
//! - The headers shared with qagame and cgame (q_shared.h, bg_public.h) and
//!   bg_misc.c are rust/q3bg's, included by `#[path]`.
//! - The module computes as 1.32's ui.qvm does, in float (q3lcc's double is
//!   a float): f32 arithmetic where the C's double literals would widen
//!   natively, a constant expression the compiler folds (`1.0/480.0`,
//!   `360 / M_PI`) computed in f64 and narrowed once, sin, cos and atan2
//!   as the engine's traps (q3shared's q_math::qvm), and bg_lib.c's tan()
//!   and atof() (q3bg's bg_lib.rs), whose rand() it calls too.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
#![forbid(unsafe_code)]
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals)]
#![allow(unused_imports, unused_unsafe, clippy::all)]

#[macro_use]
extern crate q3shared;

pub use q3shared::global::Global;
pub use std::ffi::{CStr, CString};
pub use std::ffi::{
    c_char, c_double, c_float, c_int, c_long, c_schar, c_short, c_uchar, c_uint, c_ulong, c_ushort, c_void,
};

pub use q3shared::index::{Idx, ListPool};
pub use q3shared::q_math::*;
pub use q3shared::q_shared::*;
pub use q3shared::{c_dtoi, c_ftoi};

// q_shared.h's Com_Printf and Com_Error, the module's own (ui_atoms.c's),
// as call-site macros: the first argument is a C string literal
// (`c"..."`), formatted as the QVM formats (q3shared's qvm_format!), and
// passed to the function each names. They shadow q3shared's (the
// engine's) in this crate.
macro_rules! com_printf {
    ($($t:tt)*) => {
        $crate::ui_atoms::Com_Printf(&q3shared::qvm_format!($($t)*))
    };
}
macro_rules! com_error {
    ($level:expr, $($t:tt)*) => {
        $crate::ui_atoms::Com_Error($level, &q3shared::qvm_format!($($t)*))
    };
}
// Com_sprintf, formatting as the QVM's bg_lib.c does: `dest` is a
// `&mut [c_char]` (its length the C's size)
macro_rules! com_sprintf {
    ($dest:expr, $($t:tt)*) => {
        q3shared::com_sprintf!($dest, $($t)*)
    };
}
// va(): the formatted CString
macro_rules! va {
    ($($t:tt)*) => {
        q3shared::qvm_format!($($t)*)
    };
}

#[path = "../../q3bg/bg_public_h.rs"]
pub mod bg_public_h;
#[path = "../../q3bg/q_shared_h.rs"]
pub mod q_shared_h;
// the engine's ABI headers (q_shared.h's types, surfaceflags.h, keycodes.h,
// tr_types.h, ui_public.h): q3types'
pub use q3types::{keycodes_h, surfaceflags_h, tr_types_h, ui_public_h};
pub mod ui_local_h;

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
    BIG_INFO_KEY, BIG_INFO_STRING, BIG_INFO_VALUE, ERR_DROP, ERR_FATAL, MAX_INFO_KEY, MAX_INFO_STRING, MAX_INFO_VALUE,
    MAX_QPATH, MAX_TOKEN_CHARS, NUMVERTEXNORMALS,
};
// ui_local.h's #undef / #define of ui_public.h's
pub use ui_local_h::UI_API_VERSION;

// ---- the QVM's libc and arithmetic: bg_lib.c's rand()/srand(),
// atof(), atoi() and tan(), q_shared.h's macros and q_math.c as 1.32's
// ui.qvm computes them, in float (q3lcc's double is a float). These
// names shadow libc's and q3shared's (the engine's) from the glob imports
// above ----
#[allow(dead_code)]
#[path = "../../q3bg/bg_lib.rs"]
pub mod bg_lib;
pub use bg_lib::{atof, atoi, rand, srand, tan};
pub use q3shared::q_math::qvm::{
    atan2, cos, sin, vectoangles, AngleDelta, AngleMod, AngleNormalize180, AngleNormalize360, AngleVectors,
    AnglesToAxis, Q_crandom, RotateAroundDirection, RotatePointAroundVector,
};

// ---- the C files ----
// q3bg's, shared with q3game: what this module leaves unused is q3bg's to judge
#[allow(dead_code)]
#[path = "../../q3bg/bg_misc.rs"]
mod bg_misc;
use bg_misc::*;
mod ui_main;
use ui_main::*;
// The engine's whole call table, as the C has it; what this build doesn't
// call stays (the native modules become pure Rust in a later step).
#[allow(dead_code)]
mod ui_syscalls;
use ui_syscalls::*;
mod ui_atoms;
use ui_atoms::*;
mod ui_qmenu;
use ui_qmenu::*;

// ---- C integer division as x86-64 does it ----
pub use q3core::c_div::{c_div, c_rem};
mod ui_mfield;
use ui_mfield::*;
mod ui_menu;
use ui_menu::*;
mod ui_confirm;
use ui_confirm::*;
mod ui_credits;
use ui_credits::*;
mod ui_sparena;
use ui_sparena::*;
mod ui_cdkey;
use ui_cdkey::*;
mod ui_demo2;
use ui_demo2::*;
mod ui_cinematics;
use ui_cinematics::*;
mod ui_ingame;
use ui_ingame::*;
mod ui_setup;
use ui_setup::*;
mod ui_connect;
use ui_connect::*;

mod ui_display;
use ui_display::*;
mod ui_sound;
use ui_sound::*;
mod ui_network;
use ui_network::*;
mod ui_preferences;
use ui_preferences::*;
mod ui_team;
use ui_team::*;
mod ui_specifyserver;
use ui_specifyserver::*;
mod ui_serverinfo;
use ui_serverinfo::*;
mod ui_mods;
use ui_mods::*;
mod ui_spskill;
use ui_spskill::*;
mod ui_removebots;
use ui_removebots::*;
mod ui_addbots;
use ui_addbots::*;
mod ui_teamorders;
use ui_teamorders::*;
mod ui_playersettings;
use ui_playersettings::*;
// not ported: ui_spreset.c, ui_saveconfig.c, ui_loadconfig.c and
// ui_options.c, menus nothing in q3_ui brings up (their ports were deleted
// as dead code)
mod ui_sppostgame;
use ui_sppostgame::*;
mod ui_gameinfo;
use ui_gameinfo::*;
mod ui_playermodel;
use ui_playermodel::*;
mod ui_splevel;
use ui_splevel::*;
mod ui_video;
use ui_video::*;
mod ui_players;
use ui_players::*;
mod ui_servers2;
use ui_servers2::*;
mod ui_controls2;
use ui_controls2::*;
mod ui_startserver;
use ui_startserver::*;

// The entry points: the engine links the module and calls these (qcommon's
// VM_Create, a static module per game; no C symbols, so every module links
// into one executable).
pub use ui_main::ENTRY;
