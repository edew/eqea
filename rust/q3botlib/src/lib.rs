//! Quake III Arena's bot library (code/botlib), ported from C file by file,
//! under the C's names. The engine reaches it only through
//! `be_interface::GetBotLibAPI`, which takes the engine's imports as a
//! `BotImport` and gives the botlib as a `BotLib` (botlib.h's import and
//! export tables as safe Rust traits).
//!
//! The memory model (no `unsafe`): l_memory.c's GetMemory/GetClearedMemory
//! blocks are `Vec`/`Box`es owned by whoever owned the pointer; the C's
//! linked lists are `Vec`s (in list order) and its pointers into the AAS
//! world, the AI states and the precompiler are indices (types.rs lists the
//! handle types). All the botlib's state is one [`be_interface::BotLibState`]
//! in one `Global`, entered once by each `BotLib` method and passed down as
//! `&mut` (the narrowest part a function needs, as its last parameter). Leaf
//! utilities with no calls out (libvars, the log, the engine's imports) sit
//! in their own safe statics, so any code can reach them.
//!
//! Part of the GPL Quake III Arena source port: GNU General Public License,
//! version 2 or later. The C it replaces is Copyright (C) 1999-2005 Id
//! Software, Inc.
#![forbid(unsafe_code)]
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types)]
#![allow(clippy::too_many_arguments)]
// The port keeps the C's shape line by line (index loops, late
// initialisation, nested ifs, `-1 *`), and a few rewrites clippy suggests
// would change behaviour: `clamp` panics when min > max and treats NaN
// differently, `!(a < b)` is not `a >= b` for NaN. `LongDouble::add` and
// friends are named after the x87 operations, not the std traits.
#![allow(
    clippy::needless_range_loop,
    clippy::needless_late_init,
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::neg_multiply,
    clippy::manual_clamp,
    clippy::manual_range_contains,
    clippy::neg_cmp_op_on_partial_ord,
    clippy::should_implement_trait
)]

#[macro_use]
extern crate q3shared;

pub(crate) mod ldouble;
#[macro_use]
pub(crate) mod shared;
pub(crate) mod slots;
pub(crate) mod types;

pub(crate) mod l_libvar;
pub(crate) mod l_log;
pub(crate) mod l_precomp;
pub(crate) mod l_script;
pub(crate) mod l_struct;

pub(crate) mod be_aas_bspq3;
pub(crate) mod be_aas_debug;
pub(crate) mod be_aas_entity;
pub(crate) mod be_aas_file;
pub(crate) mod be_aas_main;
pub(crate) mod be_aas_move;
pub(crate) mod be_aas_reach;
pub(crate) mod be_aas_route;
pub(crate) mod be_aas_routealt;
pub(crate) mod be_aas_sample;
pub(crate) mod be_ai_char;
pub(crate) mod be_ai_chat;
pub(crate) mod be_ai_gen;
pub(crate) mod be_ai_goal;
pub(crate) mod be_ai_move;
pub(crate) mod be_ai_weap;
pub(crate) mod be_ai_weight;
pub(crate) mod be_ea;
pub mod be_interface;
