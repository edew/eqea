//! tr_sky.c: the sky: the sky triangles in `tess` are projected onto the
//! six sides of a box around the viewer to find which blocks of each side
//! to draw (the outer box, drawn directly), and the cloud layers are
//! tesselated into `tess` for the generic stage iterator; plus the sun.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;
use crate::tr_main::Renderer;
use crate::tr_backend::{GL_Bind, GL_State};
use crate::tr_init::{r_fastsky, r_showsky};

use crate::tr_shade::{RB_StageIteratorGeneric};
use q3shared::q_math::{Q_acos, VectorNormalize, vec3_origin};

const SKY_SUBDIVISIONS: usize = 8;
const HALF_SKY_SUBDIVISIONS: c_int = (SKY_SUBDIVISIONS / 2) as c_int;

/*
===================================================================================

POLYGON TO BOX SIDE PROJECTION

===================================================================================
*/

static sky_clip: [vec3_t; 6] = [
    [1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, 1.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
];

// s = [0]/[2], t = [1]/[2]
static vec_to_st: [[c_int; 3]; 6] = [
    [-2, 3, 1],
    [2, 3, -1],
    [1, 3, 2],
    [-1, 3, -2],
    [-2, -1, 3],
    [-2, 1, -3],
    //	{-1,2,3},
    //	{1,2,-3}
];

unsafe fn AddSkyPolygon(r: &mut Renderer, nump: c_int, mut vecs: *mut f32) {
    let mut v = [0f32; 3];
    let mut av = [0f32; 3];
    let axis: usize;

    // decide which face it maps to
    VectorCopy(addr_of_mut!(vec3_origin), &mut v);
    let mut vp = vecs;
    for _ in 0..nump {
        VectorAdd(vp, addr_of_mut!(v), addr_of_mut!(v));
        vp = vp.add(3);
    }
    av[0] = (v[0] as f64).abs() as f32;
    av[1] = (v[1] as f64).abs() as f32;
    av[2] = (v[2] as f64).abs() as f32;
    if av[0] > av[1] && av[0] > av[2] {
        if v[0] < 0.0 {
            axis = 1;
        } else {
            axis = 0;
        }
    } else if av[1] > av[2] && av[1] > av[0] {
        if v[1] < 0.0 {
            axis = 3;
        } else {
            axis = 2;
        }
    } else {
        if v[2] < 0.0 {
            axis = 5;
        } else {
            axis = 4;
        }
    }

    // project new texture coords
    for _ in 0..nump {
        let s: f32;
        let t: f32;
        let dv: f32;
        let mut j = vec_to_st[axis][2];
        if j > 0 {
            dv = *vecs.offset((j - 1) as isize);
        } else {
            dv = -*vecs.offset((-j - 1) as isize);
        }
        if (dv as f64) < 0.001 {
            vecs = vecs.add(3);
            continue; // don't divide by zero
        }
        j = vec_to_st[axis][0];
        if j < 0 {
            s = -*vecs.offset((-j - 1) as isize) / dv;
        } else {
            s = *vecs.offset((j - 1) as isize) / dv;
        }
        j = vec_to_st[axis][1];
        if j < 0 {
            t = -*vecs.offset((-j - 1) as isize) / dv;
        } else {
            t = *vecs.offset((j - 1) as isize) / dv;
        }

        if s < r.sky.sky_mins[0][axis] {
            r.sky.sky_mins[0][axis] = s;
        }
        if t < r.sky.sky_mins[1][axis] {
            r.sky.sky_mins[1][axis] = t;
        }
        if s > r.sky.sky_maxs[0][axis] {
            r.sky.sky_maxs[0][axis] = s;
        }
        if t > r.sky.sky_maxs[1][axis] {
            r.sky.sky_maxs[1][axis] = t;
        }
        vecs = vecs.add(3);
    }
}

const ON_EPSILON: f32 = 0.1f32; // point on plane side epsilon
const MAX_CLIP_VERTS: usize = 64;

unsafe fn ClipSkyPolygon(r: &mut Renderer, nump: c_int, vecs: *mut f32, stage: c_int) {
    let mut front: qboolean;
    let mut back: qboolean;
    let mut d: f32;
    let mut dists = [0f32; MAX_CLIP_VERTS];
    let mut sides = [0 as c_int; MAX_CLIP_VERTS];
    let mut newv = [[[0f32; 3]; MAX_CLIP_VERTS]; 2];
    let mut newc = [0usize; 2];

    if nump > MAX_CLIP_VERTS as c_int - 2 {
        ri_error!(ERR_DROP, "ClipSkyPolygon: MAX_CLIP_VERTS");
    }
    if stage == 6 {
        // fully clipped, so draw it
        AddSkyPolygon(r, nump, vecs);
        return;
    }

    front = qfalse;
    back = qfalse;
    let norm = addr_of!(sky_clip[stage as usize]) as *mut f32;
    let mut v = vecs;
    let mut i = 0usize;
    while (i as c_int) < nump {
        d = DotProduct(v, norm);
        if d > ON_EPSILON {
            front = qtrue;
            sides[i] = SIDE_FRONT;
        } else if d < -ON_EPSILON {
            back = qtrue;
            sides[i] = SIDE_BACK;
        } else {
            sides[i] = SIDE_ON;
        }
        dists[i] = d;
        i += 1;
        v = v.add(3);
    }

    if front == 0 || back == 0 {
        // not clipped
        ClipSkyPolygon(r, nump, vecs, stage + 1);
        return;
    }

    // clip it
    sides[i] = sides[0];
    dists[i] = dists[0];
    VectorCopy(vecs, vecs.add(i * 3));
    newc[0] = 0;
    newc[1] = 0;

    v = vecs;
    i = 0;
    while (i as c_int) < nump {
        match sides[i] {
            SIDE_FRONT => {
                VectorCopy(v, &mut newv[0][newc[0]]);
                newc[0] += 1;
            }
            SIDE_BACK => {
                VectorCopy(v, &mut newv[1][newc[1]]);
                newc[1] += 1;
            }
            SIDE_ON => {
                VectorCopy(v, &mut newv[0][newc[0]]);
                newc[0] += 1;
                VectorCopy(v, &mut newv[1][newc[1]]);
                newc[1] += 1;
            }
            _ => {}
        }

        if sides[i] == SIDE_ON || sides[i + 1] == SIDE_ON || sides[i + 1] == sides[i] {
            i += 1;
            v = v.add(3);
            continue;
        }

        d = dists[i] / (dists[i] - dists[i + 1]);
        for j in 0..3 {
            let e = *v.add(j) + d * (*v.add(j + 3) - *v.add(j));
            newv[0][newc[0]][j] = e;
            newv[1][newc[1]][j] = e;
        }
        newc[0] += 1;
        newc[1] += 1;
        i += 1;
        v = v.add(3);
    }

    // continue
    ClipSkyPolygon(r, newc[0] as c_int, addr_of_mut!(newv[0]) as *mut f32, stage + 1);
    ClipSkyPolygon(r, newc[1] as c_int, addr_of_mut!(newv[1]) as *mut f32, stage + 1);
}

unsafe fn ClearSkyBox(r: &mut Renderer) {
    for i in 0..6 {
        r.sky.sky_mins[1][i] = 9999.0;
        r.sky.sky_mins[0][i] = 9999.0;
        r.sky.sky_maxs[1][i] = -9999.0;
        r.sky.sky_maxs[0][i] = -9999.0;
    }
}

pub(crate) unsafe fn RB_ClipSkyPolygons(r: &mut Renderer, input: *mut shaderCommands_t) {
    let mut p = [[0f32; 3]; 5]; // need one extra point for clipping

    ClearSkyBox(r);

    let mut i = 0;
    while i < (*input).numIndexes {
        for j in 0..3 {
            let idx = (*input).indexes[(i + j) as usize] as usize;
            VectorSubtract(
                addr_of_mut!((*input).xyz[idx]),
                &r.backEnd.viewParms.or.origin,
                &mut p[j as usize],
            );
        }
        ClipSkyPolygon(r, 3, addr_of_mut!(p) as *mut f32, 0);
        i += 3;
    }
}

/*
===================================================================================

CLOUD VERTEX GENERATION

===================================================================================
*/

// 1 = s, 2 = t, 3 = 2048
static st_to_vec: [[c_int; 3]; 6] = [
    [3, -1, 2],
    [-3, 1, 2],
    [1, 3, 2],
    [-1, -3, 2],
    [-2, -1, 3], // 0 degrees yaw, look straight up
    [2, -1, -3], // look straight down
];

/// MakeSkyVec: s, t range from -1 to 1
unsafe fn MakeSkyVec(r: &mut Renderer, mut s: f32, mut t: f32, axis: c_int, outSt: *mut f32, outXYZ: *mut f32) {
    let mut b = [0f32; 3];

    let boxSize = (r.backEnd.viewParms.zFar as f64 / 1.75) as f32; // div sqrt(3)
    b[0] = s * boxSize;
    b[1] = t * boxSize;
    b[2] = boxSize;

    for j in 0..3 {
        let k = st_to_vec[axis as usize][j];
        if k < 0 {
            *outXYZ.add(j) = -b[(-k - 1) as usize];
        } else {
            *outXYZ.add(j) = b[(k - 1) as usize];
        }
    }

    // avoid bilerp seam
    s = ((s + 1.0) as f64 * 0.5) as f32;
    t = ((t + 1.0) as f64 * 0.5) as f32;
    if s < r.sky.sky_min {
        s = r.sky.sky_min;
    } else if s > r.sky.sky_max {
        s = r.sky.sky_max;
    }

    if t < r.sky.sky_min {
        t = r.sky.sky_min;
    } else if t > r.sky.sky_max {
        t = r.sky.sky_max;
    }

    t = (1.0 - t as f64) as f32;

    if !outSt.is_null() {
        *outSt = s;
        *outSt.add(1) = t;
    }
}

static sky_texorder: [c_int; 6] = [0, 2, 1, 3, 4, 5];

unsafe fn DrawSkySide(r: &mut Renderer, image: *mut image_t, mins: &[c_int; 2], maxs: &[c_int; 2]) {
    GL_Bind(r, image);

    let mut t = mins[1] + HALF_SKY_SUBDIVISIONS;
    while t < maxs[1] + HALF_SKY_SUBDIVISIONS {
        qgl().Begin(GL_TRIANGLE_STRIP);

        let mut s = mins[0] + HALF_SKY_SUBDIVISIONS;
        while s <= maxs[0] + HALF_SKY_SUBDIVISIONS {
            let (tu, su) = (t as usize, s as usize);
            qgl().TexCoord2fv(r.sky.s_skyTexCoords[tu][su].as_ptr());
            qgl().Vertex3fv(r.sky.s_skyPoints[tu][su].as_ptr());

            qgl().TexCoord2fv(r.sky.s_skyTexCoords[tu + 1][su].as_ptr());
            qgl().Vertex3fv(r.sky.s_skyPoints[tu + 1][su].as_ptr());
            s += 1;
        }

        qgl().End();
        t += 1;
    }
}

/// `floor( x * HALF_SKY_SUBDIVISIONS ) / HALF_SKY_SUBDIVISIONS`
#[inline]
fn floor_subd(x: f32) -> f32 {
    (((x * HALF_SKY_SUBDIVISIONS as f32) as f64).floor() / HALF_SKY_SUBDIVISIONS as f64) as f32
}

/// `ceil( x * HALF_SKY_SUBDIVISIONS ) / HALF_SKY_SUBDIVISIONS`
#[inline]
fn ceil_subd(x: f32) -> f32 {
    (((x * HALF_SKY_SUBDIVISIONS as f32) as f64).ceil() / HALF_SKY_SUBDIVISIONS as f64) as f32
}

unsafe fn DrawSkyBox(r: &mut Renderer, shader: *mut shader_t) {
    r.sky.sky_min = 0.0;
    r.sky.sky_max = 1.0;

    Com_Memset(addr_of_mut!(r.sky.s_skyTexCoords) as *mut c_void, 0, size_of_val(&*addr_of!(r.sky.s_skyTexCoords)));

    for i in 0..6usize {
        let mut sky_mins_subd = [0 as c_int; 2];
        let mut sky_maxs_subd = [0 as c_int; 2];

        r.sky.sky_mins[0][i] = floor_subd(r.sky.sky_mins[0][i]);
        r.sky.sky_mins[1][i] = floor_subd(r.sky.sky_mins[1][i]);
        r.sky.sky_maxs[0][i] = ceil_subd(r.sky.sky_maxs[0][i]);
        r.sky.sky_maxs[1][i] = ceil_subd(r.sky.sky_maxs[1][i]);

        if (r.sky.sky_mins[0][i] >= r.sky.sky_maxs[0][i]) || (r.sky.sky_mins[1][i] >= r.sky.sky_maxs[1][i]) {
            continue;
        }

        sky_mins_subd[0] = c_ftoi(r.sky.sky_mins[0][i] * HALF_SKY_SUBDIVISIONS as f32);
        sky_mins_subd[1] = c_ftoi(r.sky.sky_mins[1][i] * HALF_SKY_SUBDIVISIONS as f32);
        sky_maxs_subd[0] = c_ftoi(r.sky.sky_maxs[0][i] * HALF_SKY_SUBDIVISIONS as f32);
        sky_maxs_subd[1] = c_ftoi(r.sky.sky_maxs[1][i] * HALF_SKY_SUBDIVISIONS as f32);

        for k in 0..2 {
            if sky_mins_subd[k] < -HALF_SKY_SUBDIVISIONS {
                sky_mins_subd[k] = -HALF_SKY_SUBDIVISIONS;
            } else if sky_mins_subd[k] > HALF_SKY_SUBDIVISIONS {
                sky_mins_subd[k] = HALF_SKY_SUBDIVISIONS;
            }
        }
        for k in 0..2 {
            if sky_maxs_subd[k] < -HALF_SKY_SUBDIVISIONS {
                sky_maxs_subd[k] = -HALF_SKY_SUBDIVISIONS;
            } else if sky_maxs_subd[k] > HALF_SKY_SUBDIVISIONS {
                sky_maxs_subd[k] = HALF_SKY_SUBDIVISIONS;
            }
        }

        //
        // iterate through the subdivisions
        //
        let mut t = sky_mins_subd[1] + HALF_SKY_SUBDIVISIONS;
        while t <= sky_maxs_subd[1] + HALF_SKY_SUBDIVISIONS {
            let mut s = sky_mins_subd[0] + HALF_SKY_SUBDIVISIONS;
            while s <= sky_maxs_subd[0] + HALF_SKY_SUBDIVISIONS {
                let st = r.sky.s_skyTexCoords[t as usize][s as usize].as_mut_ptr();
                let xyz = r.sky.s_skyPoints[t as usize][s as usize].as_mut_ptr();
                MakeSkyVec(
                    r,
                    (s - HALF_SKY_SUBDIVISIONS) as f32 / HALF_SKY_SUBDIVISIONS as f32,
                    (t - HALF_SKY_SUBDIVISIONS) as f32 / HALF_SKY_SUBDIVISIONS as f32,
                    i as c_int,
                    st,
                    xyz,
                );
                s += 1;
            }
            t += 1;
        }

        DrawSkySide(r, (*shader).sky.outerbox[sky_texorder[i] as usize], &sky_mins_subd, &sky_maxs_subd);
    }
}

unsafe fn FillCloudySkySide(r: &mut Renderer, mins: &[c_int; 2], maxs: &[c_int; 2], addIndexes: qboolean) {
    let vertexStart = r.tess.numVertexes;

    let tHeight = maxs[1] - mins[1] + 1;
    let sWidth = maxs[0] - mins[0] + 1;

    let mut t = mins[1] + HALF_SKY_SUBDIVISIONS;
    while t <= maxs[1] + HALF_SKY_SUBDIVISIONS {
        let mut s = mins[0] + HALF_SKY_SUBDIVISIONS;
        while s <= maxs[0] + HALF_SKY_SUBDIVISIONS {
            let (tu, su) = (t as usize, s as usize);
            let n = r.tess.numVertexes as usize;
            VectorAdd(
                addr_of_mut!(r.sky.s_skyPoints[tu][su]),
                &r.backEnd.viewParms.or.origin,
                addr_of_mut!(r.tess.xyz[n]),
            );
            r.tess.texCoords[n][0][0] = r.sky.s_skyTexCoords[tu][su][0];
            r.tess.texCoords[n][0][1] = r.sky.s_skyTexCoords[tu][su][1];

            r.tess.numVertexes += 1;

            if r.tess.numVertexes >= SHADER_MAX_VERTEXES {
                ri_error!(ERR_DROP, "SHADER_MAX_VERTEXES hit in FillCloudySkySide()\n");
            }
            s += 1;
        }
        t += 1;
    }

    // only add indexes for one pass, otherwise it would draw multiple times for each pass
    if addIndexes != 0 {
        for t in 0..tHeight - 1 {
            for s in 0..sWidth - 1 {
                for v in [
                    vertexStart + s + t * sWidth,
                    vertexStart + s + (t + 1) * sWidth,
                    vertexStart + s + 1 + t * sWidth,
                    vertexStart + s + (t + 1) * sWidth,
                    vertexStart + s + 1 + (t + 1) * sWidth,
                    vertexStart + s + 1 + t * sWidth,
                ] {
                    r.tess.indexes[r.tess.numIndexes as usize] = v as glIndex_t;
                    r.tess.numIndexes += 1;
                }
            }
        }
    }
}

unsafe fn FillCloudBox(r: &mut Renderer, _shader: *const shader_t, stage: c_int) {
    for i in 0..6usize {
        let mut sky_mins_subd = [0 as c_int; 2];
        let mut sky_maxs_subd = [0 as c_int; 2];

        // the C's `if ( 1 ) // FIXME? shader->sky.fullClouds )` branch; its
        // else branch is dead
        let MIN_T = -HALF_SKY_SUBDIVISIONS as f32;

        // still don't want to draw the bottom, even if fullClouds
        if i == 5 {
            continue;
        }

        r.sky.sky_mins[0][i] = floor_subd(r.sky.sky_mins[0][i]);
        r.sky.sky_mins[1][i] = floor_subd(r.sky.sky_mins[1][i]);
        r.sky.sky_maxs[0][i] = ceil_subd(r.sky.sky_maxs[0][i]);
        r.sky.sky_maxs[1][i] = ceil_subd(r.sky.sky_maxs[1][i]);

        if (r.sky.sky_mins[0][i] >= r.sky.sky_maxs[0][i]) || (r.sky.sky_mins[1][i] >= r.sky.sky_maxs[1][i]) {
            continue;
        }

        sky_mins_subd[0] = myftol(r.sky.sky_mins[0][i] * HALF_SKY_SUBDIVISIONS as f32);
        sky_mins_subd[1] = myftol(r.sky.sky_mins[1][i] * HALF_SKY_SUBDIVISIONS as f32);
        sky_maxs_subd[0] = myftol(r.sky.sky_maxs[0][i] * HALF_SKY_SUBDIVISIONS as f32);
        sky_maxs_subd[1] = myftol(r.sky.sky_maxs[1][i] * HALF_SKY_SUBDIVISIONS as f32);

        if sky_mins_subd[0] < -HALF_SKY_SUBDIVISIONS {
            sky_mins_subd[0] = -HALF_SKY_SUBDIVISIONS;
        } else if sky_mins_subd[0] > HALF_SKY_SUBDIVISIONS {
            sky_mins_subd[0] = HALF_SKY_SUBDIVISIONS;
        }
        if (sky_mins_subd[1] as f32) < MIN_T {
            sky_mins_subd[1] = c_ftoi(MIN_T);
        } else if sky_mins_subd[1] > HALF_SKY_SUBDIVISIONS {
            sky_mins_subd[1] = HALF_SKY_SUBDIVISIONS;
        }

        if sky_maxs_subd[0] < -HALF_SKY_SUBDIVISIONS {
            sky_maxs_subd[0] = -HALF_SKY_SUBDIVISIONS;
        } else if sky_maxs_subd[0] > HALF_SKY_SUBDIVISIONS {
            sky_maxs_subd[0] = HALF_SKY_SUBDIVISIONS;
        }
        if (sky_maxs_subd[1] as f32) < MIN_T {
            sky_maxs_subd[1] = c_ftoi(MIN_T);
        } else if sky_maxs_subd[1] > HALF_SKY_SUBDIVISIONS {
            sky_maxs_subd[1] = HALF_SKY_SUBDIVISIONS;
        }

        //
        // iterate through the subdivisions
        //
        let mut t = sky_mins_subd[1] + HALF_SKY_SUBDIVISIONS;
        while t <= sky_maxs_subd[1] + HALF_SKY_SUBDIVISIONS {
            let mut s = sky_mins_subd[0] + HALF_SKY_SUBDIVISIONS;
            while s <= sky_maxs_subd[0] + HALF_SKY_SUBDIVISIONS {
                let (tu, su) = (t as usize, s as usize);
                let xyz = r.sky.s_skyPoints[tu][su].as_mut_ptr();
                MakeSkyVec(
                    r,
                    (s - HALF_SKY_SUBDIVISIONS) as f32 / HALF_SKY_SUBDIVISIONS as f32,
                    (t - HALF_SKY_SUBDIVISIONS) as f32 / HALF_SKY_SUBDIVISIONS as f32,
                    i as c_int,
                    null_mut(),
                    xyz,
                );

                r.sky.s_skyTexCoords[tu][su][0] = r.sky.s_cloudTexCoords[i][tu][su][0];
                r.sky.s_skyTexCoords[tu][su][1] = r.sky.s_cloudTexCoords[i][tu][su][1];
                s += 1;
            }
            t += 1;
        }

        // only add indexes for first stage
        FillCloudySkySide(r, &sky_mins_subd, &sky_maxs_subd, (stage == 0) as qboolean);
    }
}

pub(crate) unsafe fn R_BuildCloudData(r: &mut Renderer, input: *mut shaderCommands_t) {
    let _shader = (*input).shader;

    // assert( shader->isSky ): NDEBUG

    r.sky.sky_min = (1.0 / 256.0f32 as f64) as f32; // FIXME: not correct?
    r.sky.sky_max = (255.0 / 256.0f32 as f64) as f32;

    // set up for drawing
    r.tess.numIndexes = 0;
    r.tess.numVertexes = 0;

    if (*(*input).shader).sky.cloudHeight != 0.0 {
        for i in 0..MAX_SHADER_STAGES {
            if (*r.tess.xstages.add(i as usize)).is_null() {
                break;
            }
            FillCloudBox(r, (*input).shader, i);
        }
    }
}

/// `SQR(a)`
#[inline]
fn SQR(a: f32) -> f32 {
    a * a
}

/// R_InitSkyTexCoords: called when a sky shader is parsed
pub(crate) unsafe fn R_InitSkyTexCoords(r: &mut Renderer, heightCloud: f32) {
    let radiusWorld = 4096f32;
    let mut skyVec = [0f32; 3];
    let mut v = [0f32; 3];

    // init zfar so MakeSkyVec works even though
    // a world hasn't been bounded
    r.backEnd.viewParms.zFar = 1024.0;

    for i in 0..6usize {
        for t in 0..=SKY_SUBDIVISIONS {
            for s in 0..=SKY_SUBDIVISIONS {
                // compute vector from view origin to sky side integral point
                MakeSkyVec(
                    r,
                    (s as c_int - HALF_SKY_SUBDIVISIONS) as f32 / HALF_SKY_SUBDIVISIONS as f32,
                    (t as c_int - HALF_SKY_SUBDIVISIONS) as f32 / HALF_SKY_SUBDIVISIONS as f32,
                    i as c_int,
                    null_mut(),
                    skyVec.as_mut_ptr(),
                );

                // compute parametric value 'p' that intersects with cloud layer
                let inner = SQR(skyVec[2]) * SQR(radiusWorld)
                    + 2.0 * SQR(skyVec[0]) * radiusWorld * heightCloud
                    + SQR(skyVec[0]) * SQR(heightCloud)
                    + 2.0 * SQR(skyVec[1]) * radiusWorld * heightCloud
                    + SQR(skyVec[1]) * SQR(heightCloud)
                    + 2.0 * SQR(skyVec[2]) * radiusWorld * heightCloud
                    + SQR(skyVec[2]) * SQR(heightCloud);
                let p = ((1.0f32 / (2.0 * DotProduct(&skyVec, &skyVec))) as f64
                    * ((-2.0 * skyVec[2] * radiusWorld) as f64 + 2.0 * (inner as f64).sqrt()))
                    as f32;

                r.sky.s_cloudTexP[i][t][s] = p;

                // compute intersection point based on p
                VectorScale(&skyVec, p, &mut v);
                v[2] += radiusWorld;

                // compute vector from world origin to intersection point 'v'
                VectorNormalize(v.as_mut_ptr());

                let sRad = Q_acos(v[0]);
                let tRad = Q_acos(v[1]);

                r.sky.s_cloudTexCoords[i][t][s][0] = sRad;
                r.sky.s_cloudTexCoords[i][t][s][1] = tRad;
            }
        }
    }
}

//======================================================================================

/// RB_StageIteratorSky: all of the visible sky triangles are in tess.
/// Other things could be stuck in here, like birds in the sky, etc
pub unsafe fn RB_StageIteratorSky(r: &mut Renderer) {
    if r_fastsky.get().integer() != 0 {
        return;
    }

    // go through all the polygons and project them onto
    // the sky box to see which blocks on each side need
    // to be drawn
    let input = addr_of_mut!(r.tess);
    RB_ClipSkyPolygons(r, input);

    // r_showsky will let all the sky blocks be drawn in
    // front of everything to allow developers to see how
    // much sky is getting sucked in
    if r_showsky.get().integer() != 0 {
        qgl().DepthRange(0.0, 0.0);
    } else {
        qgl().DepthRange(1.0, 1.0);
    }

    // draw the outer skybox
    if !(*r.tess.shader).sky.outerbox[0].is_null() && (*r.tess.shader).sky.outerbox[0] != r.tr.defaultImage {
        qgl().Color3f(r.tr.identityLight, r.tr.identityLight, r.tr.identityLight);

        qgl().PushMatrix();
        GL_State(0);
        qgl().Translatef(
            r.backEnd.viewParms.or.origin[0],
            r.backEnd.viewParms.or.origin[1],
            r.backEnd.viewParms.or.origin[2]
        );

        DrawSkyBox(r, r.tess.shader);

        qgl().PopMatrix();
    }

    // generate the vertexes for all the clouds, which will be drawn
    // by the generic shader routine
    let input = addr_of_mut!(r.tess);
    R_BuildCloudData(r, input);

    RB_StageIteratorGeneric(r);

    // draw the inner skybox

    // back to normal depth range
    qgl().DepthRange(0.0, 1.0);

    // note that sky was drawn so we will draw a sun later
    r.backEnd.skyRenderedThisView = qtrue;
}

use std::mem::size_of_val;

/// tr_sky.c's file statics, in the [`Renderer`](crate::tr_main::Renderer).
pub struct SkyState {
    pub(crate) s_cloudTexCoords: [[[[f32; 2]; SKY_SUBDIVISIONS + 1]; SKY_SUBDIVISIONS + 1]; 6],
    pub(crate) s_cloudTexP: [[[f32; SKY_SUBDIVISIONS + 1]; SKY_SUBDIVISIONS + 1]; 6],
    pub(crate) sky_mins: [[f32; 6]; 2],
    pub(crate) sky_maxs: [[f32; 6]; 2],
    pub(crate) sky_min: f32,
    pub(crate) sky_max: f32,
    pub(crate) s_skyPoints: [[vec3_t; SKY_SUBDIVISIONS + 1]; SKY_SUBDIVISIONS + 1],
    pub(crate) s_skyTexCoords: [[[f32; 2]; SKY_SUBDIVISIONS + 1]; SKY_SUBDIVISIONS + 1],
}

impl SkyState {
    pub(crate) const fn new() -> Self {
        SkyState {
            s_cloudTexCoords: [[[[0.0; 2]; SKY_SUBDIVISIONS + 1]; SKY_SUBDIVISIONS + 1]; 6],
            s_cloudTexP: [[[0.0; SKY_SUBDIVISIONS + 1]; SKY_SUBDIVISIONS + 1]; 6],
            sky_mins: [[0.0; 6]; 2],
            sky_maxs: [[0.0; 6]; 2],
            sky_min: 0.0,
            sky_max: 0.0,
            s_skyPoints: [[[0.0; 3]; SKY_SUBDIVISIONS + 1]; SKY_SUBDIVISIONS + 1],
            s_skyTexCoords: [[[0.0; 2]; SKY_SUBDIVISIONS + 1]; SKY_SUBDIVISIONS + 1],
        }
    }
}
