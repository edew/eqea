//! Pinned `libm`: `sin`, `cos`, `tan`, `atan2`, `acos`, `pow` and `hypot` in
//! safe, std-only Rust, so the engine's results are identical on every machine
//! instead of following whatever the system libm does.
//!
//! Ported from musl libm (`src/math/`), itself FreeBSD msun (Sun Microsystems'
//! fdlibm, "permission to use, copy, modify, and distribute this software is
//! freely granted"; musl is MIT), by way of the Rust `libm` crate's translation:
//! `__sin`/`__cos`/`__tan`, `__rem_pio2` with `__rem_pio2_large` (the 2/pi
//! table, so huge arguments reduce exactly), `atan`, `atan2`, `e_acos`, the
//! msun `e_pow` and `hypot`. Only `+ - * /`, comparisons, `sqrt` and `floor`
//! (both exact) and bit moves through `to_bits`/`from_bits` are used: never
//! std's transcendental functions, and never `mul_add`, so no FMA and no
//! platform libm is reached. Results are within about 1 ulp of glibc's.

fn hi(x: f64) -> u32 {
    (x.to_bits() >> 32) as u32
}
fn lo(x: f64) -> u32 {
    x.to_bits() as u32
}
fn with_hi(x: f64, h: u32) -> f64 {
    f64::from_bits((x.to_bits() & 0xffff_ffff) | (h as u64) << 32)
}
fn zero_lo(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & 0xffff_ffff_0000_0000)
}
/// x * 2^n, exact unless the result is subnormal.
fn scalbn(mut y: f64, mut n: i32) -> f64 {
    let big = f64::from_bits(0x7fe0_0000_0000_0000); // 2^1023
    let small = f64::from_bits(0x0010_0000_0000_0000) * f64::from_bits(0x4340_0000_0000_0000); // 2^-1022 * 2^53
    if n > 1023 {
        y *= big;
        n -= 1023;
        if n > 1023 {
            y *= big;
            n -= 1023;
            n = n.min(1023);
        }
    } else if n < -1022 {
        y *= small;
        n += 1022 - 53;
        if n < -1022 {
            y *= small;
            n += 1022 - 53;
            n = n.max(-1022);
        }
    }
    y * f64::from_bits(((0x3ff + n) as u64) << 52)
}

const IPIO2: [i32; 66] = [
    0xA2F983, 0x6E4E44, 0x1529FC, 0x2757D1, 0xF534DD, 0xC0DB62, 0x95993C, 0x439041, 0xFE5163,
    0xABDEBB, 0xC561B7, 0x246E3A, 0x424DD2, 0xE00649, 0x2EEA09, 0xD1921C, 0xFE1DEB, 0x1CB129,
    0xA73EE8, 0x8235F5, 0x2EBB44, 0x84E99C, 0x7026B4, 0x5F7E41, 0x3991D6, 0x398353, 0x39F49C,
    0x845F8B, 0xBDF928, 0x3B1FF8, 0x97FFDE, 0x05980F, 0xEF2F11, 0x8B5A0A, 0x6D1F6D, 0x367ECF,
    0x27CB09, 0xB74F46, 0x3F669E, 0x5FEA2D, 0x7527BA, 0xC7EBE5, 0xF17B3D, 0x0739F7, 0x8A5292,
    0xEA6BFB, 0x5FB11F, 0x8D5D08, 0x560330, 0x46FC7B, 0x6BABF0, 0xCFBC20, 0x9AF436, 0x1DA9E3,
    0x91615E, 0xE61B08, 0x659985, 0x5F14A0, 0x68408D, 0xFFD880, 0x4D7327, 0x310606, 0x1556CA,
    0x73A8C9, 0x60E27B, 0xC08C6B,
];

/// pi/2 in 24-bit pieces.
const PIO2: [f64; 8] = [
    1.57079625129699707031e+00,
    7.54978941586159635335e-08,
    5.39030252995776476554e-15,
    3.28200341580791294123e-22,
    1.27065575308067607349e-29,
    1.22933308981111328932e-36,
    2.73370053816464559624e-44,
    2.16741683877804819444e-51,
];

/// `__kernel_rem_pio2` at double precision (`prec` 1, `jk` 4): reduce
/// `x[..] * 2^e0` modulo pi/2 into `y[0] + y[1]`, returning the quadrant mod 8.
fn rem_pio2_large(x: &[f64], y: &mut [f64; 2], e0: i32) -> i32 {
    let x1p24 = f64::from_bits(0x4170000000000000);
    let x1p_24 = f64::from_bits(0x3e70000000000000);
    let jk = 4usize;
    let jx = x.len() - 1;
    let jv = ((e0 - 3) / 24).max(0);
    let mut q0 = e0 - 24 * (jv + 1);
    let jv = jv as usize;
    let mut f = [0f64; 20];
    let mut q = [0f64; 20];
    let mut iq = [0i32; 20];
    let mut fq = [0f64; 20];
    let mut j = jv as i32 - jx as i32;
    for fi in f.iter_mut().take(jx + jk + 1) {
        *fi = if j < 0 { 0. } else { IPIO2[j as usize] as f64 };
        j += 1;
    }
    for i in 0..=jk {
        q[i] = (0..=jx).fold(0f64, |fw, j| fw + x[j] * f[jx + i - j]);
    }
    let mut jz = jk;
    let (mut z, mut n, mut ih);
    loop {
        // distill q[] into iq[] reversingly
        z = q[jz];
        for (i, j) in (1..=jz).rev().enumerate() {
            let fw = (x1p_24 * z) as i32 as f64;
            iq[i] = (z - x1p24 * fw) as i32;
            z = q[j - 1] + fw;
        }
        z = scalbn(z, q0);
        z -= 8.0 * (z * 0.125).floor();
        n = z as i32;
        z -= n as f64;
        ih = 0;
        if q0 > 0 {
            let i = iq[jz - 1] >> (24 - q0);
            n += i;
            iq[jz - 1] -= i << (24 - q0);
            ih = iq[jz - 1] >> (23 - q0);
        } else if q0 == 0 {
            ih = iq[jz - 1] >> 23;
        } else if z >= 0.5 {
            ih = 2;
        }
        if ih > 0 {
            n += 1;
            let mut carry = 0;
            for v in iq.iter_mut().take(jz) {
                if carry == 0 {
                    if *v != 0 {
                        carry = 1;
                        *v = 0x1000000 - *v;
                    }
                } else {
                    *v = 0xffffff - *v;
                }
            }
            match q0 {
                1 => iq[jz - 1] &= 0x7fffff,
                2 => iq[jz - 1] &= 0x3fffff,
                _ => {}
            }
            if ih == 2 {
                z = 1. - z;
                if carry != 0 {
                    z -= scalbn(1., q0);
                }
            }
        }
        // recompute with more terms if the result is all cancellation
        if z == 0. && iq[jk..jz].iter().all(|&v| v == 0) {
            let mut k = 1;
            while iq[jk - k] == 0 {
                k += 1;
            }
            for i in jz + 1..=jz + k {
                f[jx + i] = IPIO2[jv + i] as f64;
                q[i] = (0..=jx).fold(0f64, |fw, j| fw + x[j] * f[jx + i - j]);
            }
            jz += k;
            continue;
        }
        break;
    }
    // chop off zero terms, or break z into 24-bit pieces
    if z == 0. {
        jz -= 1;
        q0 -= 24;
        while iq[jz] == 0 {
            jz -= 1;
            q0 -= 24;
        }
    } else {
        z = scalbn(z, -q0);
        if z >= x1p24 {
            let fw = (x1p_24 * z) as i32 as f64;
            iq[jz] = (z - x1p24 * fw) as i32;
            jz += 1;
            q0 += 24;
            iq[jz] = fw as i32;
        } else {
            iq[jz] = z as i32;
        }
    }
    let mut fw = scalbn(1., q0);
    for i in (0..=jz).rev() {
        q[i] = fw * iq[i] as f64;
        fw *= x1p_24;
    }
    for i in (0..=jz).rev() {
        let mut fw = 0f64;
        let mut k = 0;
        while k <= jk && k <= jz - i {
            fw += PIO2[k] * q[i + k];
            k += 1;
        }
        fq[jz - i] = fw;
    }
    let sum = (0..=jz).rev().fold(0f64, |fw, i| fw + fq[i]);
    let tail = (1..=jz).fold(fq[0] - sum, |fw, i| fw + fq[i]);
    if ih == 0 {
        *y = [sum, tail];
    } else {
        *y = [-sum, -tail];
    }
    n & 7
}

/// `__rem_pio2`: x = n*pi/2 + y0 + y1 with |y0| <= pi/4 (caller handles small x).
fn rem_pio2(x: f64) -> (i32, f64, f64) {
    const TO_INT: f64 = 1.5 / 2.2204460492503131e-16;
    const INV_PIO2: f64 = 6.36619772367581382433e-01;
    const PIO2_1: f64 = 1.57079632673412561417e+00;
    const PIO2_1T: f64 = 6.07710050650619224932e-11;
    const PIO2_2: f64 = 6.07710050630396597660e-11;
    const PIO2_2T: f64 = 2.02226624879595063154e-21;
    const PIO2_3: f64 = 2.02226624871116645580e-21;
    const PIO2_3T: f64 = 8.47842766036889956997e-32;
    let x1p24 = f64::from_bits(0x4170000000000000);
    let neg = x.is_sign_negative();
    let ix = hi(x) & 0x7fffffff;

    let medium = |x: f64| {
        let f_n = (x * INV_PIO2 + TO_INT) - TO_INT; // rint(x/(pi/2))
        let n = f_n as i32;
        let mut r = x - f_n * PIO2_1;
        let mut w = f_n * PIO2_1T;
        let mut y0 = r - w;
        let ex = (ix >> 20) as i32;
        if ex - ((y0.to_bits() >> 52) as i32 & 0x7ff) > 16 {
            let t = r;
            w = f_n * PIO2_2;
            r = t - w;
            w = f_n * PIO2_2T - ((t - r) - w);
            y0 = r - w;
            if ex - ((y0.to_bits() >> 52) as i32 & 0x7ff) > 49 {
                let t = r;
                w = f_n * PIO2_3;
                r = t - w;
                w = f_n * PIO2_3T - ((t - r) - w);
                y0 = r - w;
            }
        }
        (n, y0, (r - y0) - w)
    };
    // |x| up to 9pi/4 and not near a multiple of pi/2: x -/+ k*(pi/2)
    let small = |k: i32| {
        let (a, b) = (k as f64 * PIO2_1, k as f64 * PIO2_1T);
        if !neg {
            let z = x - a;
            let y0 = z - b;
            (k, y0, (z - y0) - b)
        } else {
            let z = x + a;
            let y0 = z + b;
            (-k, y0, (z - y0) + b)
        }
    };
    if ix <= 0x400f6a7a {
        if ix & 0xfffff == 0x921fb {
            return medium(x);
        }
        return small(if ix <= 0x4002d97c { 1 } else { 2 });
    }
    if ix <= 0x401c463b {
        if ix == 0x4012d97c || ix == 0x401921fb {
            return medium(x);
        }
        return small(if ix <= 0x4015fdbc { 3 } else { 4 });
    }
    if ix < 0x413921fb {
        return medium(x);
    }
    if ix >= 0x7ff00000 {
        let y = x - x;
        return (0, y, y);
    }
    // z = |x| * 2^(23 - ilogb(x)), split into three 24-bit integers
    let mut z = f64::from_bits((x.to_bits() & 0x000f_ffff_ffff_ffff) | (0x3ff + 23) << 52);
    let mut tx = [0.0; 3];
    for t in tx.iter_mut().take(2) {
        *t = z as i32 as f64;
        z = (z - *t) * x1p24;
    }
    tx[2] = z;
    let mut i = 2;
    while i != 0 && tx[i] == 0.0 {
        i -= 1;
    }
    let mut ty = [0.0; 2];
    let n = rem_pio2_large(&tx[..=i], &mut ty, (ix >> 20) as i32 - (0x3ff + 23));
    if neg { (-n, -ty[0], -ty[1]) } else { (n, ty[0], ty[1]) }
}

fn k_sin(x: f64, y: f64, iy: bool) -> f64 {
    const S1: f64 = -1.66666666666666324348e-01;
    const S2: f64 = 8.33333333332248946124e-03;
    const S3: f64 = -1.98412698298579493134e-04;
    const S4: f64 = 2.75573137070700676789e-06;
    const S5: f64 = -2.50507602534068634195e-08;
    const S6: f64 = 1.58969099521155010221e-10;
    let z = x * x;
    let w = z * z;
    let r = S2 + z * (S3 + z * S4) + z * w * (S5 + z * S6);
    let v = z * x;
    if !iy {
        x + v * (S1 + z * r)
    } else {
        x - ((z * (0.5 * y - v * r) - y) - v * S1)
    }
}

fn k_cos(x: f64, y: f64) -> f64 {
    const C1: f64 = 4.16666666666666019037e-02;
    const C2: f64 = -1.38888888888741095749e-03;
    const C3: f64 = 2.48015872894767294178e-05;
    const C4: f64 = -2.75573143513906633035e-07;
    const C5: f64 = 2.08757232129817482790e-09;
    const C6: f64 = -1.13596475577881948265e-11;
    let z = x * x;
    let w = z * z;
    let r = z * (C1 + z * (C2 + z * C3)) + w * w * (C4 + z * (C5 + z * C6));
    let hz = 0.5 * z;
    let w = 1.0 - hz;
    w + (((1.0 - w) - hz) + (z * r - x * y))
}

fn k_tan(mut x: f64, mut y: f64, odd: i32) -> f64 {
    const T: [f64; 13] = [
        3.33333333333334091986e-01,
        1.33333333333201242699e-01,
        5.39682539762260521377e-02,
        2.18694882948595424599e-02,
        8.86323982359930005737e-03,
        3.59207910759131235356e-03,
        1.45620945432529025516e-03,
        5.88041240820264096874e-04,
        2.46463134818469906812e-04,
        7.81794442939557092300e-05,
        7.14072491382608190305e-05,
        -1.85586374855275456654e-05,
        2.59073051863633712884e-05,
    ];
    const PIO4: f64 = 7.85398163397448278999e-01;
    const PIO4_LO: f64 = 3.06161699786838301793e-17;
    let hx = hi(x);
    let big = (hx & 0x7fffffff) >= 0x3FE59428; // |x| >= 0.6744
    let sign = hx >> 31 != 0;
    if big {
        if sign {
            x = -x;
            y = -y;
        }
        x = (PIO4 - x) + (PIO4_LO - y);
        y = 0.0;
    }
    let z = x * x;
    let w = z * z;
    let r = T[1] + w * (T[3] + w * (T[5] + w * (T[7] + w * (T[9] + w * T[11]))));
    let v = z * (T[2] + w * (T[4] + w * (T[6] + w * (T[8] + w * (T[10] + w * T[12])))));
    let s = z * x;
    let r = y + z * (s * (r + v) + y) + s * T[0];
    let w = x + r;
    if big {
        let s = 1.0 - 2.0 * odd as f64;
        let v = s - 2.0 * (x + (r - w * w / (w + s)));
        return if sign { -v } else { v };
    }
    if odd == 0 {
        return w;
    }
    // -1/(x+r) has up to 2ulp error, so compute it accurately
    let w0 = zero_lo(w);
    let v = r - (w0 - x);
    let a = -1.0 / w;
    let a0 = zero_lo(a);
    a0 + a * (1.0 + a0 * w0 + a0 * v)
}

pub fn sin(x: f64) -> f64 {
    let ix = hi(x) & 0x7fffffff;
    if ix <= 0x3fe921fb {
        if ix < 0x3e500000 {
            return x;
        }
        return k_sin(x, 0.0, false);
    }
    if ix >= 0x7ff00000 {
        return x - x;
    }
    let (n, y0, y1) = rem_pio2(x);
    match n & 3 {
        0 => k_sin(y0, y1, true),
        1 => k_cos(y0, y1),
        2 => -k_sin(y0, y1, true),
        _ => -k_cos(y0, y1),
    }
}

pub fn cos(x: f64) -> f64 {
    let ix = hi(x) & 0x7fffffff;
    if ix <= 0x3fe921fb {
        if ix < 0x3e46a09e && x as i32 == 0 {
            return 1.0;
        }
        return k_cos(x, 0.0);
    }
    if ix >= 0x7ff00000 {
        return x - x;
    }
    let (n, y0, y1) = rem_pio2(x);
    match n & 3 {
        0 => k_cos(y0, y1),
        1 => -k_sin(y0, y1, true),
        2 => -k_cos(y0, y1),
        _ => k_sin(y0, y1, true),
    }
}

pub fn tan(x: f64) -> f64 {
    let ix = hi(x) & 0x7fffffff;
    if ix <= 0x3fe921fb {
        if ix < 0x3e400000 {
            return x;
        }
        return k_tan(x, 0.0, 0);
    }
    if ix >= 0x7ff00000 {
        return x - x;
    }
    let (n, y0, y1) = rem_pio2(x);
    k_tan(y0, y1, n & 1)
}

fn atan(mut x: f64) -> f64 {
    const ATANHI: [f64; 4] = [
        4.63647609000806093515e-01,
        7.85398163397448278999e-01,
        9.82793723247329054082e-01,
        1.57079632679489655800e+00,
    ];
    const ATANLO: [f64; 4] = [
        2.26987774529616870924e-17,
        3.06161699786838301793e-17,
        1.39033110312309984516e-17,
        6.12323399573676603587e-17,
    ];
    const AT: [f64; 11] = [
        3.33333333333329318027e-01,
        -1.99999999998764832476e-01,
        1.42857142725034663711e-01,
        -1.11111104054623557880e-01,
        9.09088713343650656196e-02,
        -7.69187620504482999495e-02,
        6.66107313738753120669e-02,
        -5.83357013379057348645e-02,
        4.97687799461593236017e-02,
        -3.65315727442169155270e-02,
        1.62858201153657823623e-02,
    ];
    let sign = x.is_sign_negative();
    let ix = hi(x) & 0x7fffffff;
    if ix >= 0x44100000 {
        if x.is_nan() {
            return x;
        }
        let z = ATANHI[3] + f64::from_bits(0x0380_0000_0000_0000);
        return if sign { -z } else { z };
    }
    let id = if ix < 0x3fdc0000 {
        if ix < 0x3e400000 {
            return x;
        }
        None
    } else {
        x = x.abs();
        Some(if ix < 0x3ff30000 {
            if ix < 0x3fe60000 {
                x = (2. * x - 1.) / (2. + x);
                0
            } else {
                x = (x - 1.) / (x + 1.);
                1
            }
        } else if ix < 0x40038000 {
            x = (x - 1.5) / (1. + 1.5 * x);
            2
        } else {
            x = -1. / x;
            3
        })
    };
    let z = x * x;
    let w = z * z;
    let s1 = z * (AT[0] + w * (AT[2] + w * (AT[4] + w * (AT[6] + w * (AT[8] + w * AT[10])))));
    let s2 = w * (AT[1] + w * (AT[3] + w * (AT[5] + w * (AT[7] + w * AT[9]))));
    let Some(id) = id else {
        return x - x * (s1 + s2);
    };
    let z = ATANHI[id] - (x * (s1 + s2) - ATANLO[id] - x);
    if sign { -z } else { z }
}

pub fn atan2(y: f64, x: f64) -> f64 {
    const PI: f64 = 3.1415926535897931160E+00;
    const PI_LO: f64 = 1.2246467991473531772E-16;
    if x.is_nan() || y.is_nan() {
        return x + y;
    }
    let (mut ix, lx) = (hi(x), lo(x));
    let (mut iy, ly) = (hi(y), lo(y));
    if (ix.wrapping_sub(0x3ff00000) | lx) == 0 {
        return atan(y);
    }
    let m = ((iy >> 31) & 1) | ((ix >> 30) & 2); // 2*sign(x)+sign(y)
    ix &= 0x7fffffff;
    iy &= 0x7fffffff;
    if (iy | ly) == 0 {
        return match m {
            0 | 1 => y,
            2 => PI,
            _ => -PI,
        };
    }
    if (ix | lx) == 0 {
        return if m & 1 != 0 { -PI / 2.0 } else { PI / 2.0 };
    }
    if ix == 0x7ff00000 {
        return if iy == 0x7ff00000 {
            match m {
                0 => PI / 4.0,
                1 => -PI / 4.0,
                2 => 3.0 * PI / 4.0,
                _ => -3.0 * PI / 4.0,
            }
        } else {
            match m {
                0 => 0.0,
                1 => -0.0,
                2 => PI,
                _ => -PI,
            }
        };
    }
    if ix.wrapping_add(64 << 20) < iy || iy == 0x7ff00000 {
        return if m & 1 != 0 { -PI / 2.0 } else { PI / 2.0 };
    }
    let z = if (m & 2 != 0) && iy.wrapping_add(64 << 20) < ix {
        0.0
    } else {
        atan((y / x).abs())
    };
    match m {
        0 => z,
        1 => -z,
        2 => PI - (z - PI_LO),
        _ => (z - PI_LO) - PI,
    }
}

pub fn acos(x: f64) -> f64 {
    const PIO2_HI: f64 = 1.57079632679489655800e+00;
    const PIO2_LO: f64 = 6.12323399573676603587e-17;
    const PS: [f64; 6] = [
        1.66666666666666657415e-01,
        -3.25565818622400915405e-01,
        2.01212532134862925881e-01,
        -4.00555345006794114027e-02,
        7.91534994289814532176e-04,
        3.47933107596021167570e-05,
    ];
    const QS: [f64; 4] = [
        -2.40339491173441421878e+00,
        2.02094576023350569471e+00,
        -6.88283971605453293030e-01,
        7.70381505559019352791e-02,
    ];
    let r = |z: f64| {
        let p = z * (PS[0] + z * (PS[1] + z * (PS[2] + z * (PS[3] + z * (PS[4] + z * PS[5])))));
        let q = 1.0 + z * (QS[0] + z * (QS[1] + z * (QS[2] + z * QS[3])));
        p / q
    };
    let x1p_120 = f64::from_bits(0x3870000000000000);
    let hx = hi(x);
    let ix = hx & 0x7fffffff;
    if ix >= 0x3ff00000 {
        if (ix - 0x3ff00000) | lo(x) == 0 {
            return if hx >> 31 != 0 { 2. * PIO2_HI + x1p_120 } else { 0. };
        }
        return 0. / (x - x);
    }
    if ix < 0x3fe00000 {
        if ix <= 0x3c600000 {
            return PIO2_HI + x1p_120;
        }
        return PIO2_HI - (x - (PIO2_LO - x * r(x * x)));
    }
    if hx >> 31 != 0 {
        let z = (1.0 + x) * 0.5;
        let s = z.sqrt();
        let w = r(z) * s - PIO2_LO;
        return 2. * (PIO2_HI - (s + w));
    }
    let z = (1.0 - x) * 0.5;
    let s = z.sqrt();
    let df = zero_lo(s);
    let c = (z - df * df) / (s + df);
    let w = r(z) * s + c;
    2. * (df + w)
}

pub fn hypot(x: f64, y: f64) -> f64 {
    const SPLIT: f64 = 134217728. + 1.;
    let sq = |x: f64| {
        let xc = x * SPLIT;
        let xh = x - xc + xc;
        let xl = x - xh;
        let hi = x * x;
        (hi, xh * xh - hi + 2. * xh * xl + xl * xl)
    };
    let x1p700 = f64::from_bits(0x6bb0000000000000);
    let x1p_700 = f64::from_bits(0x1430000000000000);
    let (mut uxi, mut uyi) = (x.to_bits() & !(1 << 63), y.to_bits() & !(1 << 63));
    if uxi < uyi {
        std::mem::swap(&mut uxi, &mut uyi);
    }
    let (ex, ey) = ((uxi >> 52) as i64, (uyi >> 52) as i64);
    let (mut x, mut y) = (f64::from_bits(uxi), f64::from_bits(uyi));
    if ey == 0x7ff {
        return y; // hypot(inf, nan) == inf
    }
    if ex == 0x7ff || uyi == 0 {
        return x;
    }
    if ex - ey > 64 {
        return x + y;
    }
    let mut z = 1.;
    if ex > 0x3ff + 510 {
        z = x1p700;
        x *= x1p_700;
        y *= x1p_700;
    } else if ey < 0x3ff - 450 {
        z = x1p_700;
        x *= x1p700;
        y *= x1p700;
    }
    let ((hx, lx), (hy, ly)) = (sq(x), sq(y));
    z * (ly + lx + hy + hx).sqrt()
}

pub fn pow(x: f64, y: f64) -> f64 {
    const BP: [f64; 2] = [1.0, 1.5];
    const DP_H: [f64; 2] = [0.0, 5.84962487220764160156e-01];
    const DP_L: [f64; 2] = [0.0, 1.35003920212974897128e-08];
    const TWO53: f64 = 9007199254740992.0;
    const HUGE: f64 = 1.0e300;
    const TINY: f64 = 1.0e-300;
    const L1: f64 = 5.99999999999994648725e-01;
    const L2: f64 = 4.28571428578550184252e-01;
    const L3: f64 = 3.33333329818377432918e-01;
    const L4: f64 = 2.72728123808534006489e-01;
    const L5: f64 = 2.30660745775561754067e-01;
    const L6: f64 = 2.06975017800338417784e-01;
    const P1: f64 = 1.66666666666666019037e-01;
    const P2: f64 = -2.77777777770155933842e-03;
    const P3: f64 = 6.61375632143793436117e-05;
    const P4: f64 = -1.65339022054652515390e-06;
    const P5: f64 = 4.13813679705723846039e-08;
    const LG2: f64 = 6.93147180559945286227e-01;
    const LG2_H: f64 = 6.93147182464599609375e-01;
    const LG2_L: f64 = -1.90465429995776804525e-09;
    const OVT: f64 = 8.0085662595372944372e-017;
    const CP: f64 = 9.61796693925975554329e-01;
    const CP_H: f64 = 9.61796700954437255859e-01;
    const CP_L: f64 = -7.02846165095275826516e-09;
    const IVLN2: f64 = 1.44269504088896338700e+00;
    const IVLN2_H: f64 = 1.44269502162933349609e+00;
    const IVLN2_L: f64 = 1.92596299112661746887e-08;

    let (hx, lx) = (hi(x) as i32, lo(x));
    let (hy, ly) = (hi(y) as i32, lo(y));
    let mut ix = hx & 0x7fffffff;
    let iy = hy & 0x7fffffff;

    if (iy as u32 | ly) == 0 {
        return 1.0; // x**0 = 1, even if x is NaN
    }
    if hx == 0x3ff00000 && lx == 0 {
        return 1.0; // 1**y = 1, even if y is NaN
    }
    if ix > 0x7ff00000 || (ix == 0x7ff00000 && lx != 0) || iy > 0x7ff00000 || (iy == 0x7ff00000 && ly != 0) {
        return x + y;
    }
    // yisint: 0 not an integer, 1 odd, 2 even (only needed when x < 0)
    let mut yisint = 0;
    if hx < 0 {
        if iy >= 0x43400000 {
            yisint = 2;
        } else if iy >= 0x3ff00000 {
            let k = (iy >> 20) - 0x3ff;
            if k > 20 {
                let j = (ly >> (52 - k)) as i32;
                if (j << (52 - k)) == ly as i32 {
                    yisint = 2 - (j & 1);
                }
            } else if ly == 0 {
                let j = iy >> (20 - k);
                if (j << (20 - k)) == iy {
                    yisint = 2 - (j & 1);
                }
            }
        }
    }
    if ly == 0 {
        if iy == 0x7ff00000 {
            // y is +-inf
            return if ((ix - 0x3ff00000) | lx as i32) == 0 {
                1.0
            } else if ix >= 0x3ff00000 {
                if hy >= 0 { y } else { 0.0 }
            } else if hy >= 0 {
                0.0
            } else {
                -y
            };
        }
        if iy == 0x3ff00000 {
            return if hy >= 0 { x } else { 1.0 / x };
        }
        if hy == 0x40000000 {
            return x * x;
        }
        if hy == 0x3fe00000 && hx >= 0 {
            return x.sqrt();
        }
    }
    let mut ax = x.abs();
    if lx == 0 && (ix == 0x7ff00000 || ix == 0 || ix == 0x3ff00000) {
        // x is +-0, +-inf, +-1
        let mut z = ax;
        if hy < 0 {
            z = 1.0 / z;
        }
        if hx < 0 {
            if ((ix - 0x3ff00000) | yisint) == 0 {
                z = (z - z) / (z - z); // (-1)**non-int is NaN
            } else if yisint == 1 {
                z = -z;
            }
        }
        return z;
    }
    let mut s = 1.0;
    if hx < 0 {
        if yisint == 0 {
            return (x - x) / (x - x); // (x<0)**(non-int) is NaN
        }
        if yisint == 1 {
            s = -1.0;
        }
    }
    let (t1, t2);
    if iy > 0x41e00000 {
        // |y| > 2**31
        if iy > 0x43f00000 {
            if ix <= 0x3fefffff {
                return if hy < 0 { HUGE * HUGE } else { TINY * TINY };
            }
            if ix >= 0x3ff00000 {
                return if hy > 0 { HUGE * HUGE } else { TINY * TINY };
            }
        }
        if ix < 0x3fefffff {
            return if hy < 0 { s * HUGE * HUGE } else { s * TINY * TINY };
        }
        if ix > 0x3ff00000 {
            return if hy > 0 { s * HUGE * HUGE } else { s * TINY * TINY };
        }
        // |1-x| <= 2**-20: log(x) by x-x^2/2+x^3/3-x^4/4
        let t = ax - 1.0;
        let w = (t * t) * (0.5 - t * (0.3333333333333333333333 - t * 0.25));
        let u = IVLN2_H * t;
        let v = t * IVLN2_L - w * IVLN2;
        t1 = zero_lo(u + v);
        t2 = v - (t1 - u);
    } else {
        let mut n = 0;
        if ix < 0x00100000 {
            ax *= TWO53; // subnormal x
            n -= 53;
            ix = hi(ax) as i32;
        }
        n += (ix >> 20) - 0x3ff;
        let j = ix & 0x000fffff;
        ix = j | 0x3ff00000;
        let k = if j <= 0x3988E {
            0
        } else if j < 0xBB67A {
            1
        } else {
            n += 1;
            ix -= 0x00100000;
            0
        };
        ax = with_hi(ax, ix as u32);
        // ss = s_h + s_l = (x-1)/(x+1) or (x-1.5)/(x+1.5)
        let u = ax - BP[k];
        let v = 1.0 / (ax + BP[k]);
        let ss = u * v;
        let s_h = zero_lo(ss);
        let t_h = with_hi(0.0, ((ix as u32 >> 1) | 0x20000000) + 0x00080000 + ((k as u32) << 18));
        let t_l = ax - (t_h - BP[k]);
        let s_l = v * ((u - s_h * t_h) - s_h * t_l);
        // log(ax)
        let s2 = ss * ss;
        let mut r = s2 * s2 * (L1 + s2 * (L2 + s2 * (L3 + s2 * (L4 + s2 * (L5 + s2 * L6)))));
        r += s_l * (s_h + ss);
        let s2 = s_h * s_h;
        let t_h = zero_lo(3.0 + s2 + r);
        let t_l = r - ((t_h - 3.0) - s2);
        let u = s_h * t_h;
        let v = s_l * t_h + t_l * ss;
        let p_h = zero_lo(u + v);
        let p_l = v - (p_h - u);
        let z_h = CP_H * p_h;
        let z_l = CP_L * p_h + p_l * CP + DP_L[k];
        let t = n as f64;
        t1 = zero_lo(((z_h + z_l) + DP_H[k]) + t);
        t2 = z_l - (((t1 - t) - DP_H[k]) - z_h);
    }
    // split y into y1+y2 and compute (y1+y2)*(t1+t2)
    let y1 = zero_lo(y);
    let p_l = (y - y1) * t1 + y * t2;
    let mut p_h = y1 * t1;
    let z = p_l + p_h;
    let j = hi(z) as i32;
    let i = lo(z) as i32;
    if j >= 0x40900000 {
        if ((j - 0x40900000) | i) != 0 || p_l + OVT > z - p_h {
            return s * HUGE * HUGE; // overflow
        }
    } else if (j & 0x7fffffff) >= 0x4090cc00
        && ((((j as u32) - 0xc090cc00) | (i as u32)) != 0 || p_l <= z - p_h)
    {
        return s * TINY * TINY; // underflow
    }
    // 2**(p_h+p_l)
    let i = j & 0x7fffffff;
    let mut k = (i >> 20) - 0x3ff;
    let mut n = 0;
    if i > 0x3fe00000 {
        n = j + (0x00100000 >> (k + 1));
        k = ((n & 0x7fffffff) >> 20) - 0x3ff;
        let t = with_hi(0.0, (n & !(0x000fffff >> k)) as u32);
        n = ((n & 0x000fffff) | 0x00100000) >> (20 - k);
        if j < 0 {
            n = -n;
        }
        p_h -= t;
    }
    let t = zero_lo(p_l + p_h);
    let u = t * LG2_H;
    let v = (p_l - (t - p_h)) * LG2 + t * LG2_L;
    let z = u + v;
    let w = v - (z - u);
    let t = z * z;
    let t1 = z - t * (P1 + t * (P2 + t * (P3 + t * (P4 + t * P5))));
    let r = (z * t1) / (t1 - 2.0) - (w + z * w);
    let z = 1.0 - (r - z);
    let j = hi(z) as i32 + (n << 20);
    s * if (j >> 20) <= 0 { scalbn(z, n) } else { with_hi(z, j as u32) }
}
