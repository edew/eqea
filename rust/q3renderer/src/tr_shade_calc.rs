//! tr_shade_calc.c: the per-vertex calculations of a shader stage: the
//! deforms (wave, normals, bulge, move, autosprite, autosprite2, text),
//! the colour and alpha generators (entity, wave, fog, specular, diffuse
//! lighting) and the texture coordinate generators and modifiers (fog,
//! environment map, turbulence, scale, scroll, transform, rotate,
//! stretch).
//!
//! Found in the C (undefined behaviour; the port stops at the bound):
//! - RB_CalcColorFromOneMinusEntity writes `invModulate[3]` into a
//!   three-byte array and then reads it as an int (four bytes): the port
//!   makes the array four bytes, so the int is the four inverted bytes
//!   (alpha included, which the comment says the alpha generator fixes).
//! - RB_CalcFogTexCoords leaves `fogDepthVector` uninitialised for a fog
//!   without a surface and still computes `t` from it (the result is then
//!   1/32 or 31/32 depending on stack garbage): the port zeroes it, so `t`
//!   is 0 there and the coordinate 31/32 (the eye is always inside such a
//!   fog).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;

use crate::tr_image::R_FogFactor;

use crate::tr_noise::R_NoiseGet4f;

use crate::tr_shadows::RB_ProjectionShadowDeform;
use crate::tr_surface::{RB_AddQuadStamp, RB_AddQuadStampExt};
use q3shared::q_math::{vec3_origin, Q_rsqrt, VectorNormalize};

/// `WAVEVALUE(table, base, amplitude, phase, freq)`
#[inline]
fn WAVEVALUE(table: &[f32; 1024], shaderTime: f32, base: f32, amplitude: f32, phase: f32, freq: f32) -> f32 {
    base + table[(myftol((phase + shaderTime * freq) * FUNCTABLE_SIZE as f32) & FUNCTABLE_MASK) as usize] * amplitude
}

fn TableForFunc(tr: &trGlobals_t, shader: ShaderId, func: genFunc_t) -> &[f32; 1024] {
    match func {
        GF_SIN => return &tr.sinTable,
        GF_TRIANGLE => return &tr.triangleTable,
        GF_SQUARE => return &tr.squareTable,
        GF_SAWTOOTH => return &tr.sawToothTable,
        GF_INVERSE_SAWTOOTH => return &tr.inverseSawToothTable,
        _ => {}
    }

    ri_error!(
        ERR_DROP,
        "TableForFunc called with invalid function '%d' in shader '%s'\n",
        func as c_int,
        tr.shaders[shader].name
    );
}

/// EvalWaveForm: evaluates a given waveForm_t, referencing
/// backEnd.refdef.time directly
fn EvalWaveForm(r: &Renderer, wf: &waveForm_t) -> f32 {
    let table = TableForFunc(&r.tr, r.tess.shader, wf.func);

    WAVEVALUE(table, r.tess.shaderTime, wf.base, wf.amplitude, wf.phase, wf.frequency)
}

fn EvalWaveFormClamped(r: &Renderer, wf: &waveForm_t) -> f32 {
    let glow = EvalWaveForm(r, wf);

    if glow < 0.0 {
        return 0.0;
    }

    if glow > 1.0 {
        return 1.0;
    }

    glow
}

/// RB_CalcStretchTexCoords: bundle `b`'s coordinates
pub(crate) fn RB_CalcStretchTexCoords(r: &mut Renderer, wf: &waveForm_t, b: usize) {
    let mut tmi = texModInfo_t::default();

    let p = 1.0f32 / EvalWaveForm(r, wf);

    tmi.matrix[0][0] = p;
    tmi.matrix[1][0] = 0.0;
    tmi.translate[0] = 0.5f32 - 0.5f32 * p;

    tmi.matrix[0][1] = 0.0;
    tmi.matrix[1][1] = p;
    tmi.translate[1] = 0.5f32 - 0.5f32 * p;

    RB_CalcTransformTexCoords(r, &tmi, b);
}

/*
====================================================================

DEFORMATIONS

====================================================================
*/

pub(crate) fn RB_CalcDeformVertexes(r: &mut Renderer, ds: &deformStage_t) {
    let mut offset = [0f32; 3];
    let mut scale: f32;
    let n = r.tess.numVertexes as usize;

    if ds.deformationWave.frequency == 0.0 {
        scale = EvalWaveForm(r, &ds.deformationWave);

        for i in 0..n {
            VectorScale(&first3(&r.tess.normal[i]), scale, &mut offset);

            r.tess.xyz[i][0] += offset[0];
            r.tess.xyz[i][1] += offset[1];
            r.tess.xyz[i][2] += offset[2];
        }
    } else {
        let table = TableForFunc(&r.tr, r.tess.shader, ds.deformationWave.func);
        let tess = &mut r.tess;

        for i in 0..n {
            let off = (tess.xyz[i][0] + tess.xyz[i][1] + tess.xyz[i][2]) * ds.deformationSpread;

            scale = WAVEVALUE(
                table,
                tess.shaderTime,
                ds.deformationWave.base,
                ds.deformationWave.amplitude,
                ds.deformationWave.phase + off,
                ds.deformationWave.frequency,
            );

            VectorScale(&first3(&tess.normal[i]), scale, &mut offset);

            tess.xyz[i][0] += offset[0];
            tess.xyz[i][1] += offset[1];
            tess.xyz[i][2] += offset[2];
        }
    }
}

/// RB_CalcDeformNormals: wiggle the normals for wavy environment mapping
pub(crate) fn RB_CalcDeformNormals(r: &mut Renderer, ds: &deformStage_t) {
    let mut scale: f32;

    for i in 0..r.tess.numVertexes as usize {
        let xyz = r.tess.xyz[i];

        scale = 0.98f32;
        scale = R_NoiseGet4f(
            r,
            xyz[0] * scale,
            xyz[1] * scale,
            xyz[2] * scale,
            r.tess.shaderTime * ds.deformationWave.frequency,
        );
        r.tess.normal[i][0] += ds.deformationWave.amplitude * scale;

        scale = 0.98f32;
        scale = R_NoiseGet4f(
            r,
            100.0 + xyz[0] * scale,
            xyz[1] * scale,
            xyz[2] * scale,
            r.tess.shaderTime * ds.deformationWave.frequency,
        );
        r.tess.normal[i][1] += ds.deformationWave.amplitude * scale;

        scale = 0.98f32;
        scale = R_NoiseGet4f(
            r,
            200.0 + xyz[0] * scale,
            xyz[1] * scale,
            xyz[2] * scale,
            r.tess.shaderTime * ds.deformationWave.frequency,
        );
        r.tess.normal[i][2] += ds.deformationWave.amplitude * scale;

        let mut nrm = first3(&r.tess.normal[i]);
        VectorNormalizeFast(&mut nrm);
        set3(&mut r.tess.normal[i], &nrm);
    }
}

pub(crate) fn RB_CalcBulgeVertexes(r: &mut Renderer, ds: &deformStage_t) {
    let now = r.backEnd.refdef.time as f32 * ds.bulgeSpeed * 0.001f32;
    let tess = &mut r.tess;

    for i in 0..tess.numVertexes as usize {
        let st = tess.texCoords[i][0][0];
        let off = c_ftoi((FUNCTABLE_SIZE as f64 / (M_PI * 2.0)) as f32 * (st * ds.bulgeWidth + now));

        let scale = r.tr.sinTable[(off & FUNCTABLE_MASK) as usize] * ds.bulgeHeight;

        tess.xyz[i][0] += tess.normal[i][0] * scale;
        tess.xyz[i][1] += tess.normal[i][1] * scale;
        tess.xyz[i][2] += tess.normal[i][2] * scale;
    }
}

/// RB_CalcMoveVertexes: a deformation that can move an entire surface
/// along a wave path
pub(crate) fn RB_CalcMoveVertexes(r: &mut Renderer, ds: &deformStage_t) {
    let mut offset = [0f32; 3];

    let table = TableForFunc(&r.tr, r.tess.shader, ds.deformationWave.func);

    let scale = WAVEVALUE(
        table,
        r.tess.shaderTime,
        ds.deformationWave.base,
        ds.deformationWave.amplitude,
        ds.deformationWave.phase,
        ds.deformationWave.frequency,
    );

    VectorScale(&ds.moveVector, scale, &mut offset);

    for i in 0..r.tess.numVertexes as usize {
        let xyz = &mut r.tess.xyz[i];
        xyz[0] += offset[0];
        xyz[1] += offset[1];
        xyz[2] += offset[2];
    }
}

/// DeformText: change a polygon into a bunch of text polygons
pub(crate) fn DeformText(r: &mut Renderer, text: &[c_char; 32]) {
    let mut origin = [0f32; 3];
    let mut width = [0f32; 3];
    let mut height = [0f32; 3];
    let mut color = [0u8; 4];
    let mut mid = [0f32; 3];

    height[0] = 0.0;
    height[1] = 0.0;
    height[2] = -1.0;
    CrossProduct(&first3(&r.tess.normal[0]), &height, &mut width);

    // find the midpoint of the box
    VectorClear(&mut mid);
    let mut bottom = 999999f32;
    let mut top = -999999f32;
    for i in 0..4 {
        let m = mid;
        VectorAdd(&first3(&r.tess.xyz[i]), &m, &mut mid);
        if r.tess.xyz[i][2] < bottom {
            bottom = r.tess.xyz[i][2];
        }
        if r.tess.xyz[i][2] > top {
            top = r.tess.xyz[i][2];
        }
    }
    VectorScale(&mid, 0.25f32, &mut origin);

    // determine the individual character size
    height[0] = 0.0;
    height[1] = 0.0;
    height[2] = (top - bottom) * 0.5f32;

    let w = width;
    VectorScale(&w, height[2] * -0.75f32, &mut width);

    // determine the starting position
    let len = text.iter().position(|&c| c == 0).unwrap_or(text.len()) as c_int;
    let o = origin;
    VectorMA(&o, len.wrapping_sub(1) as f32, &width, &mut origin);

    // clear the shader indexes
    r.tess.numIndexes = 0;
    r.tess.numVertexes = 0;

    color[0] = 255;
    color[1] = 255;
    color[2] = 255;
    color[3] = 255;

    // draw each character
    for i in 0..len {
        let mut ch = text[i as usize] as c_int;
        ch &= 255;

        if ch != b' ' as c_int {
            let row = ch >> 4;
            let col = ch & 15;

            let frow = row as f32 * 0.0625f32;
            let fcol = col as f32 * 0.0625f32;
            let size = 0.0625f32;

            RB_AddQuadStampExt(r, &origin, &width, &height, color, fcol, frow, fcol + size, frow + size);
        }
        let o = origin;
        VectorMA(&o, -2.0, &width, &mut origin);
    }
}

fn GlobalVectorToLocal(r: &Renderer, in_: &[f32], out: &mut [f32]) {
    let in_ = first3(in_);
    out[0] = DotProduct(&in_, &r.backEnd.or.axis[0]);
    out[1] = DotProduct(&in_, &r.backEnd.or.axis[1]);
    out[2] = DotProduct(&in_, &r.backEnd.or.axis[2]);
}

/// AutospriteDeform: assuming all the triangles for this shader are
/// independent quads, rebuild them as forward facing sprites
fn AutospriteDeform(r: &mut Renderer) {
    let mut mid = [0f32; 3];
    let mut delta = [0f32; 3];
    let mut left = [0f32; 3];
    let mut up = [0f32; 3];
    let mut leftDir = [0f32; 3];
    let mut upDir = [0f32; 3];

    if r.tess.numVertexes & 3 != 0 {
        ri_printf!(PRINT_WARNING, "Autosprite shader %s had odd vertex count", r.tr.shaders[r.tess.shader].name);
    }
    if r.tess.numIndexes != (r.tess.numVertexes >> 2).wrapping_mul(6) {
        ri_printf!(PRINT_WARNING, "Autosprite shader %s had odd index count", r.tr.shaders[r.tess.shader].name);
    }

    let oldVerts = r.tess.numVertexes;
    r.tess.numVertexes = 0;
    r.tess.numIndexes = 0;

    if r.backEnd.currentEntity != ENT_WORLD {
        let (a1, a2) = (r.backEnd.viewParms.or.axis[1], r.backEnd.viewParms.or.axis[2]);
        GlobalVectorToLocal(r, &a1, &mut leftDir);
        GlobalVectorToLocal(r, &a2, &mut upDir);
    } else {
        VectorCopy(&r.backEnd.viewParms.or.axis[1], &mut leftDir);
        VectorCopy(&r.backEnd.viewParms.or.axis[2], &mut upDir);
    }

    let mut i = 0;
    while i < oldVerts {
        // find the midpoint
        let iu = i as usize;
        let xyz = [r.tess.xyz[iu], r.tess.xyz[iu + 1], r.tess.xyz[iu + 2], r.tess.xyz[iu + 3]];

        mid[0] = 0.25f32 * (xyz[0][0] + xyz[1][0] + xyz[2][0] + xyz[3][0]);
        mid[1] = 0.25f32 * (xyz[0][1] + xyz[1][1] + xyz[2][1] + xyz[3][1]);
        mid[2] = 0.25f32 * (xyz[0][2] + xyz[1][2] + xyz[2][2] + xyz[3][2]);

        VectorSubtract(&first3(&xyz[0]), &mid, &mut delta);
        let radius = VectorLength(&delta) * 0.707f32; // / sqrt(2)

        VectorScale(&leftDir, radius, &mut left);
        VectorScale(&upDir, radius, &mut up);

        if r.backEnd.viewParms.isMirror != 0 {
            let l = left;
            VectorSubtract(&vec3_origin, &l, &mut left);
        }

        // compensate for scale in the axes if necessary
        let e = &r.ent(r.backEnd.currentEntity).e;
        if e.nonNormalizedAxes != 0 {
            let mut axisLength = VectorLength(&e.axis[0]);
            if axisLength == 0.0 {
                axisLength = 0.0;
            } else {
                axisLength = 1.0f32 / axisLength;
            }
            let (l, u) = (left, up);
            VectorScale(&l, axisLength, &mut left);
            VectorScale(&u, axisLength, &mut up);
        }

        let colors = r.tess.vertexColors[iu];
        RB_AddQuadStamp(r, &mid, &left, &up, colors);
        i += 4;
    }
}

/// Autosprite2Deform's edges of a quad
pub(crate) static edgeVerts: [[c_int; 2]; 6] = [[0, 1], [0, 2], [0, 3], [1, 2], [1, 3], [2, 3]];

/// Autosprite2Deform: pivot a rectangular quad along the center of its
/// long axis
fn Autosprite2Deform(r: &mut Renderer) {
    let mut forward = [0f32; 3];

    if r.tess.numVertexes & 3 != 0 {
        ri_printf!(PRINT_WARNING, "Autosprite2 shader %s had odd vertex count", r.tr.shaders[r.tess.shader].name);
    }
    if r.tess.numIndexes != (r.tess.numVertexes >> 2).wrapping_mul(6) {
        ri_printf!(PRINT_WARNING, "Autosprite2 shader %s had odd index count", r.tr.shaders[r.tess.shader].name);
    }

    if r.backEnd.currentEntity != ENT_WORLD {
        let a0 = r.backEnd.viewParms.or.axis[0];
        GlobalVectorToLocal(r, &a0, &mut forward);
    } else {
        VectorCopy(&r.backEnd.viewParms.or.axis[0], &mut forward);
    }

    // this is a lot of work for two triangles...
    // we could precalculate a lot of it is an issue, but it would mess up
    // the shader abstraction
    let mut i: c_int = 0;
    let mut indexes: c_int = 0;
    while i < r.tess.numVertexes {
        let mut lengths = [0f32; 2];
        let mut nums = [0 as c_int; 2];
        let mut mid = [[0f32; 3]; 2];
        let mut major = [0f32; 3];
        let mut minor = [0f32; 3];

        // find the midpoint
        let base = i as usize;

        // identify the two shortest edges
        nums[0] = 0;
        nums[1] = 0;
        lengths[0] = 999999.0;
        lengths[1] = 999999.0;

        for j in 0..6 {
            let mut temp = [0f32; 3];

            let v1 = r.tess.xyz[base + edgeVerts[j][0] as usize];
            let v2 = r.tess.xyz[base + edgeVerts[j][1] as usize];

            VectorSubtract(&first3(&v1), &first3(&v2), &mut temp);

            let l = DotProduct(&temp, &temp);
            if l < lengths[0] {
                nums[1] = nums[0];
                lengths[1] = lengths[0];
                nums[0] = j as c_int;
                lengths[0] = l;
            } else if l < lengths[1] {
                nums[1] = j as c_int;
                lengths[1] = l;
            }
        }

        for j in 0..2 {
            let v1 = r.tess.xyz[base + edgeVerts[nums[j] as usize][0] as usize];
            let v2 = r.tess.xyz[base + edgeVerts[nums[j] as usize][1] as usize];

            mid[j][0] = 0.5f32 * (v1[0] + v2[0]);
            mid[j][1] = 0.5f32 * (v1[1] + v2[1]);
            mid[j][2] = 0.5f32 * (v1[2] + v2[2]);
        }

        // find the vector of the major axis
        VectorSubtract(&mid[1], &mid[0], &mut major);

        // cross this with the view direction to get minor axis
        CrossProduct(&major, &forward, &mut minor);
        VectorNormalize(&mut minor);

        // re-project the points
        for j in 0..2 {
            let a = base + edgeVerts[nums[j] as usize][0] as usize;
            let b = base + edgeVerts[nums[j] as usize][1] as usize;

            let l = (0.5 * (lengths[j] as f64).sqrt()) as f32;

            // we need to see which direction this edge
            // is used to determine direction of projection
            let mut k: c_int = 0;
            while k < 5 {
                if r.tess.indexes[(indexes + k) as usize] == i.wrapping_add(edgeVerts[nums[j] as usize][0]) as glIndex_t
                    && r.tess.indexes[(indexes + k + 1) as usize]
                        == i.wrapping_add(edgeVerts[nums[j] as usize][1]) as glIndex_t
                {
                    break;
                }
                k += 1;
            }

            if k == 5 {
                let mut pa = [0f32; 3];
                let mut pb = [0f32; 3];
                VectorMA(&mid[j], l, &minor, &mut pa);
                VectorMA(&mid[j], -l, &minor, &mut pb);
                set3(&mut r.tess.xyz[a], &pa);
                set3(&mut r.tess.xyz[b], &pb);
            } else {
                let mut pa = [0f32; 3];
                let mut pb = [0f32; 3];
                VectorMA(&mid[j], -l, &minor, &mut pa);
                VectorMA(&mid[j], l, &minor, &mut pb);
                set3(&mut r.tess.xyz[a], &pa);
                set3(&mut r.tess.xyz[b], &pb);
            }
        }
        i += 4;
        indexes += 6;
    }
}

pub(crate) fn RB_DeformTessGeometry(r: &mut Renderer) {
    let mut i = 0;
    while i < r.tr.shaders[r.tess.shader].numDeforms {
        let ds = r.tr.shaders[r.tess.shader].deforms[i as usize];

        match ds.deformation {
            DEFORM_NONE => {}
            DEFORM_NORMALS => RB_CalcDeformNormals(r, &ds),
            DEFORM_WAVE => RB_CalcDeformVertexes(r, &ds),
            DEFORM_BULGE => RB_CalcBulgeVertexes(r, &ds),
            DEFORM_MOVE => RB_CalcMoveVertexes(r, &ds),
            DEFORM_PROJECTION_SHADOW => RB_ProjectionShadowDeform(r),
            DEFORM_AUTOSPRITE => AutospriteDeform(r),
            DEFORM_AUTOSPRITE2 => Autosprite2Deform(r),
            DEFORM_TEXT0 | DEFORM_TEXT1 | DEFORM_TEXT2 | DEFORM_TEXT3 | DEFORM_TEXT4 | DEFORM_TEXT5 | DEFORM_TEXT6
            | DEFORM_TEXT7 => {
                let text = r.backEnd.refdef.text[(ds.deformation - DEFORM_TEXT0) as usize];
                DeformText(r, &text);
            }
            _ => {}
        }
        i += 1;
    }
}

/*
====================================================================

COLORS

All of these write tess.svars.colors (the C's `dstColors`: every caller
passed it)

====================================================================
*/

pub(crate) fn RB_CalcColorFromEntity(r: &mut Renderer) {
    let c = r.ent(r.backEnd.currentEntity).e.shaderRGBA;

    r.tess.svars.colors[..r.tess.numVertexes as usize].fill(c);
}

pub(crate) fn RB_CalcColorFromOneMinusEntity(r: &mut Renderer) {
    // four bytes: the C's array has three and writes the fourth past it
    let mut invModulate = [0u8; 4];

    let e = &r.ent(r.backEnd.currentEntity).e;
    invModulate[0] = 255u8.wrapping_sub(e.shaderRGBA[0]);
    invModulate[1] = 255u8.wrapping_sub(e.shaderRGBA[1]);
    invModulate[2] = 255u8.wrapping_sub(e.shaderRGBA[2]);
    invModulate[3] = 255u8.wrapping_sub(e.shaderRGBA[3]); // this trashes alpha, but the AGEN block fixes it

    r.tess.svars.colors[..r.tess.numVertexes as usize].fill(invModulate);
}

pub(crate) fn RB_CalcAlphaFromEntity(r: &mut Renderer) {
    let a = r.ent(r.backEnd.currentEntity).e.shaderRGBA[3];

    for c in &mut r.tess.svars.colors[..r.tess.numVertexes as usize] {
        c[3] = a;
    }
}

pub(crate) fn RB_CalcAlphaFromOneMinusEntity(r: &mut Renderer) {
    let a = 0xffu8.wrapping_sub(r.ent(r.backEnd.currentEntity).e.shaderRGBA[3]);

    for c in &mut r.tess.svars.colors[..r.tess.numVertexes as usize] {
        c[3] = a;
    }
}

pub(crate) fn RB_CalcWaveColor(r: &mut Renderer, wf: &waveForm_t) {
    let mut glow: f32;
    let mut color = [0u8; 4];

    if wf.func == GF_NOISE {
        glow = wf.base + R_NoiseGet4f(r, 0.0, 0.0, 0.0, (r.tess.shaderTime + wf.phase) * wf.frequency) * wf.amplitude;
    } else {
        glow = EvalWaveForm(r, wf) * r.tr.identityLight;
    }

    if glow < 0.0 {
        glow = 0.0;
    } else if glow > 1.0 {
        glow = 1.0;
    }

    let v = myftol(255.0 * glow);
    color[0] = v as u8;
    color[1] = v as u8;
    color[2] = v as u8;
    color[3] = 255;

    r.tess.svars.colors[..r.tess.numVertexes as usize].fill(color);
}

pub(crate) fn RB_CalcWaveAlpha(r: &mut Renderer, wf: &waveForm_t) {
    let glow = EvalWaveFormClamped(r, wf);

    let v = c_ftoi(255.0 * glow);

    for c in &mut r.tess.svars.colors[..r.tess.numVertexes as usize] {
        c[3] = v as u8;
    }
}

/// `colors[k] *= f`: the byte to float, the product back to a byte as
/// x86-64 converts it
#[inline]
fn mul_byte(c: u8, f: f32) -> u8 {
    c_ftoi(c as f32 * f) as u8
}

/// vertex `i`'s density: the fog factor of its fog texture coordinates
fn fog_density(r: &mut Renderer, st: [f32; 2]) -> f32 {
    (1.0 - R_FogFactor(r, st[0], st[1]) as f64) as f32
}

pub(crate) fn RB_CalcModulateColorsByFog(r: &mut Renderer) {
    let mut texCoords = [[0f32; 2]; SHADER_MAX_VERTEXES as usize];

    // calculate texcoords so we can derive density
    // this is not wasted, because it would only have
    // been previously called if the surface was opaque
    fog_tex_coords_of_tess(r, &mut texCoords);

    for i in 0..r.tess.numVertexes as usize {
        let f = fog_density(r, texCoords[i]);
        let c = &mut r.tess.svars.colors[i];
        c[0] = mul_byte(c[0], f);
        c[1] = mul_byte(c[1], f);
        c[2] = mul_byte(c[2], f);
    }
}

pub(crate) fn RB_CalcModulateAlphasByFog(r: &mut Renderer) {
    let mut texCoords = [[0f32; 2]; SHADER_MAX_VERTEXES as usize];

    // calculate texcoords so we can derive density
    // this is not wasted, because it would only have
    // been previously called if the surface was opaque
    fog_tex_coords_of_tess(r, &mut texCoords);

    for i in 0..r.tess.numVertexes as usize {
        let f = fog_density(r, texCoords[i]);
        let c = &mut r.tess.svars.colors[i];
        c[3] = mul_byte(c[3], f);
    }
}

pub(crate) fn RB_CalcModulateRGBAsByFog(r: &mut Renderer) {
    let mut texCoords = [[0f32; 2]; SHADER_MAX_VERTEXES as usize];

    // calculate texcoords so we can derive density
    // this is not wasted, because it would only have
    // been previously called if the surface was opaque
    fog_tex_coords_of_tess(r, &mut texCoords);

    for i in 0..r.tess.numVertexes as usize {
        let f = fog_density(r, texCoords[i]);
        let c = &mut r.tess.svars.colors[i];
        c[0] = mul_byte(c[0], f);
        c[1] = mul_byte(c[1], f);
        c[2] = mul_byte(c[2], f);
        c[3] = mul_byte(c[3], f);
    }
}

/*
====================================================================

TEX COORDS

Each of these works on bundle `b`'s texture coordinates,
tess.svars.texcoords[b] (the C's `st`)

====================================================================
*/

/// RB_CalcFogTexCoords into `st`: to do the clipped fog plane really
/// correctly, we should use projected textures, but I don't trust the
/// drivers and it doesn't fit our shader data.
fn fog_tex_coords(xyz: &[vec4_t], n: usize, fog: &fog_t, be: &backEndState_t, st: &mut [vec2_t]) {
    let mut s: f32;
    let mut t: f32;
    let eyeT: f32;
    let eyeOutside: qboolean;
    let mut local = [0f32; 3];
    let mut fogDistanceVector = [0f32; 4];
    // uninitialised in the C when the fog has no surface (see the module doc)
    let mut fogDepthVector = [0f32; 4];

    // all fogging distance is based on world Z units
    VectorSubtract(&be.or.origin, &be.viewParms.or.origin, &mut local);
    fogDistanceVector[0] = -be.or.modelMatrix[2];
    fogDistanceVector[1] = -be.or.modelMatrix[6];
    fogDistanceVector[2] = -be.or.modelMatrix[10];
    fogDistanceVector[3] = DotProduct(&local, &be.viewParms.or.axis[0]);

    // scale the fog vectors based on the fog's thickness
    fogDistanceVector[0] *= fog.tcScale;
    fogDistanceVector[1] *= fog.tcScale;
    fogDistanceVector[2] *= fog.tcScale;
    fogDistanceVector[3] *= fog.tcScale;

    // rotate the gradient vector for this orientation
    if fog.hasSurface != 0 {
        let sf = &fog.surface;
        let ax = &be.or.axis;
        fogDepthVector[0] = sf[0] * ax[0][0] + sf[1] * ax[0][1] + sf[2] * ax[0][2];
        fogDepthVector[1] = sf[0] * ax[1][0] + sf[1] * ax[1][1] + sf[2] * ax[1][2];
        fogDepthVector[2] = sf[0] * ax[2][0] + sf[1] * ax[2][1] + sf[2] * ax[2][2];
        fogDepthVector[3] = -sf[3] + DotProduct(&be.or.origin, &first3(sf));

        eyeT = DotProduct(&be.or.viewOrigin, &first3(&fogDepthVector)) + fogDepthVector[3];
    } else {
        eyeT = 1.0; // non-surface fog always has eye inside
    }

    // see if the viewpoint is outside
    // this is needed for clipping distance even for constant fog

    if eyeT < 0.0 {
        eyeOutside = qtrue;
    } else {
        eyeOutside = qfalse;
    }

    fogDistanceVector[3] = (fogDistanceVector[3] as f64 + 1.0 / 512.0) as f32;

    // calculate density for each point
    for i in 0..n {
        let v = &xyz[i];
        // calculate the length in fog
        s = DotProduct(&first3(v), &first3(&fogDistanceVector)) + fogDistanceVector[3];
        t = DotProduct(&first3(v), &first3(&fogDepthVector)) + fogDepthVector[3];

        // partially clipped fogs use the T axis
        if eyeOutside != 0 {
            if (t as f64) < 1.0 {
                t = (1.0 / 32.0) as f32; // point is outside, so no fogging
            } else {
                t = (1.0 / 32.0 + 30.0 / 32.0 * t as f64 / (t - eyeT) as f64) as f32;
                // cut the distance at the fog plane
            }
        } else {
            if t < 0.0 {
                t = (1.0 / 32.0) as f32; // point is outside, so no fogging
            } else {
                t = (31.0 / 32.0) as f32;
            }
        }

        st[i][0] = s;
        st[i][1] = t;
    }
}

/// RB_CalcFogTexCoords into a buffer: what the by-fog modulations do
fn fog_tex_coords_of_tess(r: &Renderer, st: &mut [vec2_t]) {
    let fog = r.tr.world.as_ref().expect("fog without a world").fogs[r.tess.fogNum as usize];
    fog_tex_coords(&r.tess.xyz, r.tess.numVertexes as usize, &fog, &r.backEnd, st);
}

pub(crate) fn RB_CalcFogTexCoords(r: &mut Renderer, b: usize) {
    let fog = r.tr.world.as_ref().expect("fog without a world").fogs[r.tess.fogNum as usize];
    fog_tex_coords(&r.tess.xyz, r.tess.numVertexes as usize, &fog, &r.backEnd, &mut r.tess.svars.texcoords[b]);
}

pub(crate) fn RB_CalcEnvironmentTexCoords(r: &mut Renderer, b: usize) {
    let mut viewer = [0f32; 3];
    let mut reflected = [0f32; 3];
    let tess = &mut r.tess;

    for i in 0..tess.numVertexes as usize {
        let normal = &tess.normal[i];
        VectorSubtract(&r.backEnd.or.viewOrigin, &first3(&tess.xyz[i]), &mut viewer);
        VectorNormalizeFast(&mut viewer);

        let d = DotProduct(&first3(normal), &viewer);

        reflected[0] = normal[0] * 2.0 * d - viewer[0];
        reflected[1] = normal[1] * 2.0 * d - viewer[1];
        reflected[2] = normal[2] * 2.0 * d - viewer[2];

        tess.svars.texcoords[b][i][0] = (0.5 + reflected[1] as f64 * 0.5) as f32;
        tess.svars.texcoords[b][i][1] = (0.5 - reflected[2] as f64 * 0.5) as f32;
    }
}

pub(crate) fn RB_CalcTurbulentTexCoords(r: &mut Renderer, wf: &waveForm_t, b: usize) {
    let now = wf.phase + r.tess.shaderTime * wf.frequency;
    let tess = &mut r.tess;

    for i in 0..tess.numVertexes as usize {
        let s = tess.svars.texcoords[b][i][0];
        let t = tess.svars.texcoords[b][i][1];

        let i0 = c_dtoi(((tess.xyz[i][0] + tess.xyz[i][2]) as f64 * 1.0 / 128.0 * 0.125 + now as f64) * FUNCTABLE_SIZE as f64)
            & FUNCTABLE_MASK;
        tess.svars.texcoords[b][i][0] = s + r.tr.sinTable[i0 as usize] * wf.amplitude;
        let i1 = c_dtoi((tess.xyz[i][1] as f64 * 1.0 / 128.0 * 0.125 + now as f64) * FUNCTABLE_SIZE as f64)
            & FUNCTABLE_MASK;
        tess.svars.texcoords[b][i][1] = t + r.tr.sinTable[i1 as usize] * wf.amplitude;
    }
}

pub(crate) fn RB_CalcScaleTexCoords(r: &mut Renderer, scale: &[f32], b: usize) {
    for st in &mut r.tess.svars.texcoords[b][..r.tess.numVertexes as usize] {
        st[0] *= scale[0];
        st[1] *= scale[1];
    }
}

pub(crate) fn RB_CalcScrollTexCoords(r: &mut Renderer, scrollSpeed: &[f32], b: usize) {
    let timeScale = r.tess.shaderTime;

    let mut adjustedScrollS = scrollSpeed[0] * timeScale;
    let mut adjustedScrollT = scrollSpeed[1] * timeScale;

    // clamp so coordinates don't continuously get larger, causing problems
    // with hardware limits
    adjustedScrollS = (adjustedScrollS as f64 - (adjustedScrollS as f64).floor()) as f32;
    adjustedScrollT = (adjustedScrollT as f64 - (adjustedScrollT as f64).floor()) as f32;

    for st in &mut r.tess.svars.texcoords[b][..r.tess.numVertexes as usize] {
        st[0] += adjustedScrollS;
        st[1] += adjustedScrollT;
    }
}

pub(crate) fn RB_CalcTransformTexCoords(r: &mut Renderer, tmi: &texModInfo_t, b: usize) {
    for st in &mut r.tess.svars.texcoords[b][..r.tess.numVertexes as usize] {
        let s = st[0];
        let t = st[1];

        st[0] = s * tmi.matrix[0][0] + t * tmi.matrix[1][0] + tmi.translate[0];
        st[1] = s * tmi.matrix[0][1] + t * tmi.matrix[1][1] + tmi.translate[1];
    }
}

pub(crate) fn RB_CalcRotateTexCoords(r: &mut Renderer, degsPerSecond: f32, b: usize) {
    let timeScale = r.tess.shaderTime;
    let mut tmi = texModInfo_t::default();

    let degs = -degsPerSecond * timeScale;
    let index = c_ftoi(degs * (FUNCTABLE_SIZE as f32 / 360.0f32));

    let sinValue = r.tr.sinTable[(index & FUNCTABLE_MASK) as usize];
    let cosValue = r.tr.sinTable[(index.wrapping_add(FUNCTABLE_SIZE / 4) & FUNCTABLE_MASK) as usize];

    tmi.matrix[0][0] = cosValue;
    tmi.matrix[1][0] = -sinValue;
    tmi.translate[0] = (0.5 - 0.5 * cosValue as f64 + 0.5 * sinValue as f64) as f32;

    tmi.matrix[0][1] = sinValue;
    tmi.matrix[1][1] = cosValue;
    tmi.translate[1] = (0.5 - 0.5 * sinValue as f64 - 0.5 * cosValue as f64) as f32;

    RB_CalcTransformTexCoords(r, &tmi, b);
}

/// RB_CalcSpecularAlpha's light position
pub(crate) static lightOrigin: vec3_t = [-960.0, 1980.0, 96.0]; // FIXME: track dynamically

/// RB_CalcSpecularAlpha: calculates specular coefficient and places it in
/// the alpha channel
pub(crate) fn RB_CalcSpecularAlpha(r: &mut Renderer) {
    let mut viewer = [0f32; 3];
    let mut reflected = [0f32; 3];
    let mut lightDir = [0f32; 3];
    let tess = &mut r.tess;

    for i in 0..tess.numVertexes as usize {
        let v = &tess.xyz[i];
        let normal = &tess.normal[i];

        VectorSubtract(&lightOrigin, &first3(v), &mut lightDir);
        VectorNormalizeFast(&mut lightDir);

        // calculate the specular color
        let d = DotProduct(&first3(normal), &lightDir);

        // we don't optimize for the d < 0 case since this tends to
        // cause visual artifacts such as faceted "snapping"
        reflected[0] = normal[0] * 2.0 * d - lightDir[0];
        reflected[1] = normal[1] * 2.0 * d - lightDir[1];
        reflected[2] = normal[2] * 2.0 * d - lightDir[2];

        VectorSubtract(&r.backEnd.or.viewOrigin, &first3(v), &mut viewer);
        let ilength = Q_rsqrt(DotProduct(&viewer, &viewer));
        let mut l = DotProduct(&reflected, &viewer);
        l *= ilength;

        let mut b: c_int;
        if l < 0.0 {
            b = 0;
        } else {
            l = l * l;
            l = l * l;
            b = c_ftoi(l * 255.0);
            if b > 255 {
                b = 255;
            }
        }

        tess.svars.colors[i][3] = b as u8;
    }
}

/// RB_CalcDiffuseColor: the basic vertex lighting calc
pub(crate) fn RB_CalcDiffuseColor(r: &mut Renderer) {
    let mut ambientLight = [0f32; 3];
    let mut lightDir = [0f32; 3];
    let mut directedLight = [0f32; 3];

    let ent = r.ent(r.backEnd.currentEntity);
    let ambientLightInt = ent.ambientLightInt;
    VectorCopy(&ent.ambientLight, &mut ambientLight);
    VectorCopy(&ent.directedLight, &mut directedLight);
    VectorCopy(&ent.lightDir, &mut lightDir);

    let tess = &mut r.tess;
    for i in 0..tess.numVertexes as usize {
        let incoming = DotProduct(&first3(&tess.normal[i]), &lightDir);
        if incoming <= 0.0 {
            tess.svars.colors[i] = ambientLightInt.to_ne_bytes();
            continue;
        }
        let mut j = myftol(ambientLight[0] + incoming * directedLight[0]);
        if j > 255 {
            j = 255;
        }
        tess.svars.colors[i][0] = j as u8;

        j = myftol(ambientLight[1] + incoming * directedLight[1]);
        if j > 255 {
            j = 255;
        }
        tess.svars.colors[i][1] = j as u8;

        j = myftol(ambientLight[2] + incoming * directedLight[2]);
        if j > 255 {
            j = 255;
        }
        tess.svars.colors[i][2] = j as u8;

        tess.svars.colors[i][3] = 255;
    }
}
