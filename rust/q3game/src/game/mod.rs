//! The game module (qagame), baseq3 or missionpack, ported from code/game
//! one C file at a time. Built twice: by `q3game` (baseq3) and by
//! `q3game-mp` (Team Arena: `cfg(missionpack)`, the C's MISSIONPACK), which
//! both include this directory.
//!
//! Conventions (the pilot's, q3cgame; README "Plan: safe Rust"):
//! - Every C file is one module with the C file's name; every C header is
//!   one module named after it with `_h` (g_local.h is `g_local_h`). Each
//!   module starts with `use super::*;`: this file re-exports every module,
//!   so the C's global names resolve as they do in C.
//! - Safe Rust (`forbid(unsafe_code)`): a C function is a `pub fn` (a
//!   `static` one private) with the C's name and a safe signature.
//! - The module's state is g_main's [`g_main::Game`], in one static that
//!   each engine entry takes once (`g_main::enter`) and passes down as the
//!   last parameter, `g: &mut Game` (the callbacks in gentity_t too).
//!   g_entities and g_clients are `g.ents` and `g.clients` (heap buffers
//!   the engine holds pointers to, from trap_LocateGameData). An entity is
//!   an [`EntNum`] (its index in g.ents), a client a `usize` in g.clients,
//!   a bot a `usize` slot in g.ai.botstates, an item a `usize` in
//!   bg_itemlist. Strings the C kept as `char *` are `Option<&'static CStr>`
//!   (literals, or g_mem's interned copies).
//!   Nothing is `#[no_mangle]`: the engine (qcommon's VM_Create) links
//!   the module and takes what it uses by path (ENTRY from the crate root),
//!   so rustc's dead-code lint sees the rest.
//! - A C variadic defined here (G_Printf, ...) is a call-site macro
//!   (g_printf! ...) that formats as the QVM does (q3shared's qvm_format!)
//!   and passes the `&CStr` to a plain function (G_Printf ...).
//! - Vectors are `&vec3_t` in, `&mut vec3_t` out.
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
    c_char, c_double, c_float, c_int, c_long, c_schar, c_short, c_uchar, c_uint, c_ulong, c_ushort, c_void, CStr,
    CString,
};

pub use q3shared::index::Idx;
pub use q3shared::modules::{GameExports, GameImports, ModuleEntry, Slot};
pub use q3shared::q_math::*;
pub use q3shared::q_shared::*;
pub use q3shared::{c_dtoi, c_ftoi};

// The module's C variadics (g_main.c's G_Printf, G_Error, G_LogPrintf, Com_Printf
// and Com_Error, g_team.c's PrintMsg, ai_main.c's BotAI_Print and
// BotAI_BotInitialChat) as call-site macros: the first argument is a C string
// literal (`c"..."`), formatted as the QVM formats (q3shared's qvm_format!),
// and passed as a `&CStr` to the function each names. These com_printf! and
// com_error! are the module's own (q_shared.c and bg_*.c call them).
macro_rules! g_printf {
    ($($t:tt)*) => {
        $crate::game::g_main::G_Printf(&q3shared::qvm_format!($($t)*))
    };
}
macro_rules! g_error {
    ($($t:tt)*) => {
        $crate::game::g_main::G_Error(&q3shared::qvm_format!($($t)*))
    };
}
/// `G_LogPrintf(fmt, ...)` as `g_logprintf!(g, c"...", ...)`: the arguments
/// are formatted before `g` is lent to G_LogPrintf
macro_rules! g_logprintf {
    ($g:expr, $($t:tt)*) => {{
        let __text = q3shared::qvm_format!($($t)*);
        $crate::game::g_main::G_LogPrintf(&__text, $g)
    }};
}
macro_rules! com_printf {
    ($($t:tt)*) => {
        $crate::game::g_main::Com_Printf(&q3shared::qvm_format!($($t)*))
    };
}
// Com_sprintf, formatting as the QVM's bg_lib.c does
macro_rules! com_sprintf {
    ($dest:expr, $($t:tt)*) => {
        q3shared::com_sprintf!($dest, $($t)*)
    };
}
macro_rules! va {
    ($($t:tt)*) => {
        q3shared::qvm_format!($($t)*)
    };
}
/// `PrintMsg(ent, fmt, ...)`: `ent` an `Option<EntNum>` (NULL: everyone)
macro_rules! print_msg {
    ($ent:expr, $($t:tt)*) => {
        $crate::game::g_team::PrintMsg($ent, &q3shared::qvm_format!($($t)*))
    };
}
macro_rules! botai_print {
    ($type:expr, $($t:tt)*) => {
        $crate::game::ai_main::BotAI_Print($type, &q3shared::qvm_format!($($t)*))
    };
}
/// A string argument of `botai_initial_chat!`: a `&CStr`, `CString` or
/// fixed char buffer
pub trait AsCStr {
    fn as_cstr(&self) -> ::std::borrow::Cow<'_, ::std::ffi::CStr>;
}
impl AsCStr for ::std::ffi::CStr {
    fn as_cstr(&self) -> ::std::borrow::Cow<'_, ::std::ffi::CStr> {
        ::std::borrow::Cow::Borrowed(self)
    }
}
impl AsCStr for ::std::ffi::CString {
    fn as_cstr(&self) -> ::std::borrow::Cow<'_, ::std::ffi::CStr> {
        ::std::borrow::Cow::Borrowed(self)
    }
}
impl<const N: usize> AsCStr for [::std::ffi::c_char; N] {
    fn as_cstr(&self) -> ::std::borrow::Cow<'_, ::std::ffi::CStr> {
        ::std::borrow::Cow::Owned(cstr(self))
    }
}
impl<T: AsCStr + ?Sized> AsCStr for &mut T {
    fn as_cstr(&self) -> ::std::borrow::Cow<'_, ::std::ffi::CStr> {
        (**self).as_cstr()
    }
}
impl<T: AsCStr + ?Sized> AsCStr for &T {
    fn as_cstr(&self) -> ::std::borrow::Cow<'_, ::std::ffi::CStr> {
        (**self).as_cstr()
    }
}
/// `BotAI_BotInitialChat(bs, type, var0, ..., NULL)`: `bs` the bot's slot,
/// the variables (each a `&CStr`, `CString` or char buffer) as a slice
macro_rules! botai_initial_chat {
    ($g:expr, $bs:expr, $type:expr $(, $a:expr)* $(,)?) => {{
        let bs = $bs;
        let type_ = $type;
        botai_initial_chat_rec!($g, bs, type_; []; $($a),*)
    }};
}
/// `botai_initial_chat!`'s arguments, each held in a local (so a temporary
/// `CString` outlives the call) as a `Cow<CStr>`
macro_rules! botai_initial_chat_rec {
    ($g:expr, $bs:ident, $type:ident; [$($done:ident),*]; ) => {
        $crate::game::ai_main::BotAI_BotInitialChat($bs, $type, &[$(&*$done),*], $g)
    };
    ($g:expr, $bs:ident, $type:ident; [$($done:ident),*]; $a:expr $(, $rest:expr)*) => {{
        let held = &$a;
        let c = $crate::game::AsCStr::as_cstr(held);
        botai_initial_chat_rec!($g, $bs, $type; [$($done,)* c]; $($rest),*)
    }};
}

// shared with cgame and ui: rust/q3bg
pub use q3bg::bg_local_h;
pub use q3bg::bg_public_h;
pub use q3bg::q_shared_h;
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
pub use q_shared_h::{
    BIG_INFO_KEY, BIG_INFO_STRING, BIG_INFO_VALUE, ERR_DROP, ERR_FATAL, MAX_INFO_KEY, MAX_INFO_STRING, MAX_INFO_VALUE,
    MAX_QPATH, MAX_TOKEN_CHARS, NUMVERTEXNORMALS,
};

// ---- the QVM's libc and arithmetic: bg_lib.c's rand()/srand(),
// atof(), atoi() and sscanf(), q_shared.h's macros and q_math.c as 1.32's
// qagame.qvm computes them, in float (q3lcc's double is a float). These
// names shadow libc's and q3shared's (the engine's) from the glob imports
// above ----
pub use q3bg::bg_lib;
q3bg::module_rand!();
pub use bg_lib::{atof, atoi, sscanf, ScanArg};
pub use q3shared::q_math::qvm::{
    atan2, cos, sin, vectoangles, AngleDelta, AngleMod, AngleNormalize180, AngleNormalize360, AngleVectors,
    AnglesToAxis, Q_crandom, RotateAroundDirection, RotatePointAroundVector,
};

// ---- bg_*.c: the ports in rust/q3bg ----
pub use q3bg::bg_misc;
pub use bg_misc::*;
pub use q3bg::bg_pmove;
pub use bg_pmove::*;
pub use q3bg::bg_slidemove;
pub use bg_slidemove::*;

// ---- the C files ----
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
