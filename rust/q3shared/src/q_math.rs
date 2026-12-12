//! q_math.c: vector, angle and plane math shared by the engine and the
//! game modules.
//!
//! The arithmetic follows the C's types step by step: float operations stay
//! in f32, and where the C mixes in a double (`sin`, `atan2`, `M_PI`, a
//! `360.0` literal) the port widens to f64 at the same point and narrows
//! where the C stores to a float, so results are bit-identical. The libm
//! calls (`sin`, `cos`, `atan2`, `acos`, `sqrt`) are the C library's.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use crate::{c_dtoi, c_ftoi};
use q3types::{cplane_t, vec3_t, vec4_t};
use std::ffi::c_int;

pub const M_PI: f64 = std::f64::consts::PI;
// q_shared.h's values (q3types), typed for indexing
pub const PITCH: usize = q3types::PITCH as usize;
pub const YAW: usize = q3types::YAW as usize;
pub const ROLL: usize = q3types::ROLL as usize;
pub const NUMVERTEXNORMALS: usize = q3types::NUMVERTEXNORMALS as usize;

// Constants, as the C uses them: plain statics.
pub static vec3_origin: vec3_t = [0.0, 0.0, 0.0];
pub static axisDefault: [vec3_t; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

pub static colorBlack: vec4_t = [0.0, 0.0, 0.0, 1.0];
pub static colorRed: vec4_t = [1.0, 0.0, 0.0, 1.0];
pub static colorWhite: vec4_t = [1.0, 1.0, 1.0, 1.0];
pub static colorMdGrey: vec4_t = [0.5, 0.5, 0.5, 1.0];

pub static g_color_table: [vec4_t; 8] = [
    [0.0, 0.0, 0.0, 1.0],
    [1.0, 0.0, 0.0, 1.0],
    [0.0, 1.0, 0.0, 1.0],
    [1.0, 1.0, 0.0, 1.0],
    [0.0, 0.0, 1.0, 1.0],
    [0.0, 1.0, 1.0, 1.0],
    [1.0, 0.0, 1.0, 1.0],
    [1.0, 1.0, 1.0, 1.0],
];

#[rustfmt::skip]
pub static bytedirs: [vec3_t; NUMVERTEXNORMALS] = [
[-0.525731, 0.000000, 0.850651], [-0.442863, 0.238856, 0.864188],
[-0.295242, 0.000000, 0.955423], [-0.309017, 0.500000, 0.809017],
[-0.162460, 0.262866, 0.951056], [0.000000, 0.000000, 1.000000],
[0.000000, 0.850651, 0.525731], [-0.147621, 0.716567, 0.681718],
[0.147621, 0.716567, 0.681718], [0.000000, 0.525731, 0.850651],
[0.309017, 0.500000, 0.809017], [0.525731, 0.000000, 0.850651],
[0.295242, 0.000000, 0.955423], [0.442863, 0.238856, 0.864188],
[0.162460, 0.262866, 0.951056], [-0.681718, 0.147621, 0.716567],
[-0.809017, 0.309017, 0.500000],[-0.587785, 0.425325, 0.688191],
[-0.850651, 0.525731, 0.000000],[-0.864188, 0.442863, 0.238856],
[-0.716567, 0.681718, 0.147621],[-0.688191, 0.587785, 0.425325],
[-0.500000, 0.809017, 0.309017], [-0.238856, 0.864188, 0.442863],
[-0.425325, 0.688191, 0.587785], [-0.716567, 0.681718, -0.147621],
[-0.500000, 0.809017, -0.309017], [-0.525731, 0.850651, 0.000000],
[0.000000, 0.850651, -0.525731], [-0.238856, 0.864188, -0.442863],
[0.000000, 0.955423, -0.295242], [-0.262866, 0.951056, -0.162460],
[0.000000, 1.000000, 0.000000], [0.000000, 0.955423, 0.295242],
[-0.262866, 0.951056, 0.162460], [0.238856, 0.864188, 0.442863],
[0.262866, 0.951056, 0.162460], [0.500000, 0.809017, 0.309017],
[0.238856, 0.864188, -0.442863],[0.262866, 0.951056, -0.162460],
[0.500000, 0.809017, -0.309017],[0.850651, 0.525731, 0.000000],
[0.716567, 0.681718, 0.147621], [0.716567, 0.681718, -0.147621],
[0.525731, 0.850651, 0.000000], [0.425325, 0.688191, 0.587785],
[0.864188, 0.442863, 0.238856], [0.688191, 0.587785, 0.425325],
[0.809017, 0.309017, 0.500000], [0.681718, 0.147621, 0.716567],
[0.587785, 0.425325, 0.688191], [0.955423, 0.295242, 0.000000],
[1.000000, 0.000000, 0.000000], [0.951056, 0.162460, 0.262866],
[0.850651, -0.525731, 0.000000],[0.955423, -0.295242, 0.000000],
[0.864188, -0.442863, 0.238856], [0.951056, -0.162460, 0.262866],
[0.809017, -0.309017, 0.500000], [0.681718, -0.147621, 0.716567],
[0.850651, 0.000000, 0.525731], [0.864188, 0.442863, -0.238856],
[0.809017, 0.309017, -0.500000], [0.951056, 0.162460, -0.262866],
[0.525731, 0.000000, -0.850651], [0.681718, 0.147621, -0.716567],
[0.681718, -0.147621, -0.716567],[0.850651, 0.000000, -0.525731],
[0.809017, -0.309017, -0.500000], [0.864188, -0.442863, -0.238856],
[0.951056, -0.162460, -0.262866], [0.147621, 0.716567, -0.681718],
[0.309017, 0.500000, -0.809017], [0.425325, 0.688191, -0.587785],
[0.442863, 0.238856, -0.864188], [0.587785, 0.425325, -0.688191],
[0.688191, 0.587785, -0.425325], [-0.147621, 0.716567, -0.681718],
[-0.309017, 0.500000, -0.809017], [0.000000, 0.525731, -0.850651],
[-0.525731, 0.000000, -0.850651], [-0.442863, 0.238856, -0.864188],
[-0.295242, 0.000000, -0.955423], [-0.162460, 0.262866, -0.951056],
[0.000000, 0.000000, -1.000000], [0.295242, 0.000000, -0.955423],
[0.162460, 0.262866, -0.951056], [-0.442863, -0.238856, -0.864188],
[-0.309017, -0.500000, -0.809017], [-0.162460, -0.262866, -0.951056],
[0.000000, -0.850651, -0.525731], [-0.147621, -0.716567, -0.681718],
[0.147621, -0.716567, -0.681718], [0.000000, -0.525731, -0.850651],
[0.309017, -0.500000, -0.809017], [0.442863, -0.238856, -0.864188],
[0.162460, -0.262866, -0.951056], [0.238856, -0.864188, -0.442863],
[0.500000, -0.809017, -0.309017], [0.425325, -0.688191, -0.587785],
[0.716567, -0.681718, -0.147621], [0.688191, -0.587785, -0.425325],
[0.587785, -0.425325, -0.688191], [0.000000, -0.955423, -0.295242],
[0.000000, -1.000000, 0.000000], [0.262866, -0.951056, -0.162460],
[0.000000, -0.850651, 0.525731], [0.000000, -0.955423, 0.295242],
[0.238856, -0.864188, 0.442863], [0.262866, -0.951056, 0.162460],
[0.500000, -0.809017, 0.309017], [0.716567, -0.681718, 0.147621],
[0.525731, -0.850651, 0.000000], [-0.238856, -0.864188, -0.442863],
[-0.500000, -0.809017, -0.309017], [-0.262866, -0.951056, -0.162460],
[-0.850651, -0.525731, 0.000000], [-0.716567, -0.681718, -0.147621],
[-0.716567, -0.681718, 0.147621], [-0.525731, -0.850651, 0.000000],
[-0.500000, -0.809017, 0.309017], [-0.238856, -0.864188, 0.442863],
[-0.262866, -0.951056, 0.162460], [-0.864188, -0.442863, 0.238856],
[-0.809017, -0.309017, 0.500000], [-0.688191, -0.587785, 0.425325],
[-0.681718, -0.147621, 0.716567], [-0.442863, -0.238856, 0.864188],
[-0.587785, -0.425325, 0.688191], [-0.309017, -0.500000, 0.809017],
[-0.147621, -0.716567, 0.681718], [-0.425325, -0.688191, 0.587785],
[-0.162460, -0.262866, 0.951056], [0.442863, -0.238856, 0.864188],
[0.162460, -0.262866, 0.951056], [0.309017, -0.500000, 0.809017],
[0.147621, -0.716567, 0.681718], [0.000000, -0.525731, 0.850651],
[0.425325, -0.688191, 0.587785], [0.587785, -0.425325, 0.688191],
[0.688191, -0.587785, 0.425325], [-0.955423, 0.295242, 0.000000],
[-0.951056, 0.162460, 0.262866], [-1.000000, 0.000000, 0.000000],
[-0.850651, 0.000000, 0.525731], [-0.955423, -0.295242, 0.000000],
[-0.951056, -0.162460, 0.262866], [-0.864188, 0.442863, -0.238856],
[-0.951056, 0.162460, -0.262866], [-0.809017, 0.309017, -0.500000],
[-0.864188, -0.442863, -0.238856], [-0.951056, -0.162460, -0.262866],
[-0.809017, -0.309017, -0.500000], [-0.681718, 0.147621, -0.716567],
[-0.681718, -0.147621, -0.716567], [-0.850651, 0.000000, -0.525731],
[-0.688191, 0.587785, -0.425325], [-0.587785, 0.425325, -0.688191],
[-0.425325, 0.688191, -0.587785], [-0.425325, -0.688191, -0.587785],
[-0.587785, -0.425325, -0.688191], [-0.688191, -0.587785, -0.425325],
];

// ---- the q_shared.h macros and inlines, for Rust callers -----------------

#[inline]
pub fn dot(a: &vec3_t, b: &vec3_t) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
pub fn sub(a: &vec3_t, b: &vec3_t) -> vec3_t {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
pub fn cross(v1: &vec3_t, v2: &vec3_t) -> vec3_t {
    [v1[1] * v2[2] - v1[2] * v2[1], v1[2] * v2[0] - v1[0] * v2[2], v1[0] * v2[1] - v1[1] * v2[0]]
}
/// `sqrt` of a float, through double as the C's `sqrt()` call does
#[inline]
pub fn fsqrt(f: f32) -> f32 {
    (f as f64).sqrt() as f32
}

// ---- q_math.c --------------------------------------------------------------

pub fn Q_rand(seed: &mut c_int) -> c_int {
    *seed = 69069i32.wrapping_mul(*seed).wrapping_add(1);
    *seed
}

pub fn Q_random(seed: &mut c_int) -> f32 {
    (Q_rand(seed) & 0xffff) as f32 / 0x10000 as f32
}

pub fn Q_crandom(seed: &mut c_int) -> f32 {
    (2.0 * (Q_random(seed) as f64 - 0.5)) as f32
}

pub fn ClampChar(i: c_int) -> i8 {
    if i < -128 {
        return -128;
    }
    if i > 127 {
        return 127;
    }
    i as i8
}

/// this isn't a real cheap function to call!
pub fn DirToByte(dir: &vec3_t) -> c_int {
    let mut bestd = 0.0f32;
    let mut best = 0;
    for (i, b) in bytedirs.iter().enumerate() {
        let d = dot(dir, b);
        if d > bestd {
            bestd = d;
            best = i as c_int;
        }
    }
    best
}

pub fn ByteToDir(b: c_int, dir: &mut vec3_t) {
    if b < 0 || b >= NUMVERTEXNORMALS as c_int {
        *dir = vec3_origin;
        return;
    }
    *dir = bytedirs[b as usize];
}

/// float to unsigned char as x86-64 GCC converts: through a 32-bit int
#[inline]
fn byte_of(f: f32) -> u8 {
    c_ftoi(f) as u8
}

pub fn ColorBytes4(r: f32, g: f32, b: f32, a: f32) -> u32 {
    u32::from_le_bytes([byte_of(r * 255.0), byte_of(g * 255.0), byte_of(b * 255.0), byte_of(a * 255.0)])
}

/// Returns false if the triangle is degenerate. The normal will point out
/// of the clock for clockwise ordered points
pub fn PlaneFromPoints(plane: &mut vec4_t, a: &vec3_t, b: &vec3_t, c: &vec3_t) -> bool {
    let d1 = sub(b, a);
    let d2 = sub(c, a);
    let mut n = cross(&d2, &d1);
    let length = VectorNormalize(&mut n);
    plane[0] = n[0];
    plane[1] = n[1];
    plane[2] = n[2];
    if length == 0.0 {
        return false;
    }
    plane[3] = dot(a, &n);
    true
}

/// This is not implemented very well...
pub fn RotatePointAroundVector(dst: &mut vec3_t, dir: &vec3_t, point: &vec3_t, degrees: f32) {
    // DEG2RAD: ( (a) * M_PI ) / 180.0F, in double
    let rad = ((degrees as f64 * M_PI) / 180.0f32 as f64) as f32;
    rotate_point(dst, dir, point, q3core::libm::sin(rad as f64) as f32, q3core::libm::cos(rad as f64) as f32);
}

/// RotatePointAroundVector after its sin and cos of the angle
fn rotate_point(dst: &mut vec3_t, dir: &vec3_t, point: &vec3_t, sin: f32, cos: f32) {
    let mut m = [[0.0f32; 3]; 3];
    let mut zrot = [[0.0f32; 3]; 3];
    let mut tmpmat = [[0.0f32; 3]; 3];
    let mut rot = [[0.0f32; 3]; 3];
    let mut vr = [0.0f32; 3];

    let vf = *dir;
    PerpendicularVector(&mut vr, dir);
    let vup = cross(&vr, &vf);

    m[0][0] = vr[0];
    m[1][0] = vr[1];
    m[2][0] = vr[2];

    m[0][1] = vup[0];
    m[1][1] = vup[1];
    m[2][1] = vup[2];

    m[0][2] = vf[0];
    m[1][2] = vf[1];
    m[2][2] = vf[2];

    let im = [[m[0][0], m[1][0], m[2][0]], [m[0][1], m[1][1], m[2][1]], [m[0][2], m[1][2], m[2][2]]];

    zrot[0][0] = 1.0;
    zrot[1][1] = 1.0;
    zrot[2][2] = 1.0;

    zrot[0][0] = cos;
    zrot[0][1] = sin;
    zrot[1][0] = -sin;
    zrot[1][1] = cos;

    MatrixMultiply(&m, &zrot, &mut tmpmat);
    MatrixMultiply(&tmpmat, &im, &mut rot);

    let point = *point;
    for i in 0..3 {
        dst[i] = rot[i][0] * point[0] + rot[i][1] * point[1] + rot[i][2] * point[2];
    }
}

pub fn RotateAroundDirection(axis: &mut [vec3_t; 3], yaw: f32) {
    // create an arbitrary axis[1]
    let a0 = axis[0];
    PerpendicularVector(&mut axis[1], &a0);

    // rotate it around axis[0] by yaw
    if yaw != 0.0 {
        let temp = axis[1];
        RotatePointAroundVector(&mut axis[1], &a0, &temp, yaw);
    }

    // cross to get axis[2]
    axis[2] = cross(&axis[0], &axis[1]);
}

pub fn vectoangles(value1: &vec3_t, angles: &mut vec3_t) {
    let v = *value1;
    let yaw: f32;
    let pitch: f32;

    if v[1] == 0.0 && v[0] == 0.0 {
        yaw = 0.0;
        pitch = if v[2] > 0.0 { 90.0 } else { 270.0 };
    } else {
        let mut y = if v[0] != 0.0 {
            (q3core::libm::atan2(v[1] as f64, v[0] as f64) * 180.0 / M_PI) as f32
        } else if v[1] > 0.0 {
            90.0
        } else {
            270.0
        };
        if y < 0.0 {
            y += 360.0;
        }
        yaw = y;

        let forward = fsqrt(v[0] * v[0] + v[1] * v[1]);
        let mut p = (q3core::libm::atan2(v[2] as f64, forward as f64) * 180.0 / M_PI) as f32;
        if p < 0.0 {
            p += 360.0;
        }
        pitch = p;
    }

    angles[PITCH] = -pitch;
    angles[YAW] = yaw;
    angles[ROLL] = 0.0;
}

pub fn AnglesToAxis(angles: &vec3_t, axis: &mut [vec3_t; 3]) {
    let mut right = [0.0f32; 3];
    let [forward, _, up] = axis;
    // angle vectors returns "right" instead of "y axis"
    AngleVectors(angles, Some(forward), Some(&mut right), Some(up));
    axis[1] = sub(&vec3_origin, &right);
}

pub fn AxisClear(axis: &mut [vec3_t; 3]) {
    *axis = axisDefault;
}

pub fn AxisCopy(in_: &[vec3_t; 3], out: &mut [vec3_t; 3]) {
    *out = *in_;
}

pub fn ProjectPointOnPlane(dst: &mut vec3_t, p: &vec3_t, normal: &vec3_t) {
    let (p, normal) = (*p, *normal);
    let mut inv_denom = dot(&normal, &normal);
    // the C asserts inv_denom != 0 (compiled out with NDEBUG)
    inv_denom = 1.0f32 / inv_denom;

    let d = dot(&normal, &p) * inv_denom;

    let n = [normal[0] * inv_denom, normal[1] * inv_denom, normal[2] * inv_denom];

    dst[0] = p[0] - d * n[0];
    dst[1] = p[1] - d * n[1];
    dst[2] = p[2] - d * n[2];
}

/// Given a normalized forward vector, create two other perpendicular
/// vectors
pub fn MakeNormalVectors(forward: &vec3_t, right: &mut vec3_t, up: &mut vec3_t) {
    let f = *forward;
    // this rotate and negate guarantees a vector not colinear with the
    // original
    right[1] = -f[0];
    right[2] = f[1];
    right[0] = f[2];

    let d = dot(right, &f);
    // VectorMA (right, -d, forward, right)
    right[0] += -d * f[0];
    right[1] += -d * f[1];
    right[2] += -d * f[2];
    VectorNormalize(right);
    *up = cross(right, &f);
}

pub fn VectorRotate(in_: &vec3_t, matrix: &[vec3_t; 3], out: &mut vec3_t) {
    for k in 0..3 {
        out[k] = dot(in_, &matrix[k]);
    }
}

pub fn Q_rsqrt(number: f32) -> f32 {
    let threehalfs = 1.5f32;
    let x2 = number * 0.5f32;
    let i = 0x5f3759dfi32.wrapping_sub((number.to_bits() as i32) >> 1);
    let mut y = f32::from_bits(i as u32);
    y = y * (threehalfs - (x2 * y * y)); // 1st iteration
    y
}

pub fn Q_fabs(f: f32) -> f32 {
    f32::from_bits(f.to_bits() & 0x7FFF_FFFF)
}

pub fn LerpAngle(from: f32, mut to: f32, frac: f32) -> f32 {
    if to - from > 180.0 {
        to -= 360.0;
    }
    if to - from < -180.0 {
        to += 360.0;
    }
    from + frac * (to - from)
}

/// Always returns a value from -180 to 180
pub fn AngleSubtract(a1: f32, a2: f32) -> f32 {
    let mut a = a1 - a2;
    while a > 180.0 {
        a -= 360.0;
    }
    while a < -180.0 {
        a += 360.0;
    }
    a
}

pub fn AnglesSubtract(v1: &vec3_t, v2: &vec3_t, v3: &mut vec3_t) {
    *v3 = [AngleSubtract(v1[0], v2[0]), AngleSubtract(v1[1], v2[1]), AngleSubtract(v1[2], v2[2])];
}

pub fn AngleMod(a: f32) -> f32 {
    ((360.0 / 65536.0) * (c_dtoi(a as f64 * (65536.0 / 360.0)) & 65535) as f64) as f32
}

/// returns angle normalized to the range [0 <= angle < 360]
pub fn AngleNormalize360(angle: f32) -> f32 {
    ((360.0 / 65536.0) * (c_dtoi(angle as f64 * (65536.0 / 360.0)) & 65535) as f64) as f32
}

/// returns angle normalized to the range [-180 < angle <= 180]
pub fn AngleNormalize180(angle: f32) -> f32 {
    let mut angle = AngleNormalize360(angle);
    if angle as f64 > 180.0 {
        angle = (angle as f64 - 360.0) as f32;
    }
    angle
}

/// returns the normalized delta from angle1 to angle2
pub fn AngleDelta(angle1: f32, angle2: f32) -> f32 {
    AngleNormalize180(angle1 - angle2)
}

pub fn SetPlaneSignbits(out: &mut cplane_t) {
    // for fast box on planeside test
    let mut bits = 0u8;
    for j in 0..3 {
        if out.normal[j] < 0.0 {
            bits |= 1 << j;
        }
    }
    out.signbits = bits;
}

/// Returns 1, 2, or 1 + 2
pub fn BoxOnPlaneSide(emins: &vec3_t, emaxs: &vec3_t, p: &cplane_t) -> c_int {
    // fast axial cases
    if p.type_ < 3 {
        if p.dist <= emins[p.type_ as usize] {
            return 1;
        }
        if p.dist >= emaxs[p.type_ as usize] {
            return 2;
        }
        return 3;
    }

    // general case
    let n = &p.normal;
    let (dist1, dist2) = match p.signbits {
        0 => (n[0] * emaxs[0] + n[1] * emaxs[1] + n[2] * emaxs[2], n[0] * emins[0] + n[1] * emins[1] + n[2] * emins[2]),
        1 => (n[0] * emins[0] + n[1] * emaxs[1] + n[2] * emaxs[2], n[0] * emaxs[0] + n[1] * emins[1] + n[2] * emins[2]),
        2 => (n[0] * emaxs[0] + n[1] * emins[1] + n[2] * emaxs[2], n[0] * emins[0] + n[1] * emaxs[1] + n[2] * emins[2]),
        3 => (n[0] * emins[0] + n[1] * emins[1] + n[2] * emaxs[2], n[0] * emaxs[0] + n[1] * emaxs[1] + n[2] * emins[2]),
        4 => (n[0] * emaxs[0] + n[1] * emaxs[1] + n[2] * emins[2], n[0] * emins[0] + n[1] * emins[1] + n[2] * emaxs[2]),
        5 => (n[0] * emins[0] + n[1] * emaxs[1] + n[2] * emins[2], n[0] * emaxs[0] + n[1] * emins[1] + n[2] * emaxs[2]),
        6 => (n[0] * emaxs[0] + n[1] * emins[1] + n[2] * emins[2], n[0] * emins[0] + n[1] * emaxs[1] + n[2] * emaxs[2]),
        7 => (n[0] * emins[0] + n[1] * emins[1] + n[2] * emins[2], n[0] * emaxs[0] + n[1] * emaxs[1] + n[2] * emaxs[2]),
        _ => (0.0, 0.0),
    };

    let mut sides = 0;
    if dist1 >= p.dist {
        sides = 1;
    }
    if dist2 < p.dist {
        sides |= 2;
    }
    sides
}

pub fn RadiusFromBounds(mins: &vec3_t, maxs: &vec3_t) -> f32 {
    let mut corner = [0.0f32; 3];
    for i in 0..3 {
        // fabs() of a float is a double, exact either way
        let a = mins[i].abs();
        let b = maxs[i].abs();
        corner[i] = if a > b { a } else { b };
    }
    // VectorLength: (vec_t)sqrt(dot)
    fsqrt(dot(&corner, &corner))
}

pub fn ClearBounds(mins: &mut vec3_t, maxs: &mut vec3_t) {
    *mins = [99999.0; 3];
    *maxs = [-99999.0; 3];
}

pub fn AddPointToBounds(v: &vec3_t, mins: &mut vec3_t, maxs: &mut vec3_t) {
    for i in 0..3 {
        if v[i] < mins[i] {
            mins[i] = v[i];
        }
        if v[i] > maxs[i] {
            maxs[i] = v[i];
        }
    }
}

pub fn VectorNormalize(v: &mut vec3_t) -> f32 {
    let mut length = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    length = fsqrt(length);
    if length != 0.0 {
        let ilength = 1.0 / length;
        v[0] *= ilength;
        v[1] *= ilength;
        v[2] *= ilength;
    }
    length
}

pub fn VectorNormalize2(v: &vec3_t, out: &mut vec3_t) -> f32 {
    let mut length = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    length = fsqrt(length);
    if length != 0.0 {
        let ilength = 1.0 / length;
        out[0] = v[0] * ilength;
        out[1] = v[1] * ilength;
        out[2] = v[2] * ilength;
    } else {
        *out = [0.0; 3];
    }
    length
}

pub fn MatrixMultiply(in1: &[vec3_t; 3], in2: &[vec3_t; 3], out: &mut [vec3_t; 3]) {
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = in1[i][0] * in2[0][j] + in1[i][1] * in2[1][j] + in1[i][2] * in2[2][j];
        }
    }
}

/// `forward`, `right` and `up`: the ones wanted
pub fn AngleVectors(angles: &vec3_t, forward: Option<&mut vec3_t>, right: Option<&mut vec3_t>, up: Option<&mut vec3_t>) {
    let a = *angles;
    let k = M_PI * 2.0 / 360.0;

    let mut angle = (a[YAW] as f64 * k) as f32;
    let sy = q3core::libm::sin(angle as f64) as f32;
    let cy = q3core::libm::cos(angle as f64) as f32;
    angle = (a[PITCH] as f64 * k) as f32;
    let sp = q3core::libm::sin(angle as f64) as f32;
    let cp = q3core::libm::cos(angle as f64) as f32;
    angle = (a[ROLL] as f64 * k) as f32;
    let sr = q3core::libm::sin(angle as f64) as f32;
    let cr = q3core::libm::cos(angle as f64) as f32;
    angle_vectors([sy, cy, sp, cp, sr, cr], forward, right, up);
}

/// AngleVectors after its sines and cosines of yaw, pitch and roll
fn angle_vectors(
    [sy, cy, sp, cp, sr, cr]: [f32; 6],
    forward: Option<&mut vec3_t>,
    right: Option<&mut vec3_t>,
    up: Option<&mut vec3_t>,
) {
    if let Some(forward) = forward {
        *forward = [cp * cy, cp * sy, -sp];
    }
    if let Some(right) = right {
        *right = [-1.0 * sr * sp * cy + -1.0 * cr * -sy, -1.0 * sr * sp * sy + -1.0 * cr * cy, -1.0 * sr * cp];
    }
    if let Some(up) = up {
        *up = [cr * sp * cy + -sr * -sy, cr * sp * sy + -sr * cy, cr * cp];
    }
}

/// assumes "src" is normalized
pub fn PerpendicularVector(dst: &mut vec3_t, src: &vec3_t) {
    let s = *src;
    let mut pos = 0;
    let mut minelem = 1.0f32;

    // find the smallest magnitude axially aligned vector
    for (i, &e) in s.iter().enumerate() {
        if e.abs() < minelem {
            pos = i;
            minelem = e.abs();
        }
    }
    let mut tempvec = [0.0f32; 3];
    tempvec[pos] = 1.0;

    // project the point onto the plane defined by src
    ProjectPointOnPlane(dst, &tempvec, src);

    // normalize the result
    VectorNormalize(dst);
}

/// the msvc acos doesn't always return a value between -PI and PI. In
/// common.c in the C, but every module calls it.
pub fn Q_acos(c: f32) -> f32 {
    let angle = q3core::libm::acos(c as f64) as f32;
    if angle as f64 > M_PI {
        return M_PI as f32;
    }
    if (angle as f64) < -M_PI {
        return M_PI as f32;
    }
    angle
}

/// q_math.c as 1.32's QVMs compute it, for the native modules that emulate
/// them (the cgame). q3lcc's double is a float: every operation rounds to
/// float, and a constant expression is folded in the compiler's long double
/// and emitted as a float (`M_PI*2 / 360` is one float constant; q_shared.h's
/// M_PI is the float literal `3.14159265358979323846f` there, math.h having
/// none). sin, cos and atan2 are the engine's traps: the double functions of
/// a float, narrowed to float. Only the functions whose result differs from
/// the engine's are here; the rest compute in float already.
pub mod qvm {
    use super::*;

    /// a QVM's sin(): the CG_SIN trap
    #[inline]
    pub fn sin(x: f32) -> f32 {
        q3core::libm::sin(x as f64) as f32
    }
    /// a QVM's cos(): the CG_COS trap
    #[inline]
    pub fn cos(x: f32) -> f32 {
        q3core::libm::cos(x as f64) as f32
    }
    /// a QVM's atan2(): the CG_ATAN2 trap
    #[inline]
    pub fn atan2(y: f32, x: f32) -> f32 {
        q3core::libm::atan2(y as f64, x as f64) as f32
    }

    pub fn Q_crandom(seed: &mut c_int) -> f32 {
        2.0 * (Q_random(seed) - 0.5)
    }

    pub fn RotatePointAroundVector(dst: &mut vec3_t, dir: &vec3_t, point: &vec3_t, degrees: f32) {
        let rad = degrees * M_PI as f32 / 180.0;
        rotate_point(dst, dir, point, sin(rad), cos(rad));
    }

    pub fn RotateAroundDirection(axis: &mut [vec3_t; 3], yaw: f32) {
        let a0 = axis[0];
        PerpendicularVector(&mut axis[1], &a0);
        if yaw != 0.0 {
            let temp = axis[1];
            RotatePointAroundVector(&mut axis[1], &a0, &temp, yaw);
        }
        axis[2] = cross(&axis[0], &axis[1]);
    }

    pub fn vectoangles(value1: &vec3_t, angles: &mut vec3_t) {
        let v = *value1;
        let (yaw, pitch);
        if v[1] == 0.0 && v[0] == 0.0 {
            yaw = 0.0;
            pitch = if v[2] > 0.0 { 90.0 } else { 270.0 };
        } else {
            let mut y = if v[0] != 0.0 {
                atan2(v[1], v[0]) * 180.0 / M_PI as f32
            } else if v[1] > 0.0 {
                90.0
            } else {
                270.0
            };
            if y < 0.0 {
                y += 360.0;
            }
            yaw = y;
            let forward = (v[0] * v[0] + v[1] * v[1]).sqrt();
            let mut p = atan2(v[2], forward) * 180.0 / M_PI as f32;
            if p < 0.0 {
                p += 360.0;
            }
            pitch = p;
        }
        *angles = [-pitch, yaw, 0.0];
    }

    pub fn AnglesToAxis(angles: &vec3_t, axis: &mut [vec3_t; 3]) {
        let mut right = [0.0f32; 3];
        let [forward, _, up] = axis;
        AngleVectors(angles, Some(forward), Some(&mut right), Some(up));
        axis[1] = sub(&vec3_origin, &right);
    }

    pub fn AngleMod(a: f32) -> f32 {
        (360.0 / 65536.0) * ((c_ftoi(a * (65536.0 / 360.0) as f32) & 65535) as f32)
    }

    pub fn AngleNormalize360(angle: f32) -> f32 {
        AngleMod(angle)
    }

    pub fn AngleNormalize180(angle: f32) -> f32 {
        let angle = AngleNormalize360(angle);
        if angle > 180.0 {
            angle - 360.0
        } else {
            angle
        }
    }

    pub fn AngleDelta(angle1: f32, angle2: f32) -> f32 {
        AngleNormalize180(angle1 - angle2)
    }

    pub fn AngleVectors(
        angles: &vec3_t,
        forward: Option<&mut vec3_t>,
        right: Option<&mut vec3_t>,
        up: Option<&mut vec3_t>,
    ) {
        let a = *angles;
        let k = (M_PI * 2.0 / 360.0) as f32;
        let (y, p, r) = (a[YAW] * k, a[PITCH] * k, a[ROLL] * k);
        angle_vectors([sin(y), cos(y), sin(p), cos(p), sin(r), cos(r)], forward, right, up);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axis_and_rotation() {
        let mut axis = [[0.0f32; 3]; 3];
        AnglesToAxis(&[0.0, 90.0, 0.0], &mut axis);
        assert!((axis[0][1] - 1.0).abs() < 1e-6 && (axis[1][0] + 1.0).abs() < 1e-6 && axis[2][2] == 1.0);
        let mut out = [0.0f32; 3];
        RotatePointAroundVector(&mut out, &[0.0, 0.0, 1.0], &[1.0, 0.0, 0.0], 90.0);
        assert!((out[1] - 1.0).abs() < 1e-6 && out[0].abs() < 1e-6);
        let mut v = [3.0f32, 0.0, 4.0];
        assert_eq!(VectorNormalize(&mut v), 5.0);
        let mut seed = 1;
        assert_eq!(Q_rand(&mut seed), 69070);
        let mut d = [0.0f32; 3];
        ByteToDir(DirToByte(&[0.0, 0.0, 1.0]), &mut d);
        assert_eq!(d, [0.0, 0.0, 1.0]);
        let mut plane = [0.0f32; 4];
        assert!(PlaneFromPoints(&mut plane, &[0.0, 0.0, 5.0], &[1.0, 0.0, 5.0], &[0.0, 1.0, 5.0]));
        assert_eq!(plane, [0.0, 0.0, -1.0, -5.0]);
    }
}

// ---------------------------------------------------------------------------
// q_shared.h's vector macros and inline functions: the one copy every crate
// uses. A C call whose output aliased an input (`VectorMA(v, s, d, v)`)
// passes a copy of the input: each component is computed from the same
// components it replaces, so the result is the same. A macro the C gave a
// `double` scale computes in double (the sum rounds once): the `_d` forms.

#[inline(always)]
pub fn DotProduct(x: &vec3_t, y: &vec3_t) -> f32 {
    x[0] * y[0] + x[1] * y[1] + x[2] * y[2]
}
#[inline(always)]
pub fn VectorSubtract(a: &vec3_t, b: &vec3_t, c: &mut vec3_t) {
    c[0] = a[0] - b[0];
    c[1] = a[1] - b[1];
    c[2] = a[2] - b[2];
}
#[inline(always)]
pub fn VectorAdd(a: &vec3_t, b: &vec3_t, c: &mut vec3_t) {
    c[0] = a[0] + b[0];
    c[1] = a[1] + b[1];
    c[2] = a[2] + b[2];
}
#[inline(always)]
pub fn VectorCopy(a: &vec3_t, b: &mut vec3_t) {
    *b = *a;
}
#[inline(always)]
pub fn VectorScale(v: &vec3_t, s: f32, o: &mut vec3_t) {
    o[0] = v[0] * s;
    o[1] = v[1] * s;
    o[2] = v[2] * s;
}
/// `VectorScale` with a double scale
#[inline(always)]
pub fn VectorScale_d(v: &vec3_t, s: f64, o: &mut vec3_t) {
    o[0] = (v[0] as f64 * s) as f32;
    o[1] = (v[1] as f64 * s) as f32;
    o[2] = (v[2] as f64 * s) as f32;
}
#[inline(always)]
pub fn VectorMA(v: &vec3_t, s: f32, b: &vec3_t, o: &mut vec3_t) {
    o[0] = v[0] + b[0] * s;
    o[1] = v[1] + b[1] * s;
    o[2] = v[2] + b[2] * s;
}
/// `VectorMA` with a double scale
#[inline(always)]
pub fn VectorMA_d(v: &vec3_t, s: f64, b: &vec3_t, o: &mut vec3_t) {
    o[0] = (v[0] as f64 + b[0] as f64 * s) as f32;
    o[1] = (v[1] as f64 + b[1] as f64 * s) as f32;
    o[2] = (v[2] as f64 + b[2] as f64 * s) as f32;
}
#[inline(always)]
pub fn VectorClear(a: &mut vec3_t) {
    *a = [0.0; 3];
}
#[inline(always)]
pub fn VectorNegate(a: &vec3_t, b: &mut vec3_t) {
    b[0] = -a[0];
    b[1] = -a[1];
    b[2] = -a[2];
}
#[inline(always)]
pub fn VectorSet(v: &mut vec3_t, x: f32, y: f32, z: f32) {
    *v = [x, y, z];
}
#[inline(always)]
pub fn VectorCompare(v1: &vec3_t, v2: &vec3_t) -> bool {
    !(v1[0] != v2[0] || v1[1] != v2[1] || v1[2] != v2[2])
}
/// `(vec_t)sqrt(v[0]*v[0] + v[1]*v[1] + v[2]*v[2])`: the sum in float, the
/// root a double's narrowed (which is the float's root)
#[inline(always)]
pub fn VectorLength(v: &vec3_t) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}
#[inline(always)]
pub fn VectorLengthSquared(v: &vec3_t) -> f32 {
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}
#[inline(always)]
pub fn Distance(p1: &vec3_t, p2: &vec3_t) -> f32 {
    let mut v: vec3_t = [0.0; 3];
    VectorSubtract(p2, p1, &mut v);
    VectorLength(&v)
}
#[inline(always)]
pub fn DistanceSquared(p1: &vec3_t, p2: &vec3_t) -> f32 {
    let v = [p2[0] - p1[0], p2[1] - p1[1], p2[2] - p1[2]];
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}
#[inline(always)]
pub fn VectorInverse(v: &mut vec3_t) {
    v[0] = -v[0];
    v[1] = -v[1];
    v[2] = -v[2];
}
#[inline(always)]
pub fn CrossProduct(v1: &vec3_t, v2: &vec3_t, cross: &mut vec3_t) {
    cross[0] = v1[1] * v2[2] - v1[2] * v2[1];
    cross[1] = v1[2] * v2[0] - v1[0] * v2[2];
    cross[2] = v1[0] * v2[1] - v1[1] * v2[0];
}
#[inline(always)]
pub fn VectorNormalizeFast(v: &mut vec3_t) {
    let ilength = Q_rsqrt(DotProduct(v, v));
    v[0] *= ilength;
    v[1] *= ilength;
    v[2] *= ilength;
}
