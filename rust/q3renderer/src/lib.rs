//! Quake III Arena's renderer front end (code/renderer/tr_*.c), ported from
//! C file by file. Each module replaces one C file; modules reach each
//! other, q3shared (q_shared.c, q_math.c) and q3jpeg (JPEG decoding and
//! encoding) by Rust path. The client reaches the renderer through
//! GetRefAPI's refexport_t/refimport_t tables, and the renderer calls the
//! window (q3sdl's GLimp_*) and CM_ClusterPVS through [`platform::Platform`].
//! q3sdl reaches glConfig, ri, the r_* cvars and R_GetModeInfo by path.
//!
//! # Architecture (settled; read before editing any module)
//!
//! **State.** The C's globals are one [`state::Renderer`] in a `Global`,
//! entered once per engine entry point and passed down as the first
//! parameter, named `r`: `fn R_Foo(r: &mut Renderer, ...)`. Nothing below an
//! entry point calls `state::enter()` again (a second enter panics), and an
//! entry point drops its guard before it calls anything that can come back
//! into the renderer. There is no global accessor handing out the state.
//! Entry points: the [`RefExport`] methods (`tr_init`'s GetRefAPI table) and
//! the console commands (`entry!` in tr_init: `fn() ` that enters and calls
//! `f(r)`).
//!
//! What lives where (`r.` field, C name):
//! - `r.glConfig` glConfig (GLimp_Init fills it through `Platform`);
//!   `r.glState` glState, whose `.gl` is the state the C kept in GL
//!   (`draw::Gl`; draw functions take `&mut Gl`, or `&mut glstate_t`)
//! - `r.tr` tr (`trGlobals_t`): images, shaders, models, skins, lightmaps
//!   (all `Vec`, indexed by `ImageId`, `ShaderId`, `ModelId`, `SkinId`),
//!   `tr.world: Option<Box<world_t>>`, the function tables' arrays, refdef, viewParms
//! - `r.backEnd` backEnd; `r.backEndData` backEndData[0]: draw surfaces,
//!   the frame's entities (also the world and 2D entity slots `ENT_WORLD`,
//!   `ENT_2D`), dlights, polys and their vertices, and the render command
//!   list (`RenderCmd`s); `r.tess` tess
//! - `r.scene`, `r.curve`, `r.noise`, `r.shaders`, `r.shadows`, `r.bsp`,
//!   `r.fonts`, `r.sky`, `r.init`, `r.images`: the file statics and function
//!   statics of tr_scene, tr_curve, tr_noise, tr_shader, tr_shadows, tr_bsp,
//!   tr_font, tr_sky, tr_init, tr_image; each module's `*State` struct,
//!   with a `const fn new()`
//! - not in `Renderer`: the imports `ri()` (a `Slot`, because GLimp, which
//!   the renderer calls while it holds its state, calls them too), the
//!   `Platform` (window), and the r_* cvars, `CvarCell` statics in tr_init
//!   (`r_mode.get().integer()`)
//!
//! **No pointers.** `shader_t`, `image_t`, `model_t`, `skin_t` are
//! owned in `r.tr`'s Vecs and named by index. A world surface is
//! `r.tr.world.surfaces[i]`, an `msurface_t` whose `data` is a [`types::SurfData`]
//! (the face, grid, triangles or flare); BSP nodes, planes and mark surfaces
//! refer to each other by index; a drawn surface is a [`types::SurfRef`]
//! (world surface, poly, MD3 surface of a model/lod, entity). A shader's
//! stages and a model's MD3 lods are `Rc`: clone the `Rc` out of `r.tr` to
//! read them while you change `r`. There is no hunk: what the C put on it
//! (hunk lifetime = until the next map or shutdown) is a field of `r`.
//!
//! **Names the other modules are called by** (settled here; implement these):
//! - `GL_Bind(r, Option<ImageId>)`, `GL_SelectTexture(r, unit)`, `GL_Cull(r, c_int)`,
//!   `GL_TexEnv(r, c_int)`, `GL_State(r, c_ulong)` (tr_backend); draw functions
//!   (draw.rs) take `&Gl`/`&mut Gl` (`&r.glState.gl`) or `&mut glstate_t`
//! - `RB_BeginSurface(r, ShaderId, fogNum)`, `rb_surface(r, SurfRef)`,
//!   `R_AddDrawSurf(r, SurfRef, ShaderId, fogIndex, dlightMap)`,
//!   `R_DecomposeSort(r, sort) -> (entityNum, ShaderId, fogNum, dlighted)`,
//!   `R_RotateForEntity(&trRefEntity_t, &viewParms_t, &mut orientationr_t)`,
//!   `R_TransformDlights(n, &mut [dlight_t], &orientationr_t)`
//! - `R_GetShaderByHandle(r, qhandle_t) -> ShaderId`
//! - `tex_image(level, internal, w, h, &[u8])`; `GL_TextureMode(r, &CStr)`;
//!   `R_GammaCorrect(r, &mut [u8])`; `SaveJPG(&CStr, quality, w, h, &[u8])`
//! - RE_ entry points (called by `Re` in tr_init, each `fn(r: &mut Renderer, ...)`):
//!   `RE_BeginRegistration(r, &mut glconfig_t)`, `RE_RegisterModel/Skin/Shader/
//!   ShaderNoMip(r, &CStr) -> qhandle_t`, `RE_LoadWorldMap(r, &CStr)`,
//!   `R_MarkFragments(r, &[vec3_t], &vec3_t, &mut [vec3_t], &mut [markFragment_t]) -> c_int`,
//!   `R_LerpTag(r, &mut orientation_t, qhandle_t, c_int, c_int, f32, &CStr) -> c_int`,
//!   `R_ModelBounds(r, qhandle_t, &mut vec3_t, &mut vec3_t)`,
//!   `R_LightForPoint(r, &vec3_t, &mut vec3_t, &mut vec3_t, &mut vec3_t) -> c_int`,
//!   `RE_RegisterFont(r, &CStr, c_int, &mut fontInfo_t)`,
//!   `R_RemapShader(r, &CStr, &CStr, Option<&CStr>)`,
//!   `R_GetEntityToken(r, &mut [c_char]) -> qboolean`, `R_inPVS(r, &vec3_t, &vec3_t) -> qboolean`
//! - video: `RB_UploadCinematic(r, handle)` (tr_backend) for a video map in
//!   R_BindAnimatedImage: the client cannot call back into the renderer
//! - `ri!(CM_DrawDebugSurface(&mut |color, points| ...))` takes a closure
//! - `R_GetModeInfo(mode) -> Option<(width, height, aspect)>` (tr_init, pub)
//!
//! **Signatures.** Vectors are `&[f32]`/`&mut [f32]` (a `&vec3_t` coerces;
//! shared.rs has the q_shared.h vector functions), strings `&CStr` in and
//! `CString` out, files `Vec<u8>`, out-parameters returns. `ri_printf!`
//! and `ri_error!` keep the C's format strings (`"%s"` takes
//! `cstr.as_ptr()`); `ri!(Cvar_Set(...))` calls the imports. Console
//! commands are `fn()` with `entry!`.
//!
//! The renderer draws with rust/q3vk (Vulkan): the state the C kept in
//! OpenGL is glState.gl, and each draw hands q3vk its vertices and that
//! state (`draw`). JPEGs are decoded and encoded by rust/q3jpeg.
//!
//! Part of the GPL Quake III Arena source port: GNU General Public License,
//! version 2 or later. The C it replaces is Copyright (C) 1999-2005 Id
//! Software, Inc.
#![forbid(unsafe_code)]
#![deny(unused_must_use)]
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types)]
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
pub mod state;
#[macro_use]
pub(crate) mod shared;
pub mod platform;

pub(crate) mod draw;
pub(crate) mod imagefile;
pub mod scene_stream;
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
pub(crate) mod tr_prewarm;
pub(crate) mod tr_surface;
pub(crate) mod tr_world;

/// tr_main.c's `ri`: the engine's refimport_t (the window code prints and errors through it)
pub use state::ri;
