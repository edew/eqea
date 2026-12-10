//! The missionpack (Team Arena) user interface module, linked into quake3
//! and run with `vm_ui 0` (id's missionpack/uix86_64.so), ported from code/ui (all of
//! it; no C is left in the module).
//!
//! Conventions (as rust/q3ui's; see rust/PORTING.md for the general rules):
//! - Every C file is one module with the C file's name; every C header is
//!   one module named after it with `_h` (ui_local.h is `ui_local_h`). Each
//!   module starts with `use super::*;`: this file re-exports every module
//!   inside the crate, so the C's global names resolve as they do in C.
//! - A C function with external linkage is `pub unsafe extern "C" fn` with
//!   the C's name and signature (nothing `#[no_mangle]`: the engine calls
//!   dllEntry and vmMain by path, so rustc's dead-code lint sees the
//!   rest); a `static` C function is a private `unsafe fn`. Globals
//!   with external linkage are `pub static mut`; a `static`
//!   global is a private `static mut` with the C's name, a function's
//!   static stays inside the function (the lockstep test finds them by
//!   their path, `<file>::<name>` / `<file>::<function>::<name>`).
//! - A variadic function defined here (Com_Printf, ...) is defined with
//!   `q3shared::variadic!`'s const form inside a private submodule: a
//!   constant C function pointer, no C symbol.
//! - Shared sources, by `#[path]`: q_shared.h, bg_public.h, bg_misc.c from
//!   rust/q3bg; ui_public.h and ui_syscalls.c (the same C files q3_ui is
//!   built with) from rust/q3ui; tr_types.h and keycodes.h (with q3_ui and
//!   both cgames), ui_shared.h, menudef.h and ui_shared.c (with the
//!   missionpack cgame) from rust/q3uishared.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, static_mut_refs)]
#![allow(unused_imports, unused_unsafe, clippy::all)]

#[macro_use]
extern crate q3shared;

/// A module of the port: `pub` with feature test-api, for the comparison
/// tests (rust/q3ref-ui), which link the crate and read its globals by
/// their C layout. Private ones would be internal to the crate, and LLVM
/// shrinks or splits an internal global (a qboolean only ever 0 or 1 to a
/// byte).
macro_rules! module {
    ($(#[$a:meta])* $m:ident) => {
        #[cfg(feature = "test-api")]
        $(#[$a])*
        pub mod $m;
        #[cfg(not(feature = "test-api"))]
        $(#[$a])*
        mod $m;
    };
}

pub use std::ffi::{c_char, c_double, c_float, c_int, c_long, c_schar, c_short, c_uchar, c_uint, c_ulong, c_ushort, c_void};
pub use std::ptr::{addr_of, addr_of_mut, null, null_mut};

pub use q3shared::libc::*;
pub use q3shared::q_math::*;
pub use q3shared::q_shared::*;
pub use q3shared::{c, c_dtoi, c_ftoi, Fmt};

// q_shared.h's Com_Printf and Com_Error, the module's own (ui_atoms.c's),
// as call-site macros: the format is formatted with libc's snprintf into
// the C's buffer by the function each names. They shadow q3shared's (the
// engine's) in this crate.
macro_rules! com_printf {
    ($($t:tt)*) => {
        $crate::ui_atoms::Com_Printf_fmt(q3shared::cfmt!($($t)*))
    };
}
macro_rules! com_error {
    ($level:expr, $($t:tt)*) => {
        $crate::ui_atoms::Com_Error_fmt($level, q3shared::cfmt!($($t)*))
    };
}
// q_shared.c's statics (com_token, va's and Info_ValueForKey's buffers),
// the module's own as in id's .so: COM_Parse, Info_ValueForKey, va_fmt ...
// on them shadow q3shared's (the engine's), and so does this va!.
q3shared::module_statics!();
macro_rules! va {
    ($($t:tt)*) => {
        $crate::va_fmt(q3shared::cfmt!($($t)*))
    };
}

#[path = "../../q3bg/bg_public_h.rs"]
pub mod bg_public_h;
#[path = "../../q3bg/q_shared_h.rs"]
pub mod q_shared_h;
// the engine's ABI headers (q_shared.h's types, surfaceflags.h, keycodes.h,
// tr_types.h, ui_public.h): q3types'
pub use q3types::{keycodes_h, surfaceflags_h, tr_types_h, ui_public_h};
#[path = "../../q3uishared/menudef_h.rs"]
pub mod menudef_h;
#[path = "../../q3uishared/ui_shared_h.rs"]
pub mod ui_shared_h;
pub mod ui_local_h;

pub use bg_public_h::*;
pub use keycodes_h::*;
pub use menudef_h::*;
pub use q_shared_h::*;
pub use surfaceflags_h::*;
pub use tr_types_h::*;
pub use ui_local_h::*;
pub use ui_public_h::*;
pub use ui_shared_h::*;

// Names both q3shared and q_shared.h define: the header's, except the
// vector indexes, which are q3shared's usize.
pub use q3shared::q_math::{PITCH, ROLL, YAW};
pub use q3shared::q_shared::Q_COLOR_ESCAPE;
pub use q_shared_h::{
    BIG_INFO_KEY, BIG_INFO_STRING, BIG_INFO_VALUE, ERR_DROP, ERR_FATAL, MAX_INFO_KEY, MAX_INFO_STRING,
    MAX_INFO_VALUE, MAX_QPATH, MAX_TOKEN_CHARS, NUMVERTEXNORMALS,
};

// ---- the C files ----
// q3bg's, shared with q3game: what this module leaves unused is q3bg's to judge
module! {
    #[allow(dead_code)]
    #[path = "../../q3bg/bg_misc.rs"]
    bg_misc
}
use bg_misc::*;
// The engine's whole call table, as the C has it; what this build doesn't
// call stays (the native modules become pure Rust in a later step).
module! {
    #[allow(dead_code)]
    #[path = "../../q3ui/src/ui_syscalls.rs"]
    ui_syscalls
}
use ui_syscalls::*;
module!(ui_main);
use ui_main::*;
module! {
    #[path = "../../q3uishared/ui_shared.rs"]
    ui_shared
}
use ui_shared::*;
module!(ui_atoms);
use ui_atoms::*;
module!(ui_gameinfo);
use ui_gameinfo::*;
module!(ui_players);
use ui_players::*;

// ---- C integer division as x86-64 does it ----
module! {
    #[path = "../../q3uishared/c_div.rs"]
    c_div
}
pub use c_div::{c_div, c_rem};

// The entry points: the engine links the module and calls these (qcommon's
// VM_Create, a static module per game; no C symbols, so every module links
// into one executable).
pub use ui_main::vmMain;
pub use ui_syscalls::dllEntry;
