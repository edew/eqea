//! The missionpack (Team Arena) user interface module, loaded by the engine
//! with `vm_ui 0` as missionpack/uix86_64.so, ported from code/ui one C file
//! at a time.
//!
//! Conventions (as rust/q3ui's; see rust/PORTING.md for the general rules):
//! - Every C file is one module with the C file's name; every C header is
//!   one module named after it with `_h` (ui_local.h is `ui_local_h`). Each
//!   module starts with `use super::*;`: this file re-exports every module,
//!   so the C's global names resolve as they do in C.
//! - A C function with external linkage is
//!   `#[no_mangle] pub unsafe extern "C" fn` with the C's name and
//!   signature; a `static` C function is a private `unsafe fn`. Globals
//!   with external linkage are `#[no_mangle] pub static mut`; a `static`
//!   global is a private `static mut` with the C's name, a function's
//!   static stays inside the function (the lockstep test finds them by
//!   their path, `<file>::<name>` / `<file>::<function>::<name>`).
//! - While a C file is not ported it is compiled into the module (build.rs
//!   lists them) and its functions and globals are the `extern "C"`
//!   declarations in ui_local_h / ui_shared_h. Porting a file removes them.
//! - A variadic function defined here (Com_Printf, ...) is defined with
//!   `q3shared::variadic!` inside a private submodule, and Rust calls it
//!   through the header's `extern "C"` declaration, which stays.
//! - Shared sources, by `#[path]`: q_shared.h, bg_public.h, bg_misc.c from
//!   rust/q3bg; tr_types.h, ui_public.h, keycodes.h and ui_syscalls.c (the
//!   same C files q3_ui is built with) from rust/q3ui; ui_shared.h,
//!   menudef.h and ui_shared.c from rust/q3uishared (with the missionpack
//!   cgame).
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
#[path = "../../q3ui/src/keycodes_h.rs"]
pub mod keycodes_h;
#[path = "../../q3ui/src/tr_types_h.rs"]
pub mod tr_types_h;
#[path = "../../q3ui/src/ui_public_h.rs"]
pub mod ui_public_h;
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

// ---- the C files, ported ----
#[path = "../../q3bg/bg_misc.rs"]
pub mod bg_misc;
pub use bg_misc::*;
#[path = "../../q3ui/src/ui_syscalls.rs"]
pub mod ui_syscalls;
pub use ui_syscalls::*;
pub mod ui_main;
pub use ui_main::*;
#[path = "../../q3uishared/ui_shared.rs"]
pub mod ui_shared;
pub use ui_shared::*;
pub mod ui_util;
pub use ui_util::*;
pub mod ui_atoms;
pub use ui_atoms::*;
pub mod ui_gameinfo;
pub use ui_gameinfo::*;
pub mod ui_players;
pub use ui_players::*;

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
