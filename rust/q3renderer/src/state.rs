//! The renderer's state: what the C kept in globals (`tr`, `backEnd`,
//! `backEndData`, `tess`, `glConfig`, `glState` and every file's statics),
//! one [`Renderer`] in one [`Global`]. See lib.rs for how it is used.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::types::*;
use q3shared::global::{Entered, Global};
use q3shared::modules::{RefImport, Slot};

#[derive(Clone)]
pub struct Renderer {
    /// tr_init.c's `glConfig`: GLimp_Init fills it in
    /// ([`Platform::glimp_init`](crate::platform::Platform)); the client gets a copy at BeginRegistration
    pub glConfig: glconfig_t,
    /// tr_init.c's `glState`, with the state the C kept in GL (`glState.gl`)
    pub glState: glstate_t,
    /// tr_main.c's `tr`
    pub tr: trGlobals_t,
    /// tr_backend.c's `backEnd`
    pub backEnd: backEndState_t,
    /// the frame's entities, dlights, polys, draw surfaces and render
    /// commands (the C's `backEndData[0]`: no SMP, so no `[1]`). R_Init
    /// sizes its Vecs.
    pub backEndData: backEndData_t,
    /// tr_shade.c's `shaderCommands_t tess`: the surface being built
    pub tess: shaderCommands_t,
    pub(crate) scene: crate::tr_scene::SceneState,
    pub(crate) curve: crate::tr_curve::CurveScratch,
    pub(crate) noise: crate::tr_noise::Noise,
    pub(crate) shaders: crate::tr_shader::ShaderState,
    pub(crate) shadows: crate::tr_shadows::ShadowState,
    pub(crate) fonts: crate::tr_font::Fonts,
    pub(crate) sky: crate::tr_sky::SkyState,
    pub(crate) init: crate::tr_init::InitState,
    pub(crate) images: crate::tr_image::ImageState,
    pub(crate) stream: crate::scene_stream::StreamState,
    /// the last frame a replay catching up did not draw (see [`Lookbehind`])
    pub(crate) lookbehind: Lookbehind,
}

/// A replay catching up to the time it goes live at draws nothing, but a
/// picture asked for there is the picture of the frame before (the
/// `screenshot` command runs before its frame is drawn), so the last frame
/// skipped is kept: its commands and the scene data they name. Not part of
/// a copy of the engine (the copy of a renderer has none).
pub(crate) struct Lookbehind {
    pub(crate) last: Option<Box<(backEndData_t, Vec<RenderCmd>)>>,
    /// the 2D clock each time the skipped frame would have read it
    pub(crate) times: Vec<i32>,
    /// the kept frame is being drawn: it reads the clock from `times`, not from the engine
    pub(crate) drawing: bool,
}

impl Lookbehind {
    pub(crate) const fn new() -> Self {
        Lookbehind { last: None, times: Vec::new(), drawing: false }
    }
}

impl Clone for Lookbehind {
    fn clone(&self) -> Self {
        Lookbehind::new()
    }
}

impl Renderer {
    const fn new() -> Self {
        Renderer {
            glConfig: q3zero::zeroed(),
            glState: glstate_t::new(),
            tr: trGlobals_t::new(),
            backEnd: q3zero::zeroed(),
            backEndData: backEndData_t::new(),
            tess: q3zero::zeroed(),
            scene: crate::tr_scene::SceneState::new(),
            curve: crate::tr_curve::CurveScratch::new(),
            noise: crate::tr_noise::Noise::new(),
            shaders: crate::tr_shader::ShaderState::new(),
            shadows: crate::tr_shadows::ShadowState::new(),
            fonts: crate::tr_font::Fonts::new(),
            sky: crate::tr_sky::SkyState::new(),
            init: crate::tr_init::InitState::new(),
            images: crate::tr_image::ImageState::new(),
            stream: crate::scene_stream::StreamState::new(),
            lookbehind: Lookbehind::new(),
        }
    }

    /// The entity `e` names (the C's `trRefEntity_t *`)
    #[inline]
    pub fn ent(&self, e: EntIdx) -> &trRefEntity_t {
        &self.backEndData.entities[e]
    }

    /// [`Renderer::ent`], mutably
    #[inline]
    pub fn ent_mut(&mut self, e: EntIdx) -> &mut trRefEntity_t {
        &mut self.backEndData.entities[e]
    }
}

/// The renderer (see [`Renderer`]).
q3shared::global!(static R: Renderer = Renderer::new(););

/// Takes the renderer: at each entry point (the [`RefExport`] methods, the
/// console commands) once, and never again below it. A second `enter` while
/// the first guard is live panics: drop the guard before calling anything
/// that comes back into the renderer.
#[track_caller]
pub fn enter() -> Entered<'static, Renderer> {
    R.enter()
}

/// The engine's functions (GetRefAPI's import table), set by GetRefAPI. Not
/// in [`Renderer`]: the window code (GLimp_*), which the renderer calls
/// while it holds the state, calls them too.
static RI: Slot<dyn RefImport> = Slot::new();

/// tr_main.c's `ri`: the engine functions the client gave GetRefAPI
#[inline]
pub fn ri() -> &'static dyn RefImport {
    RI.get()
}

pub(crate) fn set_ri(rimp: &'static &'static dyn RefImport) {
    RI.set(rimp);
}
