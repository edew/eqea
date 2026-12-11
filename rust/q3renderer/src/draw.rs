//! The back end's draws: their vertices, in q3vk's form. The C pointed GL
//! at arrays (tess.xyz, svars.colors, ...) and called glDrawElements, or
//! gave vertices one at a time between glBegin and glEnd; here each draw
//! makes its vertices and hands them to q3vk whole.
//!
//! A vertex the C gave no colour or texture coordinate for has the current
//! one, glColor's and glTexCoord's, which glState keeps.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_init::glState;
use q3shared::global::Global;
pub(crate) use q3vk::Vertex;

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
    glState.color = [r, g, b, a].map(|c| c.clamp(0.0, 1.0));
}

/// glTexCoord2f: unit 0's coordinate for the vertices that have none
pub(crate) unsafe fn set_texcoord(s: f32, t: f32) {
    glState.texCoord = [s, t];
}

/// glVertex: a vertex with the current colour and texture coordinate
pub(crate) unsafe fn vertex(pos: [f32; 3]) -> Vertex {
    Vertex { pos, color: glState.color, tc0: glState.texCoord, tc1: [0.0; 2] }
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
    q3vk::draw(matches!(prim, Prim::Lines), verts, idx);
}

/// glDrawElements(GL_TRIANGLES) of `indexes` into the `numVertexes`
/// vertices `vertex` gives
pub(crate) unsafe fn draw_elements(numVertexes: usize, indexes: &[glIndex_t], vertex: impl Fn(usize) -> Vertex) {
    let s = SCRATCH.get();
    s.verts.clear();
    s.verts.extend((0..numVertexes).map(vertex));
    q3vk::draw(false, &s.verts, &indexes[..indexes.len() / 3 * 3]);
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
