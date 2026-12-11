//! The back end's draws, in q3vk's form. The C set GL's state, pointed GL
//! at arrays (tess.xyz, svars.colors, ...) and called glDrawElements, or
//! gave vertices one at a time between glBegin and glEnd. Here glState.gl
//! ([`Gl`]) keeps what GL kept, the back end sets its fields where the C
//! called GL, and each draw makes its vertices and hands them to q3vk whole
//! with that state in Vulkan's terms.
//!
//! A vertex the C gave no colour or texture coordinate for has the current
//! one, glColor's and glTexCoord's.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_init::{glConfig, glState};
use q3shared::global::Global;
use q3vk::vk;
pub(crate) use q3vk::Vertex;
use std::ptr::addr_of;

/// A column-major 4x4 matrix, as GL keeps them
pub(crate) type Mat = [f32; 16];

pub(crate) const IDENTITY: Mat = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// A texture unit: glEnable(GL_TEXTURE_2D), glBindTexture and glTexEnv's
/// mode
#[derive(Clone, Copy)]
pub(crate) struct Unit {
    pub enabled: bool,
    pub bound: GLuint,
    pub env: GLenum,
}

/// The state the C kept in GL, as GL 1.x has it after the window is made;
/// the back end sets it field by field where the C called GL. The active
/// texture unit is glState.currenttmu.
#[derive(Clone, Copy)]
pub(crate) struct Gl {
    pub units: [Unit; 2],
    /// glColor and unit 0's glTexCoord
    pub color: [f32; 4],
    pub texCoord: [f32; 2],

    pub blend: bool,
    pub blend_src: GLenum,
    pub blend_dst: GLenum,
    pub depth_test: bool,
    pub depth_func: GLenum,
    pub depth_mask: bool,
    pub depth_range: (f32, f32),
    pub cull: bool,
    pub cull_face: GLenum,
    /// glPolygonMode GL_LINE
    pub polygon_line: bool,
    /// GL_POLYGON_OFFSET_FILL, and glPolygonOffset's factor and units
    pub offset_fill: bool,
    pub offset: (f32, f32),
    pub alpha_test: bool,
    pub alpha_func: GLenum,
    pub alpha_ref: f32,
    /// glColorMask: the renderer writes all of a colour or none
    pub color_mask: bool,
    pub stencil_test: bool,
    pub stencil_func: GLenum,
    pub stencil_ref: i32,
    pub stencil_value_mask: u32,
    pub stencil_write_mask: u32,
    /// glStencilOp's fail, zfail and zpass
    pub stencil_ops: (GLenum, GLenum, GLenum),
    pub scissor_test: bool,
    /// GL_CLIP_PLANE0 when on, in eye space as GL keeps it
    pub clip_plane: Option<[f32; 4]>,
    pub clear_color: [f32; 4],
    /// glViewport and glScissor, from the bottom left; the frame's size
    /// when the window is made (InitOpenGL)
    pub viewport: [i32; 4],
    pub scissor: [i32; 4],
    pub line_width: f32,
    pub projection: Mat,
    pub modelview: Mat,
}

impl Gl {
    pub const fn new() -> Gl {
        let unit = Unit { enabled: false, bound: 0, env: GL_MODULATE };
        Gl {
            units: [unit; 2],
            color: [1.0; 4],
            texCoord: [0.0; 2],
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
            color_mask: true,
            stencil_test: false,
            stencil_func: GL_ALWAYS,
            stencil_ref: 0,
            stencil_value_mask: !0,
            stencil_write_mask: !0,
            stencil_ops: (GL_KEEP, GL_KEEP, GL_KEEP),
            scissor_test: false,
            clip_plane: None,
            clear_color: [0.0; 4],
            viewport: [0; 4],
            scissor: [0; 4],
            line_width: 1.0,
            projection: IDENTITY,
            modelview: IDENTITY,
        }
    }
}

/// The GL state
#[inline]
pub(crate) unsafe fn gl() -> &'static mut Gl {
    &mut *std::ptr::addr_of_mut!(glState!().gl)
}

/// glEnable/glDisable(GL_TEXTURE_2D) on the selected unit
pub(crate) unsafe fn texture_2d(on: bool) {
    gl().units[glState!().currenttmu as usize].enabled = on;
}

/// a * b
pub(crate) fn mul(a: &Mat, b: &Mat) -> Mat {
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

/// b as f32 / 255.0 for every byte: a colour array's conversion, the same
/// bits without a division per component
static UBYTE_FLOAT: [f32; 256] = {
    let mut t = [0.0; 256];
    let mut i = 0;
    while i < 256 {
        t[i] = i as f32 / 255.0;
        i += 1;
    }
    t
};

/// An RGBA8 colour as the shaders read it
#[inline]
pub(crate) fn color_ub(c: [u8; 4]) -> [f32; 4] {
    c.map(|b| UBYTE_FLOAT[b as usize])
}

/// glColor4f: the colour of the vertices that have none of their own
pub(crate) unsafe fn set_color(r: f32, g: f32, b: f32, a: f32) {
    gl().color = [r, g, b, a].map(|c| c.clamp(0.0, 1.0));
}

/// glTexCoord2f: unit 0's coordinate for the vertices that have none
pub(crate) unsafe fn set_texcoord(s: f32, t: f32) {
    gl().texCoord = [s, t];
}

/// glVertex: a vertex with the current colour and texture coordinate
pub(crate) unsafe fn vertex(pos: [f32; 3]) -> Vertex {
    let g = gl();
    Vertex { pos, color: g.color, tc0: g.texCoord, tc1: [0.0; 2] }
}

/// What glBegin drew
#[derive(Clone, Copy)]
pub(crate) enum Prim {
    Lines,
    TriangleStrip,
    /// a convex polygon, drawn as a fan from its first vertex
    Polygon,
    Quads,
}

struct Scratch {
    verts: Vec<Vertex>,
    idx: Vec<u32>,
}

static SCRATCH: Global<Scratch> = Global::new(Scratch { verts: Vec::new(), idx: Vec::new() });

/// glBegin(prim), `verts`, glEnd()
pub(crate) unsafe fn draw_prim(prim: Prim, verts: &[Vertex]) {
    let s = SCRATCH.get();
    let idx = &mut s.idx;
    idx.clear();
    let n = verts.len() as u32;
    match prim {
        Prim::Lines => idx.extend(0..n / 2 * 2),
        Prim::TriangleStrip => {
            for i in 2..n {
                if i % 2 == 0 {
                    idx.extend([i - 2, i - 1, i]);
                } else {
                    idx.extend([i - 1, i - 2, i]);
                }
            }
        }
        Prim::Polygon => {
            for i in 2..n {
                idx.extend([0, i - 1, i]);
            }
        }
        Prim::Quads => {
            for b in (0..n / 4).map(|q| q * 4) {
                idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
            }
        }
    }
    q3vk::draw(&draw_state(matches!(prim, Prim::Lines)), verts, idx);
}

/// glDrawElements(GL_TRIANGLES) of `indexes` into the `numVertexes`
/// vertices `vertex` gives
pub(crate) unsafe fn draw_elements(numVertexes: usize, indexes: &[glIndex_t], vertex: impl Fn(usize) -> Vertex) {
    let s = SCRATCH.get();
    s.verts.clear();
    s.verts.extend((0..numVertexes).map(vertex));
    q3vk::draw(&draw_state(false), &s.verts, &indexes[..indexes.len() / 3 * 3]);
}

/// The inverse of m, or the identity if it has none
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

/// Plane p (a row vector) carried through m: p * m
fn plane_times(p: &[f32; 4], m: &Mat) -> [f32; 4] {
    std::array::from_fn(|j| (0..4).map(|i| p[i] * m[j * 4 + i]).sum())
}

/// glClipPlane(GL_CLIP_PLANE0) and glEnable: GL keeps the plane in eye
/// space, through the modelview matrix at the time
pub(crate) unsafe fn clip_plane(eq: [f64; 4]) {
    let p: [f32; 4] = eq.map(|x| x as f32);
    let g = gl();
    g.clip_plane = Some(plane_times(&p, &invert(&g.modelview)));
}

/// glOrtho's matrix
pub(crate) fn ortho(l: f64, r: f64, b: f64, t: f64, n: f64, f: f64) -> Mat {
    #[rustfmt::skip]
    let o = [
        (2.0 / (r - l)) as f32, 0.0, 0.0, 0.0,
        0.0, (2.0 / (t - b)) as f32, 0.0, 0.0,
        0.0, 0.0, (-2.0 / (f - n)) as f32, 0.0,
        (-(r + l) / (r - l)) as f32, (-(t + b) / (t - b)) as f32, (-(f + n) / (f - n)) as f32, 1.0,
    ];
    o
}

/// glTranslatef's matrix
pub(crate) fn translate(x: f32, y: f32, z: f32) -> Mat {
    let mut t = IDENTITY;
    t[12] = x;
    t[13] = y;
    t[14] = z;
    t
}

fn compare_op(f: GLenum) -> vk::CompareOp {
    match f {
        GL_LESS => vk::CompareOp::LESS,
        GL_EQUAL => vk::CompareOp::EQUAL,
        GL_LEQUAL => vk::CompareOp::LESS_OR_EQUAL,
        GL_GREATER => vk::CompareOp::GREATER,
        GL_NOTEQUAL => vk::CompareOp::NOT_EQUAL,
        GL_GEQUAL => vk::CompareOp::GREATER_OR_EQUAL,
        _ => vk::CompareOp::ALWAYS,
    }
}

fn stencil_op(op: GLenum) -> vk::StencilOp {
    match op {
        GL_INCR => vk::StencilOp::INCREMENT_AND_CLAMP,
        GL_DECR => vk::StencilOp::DECREMENT_AND_CLAMP,
        _ => vk::StencilOp::KEEP,
    }
}

/// A glBlendFunc factor. The GL visual Quake asks for has no alpha bits,
/// so destination alpha reads as 1 there; the frame q3vk draws into has
/// alpha, so the factors that read it get their constant values.
fn blend_factor(f: GLenum) -> vk::BlendFactor {
    match f {
        GL_ZERO => vk::BlendFactor::ZERO,
        GL_ONE => vk::BlendFactor::ONE,
        GL_SRC_COLOR => vk::BlendFactor::SRC_COLOR,
        GL_ONE_MINUS_SRC_COLOR => vk::BlendFactor::ONE_MINUS_SRC_COLOR,
        GL_SRC_ALPHA => vk::BlendFactor::SRC_ALPHA,
        GL_ONE_MINUS_SRC_ALPHA => vk::BlendFactor::ONE_MINUS_SRC_ALPHA,
        GL_DST_ALPHA => vk::BlendFactor::ONE,
        GL_ONE_MINUS_DST_ALPHA => vk::BlendFactor::ZERO,
        GL_DST_COLOR => vk::BlendFactor::DST_COLOR,
        GL_ONE_MINUS_DST_COLOR => vk::BlendFactor::ONE_MINUS_DST_COLOR,
        // min(As, 1 - Ad) with Ad = 1
        GL_SRC_ALPHA_SATURATE => vk::BlendFactor::ZERO,
        _ => vk::BlendFactor::ONE,
    }
}

/// The scissor rectangle from the top left: the frame, or glScissor's
/// part of it with GL_SCISSOR_TEST
unsafe fn scissor_rect(g: &Gl) -> vk::Rect2D {
    let (fw, fh) = (glConfig!().vidWidth, glConfig!().vidHeight);
    let (x0, y0, x1, y1) = if g.scissor_test {
        let [x, y, w, h] = g.scissor;
        let top = fh - (y + h);
        (x.max(0), top.max(0), (x + w).min(fw), (top + h).min(fh))
    } else {
        (0, 0, fw, fh)
    };
    vk::Rect2D {
        offset: vk::Offset2D { x: x0, y: y0 },
        extent: vk::Extent2D { width: (x1 - x0).max(0) as u32, height: (y1 - y0).max(0) as u32 },
    }
}

/// The GL state as q3vk takes it, for a draw of triangles or lines
unsafe fn draw_state(lines: bool) -> q3vk::Draw {
    let g = &*addr_of!(glState!().gl);
    let mv = &g.modelview;
    let units = g.units.map(|u| {
        let env = match u.env {
            GL_REPLACE => q3vk::TexEnv::Replace,
            GL_DECAL => q3vk::TexEnv::Decal,
            GL_ADD => q3vk::TexEnv::Add,
            _ => q3vk::TexEnv::Modulate,
        };
        u.enabled.then_some(q3vk::TexUnit { name: u.bound, env })
    });
    let polygon_line = !lines && g.polygon_line;
    let key = q3vk::PipeKey {
        lines,
        blend: g.blend.then(|| (blend_factor(g.blend_src), blend_factor(g.blend_dst))),
        color_mask: if g.color_mask { 0xf } else { 0 },
        depth_test: g.depth_test,
        depth_write: g.depth_test && g.depth_mask,
        depth_op: if g.depth_test { compare_op(g.depth_func) } else { vk::CompareOp::ALWAYS },
        cull: match (g.cull, g.cull_face) {
            (false, _) => vk::CullModeFlags::NONE,
            (true, GL_FRONT) => vk::CullModeFlags::FRONT,
            (true, GL_FRONT_AND_BACK) => vk::CullModeFlags::FRONT_AND_BACK,
            (true, _) => vk::CullModeFlags::BACK,
        },
        polygon_line,
        depth_bias: g.offset_fill && !lines && !polygon_line,
        stencil: g.stencil_test.then(|| q3vk::StencilKey {
            func: compare_op(g.stencil_func),
            fail: stencil_op(g.stencil_ops.0),
            zfail: stencil_op(g.stencil_ops.1),
            zpass: stencil_op(g.stencil_ops.2),
        }),
    };
    let [vx, vy, vw, vh] = g.viewport;
    q3vk::Draw {
        key,
        mvp: mul(&g.projection, mv),
        clip_plane: g.clip_plane.map(|p| plane_times(&p, mv)),
        alpha_func: g.alpha_test.then(|| compare_op(g.alpha_func)),
        alpha_ref: g.alpha_ref,
        // GL counts y from the bottom: flip with a negative height
        viewport: vk::Viewport {
            x: vx as f32,
            y: (glConfig!().vidHeight - vy) as f32,
            width: vw.max(1) as f32,
            height: -(vh.max(1) as f32),
            min_depth: g.depth_range.0,
            max_depth: g.depth_range.1,
        },
        scissor: scissor_rect(g),
        depth_bias: g.offset,
        stencil_ref: g.stencil_ref as u32,
        stencil_compare_mask: g.stencil_value_mask,
        stencil_write_mask: g.stencil_write_mask,
        line_width: g.line_width,
        units,
    }
}

/// glClear of the GL_*_BUFFER_BITs in `mask`, inside the scissor, as the
/// masks let it; depth clears to 1 and stencil to 0
pub(crate) unsafe fn clear(mask: GLbitfield) {
    let g = &*addr_of!(glState!().gl);
    let color = (mask & GL_COLOR_BUFFER_BIT != 0 && g.color_mask).then(|| g.clear_color.map(|c| c.clamp(0.0, 1.0)));
    let depth = (mask & GL_DEPTH_BUFFER_BIT != 0 && g.depth_mask).then_some(1.0);
    let stencil = (mask & GL_STENCIL_BUFFER_BIT != 0 && g.stencil_write_mask != 0).then_some(0);
    q3vk::clear(scissor_rect(g), color, depth, stencil);
}

/// glReadPixels of GL_RGB, GL_RGBA or GL_STENCIL_INDEX bytes: rows from
/// the bottom, each padded to 4 bytes (GL_PACK_ALIGNMENT). Colour has no
/// alpha bits, so alpha reads as 255. Nothing outside the frame is read.
pub(crate) unsafe fn read_pixels(x: i32, y: i32, w: i32, h: i32, format: GLenum, out: *mut u8) {
    let (fw, fh) = (glConfig!().vidWidth, glConfig!().vidHeight);
    if w <= 0 || h <= 0 || x < 0 || y < 0 || x + w > fw || y + h > fh {
        return;
    }
    let (kind, bpp, src_bpp) = match format {
        GL_RGB => (q3vk::ReadKind::Color, 3, 4),
        GL_RGBA => (q3vk::ReadKind::Color, 4, 4),
        _ => (q3vk::ReadKind::Stencil, 1, 1),
    };
    let data = q3vk::read(x as u32, (fh - y - h) as u32, w as u32, h as u32, kind);
    let (w, h) = (w as usize, h as usize);
    if data.len() < w * h * src_bpp {
        return;
    }
    let stride = (w * bpp + 3) & !3;
    for row in 0..h {
        let src = &data[(h - 1 - row) * w * src_bpp..][..w * src_bpp];
        let dst = std::slice::from_raw_parts_mut(out.add(row * stride), w * bpp);
        match bpp {
            3 => {
                for (d, s) in dst.chunks_exact_mut(3).zip(src.chunks_exact(4)) {
                    d.copy_from_slice(&s[..3]);
                }
            }
            4 => {
                for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                    d[..3].copy_from_slice(&s[..3]);
                    d[3] = 255;
                }
            }
            _ => dst.copy_from_slice(src),
        }
    }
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
