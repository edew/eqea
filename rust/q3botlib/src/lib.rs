//! Quake III Arena's bot library (code/botlib), ported from C file by file,
//! under the C's names. The engine reaches it only through
//! `be_interface::GetBotLibAPI`, which takes the engine's imports as a
//! `BotImport` and gives the botlib as a `BotLib` (botlib.h's import and
//! export tables as Rust traits). The C tables themselves are `c_abi`'s
//! (feature `c-abi`), for the comparisons with id's C botlib. Items the
//! tests and the lockstep hosts call are `pub`, the others `pub(crate)`.
//!
//! Part of the GPL Quake III Arena source port: GNU General Public License,
//! version 2 or later. The C it replaces is Copyright (C) 1999-2005 Id
//! Software, Inc.
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types, static_mut_refs)]
#![allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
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

pub mod ldouble;
#[macro_use]
pub mod shared;
pub mod types;

pub mod l_crc;
pub mod l_libvar;
pub mod l_log;
pub mod l_memory;
pub mod l_script;
pub mod l_precomp;
pub mod l_struct;

pub mod be_aas_main;
pub mod be_aas_file;
pub mod be_aas_bspq3;
pub mod be_aas_entity;
pub mod be_aas_debug;
pub mod be_aas_optimize;
pub mod be_aas_routealt;
pub mod be_aas_sample;
pub mod be_aas_move;
pub mod be_aas_reach;
pub mod be_aas_route;
pub mod be_aas_cluster;
pub mod be_ai_move;
pub mod be_ai_chat;
pub mod be_ai_goal;
pub mod be_ai_weap;
pub mod be_ai_weight;
pub mod be_ai_char;
pub mod be_ai_gen;
pub mod be_ea;
pub mod be_interface;
#[cfg(feature = "c-abi")]
pub mod c_abi;
