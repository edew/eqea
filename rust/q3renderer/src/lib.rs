//! Quake III Arena's renderer front end (code/renderer/tr_*.c), ported from
//! C file by file. Each module replaces one C file; modules reach each
//! other, q3shared (q_shared.c, q_math.c) and q3jpeg (JPEG decoding and
//! encoding) by Rust path. The client reaches the renderer through
//! GetRefAPI's refexport_t/refimport_t tables, and the renderer calls the
//! window (q3sdl's GLimp_*) and CM_ClusterPVS through [`platform::Platform`].
//! q3sdl reaches glConfig, ri, the r_* cvars and R_GetModeInfo by path.
//!
//! The C's globals (`tr`, `backEnd`, `tess`, each file's statics) are one
//! [`tr_main::Renderer`] in [`tr_main::R`]: the entry points (GetRefAPI's
//! table and the commands) take it once and pass `&mut Renderer` down.
//!
//! The renderer draws with rust/q3vk (Vulkan): the state the C kept in
//! OpenGL is glState.gl, and each draw hands q3vk its vertices and that
//! state (`draw`). JPEGs are decoded and encoded by rust/q3jpeg.
//!
//! Part of the GPL Quake III Arena source port: GNU General Public License,
//! version 2 or later. The C it replaces is Copyright (C) 1999-2005 Id
//! Software, Inc.
#![deny(unused_must_use)]
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types, static_mut_refs)]
#![allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
// The port keeps the C's shape line by line (index loops, late
// initialisation, nested ifs, `-1 *`), and a few rewrites clippy suggests
// would change behaviour: `clamp` panics when min > max and treats NaN
// differently, `!(a < b)` is not `a >= b` for NaN.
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
    clippy::assign_op_pattern,
    clippy::precedence
)]

#[macro_use]
extern crate q3shared;

pub(crate) mod types;
#[macro_use]
pub(crate) mod shared;
pub mod platform;

pub(crate) mod draw;
pub(crate) mod imagefile;
pub(crate) mod tr_backend;
pub(crate) mod tr_bsp;
pub(crate) mod tr_cmds;
pub(crate) mod tr_curve;
pub(crate) mod tr_font;
pub(crate) mod tr_image;
pub mod tr_init;
pub(crate) mod tr_light;
pub(crate) mod tr_main;
pub(crate) mod tr_marks;
pub(crate) mod tr_mesh;
pub(crate) mod tr_model;
pub(crate) mod tr_noise;
pub(crate) mod tr_scene;
pub(crate) mod tr_shade;
pub(crate) mod tr_shade_calc;
pub(crate) mod tr_shader;
pub(crate) mod tr_shadows;
pub(crate) mod tr_sky;
pub(crate) mod tr_surface;
pub(crate) mod tr_world;

/// tr_main.c's `ri`: the engine's refimport_t (q3sdl prints and errors through it)
pub use tr_main::{ri, rim, RiRaw};
