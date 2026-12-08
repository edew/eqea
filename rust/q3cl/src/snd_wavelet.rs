//! snd_wavelet.c: the Daubechies-4 wavelet and mu-law sound encodings.
//!
//! Ported line for line. The wavelet's C0..C3 are double constants: each
//! sum is computed in double and stored to float, as the C does.
//!
//! Found in the C (bounds the port stops at):
//! - wt1 never ends for n < 4: inverseStartLength is n/4 = 0 and nn<<=1
//!   (or nn>>=1) stays at 0. encodeWavelet makes every chunk at least 4
//!   samples, so only a chunk with size 0..3 reaching decodeWavelet hangs
//!   the C; the port's wt1 returns at once for n < 4 (the C's daub4 does
//!   nothing for n < 4, so this is the C's result without the hang).
//! - encodeWavelet pads a last chunk of fewer than 4 samples to 4 by
//!   reading past the end of the caller's samples. The port reads the
//!   same (the callers' buffers are larger), as the C.
//! - daub4 is Numerical Recipes' routine for power-of-two lengths. For an
//!   odd n the forward pass writes wksp[1..n-1] and the inverse pass
//!   wksp[1..n-1] too, but both copy wksp[1..n] back: a[n] gets an
//!   element of the uninitialized stack array (in practice whatever the
//!   previous daub4 call left there). wt1 reaches odd lengths for any
//!   chunk size that is not a multiple of 8 (it runs n, n/2, n/4). The
//!   port's wksp starts zeroed, so that element is 0.0; the results agree
//!   with the C for every length that is a multiple of 8 (the tests use
//!   those). The engine never makes wavelet sounds (S_RegisterSound
//!   forces `compressed` to false), so this only matters to the coder.
//! - decodeWavelet stores floats outside the short range into a short:
//!   x86 truncates to int and keeps the low 16 bits, which the port does.
//! - decodeWavelet and decodeMuLaw take chunk->size from the chunk and read
//!   that many bytes of sndChunk, which holds 2048 (SND_CHUNK_SIZE*2, the
//!   most the encoders store); decodeWavelet's wksp holds 4097 floats and
//!   a negative size becomes a huge unsigned length in wt1. The port clamps
//!   the size to 0..2048.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_long, c_ulong};

use crate::shared::*;

const C0: f64 = 0.4829629131445341;
const C1: f64 = 0.8365163037378079;
const C2: f64 = 0.2241438680420134;
const C3: f64 = -0.1294095225512604;

/// Numerical Recipes' daub4 on b[0..n]: `a` is b-1 so a[1] = b[0]
#[no_mangle]
pub unsafe extern "C" fn daub4(b: *mut f32, n: c_ulong, isign: c_int) {
    let mut wksp = [0f32; 4097];
    let a = |k: c_ulong| -> f64 { *b.add(k as usize - 1) as f64 };

    if n < 4 {
        return;
    }

    let nh: c_ulong = n >> 1;
    let nh1: c_ulong = nh + 1;
    let mut i: c_ulong;
    let mut j: c_ulong;
    if isign >= 0 {
        i = 1;
        j = 1;
        while j <= n - 3 {
            wksp[i as usize] = (C0 * a(j) + C1 * a(j + 1) + C2 * a(j + 2) + C3 * a(j + 3)) as f32;
            wksp[(i + nh) as usize] = (C3 * a(j) - C2 * a(j + 1) + C1 * a(j + 2) - C0 * a(j + 3)) as f32;
            j += 2;
            i += 1;
        }
        wksp[i as usize] = (C0 * a(n - 1) + C1 * a(n) + C2 * a(1) + C3 * a(2)) as f32;
        wksp[(i + nh) as usize] = (C3 * a(n - 1) - C2 * a(n) + C1 * a(1) - C0 * a(2)) as f32;
    } else {
        wksp[1] = (C2 * a(nh) + C1 * a(n) + C0 * a(1) + C3 * a(nh1)) as f32;
        wksp[2] = (C3 * a(nh) - C0 * a(n) + C1 * a(1) - C2 * a(nh1)) as f32;
        i = 1;
        j = 3;
        while i < nh {
            wksp[j as usize] = (C2 * a(i) + C1 * a(i + nh) + C0 * a(i + 1) + C3 * a(i + nh1)) as f32;
            j += 1;
            wksp[j as usize] = (C3 * a(i) - C0 * a(i + nh) + C1 * a(i + 1) - C2 * a(i + nh1)) as f32;
            j += 1;
            i += 1;
        }
    }
    i = 1;
    while i <= n {
        *b.add(i as usize - 1) = wksp[i as usize];
        i += 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn wt1(a: *mut f32, n: c_ulong, isign: c_int) {
    let mut nn: c_ulong;
    let inverseStartLength: c_int = (n / 4) as c_int;
    if n < inverseStartLength as c_long as c_ulong {
        return;
    }
    // the C loops for ever here (see the module doc)
    if n < 4 {
        return;
    }
    if isign >= 0 {
        nn = n;
        while nn >= inverseStartLength as c_long as c_ulong {
            daub4(a, nn, isign);
            nn >>= 1;
        }
    } else {
        nn = inverseStartLength as c_long as c_ulong;
        while nn <= n {
            daub4(a, nn, isign);
            nn <<= 1;
        }
    }
}

/* The number of bits required by each value */
#[rustfmt::skip]
static numBits: [u8; 256] = [
    0,1,2,2,3,3,3,3,4,4,4,4,4,4,4,4,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,
    6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,6,
    7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,
    7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,
    8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,
    8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,
    8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,
    8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,8,
];

#[no_mangle]
pub extern "C" fn MuLawEncode(mut s: i16) -> u8 {
    let sign: u8 = if s < 0 { 0 } else { 0x80 };

    if s < 0 {
        s = s.wrapping_neg();
    }
    let mut adjusted: c_ulong = (s as c_long as c_ulong) << (16 - std::mem::size_of::<i16>() * 8);
    adjusted = adjusted.wrapping_add(128 + 4);
    if adjusted > 32767 {
        adjusted = 32767;
    }
    let exponent: u8 = numBits[((adjusted >> 7) & 0xff) as usize].wrapping_sub(1);
    let mantissa: u8 = ((adjusted >> (exponent as u32 + 3)) & 0xf) as u8;
    !(sign | (exponent << 4) | mantissa)
}

#[no_mangle]
pub extern "C" fn MuLawDecode(mut uLaw: u8) -> i16 {
    uLaw = !uLaw;
    let exponent: u8 = (uLaw >> 4) & 0x7;
    let mantissa: u8 = (uLaw & 0xf) + 16;
    let adjusted: c_long = ((mantissa as c_int) << (exponent as c_int + 3)) as c_long - 128 - 4;

    if uLaw & 0x80 != 0 {
        adjusted as i16
    } else {
        (-adjusted) as i16
    }
}

#[no_mangle]
pub static mut mulawToShort: [i16; 256] = [0; 256];
pub static mut madeTable: c_int = 0;

pub static mut NXStreamCount: c_int = 0;

#[no_mangle]
pub unsafe extern "C" fn NXPutc(stream: *mut u8, out: c_char) {
    *stream.offset(NXStreamCount as isize) = out as u8;
    NXStreamCount += 1;
}

unsafe fn make_table() {
    if madeTable == 0 {
        for i in 0..256 {
            mulawToShort[i] = MuLawDecode(i as u8) as f32 as i16;
        }
        madeTable = 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn encodeWavelet(sfx: *mut sfx_t, mut packets: *mut i16) {
    let mut wksp = [0f32; 4097];
    let mut temp: f32;
    let mut samples: c_int;
    let mut size: c_int;
    let mut newchunk: *mut sndBuffer;
    let mut chunk: *mut sndBuffer;

    make_table();
    chunk = null_mut();

    samples = (*sfx).soundLength;
    while samples > 0 {
        size = samples;
        if size > SND_CHUNK_SIZE * 2 {
            size = SND_CHUNK_SIZE * 2;
        }

        if size < 4 {
            size = 4;
        }

        newchunk = crate::snd_mem::SND_malloc();
        if (*sfx).soundData.is_null() {
            (*sfx).soundData = newchunk;
        } else {
            (*chunk).next = newchunk;
        }
        chunk = newchunk;
        for i in 0..size as usize {
            wksp[i] = *packets as f32;
            packets = packets.add(1);
        }
        wt1(wksp.as_mut_ptr(), size as c_ulong, 1);
        let out = (*chunk).sndChunk.as_mut_ptr() as *mut u8;

        for i in 0..size as usize {
            temp = wksp[i];
            if temp > 32767.0 {
                temp = 32767.0;
            } else if temp < -32768.0 {
                temp = -32768.0;
            }
            *out.add(i) = MuLawEncode(c_ftoi(temp) as i16);
        }

        (*chunk).size = size;
        samples -= size;
    }
}

#[no_mangle]
pub unsafe extern "C" fn decodeWavelet(chunk: *mut sndBuffer, to: *mut i16) {
    let mut wksp = [0f32; 4097];

    // the C reads past sndChunk (see the module doc)
    let size: c_int = (*chunk).size.clamp(0, SND_CHUNK_SIZE * 2);

    let out = (*chunk).sndChunk.as_mut_ptr() as *mut u8;
    for i in 0..size as usize {
        wksp[i] = mulawToShort[*out.add(i) as usize] as f32;
    }

    wt1(wksp.as_mut_ptr(), size as c_long as c_ulong, -1);

    if to.is_null() {
        return;
    }

    for i in 0..size as usize {
        *to.add(i) = c_ftoi(wksp[i]) as i16;
    }
}

#[no_mangle]
pub unsafe extern "C" fn encodeMuLaw(sfx: *mut sfx_t, mut packets: *mut i16) {
    let mut samples: c_int;
    let mut size: c_int;
    let mut grade: c_int;
    let mut poop: c_int;
    let mut newchunk: *mut sndBuffer;
    let mut chunk: *mut sndBuffer;

    make_table();

    chunk = null_mut();
    samples = (*sfx).soundLength;
    grade = 0;

    while samples > 0 {
        size = samples;
        if size > SND_CHUNK_SIZE * 2 {
            size = SND_CHUNK_SIZE * 2;
        }

        newchunk = crate::snd_mem::SND_malloc();
        if (*sfx).soundData.is_null() {
            (*sfx).soundData = newchunk;
        } else {
            (*chunk).next = newchunk;
        }
        chunk = newchunk;
        let out = (*chunk).sndChunk.as_mut_ptr() as *mut u8;
        for i in 0..size as usize {
            poop = (*packets as c_int).wrapping_add(grade);
            if poop > 32767 {
                poop = 32767;
            } else if poop < -32768 {
                poop = -32768;
            }
            *out.add(i) = MuLawEncode(poop as i16);
            grade = poop - mulawToShort[*out.add(i) as usize] as c_int;
            packets = packets.add(1);
        }
        (*chunk).size = size;
        samples -= size;
    }
}

#[no_mangle]
pub unsafe extern "C" fn decodeMuLaw(chunk: *mut sndBuffer, to: *mut i16) {
    let size: c_int = (*chunk).size.clamp(0, SND_CHUNK_SIZE * 2);

    let out = (*chunk).sndChunk.as_mut_ptr() as *mut u8;
    for i in 0..size as usize {
        *to.add(i) = mulawToShort[*out.add(i) as usize];
    }
}
