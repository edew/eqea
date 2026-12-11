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
use q3types::{cplane_t, qboolean, qfalse, qtrue, vec3_t, vec4_t};
use std::ffi::c_int;
use std::ptr::addr_of;

pub const M_PI: f64 = std::f64::consts::PI;
// q_shared.h's values (q3types), typed for indexing
pub const PITCH: usize = q3types::PITCH as usize;
pub const YAW: usize = q3types::YAW as usize;
pub const ROLL: usize = q3types::ROLL as usize;
pub const NUMVERTEXNORMALS: usize = q3types::NUMVERTEXNORMALS as usize;

// Constants, as the C uses them: plain statics. Where a C function takes
// one as `float *` (`colorWhite`, `vec3_origin`), it only reads it, so the
// callers cast the pointer to *mut.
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

#[inline]
unsafe fn v3<'a>(p: *const f32) -> &'a vec3_t {
    &*(p as *const vec3_t)
}
#[inline]
unsafe fn v3m<'a>(p: *mut f32) -> &'a mut vec3_t {
    &mut *(p as *mut vec3_t)
}

// ---- q_math.c --------------------------------------------------------------

pub unsafe extern "C-unwind" fn Q_rand(seed: *mut c_int) -> c_int {
    *seed = 69069i32.wrapping_mul(*seed).wrapping_add(1);
    *seed
}

pub unsafe extern "C-unwind" fn Q_random(seed: *mut c_int) -> f32 {
    (Q_rand(seed) & 0xffff) as f32 / 0x10000 as f32
}

pub unsafe extern "C-unwind" fn Q_crandom(seed: *mut c_int) -> f32 {
    (2.0 * (Q_random(seed) as f64 - 0.5)) as f32
}

pub extern "C-unwind" fn ClampChar(i: c_int) -> i8 {
    if i < -128 {
        return -128;
    }
    if i > 127 {
        return 127;
    }
    i as i8
}

/// this isn't a real cheap function to call!
pub unsafe extern "C-unwind" fn DirToByte(dir: *mut f32) -> c_int {
    if dir.is_null() {
        return 0;
    }
    let dir = v3(dir);
    let dirs = &*addr_of!(bytedirs);
    let mut bestd = 0.0f32;
    let mut best = 0;
    for (i, b) in dirs.iter().enumerate() {
        let d = dot(dir, b);
        if d > bestd {
            bestd = d;
            best = i as c_int;
        }
    }
    best
}

pub unsafe extern "C-unwind" fn ByteToDir(b: c_int, dir: *mut f32) {
    if b < 0 || b >= NUMVERTEXNORMALS as c_int {
        *v3m(dir) = *addr_of!(vec3_origin);
        return;
    }
    *v3m(dir) = (*addr_of!(bytedirs))[b as usize];
}

/// float to unsigned char as x86-64 GCC converts: through a 32-bit int
#[inline]
fn byte_of(f: f32) -> u8 {
    c_ftoi(f) as u8
}

pub extern "C-unwind" fn ColorBytes4(r: f32, g: f32, b: f32, a: f32) -> u32 {
    u32::from_le_bytes([byte_of(r * 255.0), byte_of(g * 255.0), byte_of(b * 255.0), byte_of(a * 255.0)])
}

/// Returns false if the triangle is degenerate. The normal will point out
/// of the clock for clockwise ordered points
pub unsafe extern "C-unwind" fn PlaneFromPoints(
    plane: *mut f32,
    a: *const f32,
    b: *const f32,
    c: *const f32,
) -> qboolean {
    let (a, b, c) = (*v3(a), *v3(b), *v3(c));
    let d1 = sub(&b, &a);
    let d2 = sub(&c, &a);
    *v3m(plane) = cross(&d2, &d1);
    if VectorNormalize(plane) == 0.0 {
        return qfalse;
    }
    *plane.add(3) = dot(&a, v3(plane));
    qtrue
}

/// This is not implemented very well...
pub unsafe extern "C-unwind" fn RotatePointAroundVector(
    dst: *mut f32,
    dir: *const f32,
    point: *const f32,
    degrees: f32,
) {
    // DEG2RAD: ( (a) * M_PI ) / 180.0F, in double
    let rad = ((degrees as f64 * M_PI) / 180.0f32 as f64) as f32;
    rotate_point(dst, dir, point, (rad as f64).sin() as f32, (rad as f64).cos() as f32);
}

/// RotatePointAroundVector after its sin and cos of the angle
unsafe fn rotate_point(dst: *mut f32, dir: *const f32, point: *const f32, sin: f32, cos: f32) {
    let mut m = [[0.0f32; 3]; 3];
    let mut zrot = [[0.0f32; 3]; 3];
    let mut tmpmat = [[0.0f32; 3]; 3];
    let mut rot = [[0.0f32; 3]; 3];
    let mut vr = [0.0f32; 3];

    let vf = *v3(dir);
    PerpendicularVector(vr.as_mut_ptr(), dir);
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

    let mut im = m;
    im[0][1] = m[1][0];
    im[0][2] = m[2][0];
    im[1][0] = m[0][1];
    im[1][2] = m[2][1];
    im[2][0] = m[0][2];
    im[2][1] = m[1][2];

    zrot[0][0] = 1.0;
    zrot[1][1] = 1.0;
    zrot[2][2] = 1.0;

    zrot[0][0] = cos;
    zrot[0][1] = sin;
    zrot[1][0] = -sin;
    zrot[1][1] = cos;

    MatrixMultiply(m.as_mut_ptr(), zrot.as_mut_ptr(), tmpmat.as_mut_ptr());
    MatrixMultiply(tmpmat.as_mut_ptr(), im.as_mut_ptr(), rot.as_mut_ptr());

    // through the pointers, as the C, should dst alias point
    for i in 0..3 {
        *dst.add(i) = rot[i][0] * *point + rot[i][1] * *point.add(1) + rot[i][2] * *point.add(2);
    }
}

pub unsafe extern "C-unwind" fn RotateAroundDirection(axis: *mut vec3_t, yaw: f32) {
    // create an arbitrary axis[1]
    PerpendicularVector((*axis.add(1)).as_mut_ptr(), (*axis).as_ptr());

    // rotate it around axis[0] by yaw
    if yaw != 0.0 {
        let temp = *axis.add(1);
        RotatePointAroundVector((*axis.add(1)).as_mut_ptr(), (*axis).as_ptr(), temp.as_ptr(), yaw);
    }

    // cross to get axis[2]
    *axis.add(2) = cross(&*axis, &*axis.add(1));
}

pub unsafe extern "C-unwind" fn vectoangles(value1: *const f32, angles: *mut f32) {
    let v = *v3(value1);
    let yaw: f32;
    let pitch: f32;

    if v[1] == 0.0 && v[0] == 0.0 {
        yaw = 0.0;
        pitch = if v[2] > 0.0 { 90.0 } else { 270.0 };
    } else {
        let mut y = if v[0] != 0.0 {
            ((v[1] as f64).atan2(v[0] as f64) * 180.0 / M_PI) as f32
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
        let mut p = ((v[2] as f64).atan2(forward as f64) * 180.0 / M_PI) as f32;
        if p < 0.0 {
            p += 360.0;
        }
        pitch = p;
    }

    let a = v3m(angles);
    a[PITCH] = -pitch;
    a[YAW] = yaw;
    a[ROLL] = 0.0;
}

pub unsafe extern "C-unwind" fn AnglesToAxis(angles: *const f32, axis: *mut vec3_t) {
    let mut right = [0.0f32; 3];
    // angle vectors returns "right" instead of "y axis"
    AngleVectors(angles, (*axis).as_mut_ptr(), right.as_mut_ptr(), (*axis.add(2)).as_mut_ptr());
    *axis.add(1) = sub(&*addr_of!(vec3_origin), &right);
}

pub unsafe extern "C-unwind" fn AxisClear(axis: *mut vec3_t) {
    *axis = [1.0, 0.0, 0.0];
    *axis.add(1) = [0.0, 1.0, 0.0];
    *axis.add(2) = [0.0, 0.0, 1.0];
}

pub unsafe extern "C-unwind" fn AxisCopy(in_: *const vec3_t, out: *mut vec3_t) {
    *out = *in_;
    *out.add(1) = *in_.add(1);
    *out.add(2) = *in_.add(2);
}

pub unsafe extern "C-unwind" fn ProjectPointOnPlane(dst: *mut f32, p: *const f32, normal: *const f32) {
    let (p, normal) = (*v3(p), *v3(normal));
    let mut inv_denom = dot(&normal, &normal);
    // the C asserts inv_denom != 0 (compiled out with NDEBUG)
    inv_denom = 1.0f32 / inv_denom;

    let d = dot(&normal, &p) * inv_denom;

    let n = [normal[0] * inv_denom, normal[1] * inv_denom, normal[2] * inv_denom];

    let dst = v3m(dst);
    dst[0] = p[0] - d * n[0];
    dst[1] = p[1] - d * n[1];
    dst[2] = p[2] - d * n[2];
}

/// Given a normalized forward vector, create two other perpendicular
/// vectors
pub unsafe extern "C-unwind" fn MakeNormalVectors(forward: *const f32, right: *mut f32, up: *mut f32) {
    let f = *v3(forward);
    {
        // this rotate and negate guarantees a vector not colinear with the
        // original
        let r = v3m(right);
        r[1] = -f[0];
        r[2] = f[1];
        r[0] = f[2];

        let d = dot(r, &f);
        // VectorMA (right, -d, forward, right)
        r[0] += -d * f[0];
        r[1] += -d * f[1];
        r[2] += -d * f[2];
    }
    VectorNormalize(right);
    *v3m(up) = cross(v3(right), &f);
}

pub unsafe extern "C-unwind" fn VectorRotate(in_: *const f32, matrix: *const vec3_t, out: *mut f32) {
    // through the pointers, as the C, should out alias in
    for k in 0..3 {
        *out.add(k) = dot(v3(in_), &*matrix.add(k));
    }
}

pub extern "C-unwind" fn Q_rsqrt(number: f32) -> f32 {
    let threehalfs = 1.5f32;
    let x2 = number * 0.5f32;
    let i = 0x5f3759dfi32.wrapping_sub((number.to_bits() as i32) >> 1);
    let mut y = f32::from_bits(i as u32);
    y = y * (threehalfs - (x2 * y * y)); // 1st iteration
    y
}

pub extern "C-unwind" fn Q_fabs(f: f32) -> f32 {
    f32::from_bits(f.to_bits() & 0x7FFF_FFFF)
}

pub extern "C-unwind" fn LerpAngle(from: f32, mut to: f32, frac: f32) -> f32 {
    if to - from > 180.0 {
        to -= 360.0;
    }
    if to - from < -180.0 {
        to += 360.0;
    }
    from + frac * (to - from)
}

/// Always returns a value from -180 to 180
pub extern "C-unwind" fn AngleSubtract(a1: f32, a2: f32) -> f32 {
    let mut a = a1 - a2;
    while a > 180.0 {
        a -= 360.0;
    }
    while a < -180.0 {
        a += 360.0;
    }
    a
}

pub unsafe extern "C-unwind" fn AnglesSubtract(v1: *const f32, v2: *const f32, v3_: *mut f32) {
    let (a, b) = (*v3(v1), *v3(v2));
    *v3m(v3_) = [AngleSubtract(a[0], b[0]), AngleSubtract(a[1], b[1]), AngleSubtract(a[2], b[2])];
}

pub extern "C-unwind" fn AngleMod(a: f32) -> f32 {
    ((360.0 / 65536.0) * (c_dtoi(a as f64 * (65536.0 / 360.0)) & 65535) as f64) as f32
}

/// returns angle normalized to the range [0 <= angle < 360]
pub extern "C-unwind" fn AngleNormalize360(angle: f32) -> f32 {
    ((360.0 / 65536.0) * (c_dtoi(angle as f64 * (65536.0 / 360.0)) & 65535) as f64) as f32
}

/// returns angle normalized to the range [-180 < angle <= 180]
pub extern "C-unwind" fn AngleNormalize180(angle: f32) -> f32 {
    let mut angle = AngleNormalize360(angle);
    if angle as f64 > 180.0 {
        angle = (angle as f64 - 360.0) as f32;
    }
    angle
}

/// returns the normalized delta from angle1 to angle2
pub extern "C-unwind" fn AngleDelta(angle1: f32, angle2: f32) -> f32 {
    AngleNormalize180(angle1 - angle2)
}

pub unsafe extern "C-unwind" fn SetPlaneSignbits(out: *mut cplane_t) {
    // for fast box on planeside test
    let mut bits = 0u8;
    for j in 0..3 {
        if (*out).normal[j] < 0.0 {
            bits |= 1 << j;
        }
    }
    (*out).signbits = bits;
}

/// Returns 1, 2, or 1 + 2
pub unsafe extern "C-unwind" fn BoxOnPlaneSide(emins: *const f32, emaxs: *const f32, p: *const cplane_t) -> c_int {
    let p = &*p;
    let (emins, emaxs) = (v3(emins), v3(emaxs));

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

pub unsafe extern "C-unwind" fn RadiusFromBounds(mins: *const f32, maxs: *const f32) -> f32 {
    let (mins, maxs) = (v3(mins), v3(maxs));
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

pub unsafe extern "C-unwind" fn ClearBounds(mins: *mut f32, maxs: *mut f32) {
    *v3m(mins) = [99999.0; 3];
    *v3m(maxs) = [-99999.0; 3];
}

pub unsafe extern "C-unwind" fn AddPointToBounds(v: *const f32, mins: *mut f32, maxs: *mut f32) {
    let v = *v3(v);
    let (mins, maxs) = (v3m(mins), v3m(maxs));
    for i in 0..3 {
        if v[i] < mins[i] {
            mins[i] = v[i];
        }
        if v[i] > maxs[i] {
            maxs[i] = v[i];
        }
    }
}

pub unsafe extern "C-unwind" fn VectorNormalize(v: *mut f32) -> f32 {
    let v = v3m(v);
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

pub unsafe extern "C-unwind" fn VectorNormalize2(v: *const f32, out: *mut f32) -> f32 {
    let v = *v3(v);
    let mut length = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    length = fsqrt(length);
    let out = v3m(out);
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

pub unsafe extern "C-unwind" fn MatrixMultiply(in1: *const [f32; 3], in2: *const [f32; 3], out: *mut [f32; 3]) {
    // element by element through the pointers, as the C, should out alias
    // an input
    for i in 0..3 {
        for j in 0..3 {
            (*out.add(i))[j] = (*in1.add(i))[0] * (*in2)[j]
                + (*in1.add(i))[1] * (*in2.add(1))[j]
                + (*in1.add(i))[2] * (*in2.add(2))[j];
        }
    }
}

pub unsafe extern "C-unwind" fn AngleVectors(angles: *const f32, forward: *mut f32, right: *mut f32, up: *mut f32) {
    let a = *v3(angles);
    let k = M_PI * 2.0 / 360.0;

    let mut angle = (a[YAW] as f64 * k) as f32;
    let sy = (angle as f64).sin() as f32;
    let cy = (angle as f64).cos() as f32;
    angle = (a[PITCH] as f64 * k) as f32;
    let sp = (angle as f64).sin() as f32;
    let cp = (angle as f64).cos() as f32;
    angle = (a[ROLL] as f64 * k) as f32;
    let sr = (angle as f64).sin() as f32;
    let cr = (angle as f64).cos() as f32;
    angle_vectors([sy, cy, sp, cp, sr, cr], forward, right, up);
}

/// AngleVectors after its sines and cosines of yaw, pitch and roll
unsafe fn angle_vectors([sy, cy, sp, cp, sr, cr]: [f32; 6], forward: *mut f32, right: *mut f32, up: *mut f32) {
    if !forward.is_null() {
        *v3m(forward) = [cp * cy, cp * sy, -sp];
    }
    if !right.is_null() {
        *v3m(right) = [-1.0 * sr * sp * cy + -1.0 * cr * -sy, -1.0 * sr * sp * sy + -1.0 * cr * cy, -1.0 * sr * cp];
    }
    if !up.is_null() {
        *v3m(up) = [cr * sp * cy + -sr * -sy, cr * sp * sy + -sr * cy, cr * cp];
    }
}

/// assumes "src" is normalized
pub unsafe extern "C-unwind" fn PerpendicularVector(dst: *mut f32, src: *const f32) {
    let s = *v3(src);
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
    ProjectPointOnPlane(dst, tempvec.as_ptr(), src);

    // normalize the result
    VectorNormalize(dst);
}

/// the msvc acos doesn't always return a value between -PI and PI. In
/// common.c in the C, but every module calls it.
pub extern "C-unwind" fn Q_acos(c: f32) -> f32 {
    let angle = (c as f64).acos() as f32;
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
        (x as f64).sin() as f32
    }
    /// a QVM's cos(): the CG_COS trap
    #[inline]
    pub fn cos(x: f32) -> f32 {
        (x as f64).cos() as f32
    }
    /// a QVM's atan2(): the CG_ATAN2 trap
    #[inline]
    pub fn atan2(y: f32, x: f32) -> f32 {
        (y as f64).atan2(x as f64) as f32
    }

    pub unsafe fn Q_crandom(seed: *mut c_int) -> f32 {
        2.0 * (Q_random(seed) - 0.5)
    }

    pub unsafe fn RotatePointAroundVector(dst: *mut f32, dir: *const f32, point: *const f32, degrees: f32) {
        let rad = degrees * M_PI as f32 / 180.0;
        rotate_point(dst, dir, point, sin(rad), cos(rad));
    }

    pub unsafe fn RotateAroundDirection(axis: *mut vec3_t, yaw: f32) {
        PerpendicularVector((*axis.add(1)).as_mut_ptr(), (*axis).as_ptr());
        if yaw != 0.0 {
            let temp = *axis.add(1);
            RotatePointAroundVector((*axis.add(1)).as_mut_ptr(), (*axis).as_ptr(), temp.as_ptr(), yaw);
        }
        *axis.add(2) = cross(&*axis, &*axis.add(1));
    }

    pub unsafe fn vectoangles(value1: *const f32, angles: *mut f32) {
        let v = *v3(value1);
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
        *v3m(angles) = [-pitch, yaw, 0.0];
    }

    pub unsafe fn AnglesToAxis(angles: *const f32, axis: *mut vec3_t) {
        let mut right = [0.0f32; 3];
        AngleVectors(angles, (*axis).as_mut_ptr(), right.as_mut_ptr(), (*axis.add(2)).as_mut_ptr());
        *axis.add(1) = sub(&*addr_of!(vec3_origin), &right);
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

    pub unsafe fn AngleVectors(angles: *const f32, forward: *mut f32, right: *mut f32, up: *mut f32) {
        let a = *v3(angles);
        let k = (M_PI * 2.0 / 360.0) as f32;
        let (y, p, r) = (a[YAW] * k, a[PITCH] * k, a[ROLL] * k);
        angle_vectors([sin(y), cos(y), sin(p), cos(p), sin(r), cos(r)], forward, right, up);
    }
}
