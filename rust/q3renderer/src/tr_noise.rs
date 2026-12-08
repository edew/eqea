//! tr_noise.c: the 4D value noise the shader deforms and waveforms use
//! (`noise` wave function, `deformVertexes normal`).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use crate::shared::*;

const NOISE_SIZE: usize = 256;
const NOISE_MASK: c_int = NOISE_SIZE as c_int - 1;

static mut s_noise_table: [f32; NOISE_SIZE] = [0.0; NOISE_SIZE];
static mut s_noise_perm: [c_int; NOISE_SIZE] = [0; NOISE_SIZE];

/// `VAL(a)`
#[inline]
unsafe fn VAL(a: c_int) -> c_int {
    s_noise_perm[(a & NOISE_MASK) as usize]
}

/// `INDEX(x, y, z, t)`
#[inline]
unsafe fn INDEX(x: c_int, y: c_int, z: c_int, t: c_int) -> c_int {
    VAL(x.wrapping_add(VAL(y.wrapping_add(VAL(z.wrapping_add(VAL(t)))))))
}

/// `LERP(a, b, w)`: `a * (1.0f - w) + b * w`
#[inline]
fn LERP(a: f32, b: f32, w: f32) -> f32 {
    a * (1.0f32 - w) + b * w
}

unsafe fn GetNoiseValue(x: c_int, y: c_int, z: c_int, t: c_int) -> f32 {
    let index = INDEX(x, y, z, t);

    s_noise_table[index as usize]
}

#[no_mangle]
pub unsafe extern "C" fn R_NoiseInit() {
    srand(1001);

    for i in 0..NOISE_SIZE {
        s_noise_table[i] = ((rand() as f32 / RAND_MAX as f32) as f64 * 2.0 - 1.0) as f32;
        s_noise_perm[i] = c_ftoi(rand() as f32 / RAND_MAX as f32 * 255.0) as u8 as c_int;
    }
}

#[no_mangle]
pub unsafe extern "C" fn R_NoiseGet4f(x: f32, y: f32, z: f32, t: f32) -> f32 {
    let mut front = [0f32; 4];
    let mut back = [0f32; 4];
    let mut value = [0f32; 2];

    let ix = c_dtoi((x as f64).floor());
    let fx = x - ix as f32;
    let iy = c_dtoi((y as f64).floor());
    let fy = y - iy as f32;
    let iz = c_dtoi((z as f64).floor());
    let fz = z - iz as f32;
    let it = c_dtoi((t as f64).floor());
    let ft = t - it as f32;

    for i in 0..2 {
        front[0] = GetNoiseValue(ix, iy, iz, it.wrapping_add(i));
        front[1] = GetNoiseValue(ix.wrapping_add(1), iy, iz, it.wrapping_add(i));
        front[2] = GetNoiseValue(ix, iy.wrapping_add(1), iz, it.wrapping_add(i));
        front[3] = GetNoiseValue(ix.wrapping_add(1), iy.wrapping_add(1), iz, it.wrapping_add(i));

        back[0] = GetNoiseValue(ix, iy, iz.wrapping_add(1), it.wrapping_add(i));
        back[1] = GetNoiseValue(ix.wrapping_add(1), iy, iz.wrapping_add(1), it.wrapping_add(i));
        back[2] = GetNoiseValue(ix, iy.wrapping_add(1), iz.wrapping_add(1), it.wrapping_add(i));
        back[3] = GetNoiseValue(ix.wrapping_add(1), iy.wrapping_add(1), iz.wrapping_add(1), it.wrapping_add(i));

        let fvalue = LERP(LERP(front[0], front[1], fx), LERP(front[2], front[3], fx), fy);
        let bvalue = LERP(LERP(back[0], back[1], fx), LERP(back[2], back[3], fx), fy);

        value[i as usize] = LERP(fvalue, bvalue, fz);
    }

    LERP(value[0], value[1], ft)
}
