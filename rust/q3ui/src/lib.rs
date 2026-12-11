//! The baseq3 user interface module (q3_ui), linked into quake3 and run
//! with `vm_ui 0` (id's uix86_64.so), ported from code/q3_ui (all of it but four
//! menus nothing brings up; no C is left in the module).
//!
//! Conventions (as rust/q3game's):
//! - Every C file is one module with the C file's name; every C header is
//!   one module named after it with `_h` (ui_local.h is `ui_local_h`). Each
//!   module starts with `use super::*;`: this file re-exports every module
//!   inside the crate, so the C's global names resolve as they do in C.
//! - A C function with external linkage is `pub unsafe extern "C-unwind" fn` with
//!   the C's name and signature; a `static` C function is a private
//!   `unsafe fn`. Nothing is `#[no_mangle]` (the engine links the module
//!   and calls dllEntry and vmMain by path, as the tests do), so rustc's
//!   dead-code lint sees the rest.
//!   The module's state is one `Global<Ui>` (ui_atoms.rs), taken once in
//!   vmMain and passed down; each menu's state is a box on Ui's menu
//!   stack. The C's constant tables are immutable statics with the C's
//!   names (`Table` when they hold pointers).
//! - A C variadic defined here (Com_Printf, Com_Error) is a call-site
//!   macro (com_printf! ...) that formats with libc's snprintf into the
//!   buffer of a plain function (Com_Printf_fmt ...).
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
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, static_mut_refs)]
#![allow(unused_imports, unused_unsafe, clippy::all)]

#[macro_use]
extern crate q3shared;

pub use q3shared::global::Global;
pub use std::ffi::CStr;
pub use std::ffi::{
    c_char, c_double, c_float, c_int, c_long, c_schar, c_short, c_uchar, c_uint, c_ulong, c_ushort, c_void,
};
pub use std::ptr::{addr_of, addr_of_mut, null, null_mut};

/// A constant table holding pointers (to string literals), shareable as an
/// immutable `static`: nothing writes through them
pub struct Table<T>(pub T);
// SAFETY: the tables are never written, and what they point to is static
unsafe impl<T> Sync for Table<T> {}
impl<T> std::ops::Deref for Table<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

pub use q3shared::index::{Idx, ListPool};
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
        $crate::ui_atoms::Com_Printf_fmt(q3shared::qvm_cfmt!($($t)*))
    };
}
macro_rules! com_error {
    ($level:expr, $($t:tt)*) => {
        $crate::ui_atoms::Com_Error_fmt($level, q3shared::qvm_cfmt!($($t)*))
    };
}
// q_shared.c's statics (com_token, va's and Info_ValueForKey's buffers),
// the module's own as in id's .so: COM_Parse, Info_ValueForKey, va_fmt ...
// on them shadow q3shared's (the engine's), and so does this va!.
// q_shared.c's Com_sprintf, formatting as the QVM's bg_lib.c does
// (q3shared's qvm_cfmt!): shadows q3shared's com_sprintf! in this crate
macro_rules! com_sprintf {
    ($dest:expr, $size:expr, $($t:tt)*) => {
        q3shared::q_shared::com_sprintf_fmt($dest, $size, q3shared::qvm_cfmt!($($t)*))
    };
}
q3shared::module_statics!();
macro_rules! va {
    ($($t:tt)*) => {
        $crate::va_fmt(q3shared::qvm_cfmt!($($t)*))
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
#[path = "../../q3uishared/c_div.rs"]
mod c_div;
pub use c_div::{c_div, c_rem};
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

// ---- libc's qsort, which the C calls: same algorithm, same order of ties ----
// (glibc's qsort is qsort_r with no argument; the comparators here take
// what the C's read from globals as the argument)

extern "C-unwind" {
    pub fn qsort_r(
        base: *mut c_void,
        nmemb: usize,
        size: usize,
        compar: Option<unsafe extern "C-unwind" fn(*const c_void, *const c_void, *mut c_void) -> c_int>,
        arg: *mut c_void,
    );
}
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
pub use ui_main::vmMain;
pub use ui_syscalls::dllEntry;
/// How the engine enters the module (q3platform's native_module!)
pub const ENTRY: q3shared::modules::ModuleEntry =
    q3shared::modules::ModuleEntry::Syscalls { dll_entry: dllEntry, vm_main: vmMain };

#[cfg(test)]
mod own_statics_tests {
    use super::*;
    use std::ffi::CStr;

    // q3shared's upward calls (the engine's Com_Printf and Com_Error)
    #[no_mangle]
    extern "C-unwind" fn Com_PrintString(_: *const c_char) {}
    #[no_mangle]
    extern "C-unwind" fn Com_DPrintString(_: *const c_char) {}
    #[no_mangle]
    unsafe extern "C-unwind" fn Com_ErrorString(_: c_int, msg: *const c_char) -> ! {
        panic!("Com_Error: {:?}", CStr::from_ptr(msg))
    }

    /// What the module holds from va!, COM_Parse (com_token) and
    /// Info_ValueForKey survives the engine using the same functions (as it
    /// does inside a syscall), on both of its buffers: the module's copies
    /// are its own, as in id's .so.
    #[test]
    fn module_results_survive_the_engines_use() {
        unsafe {
            let v = va!(c!("%s %d"), c!("module"), 1);
            let mut text = *b"module_token rest\0";
            let mut p = text.as_mut_ptr() as *mut c_char;
            let tok = COM_Parse(&mut p);
            let info = Info_ValueForKey(c!("\\k\\module_value"), c!("k"));
            for _ in 0..2 {
                q3shared::q_shared::va_fmt(q3shared::cfmt!(c!("%s"), c!("engine")));
                let mut e = *b"engine_token\0";
                let mut ep = e.as_mut_ptr() as *mut c_char;
                q3shared::q_shared::COM_Parse(&mut ep);
                q3shared::q_shared::Info_ValueForKey(c!("\\k\\engine_value"), c!("k"));
            }
            assert_eq!(CStr::from_ptr(v), c"module 1");
            assert_eq!(CStr::from_ptr(tok), c"module_token");
            assert_eq!(CStr::from_ptr(info), c"module_value");
            // and the module's next token comes from where it left off
            assert_eq!(CStr::from_ptr(COM_Parse(&mut p)), c"rest");
        }
    }
}
