//! tr_shadows.c: stencil shadow volumes (r_shadows 2: the silhouette
//! edges of a model, extruded away from the light, counted into the
//! stencil buffer, then everything in a volume darkened) and planar
//! projection shadows (r_shadows 3: the `deformVertexes projectionShadow`
//! deform).
//!
//! for a projection shadow:
//!
//!   point[x] += light vector * ( z - shadow plane )
//!   point[y] +=
//!   point[z] = shadow plane
//!
//!   1 0 light[x] / light[z]
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::draw::{draw_prim, set_color, vertex, Prim, IDENTITY};
use crate::shared::*;
use crate::tr_backend::{GL_Bind, GL_State};
use crate::tr_init::r_shadows;
use crate::tr_main::Renderer;

/// tr_shadows.c's file statics, in the [`Renderer`](crate::tr_main::Renderer).
#[derive(Clone)]
pub struct ShadowState {
    pub(crate) edgeDefs: [[edgeDef_t; MAX_EDGE_DEFS]; SHADER_MAX_VERTEXES as usize],
    pub(crate) numEdgeDefs: [c_int; SHADER_MAX_VERTEXES as usize],
    pub(crate) facing: [c_int; (SHADER_MAX_INDEXES / 3) as usize],
}

impl ShadowState {
    pub(crate) const fn new() -> Self {
        ShadowState {
            edgeDefs: [[edgeDef_t { i2: 0, facing: 0 }; MAX_EDGE_DEFS]; SHADER_MAX_VERTEXES as usize],
            numEdgeDefs: [0; SHADER_MAX_VERTEXES as usize],
            facing: [0; (SHADER_MAX_INDEXES / 3) as usize],
        }
    }
}

const MAX_EDGE_DEFS: usize = 32;

pub(crate) fn R_AddEdgeDef(r: &mut Renderer, i1: c_int, i2: c_int, facing_: c_int) {
    let c = r.shadows.numEdgeDefs[i1 as usize];
    if c == MAX_EDGE_DEFS as c_int {
        return; // overflow
    }
    r.shadows.edgeDefs[i1 as usize][c as usize].i2 = i2;
    r.shadows.edgeDefs[i1 as usize][c as usize].facing = facing_;

    r.shadows.numEdgeDefs[i1 as usize] += 1;
}

pub(crate) fn R_RenderShadowEdges(r: &mut Renderer) {
    let mut hit = [0 as c_int; 2];

    // an edge is NOT a silhouette edge if its face doesn't face the light,
    // or if it has a reverse paired edge that also faces the light.
    // A well behaved polyhedron would have exactly two faces for each edge,
    // but lots of models have dangling edges or overfanned edges
    let mut c_edges = 0;
    let mut c_rejected = 0;

    for i in 0..r.tess.numVertexes {
        let c = r.shadows.numEdgeDefs[i as usize];
        for j in 0..c {
            if r.shadows.edgeDefs[i as usize][j as usize].facing == 0 {
                continue;
            }

            hit[0] = 0;
            hit[1] = 0;

            let i2 = r.shadows.edgeDefs[i as usize][j as usize].i2;
            let c2 = r.shadows.numEdgeDefs[i2 as usize];
            for k in 0..c2 {
                if r.shadows.edgeDefs[i2 as usize][k as usize].i2 == i {
                    hit[r.shadows.edgeDefs[i2 as usize][k as usize].facing as usize] += 1;
                }
            }

            // if it doesn't share the edge with another front facing
            // triangle, it is a sil edge
            if hit[1] == 0 {
                let n = r.tess.numVertexes;
                let v = [i, i + n, i2, i2 + n].map(|k| {
                    let p = &r.tess.xyz[k as usize];
                    vertex(&r.glState.gl, [p[0], p[1], p[2]])
                });
                draw_prim(&r.glState.gl, Prim::TriangleStrip, &v);
                c_edges += 1;
            } else {
                c_rejected += 1;
            }
        }
    }
    let _ = (c_edges, c_rejected);
}

/// RB_ShadowTessEnd
///
/// triangleFromEdge[ v1 ][ v2 ]
///
///   set triangle from edge( v1, v2, tri )
///   if ( facing[ triangleFromEdge[ v1 ][ v2 ] ] && !facing[ triangleFromEdge[ v2 ][ v1 ] ) {
///   }
pub(crate) fn RB_ShadowTessEnd(r: &mut Renderer) {
    let mut lightDir = [0f32; 3];

    // we can only do this if we have enough space in the vertex buffers
    if r.tess.numVertexes >= SHADER_MAX_VERTEXES / 2 {
        return;
    }

    VectorCopy(&r.backEndData.entities[r.backEnd.currentEntity].lightDir, &mut lightDir);

    // project vertexes away from light direction
    for i in 0..r.tess.numVertexes {
        let v = r.tess.xyz[i as usize];
        let mut p = [0f32; 3];
        VectorMA(&first3(&v), -512.0, &lightDir, &mut p);
        set3(&mut r.tess.xyz[(i + r.tess.numVertexes) as usize], &p);
    }

    // decide which triangles face the light
    r.shadows.numEdgeDefs[..r.tess.numVertexes as usize].fill(0);

    let numTris = r.tess.numIndexes / 3;
    for i in 0..numTris {
        let mut d1 = [0f32; 3];
        let mut d2 = [0f32; 3];
        let mut normal = [0f32; 3];

        let i1 = r.tess.indexes[(i * 3) as usize] as c_int;
        let i2 = r.tess.indexes[(i * 3 + 1) as usize] as c_int;
        let i3 = r.tess.indexes[(i * 3 + 2) as usize] as c_int;

        let v1 = r.tess.xyz[i1 as usize];
        let v2 = r.tess.xyz[i2 as usize];
        let v3 = r.tess.xyz[i3 as usize];

        VectorSubtract(&first3(&v2), &first3(&v1), &mut d1);
        VectorSubtract(&first3(&v3), &first3(&v1), &mut d2);
        CrossProduct(&d1, &d2, &mut normal);

        let d = DotProduct(&normal, &lightDir);
        if d > 0.0 {
            r.shadows.facing[i as usize] = 1;
        } else {
            r.shadows.facing[i as usize] = 0;
        }

        // create the edges
        let facing = r.shadows.facing[i as usize];
        R_AddEdgeDef(r, i1, i2, facing);
        R_AddEdgeDef(r, i2, i3, facing);
        R_AddEdgeDef(r, i3, i1, facing);
    }

    // draw the silhouette edges

    GL_Bind(r, Some(r.tr.whiteImage));
    r.glState.gl.cull = true;
    GL_State(r, (GLS_SRCBLEND_ONE | GLS_DSTBLEND_ZERO) as c_ulong);
    set_color(&mut r.glState.gl, 0.2f32, 0.2f32, 0.2f32, 1.0);

    // don't write to the color buffer
    r.glState.gl.color_mask = false;

    let g = &mut r.glState.gl;
    g.stencil_test = true;
    (g.stencil_func, g.stencil_ref, g.stencil_value_mask) = (CompareFunction::Always, 1, 255);

    // the front faces increment and the back faces decrement; mirrors
    // have the culling order reversed
    let (first, second) = if r.backEnd.viewParms.isMirror != 0 { (Face::Front, Face::Back) } else { (Face::Back, Face::Front) };
    (r.glState.gl.cull_face, r.glState.gl.stencil_ops) = (first, (StencilOperation::Keep, StencilOperation::Keep, StencilOperation::IncrementClamp));
    R_RenderShadowEdges(r);
    (r.glState.gl.cull_face, r.glState.gl.stencil_ops) = (second, (StencilOperation::Keep, StencilOperation::Keep, StencilOperation::DecrementClamp));
    R_RenderShadowEdges(r);

    // reenable writing to the color buffer
    r.glState.gl.color_mask = true;
}

/// RB_ShadowFinish: darken everything that is is a shadow volume. We have
/// to delay this until everything has been shadowed, because otherwise
/// shadows from different body parts would overlap and double darken.
pub(crate) fn RB_ShadowFinish(r: &mut Renderer) {
    if r_shadows.get().integer() != 2 {
        return;
    }
    let g = &mut r.glState.gl;
    g.stencil_test = true;
    (g.stencil_func, g.stencil_ref, g.stencil_value_mask) = (CompareFunction::NotEqual, 0, 255);

    g.clip_plane = None;
    g.cull = false;

    GL_Bind(r, Some(r.tr.whiteImage));

    r.glState.gl.modelview = IDENTITY;

    set_color(&mut r.glState.gl, 0.6f32, 0.6f32, 0.6f32, 1.0);
    GL_State(r, (GLS_DEPTHMASK_TRUE | GLS_SRCBLEND_DST_COLOR | GLS_DSTBLEND_ZERO) as c_ulong);

    //	qglColor3f( 1, 0, 0 );
    //	GL_State( GLS_DEPTHMASK_TRUE | GLS_SRCBLEND_ONE | GLS_DSTBLEND_ZERO );

    let quad = [[-100.0, 100.0, -10.0], [100.0, 100.0, -10.0], [100.0, -100.0, -10.0], [-100.0, -100.0, -10.0]];
    draw_prim(&r.glState.gl, Prim::Quads, &quad.map(|p| vertex(&r.glState.gl, p)));

    set_color(&mut r.glState.gl, 1.0, 1.0, 1.0, 1.0);
    r.glState.gl.stencil_test = false;
}

pub(crate) fn RB_ProjectionShadowDeform(r: &mut Renderer) {
    let mut ground = [0f32; 3];
    let mut light = [0f32; 3];
    let mut lightDir = [0f32; 3];

    ground[0] = r.backEnd.or.axis[0][2];
    ground[1] = r.backEnd.or.axis[1][2];
    ground[2] = r.backEnd.or.axis[2][2];

    let ent = &r.backEndData.entities[r.backEnd.currentEntity];
    let groundDist = r.backEnd.or.origin[2] - ent.e.shadowPlane;

    VectorCopy(&ent.lightDir, &mut lightDir);
    let mut d = DotProduct(&lightDir, &ground);
    // don't let the shadows get too long or go negative
    if (d as f64) < 0.5 {
        let ld = lightDir;
        VectorMA_d(&ld, 0.5 - d as f64, &ground, &mut lightDir);
        d = DotProduct(&lightDir, &ground);
    }
    d = (1.0 / d as f64) as f32;

    light[0] = lightDir[0] * d;
    light[1] = lightDir[1] * d;
    light[2] = lightDir[2] * d;

    for i in 0..r.tess.numVertexes as usize {
        let xyz = &mut r.tess.xyz[i];
        let h = DotProduct(&first3(xyz), &ground) + groundDist;

        xyz[0] -= light[0] * h;
        xyz[1] -= light[1] * h;
        xyz[2] -= light[2] * h;
    }
}
