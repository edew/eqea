//! Quake III Arena's renderer front end (code/renderer/tr_*.c), ported from
//! C file by file. Each module replaces one C file; modules reach each
//! other, q3shared (q_shared.c, q_math.c) and q3jpeg (the JPEG encoder
//! SaveJPG uses) by Rust path. The client reaches the renderer through
//! GetRefAPI's refexport_t/refimport_t tables, which stay C-ABI so id's C
//! renderer plugs into the same tests. Items something names by symbol
//! keep their C names and `#[no_mangle]`: GetRefAPI (the client), glConfig,
//! glState, ri, the r_* cvars and R_GetModeInfo (q3sdl's GLimp), and what
//! the tests read.
//!
//! The renderer draws through the qgl* function pointers (OpenGL 1.x),
//! which rust/q3sdl's linux_qgl.rs defines and points at rust/q3vk (GL on
//! Vulkan); this crate only declares them (`platform`). So are the five
//! extension pointers (qglActiveTextureARB, qglClientActiveTextureARB,
//! qglMultiTexCoord2fARB, qglLockArraysEXT, qglUnlockArraysEXT) that
//! tr_init.c defines as tentative (common) definitions: q3sdl defines them
//! too, and in Rust a symbol is defined once. JPEGs are decoded by
//! rust/q3jpeg-dec.
//!
//! Part of the GPL Quake III Arena source port: GNU General Public License,
//! version 2 or later. The C it replaces is Copyright (C) 1999-2005 Id
//! Software, Inc.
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

pub mod types;
#[macro_use]
pub mod shared;
pub mod platform;

pub mod tr_animation;
pub mod tr_backend;
pub mod tr_bsp;
pub mod tr_cmds;
pub mod tr_curve;
pub mod tr_flares;
pub mod tr_font;
pub mod tr_image;
pub mod tr_init;
pub mod tr_light;
pub mod tr_main;
pub mod tr_marks;
pub mod tr_mesh;
pub mod tr_model;
pub mod tr_noise;
pub mod tr_scene;
pub mod tr_shade;
pub mod tr_shade_calc;
pub mod tr_shader;
pub mod tr_shadows;
pub mod tr_sky;
pub mod tr_surface;
pub mod tr_world;
