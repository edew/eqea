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
use crate::tr_main::Renderer;

use crate::tr_image::R_FogFactor;

use crate::tr_noise::R_NoiseGet4f;

use crate::tr_shadows::RB_ProjectionShadowDeform;
use crate::tr_surface::{RB_AddQuadStamp, RB_AddQuadStampExt};
use q3shared::q_math::{Q_rsqrt, VectorNormalize, vec3_origin};

/// `WAVEVALUE(table, base, amplitude, phase, freq)`
#[inline]
unsafe fn WAVEVALUE(r: &mut Renderer, table: *const f32, base: f32, amplitude: f32, phase: f32, freq: f32) -> f32 {
    base + *table.add((myftol((phase + r.tess.shaderTime * freq) * FUNCTABLE_SIZE as f32) & FUNCTABLE_MASK) as usize)
        * amplitude
}

unsafe fn TableForFunc(r: &mut Renderer, func: genFunc_t) -> *mut f32 {
    match func {
        GF_SIN => return addr_of_mut!(r.tr.sinTable) as *mut f32,
        GF_TRIANGLE => return addr_of_mut!(r.tr.triangleTable) as *mut f32,
        GF_SQUARE => return addr_of_mut!(r.tr.squareTable) as *mut f32,
        GF_SAWTOOTH => return addr_of_mut!(r.tr.sawToothTable) as *mut f32,
        GF_INVERSE_SAWTOOTH => return addr_of_mut!(r.tr.inverseSawToothTable) as *mut f32,
        _ => {}
    }

    ri_error!(
        ERR_DROP,
        "TableForFunc called with invalid function '%d' in shader '%s'\n",
        func as c_int,
        (*r.tess.shader).name.as_ptr()
    );
}

/// EvalWaveForm: evaluates a given waveForm_t, referencing
/// backEnd.refdef.time directly
unsafe fn EvalWaveForm(r: &mut Renderer, wf: *const waveForm_t) -> f32 {
    let table = TableForFunc(r, (*wf).func);

    WAVEVALUE(r, table, (*wf).base, (*wf).amplitude, (*wf).phase, (*wf).frequency)
}

unsafe fn EvalWaveFormClamped(r: &mut Renderer, wf: *const waveForm_t) -> f32 {
    let glow = EvalWaveForm(r, wf);

    if glow < 0.0 {
        return 0.0;
    }

    if glow > 1.0 {
        return 1.0;
    }

    glow
}

pub(crate) unsafe fn RB_CalcStretchTexCoords(r: &mut Renderer, wf: *const waveForm_t, st: *mut f32) {
    let mut tmi: texModInfo_t = zeroed();

    let p = 1.0f32 / EvalWaveForm(r, wf);

    tmi.matrix[0][0] = p;
    tmi.matrix[1][0] = 0.0;
    tmi.translate[0] = 0.5f32 - 0.5f32 * p;

    tmi.matrix[0][1] = 0.0;
    tmi.matrix[1][1] = p;
    tmi.translate[1] = 0.5f32 - 0.5f32 * p;

    RB_CalcTransformTexCoords(r, &tmi, st);
}

/*
====================================================================

DEFORMATIONS

====================================================================
*/

pub(crate) unsafe fn RB_CalcDeformVertexes(r: &mut Renderer, ds: *mut deformStage_t) {
    let mut offset = [0f32; 3];
    let mut scale: f32;
    let mut xyz = addr_of_mut!(r.tess.xyz) as *mut f32;
    let mut normal = addr_of_mut!(r.tess.normal) as *mut f32;

    if (*ds).deformationWave.frequency == 0.0 {
        scale = EvalWaveForm(r, &(*ds).deformationWave);

        let mut i = 0;
        while i < r.tess.numVertexes {
            VectorScale(normal, scale, &mut offset);

            *xyz += offset[0];
            *xyz.add(1) += offset[1];
            *xyz.add(2) += offset[2];
            i += 1;
            xyz = xyz.add(4);
            normal = normal.add(4);
        }
    } else {
        let table = TableForFunc(r, (*ds).deformationWave.func);

        let mut i = 0;
        while i < r.tess.numVertexes {
            let off = (*xyz + *xyz.add(1) + *xyz.add(2)) * (*ds).deformationSpread;

            scale = WAVEVALUE(
                r,
                table,
                (*ds).deformationWave.base,
                (*ds).deformationWave.amplitude,
                (*ds).deformationWave.phase + off,
                (*ds).deformationWave.frequency,
            );

            VectorScale(normal, scale, &mut offset);

            *xyz += offset[0];
            *xyz.add(1) += offset[1];
            *xyz.add(2) += offset[2];
            i += 1;
            xyz = xyz.add(4);
            normal = normal.add(4);
        }
    }
}

/// RB_CalcDeformNormals: wiggle the normals for wavy environment mapping
pub(crate) unsafe fn RB_CalcDeformNormals(r: &mut Renderer, ds: *mut deformStage_t) {
    let mut scale: f32;
    let mut xyz = addr_of_mut!(r.tess.xyz) as *mut f32;
    let mut normal = addr_of_mut!(r.tess.normal) as *mut f32;

    let mut i = 0;
    while i < r.tess.numVertexes {
        scale = 0.98f32;
        scale = R_NoiseGet4f(
            r,
            *xyz * scale,
            *xyz.add(1) * scale,
            *xyz.add(2) * scale,
            r.tess.shaderTime * (*ds).deformationWave.frequency,
        );
        *normal += (*ds).deformationWave.amplitude * scale;

        scale = 0.98f32;
        scale = R_NoiseGet4f(
            r,
            100.0 + *xyz * scale,
            *xyz.add(1) * scale,
            *xyz.add(2) * scale,
            r.tess.shaderTime * (*ds).deformationWave.frequency,
        );
        *normal.add(1) += (*ds).deformationWave.amplitude * scale;

        scale = 0.98f32;
        scale = R_NoiseGet4f(
            r,
            200.0 + *xyz * scale,
            *xyz.add(1) * scale,
            *xyz.add(2) * scale,
            r.tess.shaderTime * (*ds).deformationWave.frequency,
        );
        *normal.add(2) += (*ds).deformationWave.amplitude * scale;

        VectorNormalizeFast(normal);
        i += 1;
        xyz = xyz.add(4);
        normal = normal.add(4);
    }
}

pub(crate) unsafe fn RB_CalcBulgeVertexes(r: &mut Renderer, ds: *mut deformStage_t) {
    let mut st = addr_of!(r.tess.texCoords) as *const f32;
    let mut xyz = addr_of_mut!(r.tess.xyz) as *mut f32;
    let mut normal = addr_of_mut!(r.tess.normal) as *mut f32;

    let now = r.backEnd.refdef.time as f32 * (*ds).bulgeSpeed * 0.001f32;

    let mut i = 0;
    while i < r.tess.numVertexes {
        let off = c_ftoi((FUNCTABLE_SIZE as f64 / (M_PI * 2.0)) as f32 * (*st * (*ds).bulgeWidth + now));

        let scale = r.tr.sinTable[(off & FUNCTABLE_MASK) as usize] * (*ds).bulgeHeight;

        *xyz += *normal * scale;
        *xyz.add(1) += *normal.add(1) * scale;
        *xyz.add(2) += *normal.add(2) * scale;
        i += 1;
        xyz = xyz.add(4);
        st = st.add(4);
        normal = normal.add(4);
    }
}

/// RB_CalcMoveVertexes: a deformation that can move an entire surface
/// along a wave path
pub(crate) unsafe fn RB_CalcMoveVertexes(r: &mut Renderer, ds: *mut deformStage_t) {
    let mut offset = [0f32; 3];

    let table = TableForFunc(r, (*ds).deformationWave.func);

    let scale = WAVEVALUE(
        r,
        table,
        (*ds).deformationWave.base,
        (*ds).deformationWave.amplitude,
        (*ds).deformationWave.phase,
        (*ds).deformationWave.frequency,
    );

    VectorScale(&(*ds).moveVector, scale, &mut offset);

    let mut xyz = addr_of_mut!(r.tess.xyz) as *mut f32;
    let mut i = 0;
    while i < r.tess.numVertexes {
        VectorAdd(xyz, &offset, xyz);
        i += 1;
        xyz = xyz.add(4);
    }
}

/// DeformText: change a polygon into a bunch of text polygons
pub(crate) unsafe fn DeformText(r: &mut Renderer, text: *const c_char) {
    let mut origin = [0f32; 3];
    let mut width = [0f32; 3];
    let mut height = [0f32; 3];
    let mut color = [0u8; 4];
    let mut mid = [0f32; 3];

    height[0] = 0.0;
    height[1] = 0.0;
    height[2] = -1.0;
    CrossProduct(addr_of_mut!(r.tess.normal[0]), &height, &mut width);

    // find the midpoint of the box
    VectorClear(&mut mid);
    let mut bottom = 999999f32;
    let mut top = -999999f32;
    for i in 0..4 {
        VectorAdd(addr_of_mut!(r.tess.xyz[i]), addr_of_mut!(mid), addr_of_mut!(mid));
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

    VectorScale(addr_of_mut!(width), height[2] * -0.75f32, addr_of_mut!(width));

    // determine the starting position
    let len = strlen(text) as c_int;
    VectorMA(addr_of_mut!(origin), len.wrapping_sub(1) as f32, &width, addr_of_mut!(origin));

    // clear the shader indexes
    r.tess.numIndexes = 0;
    r.tess.numVertexes = 0;

    color[0] = 255;
    color[1] = 255;
    color[2] = 255;
    color[3] = 255;

    // draw each character
    for i in 0..len {
        let mut ch = *text.add(i as usize) as c_int;
        ch &= 255;

        if ch != b' ' as c_int {
            let row = ch >> 4;
            let col = ch & 15;

            let frow = row as f32 * 0.0625f32;
            let fcol = col as f32 * 0.0625f32;
            let size = 0.0625f32;

            RB_AddQuadStampExt(
                r,
                origin.as_mut_ptr(),
                width.as_mut_ptr(),
                height.as_mut_ptr(),
                color.as_mut_ptr(),
                fcol,
                frow,
                fcol + size,
                frow + size,
            );
        }
        VectorMA(addr_of_mut!(origin), -2.0, &width, addr_of_mut!(origin));
    }
}

unsafe fn GlobalVectorToLocal(r: &mut Renderer, in_: *const f32, out: *mut f32) {
    *out = DotProduct(in_, &r.backEnd.or.axis[0]);
    *out.add(1) = DotProduct(in_, &r.backEnd.or.axis[1]);
    *out.add(2) = DotProduct(in_, &r.backEnd.or.axis[2]);
}

/// AutospriteDeform: assuming all the triangles for this shader are
/// independent quads, rebuild them as forward facing sprites
unsafe fn AutospriteDeform(r: &mut Renderer) {
    let mut mid = [0f32; 3];
    let mut delta = [0f32; 3];
    let mut left = [0f32; 3];
    let mut up = [0f32; 3];
    let mut leftDir = [0f32; 3];
    let mut upDir = [0f32; 3];

    if r.tess.numVertexes & 3 != 0 {
        ri_printf!(PRINT_WARNING, "Autosprite shader %s had odd vertex count", (*r.tess.shader).name.as_ptr());
    }
    if r.tess.numIndexes != (r.tess.numVertexes >> 2).wrapping_mul(6) {
        ri_printf!(PRINT_WARNING, "Autosprite shader %s had odd index count", (*r.tess.shader).name.as_ptr());
    }

    let oldVerts = r.tess.numVertexes;
    r.tess.numVertexes = 0;
    r.tess.numIndexes = 0;

    if r.backEnd.currentEntity != addr_of_mut!(r.tr.worldEntity) {
        GlobalVectorToLocal(r, r.backEnd.viewParms.or.axis[1].as_ptr(), leftDir.as_mut_ptr());
        GlobalVectorToLocal(r, r.backEnd.viewParms.or.axis[2].as_ptr(), upDir.as_mut_ptr());
    } else {
        VectorCopy(&r.backEnd.viewParms.or.axis[1], &mut leftDir);
        VectorCopy(&r.backEnd.viewParms.or.axis[2], &mut upDir);
    }

    let mut i = 0;
    while i < oldVerts {
        // find the midpoint
        let xyz = addr_of_mut!(r.tess.xyz[i as usize]) as *mut f32;

        mid[0] = 0.25f32 * (*xyz + *xyz.add(4) + *xyz.add(8) + *xyz.add(12));
        mid[1] = 0.25f32 * (*xyz.add(1) + *xyz.add(5) + *xyz.add(9) + *xyz.add(13));
        mid[2] = 0.25f32 * (*xyz.add(2) + *xyz.add(6) + *xyz.add(10) + *xyz.add(14));

        VectorSubtract(xyz, &mid, &mut delta);
        let radius = VectorLength(&delta) * 0.707f32; // / sqrt(2)

        VectorScale(&leftDir, radius, &mut left);
        VectorScale(&upDir, radius, &mut up);

        if r.backEnd.viewParms.isMirror != 0 {
            VectorSubtract(addr_of_mut!(vec3_origin), addr_of_mut!(left), addr_of_mut!(left));
        }

        // compensate for scale in the axes if necessary
        if (*r.backEnd.currentEntity).e.nonNormalizedAxes != 0 {
            let mut axisLength = VectorLength(&(*r.backEnd.currentEntity).e.axis[0]);
            if axisLength == 0.0 {
                axisLength = 0.0;
            } else {
                axisLength = 1.0f32 / axisLength;
            }
            VectorScale(addr_of_mut!(left), axisLength, addr_of_mut!(left));
            VectorScale(addr_of_mut!(up), axisLength, addr_of_mut!(up));
        }

        let colors = addr_of_mut!(r.tess.vertexColors[i as usize]) as *mut byte;
        RB_AddQuadStamp(
            r,
            mid.as_mut_ptr(),
            left.as_mut_ptr(),
            up.as_mut_ptr(),
            colors,
        );
        i += 4;
    }
}

/// Autosprite2Deform's edges of a quad
pub(crate) static edgeVerts: [[c_int; 2]; 6] = [[0, 1], [0, 2], [0, 3], [1, 2], [1, 3], [2, 3]];

/// Autosprite2Deform: pivot a rectangular quad along the center of its
/// long axis
unsafe fn Autosprite2Deform(r: &mut Renderer) {
    let mut forward = [0f32; 3];

    if r.tess.numVertexes & 3 != 0 {
        ri_printf!(PRINT_WARNING, "Autosprite2 shader %s had odd vertex count", (*r.tess.shader).name.as_ptr());
    }
    if r.tess.numIndexes != (r.tess.numVertexes >> 2).wrapping_mul(6) {
        ri_printf!(PRINT_WARNING, "Autosprite2 shader %s had odd index count", (*r.tess.shader).name.as_ptr());
    }

    if r.backEnd.currentEntity != addr_of_mut!(r.tr.worldEntity) {
        GlobalVectorToLocal(r, r.backEnd.viewParms.or.axis[0].as_ptr(), forward.as_mut_ptr());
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
        let mut v1: *mut f32;
        let mut v2: *mut f32;

        // find the midpoint
        let xyz = addr_of_mut!(r.tess.xyz[i as usize]) as *mut f32;

        // identify the two shortest edges
        nums[0] = 0;
        nums[1] = 0;
        lengths[0] = 999999.0;
        lengths[1] = 999999.0;

        for j in 0..6 {
            let mut temp = [0f32; 3];

            v1 = xyz.add(4 * edgeVerts[j][0] as usize);
            v2 = xyz.add(4 * edgeVerts[j][1] as usize);

            VectorSubtract(v1, v2, &mut temp);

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
            v1 = xyz.add(4 * edgeVerts[nums[j] as usize][0] as usize);
            v2 = xyz.add(4 * edgeVerts[nums[j] as usize][1] as usize);

            mid[j][0] = 0.5f32 * (*v1 + *v2);
            mid[j][1] = 0.5f32 * (*v1.add(1) + *v2.add(1));
            mid[j][2] = 0.5f32 * (*v1.add(2) + *v2.add(2));
        }

        // find the vector of the major axis
        VectorSubtract(&mid[1], &mid[0], &mut major);

        // cross this with the view direction to get minor axis
        CrossProduct(&major, &forward, &mut minor);
        VectorNormalize(minor.as_mut_ptr());

        // re-project the points
        for j in 0..2 {
            v1 = xyz.add(4 * edgeVerts[nums[j] as usize][0] as usize);
            v2 = xyz.add(4 * edgeVerts[nums[j] as usize][1] as usize);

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
                VectorMA(&mid[j], l, &minor, v1);
                VectorMA(&mid[j], -l, &minor, v2);
            } else {
                VectorMA(&mid[j], -l, &minor, v1);
                VectorMA(&mid[j], l, &minor, v2);
            }
        }
        i += 4;
        indexes += 6;
    }
}

pub(crate) unsafe fn RB_DeformTessGeometry(r: &mut Renderer) {
    let mut i = 0;
    while i < (*r.tess.shader).numDeforms {
        let ds = addr_of_mut!((*r.tess.shader).deforms[i as usize]);

        match (*ds).deformation {
            DEFORM_NONE => {}
            DEFORM_NORMALS => RB_CalcDeformNormals(r, ds),
            DEFORM_WAVE => RB_CalcDeformVertexes(r, ds),
            DEFORM_BULGE => RB_CalcBulgeVertexes(r, ds),
            DEFORM_MOVE => RB_CalcMoveVertexes(r, ds),
            DEFORM_PROJECTION_SHADOW => RB_ProjectionShadowDeform(r),
            DEFORM_AUTOSPRITE => AutospriteDeform(r),
            DEFORM_AUTOSPRITE2 => Autosprite2Deform(r),
            DEFORM_TEXT0 | DEFORM_TEXT1 | DEFORM_TEXT2 | DEFORM_TEXT3 | DEFORM_TEXT4 | DEFORM_TEXT5
            | DEFORM_TEXT6 | DEFORM_TEXT7 => {
                DeformText(r, r.backEnd.refdef.text[((*ds).deformation - DEFORM_TEXT0) as usize].as_ptr());
            }
            _ => {}
        }
        i += 1;
    }
}

/*
====================================================================

COLORS

====================================================================
*/

pub(crate) unsafe fn RB_CalcColorFromEntity(r: &mut Renderer, dstColors: *mut c_uchar) {
    let mut pColors = dstColors as *mut c_int;

    if r.backEnd.currentEntity.is_null() {
        return;
    }

    let c = (addr_of!((*r.backEnd.currentEntity).e.shaderRGBA) as *const c_int).read_unaligned();

    for _ in 0..r.tess.numVertexes {
        pColors.write_unaligned(c);
        pColors = pColors.add(1);
    }
}

pub(crate) unsafe fn RB_CalcColorFromOneMinusEntity(r: &mut Renderer, dstColors: *mut c_uchar) {
    let mut pColors = dstColors as *mut c_int;
    // four bytes: the C's array has three and writes the fourth past it
    let mut invModulate = [0u8; 4];

    if r.backEnd.currentEntity.is_null() {
        return;
    }

    let e = &(*r.backEnd.currentEntity).e;
    invModulate[0] = 255u8.wrapping_sub(e.shaderRGBA[0]);
    invModulate[1] = 255u8.wrapping_sub(e.shaderRGBA[1]);
    invModulate[2] = 255u8.wrapping_sub(e.shaderRGBA[2]);
    invModulate[3] = 255u8.wrapping_sub(e.shaderRGBA[3]); // this trashes alpha, but the AGEN block fixes it

    for _ in 0..r.tess.numVertexes {
        pColors.write_unaligned(i32::from_ne_bytes(invModulate));
        pColors = pColors.add(1);
    }
}

pub(crate) unsafe fn RB_CalcAlphaFromEntity(r: &mut Renderer, mut dstColors: *mut c_uchar) {
    if r.backEnd.currentEntity.is_null() {
        return;
    }

    dstColors = dstColors.add(3);

    for _ in 0..r.tess.numVertexes {
        *dstColors = (*r.backEnd.currentEntity).e.shaderRGBA[3];
        dstColors = dstColors.add(4);
    }
}

pub(crate) unsafe fn RB_CalcAlphaFromOneMinusEntity(r: &mut Renderer, mut dstColors: *mut c_uchar) {
    if r.backEnd.currentEntity.is_null() {
        return;
    }

    dstColors = dstColors.add(3);

    for _ in 0..r.tess.numVertexes {
        *dstColors = 0xffu8.wrapping_sub((*r.backEnd.currentEntity).e.shaderRGBA[3]);
        dstColors = dstColors.add(4);
    }
}

pub(crate) unsafe fn RB_CalcWaveColor(r: &mut Renderer, wf: *const waveForm_t, dstColors: *mut c_uchar) {
    let mut glow: f32;
    let mut colors = dstColors as *mut c_int;
    let mut color = [0u8; 4];

    if (*wf).func == GF_NOISE {
        glow = (*wf).base
            + R_NoiseGet4f(r, 0.0, 0.0, 0.0, (r.tess.shaderTime + (*wf).phase) * (*wf).frequency) * (*wf).amplitude;
    } else {
        glow = EvalWaveForm(r, wf) * r.tr.identityLight;
    }

    if glow < 0.0 {
        glow = 0.0;
    } else if glow > 1.0 {
        glow = 1.0;
    }

    let mut v = myftol(255.0 * glow);
    color[0] = v as u8;
    color[1] = v as u8;
    color[2] = v as u8;
    color[3] = 255;
    v = i32::from_ne_bytes(color);

    for _ in 0..r.tess.numVertexes {
        colors.write_unaligned(v);
        colors = colors.add(1);
    }
}

pub(crate) unsafe fn RB_CalcWaveAlpha(r: &mut Renderer, wf: *const waveForm_t, mut dstColors: *mut c_uchar) {
    let glow = EvalWaveFormClamped(r, wf);

    let v = c_ftoi(255.0 * glow);

    for _ in 0..r.tess.numVertexes {
        *dstColors.add(3) = v as u8;
        dstColors = dstColors.add(4);
    }
}

/// `colors[k] *= f`: the byte to float, the product back to a byte as
/// x86-64 converts it
#[inline]
fn mul_byte(c: u8, f: f32) -> u8 {
    c_ftoi(c as f32 * f) as u8
}

pub(crate) unsafe fn RB_CalcModulateColorsByFog(r: &mut Renderer, mut colors: *mut c_uchar) {
    let mut texCoords = [[0f32; 2]; SHADER_MAX_VERTEXES as usize];

    // calculate texcoords so we can derive density
    // this is not wasted, because it would only have
    // been previously called if the surface was opaque
    RB_CalcFogTexCoords(r, addr_of_mut!(texCoords) as *mut f32);

    for i in 0..r.tess.numVertexes as usize {
        let f = (1.0 - R_FogFactor(r, texCoords[i][0], texCoords[i][1]) as f64) as f32;
        *colors = mul_byte(*colors, f);
        *colors.add(1) = mul_byte(*colors.add(1), f);
        *colors.add(2) = mul_byte(*colors.add(2), f);
        colors = colors.add(4);
    }
}

pub(crate) unsafe fn RB_CalcModulateAlphasByFog(r: &mut Renderer, mut colors: *mut c_uchar) {
    let mut texCoords = [[0f32; 2]; SHADER_MAX_VERTEXES as usize];

    // calculate texcoords so we can derive density
    // this is not wasted, because it would only have
    // been previously called if the surface was opaque
    RB_CalcFogTexCoords(r, addr_of_mut!(texCoords) as *mut f32);

    for i in 0..r.tess.numVertexes as usize {
        let f = (1.0 - R_FogFactor(r, texCoords[i][0], texCoords[i][1]) as f64) as f32;
        *colors.add(3) = mul_byte(*colors.add(3), f);
        colors = colors.add(4);
    }
}

pub(crate) unsafe fn RB_CalcModulateRGBAsByFog(r: &mut Renderer, mut colors: *mut c_uchar) {
    let mut texCoords = [[0f32; 2]; SHADER_MAX_VERTEXES as usize];

    // calculate texcoords so we can derive density
    // this is not wasted, because it would only have
    // been previously called if the surface was opaque
    RB_CalcFogTexCoords(r, addr_of_mut!(texCoords) as *mut f32);

    for i in 0..r.tess.numVertexes as usize {
        let f = (1.0 - R_FogFactor(r, texCoords[i][0], texCoords[i][1]) as f64) as f32;
        *colors = mul_byte(*colors, f);
        *colors.add(1) = mul_byte(*colors.add(1), f);
        *colors.add(2) = mul_byte(*colors.add(2), f);
        *colors.add(3) = mul_byte(*colors.add(3), f);
        colors = colors.add(4);
    }
}

/*
====================================================================

TEX COORDS

====================================================================
*/

/// RB_CalcFogTexCoords: to do the clipped fog plane really correctly, we
/// should use projected textures, but I don't trust the drivers and it
/// doesn't fit our shader data.
pub(crate) unsafe fn RB_CalcFogTexCoords(r: &mut Renderer, mut st: *mut f32) {
    let mut s: f32;
    let mut t: f32;
    let eyeT: f32;
    let eyeOutside: qboolean;
    let mut local = [0f32; 3];
    let mut fogDistanceVector = [0f32; 4];
    // uninitialised in the C when the fog has no surface (see the module doc)
    let mut fogDepthVector = [0f32; 4];

    let fog = (*r.tr.world).fogs.add(r.tess.fogNum as usize);

    // all fogging distance is based on world Z units
    VectorSubtract(&r.backEnd.or.origin, &r.backEnd.viewParms.or.origin, &mut local);
    fogDistanceVector[0] = -r.backEnd.or.modelMatrix[2];
    fogDistanceVector[1] = -r.backEnd.or.modelMatrix[6];
    fogDistanceVector[2] = -r.backEnd.or.modelMatrix[10];
    fogDistanceVector[3] = DotProduct(&local, &r.backEnd.viewParms.or.axis[0]);

    // scale the fog vectors based on the fog's thickness
    fogDistanceVector[0] *= (*fog).tcScale;
    fogDistanceVector[1] *= (*fog).tcScale;
    fogDistanceVector[2] *= (*fog).tcScale;
    fogDistanceVector[3] *= (*fog).tcScale;

    // rotate the gradient vector for this orientation
    if (*fog).hasSurface != 0 {
        let sf = &(*fog).surface;
        let ax = &r.backEnd.or.axis;
        fogDepthVector[0] = sf[0] * ax[0][0] + sf[1] * ax[0][1] + sf[2] * ax[0][2];
        fogDepthVector[1] = sf[0] * ax[1][0] + sf[1] * ax[1][1] + sf[2] * ax[1][2];
        fogDepthVector[2] = sf[0] * ax[2][0] + sf[1] * ax[2][1] + sf[2] * ax[2][2];
        fogDepthVector[3] = -sf[3] + DotProduct(&r.backEnd.or.origin, sf);

        eyeT = DotProduct(&r.backEnd.or.viewOrigin, &fogDepthVector) + fogDepthVector[3];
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
    let mut v = addr_of_mut!(r.tess.xyz) as *mut f32;
    for _ in 0..r.tess.numVertexes {
        // calculate the length in fog
        s = DotProduct(v, &fogDistanceVector) + fogDistanceVector[3];
        t = DotProduct(v, &fogDepthVector) + fogDepthVector[3];

        // partially clipped fogs use the T axis
        if eyeOutside != 0 {
            if (t as f64) < 1.0 {
                t = (1.0 / 32.0) as f32; // point is outside, so no fogging
            } else {
                t = (1.0 / 32.0 + 30.0 / 32.0 * t as f64 / (t - eyeT) as f64) as f32; // cut the distance at the fog plane
            }
        } else {
            if t < 0.0 {
                t = (1.0 / 32.0) as f32; // point is outside, so no fogging
            } else {
                t = (31.0 / 32.0) as f32;
            }
        }

        *st = s;
        *st.add(1) = t;
        st = st.add(2);
        v = v.add(4);
    }
}

pub(crate) unsafe fn RB_CalcEnvironmentTexCoords(r: &mut Renderer, mut st: *mut f32) {
    let mut viewer = [0f32; 3];
    let mut reflected = [0f32; 3];

    let mut v = addr_of_mut!(r.tess.xyz) as *mut f32;
    let mut normal = addr_of_mut!(r.tess.normal) as *mut f32;

    for _ in 0..r.tess.numVertexes {
        VectorSubtract(&r.backEnd.or.viewOrigin, v, &mut viewer);
        VectorNormalizeFast(&mut viewer);

        let d = DotProduct(normal, &viewer);

        reflected[0] = *normal * 2.0 * d - viewer[0];
        reflected[1] = *normal.add(1) * 2.0 * d - viewer[1];
        reflected[2] = *normal.add(2) * 2.0 * d - viewer[2];

        *st = (0.5 + reflected[1] as f64 * 0.5) as f32;
        *st.add(1) = (0.5 - reflected[2] as f64 * 0.5) as f32;
        v = v.add(4);
        normal = normal.add(4);
        st = st.add(2);
    }
}

pub(crate) unsafe fn RB_CalcTurbulentTexCoords(r: &mut Renderer, wf: *const waveForm_t, mut st: *mut f32) {
    let now = (*wf).phase + r.tess.shaderTime * (*wf).frequency;

    for i in 0..r.tess.numVertexes as usize {
        let s = *st;
        let t = *st.add(1);

        let i0 = c_dtoi(
            ((r.tess.xyz[i][0] + r.tess.xyz[i][2]) as f64 * 1.0 / 128.0 * 0.125 + now as f64) * FUNCTABLE_SIZE as f64,
        ) & FUNCTABLE_MASK;
        *st = s + r.tr.sinTable[i0 as usize] * (*wf).amplitude;
        let i1 = c_dtoi((r.tess.xyz[i][1] as f64 * 1.0 / 128.0 * 0.125 + now as f64) * FUNCTABLE_SIZE as f64)
            & FUNCTABLE_MASK;
        *st.add(1) = t + r.tr.sinTable[i1 as usize] * (*wf).amplitude;
        st = st.add(2);
    }
}

pub(crate) unsafe fn RB_CalcScaleTexCoords(r: &mut Renderer, scale: *const f32, mut st: *mut f32) {
    for _ in 0..r.tess.numVertexes {
        *st *= *scale;
        *st.add(1) *= *scale.add(1);
        st = st.add(2);
    }
}

pub(crate) unsafe fn RB_CalcScrollTexCoords(r: &mut Renderer, scrollSpeed: *const f32, mut st: *mut f32) {
    let timeScale = r.tess.shaderTime;

    let mut adjustedScrollS = *scrollSpeed * timeScale;
    let mut adjustedScrollT = *scrollSpeed.add(1) * timeScale;

    // clamp so coordinates don't continuously get larger, causing problems
    // with hardware limits
    adjustedScrollS = (adjustedScrollS as f64 - (adjustedScrollS as f64).floor()) as f32;
    adjustedScrollT = (adjustedScrollT as f64 - (adjustedScrollT as f64).floor()) as f32;

    for _ in 0..r.tess.numVertexes {
        *st += adjustedScrollS;
        *st.add(1) += adjustedScrollT;
        st = st.add(2);
    }
}

pub(crate) unsafe fn RB_CalcTransformTexCoords(r: &mut Renderer, tmi: *const texModInfo_t, mut st: *mut f32) {
    for _ in 0..r.tess.numVertexes {
        let s = *st;
        let t = *st.add(1);

        *st = s * (*tmi).matrix[0][0] + t * (*tmi).matrix[1][0] + (*tmi).translate[0];
        *st.add(1) = s * (*tmi).matrix[0][1] + t * (*tmi).matrix[1][1] + (*tmi).translate[1];
        st = st.add(2);
    }
}

pub(crate) unsafe fn RB_CalcRotateTexCoords(r: &mut Renderer, degsPerSecond: f32, st: *mut f32) {
    let timeScale = r.tess.shaderTime;
    let mut tmi: texModInfo_t = zeroed();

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

    RB_CalcTransformTexCoords(r, &tmi, st);
}

/// RB_CalcSpecularAlpha's light position
pub(crate) static lightOrigin: vec3_t = [-960.0, 1980.0, 96.0]; // FIXME: track dynamically

/// RB_CalcSpecularAlpha: calculates specular coefficient and places it in
/// the alpha channel
pub(crate) unsafe fn RB_CalcSpecularAlpha(r: &mut Renderer, mut alphas: *mut c_uchar) {
    let mut viewer = [0f32; 3];
    let mut reflected = [0f32; 3];
    let mut lightDir = [0f32; 3];

    let mut v = addr_of_mut!(r.tess.xyz) as *mut f32;
    let mut normal = addr_of_mut!(r.tess.normal) as *mut f32;

    alphas = alphas.add(3);

    let numVertexes = r.tess.numVertexes;
    for _ in 0..numVertexes {
        VectorSubtract(addr_of!(lightOrigin) as *const f32, v, &mut lightDir);
        VectorNormalizeFast(&mut lightDir);

        // calculate the specular color
        let d = DotProduct(normal, &lightDir);

        // we don't optimize for the d < 0 case since this tends to
        // cause visual artifacts such as faceted "snapping"
        reflected[0] = *normal * 2.0 * d - lightDir[0];
        reflected[1] = *normal.add(1) * 2.0 * d - lightDir[1];
        reflected[2] = *normal.add(2) * 2.0 * d - lightDir[2];

        VectorSubtract(&r.backEnd.or.viewOrigin, v, &mut viewer);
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

        *alphas = b as u8;
        v = v.add(4);
        normal = normal.add(4);
        alphas = alphas.add(4);
    }
}

/// RB_CalcDiffuseColor: the basic vertex lighting calc
pub(crate) unsafe fn RB_CalcDiffuseColor(r: &mut Renderer, colors: *mut c_uchar) {
    let mut ambientLight = [0f32; 3];
    let mut lightDir = [0f32; 3];
    let mut directedLight = [0f32; 3];

    let ent = r.backEnd.currentEntity;
    let ambientLightInt = (*ent).ambientLightInt;
    VectorCopy(&(*ent).ambientLight, &mut ambientLight);
    VectorCopy(&(*ent).directedLight, &mut directedLight);
    VectorCopy(&(*ent).lightDir, &mut lightDir);

    let mut v = addr_of_mut!(r.tess.xyz) as *mut f32;
    let mut normal = addr_of_mut!(r.tess.normal) as *mut f32;

    let numVertexes = r.tess.numVertexes;
    let mut i: c_int = 0;
    while i < numVertexes {
        let iu = i as usize;
        let incoming = DotProduct(normal, &lightDir);
        if incoming <= 0.0 {
            (colors.add(iu * 4) as *mut c_int).write_unaligned(ambientLightInt);
            i += 1;
            v = v.add(4);
            normal = normal.add(4);
            continue;
        }
        let mut j = myftol(ambientLight[0] + incoming * directedLight[0]);
        if j > 255 {
            j = 255;
        }
        *colors.add(iu * 4) = j as u8;

        j = myftol(ambientLight[1] + incoming * directedLight[1]);
        if j > 255 {
            j = 255;
        }
        *colors.add(iu * 4 + 1) = j as u8;

        j = myftol(ambientLight[2] + incoming * directedLight[2]);
        if j > 255 {
            j = 255;
        }
        *colors.add(iu * 4 + 2) = j as u8;

        *colors.add(iu * 4 + 3) = 255;
        i += 1;
        v = v.add(4);
        normal = normal.add(4);
    }
    let _ = v;
}
