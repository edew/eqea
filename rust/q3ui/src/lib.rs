//! The baseq3 user interface module (q3_ui), loaded by the engine with
//! `vm_ui 0` as uix86_64.so, ported from code/q3_ui (all of it but four
//! menus nothing brings up; no C is left in the module).
//!
//! Conventions (as rust/q3game's; see rust/PORTING.md for the general rules):
//! - Every C file is one module with the C file's name; every C header is
//!   one module named after it with `_h` (ui_local.h is `ui_local_h`). Each
//!   module starts with `use super::*;`: this file re-exports every module
//!   inside the crate, so the C's global names resolve as they do in C.
//! - A C function with external linkage is `pub unsafe extern "C" fn` with
//!   the C's name and signature; a `static` C function is a private
//!   `unsafe fn`. Nothing is `#[no_mangle]` but dllEntry and vmMain (the
//!   engine dlsyms them; not with feature test-api, with which the lockstep
//!   test links the module), so rustc's dead-code lint sees the rest.
//!   Globals with external linkage are `pub static mut`; a
//!   `static` global is a private `static mut` with the C's name (the
//!   lockstep test finds both by their path in the symbol table).
//! - A variadic function defined here (Com_Printf, ...) is defined with
//!   `q3shared::variadic!` inside a private submodule, and Rust calls it
//!   through the header's `extern "C"` declaration, which stays (with
//!   test-api under a name unique to the crate, `q3ui_Com_Printf`).
//! - The headers shared with qagame and cgame (q_shared.h, bg_public.h) and
//!   bg_misc.c are rust/q3bg's, included by `#[path]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, static_mut_refs)]
#![allow(unused_imports, unused_unsafe, clippy::all)]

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
pub use q3shared::q_shared::{com_sprintf as Com_sprintf, va_ as va};
pub use q3shared::{c, c_dtoi, c_ftoi, VaList};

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
    BIG_INFO_KEY, BIG_INFO_STRING, BIG_INFO_VALUE, ERR_DROP, ERR_FATAL, MAX_INFO_KEY, MAX_INFO_STRING,
    MAX_INFO_VALUE, MAX_QPATH, MAX_TOKEN_CHARS, NUMVERTEXNORMALS,
};
// ui_local.h's #undef / #define of ui_public.h's
pub use ui_local_h::UI_API_VERSION;

// ---- the C files ----
// q3bg's, shared with q3game: what this module leaves unused is q3bg's to judge
module! {
    #[allow(dead_code)]
    #[path = "../../q3bg/bg_misc.rs"]
    bg_misc
}
use bg_misc::*;
module!(ui_main);
use ui_main::*;
// The engine's whole call table, as the C has it; what this build doesn't
// call stays (the native modules become pure Rust in a later step).
module! {
    #[allow(dead_code)]
    ui_syscalls
}
use ui_syscalls::*;
module!(ui_atoms);
use ui_atoms::*;
module!(ui_qmenu);
use ui_qmenu::*;

// ---- C integer division as x86-64 does it ----
module! {
    #[path = "../../q3uishared/c_div.rs"]
    c_div
}
pub use c_div::{c_div, c_rem};
module!(ui_mfield);
use ui_mfield::*;
module!(ui_menu);
use ui_menu::*;
module!(ui_confirm);
use ui_confirm::*;
module!(ui_credits);
use ui_credits::*;
module!(ui_sparena);
use ui_sparena::*;
module!(ui_cdkey);
use ui_cdkey::*;
module!(ui_demo2);
use ui_demo2::*;
module!(ui_cinematics);
use ui_cinematics::*;
module!(ui_ingame);
use ui_ingame::*;
module!(ui_setup);
use ui_setup::*;
module!(ui_connect);
use ui_connect::*;

// ---- libc's qsort, which the C calls: same algorithm, same order of ties ----

extern "C" {
    pub fn qsort(
        base: *mut c_void,
        nmemb: usize,
        size: usize,
        compar: Option<unsafe extern "C" fn(*const c_void, *const c_void) -> c_int>,
    );
}
module!(ui_display);
use ui_display::*;
module!(ui_sound);
use ui_sound::*;
module!(ui_network);
use ui_network::*;
module!(ui_preferences);
use ui_preferences::*;
module!(ui_team);
use ui_team::*;
module!(ui_specifyserver);
use ui_specifyserver::*;
module!(ui_serverinfo);
use ui_serverinfo::*;
module!(ui_mods);
use ui_mods::*;
module!(ui_spskill);
use ui_spskill::*;
module!(ui_removebots);
use ui_removebots::*;
module!(ui_addbots);
use ui_addbots::*;
module!(ui_teamorders);
use ui_teamorders::*;
module!(ui_playersettings);
use ui_playersettings::*;
// not ported: ui_spreset.c, ui_saveconfig.c, ui_loadconfig.c and
// ui_options.c, menus nothing in q3_ui brings up (their ports were deleted
// as dead code)
module!(ui_sppostgame);
use ui_sppostgame::*;
module!(ui_gameinfo);
use ui_gameinfo::*;
module!(ui_playermodel);
use ui_playermodel::*;
module!(ui_splevel);
use ui_splevel::*;
module!(ui_video);
use ui_video::*;
module!(ui_players);
use ui_players::*;
module!(ui_servers2);
use ui_servers2::*;
module!(ui_controls2);
use ui_controls2::*;
module!(ui_startserver);
use ui_startserver::*;

/// What the comparison tests (rust/q3ref-ui) reach by path (feature
/// test-api, which also leaves vmMain and dllEntry unexported).
#[cfg(feature = "test-api")]
pub mod test_api {
    pub use crate::ui_main::vmMain;
    pub use crate::ui_syscalls::dllEntry;
}
