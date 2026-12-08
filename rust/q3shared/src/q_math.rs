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
use std::ffi::c_int;
use std::ptr::addr_of;

pub type Vec3 = [f32; 3];
pub type Vec4 = [f32; 4];

pub const M_PI: f64 = std::f64::consts::PI;
pub const PITCH: usize = 0;
pub const YAW: usize = 1;
pub const ROLL: usize = 2;
pub const NUMVERTEXNORMALS: usize = 162;

/// cplane_t
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CPlane {
    pub normal: Vec3,
    pub dist: f32,
    /// for fast side tests: 0,1,2 = axial, 3 = nonaxial
    pub type_: u8,
    /// signx + (signy<<1) + (signz<<2), used as lookup during collision
    pub signbits: u8,
    pub pad: [u8; 2],
}

#[no_mangle]
pub static mut vec3_origin: Vec3 = [0.0, 0.0, 0.0];
#[no_mangle]
pub static mut axisDefault: [Vec3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

#[no_mangle]
pub static mut colorBlack: Vec4 = [0.0, 0.0, 0.0, 1.0];
#[no_mangle]
pub static mut colorRed: Vec4 = [1.0, 0.0, 0.0, 1.0];
#[no_mangle]
pub static mut colorGreen: Vec4 = [0.0, 1.0, 0.0, 1.0];
#[no_mangle]
pub static mut colorBlue: Vec4 = [0.0, 0.0, 1.0, 1.0];
#[no_mangle]
pub static mut colorYellow: Vec4 = [1.0, 1.0, 0.0, 1.0];
#[no_mangle]
pub static mut colorMagenta: Vec4 = [1.0, 0.0, 1.0, 1.0];
#[no_mangle]
pub static mut colorCyan: Vec4 = [0.0, 1.0, 1.0, 1.0];
#[no_mangle]
pub static mut colorWhite: Vec4 = [1.0, 1.0, 1.0, 1.0];
#[no_mangle]
pub static mut colorLtGrey: Vec4 = [0.75, 0.75, 0.75, 1.0];
#[no_mangle]
pub static mut colorMdGrey: Vec4 = [0.5, 0.5, 0.5, 1.0];
#[no_mangle]
pub static mut colorDkGrey: Vec4 = [0.25, 0.25, 0.25, 1.0];

#[no_mangle]
pub static mut g_color_table: [Vec4; 8] = [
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
#[no_mangle]
pub static mut bytedirs: [Vec3; NUMVERTEXNORMALS] = [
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
pub fn dot(a: &Vec3, b: &Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
pub fn sub(a: &Vec3, b: &Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
pub fn cross(v1: &Vec3, v2: &Vec3) -> Vec3 {
    [v1[1] * v2[2] - v1[2] * v2[1], v1[2] * v2[0] - v1[0] * v2[2], v1[0] * v2[1] - v1[1] * v2[0]]
}
/// `sqrt` of a float, through double as the C's `sqrt()` call does
#[inline]
pub fn fsqrt(f: f32) -> f32 {
    (f as f64).sqrt() as f32
}

#[inline]
unsafe fn v3<'a>(p: *const f32) -> &'a Vec3 {
    &*(p as *const Vec3)
}
#[inline]
unsafe fn v3m<'a>(p: *mut f32) -> &'a mut Vec3 {
    &mut *(p as *mut Vec3)
}

// ---- q_math.c --------------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn Q_rand(seed: *mut c_int) -> c_int {
    *seed = 69069i32.wrapping_mul(*seed).wrapping_add(1);
    *seed
}

#[no_mangle]
pub unsafe extern "C" fn Q_random(seed: *mut c_int) -> f32 {
    (Q_rand(seed) & 0xffff) as f32 / 0x10000 as f32
}

#[no_mangle]
pub unsafe extern "C" fn Q_crandom(seed: *mut c_int) -> f32 {
    (2.0 * (Q_random(seed) as f64 - 0.5)) as f32
}

#[no_mangle]
pub extern "C" fn ClampChar(i: c_int) -> i8 {
    if i < -128 {
        return -128;
    }
    if i > 127 {
        return 127;
    }
    i as i8
}

#[no_mangle]
pub extern "C" fn ClampShort(i: c_int) -> i16 {
    if i < -32768 {
        return -32768;
    }
    if i > 0x7fff {
        return 0x7fff;
    }
    i as i16
}

/// this isn't a real cheap function to call!
#[no_mangle]
pub unsafe extern "C" fn DirToByte(dir: *mut f32) -> c_int {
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

#[no_mangle]
pub unsafe extern "C" fn ByteToDir(b: c_int, dir: *mut f32) {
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

/// The C leaves the fourth byte uninitialised; here it is 0.
#[no_mangle]
pub extern "C" fn ColorBytes3(r: f32, g: f32, b: f32) -> u32 {
    u32::from_le_bytes([byte_of(r * 255.0), byte_of(g * 255.0), byte_of(b * 255.0), 0])
}

#[no_mangle]
pub extern "C" fn ColorBytes4(r: f32, g: f32, b: f32, a: f32) -> u32 {
    u32::from_le_bytes([byte_of(r * 255.0), byte_of(g * 255.0), byte_of(b * 255.0), byte_of(a * 255.0)])
}

#[no_mangle]
pub unsafe extern "C" fn NormalizeColor(in_: *const f32, out: *mut f32) -> f32 {
    let i = *v3(in_);
    let mut max = i[0];
    if i[1] > max {
        max = i[1];
    }
    if i[2] > max {
        max = i[2];
    }
    let out = v3m(out);
    if max == 0.0 {
        *out = [0.0; 3];
    } else {
        out[0] = i[0] / max;
        out[1] = i[1] / max;
        out[2] = i[2] / max;
    }
    max
}

/// Returns false if the triangle is degenerate. The normal will point out
/// of the clock for clockwise ordered points
#[no_mangle]
pub unsafe extern "C" fn PlaneFromPoints(plane: *mut f32, a: *const f32, b: *const f32, c: *const f32) -> c_int {
    let (a, b, c) = (*v3(a), *v3(b), *v3(c));
    let d1 = sub(&b, &a);
    let d2 = sub(&c, &a);
    *v3m(plane) = cross(&d2, &d1);
    if VectorNormalize(plane) == 0.0 {
        return 0;
    }
    *plane.add(3) = dot(&a, v3(plane));
    1
}

/// This is not implemented very well...
#[no_mangle]
pub unsafe extern "C" fn RotatePointAroundVector(dst: *mut f32, dir: *const f32, point: *const f32, degrees: f32) {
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

    // DEG2RAD: ( (a) * M_PI ) / 180.0F, in double
    let rad = ((degrees as f64 * M_PI) / 180.0f32 as f64) as f32;
    zrot[0][0] = (rad as f64).cos() as f32;
    zrot[0][1] = (rad as f64).sin() as f32;
    zrot[1][0] = -(rad as f64).sin() as f32;
    zrot[1][1] = (rad as f64).cos() as f32;

    MatrixMultiply(m.as_mut_ptr(), zrot.as_mut_ptr(), tmpmat.as_mut_ptr());
    MatrixMultiply(tmpmat.as_mut_ptr(), im.as_mut_ptr(), rot.as_mut_ptr());

    // through the pointers, as the C, should dst alias point
    for i in 0..3 {
        *dst.add(i) = rot[i][0] * *point + rot[i][1] * *point.add(1) + rot[i][2] * *point.add(2);
    }
}

#[no_mangle]
pub unsafe extern "C" fn RotateAroundDirection(axis: *mut Vec3, yaw: f32) {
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

#[no_mangle]
pub unsafe extern "C" fn vectoangles(value1: *const f32, angles: *mut f32) {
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

#[no_mangle]
pub unsafe extern "C" fn AnglesToAxis(angles: *const f32, axis: *mut Vec3) {
    let mut right = [0.0f32; 3];
    // angle vectors returns "right" instead of "y axis"
    AngleVectors(angles, (*axis).as_mut_ptr(), right.as_mut_ptr(), (*axis.add(2)).as_mut_ptr());
    *axis.add(1) = sub(&*addr_of!(vec3_origin), &right);
}

#[no_mangle]
pub unsafe extern "C" fn AxisClear(axis: *mut Vec3) {
    *axis = [1.0, 0.0, 0.0];
    *axis.add(1) = [0.0, 1.0, 0.0];
    *axis.add(2) = [0.0, 0.0, 1.0];
}

#[no_mangle]
pub unsafe extern "C" fn AxisCopy(in_: *const Vec3, out: *mut Vec3) {
    *out = *in_;
    *out.add(1) = *in_.add(1);
    *out.add(2) = *in_.add(2);
}

#[no_mangle]
pub unsafe extern "C" fn ProjectPointOnPlane(dst: *mut f32, p: *const f32, normal: *const f32) {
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
#[no_mangle]
pub unsafe extern "C" fn MakeNormalVectors(forward: *const f32, right: *mut f32, up: *mut f32) {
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

#[no_mangle]
pub unsafe extern "C" fn VectorRotate(in_: *const f32, matrix: *const Vec3, out: *mut f32) {
    // through the pointers, as the C, should out alias in
    for k in 0..3 {
        *out.add(k) = dot(v3(in_), &*matrix.add(k));
    }
}

#[no_mangle]
pub extern "C" fn Q_rsqrt(number: f32) -> f32 {
    let threehalfs = 1.5f32;
    let x2 = number * 0.5f32;
    let i = 0x5f3759dfi32.wrapping_sub((number.to_bits() as i32) >> 1);
    let mut y = f32::from_bits(i as u32);
    y = y * (threehalfs - (x2 * y * y)); // 1st iteration
    y
}

#[no_mangle]
pub extern "C" fn Q_fabs(f: f32) -> f32 {
    f32::from_bits(f.to_bits() & 0x7FFF_FFFF)
}

#[no_mangle]
pub extern "C" fn LerpAngle(from: f32, mut to: f32, frac: f32) -> f32 {
    if to - from > 180.0 {
        to -= 360.0;
    }
    if to - from < -180.0 {
        to += 360.0;
    }
    from + frac * (to - from)
}

/// Always returns a value from -180 to 180
#[no_mangle]
pub extern "C" fn AngleSubtract(a1: f32, a2: f32) -> f32 {
    let mut a = a1 - a2;
    while a > 180.0 {
        a -= 360.0;
    }
    while a < -180.0 {
        a += 360.0;
    }
    a
}

#[no_mangle]
pub unsafe extern "C" fn AnglesSubtract(v1: *const f32, v2: *const f32, v3_: *mut f32) {
    let (a, b) = (*v3(v1), *v3(v2));
    *v3m(v3_) = [AngleSubtract(a[0], b[0]), AngleSubtract(a[1], b[1]), AngleSubtract(a[2], b[2])];
}

#[no_mangle]
pub extern "C" fn AngleMod(a: f32) -> f32 {
    ((360.0 / 65536.0) * (c_dtoi(a as f64 * (65536.0 / 360.0)) & 65535) as f64) as f32
}

/// returns angle normalized to the range [0 <= angle < 360]
#[no_mangle]
pub extern "C" fn AngleNormalize360(angle: f32) -> f32 {
    ((360.0 / 65536.0) * (c_dtoi(angle as f64 * (65536.0 / 360.0)) & 65535) as f64) as f32
}

/// returns angle normalized to the range [-180 < angle <= 180]
#[no_mangle]
pub extern "C" fn AngleNormalize180(angle: f32) -> f32 {
    let mut angle = AngleNormalize360(angle);
    if angle as f64 > 180.0 {
        angle = (angle as f64 - 360.0) as f32;
    }
    angle
}

/// returns the normalized delta from angle1 to angle2
#[no_mangle]
pub extern "C" fn AngleDelta(angle1: f32, angle2: f32) -> f32 {
    AngleNormalize180(angle1 - angle2)
}

#[no_mangle]
pub unsafe extern "C" fn SetPlaneSignbits(out: *mut CPlane) {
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
#[no_mangle]
pub unsafe extern "C" fn BoxOnPlaneSide(emins: *const f32, emaxs: *const f32, p: *const CPlane) -> c_int {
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
        0 => (
            n[0] * emaxs[0] + n[1] * emaxs[1] + n[2] * emaxs[2],
            n[0] * emins[0] + n[1] * emins[1] + n[2] * emins[2],
        ),
        1 => (
            n[0] * emins[0] + n[1] * emaxs[1] + n[2] * emaxs[2],
            n[0] * emaxs[0] + n[1] * emins[1] + n[2] * emins[2],
        ),
        2 => (
            n[0] * emaxs[0] + n[1] * emins[1] + n[2] * emaxs[2],
            n[0] * emins[0] + n[1] * emaxs[1] + n[2] * emins[2],
        ),
        3 => (
            n[0] * emins[0] + n[1] * emins[1] + n[2] * emaxs[2],
            n[0] * emaxs[0] + n[1] * emaxs[1] + n[2] * emins[2],
        ),
        4 => (
            n[0] * emaxs[0] + n[1] * emaxs[1] + n[2] * emins[2],
            n[0] * emins[0] + n[1] * emins[1] + n[2] * emaxs[2],
        ),
        5 => (
            n[0] * emins[0] + n[1] * emaxs[1] + n[2] * emins[2],
            n[0] * emaxs[0] + n[1] * emins[1] + n[2] * emaxs[2],
        ),
        6 => (
            n[0] * emaxs[0] + n[1] * emins[1] + n[2] * emins[2],
            n[0] * emins[0] + n[1] * emaxs[1] + n[2] * emaxs[2],
        ),
        7 => (
            n[0] * emins[0] + n[1] * emins[1] + n[2] * emins[2],
            n[0] * emaxs[0] + n[1] * emaxs[1] + n[2] * emaxs[2],
        ),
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

#[no_mangle]
pub unsafe extern "C" fn RadiusFromBounds(mins: *const f32, maxs: *const f32) -> f32 {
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

#[no_mangle]
pub unsafe extern "C" fn ClearBounds(mins: *mut f32, maxs: *mut f32) {
    *v3m(mins) = [99999.0; 3];
    *v3m(maxs) = [-99999.0; 3];
}

#[no_mangle]
pub unsafe extern "C" fn AddPointToBounds(v: *const f32, mins: *mut f32, maxs: *mut f32) {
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

#[no_mangle]
pub unsafe extern "C" fn VectorNormalize(v: *mut f32) -> f32 {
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

#[no_mangle]
pub unsafe extern "C" fn VectorNormalize2(v: *const f32, out: *mut f32) -> f32 {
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

#[no_mangle]
pub unsafe extern "C" fn _VectorMA(veca: *const f32, scale: f32, vecb: *const f32, vecc: *mut f32) {
    let (a, b) = (*v3(veca), *v3(vecb));
    *v3m(vecc) = [a[0] + scale * b[0], a[1] + scale * b[1], a[2] + scale * b[2]];
}

#[no_mangle]
pub unsafe extern "C" fn _DotProduct(v1: *const f32, v2: *const f32) -> f32 {
    dot(v3(v1), v3(v2))
}

#[no_mangle]
pub unsafe extern "C" fn _VectorSubtract(veca: *const f32, vecb: *const f32, out: *mut f32) {
    *v3m(out) = sub(v3(veca), v3(vecb));
}

#[no_mangle]
pub unsafe extern "C" fn _VectorAdd(veca: *const f32, vecb: *const f32, out: *mut f32) {
    let (a, b) = (*v3(veca), *v3(vecb));
    *v3m(out) = [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
}

#[no_mangle]
pub unsafe extern "C" fn _VectorCopy(in_: *const f32, out: *mut f32) {
    *v3m(out) = *v3(in_);
}

#[no_mangle]
pub unsafe extern "C" fn _VectorScale(in_: *const f32, scale: f32, out: *mut f32) {
    let i = *v3(in_);
    *v3m(out) = [i[0] * scale, i[1] * scale, i[2] * scale];
}

#[no_mangle]
pub unsafe extern "C" fn Vector4Scale(in_: *const f32, scale: f32, out: *mut f32) {
    let i = *(in_ as *const Vec4);
    *(out as *mut Vec4) = [i[0] * scale, i[1] * scale, i[2] * scale, i[3] * scale];
}

#[no_mangle]
pub extern "C" fn Q_log2(mut val: c_int) -> c_int {
    let mut answer = 0;
    loop {
        val >>= 1;
        if val == 0 {
            break;
        }
        answer += 1;
    }
    answer
}

#[no_mangle]
pub unsafe extern "C" fn MatrixMultiply(in1: *const [f32; 3], in2: *const [f32; 3], out: *mut [f32; 3]) {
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

#[no_mangle]
pub unsafe extern "C" fn AngleVectors(angles: *const f32, forward: *mut f32, right: *mut f32, up: *mut f32) {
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

    if !forward.is_null() {
        *v3m(forward) = [cp * cy, cp * sy, -sp];
    }
    if !right.is_null() {
        *v3m(right) = [
            -1.0 * sr * sp * cy + -1.0 * cr * -sy,
            -1.0 * sr * sp * sy + -1.0 * cr * cy,
            -1.0 * sr * cp,
        ];
    }
    if !up.is_null() {
        *v3m(up) = [cr * sp * cy + -sr * -sy, cr * sp * sy + -sr * cy, cr * cp];
    }
}

/// assumes "src" is normalized
#[no_mangle]
pub unsafe extern "C" fn PerpendicularVector(dst: *mut f32, src: *const f32) {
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
#[no_mangle]
pub extern "C" fn Q_acos(c: f32) -> f32 {
    let angle = (c as f64).acos() as f32;
    if angle as f64 > M_PI {
        return M_PI as f32;
    }
    if (angle as f64) < -M_PI {
        return M_PI as f32;
    }
    angle
}
