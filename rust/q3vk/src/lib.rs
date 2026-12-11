//! q3vk: the Vulkan backend for the Quake III Arena renderer.
//!
//! The renderer keeps the fixed-function state the C kept in GL and hands
//! each draw its vertices, indexes and that state in Vulkan's terms
//! ([`draw`] with a [`Draw`]); textures are named, as GL named them, and
//! made with [`tex_image`] and the like. [`clear`], [`read`] and
//! [`finish`] are glClear, glReadPixels and glFinish. The platform layer
//! (rust/q3sdl) calls [`qvk_init`] once it has a window, sets the gamma
//! ramp with [`qvk_set_gamma`], and calls [`qvk_swap_buffers`] at the end
//! of each frame.
//!
//! Part of the GPL Quake III Arena source port.
//! Licensed under the GNU General Public License, version 2 or later.

use std::cell::UnsafeCell;
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CString};
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

mod device;

use device::{DrawState, Level, Push, Texture, Vk, FLAG_CLAMP0_S, FLAG_CLIP, FLAG_ZHALF};

/// What the window system gives the backend. Mirrors qvk_init_t in qvk.h.
#[repr(C)]
pub struct Init {
    /// Console print; the string ends in a newline.
    pub print: extern "C-unwind" fn(*const c_char),
    /// Create a VkSurfaceKHR for the window on the given VkInstance; returns
    /// nonzero on success.
    pub create_surface: extern "C-unwind" fn(instance: u64, surface: *mut u64) -> c_int,
    /// Instance extensions the window system needs for its surface.
    pub instance_extensions: *const *const c_char,
    pub num_instance_extensions: u32,
    /// The size the renderer draws at.
    pub width: c_int,
    pub height: c_int,
    /// Khronos validation: 0 off, 1 on, anything else on in debug builds.
    pub validation: c_int,
    pub swap_interval: c_int,
}

/// The device and the textures, made by [`qvk_init`]. The renderer is
/// single-threaded (the SDL3 build has no SMP renderer), so this is touched
/// only from its thread.
struct Backend {
    vk: Vk,
    textures: HashMap<u32, Texture>,
}

struct Global(UnsafeCell<Option<Backend>>);
// SAFETY: only the renderer's thread touches the backend.
unsafe impl Sync for Global {}
static GLOBAL: Global = Global(UnsafeCell::new(None));

/// `$body` with the backend as `$g`; nothing before [`qvk_init`] and after
/// [`qvk_shutdown`]
macro_rules! with_vk {
    ($g:ident => $body:expr) => {
        #[allow(unused_unsafe)]
        unsafe {
            if let Some($g) = (*GLOBAL.0.get()).as_mut() {
                $body
            }
        }
    };
}

fn install(vk: Vk) {
    unsafe {
        uninstall();
        *GLOBAL.0.get() = Some(Backend { vk, textures: HashMap::new() });
    }
}

unsafe fn uninstall() {
    if let Some(mut g) = (*GLOBAL.0.get()).take() {
        g.vk.destroy(&mut g.textures);
    }
}

static PRINT: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static VALIDATION_ERRORS: AtomicU32 = AtomicU32::new(0);

pub(crate) fn log(s: &str) {
    let p = PRINT.load(Ordering::Relaxed);
    if p.is_null() {
        eprint!("{s}");
        return;
    }
    let f: extern "C-unwind" fn(*const c_char) = unsafe { std::mem::transmute(p) };
    let c = CString::new(s.replace('\0', " ")).unwrap();
    f(c.as_ptr());
}

pub(crate) fn count_validation_error() {
    VALIDATION_ERRORS.fetch_add(1, Ordering::Relaxed);
}

/// Bring up Vulkan for the window. Returns nonzero on success.
///
/// # Safety
/// `init` must point to a valid [`Init`] whose extension array holds
/// `num_instance_extensions` NUL-terminated strings.
pub unsafe fn qvk_init(init: *const Init) -> c_int {
    let init = &*init;
    PRINT.store(init.print as *mut c_void, Ordering::Relaxed);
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
    unsafe { uninstall() };
    let n = VALIDATION_ERRORS.load(Ordering::Relaxed);
    log(&format!("q3vk: shut down, validation failures: {n}\n"));
}

/// Finish the frame drawn since the last call: it is submitted now and
/// reaches the window at the next call, so it draws while the next frame is
/// built.
pub fn qvk_swap_buffers() {
    with_vk!(g => g.vk.swap());
}

pub fn qvk_set_swap_interval(interval: c_int) {
    with_vk!(g => g.vk.set_swap_interval(interval));
}

/// GLimp_SetGamma: the 256-entry ramps each colour channel goes through
/// when a frame is shown, as a display's hardware gamma ramp. Read-backs
/// (glReadPixels) see the frame before the ramp. Nothing happens before
/// [`qvk_init`].
///
/// # Safety
/// Each pointer must point to 256 bytes.
pub unsafe fn qvk_set_gamma(red: *const u8, green: *const u8, blue: *const u8) {
    let ramp = |p: *const u8| &*(p as *const [u8; 256]);
    with_vk!(g => g.vk.set_gamma(ramp(red), ramp(green), ramp(blue)));
}

/// ash's Vulkan types, which the draw state is made of
pub use ash::vk;
pub use device::{PipeKey, ReadKind, StencilKey, Vertex};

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
    pub alpha_func: Option<vk::CompareOp>,
    pub alpha_ref: f32,
    pub viewport: vk::Viewport,
    pub scissor: vk::Rect2D,
    /// glPolygonOffset's factor and units, when key.depth_bias
    pub depth_bias: (f32, f32),
    pub stencil_ref: u32,
    pub stencil_compare_mask: u32,
    pub stencil_write_mask: u32,
    pub line_width: f32,
    pub units: [Option<TexUnit>; 2],
}

/// Draw `idx` (a triangle list, or a line list if `d.key.lines`) into
/// `verts`.
pub fn draw(d: &Draw, verts: &[Vertex], idx: &[u32]) {
    with_vk!(g => {
        let mut push = Push { mvp: d.mvp, ..Default::default() };
        if let Some(p) = d.clip_plane {
            push.flags |= FLAG_CLIP;
            push.clip_plane = p;
        }
        if !g.vk.depth_clip_control {
            push.flags |= FLAG_ZHALF;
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
        // CompareOp's values are GL's comparisons' order; 8 is none
        push.alpha_func = d.alpha_func.map_or(8, |f| f.as_raw() as u32);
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
pub fn clear(rect: vk::Rect2D, color: Option<[f32; 4]>, depth: Option<f32>, stencil: Option<u32>) {
    with_vk!(g => g.vk.clear(rect, color, depth, stencil));
}

/// The w by h pixels at x, y (from the top left) of the frame being
/// drawn, top row first: RGBA8 colour, f32 depth or u8 stencil. Empty
/// before [`qvk_init`].
pub fn read(x: u32, y: u32, w: u32, h: u32, kind: ReadKind) -> Vec<u8> {
    with_vk!(g => return g.vk.read(x, y, w, h, kind));
    Vec::new()
}

/// glFinish: wait for the draws so far
pub fn finish() {
    with_vk!(g => g.vk.flush_and_wait());
}

/// The GPU's name; None before [`qvk_init`]
pub fn device_name() -> Option<String> {
    with_vk!(g => return Some(g.vk.device_name()));
    None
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
    with_vk!(g => {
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
    with_vk!(g => {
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
pub fn tex_filter(name: u32, min: vk::Filter, mip: Option<vk::SamplerMipmapMode>, mag: vk::Filter) {
    with_vk!(g => {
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
    with_vk!(g => {
        let t = texture(g, name);
        let (mode, clamp) = match wrap {
            Wrap::Clamp => (vk::SamplerAddressMode::CLAMP_TO_BORDER, true),
            Wrap::Repeat => (vk::SamplerAddressMode::REPEAT, false),
        };
        (t.sampler.wrap_s, t.sampler.wrap_t, t.clamp_s, t.clamp_t) = (mode, mode, clamp, clamp);
    });
}

/// GL_TEXTURE_BORDER_COLOR: Vulkan has fixed border colours, opaque white
/// or transparent black.
pub fn tex_border_white(name: u32, white: bool) {
    with_vk!(g => texture(g, name).sampler.border_white = white);
}

/// glDeleteTextures of one texture
pub fn delete_texture(name: u32) {
    with_vk!(g => if let Some(t) = g.textures.remove(&name) {
        g.vk.delete_texture(t);
    });
}

/// GL_MAX_TEXTURE_SIZE; 0 before qvk_init
pub fn max_texture_size() -> u32 {
    with_vk!(g => return g.vk.max_texture_size());
    0
}
