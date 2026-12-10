//! cl_cin.c: video and cinematic playback (RoQ files: VQ-coded frames,
//! RLL-coded sound), ported line by line.
//!
//! The C's statics (`cin`, `cinTable`, `currentHandle`, `CL_handle`, the
//! YUV tables and the vq2/vq4/vq8 codebooks) are one [`Cinematics`] in
//! [`CIN`]; the CIN_* entry points borrow it and pass it down the decoder,
//! whose functions keep the C's names. The decoder still works through
//! pointers into it (qStatus, `buf`), as the C does.
//! `VQNormal`/`VQBuffer` hold [`blitVQQuad32fs_vq`], blitVQQuad32fs with
//! the `void (*)(byte *, void *)` type the C casts it to.
//!
//! The C's 8-byte `double` copies (move8_32 & co.) are bit-for-bit u64
//! copies, done in the same order. This tree's 64-bit change is in
//! readQuadInfo: `t[0] = screenDelta; t[1] = -screenDelta` (upstream
//! computed the same through 32-bit pointer casts).
//!
//! Found in the C (undefined there; the port stops at the bound):
//! - **Odd-frame motion compensation reads ~4 GB away on 64-bit.** `mcomp`
//!   is `unsigned int`; RoQPrepMcomp stores `normalBuffer0 - (...)` in it,
//!   and for the second buffer (odd frames) `normalBuffer0` is
//!   `t[1] = -screenDelta`, so the value is "negative". The 32-bit game
//!   wrapped back into linbuf; on x86-64 `status[index] + mcomp[k]`
//!   zero-extends it and points ~4 GB past linbuf (the tree's C faults on
//!   the second frame of idlogo.RoQ). The same happens on even frames
//!   whenever the motion offset exceeds screenDelta. The port deliberately
//!   does what the 32-bit game did: [`mcomp_src`] sign-extends `mcomp`, so
//!   real videos play. Any 8-byte load or store of move8_32/move4_32 or
//!   blit*_32 that still falls outside `s.cin.linbuf` is skipped.
//! - The same bound covers every other write through `qStatus` pointers
//!   (stale pointers from a larger earlier video, NULL entries reached by
//!   a stream that runs past the quads, sizes from the file that put quads
//!   outside linbuf).
//! - blitVQQuad32fs walks the frame data until it meets a NULL in
//!   `status[]`: it reads past the end of `s.cin.file` (64 KB) on a short or
//!   corrupt frame and past the 32768 entries of `qStatus[n]`. The port
//!   stops decoding the frame at either end.
//! - decodeCodeBook reads `two*6 + four*2` bytes of codebook (up to 2560)
//!   with no check against `s.cin.file`'s end: the port refuses a codebook
//!   that would run past it.
//!
//! Not ported: decodeCodeBook's paths for 1 and 2 bytes per pixel, half
//! size and smoothed double height (with yuv_to_rgb and VQ2TO2). initRoQ
//! sets `samplesPerPixel` to 4 and readQuadInfo clears `half` and
//! `smootheddouble`, so id's engine decodes every RoQ through the 32-bit,
//! normal-height path.
//! - RoQInterrupt reads `RoQFrameSize + 8` bytes into the 64 KB `s.cin.file`;
//!   RoQFrameSize may be 65536 (the check is `> 65536`), and RoQ_init does
//!   not stop on a larger first chunk, so the read overruns into
//!   `sqrTable` and beyond. The port reads at most 64 KB. Reading the next
//!   chunk header (8 bytes at `framedata + RoQFrameSize`, also inside
//!   ROQ_PACKET chains) or a QUAD_INFO's 8 bytes past `s.cin.file`'s end:
//!   the port ends the video (FMV_EOF) / skips the chunk.
//! - Sound chunks decode into `short sbuf[32768]`: RllDecodeMonoToStereo
//!   writes 2 shorts per input byte (overrun above 16384 bytes) and
//!   RllDecodeStereoToStereo 1 per byte (above 32768); both read the chunk
//!   with no check against `s.cin.file`'s end. The port shortens the size it
//!   passes so neither buffer is overrun.
//! - The first VQ frame copies `samplesPerLine*ysize` bytes to
//!   `linbuf + screenDelta`, which overruns linbuf for sizes from the file
//!   that do not fit; setupQuad/recurseQuad index `qStatus[n][32768]` with
//!   counts from the file. The port clamps the copy and drops the stores
//!   past the arrays.
//! - CIN_DrawCinematic's downsampling (Rage Pro / maxTextureSize <= 256)
//!   reads fixed 512x512 or 512x256 strides from `buf`, past linbuf for
//!   other sizes: the port reads 0 outside linbuf.
//! - When a video ends, CIN_RunCinematic calls RoQShutdown, which sets
//!   `s.currentHandle = -1`, then returns `s.cinTable[s.currentHandle].status`,
//!   i.e. `s.cinTable[-1]`. The port returns the handle's own status
//!   (FMV_IDLE after the shutdown). CL_PlayCinematic_f's wait loop reads
//!   `s.cinTable[s.currentHandle]` the same way: the port ends the loop.
//! - The C calls the VQ0/VQ1 and renderer function pointers without
//!   checking them; the port skips a NULL one.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later; the C is
//! Copyright (C) 1999-2005 Id Software, Inc.
#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

use crate::cl_main::{client};
use std::ffi::{c_char, c_int, c_long, c_short, c_uint, c_void};

use crate::cl_console::Con_Close;
use crate::cl_main::{cl_inGameVideo, CL_ScaledMilliseconds};
use crate::cl_scrn::SCR_AdjustFrom640;
use crate::shared::*;
use crate::snd_dma::{S_RawSamples, S_RawSamplesStartNow, S_StopAllSounds, S_Update};

const MAXSIZE: c_long = 8;
const MINSIZE: c_long = 4;

const DEFAULT_CIN_WIDTH: c_int = 512;
const DEFAULT_CIN_HEIGHT: c_int = 512;

#[allow(dead_code)]
const ROQ_QUAD: c_uint = 0x1000;
const ROQ_QUAD_INFO: c_uint = 0x1001;
const ROQ_CODEBOOK: c_uint = 0x1002;
const ROQ_QUAD_VQ: c_uint = 0x1011;
const ROQ_QUAD_JPEG: c_uint = 0x1012;
const ROQ_QUAD_HANG: c_uint = 0x1013;
const ROQ_PACKET: c_uint = 0x1030;
const ZA_SOUND_MONO: c_uint = 0x1020;
const ZA_SOUND_STEREO: c_uint = 0x1021;

const MAX_VIDEO_HANDLES: c_int = 16;

/// sizeof(s.cin.linbuf), sizeof(s.cin.file), the entries of s.cin.qStatus[n]
const LINBUF_SIZE: usize = (DEFAULT_CIN_WIDTH * DEFAULT_CIN_HEIGHT * 4 * 2) as usize;
const FILE_SIZE: usize = 65536;
const QSTATUS_SIZE: usize = 32768;

// ---------------------------------------------------------------------------
// Class: trFMV. RoQ/RnR manipulation routines, not entirely complete for
// first run

/// cl_cin.c's statics: the decoder's tables and buffers (s.cin), the video
/// handles and the one being decoded, and the console's cinematic
pub struct Cinematics {
    pub ROQ_YY_tab: [c_long; 256],
    pub ROQ_UB_tab: [c_long; 256],
    pub ROQ_UG_tab: [c_long; 256],
    pub ROQ_VG_tab: [c_long; 256],
    pub ROQ_VR_tab: [c_long; 256],
    pub vq2: [u16; 256 * 16 * 4],
    pub vq4: [u16; 256 * 64 * 4],
    pub vq8: [u16; 256 * 256 * 4],
    pub cin: cinematics_t,
    pub cinTable: [cin_cache; MAX_VIDEO_HANDLES as usize],
    pub currentHandle: c_int,
    pub CL_handle: c_int,
    /// How many 8-byte copies [`copy8`] has refused (outside linbuf): not
    /// in the C, for the tests.
    pub skippedCopies: u64,
}

pub static CIN: Global<Cinematics> = Global::new(Cinematics {
    ROQ_YY_tab: [0; 256],
    ROQ_UB_tab: [0; 256],
    ROQ_UG_tab: [0; 256],
    ROQ_VG_tab: [0; 256],
    ROQ_VR_tab: [0; 256],
    vq2: [0; 256 * 16 * 4],
    vq4: [0; 256 * 64 * 4],
    vq8: [0; 256 * 256 * 4],
    // SAFETY: integers, arrays and pointers (null) only
    cin: unsafe { std::mem::zeroed() },
    // SAFETY: as s.cin; the function pointers are Options (None)
    cinTable: unsafe { std::mem::zeroed() },
    currentHandle: -1,
    CL_handle: -1,
    skippedCopies: 0,
});

/// `s.cinTable[s.currentHandle]`
#[inline]
unsafe fn cur(s: &mut Cinematics) -> *mut cin_cache {
    addr_of_mut!(s.cinTable[s.currentHandle as usize])
}

/// `(long)f` as x86-64 does it (64-bit cvttss2si): NaN and out-of-range
/// values give LONG_MIN.
#[inline]
pub fn c_ftol(f: f32) -> c_long {
    if f.is_nan() || f >= 9.223_372_036_854_775_808e18_f32 || f < -9.223_372_036_854_775_808e18_f32 {
        c_long::MIN
    } else {
        f as c_long
    }
}

/// `CL_ScaledMilliseconds()*com_timescale->value`, the float the C stores
/// into its time fields
#[inline]
unsafe fn scaled_time() -> f32 {
    CL_ScaledMilliseconds() as f32 * com_timescale.get().value()
}

/// The offset of `p` in s.cin.linbuf when `[p, p+len)` lies inside it.
#[inline]
unsafe fn linbuf_offset(s: &Cinematics, p: *const u8, len: usize) -> Option<usize> {
    let off = (p as usize).wrapping_sub(addr_of!(s.cin.linbuf) as usize);
    (off <= LINBUF_SIZE && LINBUF_SIZE - off >= len).then_some(off)
}

/// The offset of `p` in s.cin.file when `[p, p+len)` lies inside it.
#[inline]
unsafe fn file_offset(s: &Cinematics, p: *const u8, len: usize) -> Option<usize> {
    let off = (p as usize).wrapping_sub(addr_of!(s.cin.file) as usize);
    (off <= FILE_SIZE && FILE_SIZE - off >= len).then_some(off)
}


/// One `*(double *)dst = *(double *)src` of the move/blit routines, bit for
/// bit. The destination must be in s.cin.linbuf; a source in s.cin.linbuf too
/// when `src_in_linbuf` (motion compensation), else in the vq tables. A
/// copy that is not is skipped (see the module doc).
#[inline]
unsafe fn copy8(s: &mut Cinematics, src: *const u8, dst: *mut u8, src_in_linbuf: bool) {
    if linbuf_offset(s, dst, 8).is_none() || (src_in_linbuf && linbuf_offset(s, src, 8).is_none()) {
        s.skippedCopies = s.skippedCopies.wrapping_add(1);
        return;
    }
    let v = (src as *const u64).read_unaligned();
    (dst as *mut u64).write_unaligned(v);
}

pub unsafe extern "C" fn CIN_CloseAllVideos() {
    let s = CIN.get();
    for i in 0..MAX_VIDEO_HANDLES {
        if s.cinTable[i as usize].fileName[0] != 0 {
            stop_cinematic(s, i);
        }
    }
}

pub unsafe fn CIN_HandleForVideo(s: &mut Cinematics) -> c_int {
    for i in 0..MAX_VIDEO_HANDLES {
        if s.cinTable[i as usize].fileName[0] == 0 {
            return i;
        }
    }
    com_error!(ERR_DROP as c_int, c!("CIN_HandleForVideo: none free"));
}

/// RllSetupTable: initializes the square table.
pub unsafe fn RllSetupTable(s: &mut Cinematics) {
    for z in 0..128 {
        s.cin.sqrTable[z] = (z * z) as c_short;
        s.cin.sqrTable[z + 128] = s.cin.sqrTable[z].wrapping_neg();
    }
}

/// RllDecodeMonoToStereo: decode mono source data into a stereo buffer.
/// Output is 4 times the number of bytes in the input.
pub unsafe fn RllDecodeMonoToStereo(s: &mut Cinematics, 
    from: *mut u8,
    to: *mut c_short,
    size: c_uint,
    signedOutput: c_char,
    flag: u16,
) -> c_long {
    let mut prev: c_int = if signedOutput != 0 { flag as c_int - 0x8000 } else { flag as c_int };

    for z in 0..size as usize {
        prev = prev.wrapping_add(s.cin.sqrTable[*from.add(z) as usize] as c_int) as c_short as c_int;
        *to.add(z * 2 + 1) = prev as c_short;
        *to.add(z * 2) = prev as c_short;
    }

    size as c_long
}

/// RllDecodeStereoToStereo: decode stereo source data into a stereo
/// buffer. `size` = number of bytes of input (= 1/2 # of bytes of output).
pub unsafe fn RllDecodeStereoToStereo(s: &mut Cinematics, 
    from: *mut u8,
    to: *mut c_short,
    size: c_uint,
    signedOutput: c_char,
    flag: u16,
) -> c_long {
    let mut zz = from;
    let mut prevL: c_int;
    let mut prevR: c_int;

    if signedOutput != 0 {
        prevL = (flag as c_int & 0xff00) - 0x8000;
        prevR = ((flag as c_int & 0x00ff) << 8) - 0x8000;
    } else {
        prevL = flag as c_int & 0xff00;
        prevR = (flag as c_int & 0x00ff) << 8;
    }

    let mut z: c_uint = 0;
    while z < size {
        prevL = prevL.wrapping_add(s.cin.sqrTable[*zz as usize] as c_int) as c_short as c_int;
        zz = zz.add(1);
        prevR = prevR.wrapping_add(s.cin.sqrTable[*zz as usize] as c_int) as c_short as c_int;
        zz = zz.add(1);
        *to.add(z as usize) = prevL as c_short;
        *to.add(z.wrapping_add(1) as usize) = prevR as c_short;
        z = z.wrapping_add(2);
    }

    (size >> 1) as c_long
}

// The block copies. `spl` is the line length in bytes; the C steps its
// `double *` by `spl>>3` doubles.

pub unsafe fn move8_32(cs: &mut Cinematics, src: *mut byte, dst: *mut byte, spl: c_int) {
    let dspl = (spl >> 3) as isize * 8;
    let (mut s, mut d) = (src, dst);
    for row in 0..8 {
        for k in 0..4 {
            copy8(cs, s.wrapping_offset(k * 8), d.wrapping_offset(k * 8), true);
        }
        if row < 7 {
            s = s.wrapping_offset(dspl);
            d = d.wrapping_offset(dspl);
        }
    }
}

pub unsafe fn move4_32(cs: &mut Cinematics, src: *mut byte, dst: *mut byte, spl: c_int) {
    let dspl = (spl >> 3) as isize * 8;
    let (mut s, mut d) = (src, dst);
    for row in 0..4 {
        for k in 0..2 {
            copy8(cs, s.wrapping_offset(k * 8), d.wrapping_offset(k * 8), true);
        }
        if row < 3 {
            s = s.wrapping_offset(dspl);
            d = d.wrapping_offset(dspl);
        }
    }
}

pub unsafe fn blit8_32(cs: &mut Cinematics, src: *mut byte, dst: *mut byte, spl: c_int) {
    let dspl = (spl >> 3) as isize * 8;
    let (mut s, mut d) = (src, dst);
    for row in 0..8 {
        for k in 0..4 {
            copy8(cs, s.wrapping_offset(k * 8), d.wrapping_offset(k * 8), false);
        }
        if row < 7 {
            s = s.wrapping_offset(4 * 8);
            d = d.wrapping_offset(dspl);
        }
    }
}

pub unsafe fn blit4_32(cs: &mut Cinematics, src: *mut byte, dst: *mut byte, spl: c_int) {
    let dspl = (spl >> 3) as isize * 8;
    let (mut s, mut d) = (src, dst);
    for row in 0..4 {
        for k in 0..2 {
            copy8(cs, s.wrapping_offset(k * 8), d.wrapping_offset(k * 8), false);
        }
        if row < 3 {
            s = s.wrapping_offset(2 * 8);
            d = d.wrapping_offset(dspl);
        }
    }
}

pub unsafe fn blit2_32(cs: &mut Cinematics, src: *mut byte, dst: *mut byte, spl: c_int) {
    let dspl = (spl >> 3) as isize * 8;
    copy8(cs, src, dst, false);
    copy8(cs, src.wrapping_offset(8), dst.wrapping_offset(dspl), false);
}

/// `status[index] + s.cin.mcomp[k]` as the 32-bit game computed it: the
/// unsigned int offset sign-extended (the tree's 64-bit C zero-extends it
/// and reads ~4 GB away; see the module doc)
#[inline]
unsafe fn mcomp_src(s: &Cinematics, st: *mut byte, k: u8) -> *mut byte {
    st.wrapping_offset(s.cin.mcomp[k as usize] as i32 as isize)
}

/// blitVQQuad32fs as VQNormal/VQBuffer hold it (the C casts it to
/// `void (*)(byte *, void *)`; `status` is really a `byte **`).
pub unsafe extern "C" fn blitVQQuad32fs_vq(status: *mut byte, qdata: *mut c_void) {
    blitVQQuad32fs(CIN.get(), status as *mut *mut byte, qdata as *mut u8);
}

/// Decodes one VQ frame from `data` (in s.cin.file) into the quads `status`
/// points at (a qStatus row).
pub unsafe fn blitVQQuad32fs(s: &mut Cinematics, status: *mut *mut byte, data: *mut u8) {
    let mut newd: u16 = 0;
    let mut celdata: u16 = 0;
    let mut code: u16;
    let mut index: c_uint = 0;
    let spl: c_int = s.cinTable[s.currentHandle as usize].samplesPerLine as c_int;
    let mut data = data;

    // data[i], None past s.cin.file's end
    let file = addr_of!(s.cin.file) as usize;
    let rd = |data: *mut u8, i: usize| -> Option<u8> {
        let p = data.wrapping_add(i);
        let off = (p as usize).wrapping_sub(file);
        (off < FILE_SIZE).then(|| *p)
    };
    // status[index], None past the qStatus row
    let stat = |index: c_uint| -> Option<*mut byte> {
        ((index as usize) < QSTATUS_SIZE).then(|| *status.add(index as usize))
    };
    let vq8p = addr_of_mut!(s.vq8) as *mut u16;
    let vq4p = addr_of_mut!(s.vq4) as *mut u16;
    let vq2p = addr_of_mut!(s.vq2) as *mut u16;

    loop {
        if newd == 0 {
            newd = 7;
            let (Some(d0), Some(d1)) = (rd(data, 0), rd(data, 1)) else { return };
            celdata = (d0 as c_int + d1 as c_int * 256) as u16;
            data = data.wrapping_add(2);
        } else {
            newd -= 1;
        }

        code = celdata & 0xc000;
        celdata <<= 2;

        match code {
            0x8000 => {
                // vq code
                let Some(d) = rd(data, 0) else { return };
                let Some(st) = stat(index) else { return };
                blit8_32(s, vq8p.add(d as usize * 128) as *mut byte, st, spl);
                data = data.wrapping_add(1);
                index = index.wrapping_add(5);
            }
            0xc000 => {
                // drop
                index = index.wrapping_add(1); // skip 8x8
                for _ in 0..4 {
                    if newd == 0 {
                        newd = 7;
                        let (Some(d0), Some(d1)) = (rd(data, 0), rd(data, 1)) else { return };
                        celdata = (d0 as c_int + d1 as c_int * 256) as u16;
                        data = data.wrapping_add(2);
                    } else {
                        newd -= 1;
                    }

                    code = celdata & 0xc000;
                    celdata <<= 2;

                    match code {
                        // code in top two bits of code
                        0x8000 => {
                            // 4x4 vq code
                            let Some(d) = rd(data, 0) else { return };
                            let Some(st) = stat(index) else { return };
                            blit4_32(s, vq4p.add(d as usize * 32) as *mut byte, st, spl);
                            data = data.wrapping_add(1);
                        }
                        0xc000 => {
                            // 2x2 vq code
                            let Some(st) = stat(index) else { return };
                            let row2 = spl.wrapping_mul(2) as isize;
                            for off in [0, 8, row2, row2.wrapping_add(8)] {
                                let Some(d) = rd(data, 0) else { return };
                                blit2_32(s, vq2p.add(d as usize * 8) as *mut byte, st.wrapping_offset(off), spl);
                                data = data.wrapping_add(1);
                            }
                        }
                        0x4000 => {
                            // motion compensation
                            let Some(d) = rd(data, 0) else { return };
                            let Some(st) = stat(index) else { return };
                            let src = mcomp_src(s, st, d);
                            move4_32(s, src, st, spl);
                            data = data.wrapping_add(1);
                        }
                        _ => {}
                    }
                    index = index.wrapping_add(1);
                }
            }
            0x4000 => {
                // motion compensation
                let Some(d) = rd(data, 0) else { return };
                let Some(st) = stat(index) else { return };
                let src = mcomp_src(s, st, d);
                move8_32(s, src, st, spl);
                data = data.wrapping_add(1);
                index = index.wrapping_add(5);
            }
            _ => {
                index = index.wrapping_add(5);
            }
        }
        match stat(index) {
            Some(p) if !p.is_null() => {}
            _ => break,
        }
    }
}

pub unsafe fn ROQ_GenYUVTables(s: &mut Cinematics) {
    let t_ub: f32 = (1.77200f32 / 2.0f32) * (1 << 6) as f32 + 0.5f32;
    let t_vr: f32 = (1.40200f32 / 2.0f32) * (1 << 6) as f32 + 0.5f32;
    let t_ug: f32 = (0.34414f32 / 2.0f32) * (1 << 6) as f32 + 0.5f32;
    let t_vg: f32 = (0.71414f32 / 2.0f32) * (1 << 6) as f32 + 0.5f32;
    for i in 0..256 as c_long {
        let x = (2 * i - 255) as f32;

        s.ROQ_UB_tab[i as usize] = c_ftol((t_ub * x) + (1 << 5) as f32);
        s.ROQ_VR_tab[i as usize] = c_ftol((t_vr * x) + (1 << 5) as f32);
        s.ROQ_UG_tab[i as usize] = c_ftol(-t_ug * x);
        s.ROQ_VG_tab[i as usize] = c_ftol((-t_vg * x) + (1 << 5) as f32);
        s.ROQ_YY_tab[i as usize] = (i << 6) | (i >> 2);
    }
}

/// `*p++ = v`
#[inline(always)]
unsafe fn put<T>(p: &mut *mut T, v: T) {
    p.write_unaligned(v);
    *p = p.add(1);
}

/// The C's VQ2TO4 macro (a and b point into s.vq2, c into s.vq4, d into s.vq8)
#[inline(always)]
unsafe fn VQ2TO4<T: Copy>(a: &mut *mut T, b: &mut *mut T, c: &mut *mut T, d: &mut *mut T) {
    let a0 = a.read_unaligned();
    let a1 = a.add(1).read_unaligned();
    let b0 = b.read_unaligned();
    let b1 = b.add(1).read_unaligned();
    put(c, a0);
    put(d, a0);
    put(d, a0);
    put(c, a1);
    put(d, a1);
    put(d, a1);
    put(c, b0);
    put(d, b0);
    put(d, b0);
    put(c, b1);
    put(d, b1);
    put(d, b1);
    put(d, a0);
    put(d, a0);
    put(d, a1);
    put(d, a1);
    put(d, b0);
    put(d, b0);
    put(d, b1);
    put(d, b1);
    *a = a.add(2);
    *b = b.add(2);
}

pub unsafe fn yuv_to_rgb24(s: &Cinematics, y: c_long, u: c_long, v: c_long) -> c_uint {
    let YY: c_long = s.ROQ_YY_tab[y as usize];

    let mut r = (YY + s.ROQ_VR_tab[v as usize]) >> 6;
    let mut g = (YY + s.ROQ_UG_tab[u as usize] + s.ROQ_VG_tab[v as usize]) >> 6;
    let mut b = (YY + s.ROQ_UB_tab[u as usize]) >> 6;

    if r < 0 {
        r = 0;
    }
    if g < 0 {
        g = 0;
    }
    if b < 0 {
        b = 0;
    }
    if r > 255 {
        r = 255;
    }
    if g > 255 {
        g = 255;
    }
    if b > 255 {
        b = 255;
    }

    LittleLong((r | (g << 8) | (b << 16) | (255 << 24)) as c_int) as c_uint
}

/// Decodes a codebook chunk (in s.cin.file) into s.vq2 (2x2 cells) and s.vq4 /
/// s.vq8 (4x4 cells, the second doubled to 8x8).
pub unsafe fn decodeCodeBook(s: &mut Cinematics, input: *mut byte, roq_flags: u16) {
    let mut two: c_long;
    let mut four: c_long;

    if roq_flags == 0 {
        two = 256;
        four = 256;
    } else {
        two = (roq_flags >> 8) as c_long;
        if two == 0 {
            two = 256;
        }
        four = (roq_flags & 0xff) as c_long;
    }

    four *= 2;

    // every branch reads 6 bytes per 2x2 cell and 2 per 4x4 cell
    if file_offset(s, input, (two * 6 + four * 2) as usize).is_none() {
        return;
    }
    let mut input = input;
    let mut next = || -> c_long {
        let v = *input as c_long;
        input = input.add(1);
        v
    };

    // 32 bits per pixel, normal height (see the module doc)
    let vq2u32 = addr_of_mut!(s.vq2) as *mut c_uint;
    let mut ibptr = vq2u32;
    for _ in 0..two {
        let (y0, y1, y2, y3, cr, cb) = (next(), next(), next(), next(), next(), next());
        put(&mut ibptr, yuv_to_rgb24(s, y0, cr, cb));
        put(&mut ibptr, yuv_to_rgb24(s, y1, cr, cb));
        put(&mut ibptr, yuv_to_rgb24(s, y2, cr, cb));
        put(&mut ibptr, yuv_to_rgb24(s, y3, cr, cb));
    }

    let mut icptr = addr_of_mut!(s.vq4) as *mut c_uint;
    let mut idptr = addr_of_mut!(s.vq8) as *mut c_uint;

    for _ in 0..four {
        let mut iaptr = vq2u32.add(next() as usize * 4);
        let mut ibptr = vq2u32.add(next() as usize * 4);
        for _ in 0..2 {
            VQ2TO4(&mut iaptr, &mut ibptr, &mut icptr, &mut idptr);
        }
    }
}

pub unsafe fn recurseQuad(s: &mut Cinematics, startX: c_long, startY: c_long, quadSize: c_long, xOff: c_long, yOff: c_long) {
    let c = cur(s);
    let mut quadSize = quadSize;

    let offset: c_long = (*c).screenDelta;

    let (lowx, lowy): (c_long, c_long) = (0, 0);
    let mut bigx: c_long = (*c).xsize as c_long;
    let mut bigy: c_long = (*c).ysize as c_long;

    if bigx > (*c).CIN_WIDTH as c_long {
        bigx = (*c).CIN_WIDTH as c_long;
    }
    if bigy > (*c).CIN_HEIGHT as c_long {
        bigy = (*c).CIN_HEIGHT as c_long;
    }

    if (startX >= lowx)
        && startX.wrapping_add(quadSize) <= bigx
        && startY.wrapping_add(quadSize) <= bigy
        && (startY >= lowy)
        && quadSize <= MAXSIZE
    {
        let useY = startY;
        let row = useY.wrapping_add(((*c).CIN_HEIGHT as c_long).wrapping_sub(bigy) >> 1).wrapping_add(yOff);
        let scroff = (addr_of_mut!(s.cin.linbuf) as *mut byte).wrapping_offset(
            row.wrapping_mul((*c).samplesPerLine)
                .wrapping_add(startX.wrapping_add(xOff).wrapping_mul((*c).samplesPerPixel)) as isize,
        );

        let q = (*c).onQuad;
        if (0..QSTATUS_SIZE as c_long).contains(&q) {
            s.cin.qStatus[0][q as usize] = scroff;
            s.cin.qStatus[1][q as usize] = scroff.wrapping_offset(offset as isize);
        }
        (*c).onQuad = q.wrapping_add(1);
    }

    if quadSize != MINSIZE {
        quadSize >>= 1;
        recurseQuad(s, startX, startY, quadSize, xOff, yOff);
        recurseQuad(s, startX + quadSize, startY, quadSize, xOff, yOff);
        recurseQuad(s, startX, startY + quadSize, quadSize, xOff, yOff);
        recurseQuad(s, startX + quadSize, startY + quadSize, quadSize, xOff, yOff);
    }
}

#[allow(unused_assignments)]
pub unsafe fn setupQuad(s: &mut Cinematics, xOff: c_long, yOff: c_long) {
    let c = cur(s);
    let mut numQuadCels: c_long;

    if xOff == s.cin.oldXOff
        && yOff == s.cin.oldYOff
        && (*c).ysize as c_long == s.cin.oldysize
        && (*c).xsize as c_long == s.cin.oldxsize
    {
        return;
    }

    s.cin.oldXOff = xOff;
    s.cin.oldYOff = yOff;
    s.cin.oldysize = (*c).ysize as c_long;
    s.cin.oldxsize = (*c).xsize as c_long;

    numQuadCels = ((*c).CIN_WIDTH.wrapping_mul((*c).CIN_HEIGHT) / 16) as c_long;
    numQuadCels += numQuadCels / 4 + numQuadCels / 16;
    numQuadCels += 64; // for overflow

    numQuadCels = ((*c).xsize.wrapping_mul((*c).ysize) / 16) as c_long;
    numQuadCels += numQuadCels / 4;
    numQuadCels += 64; // for overflow

    (*c).onQuad = 0;

    let mut y: c_long = 0;
    while y < (*c).ysize as c_long {
        let mut x: c_long = 0;
        while x < (*c).xsize as c_long {
            recurseQuad(s, x, y, 16, xOff, yOff);
            x += 16;
        }
        y += 16;
    }

    let temp: *mut byte = null_mut();

    for i in (numQuadCels - 64)..numQuadCels {
        if (0..QSTATUS_SIZE as c_long).contains(&i) {
            s.cin.qStatus[0][i as usize] = temp; // eoq
            s.cin.qStatus[1][i as usize] = temp; // eoq
        }
    }
}

pub unsafe fn readQuadInfo(s: &mut Cinematics, qData: *mut byte) {
    if s.currentHandle < 0 {
        return;
    }
    let c = cur(s);
    let q = |i: usize| *qData.add(i) as c_uint;

    (*c).xsize = q(0) + q(1) * 256;
    (*c).ysize = q(2) + q(3) * 256;
    (*c).maxsize = q(4) + q(5) * 256;
    (*c).minsize = q(6) + q(7) * 256;

    (*c).CIN_HEIGHT = (*c).ysize as c_int;
    (*c).CIN_WIDTH = (*c).xsize as c_int;

    (*c).samplesPerLine = ((*c).CIN_WIDTH as c_long).wrapping_mul((*c).samplesPerPixel);
    (*c).screenDelta = ((*c).CIN_HEIGHT as c_long).wrapping_mul((*c).samplesPerLine);

    (*c).half = QFALSE as qboolean;
    (*c).smootheddouble = QFALSE as qboolean;

    (*c).VQ0 = (*c).VQNormal;
    (*c).VQ1 = (*c).VQBuffer;

    (*c).t[0] = (*c).screenDelta;
    (*c).t[1] = (*c).screenDelta.wrapping_neg();

    (*c).drawX = (*c).CIN_WIDTH as c_long;
    (*c).drawY = (*c).CIN_HEIGHT as c_long;

    // rage pro is very slow at 512 wide textures, voodoo can't do it at all
    if (*glConfig()).hardwareType == GLHW_RAGEPRO || (*glConfig()).maxTextureSize <= 256 {
        if (*c).drawX > 256 {
            (*c).drawX = 256;
        }
        if (*c).drawY > 256 {
            (*c).drawY = 256;
        }
        if (*c).CIN_WIDTH != 256 || (*c).CIN_HEIGHT != 256 {
            com_printf!(c!("HACK: approxmimating cinematic for Rage Pro or Voodoo\n"));
        }
    }
}

pub unsafe fn RoQPrepMcomp(s: &mut Cinematics, xoff: c_long, yoff: c_long) {
    let c = cur(s);
    let mut i: c_long = (*c).samplesPerLine;
    let mut j: c_long = (*c).samplesPerPixel;
    if (*c).xsize == (*c).ysize.wrapping_mul(4) && (*c).half == 0 {
        j = j.wrapping_add(j);
        i = i.wrapping_add(i);
    }

    for y in 0..16 as c_long {
        let temp2 = y.wrapping_add(yoff).wrapping_sub(8).wrapping_mul(i);
        for x in 0..16 as c_long {
            let temp = x.wrapping_add(xoff).wrapping_sub(8).wrapping_mul(j);
            s.cin.mcomp[((x * 16) + y) as usize] = (*c).normalBuffer0.wrapping_sub(temp2.wrapping_add(temp)) as c_uint;
        }
    }
}

pub unsafe fn initRoQ(s: &mut Cinematics) {
    if s.currentHandle < 0 {
        return;
    }
    let c = cur(s);

    (*c).VQNormal = Some(blitVQQuad32fs_vq);
    (*c).VQBuffer = Some(blitVQQuad32fs_vq);
    (*c).samplesPerPixel = 4;
    ROQ_GenYUVTables(s);
    RllSetupTable(s);
}

pub unsafe fn RoQReset(s: &mut Cinematics) {
    if s.currentHandle < 0 {
        return;
    }
    let c = cur(s);

    FS_FCloseFile((*c).iFile);
    FS_FOpenFileRead((*c).fileName.as_ptr(), addr_of_mut!((*c).iFile), QTRUE);
    // (id's Sys_StreamedRead, which on Unix is this FS_Read)
    FS_Read(addr_of_mut!(s.cin.file) as *mut c_void, 16, (*c).iFile);
    RoQ_init(s);
    (*c).status = FMV_LOOPED;
}

/// The end-of-file check RoQInterrupt makes twice: true when the video
/// has been read to its end (and has been reset, ended or held).
unsafe fn RoQ_atEnd(s: &mut Cinematics, c: *mut cin_cache) -> bool {
    if (*c).RoQPlayed >= (*c).ROQSize {
        if (*c).holdAtEnd == QFALSE as qboolean {
            if (*c).looping != 0 {
                RoQReset(s);
            } else {
                (*c).status = FMV_EOF;
            }
        } else {
            (*c).status = FMV_IDLE;
        }
        return true;
    }
    false
}

pub unsafe fn RoQInterrupt(s: &mut Cinematics) {
    let mut sbuf: [c_short; 32768] = [0; 32768];
    let mut ssize: c_int;

    if s.currentHandle < 0 {
        return;
    }
    let c = cur(s);
    let file = addr_of_mut!(s.cin.file) as *mut byte;

    // the frame and the next chunk's header, at most sizeof(s.cin.file)
    let want = ((*c).RoQFrameSize as usize + 8).min(FILE_SIZE);
    FS_Read(file as *mut c_void, want as c_int, (*c).iFile);
    if RoQ_atEnd(s, c) {
        return;
    }

    // framedata = s.cin.file + fo
    let mut fo: usize = 0;
    //
    // new frame is ready
    //
    loop {
        // redump:
        let framedata = file.wrapping_add(fo);
        let avail = FILE_SIZE.saturating_sub(fo);
        match (*c).roq_id {
            ROQ_QUAD_VQ => {
                if (*c).numQuads & 1 != 0 {
                    (*c).normalBuffer0 = (*c).t[1];
                    RoQPrepMcomp(s, (*c).roqF0, (*c).roqF1);
                    if let Some(vq) = (*c).VQ1 {
                        vq(addr_of_mut!(s.cin.qStatus[1]) as *mut byte, framedata as *mut c_void);
                    }
                    (*c).buf = (addr_of_mut!(s.cin.linbuf) as *mut byte).wrapping_offset((*c).screenDelta as isize);
                } else {
                    (*c).normalBuffer0 = (*c).t[0];
                    RoQPrepMcomp(s, (*c).roqF0, (*c).roqF1);
                    if let Some(vq) = (*c).VQ0 {
                        vq(addr_of_mut!(s.cin.qStatus[0]) as *mut byte, framedata as *mut c_void);
                    }
                    (*c).buf = addr_of_mut!(s.cin.linbuf) as *mut byte;
                }
                if (*c).numQuads == 0 {
                    // first frame
                    let sd = (*c).screenDelta;
                    let len = (*c).samplesPerLine.wrapping_mul((*c).ysize as c_long);
                    if sd >= 0 && (sd as usize) <= LINBUF_SIZE && len > 0 {
                        let len = (len as usize).min(LINBUF_SIZE - sd as usize);
                        let lin = addr_of_mut!(s.cin.linbuf) as *mut byte;
                        std::ptr::copy(lin, lin.add(sd as usize), len);
                    }
                }
                (*c).numQuads += 1;
                (*c).dirty = QTRUE as qboolean;
            }
            ROQ_CODEBOOK => {
                decodeCodeBook(s, framedata, (*c).roq_flags as u16);
            }
            ZA_SOUND_MONO => {
                if (*c).silent == 0 {
                    // 2 shorts out per byte in: at most 16384 bytes for sbuf
                    let n = ((*c).RoQFrameSize as usize).min(avail).min(sbuf.len() / 2);
                    ssize = RllDecodeMonoToStereo(s, 
                        framedata,
                        sbuf.as_mut_ptr(),
                        n as c_uint,
                        0,
                        (*c).roq_flags as u16,
                    ) as c_int;
                    S_RawSamples(ssize, 22050, 2, 1, sbuf.as_ptr() as *const byte, 1.0f32);
                }
            }
            ZA_SOUND_STEREO => {
                if (*c).silent == 0 {
                    if (*c).numQuads == -1 {
                        S_Update();
                        S_RawSamplesStartNow();
                    }
                    // reads and writes the size rounded up to even
                    let n = ((*c).RoQFrameSize as usize).min(avail & !1).min(sbuf.len());
                    ssize = RllDecodeStereoToStereo(s, 
                        framedata,
                        sbuf.as_mut_ptr(),
                        n as c_uint,
                        0,
                        (*c).roq_flags as u16,
                    ) as c_int;
                    S_RawSamples(ssize, 22050, 2, 2, sbuf.as_ptr() as *const byte, 1.0f32);
                }
            }
            ROQ_QUAD_INFO => {
                if (*c).numQuads == -1 {
                    if avail >= 8 {
                        readQuadInfo(s, framedata);
                        setupQuad(s, 0, 0);
                    }
                    // we need to use CL_ScaledMilliseconds because of the smp mode calls from the renderer
                    (*c).lastTime = c_ftou(scaled_time());
                    (*c).startTime = (*c).lastTime;
                }
                if (*c).numQuads != 1 {
                    (*c).numQuads = 0;
                }
            }
            ROQ_PACKET => {
                (*c).inMemory = (*c).roq_flags as qboolean;
                (*c).RoQFrameSize = 0; // for header
            }
            ROQ_QUAD_HANG => {
                (*c).RoQFrameSize = 0;
            }
            ROQ_QUAD_JPEG => {}
            _ => {
                (*c).status = FMV_EOF;
            }
        }
        //
        // read in next frame data
        //
        if RoQ_atEnd(s, c) {
            return;
        }

        fo = fo.wrapping_add((*c).RoQFrameSize as usize);
        if fo > FILE_SIZE || FILE_SIZE - fo < 8 {
            // the header is past s.cin.file's end
            (*c).status = FMV_EOF;
            return;
        }
        let f = |i: usize| s.cin.file[fo + i] as c_int;
        (*c).roq_id = (f(0) + f(1) * 256) as c_uint;
        (*c).RoQFrameSize = (f(2) + f(3) * 256 + f(4) * 65536) as c_uint;
        (*c).roq_flags = (f(6) + f(7) * 256) as c_long;
        (*c).roqF0 = s.cin.file[fo + 7] as c_char as c_long;
        (*c).roqF1 = s.cin.file[fo + 6] as c_char as c_long;

        if (*c).RoQFrameSize > 65536 || (*c).roq_id == 0x1084 {
            com_dprintf!(c!("roq_size>65536||roq_id==0x1084\n"));
            (*c).status = FMV_EOF;
            if (*c).looping != 0 {
                RoQReset(s);
            }
            return;
        }
        if (*c).inMemory != 0 && (*c).status != FMV_EOF {
            (*c).inMemory -= 1;
            fo += 8;
            continue; // goto redump
        }
        break;
    }
    //
    // one more frame hits the dust
    //
    (*c).RoQPlayed = (*c).RoQPlayed.wrapping_add((*c).RoQFrameSize.wrapping_add(8) as c_long);
}

pub unsafe fn RoQ_init(s: &mut Cinematics) {
    let c = cur(s);
    // we need to use CL_ScaledMilliseconds because of the smp mode calls from the renderer
    (*c).lastTime = c_ftou(scaled_time());
    (*c).startTime = (*c).lastTime;

    (*c).RoQPlayed = 24;

    /*	get frame rate */
    (*c).roqFPS = s.cin.file[6] as c_long + s.cin.file[7] as c_long * 256;

    if (*c).roqFPS == 0 {
        (*c).roqFPS = 30;
    }

    (*c).numQuads = -1;

    (*c).roq_id = s.cin.file[8] as c_uint + s.cin.file[9] as c_uint * 256;
    (*c).RoQFrameSize = s.cin.file[10] as c_uint + s.cin.file[11] as c_uint * 256 + s.cin.file[12] as c_uint * 65536;
    (*c).roq_flags = s.cin.file[14] as c_long + s.cin.file[15] as c_long * 256;

    // the C returns here when RoQFrameSize > 65536 || !RoQFrameSize: the
    // end of the function anyway
}

pub unsafe fn RoQShutdown(s: &mut Cinematics) {
    let c = cur(s);

    if (*c).buf.is_null() {
        return;
    }

    if (*c).status == FMV_IDLE {
        return;
    }
    com_dprintf!(c!("finished cinematic\n"));
    (*c).status = FMV_IDLE;

    if (*c).iFile != 0 {
        FS_FCloseFile((*c).iFile);
        (*c).iFile = 0;
    }

    if (*c).alterGameState != 0 {
        client!().cls.state = CA_DISCONNECTED;
        // we can't just do a vstr nextmap, because
        // if we are aborting the intro cinematic with
        // a devmap command, nextmap would be valid by
        // the time it was referenced
        let nextmap = Cvar_VariableString(c!("nextmap"));
        if *nextmap != 0 {
            Cbuf_ExecuteText(EXEC_APPEND as c_int, va!(c!("%s\n"), nextmap));
            Cvar_Set(c!("nextmap"), c!(""));
        }
        s.CL_handle = -1;
    }
    (*c).fileName[0] = 0;
    s.currentHandle = -1;
}

/// SCR_StopCinematic
pub unsafe fn CIN_StopCinematic(handle: c_int) -> e_status {
    stop_cinematic(CIN.get(), handle)
}

unsafe fn stop_cinematic(s: &mut Cinematics, handle: c_int) -> e_status {
    if handle < 0 || handle >= MAX_VIDEO_HANDLES || s.cinTable[handle as usize].status == FMV_EOF {
        return FMV_EOF;
    }
    s.currentHandle = handle;
    let c = cur(s);

    com_dprintf!(c!("trFMV::stop(), closing %s\n"), (*c).fileName.as_ptr());

    if (*c).buf.is_null() {
        return FMV_EOF;
    }

    if (*c).alterGameState != 0 && client!().cls.state != CA_CINEMATIC {
        return (*c).status;
    }
    (*c).status = FMV_EOF;
    RoQShutdown(s);

    FMV_EOF
}

/// SCR_RunCinematic: fetch and decompress the pending frame
pub unsafe extern "C" fn CIN_RunCinematic(handle: c_int) -> e_status {
    run_cinematic(CIN.get(), handle)
}

unsafe fn run_cinematic(s: &mut Cinematics, handle: c_int) -> e_status {
    // bk001204 - init
    let mut start: c_int;
    let thisTime: c_int;

    if handle < 0 || handle >= MAX_VIDEO_HANDLES || s.cinTable[handle as usize].status == FMV_EOF {
        return FMV_EOF;
    }

    if s.cin.currentHandle != handle {
        s.currentHandle = handle;
        s.cin.currentHandle = s.currentHandle;
        s.cinTable[s.currentHandle as usize].status = FMV_EOF;
        RoQReset(s);
    }

    if s.cinTable[handle as usize].playonwalls < -1 {
        return s.cinTable[handle as usize].status;
    }

    s.currentHandle = handle;
    let c = cur(s);

    if (*c).alterGameState != 0 && client!().cls.state != CA_CINEMATIC {
        return (*c).status;
    }

    if (*c).status == FMV_IDLE {
        return (*c).status;
    }

    // we need to use CL_ScaledMilliseconds because of the smp mode calls from the renderer
    thisTime = c_ftoi(scaled_time());
    if (*c).shader != 0 && ((thisTime as c_uint).wrapping_sub((*c).lastTime) as c_int).wrapping_abs() > 100 {
        (*c).startTime = (*c).startTime.wrapping_add((thisTime as c_uint).wrapping_sub((*c).lastTime));
    }
    // we need to use CL_ScaledMilliseconds because of the smp mode calls from the renderer
    (*c).tfps = c_ftol(((scaled_time() - (*c).startTime as f32) * 3.0f32) / 100.0f32);

    start = (*c).startTime as c_int;
    while (*c).tfps != (*c).numQuads && (*c).status == FMV_PLAY {
        RoQInterrupt(s);
        if start as c_uint != (*c).startTime {
            // we need to use CL_ScaledMilliseconds because of the smp mode calls from the renderer
            (*c).tfps = c_ftol(((scaled_time() - (*c).startTime as f32) * 3.0f32) / 100.0f32);
            start = (*c).startTime as c_int;
        }
    }

    (*c).lastTime = thisTime as c_uint;

    if (*c).status == FMV_LOOPED {
        (*c).status = FMV_PLAY;
    }

    if (*c).status == FMV_EOF {
        if (*c).looping != 0 {
            RoQReset(s);
        } else {
            RoQShutdown(s);
        }
    }

    if s.currentHandle < 0 {
        // RoQShutdown ended it: the C reads s.cinTable[-1] (module doc)
        return s.cinTable[handle as usize].status;
    }
    (*cur(s)).status
}

/// CL_PlayCinematic
pub unsafe extern "C" fn CIN_PlayCinematic(
    arg: *const c_char,
    x: c_int,
    y: c_int,
    w: c_int,
    h: c_int,
    systemBits: c_int,
) -> c_int {
    let mut s = CIN.get();
    let RoQID: u16;
    let mut name = [0 as c_char; MAX_OSPATH as usize];

    if strstr(arg, c!("/")).is_null() && strstr(arg, c!("\\")).is_null() {
        com_sprintf!(name.as_mut_ptr(), name.len() as c_int, c!("video/%s"), arg);
    } else {
        com_sprintf!(name.as_mut_ptr(), name.len() as c_int, c!("%s"), arg);
    }

    if systemBits & CIN_system == 0 {
        for i in 0..MAX_VIDEO_HANDLES {
            if strcmp(s.cinTable[i as usize].fileName.as_ptr(), name.as_ptr()) == 0 {
                return i;
            }
        }
    }

    com_dprintf!(c!("SCR_PlayCinematic( %s )\n"), arg);

    std::ptr::write_bytes(addr_of_mut!(s.cin), 0, 1);
    s.currentHandle = CIN_HandleForVideo(s);
    let mut c = cur(s);

    s.cin.currentHandle = s.currentHandle;

    strcpy_bounded((*c).fileName.as_mut_ptr(), name.as_ptr(), MAX_OSPATH as usize);

    (*c).ROQSize = 0;
    (*c).ROQSize = FS_FOpenFileRead((*c).fileName.as_ptr(), addr_of_mut!((*c).iFile), QTRUE) as c_long;

    if (*c).ROQSize <= 0 {
        com_dprintf!(c!("play(%s), ROQSize<=0\n"), arg);
        (*c).fileName[0] = 0;
        return -1;
    }

    set_extents(s, s.currentHandle, x, y, w, h);
    set_looping(s, s.currentHandle, (systemBits & CIN_loop != 0) as qboolean);

    (*c).CIN_HEIGHT = DEFAULT_CIN_HEIGHT;
    (*c).CIN_WIDTH = DEFAULT_CIN_WIDTH;
    (*c).holdAtEnd = (systemBits & CIN_hold != 0) as qboolean;
    (*c).alterGameState = (systemBits & CIN_system != 0) as qboolean;
    (*c).playonwalls = 1;
    (*c).silent = (systemBits & CIN_silent != 0) as qboolean;
    (*c).shader = (systemBits & CIN_shader != 0) as qboolean;

    if (*c).alterGameState != 0 {
        // close the menu: the UI can call back into the cinematics
        if !client!().uivm.is_null() {
            vm_call(client!().uivm, UI_SET_ACTIVE_MENU as c_int, &[UIMENU_NONE as c_int]);
        }
        s = CIN.get();
        c = cur(s);
    } else {
        (*c).playonwalls = cl_inGameVideo.get().integer();
    }

    initRoQ(s);

    FS_Read(addr_of_mut!(s.cin.file) as *mut c_void, 16, (*c).iFile);

    RoQID = (s.cin.file[0] as c_int + s.cin.file[1] as c_int * 256) as u16;
    if RoQID == 0x1084 {
        RoQ_init(s);

        (*c).status = FMV_PLAY;
        com_dprintf!(c!("trFMV::play(), playing %s\n"), arg);

        if (*c).alterGameState != 0 {
            client!().cls.state = CA_CINEMATIC;
        }

        Con_Close();

        S_RawSamplesStartNow();

        return s.currentHandle;
    }
    com_dprintf!(c!("trFMV::play(), invalid RoQ ID\n"));

    RoQShutdown(s);
    -1
}

pub unsafe fn CIN_SetExtents(handle: c_int, x: c_int, y: c_int, w: c_int, h: c_int) {
    set_extents(CIN.get(), handle, x, y, w, h)
}

fn set_extents(s: &mut Cinematics, handle: c_int, x: c_int, y: c_int, w: c_int, h: c_int) {
    if handle < 0 || handle >= MAX_VIDEO_HANDLES || s.cinTable[handle as usize].status == FMV_EOF {
        return;
    }
    let c = &mut s.cinTable[handle as usize];
    c.xpos = x;
    c.ypos = y;
    c.width = w;
    c.height = h;
    c.dirty = QTRUE as qboolean;
}

pub unsafe fn CIN_SetLooping(handle: c_int, loop_: qboolean) {
    set_looping(CIN.get(), handle, loop_)
}

fn set_looping(s: &mut Cinematics, handle: c_int, loop_: qboolean) {
    if handle < 0 || handle >= MAX_VIDEO_HANDLES || s.cinTable[handle as usize].status == FMV_EOF {
        return;
    }
    s.cinTable[handle as usize].looping = loop_;
}

/// A byte of s.cin.linbuf at `off`, 0 outside it (CIN_DrawCinematic's
/// downsampling, see the module doc)
#[inline]
unsafe fn linbuf_u8(s: &Cinematics, off: isize) -> c_int {
    if off >= 0 && (off as usize) < LINBUF_SIZE {
        s.cin.linbuf[off as usize] as c_int
    } else {
        0
    }
}

/// SCR_DrawCinematic
pub unsafe fn CIN_DrawCinematic(handle: c_int) {
    draw_cinematic(CIN.get(), handle)
}

unsafe fn draw_cinematic(s: &mut Cinematics, handle: c_int) {
    if handle < 0 || handle >= MAX_VIDEO_HANDLES || s.cinTable[handle as usize].status == FMV_EOF {
        return;
    }
    let c = addr_of_mut!(s.cinTable[handle as usize]);

    if (*c).buf.is_null() {
        return;
    }

    let mut x = (*c).xpos as f32;
    let mut y = (*c).ypos as f32;
    let mut w = (*c).width as f32;
    let mut h = (*c).height as f32;
    let buf: *mut byte = (*c).buf;
    SCR_AdjustFrom640(&mut x, &mut y, &mut w, &mut h);

    if (*c).dirty != 0 && ((*c).CIN_WIDTH as c_long != (*c).drawX || (*c).CIN_HEIGHT as c_long != (*c).drawY) {
        let xm: c_int = (*c).CIN_WIDTH / 256;
        let ym: c_int = (*c).CIN_HEIGHT / 256;
        let mut ll: c_int = 8;
        if (*c).CIN_WIDTH == 512 {
            ll = 9;
        }

        // buf3 = (int *)buf, read through linbuf_u8
        let b3 = (buf as isize).wrapping_sub(addr_of!(s.cin.linbuf) as isize);
        let buf2 = Hunk_AllocateTempMemory(256 * 256 * 4) as *mut c_int;
        if xm == 2 && ym == 2 {
            let mut bc2 = buf2 as *mut byte;
            for iy in 0..256 {
                let iiy: c_int = iy << 12;
                let mut ix: c_int = 0;
                while ix < 2048 {
                    for ic in ix..(ix + 4) {
                        let at = |o: c_int| linbuf_u8(s, b3.wrapping_add(o as isize));
                        *bc2 = ((at(iiy + ic) + at(iiy + 4 + ic) + at(iiy + 2048 + ic) + at(iiy + 2048 + 4 + ic)) >> 2)
                            as byte;
                        bc2 = bc2.add(1);
                    }
                    ix += 8;
                }
            }
        } else if xm == 2 && ym == 1 {
            let mut bc2 = buf2 as *mut byte;
            for iy in 0..256 {
                let iiy: c_int = iy << 11;
                let mut ix: c_int = 0;
                while ix < 2048 {
                    for ic in ix..(ix + 4) {
                        let at = |o: c_int| linbuf_u8(s, b3.wrapping_add(o as isize));
                        *bc2 = ((at(iiy + ic) + at(iiy + 4 + ic)) >> 1) as byte;
                        bc2 = bc2.add(1);
                    }
                    ix += 8;
                }
            }
        } else {
            for iy in 0..256 as c_int {
                for ix in 0..256 as c_int {
                    let k = (iy.wrapping_mul(ym) << ll).wrapping_add(ix.wrapping_mul(xm)) as isize * 4;
                    let mut v = [0u8; 4];
                    for (n, b) in v.iter_mut().enumerate() {
                        *b = linbuf_u8(s, b3.wrapping_add(k + n as isize)) as u8;
                    }
                    *buf2.add(((iy << 8) + ix) as usize) = c_int::from_ne_bytes(v);
                }
            }
        }
        if let Some(f) = client!().re.DrawStretchRaw {
            f(c_ftoi(x), c_ftoi(y), c_ftoi(w), c_ftoi(h), 256, 256, buf2 as *const byte, handle, QTRUE as qboolean);
        }
        (*c).dirty = QFALSE as qboolean;
        Hunk_FreeTempMemory(buf2 as *mut c_void);
        return;
    }

    if let Some(f) = client!().re.DrawStretchRaw {
        f(
            c_ftoi(x),
            c_ftoi(y),
            c_ftoi(w),
            c_ftoi(h),
            (*c).drawX as c_int,
            (*c).drawY as c_int,
            buf,
            handle,
            (*c).dirty,
        );
    }
    (*c).dirty = QFALSE as qboolean;
}

pub unsafe extern "C" fn CL_PlayCinematic_f() {
    let mut bits: c_int = CIN_system;

    com_dprintf!(c!("CL_PlayCinematic_f\n"));
    if client!().cls.state == CA_CINEMATIC {
        SCR_StopCinematic();
    }

    let arg = Cmd_Argv(1);
    let s = Cmd_Argv(2);

    if (!s.is_null() && *s == b'1' as c_char)
        || Q_stricmp(arg, c!("demoend.roq")) == 0
        || Q_stricmp(arg, c!("end.roq")) == 0
    {
        bits |= CIN_hold;
    }
    if !s.is_null() && *s == b'2' as c_char {
        bits |= CIN_loop;
    }

    S_StopAllSounds();

    let handle = CIN_PlayCinematic(arg, 0, 0, SCREEN_WIDTH, SCREEN_HEIGHT, bits);
    let s = CIN.get();
    s.CL_handle = handle;
    if s.CL_handle >= 0 {
        loop {
            scr_run_cinematic(s);
            // wait for first frame (load codebook and sound); the C reads
            // s.cinTable[-1] once the video has ended (module doc)
            if !(0..MAX_VIDEO_HANDLES).contains(&s.currentHandle) {
                break;
            }
            let c = cur(s);
            if !((*c).buf.is_null() && (*c).status == FMV_PLAY) {
                break;
            }
        }
    }
}

pub unsafe fn SCR_DrawCinematic() {
    let s = CIN.get();
    if s.CL_handle >= 0 && s.CL_handle < MAX_VIDEO_HANDLES {
        draw_cinematic(s, s.CL_handle);
    }
}

pub unsafe fn SCR_RunCinematic() {
    scr_run_cinematic(CIN.get())
}

unsafe fn scr_run_cinematic(s: &mut Cinematics) {
    if s.CL_handle >= 0 && s.CL_handle < MAX_VIDEO_HANDLES {
        run_cinematic(s, s.CL_handle);
    }
}

pub unsafe fn SCR_StopCinematic() {
    let s = CIN.get();
    if s.CL_handle >= 0 && s.CL_handle < MAX_VIDEO_HANDLES {
        stop_cinematic(s, s.CL_handle);
        S_StopAllSounds();
        s.CL_handle = -1;
    }
}

pub unsafe extern "C" fn CIN_UploadCinematic(handle: c_int) {
    let s = CIN.get();
    if handle >= 0 && handle < MAX_VIDEO_HANDLES {
        let c = addr_of_mut!(s.cinTable[handle as usize]);
        if (*c).buf.is_null() {
            return;
        }
        if (*c).playonwalls <= 0 && (*c).dirty != 0 {
            if (*c).playonwalls == 0 {
                (*c).playonwalls = -1;
            } else if (*c).playonwalls == -1 {
                (*c).playonwalls = -2;
            } else {
                (*c).dirty = QFALSE as qboolean;
            }
        }
        if let Some(f) = client!().re.UploadCinematic {
            f(256, 256, 256, 256, (*c).buf, handle, (*c).dirty);
        }
        if cl_inGameVideo.get().integer() == 0 && (*c).playonwalls == 1 {
            (*c).playonwalls -= 1;
        }
    }
}
