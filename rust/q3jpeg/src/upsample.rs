//! Upsampling (jdsample.c, with jdmainct.c's rows above the top and below
//! the bottom) and YCbCr to RGB (jdcolor.c), one output row at a time.

/// A component's samples after the IDCT: whole blocks, `stride` wide; the
/// real samples are the first `width` x `height` (downsampled_width and
/// downsampled_height)
pub(crate) struct Plane {
    pub(crate) data: Vec<u8>,
    pub(crate) stride: usize,
    pub(crate) width: usize,
    pub(crate) height: usize,
}

impl Plane {
    fn row(&self, y: usize) -> &[u8] {
        &self.data[y * self.stride..(y + 1) * self.stride]
    }
}

/// jinit_upsampler's choice for a component
#[derive(Clone, Copy)]
pub(crate) enum Method {
    Fullsize,
    H2v1Fancy,
    H2v1,
    H2v2Fancy,
    H2v2,
    Int { h: usize, v: usize },
}

/// jinit_upsampler's choice (do_fancy_upsampling is TRUE and the IDCT is
/// unscaled); None: a fractional ratio
pub(crate) fn select(h: usize, v: usize, max_h: usize, max_v: usize, downsampled_width: usize) -> Option<Method> {
    Some(if h == max_h && v == max_v {
        Method::Fullsize
    } else if h * 2 == max_h && v == max_v {
        if downsampled_width > 2 {
            Method::H2v1Fancy
        } else {
            Method::H2v1
        }
    } else if h * 2 == max_h && v * 2 == max_v {
        if downsampled_width > 2 {
            Method::H2v2Fancy
        } else {
            Method::H2v2
        }
    } else if max_h.is_multiple_of(h) && max_v.is_multiple_of(v) {
        Method::Int { h: max_h / h, v: max_v / v }
    } else {
        return None;
    })
}

/// Output row `y` of a component, upsampled to the image's grid, into
/// out[..width] (or more)
pub(crate) fn row(m: Method, p: &Plane, y: usize, width: usize, out: &mut [u8]) {
    match m {
        Method::Fullsize => out[..width].copy_from_slice(&p.row(y)[..width]),
        Method::H2v1Fancy => h2_fancy(p.row(y), p.width, out),
        Method::H2v1 | Method::H2v2 => {
            let src = p.row(if matches!(m, Method::H2v1) { y } else { y / 2 });
            for (x, o) in out[..width].iter_mut().enumerate() {
                *o = src[x / 2];
            }
        }
        Method::H2v2Fancy => {
            // the nearer input row and the next nearer: above for the upper
            // output row, below for the lower; above the top is the first
            // row and below the bottom the last (jdmainct.c's
            // make_funny_pointers and set_bottom_pointers)
            let i = y / 2;
            let far = if y.is_multiple_of(2) { i.saturating_sub(1) } else { (i + 1).min(p.height - 1) };
            h2v2_fancy(p.row(i), p.row(far), p.width, out);
        }
        Method::Int { h, v } => {
            let src = p.row(y / v);
            for (x, o) in out[..width].iter_mut().enumerate() {
                *o = src[x / h];
            }
        }
    }
}

/// h2v1_fancy_upsample: each sample 3/4 of the nearer input and 1/4 of the
/// further, rounded alternately down and up (n > 2)
fn h2_fancy(inp: &[u8], n: usize, out: &mut [u8]) {
    let s = |i: usize| inp[i] as i32;
    out[0] = inp[0];
    out[1] = ((s(0) * 3 + s(1) + 2) >> 2) as u8;
    for i in 1..n - 1 {
        let v = s(i) * 3;
        out[2 * i] = ((v + s(i - 1) + 1) >> 2) as u8;
        out[2 * i + 1] = ((v + s(i + 1) + 2) >> 2) as u8;
    }
    let i = n - 1;
    out[2 * i] = ((s(i) * 3 + s(i - 1) + 1) >> 2) as u8;
    out[2 * i + 1] = inp[i];
}

/// h2v2_fancy_upsample's work for one output row: 9/16, 3/16, 3/16, 1/16
/// of the four nearest inputs (n > 2)
fn h2v2_fancy(near: &[u8], far: &[u8], n: usize, out: &mut [u8]) {
    let cs = |i: usize| near[i] as i32 * 3 + far[i] as i32;
    let mut this = cs(0);
    let next = cs(1);
    out[0] = ((this * 4 + 8) >> 4) as u8;
    out[1] = ((this * 3 + next + 7) >> 4) as u8;
    let mut last = this;
    this = next;
    for i in 1..n - 1 {
        let next = cs(i + 1);
        out[2 * i] = ((this * 3 + last + 8) >> 4) as u8;
        out[2 * i + 1] = ((this * 3 + next + 7) >> 4) as u8;
        (last, this) = (this, next);
    }
    let i = n - 1;
    out[2 * i] = ((this * 3 + last + 8) >> 4) as u8;
    out[2 * i + 1] = ((this * 4 + 7) >> 4) as u8;
}

/// jdcolor.c's build_ycc_rgb_table
pub(crate) struct ColorTables {
    cr_r: [i32; 256],
    cb_b: [i32; 256],
    cr_g: [i64; 256],
    cb_g: [i64; 256],
}

impl ColorTables {
    pub(crate) fn new() -> ColorTables {
        const SCALEBITS: u32 = 16;
        const ONE_HALF: i64 = 1 << (SCALEBITS - 1);
        // FIX(x): (INT32) ((x) * (1L<<SCALEBITS) + 0.5), in double
        let fix = |x: f64| (x * (1i64 << SCALEBITS) as f64 + 0.5) as i64;
        let mut t = ColorTables { cr_r: [0; 256], cb_b: [0; 256], cr_g: [0; 256], cb_g: [0; 256] };
        for i in 0..256 {
            let x = i as i64 - 128;
            t.cr_r[i] = ((fix(1.40200) * x + ONE_HALF) >> SCALEBITS) as i32;
            t.cb_b[i] = ((fix(1.77200) * x + ONE_HALF) >> SCALEBITS) as i32;
            t.cr_g[i] = -fix(0.71414) * x;
            t.cb_g[i] = -fix(0.34414) * x + ONE_HALF;
        }
        t
    }

    /// ycc_rgb_convert into RGBA (alpha 255, as LoadJPG sets it);
    /// sample_range_limit clamps to 0..255
    pub(crate) fn ycc_rgba(&self, y: &[u8], cb: &[u8], cr: &[u8], out: &mut [u8]) {
        let clamp = |v: i32| v.clamp(0, 255) as u8;
        for (((px, &y), &cb), &cr) in out.as_chunks_mut::<4>().0.iter_mut().zip(y).zip(cb).zip(cr) {
            let (y, cb, cr) = (y as i32, cb as usize, cr as usize);
            px[0] = clamp(y + self.cr_r[cr]);
            px[1] = clamp(y + ((self.cb_g[cb] + self.cr_g[cr]) >> 16) as i32);
            px[2] = clamp(y + self.cb_b[cb]);
            px[3] = 255;
        }
    }
}
