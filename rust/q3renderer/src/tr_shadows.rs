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
use crate::shared::*;
use crate::tr_main::Renderer;
use crate::tr_backend::{GL_Bind, GL_State};
use crate::tr_init::{glConfig, r_shadows};

/// tr_shadows.c's file statics, in the [`Renderer`](crate::tr_main::Renderer).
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

pub(crate) unsafe fn R_AddEdgeDef(r: &mut Renderer, i1: c_int, i2: c_int, facing_: c_int) {
    let c = r.shadows.numEdgeDefs[i1 as usize];
    if c == MAX_EDGE_DEFS as c_int {
        return; // overflow
    }
    r.shadows.edgeDefs[i1 as usize][c as usize].i2 = i2;
    r.shadows.edgeDefs[i1 as usize][c as usize].facing = facing_;

    r.shadows.numEdgeDefs[i1 as usize] += 1;
}

pub(crate) unsafe fn R_RenderShadowEdges(r: &mut Renderer) {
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
                qgl().Begin(GL_TRIANGLE_STRIP);
                qgl().Vertex3fv(r.tess.xyz[i as usize].as_ptr());
                qgl().Vertex3fv(r.tess.xyz[(i + r.tess.numVertexes) as usize].as_ptr());
                qgl().Vertex3fv(r.tess.xyz[i2 as usize].as_ptr());
                qgl().Vertex3fv(r.tess.xyz[(i2 + r.tess.numVertexes) as usize].as_ptr());
                qgl().End();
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
pub(crate) unsafe fn RB_ShadowTessEnd(r: &mut Renderer) {
    let mut lightDir = [0f32; 3];

    // we can only do this if we have enough space in the vertex buffers
    if r.tess.numVertexes >= SHADER_MAX_VERTEXES / 2 {
        return;
    }

    if glConfig.stencilBits < 4 {
        return;
    }

    VectorCopy(&(*r.backEnd.currentEntity).lightDir, &mut lightDir);

    // project vertexes away from light direction
    for i in 0..r.tess.numVertexes {
        VectorMA(
            addr_of_mut!(r.tess.xyz[i as usize]),
            -512.0,
            &lightDir,
            addr_of_mut!(r.tess.xyz[(i + r.tess.numVertexes) as usize]),
        );
    }

    // decide which triangles face the light
    Com_Memset(addr_of_mut!(r.shadows.numEdgeDefs) as *mut c_void, 0, 4 * r.tess.numVertexes as usize);

    let numTris = r.tess.numIndexes / 3;
    for i in 0..numTris {
        let mut d1 = [0f32; 3];
        let mut d2 = [0f32; 3];
        let mut normal = [0f32; 3];

        let i1 = r.tess.indexes[(i * 3) as usize] as c_int;
        let i2 = r.tess.indexes[(i * 3 + 1) as usize] as c_int;
        let i3 = r.tess.indexes[(i * 3 + 2) as usize] as c_int;

        let v1 = addr_of_mut!(r.tess.xyz[i1 as usize]) as *mut f32;
        let v2 = addr_of_mut!(r.tess.xyz[i2 as usize]) as *mut f32;
        let v3 = addr_of_mut!(r.tess.xyz[i3 as usize]) as *mut f32;

        VectorSubtract(v2, v1, &mut d1);
        VectorSubtract(v3, v1, &mut d2);
        CrossProduct(&d1, &d2, &mut normal);

        let d = DotProduct(&normal, &lightDir);
        if d > 0.0 {
            r.shadows.facing[i as usize] = 1;
        } else {
            r.shadows.facing[i as usize] = 0;
        }

        // create the edges
        R_AddEdgeDef(r, i1, i2, r.shadows.facing[i as usize]);
        R_AddEdgeDef(r, i2, i3, r.shadows.facing[i as usize]);
        R_AddEdgeDef(r, i3, i1, r.shadows.facing[i as usize]);
    }

    // draw the silhouette edges

    GL_Bind(r, r.tr.whiteImage);
    qgl().Enable(GL_CULL_FACE);
    GL_State((GLS_SRCBLEND_ONE | GLS_DSTBLEND_ZERO) as c_ulong);
    qgl().Color3f(0.2f32, 0.2f32, 0.2f32);

    // don't write to the color buffer
    qgl().ColorMask(GL_FALSE as GLboolean, GL_FALSE as GLboolean, GL_FALSE as GLboolean, GL_FALSE as GLboolean);

    qgl().Enable(GL_STENCIL_TEST);
    qgl().StencilFunc(GL_ALWAYS, 1, 255);

    // mirrors have the culling order reversed
    if r.backEnd.viewParms.isMirror != 0 {
        qgl().CullFace(GL_FRONT);
        qgl().StencilOp(GL_KEEP, GL_KEEP, GL_INCR);

        R_RenderShadowEdges(r);

        qgl().CullFace(GL_BACK);
        qgl().StencilOp(GL_KEEP, GL_KEEP, GL_DECR);

        R_RenderShadowEdges(r);
    } else {
        qgl().CullFace(GL_BACK);
        qgl().StencilOp(GL_KEEP, GL_KEEP, GL_INCR);

        R_RenderShadowEdges(r);

        qgl().CullFace(GL_FRONT);
        qgl().StencilOp(GL_KEEP, GL_KEEP, GL_DECR);

        R_RenderShadowEdges(r);
    }

    // reenable writing to the color buffer
    qgl().ColorMask(GL_TRUE as GLboolean, GL_TRUE as GLboolean, GL_TRUE as GLboolean, GL_TRUE as GLboolean);
}

/// RB_ShadowFinish: darken everything that is is a shadow volume. We have
/// to delay this until everything has been shadowed, because otherwise
/// shadows from different body parts would overlap and double darken.
pub(crate) unsafe fn RB_ShadowFinish(r: &mut Renderer) {
    if r_shadows.get().integer() != 2 {
        return;
    }
    if glConfig.stencilBits < 4 {
        return;
    }
    qgl().Enable(GL_STENCIL_TEST);
    qgl().StencilFunc(GL_NOTEQUAL, 0, 255);

    qgl().Disable(GL_CLIP_PLANE0);
    qgl().Disable(GL_CULL_FACE);

    GL_Bind(r, r.tr.whiteImage);

    qgl().LoadIdentity();

    qgl().Color3f(0.6f32, 0.6f32, 0.6f32);
    GL_State((GLS_DEPTHMASK_TRUE | GLS_SRCBLEND_DST_COLOR | GLS_DSTBLEND_ZERO) as c_ulong);

    //	qglColor3f( 1, 0, 0 );
    //	GL_State( GLS_DEPTHMASK_TRUE | GLS_SRCBLEND_ONE | GLS_DSTBLEND_ZERO );

    qgl().Begin(GL_QUADS);
    qgl().Vertex3f(-100.0, 100.0, -10.0);
    qgl().Vertex3f(100.0, 100.0, -10.0);
    qgl().Vertex3f(100.0, -100.0, -10.0);
    qgl().Vertex3f(-100.0, -100.0, -10.0);
    qgl().End();

    qgl().Color4f(1.0, 1.0, 1.0, 1.0);
    qgl().Disable(GL_STENCIL_TEST);
}

pub(crate) unsafe fn RB_ProjectionShadowDeform(r: &mut Renderer) {
    let mut ground = [0f32; 3];
    let mut light = [0f32; 3];
    let mut lightDir = [0f32; 3];

    let mut xyz = addr_of_mut!(r.tess.xyz) as *mut f32;

    ground[0] = r.backEnd.or.axis[0][2];
    ground[1] = r.backEnd.or.axis[1][2];
    ground[2] = r.backEnd.or.axis[2][2];

    let groundDist = r.backEnd.or.origin[2] - (*r.backEnd.currentEntity).e.shadowPlane;

    VectorCopy(&(*r.backEnd.currentEntity).lightDir, &mut lightDir);
    let mut d = DotProduct(&lightDir, &ground);
    // don't let the shadows get too long or go negative
    if (d as f64) < 0.5 {
        VectorMA_d(addr_of_mut!(lightDir), 0.5 - d as f64, &ground, addr_of_mut!(lightDir));
        d = DotProduct(&lightDir, &ground);
    }
    d = (1.0 / d as f64) as f32;

    light[0] = lightDir[0] * d;
    light[1] = lightDir[1] * d;
    light[2] = lightDir[2] * d;

    for _ in 0..r.tess.numVertexes {
        let h = DotProduct(xyz, &ground) + groundDist;

        *xyz -= light[0] * h;
        *xyz.add(1) -= light[1] * h;
        *xyz.add(2) -= light[2] * h;
        xyz = xyz.add(4);
    }
}
