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
use crate::draw::{draw_prim, set_color, vertex, Prim};
use crate::shared::*;
use crate::tr_backend::{GL_Bind, GL_State};
use crate::tr_init::{r_lodCurveError, r_railCoreWidth, r_railSegmentLength, r_railWidth};
use crate::tr_shade::{RB_BeginSurface, RB_EndSurface};
use q3shared::q_math::{vec3_origin, MakeNormalVectors, PerpendicularVector, RotatePointAroundVector, VectorNormalize};

pub(crate) fn RB_CheckOverflow(r: &mut Renderer, verts: c_int, indexes: c_int) {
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

/// The world surface `id`'s data (the C's `surfaceType_t *` of a world surface)
fn world_data(world: &Option<Box<world_t>>, id: SurfId) -> Option<&SurfData> {
    world.as_ref().and_then(|w| w.surfaces.get(id)).map(|s| &s.data)
}

pub(crate) fn RB_AddQuadStampExt(
    r: &mut Renderer,
    origin: &[f32],
    left: &[f32],
    up: &[f32],
    color: [byte; 4],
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
        r.tess.xyz[ndx][k] = o[k] + l[k] + u[k];
    }
    for k in 0..3 {
        r.tess.xyz[ndx + 1][k] = o[k] - l[k] + u[k];
    }
    for k in 0..3 {
        r.tess.xyz[ndx + 2][k] = o[k] - l[k] - u[k];
    }
    for k in 0..3 {
        r.tess.xyz[ndx + 3][k] = o[k] + l[k] - u[k];
    }

    // constant normal all the way around
    VectorSubtract(&vec3_origin, &r.backEnd.viewParms.or.axis[0], &mut normal);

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
    for k in 0..4 {
        r.tess.vertexColors[ndx + k] = color;
    }

    r.tess.numVertexes += 4;
    r.tess.numIndexes += 6;
}

pub(crate) fn RB_AddQuadStamp(r: &mut Renderer, origin: &[f32], left: &[f32], up: &[f32], color: [byte; 4]) {
    RB_AddQuadStampExt(r, origin, left, up, color, 0.0, 0.0, 1.0, 1.0);
}

fn RB_SurfaceSprite(r: &mut Renderer) {
    let mut left = [0f32; 3];
    let mut up = [0f32; 3];
    let e = r.ent(r.backEnd.currentEntity).e;

    // calculate the xyz locations for the four corners
    let radius = e.radius;
    if e.rotation == 0.0 {
        VectorScale(&r.backEnd.viewParms.or.axis[1], radius, &mut left);
        VectorScale(&r.backEnd.viewParms.or.axis[2], radius, &mut up);
    } else {
        let ang = (M_PI * e.rotation as f64 / 180.0) as f32;
        let s = q3core::libm::sin(ang as f64) as f32;
        let c = q3core::libm::cos(ang as f64) as f32;

        VectorScale(&r.backEnd.viewParms.or.axis[1], c * radius, &mut left);
        let t = left;
        VectorMA(&t, -s * radius, &r.backEnd.viewParms.or.axis[2], &mut left);

        VectorScale(&r.backEnd.viewParms.or.axis[2], c * radius, &mut up);
        let t = up;
        VectorMA(&t, s * radius, &r.backEnd.viewParms.or.axis[1], &mut up);
    }
    if r.backEnd.viewParms.isMirror != 0 {
        let t = left;
        VectorSubtract(&vec3_origin, &t, &mut left);
    }

    RB_AddQuadStamp(r, &e.origin, &left, &up, e.shaderRGBA);
}

pub(crate) fn RB_SurfacePolychain(r: &mut Renderer, poly: usize) {
    let p = r.backEndData.polys[poly];
    RB_CHECKOVERFLOW!(r, p.numVerts, 3 * (p.numVerts - 2));

    // fan triangles into the tess array
    let mut numv = r.tess.numVertexes;
    for i in 0..p.numVerts as usize {
        let pv = &r.backEndData.polyVerts[p.firstVert + i];
        set3(&mut r.tess.xyz[numv as usize], &pv.xyz);
        r.tess.texCoords[numv as usize][0][0] = pv.st[0];
        r.tess.texCoords[numv as usize][0][1] = pv.st[1];
        r.tess.vertexColors[numv as usize] = pv.modulate;

        numv += 1;
    }

    // generate fan indexes into the tess array
    let mut i = 0;
    while i < p.numVerts - 2 {
        let ni = r.tess.numIndexes as usize;
        r.tess.indexes[ni] = r.tess.numVertexes as glIndex_t;
        r.tess.indexes[ni + 1] = (r.tess.numVertexes + i + 1) as glIndex_t;
        r.tess.indexes[ni + 2] = (r.tess.numVertexes + i + 2) as glIndex_t;
        r.tess.numIndexes += 3;
        i += 1;
    }

    r.tess.numVertexes = numv;
}

pub(crate) fn RB_SurfaceTriangles(r: &mut Renderer, id: SurfId) {
    let (dlightBits, numVerts, numIndexes) = match world_data(&r.tr.world, id) {
        Some(SurfData::Triangles(srf)) => (srf.dlightBits[0], srf.verts.len() as c_int, srf.indexes.len() as c_int),
        _ => return,
    };
    r.tess.dlightBits |= dlightBits;

    RB_CHECKOVERFLOW!(r, numVerts, numIndexes);

    let Some(SurfData::Triangles(srf)) = world_data(&r.tr.world, id) else { return };

    let mut i = 0usize;
    while i + 2 < srf.indexes.len() {
        let ni = r.tess.numIndexes as usize + i;
        let si = &srf.indexes[i..i + 3];
        r.tess.indexes[ni] = r.tess.numVertexes.wrapping_add(si[0]) as glIndex_t;
        r.tess.indexes[ni + 1] = r.tess.numVertexes.wrapping_add(si[1]) as glIndex_t;
        r.tess.indexes[ni + 2] = r.tess.numVertexes.wrapping_add(si[2]) as glIndex_t;
        i += 3;
    }
    r.tess.numIndexes += numIndexes;

    let nv = r.tess.numVertexes as usize;
    let needsNormal = r.tr.shaders[r.tess.shader].needsNormal;

    for (k, dv) in srf.verts.iter().enumerate() {
        let n = nv + k;
        r.tess.xyz[n][0] = dv.xyz[0];
        r.tess.xyz[n][1] = dv.xyz[1];
        r.tess.xyz[n][2] = dv.xyz[2];

        if needsNormal != 0 {
            r.tess.normal[n][0] = dv.normal[0];
            r.tess.normal[n][1] = dv.normal[1];
            r.tess.normal[n][2] = dv.normal[2];
        }

        r.tess.texCoords[n][0] = dv.st;
        r.tess.texCoords[n][1] = dv.lightmap;

        r.tess.vertexColors[n] = dv.color;
    }

    for i in 0..numVerts {
        r.tess.vertexDlightBits[(r.tess.numVertexes + i) as usize] = dlightBits;
    }

    r.tess.numVertexes += numVerts;
}

const NUM_BEAM_SEGS: usize = 6;

pub(crate) fn RB_SurfaceBeam(r: &mut Renderer) {
    let mut perpvec = [0f32; 3];
    let mut direction = [0f32; 3];
    let mut normalized_direction = [0f32; 3];
    let mut start_points = [[0f32; 3]; NUM_BEAM_SEGS];
    let mut end_points = [[0f32; 3]; NUM_BEAM_SEGS];
    let mut oldorigin = [0f32; 3];
    let mut origin = [0f32; 3];

    let e = r.ent(r.backEnd.currentEntity).e;

    oldorigin[0] = e.oldorigin[0];
    oldorigin[1] = e.oldorigin[1];
    oldorigin[2] = e.oldorigin[2];

    origin[0] = e.origin[0];
    origin[1] = e.origin[1];
    origin[2] = e.origin[2];

    for k in 0..3 {
        direction[k] = oldorigin[k] - origin[k];
        normalized_direction[k] = direction[k];
    }

    if VectorNormalize(&mut normalized_direction) == 0.0 {
        return;
    }

    PerpendicularVector(&mut perpvec, &normalized_direction);

    let t = perpvec;
    VectorScale(&t, 4.0, &mut perpvec);

    for i in 0..NUM_BEAM_SEGS {
        RotatePointAroundVector(
            &mut start_points[i],
            &normalized_direction,
            &perpvec,
            ((360.0 / NUM_BEAM_SEGS as f64) * i as f64) as f32,
        );
        //		VectorAdd( start_points[i], origin, start_points[i] );
        VectorAdd(&start_points[i], &direction, &mut end_points[i]);
    }

    GL_Bind(r, Some(r.tr.whiteImage));

    GL_State(r, (GLS_SRCBLEND_ONE | GLS_DSTBLEND_ONE) as c_ulong);

    set_color(&mut r.glState.gl, 1.0, 0.0, 0.0, 1.0);

    let g = &r.glState.gl;
    let mut strip = Vec::with_capacity(2 * (NUM_BEAM_SEGS + 1));
    for i in 0..=NUM_BEAM_SEGS {
        strip.push(vertex(g, start_points[i % NUM_BEAM_SEGS]));
        strip.push(vertex(g, end_points[i % NUM_BEAM_SEGS]));
    }
    draw_prim(g, Prim::TriangleStrip, &strip);
}

//================================================================================

/// `(byte)(c * 0.25)`: the double product back to a byte as x86-64
/// converts it
#[inline]
fn quarter(c: u8) -> u8 {
    c_dtoi(c as f64 * 0.25) as u8
}

fn DoRailCore(r: &mut Renderer, start: &[f32], end: &[f32], up: &[f32], len: f32, spanWidth: f32) {
    let t = len / 256.0f32;

    let vbase = r.tess.numVertexes;

    let spanWidth2 = -spanWidth;
    let rgba = r.ent(r.backEnd.currentEntity).e.shaderRGBA;

    // FIXME: use quad stamp?
    let mut n = r.tess.numVertexes as usize;
    {
        let mut p = [0f32; 3];
        VectorMA(&first3(start), spanWidth, &first3(up), &mut p);
        set3(&mut r.tess.xyz[n], &p);
    }
    r.tess.texCoords[n][0][0] = 0.0;
    r.tess.texCoords[n][0][1] = 0.0;
    r.tess.vertexColors[n][0] = quarter(rgba[0]);
    r.tess.vertexColors[n][1] = quarter(rgba[1]);
    r.tess.vertexColors[n][2] = quarter(rgba[2]);
    r.tess.numVertexes += 1;

    n = r.tess.numVertexes as usize;
    {
        let mut p = [0f32; 3];
        VectorMA(&first3(start), spanWidth2, &first3(up), &mut p);
        set3(&mut r.tess.xyz[n], &p);
    }
    r.tess.texCoords[n][0][0] = 0.0;
    r.tess.texCoords[n][0][1] = 1.0;
    r.tess.vertexColors[n][0] = rgba[0];
    r.tess.vertexColors[n][1] = rgba[1];
    r.tess.vertexColors[n][2] = rgba[2];
    r.tess.numVertexes += 1;

    n = r.tess.numVertexes as usize;
    {
        let mut p = [0f32; 3];
        VectorMA(&first3(end), spanWidth, &first3(up), &mut p);
        set3(&mut r.tess.xyz[n], &p);
    }

    r.tess.texCoords[n][0][0] = t;
    r.tess.texCoords[n][0][1] = 0.0;
    r.tess.vertexColors[n][0] = rgba[0];
    r.tess.vertexColors[n][1] = rgba[1];
    r.tess.vertexColors[n][2] = rgba[2];
    r.tess.numVertexes += 1;

    n = r.tess.numVertexes as usize;
    {
        let mut p = [0f32; 3];
        VectorMA(&first3(end), spanWidth2, &first3(up), &mut p);
        set3(&mut r.tess.xyz[n], &p);
    }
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

fn DoRailDiscs(r: &mut Renderer, mut numSegs: c_int, start: &[f32], dir: &[f32], right: &[f32], up: &[f32]) {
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
        let c = q3core::libm::cos(a) as f32;
        let s = q3core::libm::sin(a) as f32;
        v[0] = (right[0] * c + up[0] * s) * scale * spanWidth as f32;
        v[1] = (right[1] * c + up[1] * s) * scale * spanWidth as f32;
        v[2] = (right[2] * c + up[2] * s) * scale * spanWidth as f32;
        VectorAdd(&first3(start), &v, &mut pos[i as usize]);

        if numSegs > 1 {
            // offset by 1 segment if we're doing a long distance shot
            let t = pos[i as usize];
            VectorAdd(&t, &first3(dir), &mut pos[i as usize]);
        }
    }

    let rgba = r.ent(r.backEnd.currentEntity).e.shaderRGBA;
    for _ in 0..numSegs {
        RB_CHECKOVERFLOW!(r, 4, 6);

        for j in 0..4usize {
            let n = r.tess.numVertexes as usize;
            set3(&mut r.tess.xyz[n], &pos[j]);
            r.tess.texCoords[n][0][0] = (j < 2) as c_int as f32;
            r.tess.texCoords[n][0][1] = (j != 0 && j != 3) as c_int as f32;
            r.tess.vertexColors[n][0] = rgba[0];
            r.tess.vertexColors[n][1] = rgba[1];
            r.tess.vertexColors[n][2] = rgba[2];
            r.tess.numVertexes += 1;

            let t = pos[j];
            VectorAdd(&t, &first3(dir), &mut pos[j]);
        }

        let nv = r.tess.numVertexes;
        for k in [0, 1, 3, 3, 1, 2] {
            r.tess.indexes[r.tess.numIndexes as usize] = (nv - 4 + k) as glIndex_t;
            r.tess.numIndexes += 1;
        }
    }
}

/// RB_SurfaceRailRinges
pub(crate) fn RB_SurfaceRailRings(r: &mut Renderer) {
    let mut vec = [0f32; 3];
    let mut right = [0f32; 3];
    let mut up = [0f32; 3];
    let mut start = [0f32; 3];
    let mut end = [0f32; 3];

    let e = r.ent(r.backEnd.currentEntity).e;

    VectorCopy(&e.oldorigin, &mut start);
    VectorCopy(&e.origin, &mut end);

    // compute variables
    VectorSubtract(&end, &start, &mut vec);
    let len = c_ftoi(VectorNormalize(&mut vec));
    MakeNormalVectors(&vec, &mut right, &mut up);
    let mut numSegs = c_ftoi(len as f32 / r_railSegmentLength.get().value());
    if numSegs <= 0 {
        numSegs = 1;
    }

    let t = vec;
    VectorScale(&t, r_railSegmentLength.get().value(), &mut vec);

    DoRailDiscs(r, numSegs, &start, &vec, &right, &up);
}

pub(crate) fn RB_SurfaceRailCore(r: &mut Renderer) {
    let mut right = [0f32; 3];
    let mut vec = [0f32; 3];
    let mut start = [0f32; 3];
    let mut end = [0f32; 3];
    let mut v1 = [0f32; 3];
    let mut v2 = [0f32; 3];

    let e = r.ent(r.backEnd.currentEntity).e;

    VectorCopy(&e.oldorigin, &mut start);
    VectorCopy(&e.origin, &mut end);

    VectorSubtract(&end, &start, &mut vec);
    let len = c_ftoi(VectorNormalize(&mut vec));

    // compute side vector
    VectorSubtract(&start, &r.backEnd.viewParms.or.origin, &mut v1);
    VectorNormalize(&mut v1);
    VectorSubtract(&end, &r.backEnd.viewParms.or.origin, &mut v2);
    VectorNormalize(&mut v2);
    CrossProduct(&v1, &v2, &mut right);
    VectorNormalize(&mut right);

    DoRailCore(r, &start, &end, &right, len as f32, r_railCoreWidth.get().integer() as f32);
}

pub(crate) fn RB_SurfaceLightningBolt(r: &mut Renderer) {
    let mut right = [0f32; 3];
    let mut vec = [0f32; 3];
    let mut start = [0f32; 3];
    let mut end = [0f32; 3];
    let mut v1 = [0f32; 3];
    let mut v2 = [0f32; 3];

    let e = r.ent(r.backEnd.currentEntity).e;

    VectorCopy(&e.oldorigin, &mut end);
    VectorCopy(&e.origin, &mut start);

    // compute variables
    VectorSubtract(&end, &start, &mut vec);
    let len = c_ftoi(VectorNormalize(&mut vec));

    // compute side vector
    VectorSubtract(&start, &r.backEnd.viewParms.or.origin, &mut v1);
    VectorNormalize(&mut v1);
    VectorSubtract(&end, &r.backEnd.viewParms.or.origin, &mut v2);
    VectorNormalize(&mut v2);
    CrossProduct(&v1, &v2, &mut right);
    VectorNormalize(&mut right);

    for _ in 0..4 {
        let mut temp = [0f32; 3];

        DoRailCore(r, &start, &end, &right, len as f32, 8.0);
        RotatePointAroundVector(&mut temp, &vec, &right, 45.0);
        VectorCopy(&temp, &mut right);
    }
}

/// VectorArrayNormalize: the inputs to this routine seem to always be
/// close to length = 1.0 (about 0.6 to 2.0), so VectorNormalizeFast is
/// safe (the C_ONLY path; no assembly version here)
fn VectorArrayNormalize(normals: &mut [vec4_t]) {
    for n in normals {
        let mut v = first3(n);
        VectorNormalizeFast(&mut v);
        set3(n, &v);
    }
}

fn LerpMeshVertexes(r: &mut Renderer, surf: &Md3Surface, backlerp: f32) {
    let e = &r.backEndData.entities[r.backEnd.currentEntity].e;
    let numVerts = surf.header.numVerts as usize;
    let nv = r.tess.numVertexes as usize;

    let base = &surf.xyzNormals;
    let newBase = (e.frame as usize).wrapping_mul(numVerts);

    let newXyzScale = (MD3_XYZ_SCALE * (1.0 - backlerp as f64)) as f32;
    let newNormalScale = (1.0 - backlerp as f64) as f32;

    let sinT = &r.tr.sinTable;
    let sin = |i: c_uint| sinT[i as usize];
    let fsize = FUNCTABLE_SIZE as c_uint;
    let fmask = FUNCTABLE_MASK as c_uint;

    if backlerp == 0.0 {
        //
        // just copy the vertexes
        //
        for k in 0..numVerts {
            let newXyz = &base[newBase + k];
            let n = nv + k;
            r.tess.xyz[n][0] = newXyz.xyz[0] as f32 * newXyzScale;
            r.tess.xyz[n][1] = newXyz.xyz[1] as f32 * newXyzScale;
            r.tess.xyz[n][2] = newXyz.xyz[2] as f32 * newXyzScale;

            let mut lat = ((newXyz.normal as c_int >> 8) & 0xff) as c_uint;
            let mut lng = (newXyz.normal as c_int & 0xff) as c_uint;
            lat = lat.wrapping_mul(fsize / 256);
            lng = lng.wrapping_mul(fsize / 256);

            // decode X as cos( lat ) * sin( long )
            // decode Y as sin( lat ) * sin( long )
            // decode Z as cos( long )

            r.tess.normal[n][0] = sin((lat + (fsize / 4)) & fmask) * sin(lng);
            r.tess.normal[n][1] = sin(lat) * sin(lng);
            r.tess.normal[n][2] = sin((lng + (fsize / 4)) & fmask);
        }
    } else {
        //
        // interpolate and copy the vertex and normal
        //
        let oldBase = (e.oldframe as usize).wrapping_mul(numVerts);

        let oldXyzScale = (MD3_XYZ_SCALE * backlerp as f64) as f32;
        let oldNormalScale = backlerp;

        for k in 0..numVerts {
            let newXyz = &base[newBase + k];
            let oldXyz = &base[oldBase + k];
            let n = nv + k;
            let mut uncompressedOldNormal = [0f32; 3];
            let mut uncompressedNewNormal = [0f32; 3];

            // interpolate the xyz
            r.tess.xyz[n][0] = oldXyz.xyz[0] as f32 * oldXyzScale + newXyz.xyz[0] as f32 * newXyzScale;
            r.tess.xyz[n][1] = oldXyz.xyz[1] as f32 * oldXyzScale + newXyz.xyz[1] as f32 * newXyzScale;
            r.tess.xyz[n][2] = oldXyz.xyz[2] as f32 * oldXyzScale + newXyz.xyz[2] as f32 * newXyzScale;

            // FIXME: interpolate lat/long instead?
            let mut lat = ((newXyz.normal as c_int >> 8) & 0xff) as c_uint;
            let mut lng = (newXyz.normal as c_int & 0xff) as c_uint;
            lat = lat.wrapping_mul(4);
            lng = lng.wrapping_mul(4);
            uncompressedNewNormal[0] = sin((lat + (fsize / 4)) & fmask) * sin(lng);
            uncompressedNewNormal[1] = sin(lat) * sin(lng);
            uncompressedNewNormal[2] = sin((lng + (fsize / 4)) & fmask);

            lat = ((oldXyz.normal as c_int >> 8) & 0xff) as c_uint;
            lng = (oldXyz.normal as c_int & 0xff) as c_uint;
            lat = lat.wrapping_mul(4);
            lng = lng.wrapping_mul(4);

            uncompressedOldNormal[0] = sin((lat + (fsize / 4)) & fmask) * sin(lng);
            uncompressedOldNormal[1] = sin(lat) * sin(lng);
            uncompressedOldNormal[2] = sin((lng + (fsize / 4)) & fmask);

            r.tess.normal[n][0] = uncompressedOldNormal[0] * oldNormalScale + uncompressedNewNormal[0] * newNormalScale;
            r.tess.normal[n][1] = uncompressedOldNormal[1] * oldNormalScale + uncompressedNewNormal[1] * newNormalScale;
            r.tess.normal[n][2] = uncompressedOldNormal[2] * oldNormalScale + uncompressedNewNormal[2] * newNormalScale;

            //			VectorNormalize (outNormal);
        }
        VectorArrayNormalize(&mut r.tess.normal[nv..nv + numVerts]);
    }
}

pub(crate) fn RB_SurfaceMesh(r: &mut Renderer, model: ModelId, lod: u8, surf: u16) {
    let Some(md3) = r.tr.models[model].md3[lod as usize].clone() else { return };
    let surface = &md3.surfaces[surf as usize];
    let e = &r.backEndData.entities[r.backEnd.currentEntity].e;
    let backlerp = if e.oldframe == e.frame { 0.0f32 } else { e.backlerp };

    RB_CHECKOVERFLOW!(r, surface.header.numVerts, surface.header.numTriangles * 3);

    LerpMeshVertexes(r, surface, backlerp);

    let indexes = surface.header.numTriangles * 3;
    let Bob = r.tess.numIndexes;
    let Doug = r.tess.numVertexes;
    for j in 0..indexes {
        r.tess.indexes[(Bob + j) as usize] =
            Doug.wrapping_add(surface.triangles[(j / 3) as usize].indexes[(j % 3) as usize]) as glIndex_t;
    }
    r.tess.numIndexes += indexes;

    let numVerts = surface.header.numVerts;
    for j in 0..numVerts {
        r.tess.texCoords[(Doug + j) as usize][0] = surface.st[j as usize].st;
        // FIXME: fill in lightmapST for completeness?
    }

    r.tess.numVertexes += surface.header.numVerts;
}

pub(crate) fn RB_SurfaceFace(r: &mut Renderer, id: SurfId) {
    let (np, ni) = match world_data(&r.tr.world, id) {
        Some(SurfData::Face(surf)) => (surf.points.len() as c_int, surf.indices.len() as c_int),
        _ => return,
    };
    RB_CHECKOVERFLOW!(r, np, ni);

    let Some(SurfData::Face(surf)) = world_data(&r.tr.world, id) else { return };

    let dlightBits = surf.dlightBits[0];
    r.tess.dlightBits |= dlightBits;

    let Bob = r.tess.numVertexes;
    let base = r.tess.numIndexes as usize;
    let mut i = ni - 1;
    while i >= 0 {
        r.tess.indexes[base + i as usize] = (surf.indices[i as usize] as c_uint).wrapping_add(Bob as c_uint);
        i -= 1;
    }

    r.tess.numIndexes += ni;

    if r.tr.shaders[r.tess.shader].needsNormal != 0 {
        let mut ndx = r.tess.numVertexes;
        for _ in 0..np {
            set3(&mut r.tess.normal[ndx as usize], &surf.plane.normal);
            ndx += 1;
        }
    }

    let mut ndx = r.tess.numVertexes as usize;
    for v in &surf.points {
        set3(&mut r.tess.xyz[ndx], &first3(v));
        r.tess.texCoords[ndx][0][0] = v[3];
        r.tess.texCoords[ndx][0][1] = v[4];
        r.tess.texCoords[ndx][1][0] = v[5];
        r.tess.texCoords[ndx][1][1] = v[6];
        // the vertex colour is packed in the last float's four bytes
        r.tess.vertexColors[ndx] = v[7].to_bits().to_ne_bytes();
        r.tess.vertexDlightBits[ndx] = dlightBits;
        ndx += 1;
    }

    r.tess.numVertexes += np;
}

fn LodErrorForVolume(r: &Renderer, local: &[f32], radius: f32) -> f32 {
    let mut world = [0f32; 3];

    // never let it go negative
    if r_lodCurveError.get().value() < 0.0 {
        return 0.0;
    }

    let ax = &r.backEnd.or.axis;
    let org = &r.backEnd.or.origin;
    world[0] = local[0] * ax[0][0] + local[1] * ax[1][0] + local[2] * ax[2][0] + org[0];
    world[1] = local[0] * ax[0][1] + local[1] * ax[1][1] + local[2] * ax[2][1] + org[1];
    world[2] = local[0] * ax[0][2] + local[1] * ax[1][2] + local[2] * ax[2][2] + org[2];

    let t = world;
    VectorSubtract(&t, &r.backEnd.viewParms.or.origin, &mut world);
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
pub(crate) fn RB_SurfaceGrid(r: &mut Renderer, id: SurfId) {
    let mut widthTable = [0 as c_int; MAX_GRID_SIZE as usize];
    let mut heightTable = [0 as c_int; MAX_GRID_SIZE as usize];

    let (dlightBits, lodOrigin, lodRadius) = match world_data(&r.tr.world, id) {
        Some(SurfData::Grid(cv)) => (cv.dlightBits[0], cv.lodOrigin, cv.lodRadius),
        _ => return,
    };
    r.tess.dlightBits |= dlightBits;

    // determine the allowable discrepance
    let lodError = LodErrorForVolume(r, &lodOrigin, lodRadius);

    // determine which rows and columns of the subdivision
    // we are actually going to use
    let (lodWidth, lodHeight, cvWidth) = {
        let Some(SurfData::Grid(cv)) = world_data(&r.tr.world, id) else { return };
        widthTable[0] = 0;
        let mut lodWidth: c_int = 1;
        let mut i = 1;
        while i < cv.width - 1 {
            if cv.widthLodError[i as usize] <= lodError {
                widthTable[lodWidth as usize] = i;
                lodWidth += 1;
            }
            i += 1;
        }
        widthTable[lodWidth as usize] = cv.width - 1;
        lodWidth += 1;

        heightTable[0] = 0;
        let mut lodHeight: c_int = 1;
        i = 1;
        while i < cv.height - 1 {
            if cv.heightLodError[i as usize] <= lodError {
                heightTable[lodHeight as usize] = i;
                lodHeight += 1;
            }
            i += 1;
        }
        heightTable[lodHeight as usize] = cv.height - 1;
        lodHeight += 1;
        (lodWidth, lodHeight, cv.width)
    };

    // very large grids may have more points or indexes than can be fit
    // in the tess structure, so we may have to issue it in multiple passes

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

        let Some(SurfData::Grid(cv)) = world_data(&r.tr.world, id) else { return };
        let needsNormal = r.tr.shaders[r.tess.shader].needsNormal;
        let mut n = numVertexes as usize;

        for i in 0..rows {
            for j in 0..lodWidth {
                let dv = &cv.verts[(heightTable[(used + i) as usize] * cvWidth + widthTable[j as usize]) as usize];

                r.tess.xyz[n][0] = dv.xyz[0];
                r.tess.xyz[n][1] = dv.xyz[1];
                r.tess.xyz[n][2] = dv.xyz[2];
                r.tess.texCoords[n][0] = dv.st;
                r.tess.texCoords[n][1] = dv.lightmap;
                if needsNormal != 0 {
                    r.tess.normal[n][0] = dv.normal[0];
                    r.tess.normal[n][1] = dv.normal[1];
                    r.tess.normal[n][2] = dv.normal[2];
                }
                r.tess.vertexColors[n] = dv.color;
                r.tess.vertexDlightBits[n] = dlightBits;
                n += 1;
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
pub(crate) fn RB_SurfaceAxis(r: &mut Renderer) {
    GL_Bind(r, Some(r.tr.whiteImage));
    r.glState.gl.line_width = 3.0;
    let mut lines = Vec::with_capacity(6);
    for axis in 0..3 {
        let mut end = [0.0; 3];
        end[axis] = 16.0;
        set_color(&mut r.glState.gl, (axis == 0) as i32 as f32, (axis == 1) as i32 as f32, (axis == 2) as i32 as f32, 1.0);
        lines.push(vertex(&r.glState.gl, [0.0; 3]));
        lines.push(vertex(&r.glState.gl, end));
    }
    draw_prim(&r.glState.gl, Prim::Lines, &lines);
    r.glState.gl.line_width = 1.0;
}

//===========================================================================

/// RB_SurfaceEntity: entities that have a single procedurally generated
/// surface
pub(crate) fn RB_SurfaceEntity(r: &mut Renderer) {
    match r.ent(r.backEnd.currentEntity).e.reType {
        RT_SPRITE => RB_SurfaceSprite(r),
        RT_BEAM => RB_SurfaceBeam(r),
        RT_RAIL_CORE => RB_SurfaceRailCore(r),
        RT_RAIL_RINGS => RB_SurfaceRailRings(r),
        RT_LIGHTNING => RB_SurfaceLightningBolt(r),
        _ => RB_SurfaceAxis(r),
    }
}

pub(crate) fn RB_SurfaceBad() {
    ri_printf!(PRINT_ALL, "Bad surface tesselated.\n");
}

/// The C's `rb_surfaceTable[ *surface ]( surface )`: the surface's
/// tesselator by its type (no loader makes id's SF_DISPLAY_LIST, so it
/// is gone).
pub(crate) fn rb_surface(r: &mut Renderer, surface: SurfRef) {
    match surface {
        SurfRef::World(id) => match world_data(&r.tr.world, id) {
            Some(SurfData::Face(_)) => RB_SurfaceFace(r, id),
            Some(SurfData::Grid(_)) => RB_SurfaceGrid(r, id),
            Some(SurfData::Triangles(_)) => RB_SurfaceTriangles(r, id),
            // RB_SurfaceSkip, and RB_SurfaceFlare, whose body the C has #if 0'd
            Some(SurfData::Skip) | Some(SurfData::Flare(_)) => {}
            None => RB_SurfaceBad(),
        },
        SurfRef::Poly(p) => RB_SurfacePolychain(r, p),
        SurfRef::Md3 { model, lod, surf } => RB_SurfaceMesh(r, model, lod, surf),
        SurfRef::Entity => RB_SurfaceEntity(r),
        SurfRef::Bad => RB_SurfaceBad(),
    }
}
