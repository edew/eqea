//! snd_adpcm.c: Intel/DVI ADPCM coder/decoder for the sound cache.
//!
//! The C file's notice, kept with the port:
//!
//! ```text
//! Copyright 1992 by Stichting Mathematisch Centrum, Amsterdam, The
//! Netherlands.
//!
//!                         All Rights Reserved
//!
//! Permission to use, copy, modify, and distribute this software and its
//! documentation for any purpose and without fee is hereby granted,
//! provided that the above copyright notice appear in all copies and that
//! both that copyright notice and this permission notice appear in
//! supporting documentation, and that the names of Stichting Mathematisch
//! Centrum or CWI not be used in advertising or publicity pertaining to
//! distribution of the software without specific, written prior permission.
//!
//! STICHTING MATHEMATISCH CENTRUM DISCLAIMS ALL WARRANTIES WITH REGARD TO
//! THIS SOFTWARE, INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND
//! FITNESS, IN NO EVENT SHALL STICHTING MATHEMATISCH CENTRUM BE LIABLE
//! FOR ANY SPECIAL, INDIRECT OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
//! WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
//! ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT
//! OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
//! ```
//!
//! The algorithm for this coder was taken from the IMA Compatability
//! Project proceedings, Vol 2, Number 2; May 1992. (Version 1.2,
//! 18-Dec-92.)
//!
//! Ported line for line. Found in the C (bounds the port stops at):
//! - S_AdpcmEncode and S_AdpcmDecode index stepsizeTable with the
//!   caller's state->index, unchecked: an index outside 0..88 (a corrupt
//!   chunk header) reads outside the table. The port clamps the starting
//!   index to 0..88, as the loop clamps every later one.
//!
//! The rest is Quake III Arena's, GPLv2 or later.

use std::ffi::{c_char, c_int};

use crate::shared::*;

/* Intel ADPCM step variation table */
static indexTable: [c_int; 16] = [-1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8];

static stepsizeTable: [c_int; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97,
    107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796,
    876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871,
    5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385,
    24623, 27086, 29794, 32767,
];

/// state->index, held to the table (see the module doc)
#[inline]
fn start_index(i: c_char) -> c_int {
    (i as c_int).clamp(0, 88)
}

#[no_mangle]
pub unsafe extern "C" fn S_AdpcmEncode(
    indata: *mut i16,
    outdata: *mut c_char,
    mut len: c_int,
    state: *mut adpcm_state,
) {
    let mut inp = indata; /* Input buffer pointer */
    let mut outp = outdata as *mut i8; /* output buffer pointer */
    let mut val: c_int; /* Current input sample value */
    let mut sign: c_int; /* Current adpcm sign bit */
    let mut delta: c_int; /* Current adpcm output value */
    let mut diff: c_int; /* Difference between val and sample */
    let mut step: c_int; /* Stepsize */
    let mut valpred: c_int; /* Predicted output value */
    let mut vpdiff: c_int; /* Current change to valpred */
    let mut index: c_int; /* Current step change index */
    let mut outputbuffer: c_int; /* place to keep previous 4-bit value */
    let mut bufferstep: c_int; /* toggle between outputbuffer/output */

    valpred = (*state).sample as c_int;
    index = start_index((*state).index);
    step = stepsizeTable[index as usize];

    outputbuffer = 0; // quiet a compiler warning
    bufferstep = 1;

    while len > 0 {
        val = *inp as c_int;
        inp = inp.add(1);

        /* Step 1 - compute difference with previous value */
        diff = val - valpred;
        sign = if diff < 0 { 8 } else { 0 };
        if sign != 0 {
            diff = -diff;
        }

        /* Step 2 - Divide and clamp */
        delta = 0;
        vpdiff = step >> 3;

        if diff >= step {
            delta = 4;
            diff -= step;
            vpdiff += step;
        }
        step >>= 1;
        if diff >= step {
            delta |= 2;
            diff -= step;
            vpdiff += step;
        }
        step >>= 1;
        if diff >= step {
            delta |= 1;
            vpdiff += step;
        }

        /* Step 3 - Update previous value */
        if sign != 0 {
            valpred -= vpdiff;
        } else {
            valpred += vpdiff;
        }

        /* Step 4 - Clamp previous value to 16 bits */
        if valpred > 32767 {
            valpred = 32767;
        } else if valpred < -32768 {
            valpred = -32768;
        }

        /* Step 5 - Assemble value, update index and step values */
        delta |= sign;

        index += indexTable[delta as usize];
        if index < 0 {
            index = 0;
        }
        if index > 88 {
            index = 88;
        }
        step = stepsizeTable[index as usize];

        /* Step 6 - Output value */
        if bufferstep != 0 {
            outputbuffer = (delta << 4) & 0xf0;
        } else {
            *outp = ((delta & 0x0f) | outputbuffer) as i8;
            outp = outp.add(1);
        }
        bufferstep = (bufferstep == 0) as c_int;
        len -= 1;
    }

    /* Output last step, if needed */
    if bufferstep == 0 {
        *outp = outputbuffer as i8;
    }

    (*state).sample = valpred as i16;
    (*state).index = index as c_char;
}

#[no_mangle]
pub unsafe extern "C" fn S_AdpcmDecode(
    indata: *const c_char,
    outdata: *mut i16,
    mut len: c_int,
    state: *mut adpcm_state,
) {
    let mut inp = indata as *const i8; /* Input buffer pointer */
    let mut outp: usize = 0; /* output buffer pointer */
    let mut sign: c_int; /* Current adpcm sign bit */
    let mut delta: c_int; /* Current adpcm output value */
    let mut step: c_int; /* Stepsize */
    let mut valpred: c_int; /* Predicted value */
    let mut vpdiff: c_int; /* Current change to valpred */
    let mut index: c_int; /* Current step change index */
    let mut inputbuffer: c_int; /* place to keep next 4-bit value */
    let mut bufferstep: c_int; /* toggle between inputbuffer/input */

    valpred = (*state).sample as c_int;
    index = start_index((*state).index);
    step = stepsizeTable[index as usize];

    bufferstep = 0;
    inputbuffer = 0; // quiet a compiler warning
    while len > 0 {
        /* Step 1 - get the delta value */
        if bufferstep != 0 {
            delta = inputbuffer & 0xf;
        } else {
            inputbuffer = *inp as c_int;
            inp = inp.add(1);
            delta = (inputbuffer >> 4) & 0xf;
        }
        bufferstep = (bufferstep == 0) as c_int;

        /* Step 2 - Find new index value (for later) */
        index += indexTable[delta as usize];
        if index < 0 {
            index = 0;
        }
        if index > 88 {
            index = 88;
        }

        /* Step 3 - Separate sign and magnitude */
        sign = delta & 8;
        delta &= 7;

        /* Step 4 - Compute difference and new predicted value */
        vpdiff = step >> 3;
        if delta & 4 != 0 {
            vpdiff += step;
        }
        if delta & 2 != 0 {
            vpdiff += step >> 1;
        }
        if delta & 1 != 0 {
            vpdiff += step >> 2;
        }

        if sign != 0 {
            valpred -= vpdiff;
        } else {
            valpred += vpdiff;
        }

        /* Step 5 - clamp output value */
        if valpred > 32767 {
            valpred = 32767;
        } else if valpred < -32768 {
            valpred = -32768;
        }

        /* Step 6 - Update step value */
        step = stepsizeTable[index as usize];

        /* Step 7 - Output value */
        *outdata.add(outp) = valpred as i16;
        outp += 1;
        len -= 1;
    }

    (*state).sample = valpred as i16;
    (*state).index = index as c_char;
}

/// Returns the amount of memory (in bytes) needed to store the samples in
/// out internal adpcm format
#[no_mangle]
pub unsafe extern "C" fn S_AdpcmMemoryNeeded(info: *const wavinfo_t) -> c_int {
    // determine scale to convert from input sampling rate to desired sampling rate
    let scale: f32 = (*info).rate as f32 / crate::snd_dma::dma.speed as f32;

    // calc number of samples at playback sampling rate
    let scaledSampleCount: c_int = c_ftoi((*info).samples as f32 / scale);

    // calc memory need to store those samples using ADPCM at 4 bits per sample
    let sampleMemory: c_int = scaledSampleCount / 2;

    // calc number of sample blocks needed of PAINTBUFFER_SIZE
    let mut blockCount: c_int = scaledSampleCount / PAINTBUFFER_SIZE;
    if scaledSampleCount % PAINTBUFFER_SIZE != 0 {
        blockCount += 1;
    }

    // calc memory needed to store the block headers
    let headerMemory: c_int = (blockCount as usize).wrapping_mul(std::mem::size_of::<adpcm_state_t>()) as c_int;

    sampleMemory.wrapping_add(headerMemory)
}

#[no_mangle]
pub unsafe extern "C" fn S_AdpcmGetSamples(chunk: *mut sndBuffer, to: *mut i16) {
    let mut state: adpcm_state_t = std::mem::zeroed();

    // get the starting state from the block header
    state.index = (*chunk).adpcm.index;
    state.sample = (*chunk).adpcm.sample;

    let out = (*chunk).sndChunk.as_mut_ptr() as *mut c_char;
    // get samples
    S_AdpcmDecode(out, to, SND_CHUNK_SIZE_BYTE * 2, &mut state);
}

#[no_mangle]
pub unsafe extern "C" fn S_AdpcmEncodeSound(sfx: *mut sfx_t, samples: *mut i16) {
    let mut state: adpcm_state_t = std::mem::zeroed();
    let mut inOffset: c_int = 0;
    let mut count: c_int = (*sfx).soundLength;
    let mut n: c_int;
    let mut newchunk: *mut sndBuffer;
    let mut chunk: *mut sndBuffer = null_mut();

    state.index = 0;
    state.sample = *samples;

    while count != 0 {
        n = count;
        if n > SND_CHUNK_SIZE_BYTE * 2 {
            n = SND_CHUNK_SIZE_BYTE * 2;
        }

        newchunk = crate::snd_mem::SND_malloc();
        if (*sfx).soundData.is_null() {
            (*sfx).soundData = newchunk;
        } else {
            (*chunk).next = newchunk;
        }
        chunk = newchunk;

        // output the header
        (*chunk).adpcm.index = state.index;
        (*chunk).adpcm.sample = state.sample;

        let out = (*chunk).sndChunk.as_mut_ptr() as *mut c_char;

        // encode the samples
        S_AdpcmEncode(samples.offset(inOffset as isize), out, n, &mut state);

        inOffset += n;
        count -= n;
    }
}
