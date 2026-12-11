//! The game module (qagame), baseq3 or missionpack, ported from code/game
//! one C file at a time. Built twice: by `q3game` (baseq3) and by
//! `q3game-mp` (Team Arena: `cfg(missionpack)`, the C's MISSIONPACK), which
//! both include this directory.
//!
//! Conventions:
//! - Every C file is one module with the C file's name; every C header is
//!   one module named after it with `_h` (g_local.h is `g_local_h`). Each
//!   module starts with `use super::*;`: this file re-exports every module,
//!   so the C's global names resolve as they do in C.
//! - A C function with external linkage is `pub unsafe fn` with the C's
//!   name and signature; a `static` C function is a private `unsafe fn`.
//! - The module's state is g_main's [`g_main::Game`], in one static
//!   (`GAME`) that vmMain borrows; every function that touches it takes it
//!   as its last parameter, `g: &mut Game` (the callbacks in gentity_t
//!   too). What stays outside it: g_entities and g_clients (the engine
//!   reads and writes them where trap_LocateGameData put them, so they
//!   are Shared, used through pointers), g_mem's pool memory (pointed
//!   into from everywhere), and q3bg's bg_itemlist (read-only, shared
//!   with cgame and ui).
//!   Nothing is `#[no_mangle]`: the engine (qcommon's VM_Create) links
//!   the module and takes what it uses by path (dllEntry and vmMain from the crate root), so rustc's
//!   dead-code lint sees the rest.
//! - A C variadic defined here (G_Printf, ...) is a call-site macro
//!   (g_printf! ...) that formats with libc's snprintf into the buffer of
//!   a plain function (G_Printf_fmt ...): no C symbol, so both variants
//!   and the engine link into one executable.
//! - Vectors are raw pointers (`*mut vec_t`), as in C: the macros of
//!   q_shared.h (VectorCopy, DotProduct, ...) are functions on pointers.
//! - The module computes as 1.32's qagame.qvm does, in float: q3lcc's
//!   double is a float, so the QVM rounds every operation to float where
//!   the C's double literals and math functions would widen it natively.
//!   The port computes in f32; a constant expression the compiler folds
//!   (in long double: `Square(KAMIKAZE_DIST * 0.9)`) is one constant,
//!   computed in f64 and narrowed; sin, cos, atan2, sqrt, floor and ceil
//!   are as the engine's traps compute them (q3shared's q_math::qvm); and
//!   rand(), srand(), atof(), atoi() and sscanf() are bg_lib.c's (q3bg's
//!   bg_lib.rs).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

pub use std::ffi::{
    c_char, c_double, c_float, c_int, c_long, c_schar, c_short, c_uchar, c_uint, c_ulong, c_ushort, c_void,
};
pub use std::ptr::{addr_of, addr_of_mut, null, null_mut};

pub use q3shared::global::{Global, Shared};
pub use q3shared::index::Idx;
pub use q3shared::libc::*;
pub use q3shared::modules::{GameExports, GameImports, ModuleEntry, Slot};
pub use q3shared::q_math::*;
pub use q3shared::q_shared::*;
pub use q3shared::{c, c_ftoi, Fmt};

// The module's C variadics (g_main.c's G_Printf, G_Error, G_LogPrintf, Com_Printf
// and Com_Error, g_team.c's PrintMsg, ai_main.c's BotAI_Print and
// BotAI_BotInitialChat) as call-site macros: the format is formatted with
// libc's snprintf into the C's buffer by the function each names. These
// com_printf! and com_error! are the module's own (q_shared.c and bg_*.c
// call them), and shadow q3shared's (the engine's) in this crate.
macro_rules! g_printf {
    ($($t:tt)*) => {
        $crate::game::g_main::G_Printf_fmt(q3shared::qvm_cfmt!($($t)*))
    };
}
macro_rules! g_error {
    ($($t:tt)*) => {
        $crate::game::g_main::G_Error_fmt(q3shared::qvm_cfmt!($($t)*))
    };
}
macro_rules! g_logprintf {
    ($g:expr, $($t:tt)*) => {{
        // G_LogPrintf's vsnprintf into string + 7, sizeof(string) - 7
        let mut __text = [0 as ::std::ffi::c_char; 1024 - 7];
        (q3shared::qvm_cfmt!($($t)*))(__text.as_mut_ptr(), __text.len());
        $crate::game::g_main::G_LogPrintf_fmt(
            &mut |b: *mut ::std::ffi::c_char, n: usize| {
                ::std::ptr::copy_nonoverlapping(__text.as_ptr(), b, n.min(__text.len()));
                $crate::game::strlen(__text.as_ptr()) as ::std::ffi::c_int
            },
            $g,
        )
    }};
}
macro_rules! com_printf {
    ($($t:tt)*) => {
        $crate::game::g_main::Com_Printf_fmt(q3shared::qvm_cfmt!($($t)*))
    };
}
macro_rules! com_error {
    ($level:expr, $($t:tt)*) => {
        $crate::game::g_main::Com_Error_fmt($level, q3shared::qvm_cfmt!($($t)*))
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
        $crate::game::va_fmt(q3shared::qvm_cfmt!($($t)*))
    };
}
macro_rules! print_msg {
    ($ent:expr, $($t:tt)*) => {
        $crate::game::g_team::PrintMsg_fmt($ent, q3shared::qvm_cfmt!($($t)*))
    };
}
macro_rules! botai_print {
    ($type:expr, $($t:tt)*) => {
        $crate::game::ai_main::BotAI_Print_fmt($type, q3shared::qvm_cfmt!($($t)*))
    };
}
/// `BotAI_BotInitialChat(bs, type, var0, ..., NULL)`: the variables as a
/// slice, read up to the NULL
macro_rules! botai_initial_chat {
    ($g:expr, $bs:expr, $type:expr $(, $a:expr)* $(,)?) => {
        $crate::game::ai_main::BotAI_BotInitialChat($bs, $type, &[$($a as *mut ::std::ffi::c_char),*], $g)
    };
}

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
pub use bg_public_h::*;
pub use botlib_h::*;
pub use chars_h::*;
pub use g_local_h::*;
pub use g_public_h::*;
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
    BIG_INFO_KEY, BIG_INFO_STRING, BIG_INFO_VALUE, ERR_DROP, ERR_FATAL, MAX_INFO_KEY, MAX_INFO_STRING, MAX_INFO_VALUE,
    MAX_QPATH, MAX_TOKEN_CHARS, NUMVERTEXNORMALS,
};

// ---- the QVM's libc and arithmetic: bg_lib.c's rand()/srand(),
// atof(), atoi() and sscanf(), q_shared.h's macros and q_math.c as 1.32's
// qagame.qvm computes them, in float (q3lcc's double is a float). These
// names shadow libc's and q3shared's (the engine's) from the glob imports
// above ----
#[allow(dead_code)]
#[path = "../../../q3bg/bg_lib.rs"]
pub mod bg_lib;
pub use bg_lib::{atof, atoi, rand, srand, sscanf};
pub use q3shared::q_math::qvm::{
    atan2, cos, sin, vectoangles, AngleDelta, AngleMod, AngleNormalize180, AngleNormalize360, AngleVectors,
    AnglesToAxis, Q_crandom, RotateAroundDirection, RotatePointAroundVector,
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
pub mod g_active;
pub mod g_arenas;
pub mod g_bot;
pub mod g_main;
pub mod g_mem;
pub mod g_session;
pub mod g_svcmds;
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
