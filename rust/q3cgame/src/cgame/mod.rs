//! The client game module (cgame), baseq3 or missionpack, ported from
//! code/cgame. Built twice: by `q3cgame` (baseq3) and
//! by `q3cgame-mp` (Team Arena: `cfg(missionpack)`, the C's MISSIONPACK),
//! which both include this directory.
//!
//! Conventions(the same as
//! q3game's):
//! - Every C file is one module with the C file's name; every C header is
//!   one module named after it with `_h` (cg_local.h is `cg_local_h`). Each
//!   module starts with `use super::*;`: this file re-exports every module
//!   (inside the crate; lib.rs exports only the headers' types), so the C's
//!   global names resolve as they do in C.
//! - A C function with external linkage is `pub unsafe extern "C-unwind" fn` with
//!   the C's name and signature; a `static` C function is a private
//!   `unsafe fn`. The C's globals and function statics are fields of one
//!   `CgState` (cg_state.rs), which functions reach through a `Cx`, their
//!   first parameter (`cg.time` is `cx.cg.time`, a cvar `cx.cv.cg_fov`).
//!   Nothing is `#[no_mangle]`: the engine (qcommon's VM_Create) links
//!   the module and takes what it calls by path (dllEntry and vmMain from the crate root), so rustc's
//!   dead-code lint sees the rest.
//! - A C variadic defined here (CG_Printf, ...) is a call-site macro
//!   (cg_printf! ...) that formats with libc's snprintf into the buffer of
//!   a plain function (CG_Printf_fmt ...): no C symbol, so both variants
//!   and the engine link into one executable.
//! - Vectors are raw pointers (`*mut vec_t`), as in C: the macros of
//!   q_shared.h (VectorCopy, DotProduct, ...) are functions on pointers.
//! - bg_misc.c, bg_pmove.c and bg_slidemove.c are the ports in rust/q3bg,
//!   shared with q3game.
//! - Where a native build of the C draws differently from 1.32's
//!   cgame.qvm, the module does what the QVM does: bg_lib.c's rand()
//!   (q3bg's bg_lib.rs), and float arithmetic throughout. q3lcc's double is a
//!   float, so the QVM rounds every operation to float where the C's
//!   double literals and math functions would widen it natively: the port
//!   computes in f32; a constant expression the compiler folds (in long
//!   double: `M_PI * 2 / 360`, `SCREEN_HEIGHT * 0.30`) is one constant,
//!   computed in f64 and narrowed; and sin, cos, atan2, sqrt, floor, ceil
//!   and acos are as the engine's traps compute them (q3shared's
//!   q_math::qvm).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

pub use std::ffi::{
    c_char, c_double, c_float, c_int, c_long, c_schar, c_short, c_uchar, c_uint, c_ulong, c_ushort, c_void,
};
pub use std::ptr::{addr_of, addr_of_mut, null, null_mut};

pub use q3shared::index::{Idx, ListPool};
pub use q3shared::libc::*;
pub use q3shared::modules::{CgameExports, ModuleEntry};
pub use q3shared::q_math::*;
pub use q3shared::q_shared::*;
pub use q3shared::{c, c_dtoi, c_ftoi, Fmt};

// The module's C variadics (cg_main.c's CG_Printf, CG_Error, Com_Printf and
// Com_Error) as call-site macros: the format is formatted with libc's
// snprintf into the C's buffer by the function each names. These
// com_printf! and com_error! are the module's own (q_shared.c and bg_*.c
// call them), and shadow q3shared's (the engine's) in this crate.
macro_rules! cg_printf {
    ($($t:tt)*) => {
        $crate::cgame::cg_main::CG_Printf_fmt(q3shared::qvm_cfmt!($($t)*))
    };
}
macro_rules! cg_error {
    ($($t:tt)*) => {
        $crate::cgame::cg_main::CG_Error_fmt(q3shared::qvm_cfmt!($($t)*))
    };
}
macro_rules! com_printf {
    ($($t:tt)*) => {
        $crate::cgame::cg_main::Com_Printf_fmt(q3shared::qvm_cfmt!($($t)*))
    };
}
macro_rules! com_error {
    ($level:expr, $($t:tt)*) => {
        $crate::cgame::cg_main::Com_Error_fmt($level, q3shared::qvm_cfmt!($($t)*))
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
        $crate::cgame::va_fmt(q3shared::qvm_cfmt!($($t)*))
    };
}

// ---- the headers ----
// shared with qagame: rust/q3bg
#[path = "../../../q3bg/bg_local_h.rs"]
pub mod bg_local_h;
#[path = "../../../q3bg/bg_public_h.rs"]
pub mod bg_public_h;
#[path = "../../../q3bg/q_shared_h.rs"]
pub mod q_shared_h;

pub mod cg_local_h;
// the engine's ABI headers (q_shared.h's types, surfaceflags.h,
// cg_public.h, keycodes.h, tr_types.h): q3types'
pub use q3types::{cg_public_h, keycodes_h, surfaceflags_h, tr_types_h};
#[path = "../../../q3uishared/menudef_h.rs"]
pub mod menudef_h;
#[path = "../../../q3uishared/ui_shared_h.rs"]
pub mod ui_shared_h;

// ui_shared.c (missionpack): rust/q3uishared, shared with q3ui-mp
#[cfg(missionpack)]
#[path = "../../../q3uishared/ui_shared.rs"]
pub mod ui_shared;
#[cfg(missionpack)]
pub use ui_shared::*;

pub use bg_local_h::*;
pub use bg_public_h::*;
pub use cg_local_h::*;
pub use cg_public_h::*;
pub use keycodes_h::*;
pub use menudef_h::*;
pub use q_shared_h::*;
pub use surfaceflags_h::*;
pub use tr_types_h::*;
pub use ui_shared_h::*;

// Names both q3shared and q_shared.h define: the header's, except the
// vector indexes, which are q3shared's usize.
pub use q3shared::q_math::{PITCH, ROLL, YAW};
pub use q3shared::q_shared::Q_COLOR_ESCAPE;
pub use q_shared_h::{
    BIG_INFO_KEY, BIG_INFO_STRING, BIG_INFO_VALUE, ERR_DROP, ERR_FATAL, MAX_INFO_KEY, MAX_INFO_STRING, MAX_INFO_VALUE,
    MAX_QPATH, MAX_TOKEN_CHARS, NUMVERTEXNORMALS,
};

// ---- the QVM's arithmetic: bg_lib.c's rand()/srand(), atof(), atoi() and tan(), acos(),
// q_shared.h's macros and q_math.c as 1.32's cgame.qvm computes them, in
// float. These names shadow libc's, q_shared_h's and q3shared's (the
// engine's) from the glob imports above ----
#[allow(dead_code)]
#[path = "../../../q3bg/bg_lib.rs"]
pub mod bg_lib;
pub use bg_lib::{atof, atoi, rand, srand, tan};
pub use q3shared::q_math::qvm::{
    atan2, cos, sin, vectoangles, AngleDelta, AngleMod, AngleNormalize180, AngleNormalize360, AngleVectors,
    AnglesToAxis, Q_crandom, RotateAroundDirection, RotatePointAroundVector,
};
/// `acos()`: cg_syscalls.asm maps it to the engine's CG_ACOS trap
/// (bg_lib.c's own is compiled out)
pub use q3shared::q_math::Q_acos as acos;

// ---- bg_*.c: the ports in rust/q3bg ----
// q3bg's, shared with q3game: what this module leaves unused is q3bg's to judge
#[allow(dead_code)]
#[path = "../../../q3bg/bg_misc.rs"]
pub mod bg_misc;
pub use bg_misc::*;
// q3bg's, shared with q3game: what this module leaves unused is q3bg's to judge
#[allow(dead_code)]
#[path = "../../../q3bg/bg_pmove.rs"]
pub mod bg_pmove;
pub use bg_pmove::*;
// q3bg's, shared with q3game: what this module leaves unused is q3bg's to judge
#[allow(dead_code)]
#[path = "../../../q3bg/bg_slidemove.rs"]
pub mod bg_slidemove;
pub use bg_slidemove::*;

// ---- the C files ----
pub mod cg_consolecmds;
pub use cg_consolecmds::*;
pub mod cg_draw;
pub use cg_draw::*;
pub mod cg_drawtools;
pub use cg_drawtools::*;
pub mod cg_effects;
pub use cg_effects::*;
pub mod cg_ents;
pub use cg_ents::*;
pub mod cg_event;
pub use cg_event::*;
pub mod cg_info;
pub use cg_info::*;
pub mod cg_localents;
pub use cg_localents::*;
pub mod cg_main;
pub use cg_main::*;
pub mod cg_marks;
pub use cg_marks::*;
#[cfg(missionpack)]
pub mod cg_newdraw;
#[cfg(missionpack)]
pub use cg_newdraw::*;
pub mod cg_players;
pub use cg_players::*;
pub mod cg_playerstate;
pub use cg_playerstate::*;
pub mod cg_predict;
pub use cg_predict::*;
// the old scoreboard: MISSIONPACK draws its own (cg_newdraw.c), so leaves most
// of this unused
#[cfg_attr(missionpack, allow(dead_code))]
pub mod cg_scoreboard;
pub use cg_scoreboard::*;
pub mod cg_servercmds;
pub use cg_servercmds::*;
pub mod cg_snapshot;
pub use cg_snapshot::*;
pub mod cg_state;
pub use cg_state::*;
// The engine's whole call table, as the C has it; what this build doesn't
// call stays (the native modules become pure Rust in a later step).
#[allow(dead_code)]
pub mod cg_syscalls;
pub use cg_syscalls::*;
pub mod cg_view;
pub use cg_view::*;
pub mod cg_weapons;
pub use cg_weapons::*;
