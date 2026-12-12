//! The missionpack (Team Arena) user interface module, linked into quake3
//! and run with `vm_ui 0` (id's missionpack/uix86_64.so), ported from code/ui (all of
//! it; no C is left in the module).
//!
//! Conventions (as rust/q3ui's):
//! - Every C file is one module with the C file's name; every C header is
//!   one module named after it with `_h` (ui_local.h is `ui_local_h`). Each
//!   module starts with `use super::*;`: this file re-exports every module
//!   inside the crate, so the C's global names resolve as they do in C.
//! - The module is `forbid(unsafe_code)`. A C function with external
//!   linkage is a `pub fn` with the C's name (nothing `#[no_mangle]`: the
//!   engine calls the module through its `UiExports`), a `static` C
//!   function a private `fn`; strings are `&CStr` in and `CString` out,
//!   buffers `&mut [c_char]`. The C's globals and statics (uiInfo, the
//!   cvars, the functions' statics) are one owned state, ui_main's
//!   `UiState`, entered once per call into the module (`enter()`), which the
//!   functions take as `ui`; ui_shared.c's statics are its `UiShared`
//!   (`ui.sh`, with the display context's data) and the callbacks of the
//!   C's uiInfo.uiDC are the methods of `impl UiHost for UiState`. The
//!   menu strings are ui_shared's pool strings (`PStr`, `Option<PStr>` for
//!   NULL); the C's constant tables are immutable statics.
//! - A printf-style function (Com_Printf, ...) takes the formatted message:
//!   the `com_printf!`, `com_error!`, `va!` and `com_sprintf!` macros
//!   format at the call site.
//! - Shared sources, by `#[path]`: q_shared.h, bg_public.h, bg_misc.c from
//!   rust/q3bg; ui_public.h and ui_syscalls.c (the same C files q3_ui is
//!   built with) from rust/q3ui; tr_types.h and keycodes.h (with q3_ui and
//!   both cgames), ui_shared.h, menudef.h and ui_shared.c (with the
//!   missionpack cgame) from rust/q3uishared.
//! - The module computes as 1.32's ui.qvm does, in float, as rust/q3ui's
//!   does (and so does ui_shared.c, in both missionpack modules).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
#![forbid(unsafe_code)]
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals)]
#![allow(unused_imports, clippy::all)]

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
pub use q3uishared::menudef_h;
pub mod ui_local_h;
pub use q3uishared::ui_shared_h;

pub use bg_public_h::*;
pub use keycodes_h::*;
pub use menudef_h::*;
pub use q_shared_h::*;
pub use surfaceflags_h::*;
pub use tr_types_h::*;
pub use ui_local_h::*;
pub use ui_public_h::*;
pub use ui_shared_h::*;
// ui_local.h's #undef / #define of ui_public.h's
pub use q3types::ui_public_h::UI_API_VERSION;

// Names both q3shared and q_shared.h define: the header's, except the
// vector indexes, which are q3shared's usize.
pub use q3shared::q_math::{PITCH, ROLL, YAW};
pub use q3shared::q_shared::Q_COLOR_ESCAPE;
pub use q_shared_h::{
    BIG_INFO_KEY, BIG_INFO_STRING, BIG_INFO_VALUE, ERR_DROP, ERR_FATAL, MAX_INFO_KEY, MAX_INFO_STRING, MAX_INFO_VALUE,
    MAX_QPATH, MAX_TOKEN_CHARS, NUMVERTEXNORMALS,
};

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
// The engine's whole call table, as the C has it; what this build doesn't
// call stays (the native modules become pure Rust in a later step).
#[allow(dead_code)]
#[path = "../../q3ui/src/ui_syscalls.rs"]
mod ui_syscalls;
use ui_syscalls::*;
mod ui_main;
use ui_main::*;
use q3uishared::ui_shared::*;
mod ui_atoms;
use ui_atoms::*;
mod ui_gameinfo;
use ui_gameinfo::*;
mod ui_players;
use ui_players::*;

// ---- C integer division as x86-64 does it ----
pub use q3core::c_div::{c_div, c_rem};

// The entry points: the engine links the module and calls these (qcommon's
// VM_Create, a static module per game; no C symbols, so every module links
// into one executable).
pub use ui_main::ENTRY;
