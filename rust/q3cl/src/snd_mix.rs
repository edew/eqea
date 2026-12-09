//! snd_mix.c: mixing the channels into the paint buffer and transferring it
//! to the DMA buffer. Portable code (the C's x86 asm and AltiVec paths are
//! not built for x86-64 Linux: S_WriteLinearBlastStereo16 is the C loop).
//!
//! Ported line for line, bit-exact: integer paths in wrapping int
//! arithmetic, the doppler paths in float as the C (an `int += float` is
//! `(int)((float)i + f)`, so a 0/0 there gives INT_MIN, as on x86).
//!
//! Found in the C (bounds the port stops at):
//! - S_PaintChannels mixes a channel whose startSample is after
//!   s_paintedtime (a negative sampleOffset) by reading before the sound's
//!   first chunk. S_ScanChannelStarts sets every new channel's start to
//!   s_paintedtime, so the engine never does; the port skips such a
//!   channel.
//! - A sound whose chunk chain is shorter than its soundLength (the paint
//!   functions follow chunk->next past the end) reads through NULL; the
//!   paint functions stop the channel there instead.
//!
//! Only 16-bit sounds are painted: id's ADPCM, wavelet and mu-law painters
//! (snd_adpcm.c, snd_wavelet.c) served compressed sounds, which the engine
//! never makes (S_RegisterSound clears `compressed`), and are not ported.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_int, c_ulong};

use crate::shared::*;
use crate::snd_dma::{dma, loop_channels, numLoopChannels, s_channels, s_paintedtime, s_rawend, s_rawsamples, s_testsound, s_volume};

pub static mut paintbuffer: [portable_samplepair_t; PAINTBUFFER_SIZE as usize] =
    [portable_samplepair_t { left: 0, right: 0 }; PAINTBUFFER_SIZE as usize];
pub static mut snd_vol: c_int = 0;

/// The 16-bit stereo case of S_TransferPaintBuffer (id's
/// S_TransferStereo16 and S_WriteLinearBlastStereo16, whose globals served
/// an x86 asm version): the paint buffer from s_paintedtime to endtime,
/// shifted to 16 bits and clamped, into the ring at its position.
unsafe fn S_TransferStereo16(pbuf: *mut c_ulong, endtime: c_int) {
    let mut src = addr_of_mut!(paintbuffer) as *const c_int;
    let mut ls_paintedtime = s_paintedtime;

    while ls_paintedtime < endtime {
        // handle recirculating buffer issues
        let lpos = ls_paintedtime & ((dma.samples >> 1) - 1);
        let out = (pbuf as *mut i16).offset((lpos << 1) as isize);

        let mut count = (dma.samples >> 1) - lpos;
        if ls_paintedtime.wrapping_add(count) > endtime {
            count = endtime - ls_paintedtime;
        }

        // write a linear blast of samples
        for i in 0..(count << 1).max(0) as isize {
            *out.offset(i) = (*src.offset(i) >> 8).clamp(-32768, 0x7fff) as i16;
        }

        src = src.offset((count << 1) as isize);
        ls_paintedtime += count;
    }
}

#[no_mangle]
pub unsafe extern "C" fn S_TransferPaintBuffer(endtime: c_int) {
    let mut out_idx: c_int;
    let mut count: c_int;
    let out_mask: c_int;
    let mut p: *mut c_int;
    let step: c_int;
    let mut val: c_int;

    let pbuf = dma.buffer as *mut c_ulong;

    if (*s_testsound).integer != 0 {
        // write a fixed sine wave
        let count = endtime - s_paintedtime;
        for i in 0..count.max(0) {
            let v = c_dtoi(((s_paintedtime + i) as f64 * 0.1).sin() * 20000.0 * 256.0);
            paintbuffer[i as usize].right = v;
            paintbuffer[i as usize].left = v;
        }
    }

    if dma.samplebits == 16 && dma.channels == 2 {
        // optimized case
        S_TransferStereo16(pbuf, endtime);
    } else {
        // general case
        p = addr_of_mut!(paintbuffer) as *mut c_int;
        count = (endtime - s_paintedtime).wrapping_mul(dma.channels);
        out_mask = dma.samples - 1;
        out_idx = s_paintedtime.wrapping_mul(dma.channels) & out_mask;
        step = 3 - dma.channels;

        if dma.samplebits == 16 {
            let out = pbuf as *mut i16;
            while count != 0 {
                count -= 1;
                val = *p >> 8;
                p = p.offset(step as isize);
                if val > 0x7fff {
                    val = 0x7fff;
                } else if val < -32768 {
                    val = -32768;
                }
                *out.offset(out_idx as isize) = val as i16;
                out_idx = (out_idx + 1) & out_mask;
            }
        } else if dma.samplebits == 8 {
            let out = pbuf as *mut u8;
            while count != 0 {
                count -= 1;
                val = *p >> 8;
                p = p.offset(step as isize);
                if val > 0x7fff {
                    val = 0x7fff;
                } else if val < -32768 {
                    val = -32768;
                }
                *out.offset(out_idx as isize) = ((val >> 8) + 128) as u8;
                out_idx = (out_idx + 1) & out_mask;
            }
        }
    }
}

/*
===============================================================================

CHANNEL MIXING

===============================================================================
*/

/// chunk->sndChunk, as the C computes it even when chunk is NULL (the
/// field is at offset 0); only read when the loop goes on
#[inline]
fn chunk_samples(chunk: *mut sndBuffer) -> *mut i16 {
    chunk as *mut i16
}

/// `samp[i].left += x` with x a float: the C converts the int to float,
/// adds and truncates back
#[inline]
fn add_float(i: c_int, x: f32) -> c_int {
    c_ftoi(i as f32 + x)
}

pub unsafe fn S_PaintChannelFrom16(
    ch: *mut channel_t,
    sc: *const sfx_t,
    count: c_int,
    mut sampleOffset: c_int,
    bufferOffset: c_int,
) {
    let mut data: c_int;
    let mut aoff: c_int;
    let mut boff: c_int;
    let leftvol: c_int;
    let rightvol: c_int;
    let mut chunk: *mut sndBuffer;
    let mut samples: *mut i16;
    let mut ooff: f32;
    let mut fdata: f32;
    let mut fdiv: f32;
    let fleftvol: f32;
    let frightvol: f32;

    let samp = (addr_of_mut!(paintbuffer) as *mut portable_samplepair_t).offset(bufferOffset as isize);

    if (*ch).doppler != 0 {
        sampleOffset = c_ftoi(sampleOffset as f32 * (*ch).oldDopplerScale);
    }

    chunk = (*sc).soundData;
    while sampleOffset >= SND_CHUNK_SIZE {
        chunk = (*chunk).next;
        sampleOffset -= SND_CHUNK_SIZE;
        if chunk.is_null() {
            chunk = (*sc).soundData;
        }
    }

    if (*ch).doppler == 0 || (*ch).dopplerScale == 1.0f32 {
        leftvol = (*ch).leftvol.wrapping_mul(snd_vol);
        rightvol = (*ch).rightvol.wrapping_mul(snd_vol);
        samples = chunk_samples(chunk);
        for i in 0..count {
            data = *samples.offset(sampleOffset as isize) as c_int;
            sampleOffset += 1;
            let s = &mut *samp.offset(i as isize);
            s.left = s.left.wrapping_add(data.wrapping_mul(leftvol) >> 8);
            s.right = s.right.wrapping_add(data.wrapping_mul(rightvol) >> 8);
            if sampleOffset == SND_CHUNK_SIZE {
                chunk = (*chunk).next;
                samples = chunk_samples(chunk);
                sampleOffset = 0;
                // the C reads through NULL here (see the module doc)
                if chunk.is_null() {
                    break;
                }
            }
        }
    } else {
        fleftvol = (*ch).leftvol.wrapping_mul(snd_vol) as f32;
        frightvol = (*ch).rightvol.wrapping_mul(snd_vol) as f32;
        ooff = sampleOffset as f32;
        samples = chunk_samples(chunk);
        for i in 0..count {
            aoff = c_ftoi(ooff);
            ooff += (*ch).dopplerScale;
            boff = c_ftoi(ooff);
            fdata = 0.0;
            let mut j = aoff;
            while j < boff {
                if j == SND_CHUNK_SIZE {
                    chunk = (*chunk).next;
                    if chunk.is_null() {
                        chunk = (*sc).soundData;
                    }
                    samples = chunk_samples(chunk);
                    ooff -= SND_CHUNK_SIZE as f32;
                }
                fdata += *samples.offset((j & (SND_CHUNK_SIZE - 1)) as isize) as f32;
                j += 1;
            }
            fdiv = 256i32.wrapping_mul(boff.wrapping_sub(aoff)) as f32;
            let s = &mut *samp.offset(i as isize);
            s.left = add_float(s.left, (fdata * fleftvol) / fdiv);
            s.right = add_float(s.right, (fdata * frightvol) / fdiv);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn S_PaintChannels(endtime: c_int) {
    let mut end: c_int;
    let mut ch: *mut channel_t;
    let mut sc: *mut sfx_t;
    let mut ltime: c_int;
    let mut count: c_int;
    let mut sampleOffset: c_int;

    snd_vol = c_ftoi((*s_volume).value * 255.0);

    while s_paintedtime < endtime {
        // if paintbuffer is smaller than DMA buffer
        // we may need to fill it multiple times
        end = endtime;
        if endtime.wrapping_sub(s_paintedtime) > PAINTBUFFER_SIZE {
            end = s_paintedtime + PAINTBUFFER_SIZE;
        }

        // clear the paint buffer to either music or zeros
        if s_rawend < s_paintedtime {
            Com_Memset(
                addr_of_mut!(paintbuffer) as *mut std::ffi::c_void,
                0,
                ((end - s_paintedtime) as isize as usize).wrapping_mul(std::mem::size_of::<portable_samplepair_t>()),
            );
        } else {
            // copy from the streaming sound source
            let stop = if end < s_rawend { end } else { s_rawend };
            let mut i = s_paintedtime;
            while i < stop {
                let s = i & (MAX_RAW_SAMPLES - 1);
                paintbuffer[(i - s_paintedtime) as usize] = s_rawsamples[s as usize];
                i += 1;
            }
            while i < end {
                paintbuffer[(i - s_paintedtime) as usize].right = 0;
                paintbuffer[(i - s_paintedtime) as usize].left = 0;
                i += 1;
            }
        }

        // paint in the channels.
        ch = addr_of_mut!(s_channels) as *mut channel_t;
        for _ in 0..MAX_CHANNELS {
            if (*ch).thesfx.is_null() || ((*ch).leftvol < 1 && (*ch).rightvol < 1) {
                ch = ch.add(1);
                continue;
            }

            ltime = s_paintedtime;
            sc = (*ch).thesfx;

            sampleOffset = ltime.wrapping_sub((*ch).startSample);
            count = end - ltime;
            if sampleOffset.wrapping_add(count) > (*sc).soundLength {
                count = (*sc).soundLength.wrapping_sub(sampleOffset);
            }

            // the C reads before the sound here (see the module doc)
            if count > 0 && sampleOffset >= 0 {
                S_PaintChannelFrom16(ch, sc, count, sampleOffset, ltime - s_paintedtime);
            }
            ch = ch.add(1);
        }

        // paint in the looped channels.
        ch = addr_of_mut!(loop_channels) as *mut channel_t;
        for _ in 0..numLoopChannels {
            if (*ch).thesfx.is_null() || ((*ch).leftvol == 0 && (*ch).rightvol == 0) {
                ch = ch.add(1);
                continue;
            }

            ltime = s_paintedtime;
            sc = (*ch).thesfx;

            if (*sc).soundData.is_null() || (*sc).soundLength == 0 {
                ch = ch.add(1);
                continue;
            }
            // we might have to make two passes if it
            // is a looping sound effect and the end of
            // the sample is hit
            loop {
                sampleOffset = ltime.wrapping_rem((*sc).soundLength);

                count = end - ltime;
                if sampleOffset.wrapping_add(count) > (*sc).soundLength {
                    count = (*sc).soundLength - sampleOffset;
                }

                if count > 0 && sampleOffset >= 0 {
                    S_PaintChannelFrom16(ch, sc, count, sampleOffset, ltime - s_paintedtime);
                    ltime += count;
                } else if sampleOffset < 0 {
                    // the C reads before the sound (see the module doc)
                    break;
                }
                if ltime >= end {
                    break;
                }
            }
            ch = ch.add(1);
        }

        // transfer out according to DMA format
        S_TransferPaintBuffer(end);
        s_paintedtime = end;
    }
}
