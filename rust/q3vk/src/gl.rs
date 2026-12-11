// The OpenGL 1.x state machine the Quake III renderer drives, and the C
// entry points it calls. State is kept here; each draw turns it into a
// vk::DrawState and hands vertices and indices to the Vulkan side.
//
// The renderer is single-threaded (the SDL3 build has no SMP renderer), so
// the state lives in one global touched only from that thread.

use std::cell::UnsafeCell;
use std::collections::HashMap;
use std::ffi::{c_void, CString};

use ash::vk as ffi;

use crate::device::{
    blend_factors, DrawState, Level, PipeKey, Push, ReadKind, StencilKey, Texture, Vertex, Vk, FLAG_CLAMP0_S,
    FLAG_CLIP, FLAG_ZHALF,
};

pub mod consts {
    pub const GL_ZERO: u32 = 0;
    pub const GL_ONE: u32 = 1;
    pub const GL_SRC_COLOR: u32 = 0x0300;
    pub const GL_ONE_MINUS_SRC_COLOR: u32 = 0x0301;
    pub const GL_SRC_ALPHA: u32 = 0x0302;
    pub const GL_ONE_MINUS_SRC_ALPHA: u32 = 0x0303;
    pub const GL_DST_ALPHA: u32 = 0x0304;
    pub const GL_ONE_MINUS_DST_ALPHA: u32 = 0x0305;
    pub const GL_DST_COLOR: u32 = 0x0306;
    pub const GL_ONE_MINUS_DST_COLOR: u32 = 0x0307;
    pub const GL_SRC_ALPHA_SATURATE: u32 = 0x0308;

    pub const GL_NEVER: u32 = 0x0200;
    pub const GL_LESS: u32 = 0x0201;
    pub const GL_EQUAL: u32 = 0x0202;
    pub const GL_LEQUAL: u32 = 0x0203;
    pub const GL_GREATER: u32 = 0x0204;
    pub const GL_NOTEQUAL: u32 = 0x0205;
    pub const GL_GEQUAL: u32 = 0x0206;
    pub const GL_ALWAYS: u32 = 0x0207;

    pub const GL_CULL_FACE: u32 = 0x0B44;
    pub const GL_DEPTH_TEST: u32 = 0x0B71;
    pub const GL_STENCIL_TEST: u32 = 0x0B90;
    pub const GL_ALPHA_TEST: u32 = 0x0BC0;
    pub const GL_BLEND: u32 = 0x0BE2;
    pub const GL_SCISSOR_TEST: u32 = 0x0C11;
    pub const GL_TEXTURE_2D: u32 = 0x0DE1;
    pub const GL_POLYGON_OFFSET_FILL: u32 = 0x8037;
    pub const GL_CLIP_PLANE0: u32 = 0x3000;

    pub const GL_FRONT: u32 = 0x0404;
    pub const GL_BACK: u32 = 0x0405;
    pub const GL_FRONT_AND_BACK: u32 = 0x0408;
    pub const GL_LINE: u32 = 0x1B01;

    pub const GL_KEEP: u32 = 0x1E00;
    pub const GL_REPLACE: u32 = 0x1E01;
    pub const GL_INCR: u32 = 0x1E02;
    pub const GL_DECR: u32 = 0x1E03;
    pub const GL_INVERT: u32 = 0x150A;

    pub const GL_MODELVIEW: u32 = 0x1700;
    pub const GL_PROJECTION: u32 = 0x1701;

    pub const GL_TEXTURE_ENV_MODE: u32 = 0x2200;
    pub const GL_MODULATE: u32 = 0x2100;
    pub const GL_DECAL: u32 = 0x2101;
    pub const GL_ADD: u32 = 0x0104;

    pub const GL_STENCIL_INDEX: u32 = 0x1901;
    pub const GL_DEPTH_COMPONENT: u32 = 0x1902;
    pub const GL_RGB: u32 = 0x1907;
    pub const GL_RGBA: u32 = 0x1908;
    pub const GL_UNSIGNED_BYTE: u32 = 0x1401;
    pub const GL_FLOAT: u32 = 0x1406;

    pub const GL_DEPTH_BUFFER_BIT: u32 = 0x0100;
    pub const GL_STENCIL_BUFFER_BIT: u32 = 0x0400;
    pub const GL_COLOR_BUFFER_BIT: u32 = 0x4000;

    pub const GL_VENDOR: u32 = 0x1F00;
    pub const GL_RENDERER: u32 = 0x1F01;
    pub const GL_VERSION: u32 = 0x1F02;
    pub const GL_EXTENSIONS: u32 = 0x1F03;

    pub const GL_TEXTURE0_ARB: u32 = 0x84C0;

    pub const GL_NO_ERROR: u32 = 0;
    pub const GL_INVALID_ENUM: u32 = 0x0500;
    pub const GL_INVALID_VALUE: u32 = 0x0501;
    pub const GL_STACK_OVERFLOW: u32 = 0x0503;
    pub const GL_STACK_UNDERFLOW: u32 = 0x0504;
}
use consts::*;

type Mat = [f32; 16];

const IDENTITY: Mat = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// a * b, column-major as GL keeps them.
fn mul(a: &Mat, b: &Mat) -> Mat {
    let mut r = [0.0f32; 16];
    for c in 0..4 {
        for row in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a[k * 4 + row] * b[c * 4 + k];
            }
            r[c * 4 + row] = s;
        }
    }
    r
}

/// The inverse of m, or the identity if it has none.
fn invert(m: &Mat) -> Mat {
    let m: [f64; 16] = std::array::from_fn(|i| m[i] as f64);
    let mut inv = [0.0f64; 16];
    inv[0] =
        m[5] * m[10] * m[15] - m[5] * m[11] * m[14] - m[9] * m[6] * m[15] + m[9] * m[7] * m[14] + m[13] * m[6] * m[11]
            - m[13] * m[7] * m[10];
    inv[4] =
        -m[4] * m[10] * m[15] + m[4] * m[11] * m[14] + m[8] * m[6] * m[15] - m[8] * m[7] * m[14] - m[12] * m[6] * m[11]
            + m[12] * m[7] * m[10];
    inv[8] =
        m[4] * m[9] * m[15] - m[4] * m[11] * m[13] - m[8] * m[5] * m[15] + m[8] * m[7] * m[13] + m[12] * m[5] * m[11]
            - m[12] * m[7] * m[9];
    inv[12] =
        -m[4] * m[9] * m[14] + m[4] * m[10] * m[13] + m[8] * m[5] * m[14] - m[8] * m[6] * m[13] - m[12] * m[5] * m[10]
            + m[12] * m[6] * m[9];
    inv[1] =
        -m[1] * m[10] * m[15] + m[1] * m[11] * m[14] + m[9] * m[2] * m[15] - m[9] * m[3] * m[14] - m[13] * m[2] * m[11]
            + m[13] * m[3] * m[10];
    inv[5] =
        m[0] * m[10] * m[15] - m[0] * m[11] * m[14] - m[8] * m[2] * m[15] + m[8] * m[3] * m[14] + m[12] * m[2] * m[11]
            - m[12] * m[3] * m[10];
    inv[9] =
        -m[0] * m[9] * m[15] + m[0] * m[11] * m[13] + m[8] * m[1] * m[15] - m[8] * m[3] * m[13] - m[12] * m[1] * m[11]
            + m[12] * m[3] * m[9];
    inv[13] =
        m[0] * m[9] * m[14] - m[0] * m[10] * m[13] - m[8] * m[1] * m[14] + m[8] * m[2] * m[13] + m[12] * m[1] * m[10]
            - m[12] * m[2] * m[9];
    inv[2] =
        m[1] * m[6] * m[15] - m[1] * m[7] * m[14] - m[5] * m[2] * m[15] + m[5] * m[3] * m[14] + m[13] * m[2] * m[7]
            - m[13] * m[3] * m[6];
    inv[6] =
        -m[0] * m[6] * m[15] + m[0] * m[7] * m[14] + m[4] * m[2] * m[15] - m[4] * m[3] * m[14] - m[12] * m[2] * m[7]
            + m[12] * m[3] * m[6];
    inv[10] =
        m[0] * m[5] * m[15] - m[0] * m[7] * m[13] - m[4] * m[1] * m[15] + m[4] * m[3] * m[13] + m[12] * m[1] * m[7]
            - m[12] * m[3] * m[5];
    inv[14] =
        -m[0] * m[5] * m[14] + m[0] * m[6] * m[13] + m[4] * m[1] * m[14] - m[4] * m[2] * m[13] - m[12] * m[1] * m[6]
            + m[12] * m[2] * m[5];
    inv[3] =
        -m[1] * m[6] * m[11] + m[1] * m[7] * m[10] + m[5] * m[2] * m[11] - m[5] * m[3] * m[10] - m[9] * m[2] * m[7]
            + m[9] * m[3] * m[6];
    inv[7] = m[0] * m[6] * m[11] - m[0] * m[7] * m[10] - m[4] * m[2] * m[11] + m[4] * m[3] * m[10] + m[8] * m[2] * m[7]
        - m[8] * m[3] * m[6];
    inv[11] = -m[0] * m[5] * m[11] + m[0] * m[7] * m[9] + m[4] * m[1] * m[11] - m[4] * m[3] * m[9] - m[8] * m[1] * m[7]
        + m[8] * m[3] * m[5];
    inv[15] = m[0] * m[5] * m[10] - m[0] * m[6] * m[9] - m[4] * m[1] * m[10] + m[4] * m[2] * m[9] + m[8] * m[1] * m[6]
        - m[8] * m[2] * m[5];
    let det = m[0] * inv[0] + m[1] * inv[4] + m[2] * inv[8] + m[3] * inv[12];
    if det == 0.0 {
        return IDENTITY;
    }
    std::array::from_fn(|i| (inv[i] / det) as f32)
}

/// Plane p (a row vector) carried through m: p * m.
fn plane_times(p: &[f32; 4], m: &Mat) -> [f32; 4] {
    std::array::from_fn(|j| (0..4).map(|i| p[i] * m[j * 4 + i]).sum())
}

fn compare_op(f: u32) -> ffi::CompareOp {
    match f {
        GL_NEVER => ffi::CompareOp::NEVER,
        GL_LESS => ffi::CompareOp::LESS,
        GL_EQUAL => ffi::CompareOp::EQUAL,
        GL_LEQUAL => ffi::CompareOp::LESS_OR_EQUAL,
        GL_GREATER => ffi::CompareOp::GREATER,
        GL_NOTEQUAL => ffi::CompareOp::NOT_EQUAL,
        GL_GEQUAL => ffi::CompareOp::GREATER_OR_EQUAL,
        _ => ffi::CompareOp::ALWAYS,
    }
}

fn stencil_op(op: u32) -> ffi::StencilOp {
    match op {
        GL_ZERO => ffi::StencilOp::ZERO,
        GL_REPLACE => ffi::StencilOp::REPLACE,
        GL_INCR => ffi::StencilOp::INCREMENT_AND_CLAMP,
        GL_DECR => ffi::StencilOp::DECREMENT_AND_CLAMP,
        GL_INVERT => ffi::StencilOp::INVERT,
        _ => ffi::StencilOp::KEEP,
    }
}

/// Texture-unit state.
#[derive(Clone, Copy)]
struct Unit {
    enabled: bool,
    bound: u32,
    env: u32,
}

pub struct Gl {
    vk: Vk,
    textures: HashMap<u32, Texture>,
    renderer: CString,
    vendor: CString,
    version: CString,
    extensions: CString,
    error: u32,

    active_unit: usize,
    units: [Unit; 2],

    blend: bool,
    blend_src: u32,
    blend_dst: u32,
    depth_test: bool,
    depth_func: u32,
    depth_mask: bool,
    depth_range: (f32, f32),
    cull: bool,
    cull_face: u32,
    polygon_line: bool,
    offset_fill: bool,
    offset: (f32, f32),
    alpha_test: bool,
    alpha_func: u32,
    alpha_ref: f32,
    color_mask: u8,
    stencil_test: bool,
    stencil_func: u32,
    stencil_ref: i32,
    stencil_value_mask: u32,
    stencil_write_mask: u32,
    stencil_ops: (u32, u32, u32),
    scissor_test: bool,
    clip_plane0: bool,
    clip_plane: [f32; 4],
    clear_color: [f32; 4],
    clear_depth: f32,
    clear_stencil: i32,
    viewport: [i32; 4],
    scissor: [i32; 4],
    line_width: f32,

    matrix_mode: u32,
    modelview: Vec<Mat>,
    projection: Vec<Mat>,
}

struct Global(UnsafeCell<Option<Gl>>);
// SAFETY: only the renderer's thread touches the GL state.
unsafe impl Sync for Global {}
static GLOBAL: Global = Global(UnsafeCell::new(None));

unsafe fn gl() -> Option<&'static mut Gl> {
    (*GLOBAL.0.get()).as_mut()
}

pub fn install(vk: Vk) {
    let w = vk.width as i32;
    let h = vk.height as i32;
    let renderer = CString::new(format!("q3vk Vulkan on {}", vk.device_name())).unwrap();
    let unit = Unit { enabled: false, bound: 0, env: GL_MODULATE };
    let g = Gl {
        vk,
        textures: HashMap::new(),
        renderer,
        vendor: CString::new("q3vk").unwrap(),
        version: CString::new("1.1 q3vk").unwrap(),
        extensions: CString::new(
            // GL_S3_s3tc as the reference's GL has it, so the renderer logs the
            // same lines; with r_ext_compressed_textures it would get
            // GL_RGB4_S3TC, which is stored uncompressed
            "GL_ARB_multitexture GL_EXT_texture_env_add GL_S3_s3tc ",
        )
        .unwrap(),
        error: GL_NO_ERROR,
        active_unit: 0,
        units: [unit; 2],
        blend: false,
        blend_src: GL_ONE,
        blend_dst: GL_ZERO,
        depth_test: false,
        depth_func: GL_LESS,
        depth_mask: true,
        depth_range: (0.0, 1.0),
        cull: false,
        cull_face: GL_BACK,
        polygon_line: false,
        offset_fill: false,
        offset: (0.0, 0.0),
        alpha_test: false,
        alpha_func: GL_ALWAYS,
        alpha_ref: 0.0,
        color_mask: 0xf,
        stencil_test: false,
        stencil_func: GL_ALWAYS,
        stencil_ref: 0,
        stencil_value_mask: !0,
        stencil_write_mask: !0,
        stencil_ops: (GL_KEEP, GL_KEEP, GL_KEEP),
        scissor_test: false,
        clip_plane0: false,
        clip_plane: [0.0; 4],
        clear_color: [0.0; 4],
        clear_depth: 1.0,
        clear_stencil: 0,
        viewport: [0, 0, w, h],
        scissor: [0, 0, w, h],
        line_width: 1.0,
        matrix_mode: GL_MODELVIEW,
        modelview: vec![IDENTITY],
        projection: vec![IDENTITY],
    };
    unsafe {
        uninstall();
        *GLOBAL.0.get() = Some(g);
    }
}

pub unsafe fn uninstall() {
    if let Some(mut g) = (*GLOBAL.0.get()).take() {
        g.vk.destroy(&mut g.textures);
    }
}

pub unsafe fn swap_buffers() {
    if let Some(g) = gl() {
        g.vk.swap();
    }
}

pub unsafe fn set_swap_interval(interval: i32) {
    if let Some(g) = gl() {
        g.vk.set_swap_interval(interval);
    }
}

pub unsafe fn set_gamma(red: &[u8; 256], green: &[u8; 256], blue: &[u8; 256]) {
    if let Some(g) = gl() {
        g.vk.set_gamma(red, green, blue);
    }
}

impl Gl {
    fn set_error(&mut self, e: u32) {
        if self.error == GL_NO_ERROR {
            self.error = e;
        }
    }

    fn matrix(&mut self) -> &mut Vec<Mat> {
        if self.matrix_mode == GL_PROJECTION {
            &mut self.projection
        } else {
            &mut self.modelview
        }
    }

    fn top(&mut self) -> &mut Mat {
        self.matrix().last_mut().unwrap()
    }

    fn enable(&mut self, cap: u32, on: bool) {
        match cap {
            GL_BLEND => self.blend = on,
            GL_DEPTH_TEST => self.depth_test = on,
            GL_CULL_FACE => self.cull = on,
            GL_ALPHA_TEST => self.alpha_test = on,
            GL_STENCIL_TEST => self.stencil_test = on,
            GL_SCISSOR_TEST => self.scissor_test = on,
            GL_POLYGON_OFFSET_FILL => self.offset_fill = on,
            GL_CLIP_PLANE0 => self.clip_plane0 = on,
            GL_TEXTURE_2D => self.units[self.active_unit].enabled = on,
            _ => {}
        }
    }

    fn unit_index(&mut self, texture: u32) -> Option<usize> {
        let i = texture.wrapping_sub(GL_TEXTURE0_ARB) as usize;
        if i < 2 {
            Some(i)
        } else {
            self.set_error(GL_INVALID_ENUM);
            None
        }
    }

    /// The Vulkan state for a draw of triangles or lines.
    fn draw_state(&self, lines: bool) -> DrawState {
        let mv = self.modelview.last().unwrap();
        let proj = self.projection.last().unwrap();
        let mut push = Push { mvp: mul(proj, mv), ..Default::default() };
        if self.clip_plane0 {
            push.flags |= FLAG_CLIP;
            push.clip_plane = plane_times(&self.clip_plane, mv);
        }
        if !self.vk.depth_clip_control {
            push.flags |= FLAG_ZHALF;
        }
        let mut textures = [None; 2];
        for (u, unit) in self.units.iter().enumerate() {
            if !unit.enabled {
                continue;
            }
            // an incomplete texture disables its unit
            let Some(t) = self.textures.get(&unit.bound) else {
                continue;
            };
            if t.dimensions().is_none() {
                continue;
            }
            let env = match unit.env {
                GL_REPLACE => 1,
                GL_DECAL => 2,
                GL_ADD => 3,
                _ => 0,
            };
            let mut bits = 1 | (env << 1);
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
            textures[u] = Some(unit.bound);
        }
        push.alpha_func = if self.alpha_test { self.alpha_func.wrapping_sub(GL_NEVER).min(8) } else { 8 };
        push.alpha_ref = self.alpha_ref;

        let polygon_line = !lines && self.polygon_line;
        let key = PipeKey {
            lines,
            blend: if self.blend { Some(blend_factors(self.blend_src, self.blend_dst)) } else { None },
            color_mask: self.color_mask,
            depth_test: self.depth_test,
            depth_write: self.depth_test && self.depth_mask,
            depth_op: if self.depth_test { compare_op(self.depth_func) } else { ffi::CompareOp::ALWAYS },
            cull: if !self.cull {
                ffi::CullModeFlags::NONE
            } else {
                match self.cull_face {
                    GL_FRONT => ffi::CullModeFlags::FRONT,
                    GL_FRONT_AND_BACK => ffi::CullModeFlags::FRONT_AND_BACK,
                    _ => ffi::CullModeFlags::BACK,
                }
            },
            polygon_line,
            depth_bias: self.offset_fill && !lines && !polygon_line,
            stencil: if self.stencil_test {
                Some(StencilKey {
                    func: compare_op(self.stencil_func),
                    fail: stencil_op(self.stencil_ops.0),
                    zfail: stencil_op(self.stencil_ops.1),
                    zpass: stencil_op(self.stencil_ops.2),
                })
            } else {
                None
            },
        };

        let (fw, fh) = (self.vk.width as i32, self.vk.height as i32);
        let [vx, vy, vw, vh] = self.viewport;
        // GL counts y from the bottom: flip with a negative height
        let viewport = ffi::Viewport {
            x: vx as f32,
            y: (fh - vy) as f32,
            width: vw.max(1) as f32,
            height: -(vh.max(1) as f32),
            min_depth: self.depth_range.0,
            max_depth: self.depth_range.1,
        };
        DrawState {
            key,
            push,
            viewport,
            scissor: self.scissor_rect(fw, fh),
            depth_bias: self.offset,
            stencil_ref: self.stencil_ref as u32,
            stencil_compare_mask: self.stencil_value_mask,
            stencil_write_mask: self.stencil_write_mask,
            line_width: self.line_width,
            textures,
        }
    }

    fn scissor_rect(&self, fw: i32, fh: i32) -> ffi::Rect2D {
        let (x0, y0, x1, y1) = if self.scissor_test {
            let [x, y, w, h] = self.scissor;
            let top = fh - (y + h);
            (x.max(0), top.max(0), (x + w).min(fw), (top + h).min(fh))
        } else {
            (0, 0, fw, fh)
        };
        ffi::Rect2D {
            offset: ffi::Offset2D { x: x0, y: y0 },
            extent: ffi::Extent2D { width: (x1 - x0).max(0) as u32, height: (y1 - y0).max(0) as u32 },
        }
    }

    unsafe fn clear(&mut self, mask: u32) {
        let rect = self.scissor_rect(self.vk.width as i32, self.vk.height as i32);
        let color = (mask & GL_COLOR_BUFFER_BIT != 0 && self.color_mask & 7 != 0)
            .then(|| self.clear_color.map(|c| c.clamp(0.0, 1.0)));
        let depth = (mask & GL_DEPTH_BUFFER_BIT != 0 && self.depth_mask).then_some(self.clear_depth.clamp(0.0, 1.0));
        let stencil =
            (mask & GL_STENCIL_BUFFER_BIT != 0 && self.stencil_write_mask != 0).then_some(self.clear_stencil as u32);
        self.vk.clear(rect, color, depth, stencil);
    }

    unsafe fn read_pixels(&mut self, x: i32, y: i32, w: i32, h: i32, format: u32, ty: u32, out: *mut c_void) {
        if w <= 0 || h <= 0 || out.is_null() {
            return;
        }
        let (fw, fh) = (self.vk.width as i32, self.vk.height as i32);
        if x < 0 || y < 0 || x + w > fw || y + h > fh {
            self.set_error(GL_INVALID_VALUE);
            return;
        }
        let (kind, bpp) = match (format, ty) {
            (GL_RGB, GL_UNSIGNED_BYTE) => (ReadKind::Color, 3),
            (GL_RGBA, GL_UNSIGNED_BYTE) => (ReadKind::Color, 4),
            (GL_DEPTH_COMPONENT, GL_FLOAT) => (ReadKind::Depth, 4),
            (GL_STENCIL_INDEX, GL_UNSIGNED_BYTE) => (ReadKind::Stencil, 1),
            _ => {
                self.set_error(GL_INVALID_ENUM);
                return;
            }
        };
        let top = fh - y - h;
        let data = self.vk.read(x as u32, top as u32, w as u32, h as u32, kind);
        let src_bpp = if kind == ReadKind::Stencil { 1 } else { 4 };
        let (w, h) = (w as usize, h as usize);
        if data.len() < w * h * src_bpp {
            return;
        }
        // GL_PACK_ALIGNMENT 4, rows from the bottom
        let stride = (w * bpp + 3) & !3;
        let out = out as *mut u8;
        for row in 0..h {
            let src = &data[(h - 1 - row) * w * src_bpp..][..w * src_bpp];
            let dst = std::slice::from_raw_parts_mut(out.add(row * stride), w * bpp);
            match (kind, bpp) {
                (ReadKind::Color, 3) => {
                    for (d, s) in dst.chunks_exact_mut(3).zip(src.chunks_exact(4)) {
                        d.copy_from_slice(&s[..3]);
                    }
                }
                (ReadKind::Color, _) => {
                    // the GL visual has no alpha bits: alpha reads as 1
                    for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                        d[..3].copy_from_slice(&s[..3]);
                        d[3] = 255;
                    }
                }
                _ => dst.copy_from_slice(src),
            }
        }
    }
}

macro_rules! with_gl {
    ($g:ident => $body:expr) => {
        unsafe {
            if let Some($g) = gl() {
                $body
            }
        }
    };
}

/// Draw `idx` (a triangle list, or a line list if `lines`) into `verts` with
/// the GL state.
pub fn draw(lines: bool, verts: &[Vertex], idx: &[u32]) {
    with_gl!(g => {
        let st = g.draw_state(lines);
        g.vk.draw(&st, verts, idx, &mut g.textures);
    });
}

// ---- textures, by name -------------------------------------------------------

/// The texture named `name`, made if there is none.
fn texture(g: &mut Gl, name: u32) -> &mut Texture {
    g.textures.entry(name).or_insert_with(Texture::new)
}

/// glTexImage2D of an RGBA8 level (`rgba` holds width * height * 4 bytes).
/// Level 0 also says whether the texture's alpha is used: without it,
/// sampling reads alpha as 1, as GL does for an RGB internal format.
pub fn tex_image(name: u32, level: u32, width: u32, height: u32, rgba: &[u8], has_alpha: bool) {
    with_gl!(g => {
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
    with_gl!(g => {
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
pub fn tex_filter(name: u32, min: ffi::Filter, mip: Option<ffi::SamplerMipmapMode>, mag: ffi::Filter) {
    with_gl!(g => {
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
    with_gl!(g => {
        let t = texture(g, name);
        let (mode, clamp) = match wrap {
            Wrap::Clamp => (ffi::SamplerAddressMode::CLAMP_TO_BORDER, true),
            Wrap::Repeat => (ffi::SamplerAddressMode::REPEAT, false),
        };
        (t.sampler.wrap_s, t.sampler.wrap_t, t.clamp_s, t.clamp_t) = (mode, mode, clamp, clamp);
    });
}

/// GL_TEXTURE_BORDER_COLOR: Vulkan has fixed border colours, opaque white
/// or transparent black.
pub fn tex_border_white(name: u32, white: bool) {
    with_gl!(g => texture(g, name).sampler.border_white = white);
}

/// glDeleteTextures of one texture: a unit it is bound to has none bound.
pub fn delete_texture(name: u32) {
    with_gl!(g => {
        if let Some(t) = g.textures.remove(&name) {
            g.vk.delete_texture(t);
        }
        for u in g.units.iter_mut() {
            if u.bound == name {
                u.bound = 0;
            }
        }
    });
}

/// GL_MAX_TEXTURE_SIZE; 0 before qvk_init
pub fn max_texture_size() -> u32 {
    unsafe { gl().map_or(0, |g| g.vk.max_texture_size()) }
}

// ---- the GL entry points, as q3vk::Gl ----------------------------------------

#[allow(unused_unsafe)]
impl crate::Gl for crate::Vulkan {
    fn AlphaFunc(&self, func: u32, r: f32) {
        with_gl!(g => { g.alpha_func = func; g.alpha_ref = r.clamp(0.0, 1.0); });
    }
    fn BindTexture(&self, _target: u32, name: u32) {
        with_gl!(g => {
            g.textures.entry(name).or_insert_with(Texture::new);
            let u = g.active_unit;
            g.units[u].bound = name;
        });
    }
    fn BlendFunc(&self, src: u32, dst: u32) {
        with_gl!(g => { g.blend_src = src; g.blend_dst = dst; });
    }
    fn Clear(&self, mask: u32) {
        with_gl!(g => g.clear(mask));
    }
    fn ClearColor(&self, r: f32, gr: f32, b: f32, a: f32) {
        with_gl!(g => g.clear_color = [r, gr, b, a]);
    }
    fn ClearDepth(&self, d: f64) {
        with_gl!(g => g.clear_depth = d as f32);
    }
    fn ClearStencil(&self, s: i32) {
        with_gl!(g => g.clear_stencil = s);
    }
    unsafe fn ClipPlane(&self, plane: u32, eq: *const f64) {
        with_gl!(g => if plane == GL_CLIP_PLANE0 && !eq.is_null() {
            let p: [f32; 4] = std::array::from_fn(|i| *eq.add(i) as f32);
            // GL keeps the plane in eye space
            let inv = invert(g.modelview.last().unwrap());
            g.clip_plane = plane_times(&p, &inv);
        });
    }
    fn ColorMask(&self, r: u8, gr: u8, b: u8, a: u8) {
        with_gl!(g => g.color_mask = (r != 0) as u8 | ((gr != 0) as u8) << 1 | ((b != 0) as u8) << 2 | ((a != 0) as u8) << 3);
    }
    fn CullFace(&self, mode: u32) {
        with_gl!(g => g.cull_face = mode);
    }
    fn DepthFunc(&self, func: u32) {
        with_gl!(g => g.depth_func = func);
    }
    fn DepthMask(&self, on: u8) {
        with_gl!(g => g.depth_mask = on != 0);
    }
    fn DepthRange(&self, n: f64, f: f64) {
        with_gl!(g => g.depth_range = (n.clamp(0.0, 1.0) as f32, f.clamp(0.0, 1.0) as f32));
    }
    fn Disable(&self, cap: u32) {
        with_gl!(g => g.enable(cap, false));
    }
    fn DrawBuffer(&self, _mode: u32) {}
    fn Enable(&self, cap: u32) {
        with_gl!(g => g.enable(cap, true));
    }
    fn Finish(&self) {
        with_gl!(g => g.vk.flush_and_wait());
    }
    fn GetError(&self) -> u32 {
        unsafe {
            match gl() {
                Some(g) => std::mem::replace(&mut g.error, GL_NO_ERROR),
                None => GL_NO_ERROR,
            }
        }
    }
    fn LineWidth(&self, w: f32) {
        with_gl!(g => g.line_width = w.max(1.0));
    }
    fn LoadIdentity(&self) {
        with_gl!(g => *g.top() = IDENTITY);
    }
    unsafe fn LoadMatrixf(&self, m: *const f32) {
        with_gl!(g => if !m.is_null() {
            *g.top() = std::array::from_fn(|i| *m.add(i));
        });
    }
    fn MatrixMode(&self, mode: u32) {
        with_gl!(g => g.matrix_mode = mode);
    }
    fn Ortho(&self, l: f64, r: f64, b: f64, t: f64, n: f64, f: f64) {
        with_gl!(g => {
            let o: Mat = [
                (2.0 / (r - l)) as f32, 0.0, 0.0, 0.0,
                0.0, (2.0 / (t - b)) as f32, 0.0, 0.0,
                0.0, 0.0, (-2.0 / (f - n)) as f32, 0.0,
                (-(r + l) / (r - l)) as f32, (-(t + b) / (t - b)) as f32, (-(f + n) / (f - n)) as f32, 1.0,
            ];
            let m = mul(g.top(), &o);
            *g.top() = m;
        });
    }
    fn PolygonMode(&self, _face: u32, mode: u32) {
        with_gl!(g => g.polygon_line = mode == GL_LINE);
    }
    fn PolygonOffset(&self, factor: f32, units: f32) {
        with_gl!(g => g.offset = (factor, units));
    }
    fn PopMatrix(&self) {
        with_gl!(g => {
            if g.matrix().len() > 1 {
                g.matrix().pop();
            } else {
                g.set_error(GL_STACK_UNDERFLOW);
            }
        });
    }
    fn PushMatrix(&self) {
        with_gl!(g => {
            let top = *g.top();
            if g.matrix().len() < 32 {
                g.matrix().push(top);
            } else {
                g.set_error(GL_STACK_OVERFLOW);
            }
        });
    }
    unsafe fn ReadPixels(&self, x: i32, y: i32, w: i32, h: i32, format: u32, ty: u32, out: *mut c_void) {
        with_gl!(g => g.read_pixels(x, y, w, h, format, ty, out));
    }
    fn Scissor(&self, x: i32, y: i32, w: i32, h: i32) {
        with_gl!(g => g.scissor = [x, y, w, h]);
    }
    fn ShadeModel(&self, _mode: u32) {}
    fn StencilFunc(&self, func: u32, r: i32, mask: u32) {
        with_gl!(g => { g.stencil_func = func; g.stencil_ref = r; g.stencil_value_mask = mask; });
    }
    fn StencilMask(&self, mask: u32) {
        with_gl!(g => g.stencil_write_mask = mask);
    }
    fn StencilOp(&self, fail: u32, zfail: u32, zpass: u32) {
        with_gl!(g => g.stencil_ops = (fail, zfail, zpass));
    }
    fn TexEnvf(&self, _target: u32, pname: u32, value: f32) {
        with_gl!(g => if pname == GL_TEXTURE_ENV_MODE {
            let u = g.active_unit;
            g.units[u].env = value as u32;
        });
    }
    fn Translatef(&self, x: f32, y: f32, z: f32) {
        with_gl!(g => {
            let mut t = IDENTITY;
            t[12] = x;
            t[13] = y;
            t[14] = z;
            let m = mul(g.top(), &t);
            *g.top() = m;
        });
    }
    fn Viewport(&self, x: i32, y: i32, w: i32, h: i32) {
        with_gl!(g => g.viewport = [x, y, w, h]);
    }
    fn ActiveTextureARB(&self, texture: u32) {
        with_gl!(g => if let Some(u) = g.unit_index(texture) { g.active_unit = u; });
    }
    fn multitexture(&self) -> bool {
        crate::MULTITEXTURE.load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// glGetString, for the platform layer's GL_RENDERER etc.
pub fn get_string(name: u32) -> *const u8 {
    unsafe {
        let Some(g) = gl() else {
            return std::ptr::null();
        };
        let s = match name {
            GL_VENDOR => &g.vendor,
            GL_RENDERER => &g.renderer,
            GL_VERSION => &g.version,
            GL_EXTENSIONS => &g.extensions,
            _ => {
                g.set_error(GL_INVALID_ENUM);
                return std::ptr::null();
            }
        };
        s.as_ptr() as *const u8
    }
}
