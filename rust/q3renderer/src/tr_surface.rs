//! tr_surface.c: the back end's tesselation of each surface type into the
//! `tess` arrays (faces, grids, triangle soups, polys, md3 meshes, sprites,
//! beams, rails, lightning), and `rb_surface` (the C's rb_surfaceTable), which the back end
//! indexes by the surface type.
//!
//! THIS ENTIRE FILE IS BACK END: backEnd.currentEntity is valid,
//! Tess_Begin has already been called for the surface's shader, the
//! modelview matrix is set. It is safe to actually issue drawing commands
//! here if you don't want to use the shader system.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_animation::RB_SurfaceAnim;
use crate::tr_main::Renderer;
use crate::tr_backend::{GL_Bind, GL_State};
use crate::tr_init::{r_lodCurveError, r_railCoreWidth, r_railSegmentLength, r_railWidth};

use crate::tr_shade::{RB_BeginSurface, RB_EndSurface};
use q3shared::q_math::{MakeNormalVectors, PerpendicularVector, RotatePointAroundVector, VectorNormalize, vec3_origin};

/// a vertex colour, copied as the C's `*(unsigned int *)` does
#[inline]
unsafe fn copy_color(dst: *mut u8, src: *const u8) {
    (dst as *mut u32).write_unaligned((src as *const u32).read_unaligned());
}

pub(crate) unsafe fn RB_CheckOverflow(r: &mut Renderer, verts: c_int, indexes: c_int) {
    if r.tess.numVertexes + verts < SHADER_MAX_VERTEXES && r.tess.numIndexes + indexes < SHADER_MAX_INDEXES {
        return;
    }

    RB_EndSurface(r);

    if verts >= SHADER_MAX_VERTEXES {
        ri_error!(ERR_DROP, "RB_CheckOverflow: verts > MAX (%d > %d)", verts, SHADER_MAX_VERTEXES);
    }
    if indexes >= SHADER_MAX_INDEXES {
        ri_error!(ERR_DROP, "RB_CheckOverflow: indices > MAX (%d > %d)", indexes, SHADER_MAX_INDEXES);
    }

    RB_BeginSurface(r, r.tess.shader, r.tess.fogNum);
}

pub(crate) unsafe fn RB_AddQuadStampExt(
    r: &mut Renderer,
    origin: *mut vec_t,
    left: *mut vec_t,
    up: *mut vec_t,
    color: *mut byte,
    s1: f32,
    t1: f32,
    s2: f32,
    t2: f32,
) {
    let mut normal = [0f32; 3];

    RB_CHECKOVERFLOW!(r, 4, 6);

    let ndx = r.tess.numVertexes as usize;
    let ni = r.tess.numIndexes as usize;

    // triangle indexes for a simple quad
    r.tess.indexes[ni] = ndx as glIndex_t;
    r.tess.indexes[ni + 1] = (ndx + 1) as glIndex_t;
    r.tess.indexes[ni + 2] = (ndx + 3) as glIndex_t;

    r.tess.indexes[ni + 3] = (ndx + 3) as glIndex_t;
    r.tess.indexes[ni + 4] = (ndx + 1) as glIndex_t;
    r.tess.indexes[ni + 5] = (ndx + 2) as glIndex_t;

    let (o, l, u) = (origin, left, up);
    for k in 0..3 {
        r.tess.xyz[ndx][k] = *o.add(k) + *l.add(k) + *u.add(k);
    }
    for k in 0..3 {
        r.tess.xyz[ndx + 1][k] = *o.add(k) - *l.add(k) + *u.add(k);
    }
    for k in 0..3 {
        r.tess.xyz[ndx + 2][k] = *o.add(k) - *l.add(k) - *u.add(k);
    }
    for k in 0..3 {
        r.tess.xyz[ndx + 3][k] = *o.add(k) + *l.add(k) - *u.add(k);
    }

    // constant normal all the way around
    VectorSubtract(addr_of_mut!(vec3_origin), &r.backEnd.viewParms.or.axis[0], &mut normal);

    for k in 0..3 {
        r.tess.normal[ndx + 3][k] = normal[k];
        r.tess.normal[ndx + 2][k] = normal[k];
        r.tess.normal[ndx + 1][k] = normal[k];
        r.tess.normal[ndx][k] = normal[k];
    }

    // standard square texture coordinates
    r.tess.texCoords[ndx][1][0] = s1;
    r.tess.texCoords[ndx][0][0] = s1;
    r.tess.texCoords[ndx][1][1] = t1;
    r.tess.texCoords[ndx][0][1] = t1;

    r.tess.texCoords[ndx + 1][1][0] = s2;
    r.tess.texCoords[ndx + 1][0][0] = s2;
    r.tess.texCoords[ndx + 1][1][1] = t1;
    r.tess.texCoords[ndx + 1][0][1] = t1;

    r.tess.texCoords[ndx + 2][1][0] = s2;
    r.tess.texCoords[ndx + 2][0][0] = s2;
    r.tess.texCoords[ndx + 2][1][1] = t2;
    r.tess.texCoords[ndx + 2][0][1] = t2;

    r.tess.texCoords[ndx + 3][1][0] = s1;
    r.tess.texCoords[ndx + 3][0][0] = s1;
    r.tess.texCoords[ndx + 3][1][1] = t2;
    r.tess.texCoords[ndx + 3][0][1] = t2;

    // constant color all the way around
    // should this be identity and let the shader specify from entity?
    let c = (color as *const u32).read_unaligned();
    for k in 0..4 {
        (addr_of_mut!(r.tess.vertexColors[ndx + k]) as *mut u32).write_unaligned(c);
    }

    r.tess.numVertexes += 4;
    r.tess.numIndexes += 6;
}

pub(crate) unsafe fn RB_AddQuadStamp(r: &mut Renderer, origin: *mut vec_t, left: *mut vec_t, up: *mut vec_t, color: *mut byte) {
    RB_AddQuadStampExt(r, origin, left, up, color, 0.0, 0.0, 1.0, 1.0);
}

unsafe fn RB_SurfaceSprite(r: &mut Renderer) {
    let mut left = [0f32; 3];
    let mut up = [0f32; 3];

    // calculate the xyz locations for the four corners
    let radius = (*r.backEnd.currentEntity).e.radius;
    if (*r.backEnd.currentEntity).e.rotation == 0.0 {
        VectorScale(&r.backEnd.viewParms.or.axis[1], radius, &mut left);
        VectorScale(&r.backEnd.viewParms.or.axis[2], radius, &mut up);
    } else {
        let ang = (M_PI * (*r.backEnd.currentEntity).e.rotation as f64 / 180.0) as f32;
        let s = (ang as f64).sin() as f32;
        let c = (ang as f64).cos() as f32;

        VectorScale(&r.backEnd.viewParms.or.axis[1], c * radius, &mut left);
        VectorMA(addr_of_mut!(left), -s * radius, &r.backEnd.viewParms.or.axis[2], addr_of_mut!(left));

        VectorScale(&r.backEnd.viewParms.or.axis[2], c * radius, &mut up);
        VectorMA(addr_of_mut!(up), s * radius, &r.backEnd.viewParms.or.axis[1], addr_of_mut!(up));
    }
    if r.backEnd.viewParms.isMirror != 0 {
        VectorSubtract(addr_of_mut!(vec3_origin), addr_of_mut!(left), addr_of_mut!(left));
    }

    let origin = (*r.backEnd.currentEntity).e.origin.as_mut_ptr();
    let color = (*r.backEnd.currentEntity).e.shaderRGBA.as_mut_ptr();
    RB_AddQuadStamp(
        r,
        origin,
        left.as_mut_ptr(),
        up.as_mut_ptr(),
        color,
    );
}

pub(crate) unsafe fn RB_SurfacePolychain(r: &mut Renderer, p: *mut srfPoly_t) {
    RB_CHECKOVERFLOW!(r, (*p).numVerts, 3 * ((*p).numVerts - 2));

    // fan triangles into the tess array
    let mut numv = r.tess.numVertexes;
    for i in 0..(*p).numVerts {
        let pv = (*p).verts.add(i as usize);
        VectorCopy(&(*pv).xyz, addr_of_mut!(r.tess.xyz[numv as usize]));
        r.tess.texCoords[numv as usize][0][0] = (*pv).st[0];
        r.tess.texCoords[numv as usize][0][1] = (*pv).st[1];
        copy_color(addr_of_mut!(r.tess.vertexColors[numv as usize]) as *mut u8, (*pv).modulate.as_ptr());

        numv += 1;
    }

    // generate fan indexes into the tess array
    let mut i = 0;
    while i < (*p).numVerts - 2 {
        let ni = r.tess.numIndexes as usize;
        r.tess.indexes[ni] = r.tess.numVertexes as glIndex_t;
        r.tess.indexes[ni + 1] = (r.tess.numVertexes + i + 1) as glIndex_t;
        r.tess.indexes[ni + 2] = (r.tess.numVertexes + i + 2) as glIndex_t;
        r.tess.numIndexes += 3;
        i += 1;
    }

    r.tess.numVertexes = numv;
}

pub(crate) unsafe fn RB_SurfaceTriangles(r: &mut Renderer, srf: *mut srfTriangles_t) {
    let dlightBits = (*srf).dlightBits[0];
    r.tess.dlightBits |= dlightBits;

    RB_CHECKOVERFLOW!(r, (*srf).numVerts, (*srf).numIndexes);

    let mut i = 0;
    while i < (*srf).numIndexes {
        let ni = (r.tess.numIndexes + i) as usize;
        let si = (*srf).indexes.add(i as usize);
        r.tess.indexes[ni] = r.tess.numVertexes.wrapping_add(*si) as glIndex_t;
        r.tess.indexes[ni + 1] = r.tess.numVertexes.wrapping_add(*si.add(1)) as glIndex_t;
        r.tess.indexes[ni + 2] = r.tess.numVertexes.wrapping_add(*si.add(2)) as glIndex_t;
        i += 3;
    }
    r.tess.numIndexes += (*srf).numIndexes;

    let mut dv = (*srf).verts;
    let nv = r.tess.numVertexes as usize;
    let mut xyz = addr_of_mut!(r.tess.xyz[nv]) as *mut f32;
    let mut normal = addr_of_mut!(r.tess.normal[nv]) as *mut f32;
    let mut texCoords = addr_of_mut!(r.tess.texCoords[nv][0]) as *mut f32;
    let mut color = addr_of_mut!(r.tess.vertexColors[nv]) as *mut u8;
    let needsNormal = (*r.tess.shader).needsNormal;

    for _ in 0..(*srf).numVerts {
        *xyz = (*dv).xyz[0];
        *xyz.add(1) = (*dv).xyz[1];
        *xyz.add(2) = (*dv).xyz[2];

        if needsNormal != 0 {
            *normal = (*dv).normal[0];
            *normal.add(1) = (*dv).normal[1];
            *normal.add(2) = (*dv).normal[2];
        }

        *texCoords = (*dv).st[0];
        *texCoords.add(1) = (*dv).st[1];

        *texCoords.add(2) = (*dv).lightmap[0];
        *texCoords.add(3) = (*dv).lightmap[1];

        copy_color(color, (*dv).color.as_ptr());
        dv = dv.add(1);
        xyz = xyz.add(4);
        normal = normal.add(4);
        texCoords = texCoords.add(4);
        color = color.add(4);
    }

    for i in 0..(*srf).numVerts {
        r.tess.vertexDlightBits[(r.tess.numVertexes + i) as usize] = dlightBits;
    }

    r.tess.numVertexes += (*srf).numVerts;
}

const NUM_BEAM_SEGS: usize = 6;

pub(crate) unsafe fn RB_SurfaceBeam(r: &mut Renderer) {
    let mut perpvec = [0f32; 3];
    let mut direction = [0f32; 3];
    let mut normalized_direction = [0f32; 3];
    let mut start_points = [[0f32; 3]; NUM_BEAM_SEGS];
    let mut end_points = [[0f32; 3]; NUM_BEAM_SEGS];
    let mut oldorigin = [0f32; 3];
    let mut origin = [0f32; 3];

    let e = addr_of_mut!((*r.backEnd.currentEntity).e);

    oldorigin[0] = (*e).oldorigin[0];
    oldorigin[1] = (*e).oldorigin[1];
    oldorigin[2] = (*e).oldorigin[2];

    origin[0] = (*e).origin[0];
    origin[1] = (*e).origin[1];
    origin[2] = (*e).origin[2];

    for k in 0..3 {
        direction[k] = oldorigin[k] - origin[k];
        normalized_direction[k] = direction[k];
    }

    if VectorNormalize(normalized_direction.as_mut_ptr()) == 0.0 {
        return;
    }

    PerpendicularVector(perpvec.as_mut_ptr(), normalized_direction.as_ptr());

    VectorScale(addr_of_mut!(perpvec), 4.0, addr_of_mut!(perpvec));

    for i in 0..NUM_BEAM_SEGS {
        RotatePointAroundVector(
            start_points[i].as_mut_ptr(),
            normalized_direction.as_ptr(),
            perpvec.as_ptr(),
            ((360.0 / NUM_BEAM_SEGS as f64) * i as f64) as f32,
        );
        //		VectorAdd( start_points[i], origin, start_points[i] );
        VectorAdd(&start_points[i], &direction, &mut end_points[i]);
    }

    GL_Bind(r, r.tr.whiteImage);

    GL_State((GLS_SRCBLEND_ONE | GLS_DSTBLEND_ONE) as c_ulong);

    qgl().Color3f(1.0, 0.0, 0.0);

    qgl().Begin(GL_TRIANGLE_STRIP);
    for i in 0..=NUM_BEAM_SEGS {
        qgl().Vertex3fv(start_points[i % NUM_BEAM_SEGS].as_ptr());
        qgl().Vertex3fv(end_points[i % NUM_BEAM_SEGS].as_ptr());
    }
    qgl().End();
}

//================================================================================

/// `(byte)(c * 0.25)`: the double product back to a byte as x86-64
/// converts it
#[inline]
fn quarter(c: u8) -> u8 {
    c_dtoi(c as f64 * 0.25) as u8
}

unsafe fn DoRailCore(r: &mut Renderer, start: *const f32, end: *const f32, up: *const f32, len: f32, spanWidth: f32) {
    let t = len / 256.0f32;

    let vbase = r.tess.numVertexes;

    let spanWidth2 = -spanWidth;
    let rgba = (*r.backEnd.currentEntity).e.shaderRGBA;

    // FIXME: use quad stamp?
    let mut n = r.tess.numVertexes as usize;
    VectorMA(start, spanWidth, up, addr_of_mut!(r.tess.xyz[n]));
    r.tess.texCoords[n][0][0] = 0.0;
    r.tess.texCoords[n][0][1] = 0.0;
    r.tess.vertexColors[n][0] = quarter(rgba[0]);
    r.tess.vertexColors[n][1] = quarter(rgba[1]);
    r.tess.vertexColors[n][2] = quarter(rgba[2]);
    r.tess.numVertexes += 1;

    n = r.tess.numVertexes as usize;
    VectorMA(start, spanWidth2, up, addr_of_mut!(r.tess.xyz[n]));
    r.tess.texCoords[n][0][0] = 0.0;
    r.tess.texCoords[n][0][1] = 1.0;
    r.tess.vertexColors[n][0] = rgba[0];
    r.tess.vertexColors[n][1] = rgba[1];
    r.tess.vertexColors[n][2] = rgba[2];
    r.tess.numVertexes += 1;

    n = r.tess.numVertexes as usize;
    VectorMA(end, spanWidth, up, addr_of_mut!(r.tess.xyz[n]));

    r.tess.texCoords[n][0][0] = t;
    r.tess.texCoords[n][0][1] = 0.0;
    r.tess.vertexColors[n][0] = rgba[0];
    r.tess.vertexColors[n][1] = rgba[1];
    r.tess.vertexColors[n][2] = rgba[2];
    r.tess.numVertexes += 1;

    n = r.tess.numVertexes as usize;
    VectorMA(end, spanWidth2, up, addr_of_mut!(r.tess.xyz[n]));
    r.tess.texCoords[n][0][0] = t;
    r.tess.texCoords[n][0][1] = 1.0;
    r.tess.vertexColors[n][0] = rgba[0];
    r.tess.vertexColors[n][1] = rgba[1];
    r.tess.vertexColors[n][2] = rgba[2];
    r.tess.numVertexes += 1;

    for v in [vbase, vbase + 1, vbase + 2, vbase + 2, vbase + 1, vbase + 3] {
        r.tess.indexes[r.tess.numIndexes as usize] = v as glIndex_t;
        r.tess.numIndexes += 1;
    }
}

unsafe fn DoRailDiscs(r: &mut Renderer, mut numSegs: c_int, start: *const f32, dir: *const f32, right: *const f32, up: *const f32) {
    let mut pos = [[0f32; 3]; 4];
    let mut v = [0f32; 3];
    let spanWidth = r_railWidth.get().integer();

    if numSegs > 1 {
        numSegs -= 1;
    }
    if numSegs == 0 {
        return;
    }

    let scale = 0.25f32;

    for i in 0..4 {
        let a = ((45 + i * 90) as f64 * M_PI) / 180.0f32 as f64;
        let c = a.cos() as f32;
        let s = a.sin() as f32;
        v[0] = (*right * c + *up * s) * scale * spanWidth as f32;
        v[1] = (*right.add(1) * c + *up.add(1) * s) * scale * spanWidth as f32;
        v[2] = (*right.add(2) * c + *up.add(2) * s) * scale * spanWidth as f32;
        VectorAdd(start, &v, &mut pos[i as usize]);

        if numSegs > 1 {
            // offset by 1 segment if we're doing a long distance shot
            VectorAdd(addr_of_mut!(pos[i as usize]), dir, addr_of_mut!(pos[i as usize]));
        }
    }

    let rgba = (*r.backEnd.currentEntity).e.shaderRGBA;
    for _ in 0..numSegs {
        RB_CHECKOVERFLOW!(r, 4, 6);

        for j in 0..4usize {
            let n = r.tess.numVertexes as usize;
            VectorCopy(&pos[j], addr_of_mut!(r.tess.xyz[n]));
            r.tess.texCoords[n][0][0] = (j < 2) as c_int as f32;
            r.tess.texCoords[n][0][1] = (j != 0 && j != 3) as c_int as f32;
            r.tess.vertexColors[n][0] = rgba[0];
            r.tess.vertexColors[n][1] = rgba[1];
            r.tess.vertexColors[n][2] = rgba[2];
            r.tess.numVertexes += 1;

            VectorAdd(addr_of_mut!(pos[j]), dir, addr_of_mut!(pos[j]));
        }

        let nv = r.tess.numVertexes;
        for k in [0, 1, 3, 3, 1, 2] {
            r.tess.indexes[r.tess.numIndexes as usize] = (nv - 4 + k) as glIndex_t;
            r.tess.numIndexes += 1;
        }
    }
}

/// RB_SurfaceRailRinges
pub(crate) unsafe fn RB_SurfaceRailRings(r: &mut Renderer) {
    let mut vec = [0f32; 3];
    let mut right = [0f32; 3];
    let mut up = [0f32; 3];
    let mut start = [0f32; 3];
    let mut end = [0f32; 3];

    let e = addr_of_mut!((*r.backEnd.currentEntity).e);

    VectorCopy(&(*e).oldorigin, &mut start);
    VectorCopy(&(*e).origin, &mut end);

    // compute variables
    VectorSubtract(&end, &start, &mut vec);
    let len = c_ftoi(VectorNormalize(vec.as_mut_ptr()));
    MakeNormalVectors(vec.as_ptr(), right.as_mut_ptr(), up.as_mut_ptr());
    let mut numSegs = c_ftoi(len as f32 / r_railSegmentLength.get().value());
    if numSegs <= 0 {
        numSegs = 1;
    }

    VectorScale(addr_of_mut!(vec), r_railSegmentLength.get().value(), addr_of_mut!(vec));

    DoRailDiscs(r, numSegs, start.as_ptr(), vec.as_ptr(), right.as_ptr(), up.as_ptr());
}

pub(crate) unsafe fn RB_SurfaceRailCore(r: &mut Renderer) {
    let mut right = [0f32; 3];
    let mut vec = [0f32; 3];
    let mut start = [0f32; 3];
    let mut end = [0f32; 3];
    let mut v1 = [0f32; 3];
    let mut v2 = [0f32; 3];

    let e = addr_of_mut!((*r.backEnd.currentEntity).e);

    VectorCopy(&(*e).oldorigin, &mut start);
    VectorCopy(&(*e).origin, &mut end);

    VectorSubtract(&end, &start, &mut vec);
    let len = c_ftoi(VectorNormalize(vec.as_mut_ptr()));

    // compute side vector
    VectorSubtract(&start, &r.backEnd.viewParms.or.origin, &mut v1);
    VectorNormalize(v1.as_mut_ptr());
    VectorSubtract(&end, &r.backEnd.viewParms.or.origin, &mut v2);
    VectorNormalize(v2.as_mut_ptr());
    CrossProduct(&v1, &v2, &mut right);
    VectorNormalize(right.as_mut_ptr());

    DoRailCore(r, start.as_ptr(), end.as_ptr(), right.as_ptr(), len as f32, r_railCoreWidth.get().integer() as f32);
}

pub(crate) unsafe fn RB_SurfaceLightningBolt(r: &mut Renderer) {
    let mut right = [0f32; 3];
    let mut vec = [0f32; 3];
    let mut start = [0f32; 3];
    let mut end = [0f32; 3];
    let mut v1 = [0f32; 3];
    let mut v2 = [0f32; 3];

    let e = addr_of_mut!((*r.backEnd.currentEntity).e);

    VectorCopy(&(*e).oldorigin, &mut end);
    VectorCopy(&(*e).origin, &mut start);

    // compute variables
    VectorSubtract(&end, &start, &mut vec);
    let len = c_ftoi(VectorNormalize(vec.as_mut_ptr()));

    // compute side vector
    VectorSubtract(&start, &r.backEnd.viewParms.or.origin, &mut v1);
    VectorNormalize(v1.as_mut_ptr());
    VectorSubtract(&end, &r.backEnd.viewParms.or.origin, &mut v2);
    VectorNormalize(v2.as_mut_ptr());
    CrossProduct(&v1, &v2, &mut right);
    VectorNormalize(right.as_mut_ptr());

    for _ in 0..4 {
        let mut temp = [0f32; 3];

        DoRailCore(r, start.as_ptr(), end.as_ptr(), right.as_ptr(), len as f32, 8.0);
        RotatePointAroundVector(temp.as_mut_ptr(), vec.as_ptr(), right.as_ptr(), 45.0);
        VectorCopy(&temp, &mut right);
    }
}

/// VectorArrayNormalize: the inputs to this routine seem to always be
/// close to length = 1.0 (about 0.6 to 2.0), so VectorNormalizeFast is
/// safe (the C_ONLY path; no assembly version here)
unsafe fn VectorArrayNormalize(mut normals: *mut vec4_t, mut count: c_uint) {
    while count != 0 {
        count -= 1;
        VectorNormalizeFast(normals as *mut f32);
        normals = normals.add(1);
    }
}

unsafe fn LerpMeshVertexes(r: &mut Renderer, surf: *mut md3Surface_t, backlerp: f32) {
    let mut outXyz = addr_of_mut!(r.tess.xyz[r.tess.numVertexes as usize]) as *mut f32;
    let mut outNormal = addr_of_mut!(r.tess.normal[r.tess.numVertexes as usize]) as *mut f32;

    let base = (surf as *mut u8).offset((*surf).ofsXyzNormals as isize) as *mut c_short;
    let mut newXyz =
        base.offset((*r.backEnd.currentEntity).e.frame.wrapping_mul((*surf).numVerts).wrapping_mul(4) as isize);
    let mut newNormals = newXyz.add(3);

    let newXyzScale = (MD3_XYZ_SCALE * (1.0 - backlerp as f64)) as f32;
    let newNormalScale = (1.0 - backlerp as f64) as f32;

    let numVerts = (*surf).numVerts;

    let sin = |i: c_uint| r.tr.sinTable[i as usize];
    let fsize = FUNCTABLE_SIZE as c_uint;
    let fmask = FUNCTABLE_MASK as c_uint;

    if backlerp == 0.0 {
        //
        // just copy the vertexes
        //
        for _ in 0..numVerts {
            *outXyz = *newXyz as f32 * newXyzScale;
            *outXyz.add(1) = *newXyz.add(1) as f32 * newXyzScale;
            *outXyz.add(2) = *newXyz.add(2) as f32 * newXyzScale;

            let mut lat = ((*newNormals as c_int >> 8) & 0xff) as c_uint;
            let mut lng = (*newNormals as c_int & 0xff) as c_uint;
            lat = lat.wrapping_mul(fsize / 256);
            lng = lng.wrapping_mul(fsize / 256);

            // decode X as cos( lat ) * sin( long )
            // decode Y as sin( lat ) * sin( long )
            // decode Z as cos( long )

            *outNormal = sin((lat + (fsize / 4)) & fmask) * sin(lng);
            *outNormal.add(1) = sin(lat) * sin(lng);
            *outNormal.add(2) = sin((lng + (fsize / 4)) & fmask);

            newXyz = newXyz.add(4);
            newNormals = newNormals.add(4);
            outXyz = outXyz.add(4);
            outNormal = outNormal.add(4);
        }
    } else {
        //
        // interpolate and copy the vertex and normal
        //
        let mut oldXyz =
            base.offset((*r.backEnd.currentEntity).e.oldframe.wrapping_mul((*surf).numVerts).wrapping_mul(4) as isize);
        let mut oldNormals = oldXyz.add(3);

        let oldXyzScale = (MD3_XYZ_SCALE * backlerp as f64) as f32;
        let oldNormalScale = backlerp;

        for _ in 0..numVerts {
            let mut uncompressedOldNormal = [0f32; 3];
            let mut uncompressedNewNormal = [0f32; 3];

            // interpolate the xyz
            *outXyz = *oldXyz as f32 * oldXyzScale + *newXyz as f32 * newXyzScale;
            *outXyz.add(1) = *oldXyz.add(1) as f32 * oldXyzScale + *newXyz.add(1) as f32 * newXyzScale;
            *outXyz.add(2) = *oldXyz.add(2) as f32 * oldXyzScale + *newXyz.add(2) as f32 * newXyzScale;

            // FIXME: interpolate lat/long instead?
            let mut lat = ((*newNormals as c_int >> 8) & 0xff) as c_uint;
            let mut lng = (*newNormals as c_int & 0xff) as c_uint;
            lat = lat.wrapping_mul(4);
            lng = lng.wrapping_mul(4);
            uncompressedNewNormal[0] = sin((lat + (fsize / 4)) & fmask) * sin(lng);
            uncompressedNewNormal[1] = sin(lat) * sin(lng);
            uncompressedNewNormal[2] = sin((lng + (fsize / 4)) & fmask);

            lat = ((*oldNormals as c_int >> 8) & 0xff) as c_uint;
            lng = (*oldNormals as c_int & 0xff) as c_uint;
            lat = lat.wrapping_mul(4);
            lng = lng.wrapping_mul(4);

            uncompressedOldNormal[0] = sin((lat + (fsize / 4)) & fmask) * sin(lng);
            uncompressedOldNormal[1] = sin(lat) * sin(lng);
            uncompressedOldNormal[2] = sin((lng + (fsize / 4)) & fmask);

            *outNormal = uncompressedOldNormal[0] * oldNormalScale + uncompressedNewNormal[0] * newNormalScale;
            *outNormal.add(1) = uncompressedOldNormal[1] * oldNormalScale + uncompressedNewNormal[1] * newNormalScale;
            *outNormal.add(2) = uncompressedOldNormal[2] * oldNormalScale + uncompressedNewNormal[2] * newNormalScale;

            //			VectorNormalize (outNormal);
            oldXyz = oldXyz.add(4);
            newXyz = newXyz.add(4);
            oldNormals = oldNormals.add(4);
            newNormals = newNormals.add(4);
            outXyz = outXyz.add(4);
            outNormal = outNormal.add(4);
        }
        VectorArrayNormalize(addr_of_mut!(r.tess.normal[r.tess.numVertexes as usize]), numVerts as c_uint);
    }
}

pub(crate) unsafe fn RB_SurfaceMesh(r: &mut Renderer, surface: *mut md3Surface_t) {
    let backlerp = if (*r.backEnd.currentEntity).e.oldframe == (*r.backEnd.currentEntity).e.frame {
        0.0f32
    } else {
        (*r.backEnd.currentEntity).e.backlerp
    };

    RB_CHECKOVERFLOW!(r, (*surface).numVerts, (*surface).numTriangles * 3);

    LerpMeshVertexes(r, surface, backlerp);

    let triangles = (surface as *mut u8).offset((*surface).ofsTriangles as isize) as *const c_int;
    let indexes = (*surface).numTriangles * 3;
    let Bob = r.tess.numIndexes;
    let Doug = r.tess.numVertexes;
    for j in 0..indexes {
        r.tess.indexes[(Bob + j) as usize] = Doug.wrapping_add(*triangles.add(j as usize)) as glIndex_t;
    }
    r.tess.numIndexes += indexes;

    let texCoords = (surface as *mut u8).offset((*surface).ofsSt as isize) as *const f32;

    let numVerts = (*surface).numVerts;
    for j in 0..numVerts {
        r.tess.texCoords[(Doug + j) as usize][0][0] = *texCoords.add((j * 2) as usize);
        r.tess.texCoords[(Doug + j) as usize][0][1] = *texCoords.add((j * 2 + 1) as usize);
        // FIXME: fill in lightmapST for completeness?
    }

    r.tess.numVertexes += (*surface).numVerts;
}

pub(crate) unsafe fn RB_SurfaceFace(r: &mut Renderer, surf: *mut srfSurfaceFace_t) {
    RB_CHECKOVERFLOW!(r, (*surf).numPoints, (*surf).numIndices);

    let dlightBits = (*surf).dlightBits[0];
    r.tess.dlightBits |= dlightBits;

    let indices = (surf as *mut c_char).offset((*surf).ofsIndices as isize) as *const c_uint;

    let Bob = r.tess.numVertexes;
    let tessIndexes = (addr_of_mut!(r.tess.indexes) as *mut glIndex_t).add(r.tess.numIndexes as usize);
    let mut i = (*surf).numIndices - 1;
    while i >= 0 {
        *tessIndexes.add(i as usize) = (*indices.add(i as usize)).wrapping_add(Bob as c_uint);
        i -= 1;
    }

    r.tess.numIndexes += (*surf).numIndices;

    let numPoints = (*surf).numPoints;

    if (*r.tess.shader).needsNormal != 0 {
        let normal = addr_of_mut!((*surf).plane.normal) as *mut f32;
        let mut ndx = r.tess.numVertexes;
        for _ in 0..numPoints {
            VectorCopy(normal, addr_of_mut!(r.tess.normal[ndx as usize]));
            ndx += 1;
        }
    }

    let mut v = addr_of_mut!((*surf).points) as *mut f32;
    let mut ndx = r.tess.numVertexes as usize;
    for _ in 0..numPoints {
        VectorCopy(v, addr_of_mut!(r.tess.xyz[ndx]));
        r.tess.texCoords[ndx][0][0] = *v.add(3);
        r.tess.texCoords[ndx][0][1] = *v.add(4);
        r.tess.texCoords[ndx][1][0] = *v.add(5);
        r.tess.texCoords[ndx][1][1] = *v.add(6);
        copy_color(addr_of_mut!(r.tess.vertexColors[ndx]) as *mut u8, v.add(7) as *const u8);
        r.tess.vertexDlightBits[ndx] = dlightBits;
        v = v.add(VERTEXSIZE as usize);
        ndx += 1;
    }

    r.tess.numVertexes += (*surf).numPoints;
}

unsafe fn LodErrorForVolume(r: &mut Renderer, local: *const f32, radius: f32) -> f32 {
    let mut world = [0f32; 3];

    // never let it go negative
    if r_lodCurveError.get().value() < 0.0 {
        return 0.0;
    }

    let ax = &r.backEnd.or.axis;
    let org = &r.backEnd.or.origin;
    world[0] = *local * ax[0][0] + *local.add(1) * ax[1][0] + *local.add(2) * ax[2][0] + org[0];
    world[1] = *local * ax[0][1] + *local.add(1) * ax[1][1] + *local.add(2) * ax[2][1] + org[1];
    world[2] = *local * ax[0][2] + *local.add(1) * ax[1][2] + *local.add(2) * ax[2][2] + org[2];

    VectorSubtract(addr_of_mut!(world), &r.backEnd.viewParms.or.origin, addr_of_mut!(world));
    let mut d = DotProduct(&world, &r.backEnd.viewParms.or.axis[0]);

    if d < 0.0 {
        d = -d;
    }
    d -= radius;
    if d < 1.0 {
        d = 1.0;
    }

    r_lodCurveError.get().value() / d
}

/// RB_SurfaceGrid: just copy the grid of points and triangulate
pub(crate) unsafe fn RB_SurfaceGrid(r: &mut Renderer, cv: *mut srfGridMesh_t) {
    let mut widthTable = [0 as c_int; MAX_GRID_SIZE as usize];
    let mut heightTable = [0 as c_int; MAX_GRID_SIZE as usize];

    let dlightBits = (*cv).dlightBits[0];
    r.tess.dlightBits |= dlightBits;

    // determine the allowable discrepance
    let lodError = LodErrorForVolume(r, (*cv).lodOrigin.as_ptr(), (*cv).lodRadius);

    // determine which rows and columns of the subdivision
    // we are actually going to use
    widthTable[0] = 0;
    let mut lodWidth: c_int = 1;
    let mut i = 1;
    while i < (*cv).width - 1 {
        if *(*cv).widthLodError.add(i as usize) <= lodError {
            widthTable[lodWidth as usize] = i;
            lodWidth += 1;
        }
        i += 1;
    }
    widthTable[lodWidth as usize] = (*cv).width - 1;
    lodWidth += 1;

    heightTable[0] = 0;
    let mut lodHeight: c_int = 1;
    i = 1;
    while i < (*cv).height - 1 {
        if *(*cv).heightLodError.add(i as usize) <= lodError {
            heightTable[lodHeight as usize] = i;
            lodHeight += 1;
        }
        i += 1;
    }
    heightTable[lodHeight as usize] = (*cv).height - 1;
    lodHeight += 1;

    // very large grids may have more points or indexes than can be fit
    // in the tess structure, so we may have to issue it in multiple passes

    let verts = addr_of_mut!((*cv).verts) as *mut drawVert_t;
    let mut used: c_int = 0;
    while used < lodHeight - 1 {
        let mut vrows: c_int;
        let mut irows: c_int;
        // see how many rows of both verts and indexes we can add without overflowing
        loop {
            vrows = (SHADER_MAX_VERTEXES - r.tess.numVertexes) / lodWidth;
            irows = (SHADER_MAX_INDEXES - r.tess.numIndexes) / (lodWidth * 6);

            // if we don't have enough space for at least one strip, flush the buffer
            if vrows < 2 || irows < 1 {
                RB_EndSurface(r);
                RB_BeginSurface(r, r.tess.shader, r.tess.fogNum);
            } else {
                break;
            }
        }

        let mut rows = irows;
        if vrows < irows + 1 {
            rows = vrows - 1;
        }
        if used + rows > lodHeight {
            rows = lodHeight - used;
        }

        let numVertexes = r.tess.numVertexes;

        let mut xyz = addr_of_mut!(r.tess.xyz[numVertexes as usize]) as *mut f32;
        let mut normal = addr_of_mut!(r.tess.normal[numVertexes as usize]) as *mut f32;
        let mut texCoords = addr_of_mut!(r.tess.texCoords[numVertexes as usize][0]) as *mut f32;
        let mut color = addr_of_mut!(r.tess.vertexColors[numVertexes as usize]) as *mut u8;
        let mut vDlightBits = addr_of_mut!(r.tess.vertexDlightBits[numVertexes as usize]) as *mut c_int;
        let needsNormal = (*r.tess.shader).needsNormal;

        for i in 0..rows {
            for j in 0..lodWidth {
                let dv = verts.offset(
                    (heightTable[(used + i) as usize] * (*cv).width + widthTable[j as usize]) as isize,
                );

                *xyz = (*dv).xyz[0];
                *xyz.add(1) = (*dv).xyz[1];
                *xyz.add(2) = (*dv).xyz[2];
                *texCoords = (*dv).st[0];
                *texCoords.add(1) = (*dv).st[1];
                *texCoords.add(2) = (*dv).lightmap[0];
                *texCoords.add(3) = (*dv).lightmap[1];
                if needsNormal != 0 {
                    *normal = (*dv).normal[0];
                    *normal.add(1) = (*dv).normal[1];
                    *normal.add(2) = (*dv).normal[2];
                }
                copy_color(color, (*dv).color.as_ptr());
                *vDlightBits = dlightBits;
                vDlightBits = vDlightBits.add(1);
                xyz = xyz.add(4);
                normal = normal.add(4);
                texCoords = texCoords.add(4);
                color = color.add(4);
            }
        }

        // add the indexes
        {
            let h = rows - 1;
            let w = lodWidth - 1;
            let mut numIndexes = r.tess.numIndexes as usize;
            for i in 0..h {
                for j in 0..w {
                    // vertex order to be reckognized as tristrips
                    let v1 = numVertexes + i * lodWidth + j + 1;
                    let v2 = v1 - 1;
                    let v3 = v2 + lodWidth;
                    let v4 = v3 + 1;

                    r.tess.indexes[numIndexes] = v2 as glIndex_t;
                    r.tess.indexes[numIndexes + 1] = v3 as glIndex_t;
                    r.tess.indexes[numIndexes + 2] = v1 as glIndex_t;

                    r.tess.indexes[numIndexes + 3] = v1 as glIndex_t;
                    r.tess.indexes[numIndexes + 4] = v3 as glIndex_t;
                    r.tess.indexes[numIndexes + 5] = v4 as glIndex_t;
                    numIndexes += 6;
                }
            }

            r.tess.numIndexes = numIndexes as c_int;
        }

        r.tess.numVertexes += rows * lodWidth;

        used += rows - 1;
    }
}

/*
===========================================================================

NULL MODEL

===========================================================================
*/

/// RB_SurfaceAxis: draws x/y/z lines from the origin for orientation
/// debugging
pub(crate) unsafe fn RB_SurfaceAxis(r: &mut Renderer) {
    GL_Bind(r, r.tr.whiteImage);
    qgl().LineWidth(3.0);
    qgl().Begin(GL_LINES);
    qgl().Color3f(1.0, 0.0, 0.0);
    qgl().Vertex3f(0.0, 0.0, 0.0);
    qgl().Vertex3f(16.0, 0.0, 0.0);
    qgl().Color3f(0.0, 1.0, 0.0);
    qgl().Vertex3f(0.0, 0.0, 0.0);
    qgl().Vertex3f(0.0, 16.0, 0.0);
    qgl().Color3f(0.0, 0.0, 1.0);
    qgl().Vertex3f(0.0, 0.0, 0.0);
    qgl().Vertex3f(0.0, 0.0, 16.0);
    qgl().End();
    qgl().LineWidth(1.0);
}

//===========================================================================

/// RB_SurfaceEntity: entities that have a single procedurally generated
/// surface
pub(crate) unsafe fn RB_SurfaceEntity(r: &mut Renderer, _surfType: *mut surfaceType_t) {
    match (*r.backEnd.currentEntity).e.reType {
        RT_SPRITE => RB_SurfaceSprite(r),
        RT_BEAM => RB_SurfaceBeam(r),
        RT_RAIL_CORE => RB_SurfaceRailCore(r),
        RT_RAIL_RINGS => RB_SurfaceRailRings(r),
        RT_LIGHTNING => RB_SurfaceLightningBolt(r),
        _ => RB_SurfaceAxis(r),
    }
}

pub(crate) unsafe fn RB_SurfaceBad(_surfType: *mut surfaceType_t) {
    ri_printf!(PRINT_ALL, "Bad surface tesselated.\n");
}

/// RB_SurfaceFlare: the C's body is `#if 0`ed out
pub(crate) unsafe fn RB_SurfaceFlare(_surf: *mut srfFlare_t) {}

pub(crate) unsafe fn RB_SurfaceSkip(_surf: *mut c_void) {}

/// The C's `rb_surfaceTable[ *surface ]( surface )`: the surface's
/// tesselator by its type (SF_DISPLAY_LIST: no loader makes one, and
/// RB_SurfaceDisplayList's glCallList was never reached in id's C either).
pub(crate) unsafe fn rb_surface(r: &mut Renderer, surface: *mut surfaceType_t) {
    match *surface {
        SF_SKIP => RB_SurfaceSkip(surface as *mut c_void),
        SF_FACE => RB_SurfaceFace(r, surface as *mut srfSurfaceFace_t),
        SF_GRID => RB_SurfaceGrid(r, surface as *mut srfGridMesh_t),
        SF_TRIANGLES => RB_SurfaceTriangles(r, surface as *mut srfTriangles_t),
        SF_POLY => RB_SurfacePolychain(r, surface as *mut srfPoly_t),
        SF_MD3 => RB_SurfaceMesh(r, surface as *mut md3Surface_t),
        SF_MD4 => RB_SurfaceAnim(r, surface as *mut md4Surface_t),
        SF_FLARE => RB_SurfaceFlare(surface as *mut srfFlare_t),
        SF_ENTITY => RB_SurfaceEntity(r, surface),
        _ => RB_SurfaceBad(surface),
    }
}
