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

use crate::vk::{
    blend_factors, DrawState, Level, PipeKey, Push, ReadKind, StencilKey, Texture, Vertex, Vk,
    FLAG_CLAMP0_S, FLAG_CLIP, FLAG_ZHALF,
};

#[allow(dead_code)]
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

    pub const GL_POINTS: u32 = 0;
    pub const GL_LINES: u32 = 1;
    pub const GL_LINE_LOOP: u32 = 2;
    pub const GL_LINE_STRIP: u32 = 3;
    pub const GL_TRIANGLES: u32 = 4;
    pub const GL_TRIANGLE_STRIP: u32 = 5;
    pub const GL_TRIANGLE_FAN: u32 = 6;
    pub const GL_QUADS: u32 = 7;
    pub const GL_QUAD_STRIP: u32 = 8;
    pub const GL_POLYGON: u32 = 9;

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

    pub const GL_VERTEX_ARRAY: u32 = 0x8074;
    pub const GL_COLOR_ARRAY: u32 = 0x8076;
    pub const GL_TEXTURE_COORD_ARRAY: u32 = 0x8078;

    pub const GL_FRONT: u32 = 0x0404;
    pub const GL_BACK: u32 = 0x0405;
    pub const GL_FRONT_AND_BACK: u32 = 0x0408;
    pub const GL_LINE: u32 = 0x1B01;
    pub const GL_FILL: u32 = 0x1B02;

    pub const GL_KEEP: u32 = 0x1E00;
    pub const GL_REPLACE: u32 = 0x1E01;
    pub const GL_INCR: u32 = 0x1E02;
    pub const GL_DECR: u32 = 0x1E03;
    pub const GL_INVERT: u32 = 0x150A;

    pub const GL_MODELVIEW: u32 = 0x1700;
    pub const GL_PROJECTION: u32 = 0x1701;

    pub const GL_TEXTURE_ENV: u32 = 0x2300;
    pub const GL_TEXTURE_ENV_MODE: u32 = 0x2200;
    pub const GL_MODULATE: u32 = 0x2100;
    pub const GL_DECAL: u32 = 0x2101;
    pub const GL_ADD: u32 = 0x0104;

    pub const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
    pub const GL_TEXTURE_MIN_FILTER: u32 = 0x2801;
    pub const GL_TEXTURE_WRAP_S: u32 = 0x2802;
    pub const GL_TEXTURE_WRAP_T: u32 = 0x2803;
    pub const GL_TEXTURE_BORDER_COLOR: u32 = 0x1004;
    pub const GL_NEAREST: u32 = 0x2600;
    pub const GL_LINEAR: u32 = 0x2601;
    pub const GL_NEAREST_MIPMAP_NEAREST: u32 = 0x2700;
    pub const GL_LINEAR_MIPMAP_NEAREST: u32 = 0x2701;
    pub const GL_NEAREST_MIPMAP_LINEAR: u32 = 0x2702;
    pub const GL_LINEAR_MIPMAP_LINEAR: u32 = 0x2703;
    pub const GL_CLAMP: u32 = 0x2900;
    pub const GL_REPEAT: u32 = 0x2901;
    pub const GL_CLAMP_TO_EDGE: u32 = 0x812F;

    pub const GL_STENCIL_INDEX: u32 = 0x1901;
    pub const GL_DEPTH_COMPONENT: u32 = 0x1902;
    pub const GL_ALPHA: u32 = 0x1906;
    pub const GL_RGB: u32 = 0x1907;
    pub const GL_RGBA: u32 = 0x1908;
    pub const GL_LUMINANCE: u32 = 0x1909;
    pub const GL_RGB4: u32 = 0x804F;
    pub const GL_RGB5: u32 = 0x8050;
    pub const GL_RGB8: u32 = 0x8051;
    pub const GL_RGB4_S3TC: u32 = 0x83A1;
    pub const GL_UNSIGNED_BYTE: u32 = 0x1401;
    pub const GL_UNSIGNED_SHORT: u32 = 0x1403;
    pub const GL_UNSIGNED_INT: u32 = 0x1405;
    pub const GL_FLOAT: u32 = 0x1406;

    pub const GL_DEPTH_BUFFER_BIT: u32 = 0x0100;
    pub const GL_STENCIL_BUFFER_BIT: u32 = 0x0400;
    pub const GL_COLOR_BUFFER_BIT: u32 = 0x4000;

    pub const GL_VENDOR: u32 = 0x1F00;
    pub const GL_RENDERER: u32 = 0x1F01;
    pub const GL_VERSION: u32 = 0x1F02;
    pub const GL_EXTENSIONS: u32 = 0x1F03;

    pub const GL_MAX_TEXTURE_SIZE: u32 = 0x0D33;
    pub const GL_MAX_TEXTURE_UNITS_ARB: u32 = 0x84E2;
    pub const GL_TEXTURE0_ARB: u32 = 0x84C0;

    pub const GL_NO_ERROR: u32 = 0;
    pub const GL_INVALID_ENUM: u32 = 0x0500;
    pub const GL_INVALID_VALUE: u32 = 0x0501;
    pub const GL_INVALID_OPERATION: u32 = 0x0502;
    pub const GL_STACK_OVERFLOW: u32 = 0x0503;
    pub const GL_STACK_UNDERFLOW: u32 = 0x0504;
}
use consts::*;

type Mat = [f32; 16];

const IDENTITY: Mat = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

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
    inv[0] = m[5] * m[10] * m[15] - m[5] * m[11] * m[14] - m[9] * m[6] * m[15]
        + m[9] * m[7] * m[14]
        + m[13] * m[6] * m[11]
        - m[13] * m[7] * m[10];
    inv[4] = -m[4] * m[10] * m[15] + m[4] * m[11] * m[14] + m[8] * m[6] * m[15]
        - m[8] * m[7] * m[14]
        - m[12] * m[6] * m[11]
        + m[12] * m[7] * m[10];
    inv[8] = m[4] * m[9] * m[15] - m[4] * m[11] * m[13] - m[8] * m[5] * m[15]
        + m[8] * m[7] * m[13]
        + m[12] * m[5] * m[11]
        - m[12] * m[7] * m[9];
    inv[12] = -m[4] * m[9] * m[14] + m[4] * m[10] * m[13] + m[8] * m[5] * m[14]
        - m[8] * m[6] * m[13]
        - m[12] * m[5] * m[10]
        + m[12] * m[6] * m[9];
    inv[1] = -m[1] * m[10] * m[15] + m[1] * m[11] * m[14] + m[9] * m[2] * m[15]
        - m[9] * m[3] * m[14]
        - m[13] * m[2] * m[11]
        + m[13] * m[3] * m[10];
    inv[5] = m[0] * m[10] * m[15] - m[0] * m[11] * m[14] - m[8] * m[2] * m[15]
        + m[8] * m[3] * m[14]
        + m[12] * m[2] * m[11]
        - m[12] * m[3] * m[10];
    inv[9] = -m[0] * m[9] * m[15] + m[0] * m[11] * m[13] + m[8] * m[1] * m[15]
        - m[8] * m[3] * m[13]
        - m[12] * m[1] * m[11]
        + m[12] * m[3] * m[9];
    inv[13] = m[0] * m[9] * m[14] - m[0] * m[10] * m[13] - m[8] * m[1] * m[14]
        + m[8] * m[2] * m[13]
        + m[12] * m[1] * m[10]
        - m[12] * m[2] * m[9];
    inv[2] = m[1] * m[6] * m[15] - m[1] * m[7] * m[14] - m[5] * m[2] * m[15]
        + m[5] * m[3] * m[14]
        + m[13] * m[2] * m[7]
        - m[13] * m[3] * m[6];
    inv[6] = -m[0] * m[6] * m[15] + m[0] * m[7] * m[14] + m[4] * m[2] * m[15]
        - m[4] * m[3] * m[14]
        - m[12] * m[2] * m[7]
        + m[12] * m[3] * m[6];
    inv[10] = m[0] * m[5] * m[15] - m[0] * m[7] * m[13] - m[4] * m[1] * m[15]
        + m[4] * m[3] * m[13]
        + m[12] * m[1] * m[7]
        - m[12] * m[3] * m[5];
    inv[14] = -m[0] * m[5] * m[14] + m[0] * m[6] * m[13] + m[4] * m[1] * m[14]
        - m[4] * m[2] * m[13]
        - m[12] * m[1] * m[6]
        + m[12] * m[2] * m[5];
    inv[3] = -m[1] * m[6] * m[11] + m[1] * m[7] * m[10] + m[5] * m[2] * m[11]
        - m[5] * m[3] * m[10]
        - m[9] * m[2] * m[7]
        + m[9] * m[3] * m[6];
    inv[7] = m[0] * m[6] * m[11] - m[0] * m[7] * m[10] - m[4] * m[2] * m[11]
        + m[4] * m[3] * m[10]
        + m[8] * m[2] * m[7]
        - m[8] * m[3] * m[6];
    inv[11] = -m[0] * m[5] * m[11] + m[0] * m[7] * m[9] + m[4] * m[1] * m[11]
        - m[4] * m[3] * m[9]
        - m[8] * m[1] * m[7]
        + m[8] * m[3] * m[5];
    inv[15] = m[0] * m[5] * m[10] - m[0] * m[6] * m[9] - m[4] * m[1] * m[10]
        + m[4] * m[2] * m[9]
        + m[8] * m[1] * m[6]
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

/// b as f32 / 255.0 for every byte: a colour array's conversion, the
/// same bits without a division per component
static UBYTE_FLOAT: [f32; 256] = {
    let mut t = [0.0; 256];
    let mut i = 0;
    while i < 256 {
        t[i] = i as f32 / 255.0;
        i += 1;
    }
    t
};

#[derive(Clone, Copy)]
struct Array {
    enabled: bool,
    size: i32,
    ty: u32,
    stride: i32,
    ptr: *const u8,
}

impl Array {
    const fn new(size: i32, ty: u32) -> Array {
        Array {
            enabled: false,
            size,
            ty,
            stride: 0,
            ptr: std::ptr::null(),
        }
    }

    unsafe fn element(&self, i: usize) -> *const u8 {
        let elem = match self.ty {
            GL_UNSIGNED_BYTE => 1,
            GL_UNSIGNED_SHORT => 2,
            _ => 4,
        } * self.size as usize;
        let stride = if self.stride > 0 {
            self.stride as usize
        } else {
            elem
        };
        self.ptr.add(i * stride)
    }

    /// Where vertex i's element is: the base, the stride, and how many of
    /// its first N floats are read; None if the array is disabled.
    fn source<const N: usize>(&self) -> Option<(*const u8, usize, usize)> {
        if !self.enabled {
            return None;
        }
        let elem = match self.ty {
            GL_UNSIGNED_BYTE => 1,
            GL_UNSIGNED_SHORT => 2,
            _ => 4,
        } * self.size as usize;
        let stride = if self.stride > 0 {
            self.stride as usize
        } else {
            elem
        };
        Some((self.ptr, stride, (self.size.min(N as i32) as usize).min(N)))
    }

    unsafe fn floats<const N: usize>(&self, i: usize, default: [f32; N]) -> [f32; N] {
        let p = self.element(i) as *const f32;
        let mut out = default;
        for (k, o) in out
            .iter_mut()
            .enumerate()
            .take(self.size.min(N as i32) as usize)
        {
            *o = p.add(k).read_unaligned();
        }
        out
    }
}

/// Texture-unit state.
#[derive(Clone, Copy)]
struct Unit {
    enabled: bool,
    bound: u32,
    env: u32,
    coords: Array,
    current_tc: [f32; 2],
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
    client_unit: usize,
    units: [Unit; 2],
    vertices: Array,
    colors: Array,
    current_color: [f32; 4],
    locked: Option<(i32, i32)>,

    // immediate mode
    begun: Option<u32>,
    immediate: Vec<Vertex>,
    // scratch for array draws
    fetched: Vec<Vertex>,
    indices: Vec<u32>,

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
    let unit = Unit {
        enabled: false,
        bound: 0,
        env: GL_MODULATE,
        coords: Array::new(4, GL_FLOAT),
        current_tc: [0.0, 0.0],
    };
    let mut g = Gl {
        vk,
        textures: HashMap::new(),
        renderer,
        vendor: CString::new("q3vk").unwrap(),
        version: CString::new("1.1 q3vk").unwrap(),
        extensions: CString::new(
            // GL_S3_s3tc as the reference's GL has it, so the renderer logs the
            // same lines; with r_ext_compressed_textures it would get
            // GL_RGB4_S3TC, which is stored uncompressed
            "GL_ARB_multitexture GL_EXT_compiled_vertex_array GL_EXT_texture_env_add GL_S3_s3tc ",
        )
        .unwrap(),
        error: GL_NO_ERROR,
        active_unit: 0,
        client_unit: 0,
        units: [unit; 2],
        vertices: Array::new(4, GL_FLOAT),
        colors: Array::new(4, GL_FLOAT),
        current_color: [1.0; 4],
        locked: None,
        begun: None,
        immediate: Vec::new(),
        fetched: Vec::new(),
        indices: Vec::new(),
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
    g.colors.size = 4;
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

    fn client_state(&mut self, array: u32, on: bool) {
        match array {
            GL_VERTEX_ARRAY => self.vertices.enabled = on,
            GL_COLOR_ARRAY => self.colors.enabled = on,
            GL_TEXTURE_COORD_ARRAY => self.units[self.client_unit].coords.enabled = on,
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

    fn vertex(&mut self, pos: [f32; 3]) {
        if self.begun.is_none() {
            return;
        }
        self.immediate.push(Vertex {
            pos,
            color: self.current_color,
            tc0: self.units[0].current_tc,
            tc1: self.units[1].current_tc,
        });
    }

    /// Vertex i of the enabled arrays, with current values for the rest.
    unsafe fn fetch(&self, i: usize) -> Vertex {
        let pos = if self.vertices.enabled {
            self.vertices.floats(i, [0.0, 0.0, 0.0])
        } else {
            [0.0; 3]
        };
        let color = if self.colors.enabled {
            if self.colors.ty == GL_UNSIGNED_BYTE {
                let p = self.colors.element(i);
                let mut c = [0.0, 0.0, 0.0, 1.0];
                for (k, o) in c.iter_mut().enumerate().take(self.colors.size as usize) {
                    *o = *p.add(k) as f32 / 255.0;
                }
                c
            } else {
                self.colors
                    .floats(i, [0.0, 0.0, 0.0, 1.0])
                    .map(|v| v.clamp(0.0, 1.0))
            }
        } else {
            self.current_color
        };
        let tc = |u: &Unit| {
            if u.coords.enabled {
                u.coords.floats(i, [0.0, 0.0])
            } else {
                u.current_tc
            }
        };
        Vertex {
            pos,
            color,
            tc0: tc(&self.units[0]),
            tc1: tc(&self.units[1]),
        }
    }

    /// Vertices lo..=hi of the enabled arrays, as fetch() gives them, with
    /// the arrays' layout worked out once rather than per vertex.
    unsafe fn fetch_range(&self, lo: usize, hi: usize, out: &mut Vec<Vertex>) {
        #[inline(always)]
        unsafe fn read<const N: usize>(
            src: Option<(*const u8, usize, usize)>,
            i: usize,
            default: [f32; N],
        ) -> [f32; N] {
            let mut v = default;
            if let Some((base, stride, n)) = src {
                let p = base.add(i * stride) as *const f32;
                if n == N {
                    v = (p as *const [f32; N]).read_unaligned();
                } else {
                    for (k, o) in v.iter_mut().enumerate().take(n) {
                        *o = p.add(k).read_unaligned();
                    }
                }
            }
            v
        }
        let pos = self.vertices.source::<3>();
        let ubyte = self.colors.ty == GL_UNSIGNED_BYTE;
        let color = self.colors.source::<4>();
        let tc0 = self.units[0].coords.source::<2>();
        let tc1 = self.units[1].coords.source::<2>();
        out.reserve(hi + 1 - lo);
        for i in lo..=hi {
            let color = match color {
                None => self.current_color,
                Some((base, stride, n)) if ubyte => {
                    let p = base.add(i * stride);
                    let mut c = [0.0, 0.0, 0.0, 1.0];
                    for (k, o) in c.iter_mut().enumerate().take(n) {
                        *o = UBYTE_FLOAT[*p.add(k) as usize];
                    }
                    c
                }
                Some(_) => read(color, i, [0.0, 0.0, 0.0, 1.0]).map(|v| v.clamp(0.0, 1.0)),
            };
            out.push(Vertex {
                pos: read(pos, i, [0.0; 3]),
                color,
                tc0: if tc0.is_some() {
                    read(tc0, i, [0.0, 0.0])
                } else {
                    self.units[0].current_tc
                },
                tc1: if tc1.is_some() {
                    read(tc1, i, [0.0, 0.0])
                } else {
                    self.units[1].current_tc
                },
            });
        }
    }

    /// The Vulkan state for a draw of triangles or lines.
    fn draw_state(&self, lines: bool) -> DrawState {
        let mv = self.modelview.last().unwrap();
        let proj = self.projection.last().unwrap();
        let mut push = Push {
            mvp: mul(proj, mv),
            ..Default::default()
        };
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
        push.alpha_func = if self.alpha_test {
            self.alpha_func.wrapping_sub(GL_NEVER).min(8)
        } else {
            8
        };
        push.alpha_ref = self.alpha_ref;

        let polygon_line = !lines && self.polygon_line;
        let key = PipeKey {
            lines,
            blend: if self.blend {
                Some(blend_factors(self.blend_src, self.blend_dst))
            } else {
                None
            },
            color_mask: self.color_mask,
            depth_test: self.depth_test,
            depth_write: self.depth_test && self.depth_mask,
            depth_op: if self.depth_test {
                compare_op(self.depth_func)
            } else {
                ffi::CompareOp::ALWAYS
            },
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
            extent: ffi::Extent2D {
                width: (x1 - x0).max(0) as u32,
                height: (y1 - y0).max(0) as u32,
            },
        }
    }

    /// Turn a GL primitive's vertex order into a triangle or line list.
    /// Returns whether it is lines, or None for primitives not drawn.
    fn assemble(
        mode: u32,
        n: usize,
        out: &mut Vec<u32>,
        at: impl Fn(usize) -> u32,
    ) -> Option<bool> {
        out.clear();
        match mode {
            GL_TRIANGLES => {
                for i in 0..n / 3 * 3 {
                    out.push(at(i));
                }
                Some(false)
            }
            GL_TRIANGLE_STRIP | GL_QUAD_STRIP if mode == GL_TRIANGLE_STRIP || n >= 4 => {
                for i in 2..n {
                    if i % 2 == 0 {
                        out.extend([at(i - 2), at(i - 1), at(i)]);
                    } else {
                        out.extend([at(i - 1), at(i - 2), at(i)]);
                    }
                }
                Some(false)
            }
            GL_TRIANGLE_FAN | GL_POLYGON => {
                for i in 2..n {
                    out.extend([at(0), at(i - 1), at(i)]);
                }
                Some(false)
            }
            GL_QUADS => {
                for q in 0..n / 4 {
                    let b = q * 4;
                    out.extend([at(b), at(b + 1), at(b + 2), at(b), at(b + 2), at(b + 3)]);
                }
                Some(false)
            }
            GL_LINES => {
                for i in 0..n / 2 * 2 {
                    out.push(at(i));
                }
                Some(true)
            }
            GL_LINE_STRIP | GL_LINE_LOOP => {
                for i in 1..n {
                    out.extend([at(i - 1), at(i)]);
                }
                if mode == GL_LINE_LOOP && n > 2 {
                    out.extend([at(n - 1), at(0)]);
                }
                Some(true)
            }
            _ => None,
        }
    }

    unsafe fn end(&mut self) {
        let Some(mode) = self.begun.take() else {
            self.set_error(GL_INVALID_OPERATION);
            return;
        };
        let verts = std::mem::take(&mut self.immediate);
        let mut idx = std::mem::take(&mut self.indices);
        if let Some(lines) = Self::assemble(mode, verts.len(), &mut idx, |i| i as u32) {
            let st = self.draw_state(lines);
            self.vk.draw(&st, &verts, &idx, &mut self.textures);
        }
        self.immediate = verts;
        self.immediate.clear();
        self.indices = idx;
    }

    unsafe fn draw_elements(&mut self, mode: u32, count: i32, ty: u32, ptr: *const c_void) {
        if count <= 0 || ptr.is_null() || !self.vertices.enabled {
            return;
        }
        let n = count as usize;
        let index = |i: usize| -> u32 {
            match ty {
                GL_UNSIGNED_BYTE => *(ptr as *const u8).add(i) as u32,
                GL_UNSIGNED_SHORT => (ptr as *const u16).add(i).read_unaligned() as u32,
                _ => (ptr as *const u32).add(i).read_unaligned(),
            }
        };
        let (mut lo, mut hi) = (u32::MAX, 0u32);
        for i in 0..n {
            let v = index(i);
            lo = lo.min(v);
            hi = hi.max(v);
        }
        let mut fetched = std::mem::take(&mut self.fetched);
        fetched.clear();
        self.fetch_range(lo as usize, hi as usize, &mut fetched);
        let mut idx = std::mem::take(&mut self.indices);
        if let Some(lines) = Self::assemble(mode, n, &mut idx, |i| index(i) - lo) {
            let st = self.draw_state(lines);
            self.vk.draw(&st, &fetched, &idx, &mut self.textures);
        }
        self.fetched = fetched;
        self.indices = idx;
    }

    unsafe fn clear(&mut self, mask: u32) {
        let rect = self.scissor_rect(self.vk.width as i32, self.vk.height as i32);
        let color = (mask & GL_COLOR_BUFFER_BIT != 0 && self.color_mask & 7 != 0)
            .then(|| self.clear_color.map(|c| c.clamp(0.0, 1.0)));
        let depth = (mask & GL_DEPTH_BUFFER_BIT != 0 && self.depth_mask)
            .then_some(self.clear_depth.clamp(0.0, 1.0));
        let stencil = (mask & GL_STENCIL_BUFFER_BIT != 0 && self.stencil_write_mask != 0)
            .then_some(self.clear_stencil as u32);
        self.vk.clear(rect, color, depth, stencil);
    }

    unsafe fn read_pixels(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        format: u32,
        ty: u32,
        out: *mut c_void,
    ) {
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

    unsafe fn tex_image(
        &mut self,
        level: i32,
        internal: i32,
        w: i32,
        h: i32,
        format: u32,
        ty: u32,
        pixels: *const c_void,
    ) {
        if w <= 0 || h <= 0 || level < 0 {
            return;
        }
        if ty != GL_UNSIGNED_BYTE {
            self.set_error(GL_INVALID_ENUM);
            return;
        }
        let Some(rgba) = to_rgba(w as usize, h as usize, format, pixels) else {
            self.set_error(GL_INVALID_ENUM);
            return;
        };
        let has_alpha = !matches!(
            internal as u32,
            3 | GL_RGB | GL_RGB4 | GL_RGB5 | GL_RGB8 | GL_RGB4_S3TC | GL_LUMINANCE
        );
        let name = self.units[self.active_unit].bound;
        let t = self.textures.entry(name).or_insert_with(Texture::new);
        if level == 0 {
            t.has_alpha = has_alpha;
        }
        t.set_level(
            level as usize,
            Level {
                width: w as u32,
                height: h as u32,
                rgba,
            },
        );
    }

    unsafe fn tex_sub_image(
        &mut self,
        level: i32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        format: u32,
        ty: u32,
        pixels: *const c_void,
    ) {
        if w <= 0 || h <= 0 || level != 0 || ty != GL_UNSIGNED_BYTE {
            return;
        }
        let Some(rgba) = to_rgba(w as usize, h as usize, format, pixels) else {
            return;
        };
        let name = self.units[self.active_unit].bound;
        if let Some(t) = self.textures.get_mut(&name) {
            t.sub_image(
                x,
                y,
                Level {
                    width: w as u32,
                    height: h as u32,
                    rgba,
                },
            );
        }
    }

    fn tex_parameter(&mut self, pname: u32, value: u32) {
        let name = self.units[self.active_unit].bound;
        let t = self.textures.entry(name).or_insert_with(Texture::new);
        let s = &mut t.sampler;
        let wrap = |v: u32| match v {
            GL_CLAMP => (ffi::SamplerAddressMode::CLAMP_TO_BORDER, true),
            GL_CLAMP_TO_EDGE => (ffi::SamplerAddressMode::CLAMP_TO_EDGE, false),
            _ => (ffi::SamplerAddressMode::REPEAT, false),
        };
        match pname {
            GL_TEXTURE_MAG_FILTER => {
                s.mag = if value == GL_NEAREST {
                    ffi::Filter::NEAREST
                } else {
                    ffi::Filter::LINEAR
                };
            }
            GL_TEXTURE_MIN_FILTER => {
                let (min, mip) = match value {
                    GL_NEAREST => (ffi::Filter::NEAREST, None),
                    GL_LINEAR => (ffi::Filter::LINEAR, None),
                    GL_NEAREST_MIPMAP_NEAREST => {
                        (ffi::Filter::NEAREST, Some(ffi::SamplerMipmapMode::NEAREST))
                    }
                    GL_LINEAR_MIPMAP_NEAREST => {
                        (ffi::Filter::LINEAR, Some(ffi::SamplerMipmapMode::NEAREST))
                    }
                    GL_NEAREST_MIPMAP_LINEAR => {
                        (ffi::Filter::NEAREST, Some(ffi::SamplerMipmapMode::LINEAR))
                    }
                    GL_LINEAR_MIPMAP_LINEAR => {
                        (ffi::Filter::LINEAR, Some(ffi::SamplerMipmapMode::LINEAR))
                    }
                    _ => return,
                };
                s.min = min;
                s.mip = mip;
            }
            GL_TEXTURE_WRAP_S => (s.wrap_s, t.clamp_s) = wrap(value),
            GL_TEXTURE_WRAP_T => (s.wrap_t, t.clamp_t) = wrap(value),
            _ => {}
        }
    }
}

/// Pixels as given to glTexImage2D, unpacked (alignment 4) to RGBA8.
unsafe fn to_rgba(w: usize, h: usize, format: u32, pixels: *const c_void) -> Option<Vec<u8>> {
    let comps = match format {
        GL_RGBA => 4,
        GL_RGB => 3,
        GL_LUMINANCE | GL_ALPHA => 1,
        _ => return None,
    };
    if pixels.is_null() {
        return Some(vec![0; w * h * 4]);
    }
    let src = pixels as *const u8;
    if comps == 4 {
        return Some(std::slice::from_raw_parts(src, w * h * 4).to_vec());
    }
    let stride = (w * comps + 3) & !3;
    let mut out = Vec::with_capacity(w * h * 4);
    for row in 0..h {
        let r = std::slice::from_raw_parts(src.add(row * stride), w * comps);
        for p in r.chunks_exact(comps) {
            match format {
                GL_RGB => out.extend_from_slice(&[p[0], p[1], p[2], 255]),
                GL_LUMINANCE => out.extend_from_slice(&[p[0], p[0], p[0], 255]),
                _ => out.extend_from_slice(&[0, 0, 0, p[0]]),
            }
        }
    }
    Some(out)
}

// ---- the C entry points ------------------------------------------------------

macro_rules! with_gl {
    ($g:ident => $body:expr) => {
        unsafe {
            if let Some($g) = gl() {
                $body
            }
        }
    };
}

extern "C" fn gl_alpha_func(func: u32, r: f32) {
    with_gl!(g => { g.alpha_func = func; g.alpha_ref = r.clamp(0.0, 1.0); });
}
extern "C" fn gl_array_element(i: i32) {
    with_gl!(g => if g.begun.is_some() && i >= 0 {
        let v = g.fetch(i as usize);
        g.immediate.push(v);
    });
}
extern "C" fn gl_begin(mode: u32) {
    with_gl!(g => {
        if g.begun.is_some() {
            g.set_error(GL_INVALID_OPERATION);
        } else {
            g.begun = Some(mode);
            g.immediate.clear();
        }
    });
}
extern "C" fn gl_bind_texture(_target: u32, name: u32) {
    with_gl!(g => {
        g.textures.entry(name).or_insert_with(Texture::new);
        let u = g.active_unit;
        g.units[u].bound = name;
    });
}
extern "C" fn gl_blend_func(src: u32, dst: u32) {
    with_gl!(g => { g.blend_src = src; g.blend_dst = dst; });
}
extern "C" fn gl_call_list(_list: u32) {}
extern "C" fn gl_clear(mask: u32) {
    with_gl!(g => g.clear(mask));
}
extern "C" fn gl_clear_color(r: f32, gr: f32, b: f32, a: f32) {
    with_gl!(g => g.clear_color = [r, gr, b, a]);
}
extern "C" fn gl_clear_depth(d: f64) {
    with_gl!(g => g.clear_depth = d as f32);
}
extern "C" fn gl_clear_stencil(s: i32) {
    with_gl!(g => g.clear_stencil = s);
}
extern "C" fn gl_clip_plane(plane: u32, eq: *const f64) {
    with_gl!(g => if plane == GL_CLIP_PLANE0 && !eq.is_null() {
        let p: [f32; 4] = std::array::from_fn(|i| *eq.add(i) as f32);
        // GL keeps the plane in eye space
        let inv = invert(g.modelview.last().unwrap());
        g.clip_plane = plane_times(&p, &inv);
    });
}
extern "C" fn gl_color3f(r: f32, gr: f32, b: f32) {
    with_gl!(g => g.current_color = [r, gr, b, 1.0].map(|c| c.clamp(0.0, 1.0)));
}
extern "C" fn gl_color4f(r: f32, gr: f32, b: f32, a: f32) {
    with_gl!(g => g.current_color = [r, gr, b, a].map(|c| c.clamp(0.0, 1.0)));
}
extern "C" fn gl_color4ubv(v: *const u8) {
    with_gl!(g => if !v.is_null() {
        g.current_color = std::array::from_fn(|i| *v.add(i) as f32 / 255.0);
    });
}
extern "C" fn gl_color_mask(r: u8, gr: u8, b: u8, a: u8) {
    with_gl!(g => g.color_mask = (r != 0) as u8 | ((gr != 0) as u8) << 1 | ((b != 0) as u8) << 2 | ((a != 0) as u8) << 3);
}
extern "C" fn gl_color_pointer(size: i32, ty: u32, stride: i32, ptr: *const c_void) {
    with_gl!(g => g.colors = Array { enabled: g.colors.enabled, size, ty, stride, ptr: ptr as *const u8 });
}
extern "C" fn gl_cull_face(mode: u32) {
    with_gl!(g => g.cull_face = mode);
}
extern "C" fn gl_delete_textures(n: i32, names: *const u32) {
    with_gl!(g => if !names.is_null() {
        for i in 0..n.max(0) as usize {
            let name = *names.add(i);
            if let Some(t) = g.textures.remove(&name) {
                g.vk.delete_texture(t);
            }
            for u in g.units.iter_mut() {
                if u.bound == name {
                    u.bound = 0;
                }
            }
        }
    });
}
extern "C" fn gl_depth_func(func: u32) {
    with_gl!(g => g.depth_func = func);
}
extern "C" fn gl_depth_mask(on: u8) {
    with_gl!(g => g.depth_mask = on != 0);
}
extern "C" fn gl_depth_range(n: f64, f: f64) {
    with_gl!(g => g.depth_range = (n.clamp(0.0, 1.0) as f32, f.clamp(0.0, 1.0) as f32));
}
extern "C" fn gl_disable(cap: u32) {
    with_gl!(g => g.enable(cap, false));
}
extern "C" fn gl_disable_client_state(array: u32) {
    with_gl!(g => g.client_state(array, false));
}
extern "C" fn gl_draw_buffer(_mode: u32) {}
extern "C" fn gl_draw_elements(mode: u32, count: i32, ty: u32, indices: *const c_void) {
    with_gl!(g => g.draw_elements(mode, count, ty, indices));
}
extern "C" fn gl_enable(cap: u32) {
    with_gl!(g => g.enable(cap, true));
}
extern "C" fn gl_enable_client_state(array: u32) {
    with_gl!(g => g.client_state(array, true));
}
extern "C" fn gl_end() {
    with_gl!(g => g.end());
}
extern "C" fn gl_finish() {
    with_gl!(g => g.vk.flush_and_wait());
}
extern "C" fn gl_flush() {}
extern "C" fn gl_get_error() -> u32 {
    unsafe {
        match gl() {
            Some(g) => std::mem::replace(&mut g.error, GL_NO_ERROR),
            None => GL_NO_ERROR,
        }
    }
}
extern "C" fn gl_get_integerv(pname: u32, out: *mut i32) {
    with_gl!(g => if !out.is_null() {
        *out = match pname {
            GL_MAX_TEXTURE_SIZE => g.vk.max_texture_size().min(i32::MAX as u32) as i32,
            GL_MAX_TEXTURE_UNITS_ARB => 2,
            _ => {
                g.set_error(GL_INVALID_ENUM);
                0
            }
        };
    });
}
extern "C" fn gl_get_string(name: u32) -> *const u8 {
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
extern "C" fn gl_line_width(w: f32) {
    with_gl!(g => g.line_width = w.max(1.0));
}
extern "C" fn gl_load_identity() {
    with_gl!(g => *g.top() = IDENTITY);
}
extern "C" fn gl_load_matrixf(m: *const f32) {
    with_gl!(g => if !m.is_null() {
        *g.top() = std::array::from_fn(|i| *m.add(i));
    });
}
extern "C" fn gl_matrix_mode(mode: u32) {
    with_gl!(g => g.matrix_mode = mode);
}
extern "C" fn gl_ortho(l: f64, r: f64, b: f64, t: f64, n: f64, f: f64) {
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
extern "C" fn gl_polygon_mode(_face: u32, mode: u32) {
    with_gl!(g => g.polygon_line = mode == GL_LINE);
}
extern "C" fn gl_polygon_offset(factor: f32, units: f32) {
    with_gl!(g => g.offset = (factor, units));
}
extern "C" fn gl_pop_matrix() {
    with_gl!(g => {
        if g.matrix().len() > 1 {
            g.matrix().pop();
        } else {
            g.set_error(GL_STACK_UNDERFLOW);
        }
    });
}
extern "C" fn gl_push_matrix() {
    with_gl!(g => {
        let top = *g.top();
        if g.matrix().len() < 32 {
            g.matrix().push(top);
        } else {
            g.set_error(GL_STACK_OVERFLOW);
        }
    });
}
extern "C" fn gl_read_pixels(
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    format: u32,
    ty: u32,
    out: *mut c_void,
) {
    with_gl!(g => g.read_pixels(x, y, w, h, format, ty, out));
}
extern "C" fn gl_scissor(x: i32, y: i32, w: i32, h: i32) {
    with_gl!(g => g.scissor = [x, y, w, h]);
}
extern "C" fn gl_shade_model(_mode: u32) {}
extern "C" fn gl_stencil_func(func: u32, r: i32, mask: u32) {
    with_gl!(g => { g.stencil_func = func; g.stencil_ref = r; g.stencil_value_mask = mask; });
}
extern "C" fn gl_stencil_mask(mask: u32) {
    with_gl!(g => g.stencil_write_mask = mask);
}
extern "C" fn gl_stencil_op(fail: u32, zfail: u32, zpass: u32) {
    with_gl!(g => g.stencil_ops = (fail, zfail, zpass));
}
extern "C" fn gl_tex_coord2f(s: f32, t: f32) {
    with_gl!(g => g.units[0].current_tc = [s, t]);
}
extern "C" fn gl_tex_coord2fv(v: *const f32) {
    with_gl!(g => if !v.is_null() { g.units[0].current_tc = [*v, *v.add(1)]; });
}
extern "C" fn gl_tex_coord_pointer(size: i32, ty: u32, stride: i32, ptr: *const c_void) {
    with_gl!(g => {
        let u = g.client_unit;
        let enabled = g.units[u].coords.enabled;
        g.units[u].coords = Array { enabled, size, ty, stride, ptr: ptr as *const u8 };
    });
}
extern "C" fn gl_tex_envf(_target: u32, pname: u32, value: f32) {
    with_gl!(g => if pname == GL_TEXTURE_ENV_MODE {
        let u = g.active_unit;
        g.units[u].env = value as u32;
    });
}
extern "C" fn gl_tex_image_2d(
    _target: u32,
    level: i32,
    internal: i32,
    w: i32,
    h: i32,
    _border: i32,
    format: u32,
    ty: u32,
    pixels: *const c_void,
) {
    with_gl!(g => g.tex_image(level, internal, w, h, format, ty, pixels));
}
extern "C" fn gl_tex_parameterf(_target: u32, pname: u32, value: f32) {
    with_gl!(g => g.tex_parameter(pname, value as u32));
}
extern "C" fn gl_tex_parameteri(_target: u32, pname: u32, value: i32) {
    with_gl!(g => g.tex_parameter(pname, value as u32));
}
extern "C" fn gl_tex_parameterfv(_target: u32, pname: u32, v: *const f32) {
    with_gl!(g => if !v.is_null() {
        if pname == GL_TEXTURE_BORDER_COLOR {
            let name = g.units[g.active_unit].bound;
            let t = g.textures.entry(name).or_insert_with(Texture::new);
            // Vulkan has fixed border colours: white or transparent black
            t.sampler.border_white = (0..4).all(|i| *v.add(i) >= 0.5);
        } else {
            g.tex_parameter(pname, *v as u32);
        }
    });
}
extern "C" fn gl_tex_sub_image_2d(
    _target: u32,
    level: i32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    format: u32,
    ty: u32,
    pixels: *const c_void,
) {
    with_gl!(g => g.tex_sub_image(level, x, y, w, h, format, ty, pixels));
}
extern "C" fn gl_translatef(x: f32, y: f32, z: f32) {
    with_gl!(g => {
        let mut t = IDENTITY;
        t[12] = x;
        t[13] = y;
        t[14] = z;
        let m = mul(g.top(), &t);
        *g.top() = m;
    });
}
extern "C" fn gl_vertex2f(x: f32, y: f32) {
    with_gl!(g => g.vertex([x, y, 0.0]));
}
extern "C" fn gl_vertex3f(x: f32, y: f32, z: f32) {
    with_gl!(g => g.vertex([x, y, z]));
}
extern "C" fn gl_vertex3fv(v: *const f32) {
    with_gl!(g => if !v.is_null() { g.vertex([*v, *v.add(1), *v.add(2)]); });
}
extern "C" fn gl_vertex_pointer(size: i32, ty: u32, stride: i32, ptr: *const c_void) {
    with_gl!(g => g.vertices = Array { enabled: g.vertices.enabled, size, ty, stride, ptr: ptr as *const u8 });
}
extern "C" fn gl_viewport(x: i32, y: i32, w: i32, h: i32) {
    with_gl!(g => g.viewport = [x, y, w, h]);
}
extern "C" fn gl_active_texture_arb(texture: u32) {
    with_gl!(g => if let Some(u) = g.unit_index(texture) { g.active_unit = u; });
}
extern "C" fn gl_client_active_texture_arb(texture: u32) {
    with_gl!(g => if let Some(u) = g.unit_index(texture) { g.client_unit = u; });
}
extern "C" fn gl_multi_tex_coord2f_arb(texture: u32, s: f32, t: f32) {
    with_gl!(g => if let Some(u) = g.unit_index(texture) { g.units[u].current_tc = [s, t]; });
}
extern "C" fn gl_lock_arrays_ext(first: i32, count: i32) {
    with_gl!(g => g.locked = Some((first, count)));
}
extern "C" fn gl_unlock_arrays_ext() {
    with_gl!(g => g.locked = None);
}
/// Everything else in GL 1.1: does nothing and returns 0.
extern "C" fn gl_unimplemented() -> usize {
    0
}

pub fn proc_address(name: &[u8]) -> *const c_void {
    let f: *const c_void = match name {
        b"glAlphaFunc" => gl_alpha_func as *const c_void,
        b"glArrayElement" => gl_array_element as *const c_void,
        b"glBegin" => gl_begin as *const c_void,
        b"glBindTexture" => gl_bind_texture as *const c_void,
        b"glBlendFunc" => gl_blend_func as *const c_void,
        b"glCallList" => gl_call_list as *const c_void,
        b"glClear" => gl_clear as *const c_void,
        b"glClearColor" => gl_clear_color as *const c_void,
        b"glClearDepth" => gl_clear_depth as *const c_void,
        b"glClearStencil" => gl_clear_stencil as *const c_void,
        b"glClipPlane" => gl_clip_plane as *const c_void,
        b"glColor3f" => gl_color3f as *const c_void,
        b"glColor4f" => gl_color4f as *const c_void,
        b"glColor4ubv" => gl_color4ubv as *const c_void,
        b"glColorMask" => gl_color_mask as *const c_void,
        b"glColorPointer" => gl_color_pointer as *const c_void,
        b"glCullFace" => gl_cull_face as *const c_void,
        b"glDeleteTextures" => gl_delete_textures as *const c_void,
        b"glDepthFunc" => gl_depth_func as *const c_void,
        b"glDepthMask" => gl_depth_mask as *const c_void,
        b"glDepthRange" => gl_depth_range as *const c_void,
        b"glDisable" => gl_disable as *const c_void,
        b"glDisableClientState" => gl_disable_client_state as *const c_void,
        b"glDrawBuffer" => gl_draw_buffer as *const c_void,
        b"glDrawElements" => gl_draw_elements as *const c_void,
        b"glEnable" => gl_enable as *const c_void,
        b"glEnableClientState" => gl_enable_client_state as *const c_void,
        b"glEnd" => gl_end as *const c_void,
        b"glFinish" => gl_finish as *const c_void,
        b"glFlush" => gl_flush as *const c_void,
        b"glGetError" => gl_get_error as *const c_void,
        b"glGetIntegerv" => gl_get_integerv as *const c_void,
        b"glGetString" => gl_get_string as *const c_void,
        b"glLineWidth" => gl_line_width as *const c_void,
        b"glLoadIdentity" => gl_load_identity as *const c_void,
        b"glLoadMatrixf" => gl_load_matrixf as *const c_void,
        b"glMatrixMode" => gl_matrix_mode as *const c_void,
        b"glOrtho" => gl_ortho as *const c_void,
        b"glPolygonMode" => gl_polygon_mode as *const c_void,
        b"glPolygonOffset" => gl_polygon_offset as *const c_void,
        b"glPopMatrix" => gl_pop_matrix as *const c_void,
        b"glPushMatrix" => gl_push_matrix as *const c_void,
        b"glReadPixels" => gl_read_pixels as *const c_void,
        b"glScissor" => gl_scissor as *const c_void,
        b"glShadeModel" => gl_shade_model as *const c_void,
        b"glStencilFunc" => gl_stencil_func as *const c_void,
        b"glStencilMask" => gl_stencil_mask as *const c_void,
        b"glStencilOp" => gl_stencil_op as *const c_void,
        b"glTexCoord2f" => gl_tex_coord2f as *const c_void,
        b"glTexCoord2fv" => gl_tex_coord2fv as *const c_void,
        b"glTexCoordPointer" => gl_tex_coord_pointer as *const c_void,
        b"glTexEnvf" => gl_tex_envf as *const c_void,
        b"glTexImage2D" => gl_tex_image_2d as *const c_void,
        b"glTexParameterf" => gl_tex_parameterf as *const c_void,
        b"glTexParameteri" => gl_tex_parameteri as *const c_void,
        b"glTexParameterfv" => gl_tex_parameterfv as *const c_void,
        b"glTexSubImage2D" => gl_tex_sub_image_2d as *const c_void,
        b"glTranslatef" => gl_translatef as *const c_void,
        b"glVertex2f" => gl_vertex2f as *const c_void,
        b"glVertex3f" => gl_vertex3f as *const c_void,
        b"glVertex3fv" => gl_vertex3fv as *const c_void,
        b"glVertexPointer" => gl_vertex_pointer as *const c_void,
        b"glViewport" => gl_viewport as *const c_void,
        b"glActiveTextureARB" => gl_active_texture_arb as *const c_void,
        b"glClientActiveTextureARB" => gl_client_active_texture_arb as *const c_void,
        b"glMultiTexCoord2fARB" => gl_multi_tex_coord2f_arb as *const c_void,
        b"glLockArraysEXT" => gl_lock_arrays_ext as *const c_void,
        b"glUnlockArraysEXT" => gl_unlock_arrays_ext as *const c_void,
        _ => {
            // core GL 1.1 the renderer never calls: harmless no-ops;
            // extensions we don't have: absent, so they are not used
            let ext = [&b"ARB"[..], b"EXT", b"SGIS", b"NV", b"ATI", b"KHR"]
                .iter()
                .any(|s| name.ends_with(s));
            if name.starts_with(b"gl") && !name.starts_with(b"glX") && !ext {
                gl_unimplemented as *const c_void
            } else {
                std::ptr::null()
            }
        }
    };
    f
}

#[cfg(test)]
mod tests {
    use super::UBYTE_FLOAT;

    #[test]
    fn ubyte_table_is_the_division() {
        for b in 0..=255u8 {
            let runtime = std::hint::black_box(b) as f32 / std::hint::black_box(255.0f32);
            assert_eq!(UBYTE_FLOAT[b as usize].to_bits(), runtime.to_bits(), "byte {b}");
        }
    }
}
