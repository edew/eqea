//! q3vk: the wgpu backend (on Vulkan) for the Quake III Arena renderer.
//!
//! The renderer keeps the fixed-function state the C kept in GL and hands
//! each draw its vertices, indexes and that state in wgpu's terms
//! ([`draw`] with a [`Draw`], whose enums are wgpu's); textures are named, as GL
//! named them, and made with [`tex_image`] and the like. [`clear`], [`read`]
//! and [`finish`] are glClear, glReadPixels and glFinish. The platform layer
//! (rust/q3sdl) calls [`qvk_init`] with its window (a [`Window`]), sets the
//! gamma ramp with [`qvk_set_gamma`], and calls [`qvk_swap_buffers`] at the
//! end of each frame.
//!
//! Safe Rust only: wgpu owns the GPU, and the window comes through
//! raw-window-handle's safe traits.
//!
//! Part of the GPL Quake III Arena source port.
//! Licensed under the GNU General Public License, version 2 or later.
#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_int;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

mod device;

use device::{DrawState, Level, Push, Texture, Vk, FLAG_CLAMP0_S, FLAG_CLIP};

/// The window the frame is shown in: what wgpu makes a surface from, and
/// its size. q3sdl's winit window is one.
pub trait Window:
    raw_window_handle::HasWindowHandle + raw_window_handle::HasDisplayHandle + Send + Sync + 'static
{
    /// The window's size in pixels
    fn inner_size(&self) -> (u32, u32);
}

/// What the window system gives the backend.
pub struct Init {
    /// Console print; the string ends in a newline.
    pub print: fn(&str),
    /// The window to show frames in, which outlives the device (q3vk drops
    /// its surface with it). None: no window, the frame is shown to a
    /// texture (tests).
    pub window: Option<Arc<dyn Window>>,
    /// The size the renderer draws at.
    pub width: c_int,
    pub height: c_int,
    /// Khronos validation: 0 off, 1 on, anything else on in debug builds.
    pub validation: c_int,
    pub swap_interval: c_int,
}

/// The device and the textures, made by [`qvk_init`]. The renderer is
/// single-threaded (there is no SMP renderer), so the backend
/// lives in the renderer thread's own storage.
struct Backend {
    vk: Vk,
    textures: HashMap<u32, Texture>,
}

thread_local! {
    static GLOBAL: RefCell<Option<Backend>> = const { RefCell::new(None) };
}

/// `f` on the backend; None before [`qvk_init`] and after [`qvk_shutdown`]
fn with_vk<R>(f: impl FnOnce(&mut Backend) -> R) -> Option<R> {
    GLOBAL.with(|c| c.borrow_mut().as_mut().map(f))
}

fn install(vk: Vk) {
    uninstall();
    GLOBAL.with(|c| *c.borrow_mut() = Some(Backend { vk, textures: HashMap::new() }));
}

fn uninstall() {
    let old = GLOBAL.with(|c| c.borrow_mut().take());
    drop(old);
}

static PRINT: Mutex<Option<fn(&str)>> = Mutex::new(None);
static VALIDATION_ERRORS: AtomicU32 = AtomicU32::new(0);
static LAYER_MISSING: AtomicBool = AtomicBool::new(false);

pub(crate) fn log(s: &str) {
    let f = *PRINT.lock().unwrap_or_else(|e| e.into_inner());
    match f {
        Some(f) => f(&s.replace('\0', " ")),
        None => eprint!("{s}"),
    }
}

pub(crate) fn count_validation_error() {
    VALIDATION_ERRORS.fetch_add(1, Ordering::Relaxed);
}

/// Whether Khronos validation was asked for and its layer is not installed
pub(crate) fn validation_layer_missing() -> bool {
    LAYER_MISSING.load(Ordering::Relaxed)
}

/// wgpu-hal reports the Vulkan validation layer's messages through `log`;
/// this is where they reach the console, as `VK VALIDATION ERROR` and `VK
/// validation warning` lines, which the harness counts.
struct Logger;

impl log::Log for Logger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.target().starts_with("wgpu_hal")
    }

    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        match r.level() {
            log::Level::Error => {
                count_validation_error();
                log(&format!("VK VALIDATION ERROR: {}\n", r.args()));
            }
            log::Level::Warn => log(&format!("VK validation warning: {}\n", r.args())),
            log::Level::Debug => {
                if r.args().to_string().contains("unable to find layer") {
                    LAYER_MISSING.store(true, Ordering::Relaxed);
                }
            }
            _ => {}
        }
    }

    fn flush(&self) {}
}

pub(crate) fn init_logger(print: fn(&str)) {
    *PRINT.lock().unwrap_or_else(|e| e.into_inner()) = Some(print);
    LAYER_MISSING.store(false, Ordering::Relaxed);
    // set_logger fails when it has been set: it is ours, for the process
    let _ = log::set_logger(&Logger);
    log::set_max_level(log::LevelFilter::Debug);
}

/// Bring up Vulkan for the window. Returns nonzero on success.
pub fn qvk_init(init: &Init) -> c_int {
    init_logger(init.print);
    match device::Vk::new(init) {
        Ok(v) => {
            install(v);
            1
        }
        Err(e) => {
            log(&format!("q3vk: {e}\n"));
            0
        }
    }
}

/// Tear everything down; the window may be destroyed afterwards.
pub fn qvk_shutdown() {
    uninstall();
    let n = VALIDATION_ERRORS.load(Ordering::Relaxed);
    log(&format!("q3vk: shut down, validation failures: {n}\n"));
}

/// Finish the frame drawn since the last call: it is submitted now and
/// reaches the window at the next call, so it draws while the next frame is
/// built.
pub fn qvk_swap_buffers() {
    with_vk(|g| g.vk.swap());
}

pub fn qvk_set_swap_interval(interval: c_int) {
    with_vk(|g| g.vk.set_swap_interval(interval));
}

/// GLimp_SetGamma: the 256-entry ramps each colour channel goes through
/// when a frame is shown, as a display's hardware gamma ramp. Read-backs
/// (glReadPixels) see the frame before the ramp. Nothing happens before
/// [`qvk_init`].
pub fn qvk_set_gamma(red: &[u8; 256], green: &[u8; 256], blue: &[u8; 256]) {
    with_vk(|g| g.vk.set_gamma(red, green, blue));
}

pub use device::{PipeKey, ReadKind, StencilKey, Vertex};
/// The draw state is wgpu's: these are the types the renderer states it in
pub use wgpu::{BlendFactor, CompareFunction, Face, FilterMode, MipmapFilterMode, StencilOperation};

/// A viewport, as wgpu's set_viewport takes it: from the frame's top left,
/// in pixels, and a depth range.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Viewport {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub min_depth: f32,
    pub max_depth: f32,
}

/// A scissor rectangle, as wgpu's set_scissor_rect takes it: from the
/// frame's top left, in pixels.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// The texture units a draw has
pub const TEXTURE_UNITS: i32 = 2;

/// How a unit's texture combines with the colour before it (glTexEnv's
/// GL_TEXTURE_ENV_MODE)
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TexEnv {
    Modulate = 0,
    Replace = 1,
    Decal = 2,
    Add = 3,
}

/// A texture unit that is on: the texture bound to it and its TexEnv. A
/// texture with no level 0 turns the unit off, as an incomplete texture
/// does in GL.
#[derive(Clone, Copy)]
pub struct TexUnit {
    pub name: u32,
    pub env: TexEnv,
}

/// Everything a draw needs besides its vertices
#[derive(Clone, Copy)]
pub struct Draw {
    pub key: PipeKey,
    /// projection * modelview, column-major
    pub mvp: [f32; 16],
    /// in object space: points with p . plane < 0 are clipped
    pub clip_plane: Option<[f32; 4]>,
    pub alpha_func: Option<CompareFunction>,
    pub alpha_ref: f32,
    pub viewport: Viewport,
    pub scissor: Rect,
    /// glPolygonOffset's factor and units, when key.depth_bias
    pub depth_bias: (f32, f32),
    pub stencil_ref: u32,
    pub stencil_compare_mask: u32,
    pub stencil_write_mask: u32,
    /// glLineWidth: wgpu's lines are one pixel wide, so wider ones are drawn
    /// as quads
    pub line_width: f32,
    pub units: [Option<TexUnit>; 2],
}

/// Make the pipeline a [`draw`] in state `d` needs now, so the first such
/// draw in the game does not wait for the driver to compile it
pub fn prepare(d: &Draw) {
    with_vk(|g| {
        let st = DrawState {
            key: d.key,
            push: Push::default(),
            viewport: d.viewport,
            scissor: d.scissor,
            depth_bias: d.depth_bias,
            stencil_ref: d.stencil_ref,
            stencil_compare_mask: d.stencil_compare_mask,
            stencil_write_mask: d.stencil_write_mask,
            line_width: d.line_width,
            textures: [None; 2],
        };
        g.vk.prepare(&st);
    });
}

/// Draw `idx` (a triangle list, or a line list if `d.key.lines`) into
/// `verts`.
pub fn draw(d: &Draw, verts: &[Vertex], idx: &[u32]) {
    with_vk(|g| {
        let mut push = Push { mvp: d.mvp, ..Default::default() };
        if let Some(p) = d.clip_plane {
            push.flags |= FLAG_CLIP;
            push.clip_plane = p;
        }
        let mut textures = [None; 2];
        for (u, unit) in d.units.iter().enumerate() {
            let Some(unit) = unit else { continue };
            let Some(t) = g.textures.get(&unit.name) else { continue };
            if t.dimensions().is_none() {
                continue;
            }
            let mut bits = 1 | ((unit.env as u32) << 1);
            if !t.has_alpha {
                bits |= 8;
            }
            push.flags |= bits << (u * 4);
            if t.clamp_s {
                push.flags |= FLAG_CLAMP0_S << (u * 2);
            }
            if t.clamp_t {
                push.flags |= (FLAG_CLAMP0_S << 1) << (u * 2);
            }
            textures[u] = Some(unit.name);
        }
        // the shader's comparisons are wgpu's in order, from Never = 0; 8 is none
        push.alpha_func = d.alpha_func.map_or(8, |f| f as u32 - 1);
        push.alpha_ref = d.alpha_ref;
        let st = DrawState {
            key: d.key,
            push,
            viewport: d.viewport,
            scissor: d.scissor,
            depth_bias: d.depth_bias,
            stencil_ref: d.stencil_ref,
            stencil_compare_mask: d.stencil_compare_mask,
            stencil_write_mask: d.stencil_write_mask,
            line_width: d.line_width,
            textures,
        };
        g.vk.draw(&st, verts, idx, &mut g.textures);
    });
}

/// Clear `rect` (from the top left) of the colour, depth and stencil
/// buffers that have a value.
pub fn clear(rect: Rect, color: Option<[f32; 4]>, depth: Option<f32>, stencil: Option<u32>) {
    with_vk(|g| g.vk.clear(rect, color, depth, stencil));
}

/// The w by h pixels at x, y (from the top left) of the frame being
/// drawn, top row first: RGBA8 colour or u8 stencil. Empty
/// before [`qvk_init`].
pub fn read(x: u32, y: u32, w: u32, h: u32, kind: ReadKind) -> Vec<u8> {
    with_vk(|g| g.vk.read(x, y, w, h, kind)).unwrap_or_default()
}

/// glFinish: wait for the draws so far
pub fn finish() {
    with_vk(|g| g.vk.flush_and_wait());
}

/// The GPU's name; None before [`qvk_init`]
pub fn device_name() -> Option<String> {
    with_vk(|g| g.vk.device_name())
}

// ---- textures, by name -------------------------------------------------------

/// The texture named `name`, made if there is none.
fn texture(g: &mut Backend, name: u32) -> &mut Texture {
    g.textures.entry(name).or_insert_with(Texture::new)
}

/// glTexImage2D of an RGBA8 level (`rgba` holds width * height * 4 bytes).
/// Level 0 also says whether the texture's alpha is used: without it,
/// sampling reads alpha as 1, as GL does for an RGB internal format.
pub fn tex_image(name: u32, level: u32, width: u32, height: u32, rgba: &[u8], has_alpha: bool) {
    with_vk(|g| {
        if width == 0 || height == 0 {
            return;
        }
        let t = texture(g, name);
        if level == 0 {
            t.has_alpha = has_alpha;
        }
        t.set_level(level as usize, Level { width, height, rgba: rgba[..(width * height * 4) as usize].to_vec() });
    });
}

/// glTexSubImage2D of level 0, from RGBA8.
pub fn tex_sub_image(name: u32, x: i32, y: i32, width: u32, height: u32, rgba: &[u8]) {
    with_vk(|g| {
        if width == 0 || height == 0 {
            return;
        }
        if let Some(t) = g.textures.get_mut(&name) {
            t.sub_image(x, y, Level { width, height, rgba: rgba[..(width * height * 4) as usize].to_vec() });
        }
    });
}

/// GL_TEXTURE_MIN_FILTER (min, and mip: None without mipmapping) and
/// GL_TEXTURE_MAG_FILTER.
pub fn tex_filter(name: u32, min: FilterMode, mip: Option<MipmapFilterMode>, mag: FilterMode) {
    with_vk(|g| {
        let s = &mut texture(g, name).sampler;
        (s.min, s.mip, s.mag) = (min, mip, mag);
    });
}

/// How a texture's coordinates wrap, in s and t alike.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Wrap {
    Repeat,
    /// GL_CLAMP: the shader clamps the coordinate to 0..1 and the sampler
    /// blends with the border colour, as GL 1.x does
    Clamp,
}

pub fn tex_wrap(name: u32, wrap: Wrap) {
    with_vk(|g| {
        let t = texture(g, name);
        let clamp = wrap == Wrap::Clamp;
        (t.sampler.clamp, t.clamp_s, t.clamp_t) = (clamp, clamp, clamp);
    });
}

/// GL_TEXTURE_BORDER_COLOR: Vulkan has fixed border colours, opaque white
/// or transparent black.
pub fn tex_border_white(name: u32, white: bool) {
    with_vk(|g| texture(g, name).sampler.border_white = white);
}

/// glDeleteTextures of one texture
pub fn delete_texture(name: u32) {
    // wgpu frees the image when the last draw recorded with it is done
    with_vk(|g| g.textures.remove(&name));
}

/// GL_MAX_TEXTURE_SIZE; 0 before qvk_init
pub fn max_texture_size() -> u32 {
    with_vk(|g| g.vk.max_texture_size()).unwrap_or(0)
}
