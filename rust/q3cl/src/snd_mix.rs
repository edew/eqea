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
use crate::snd_dma::{s_testsound, s_volume, Sound};
use q3shared::index::Idx;

/// The 16-bit stereo case of S_TransferPaintBuffer (id's
/// S_TransferStereo16 and S_WriteLinearBlastStereo16, whose globals served
/// an x86 asm version): the paint buffer from s_paintedtime to endtime,
/// shifted to 16 bits and clamped, into the ring at its position.
unsafe fn S_TransferStereo16(snd: &mut Sound, pbuf: *mut c_ulong, endtime: c_int) {
    let mut src = addr_of_mut!(snd.paintbuffer) as *const c_int;
    let mut ls_paintedtime = snd.s_paintedtime;

    while ls_paintedtime < endtime {
        // handle recirculating buffer issues
        let lpos = ls_paintedtime & ((snd.dma.samples >> 1) - 1);
        let out = (pbuf as *mut i16).offset((lpos << 1) as isize);

        let mut count = (snd.dma.samples >> 1) - lpos;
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

pub unsafe fn S_TransferPaintBuffer(snd: &mut Sound, endtime: c_int) {
    let mut out_idx: c_int;
    let mut count: c_int;
    let out_mask: c_int;
    let mut p: *mut c_int;
    let step: c_int;
    let mut val: c_int;

    let pbuf = snd.dma.buffer as *mut c_ulong;

    if s_testsound.get().integer() != 0 {
        // write a fixed sine wave
        let count = endtime - snd.s_paintedtime;
        for i in 0..count.max(0) {
            let v = c_dtoi(((snd.s_paintedtime + i) as f64 * 0.1).sin() * 20000.0 * 256.0);
            snd.paintbuffer[i as usize].right = v;
            snd.paintbuffer[i as usize].left = v;
        }
    }

    if snd.dma.samplebits == 16 && snd.dma.channels == 2 {
        // optimized case
        S_TransferStereo16(snd, pbuf, endtime);
    } else {
        // general case
        p = addr_of_mut!(snd.paintbuffer) as *mut c_int;
        count = (endtime - snd.s_paintedtime).wrapping_mul(snd.dma.channels);
        out_mask = snd.dma.samples - 1;
        out_idx = snd.s_paintedtime.wrapping_mul(snd.dma.channels) & out_mask;
        step = 3 - snd.dma.channels;

        if snd.dma.samplebits == 16 {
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
        } else if snd.dma.samplebits == 8 {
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

/// `samp[i].left += x` with x a float: the C converts the int to float,
/// adds and truncates back
#[inline]
fn add_float(i: c_int, x: f32) -> c_int {
    c_ftoi(i as f32 + x)
}

/// Mixes `count` samples of channel `ch`'s sound `sc` (an index in
/// s_knownSfx) from `sampleOffset` into the paint buffer at `bufferOffset`.
pub fn S_PaintChannelFrom16(
    snd: &mut Sound,
    ch: &channel_t,
    sc: usize,
    count: c_int,
    mut sampleOffset: c_int,
    bufferOffset: c_int,
) {
    let first = snd.s_knownSfx[sc].soundData;
    let chunks = &snd.mem.buffer;
    let samp = &mut snd.paintbuffer[bufferOffset as usize..];

    if ch.doppler != 0 {
        sampleOffset = c_ftoi(sampleOffset as f32 * ch.oldDopplerScale);
    }

    let Some(mut chunk) = first.get() else { return };
    while sampleOffset >= SND_CHUNK_SIZE {
        chunk = chunks[chunk].next.get().unwrap_or(chunk_or(first, chunk));
        sampleOffset -= SND_CHUNK_SIZE;
    }

    if ch.doppler == 0 || ch.dopplerScale == 1.0f32 {
        let leftvol = ch.leftvol.wrapping_mul(snd.snd_vol);
        let rightvol = ch.rightvol.wrapping_mul(snd.snd_vol);
        for s in samp.iter_mut().take(count.max(0) as usize) {
            let data = chunks[chunk].sndChunk[sampleOffset as usize] as c_int;
            sampleOffset += 1;
            s.left = s.left.wrapping_add(data.wrapping_mul(leftvol) >> 8);
            s.right = s.right.wrapping_add(data.wrapping_mul(rightvol) >> 8);
            if sampleOffset == SND_CHUNK_SIZE {
                sampleOffset = 0;
                // the C reads through NULL here (see the module doc)
                match chunks[chunk].next.get() {
                    Some(next) => chunk = next,
                    None => break,
                }
            }
        }
    } else {
        let fleftvol = ch.leftvol.wrapping_mul(snd.snd_vol) as f32;
        let frightvol = ch.rightvol.wrapping_mul(snd.snd_vol) as f32;
        let mut ooff = sampleOffset as f32;
        for s in samp.iter_mut().take(count.max(0) as usize) {
            let aoff = c_ftoi(ooff);
            ooff += ch.dopplerScale;
            let boff = c_ftoi(ooff);
            let mut fdata: f32 = 0.0;
            let mut j = aoff;
            while j < boff {
                if j == SND_CHUNK_SIZE {
                    chunk = chunks[chunk].next.get().unwrap_or(chunk_or(first, chunk));
                    ooff -= SND_CHUNK_SIZE as f32;
                }
                fdata += chunks[chunk].sndChunk[(j & (SND_CHUNK_SIZE - 1)) as usize] as f32;
                j += 1;
            }
            let fdiv = 256i32.wrapping_mul(boff.wrapping_sub(aoff)) as f32;
            s.left = add_float(s.left, (fdata * fleftvol) / fdiv);
            s.right = add_float(s.right, (fdata * frightvol) / fdiv);
        }
    }
}

/// The sound's first chunk, where a chain that runs out wraps to
#[inline]
fn chunk_or(first: Idx, chunk: usize) -> usize {
    first.get().unwrap_or(chunk)
}

pub unsafe fn S_PaintChannels(snd: &mut Sound, endtime: c_int) {
    let mut end: c_int;
    let mut ch: *mut channel_t;
    let mut sc: usize;
    let mut ltime: c_int;
    let mut count: c_int;
    let mut sampleOffset: c_int;

    snd.snd_vol = c_ftoi(s_volume.get().value() * 255.0);

    while snd.s_paintedtime < endtime {
        // if snd.paintbuffer is smaller than DMA buffer
        // we may need to fill it multiple times
        end = endtime;
        if endtime.wrapping_sub(snd.s_paintedtime) > PAINTBUFFER_SIZE {
            end = snd.s_paintedtime + PAINTBUFFER_SIZE;
        }

        // clear the paint buffer to either music or zeros
        if snd.s_rawend < snd.s_paintedtime {
            Com_Memset(
                addr_of_mut!(snd.paintbuffer) as *mut std::ffi::c_void,
                0,
                ((end - snd.s_paintedtime) as isize as usize)
                    .wrapping_mul(std::mem::size_of::<portable_samplepair_t>()),
            );
        } else {
            // copy from the streaming sound source
            let stop = if end < snd.s_rawend { end } else { snd.s_rawend };
            let mut i = snd.s_paintedtime;
            while i < stop {
                let s = i & (MAX_RAW_SAMPLES - 1);
                snd.paintbuffer[(i - snd.s_paintedtime) as usize] = snd.s_rawsamples[s as usize];
                i += 1;
            }
            while i < end {
                snd.paintbuffer[(i - snd.s_paintedtime) as usize].right = 0;
                snd.paintbuffer[(i - snd.s_paintedtime) as usize].left = 0;
                i += 1;
            }
        }

        // paint in the channels.
        ch = addr_of_mut!(snd.s_channels) as *mut channel_t;
        for _ in 0..MAX_CHANNELS {
            let Some(thesfx) = (*ch).thesfx.get().filter(|_| (*ch).leftvol >= 1 || (*ch).rightvol >= 1) else {
                ch = ch.add(1);
                continue;
            };

            ltime = snd.s_paintedtime;
            sc = thesfx;

            sampleOffset = ltime.wrapping_sub((*ch).startSample);
            count = end - ltime;
            if sampleOffset.wrapping_add(count) > snd.s_knownSfx[sc].soundLength {
                count = snd.s_knownSfx[sc].soundLength.wrapping_sub(sampleOffset);
            }

            // the C reads before the sound here (see the module doc)
            if count > 0 && sampleOffset >= 0 {
                S_PaintChannelFrom16(snd, &{ *ch }, sc, count, sampleOffset, ltime - snd.s_paintedtime);
            }
            ch = ch.add(1);
        }

        // paint in the looped channels.
        ch = addr_of_mut!(snd.loop_channels) as *mut channel_t;
        for _ in 0..snd.numLoopChannels {
            let Some(thesfx) = (*ch).thesfx.get().filter(|_| (*ch).leftvol != 0 || (*ch).rightvol != 0) else {
                ch = ch.add(1);
                continue;
            };

            ltime = snd.s_paintedtime;
            sc = thesfx;

            if snd.s_knownSfx[sc].soundData.is_none() || snd.s_knownSfx[sc].soundLength == 0 {
                ch = ch.add(1);
                continue;
            }
            // we might have to make two passes if it
            // is a looping sound effect and the end of
            // the sample is hit
            loop {
                sampleOffset = ltime.wrapping_rem(snd.s_knownSfx[sc].soundLength);

                count = end - ltime;
                if sampleOffset.wrapping_add(count) > snd.s_knownSfx[sc].soundLength {
                    count = snd.s_knownSfx[sc].soundLength - sampleOffset;
                }

                if count > 0 && sampleOffset >= 0 {
                    S_PaintChannelFrom16(snd, &{ *ch }, sc, count, sampleOffset, ltime - snd.s_paintedtime);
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
        S_TransferPaintBuffer(snd, end);
        snd.s_paintedtime = end;
    }
}
