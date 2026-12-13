//! RoQ decoding (cl_cin.c's decoder): VQ-coded frames and RLL-coded sound,
//! in safe Rust. cl_cin.rs reads the chunks and drives this; the frames it
//! draws are slices of [`Roq::frames`].
//!
//! The pixels are those of the 32-bit 1.32 game, which decodes every RoQ
//! at 32 bits per pixel and normal height:
//! - Two frames sit back to back in one buffer, the second `delta` bytes
//!   in. Even frames decode into the first and odd frames into the second;
//!   motion compensation copies from the other one. The C stores the
//!   motion offsets in an `unsigned int`, which the 32-bit game wrapped:
//!   [`Roq::frame`] sign-extends them. (The tree's 64-bit C zero-extended
//!   them and read ~4 GB away.)
//! - Blocks are copied 8 bytes (two pixels) at a time, in the C's order;
//!   a copy whose source or destination falls outside the buffer is
//!   skipped, where the C wrote or read past it.
//! - A frame's quad list is built once per picture size (setupQuad's
//!   `recurseQuad`): each 8x8 cell, then its four 4x4 cells. Entries past
//!   the end are `None`, the C's NULL that ends a frame.
//! - A frame or codebook that runs past the 64 KB chunk buffer stops
//!   there; the C read on into whatever followed it.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later; the C is
//! Copyright (C) 1999-2005 Id Software, Inc.

/// The frame buffer: two 512x512 frames of 32-bit pixels (s.cin.linbuf)
const FRAMES_SIZE: usize = 512 * 512 * 4 * 2;
/// The entries of a quad list (s.cin.qStatus[n])
const QUADS: usize = 32768;

/// The decoder's state: cl_cin.c's s.cin and vq tables, and the picture
/// size readQuadInfo kept in the video's cin_cache
#[derive(Clone)]
pub struct Roq {
    /// both frames, the second at `delta`
    pub frames: Vec<u8>,
    /// the 2x2 cells as decoded, the 4x4 cells, and the 4x4 cells doubled
    vq2: [[u32; 4]; 256],
    vq4: [[u32; 16]; 256],
    vq8: [[u32; 64]; 256],
    /// each frame's cells, as offsets into `frames`
    quads: [Vec<Option<isize>>; 2],
    /// the size the quad lists were built for
    quads_for: (u32, u32),
    pub xsize: u32,
    pub ysize: u32,
    /// bytes per line, and the offset of the second frame
    spl: i64,
    pub delta: i64,
    yuv: YuvTables,
}

#[derive(Clone)]
struct YuvTables {
    yy: [i64; 256],
    ub: [i64; 256],
    ug: [i64; 256],
    vg: [i64; 256],
    vr: [i64; 256],
}

/// ROQ_GenYUVTables, in f32 as the C computes it
fn yuv_tables() -> YuvTables {
    let t_ub: f32 = (1.77200f32 / 2.0) * 64.0 + 0.5;
    let t_vr: f32 = (1.40200f32 / 2.0) * 64.0 + 0.5;
    let t_ug: f32 = (0.34414f32 / 2.0) * 64.0 + 0.5;
    let t_vg: f32 = (0.71414f32 / 2.0) * 64.0 + 0.5;
    let mut t = YuvTables { yy: [0; 256], ub: [0; 256], ug: [0; 256], vg: [0; 256], vr: [0; 256] };
    for i in 0..256i64 {
        let x = (2 * i - 255) as f32;
        t.ub[i as usize] = (t_ub * x + 32.0) as i64;
        t.vr[i as usize] = (t_vr * x + 32.0) as i64;
        t.ug[i as usize] = (-t_ug * x) as i64;
        t.vg[i as usize] = (-t_vg * x + 32.0) as i64;
        t.yy[i as usize] = (i << 6) | (i >> 2);
    }
    t
}

impl YuvTables {
    /// yuv_to_rgb24: a little-endian RGBA pixel
    fn rgb(&self, y: u8, u: u8, v: u8) -> u32 {
        let yy = self.yy[y as usize];
        let r = ((yy + self.vr[v as usize]) >> 6).clamp(0, 255);
        let g = ((yy + self.ug[u as usize] + self.vg[v as usize]) >> 6).clamp(0, 255);
        let b = ((yy + self.ub[u as usize]) >> 6).clamp(0, 255);
        (r | (g << 8) | (b << 16) | (255 << 24)) as u32
    }
}

impl Roq {
    pub const fn new() -> Roq {
        Roq {
            frames: Vec::new(),
            vq2: [[0; 4]; 256],
            vq4: [[0; 16]; 256],
            vq8: [[0; 64]; 256],
            quads: [Vec::new(), Vec::new()],
            quads_for: (0, 0),
            xsize: 0,
            ysize: 0,
            spl: 0,
            delta: 0,
            yuv: YuvTables { yy: [0; 256], ub: [0; 256], ug: [0; 256], vg: [0; 256], vr: [0; 256] },
        }
    }

    /// A new video (CIN_PlayCinematic clears s.cin): blank frames, no quad
    /// lists. The codebooks are kept, as the C's static vq tables are.
    pub fn reset(&mut self) {
        self.frames.clear();
        self.frames.resize(FRAMES_SIZE, 0);
        for q in &mut self.quads {
            q.clear();
            q.resize(QUADS, None);
        }
        self.quads_for = (0, 0);
        self.xsize = 0;
        self.ysize = 0;
        self.spl = 0;
        self.delta = 0;
        self.yuv = yuv_tables();
    }

    /// A ROQ_QUAD_INFO chunk (its first 8 bytes): readQuadInfo's size, and
    /// setupQuad's quad lists for it
    pub fn quad_info(&mut self, d: &[u8; 8]) {
        self.xsize = d[0] as u32 + d[1] as u32 * 256;
        self.ysize = d[2] as u32 + d[3] as u32 * 256;
        self.spl = self.xsize as i64 * 4;
        self.delta = self.ysize as i64 * self.spl;
        self.setup_quads();
    }

    fn setup_quads(&mut self) {
        if (self.xsize, self.ysize) == self.quads_for {
            return;
        }
        self.quads_for = (self.xsize, self.ysize);
        let mut on = 0;
        for y in (0..self.ysize as i64).step_by(16) {
            for x in (0..self.xsize as i64).step_by(16) {
                self.recurse_quad(x, y, 16, &mut on);
            }
        }
        // the C's end-of-quads markers: 64 entries from the cell count
        let mut n = (self.xsize.wrapping_mul(self.ysize) / 16) as i64;
        n += n / 4 + 64;
        for i in (n - 64).max(0)..n.min(QUADS as i64) {
            self.quads[0][i as usize] = None;
            self.quads[1][i as usize] = None;
        }
    }

    fn recurse_quad(&mut self, x: i64, y: i64, size: i64, on: &mut i64) {
        if x + size <= self.xsize as i64 && y + size <= self.ysize as i64 && size <= 8 {
            let off = y * self.spl + x * 4;
            if (0..QUADS as i64).contains(on) {
                self.quads[0][*on as usize] = Some(off as isize);
                self.quads[1][*on as usize] = Some((off + self.delta) as isize);
            }
            *on += 1;
        }
        if size != 4 {
            let h = size / 2;
            self.recurse_quad(x, y, h, on);
            self.recurse_quad(x + h, y, h, on);
            self.recurse_quad(x, y + h, h, on);
            self.recurse_quad(x + h, y + h, h, on);
        }
    }

    /// A ROQ_CODEBOOK chunk (decodeCodeBook): `flags` holds the counts of
    /// 2x2 and 4x4 cells. Nothing is decoded if it runs past `d`.
    pub fn codebook(&mut self, d: &[u8], flags: u16) {
        let (two, four) = match flags {
            0 => (256, 256),
            f => (if f >> 8 == 0 { 256 } else { (f >> 8) as usize }, (f & 0xff) as usize),
        };
        let Some(d) = d.get(..two * 6 + four * 4) else { return };
        let (cells2, cells4) = d.split_at(two * 6);
        for (cell, b) in self.vq2.iter_mut().zip(cells2.chunks_exact(6)) {
            // four luma samples, then the C's (u, v) argument order
            for (px, &y) in cell.iter_mut().zip(&b[..4]) {
                *px = self.yuv.rgb(y, b[4], b[5]);
            }
        }
        // each 4x4 cell is two pairs of 2x2 cells, a pair per two lines
        for (half, ab) in cells4.chunks_exact(2).enumerate() {
            let (a, b) = (self.vq2[ab[0] as usize], self.vq2[ab[1] as usize]);
            let (cell, pair) = (half / 2, half % 2);
            for r in 0..2 {
                let line = [a[2 * r], a[2 * r + 1], b[2 * r], b[2 * r + 1]];
                let row = pair * 2 + r;
                self.vq4[cell][row * 4..row * 4 + 4].copy_from_slice(&line);
                let doubled = line.map(|p| [p, p]).concat();
                for row8 in [row * 2, row * 2 + 1] {
                    self.vq8[cell][row8 * 8..row8 * 8 + 8].copy_from_slice(&doubled);
                }
            }
        }
    }

    /// Two pixels at `dst`, skipped outside the buffer
    fn put2(&mut self, dst: isize, px: &[u32]) {
        if let Some(out) = range(dst).and_then(|r| self.frames.get_mut(r)) {
            out[..4].copy_from_slice(&px[0].to_le_bytes());
            out[4..].copy_from_slice(&px[1].to_le_bytes());
        }
    }

    /// Two pixels from `src` to `dst`, skipped unless both are inside
    fn move2(&mut self, src: isize, dst: isize) {
        if let (Some(s), Some(d)) = (range(src), range(dst)) {
            if s.end <= self.frames.len() && d.end <= self.frames.len() {
                self.frames.copy_within(s, d.start);
            }
        }
    }

    /// A `size`-pixel square from `src`, a cell's pixels line by line
    fn blit(&mut self, px: &[u32], size: usize, dst: isize, dspl: isize) {
        for row in 0..size {
            for k in 0..size / 2 {
                let at = dst.wrapping_add(dspl.wrapping_mul(row as isize)).wrapping_add(8 * k as isize);
                self.put2(at, &px[row * size + 2 * k..]);
            }
        }
    }

    /// A `size`-pixel square moved from `src` to `dst`
    fn motion(&mut self, src: isize, dst: isize, size: usize, dspl: isize) {
        for row in 0..size {
            let line = dspl.wrapping_mul(row as isize);
            for k in 0..size / 2 {
                let o = line.wrapping_add(8 * k as isize);
                self.move2(src.wrapping_add(o), dst.wrapping_add(o));
            }
        }
    }

    /// A ROQ_QUAD_VQ chunk (blitVQQuad32fs): the next frame, into the
    /// second buffer when `odd`. `dx`, `dy` are the chunk's motion bias.
    pub fn frame(&mut self, d: &[u8], odd: bool, dx: i64, dy: i64) {
        // RoQPrepMcomp: the source offset of each motion code
        let base = if odd { -self.delta } else { self.delta };
        let (mut i, mut j) = (self.spl, 4i64);
        if self.xsize == self.ysize.wrapping_mul(4) {
            i = i.wrapping_add(i);
            j += j;
        }
        let mut mcomp = [0isize; 256];
        for y in 0..16i64 {
            let ty = (y + dy - 8).wrapping_mul(i);
            for x in 0..16i64 {
                let tx = (x + dx - 8).wrapping_mul(j);
                // the C's unsigned int, sign-extended as the 32-bit game did
                mcomp[(x * 16 + y) as usize] = base.wrapping_sub(ty.wrapping_add(tx)) as u32 as i32 as isize;
            }
        }

        let quads = if odd { 1 } else { 0 };
        let spl = self.spl as i32;
        let dspl = (spl >> 3) as isize * 8;
        let mut pos = 0usize;
        let mut newd = 0u32;
        let mut celdata = 0u16;
        let mut index = 0usize;
        // the next two code bits; None past the data
        let mut code = |pos: &mut usize| -> Option<u16> {
            if newd == 0 {
                newd = 7;
                celdata = u16::from_le_bytes([*d.get(*pos)?, *d.get(*pos + 1)?]);
                *pos += 2;
            } else {
                newd -= 1;
            }
            let c = celdata & 0xc000;
            celdata <<= 2;
            Some(c)
        };

        loop {
            let Some(c) = code(&mut pos) else { return };
            match c {
                0x8000 => {
                    // an 8x8 codebook cell
                    let Some(&b) = d.get(pos) else { return };
                    let Some(&st) = self.quads[quads].get(index) else { return };
                    if let Some(st) = st {
                        let px = self.vq8[b as usize];
                        self.blit(&px, 8, st, dspl);
                    }
                    pos += 1;
                    index += 5;
                }
                0xc000 => {
                    // split into four 4x4 cells
                    index += 1;
                    for _ in 0..4 {
                        let Some(c) = code(&mut pos) else { return };
                        match c {
                            0x8000 => {
                                let Some(&b) = d.get(pos) else { return };
                                let Some(&st) = self.quads[quads].get(index) else { return };
                                if let Some(st) = st {
                                    let px = self.vq4[b as usize];
                                    self.blit(&px, 4, st, dspl);
                                }
                                pos += 1;
                            }
                            0xc000 => {
                                // four 2x2 codebook cells
                                let Some(&st) = self.quads[quads].get(index) else { return };
                                let row2 = spl.wrapping_mul(2) as isize;
                                for off in [0, 8, row2, row2.wrapping_add(8)] {
                                    let Some(&b) = d.get(pos) else { return };
                                    if let Some(st) = st {
                                        let px = self.vq2[b as usize];
                                        self.blit(&px, 2, st.wrapping_add(off), dspl);
                                    }
                                    pos += 1;
                                }
                            }
                            0x4000 => {
                                let Some(&b) = d.get(pos) else { return };
                                let Some(&st) = self.quads[quads].get(index) else { return };
                                if let Some(st) = st {
                                    self.motion(st.wrapping_add(mcomp[b as usize]), st, 4, dspl);
                                }
                                pos += 1;
                            }
                            _ => {}
                        }
                        index += 1;
                    }
                }
                0x4000 => {
                    // an 8x8 cell from the other frame
                    let Some(&b) = d.get(pos) else { return };
                    let Some(&st) = self.quads[quads].get(index) else { return };
                    if let Some(st) = st {
                        self.motion(st.wrapping_add(mcomp[b as usize]), st, 8, dspl);
                    }
                    pos += 1;
                    index += 5;
                }
                _ => index += 5,
            }
            if !matches!(self.quads[quads].get(index), Some(Some(_))) {
                return;
            }
        }
    }

    /// After the first frame: the C copies it into the second buffer
    pub fn copy_first(&mut self) {
        let len = self.spl.wrapping_mul(self.ysize as i64);
        let sd = self.delta;
        if sd >= 0 && sd as usize <= self.frames.len() && len > 0 {
            let len = (len as usize).min(self.frames.len() - sd as usize);
            self.frames.copy_within(..len, sd as usize);
        }
    }
}

/// The 8 bytes at `off`, as a range if it is not negative
fn range(off: isize) -> Option<std::ops::Range<usize>> {
    (off >= 0).then(|| off as usize..(off as usize).saturating_add(8))
}

/// RllSetupTable's square table: a sound delta
fn sqr(b: u8) -> i16 {
    let z = (b & 0x7f) as i16;
    if b < 128 {
        z * z
    } else {
        -(z * z)
    }
}

/// RllDecodeMonoToStereo (unsigned output): each byte gives a sample,
/// written to both channels
pub fn rll_mono(d: &[u8], flag: u16) -> Vec<i16> {
    let mut prev = flag as i16;
    d.iter()
        .flat_map(|&b| {
            prev = prev.wrapping_add(sqr(b));
            [prev, prev]
        })
        .collect()
}

/// RllDecodeStereoToStereo (unsigned output): each pair of bytes gives a
/// left and a right sample
pub fn rll_stereo(d: &[u8], flag: u16) -> Vec<i16> {
    let (mut l, mut r) = ((flag & 0xff00) as i16, ((flag & 0xff) << 8) as i16);
    d.chunks_exact(2)
        .flat_map(|p| {
            l = l.wrapping_add(sqr(p[0]));
            r = r.wrapping_add(sqr(p[1]));
            [l, r]
        })
        .collect()
}
