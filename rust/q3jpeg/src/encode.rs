//! The JPEG encoder screenshots are saved with (tr_image.c's SaveJPG): a
//! baseline JFIF file as jpeg-6 makes it with jpeg_set_defaults and
//! jpeg_set_quality: YCbCr with the chroma at half resolution both ways
//! (2x2 luma blocks to an MCU), jcparam.c's standard quantization tables
//! scaled by the quality, and the standard Huffman tables. The pixels are
//! not jpeg-6's to the bit (its DCT and rounding differ), only the format.

/// jcparam.c's std_luminance_quant_tbl, in natural order
const LUMA_QUANT: [u16; 64] = [
    16, 11, 12, 14, 12, 10, 16, 14, 13, 14, 18, 17, 16, 19, 24, 40, 26, 24, 22, 22, 24, 49, 35, 37, 29, 40, 58, 51, 61,
    60, 57, 51, 56, 55, 64, 72, 92, 78, 64, 68, 87, 69, 55, 56, 80, 109, 81, 87, 95, 98, 103, 104, 103, 62, 77, 113,
    121, 112, 100, 120, 92, 101, 103, 99,
];

/// jcparam.c's std_chrominance_quant_tbl, in natural order
const CHROMA_QUANT: [u16; 64] = [
    17, 18, 18, 24, 21, 24, 47, 26, 26, 47, 99, 66, 56, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99,
];

/// The natural index of each zigzag position (jutils.c's jpeg_natural_order)
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21,
    28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54,
    47, 55, 62, 63,
];

/// A Huffman table as DHT gives it: code counts by length 1..16, then the
/// symbols (jcparam.c's std_huff_tables)
struct HuffSpec {
    bits: [u8; 16],
    vals: &'static [u8],
}

const DC_LUMA: HuffSpec =
    HuffSpec { bits: [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0], vals: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11] };

const DC_CHROMA: HuffSpec =
    HuffSpec { bits: [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0], vals: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11] };

const AC_LUMA: HuffSpec = HuffSpec {
    bits: [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d],
    vals: &[
        0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71,
        0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72,
        0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37,
        0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59,
        0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83,
        0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3,
        0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3,
        0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2,
        0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
    ],
};

const AC_CHROMA: HuffSpec = HuffSpec {
    bits: [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77],
    vals: &[
        0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13, 0x22,
        0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1,
        0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x35, 0x36,
        0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58,
        0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a,
        0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a,
        0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba,
        0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda,
        0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
    ],
};

/// Each symbol's (code, length): the canonical codes of a HuffSpec
fn huff_codes(spec: &HuffSpec) -> [(u16, u8); 256] {
    let mut codes = [(0, 0); 256];
    let mut code = 0u16;
    let mut k = 0;
    for (len, &n) in spec.bits.iter().enumerate() {
        for _ in 0..n {
            codes[spec.vals[k] as usize] = (code, len as u8 + 1);
            code += 1;
            k += 1;
        }
        code <<= 1;
    }
    codes
}

/// jcparam.c's jpeg_quality_scaling and jpeg_add_quant_table (baseline:
/// entries clamped to 1..=255)
fn scale_quant(basic: &[u16; 64], quality: i32) -> [u16; 64] {
    let quality = quality.clamp(1, 100);
    let scale = if quality < 50 { 5000 / quality } else { 200 - quality * 2 };
    basic.map(|q| ((q as i32 * scale + 50) / 100).clamp(1, 255) as u16)
}

/// Entropy-coded data, with 0xFF bytes stuffed
struct BitWriter {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}

impl BitWriter {
    fn put(&mut self, bits: u32, len: u32) {
        self.acc = (self.acc << len) | (bits & ((1 << len) - 1));
        self.n += len;
        while self.n >= 8 {
            self.n -= 8;
            let byte = (self.acc >> self.n) as u8;
            self.out.push(byte);
            if byte == 0xff {
                self.out.push(0);
            }
        }
        self.acc &= (1 << self.n) - 1;
    }

    /// Pad the last byte with 1 bits (jchuff.c's flush_bits)
    fn flush(&mut self) {
        if self.n > 0 {
            self.put(0x7f, 8 - self.n);
        }
    }
}

/// The number of bits of `v`'s magnitude, and the bits JPEG sends for it
fn category(v: i32) -> (u32, u32) {
    let size = 32 - v.unsigned_abs().leading_zeros();
    let bits = if v < 0 { (v - 1) as u32 } else { v as u32 };
    (size, bits)
}

/// The 2-D DCT of an 8x8 block of samples (level-shifted by -128),
/// quantized, in natural order
fn fdct_quant(block: &[f32; 64], quant: &[u16; 64], cos: &[[f32; 8]; 8]) -> [i32; 64] {
    let mut rows = [0f32; 64];
    for y in 0..8 {
        for u in 0..8 {
            rows[y * 8 + u] = (0..8).map(|x| block[y * 8 + x] * cos[u][x]).sum();
        }
    }
    let mut out = [0i32; 64];
    for v in 0..8 {
        for u in 0..8 {
            let f: f32 = (0..8).map(|y| rows[y * 8 + u] * cos[v][y]).sum();
            out[v * 8 + u] = (f / quant[v * 8 + u] as f32).round() as i32;
        }
    }
    out
}

struct Component {
    quant: [u16; 64],
    dc: [(u16, u8); 256],
    ac: [(u16, u8); 256],
    pred: i32,
}

impl Component {
    fn encode_block(&mut self, w: &mut BitWriter, block: &[f32; 64], cos: &[[f32; 8]; 8]) {
        let coef = fdct_quant(block, &self.quant, cos);
        let diff = coef[0] - self.pred;
        self.pred = coef[0];
        let (size, bits) = category(diff);
        let (code, len) = self.dc[size as usize];
        w.put(code as u32, len as u32);
        w.put(bits, size);

        let mut run = 0;
        for &k in &ZIGZAG[1..] {
            let v = coef[k];
            if v == 0 {
                run += 1;
                continue;
            }
            while run > 15 {
                let (code, len) = self.ac[0xf0];
                w.put(code as u32, len as u32);
                run -= 16;
            }
            let (size, bits) = category(v);
            let (code, len) = self.ac[(run << 4 | size) as usize];
            w.put(code as u32, len as u32);
            w.put(bits, size);
            run = 0;
        }
        if run > 0 {
            let (code, len) = self.ac[0];
            w.put(code as u32, len as u32);
        }
    }
}

fn segment(out: &mut Vec<u8>, marker: u8, body: &[u8]) {
    out.extend_from_slice(&[0xff, marker]);
    out.extend_from_slice(&(body.len() as u16 + 2).to_be_bytes());
    out.extend_from_slice(body);
}

fn dht(out: &mut Vec<u8>, class_id: u8, spec: &HuffSpec) {
    let mut body = vec![class_id];
    body.extend_from_slice(&spec.bits);
    body.extend_from_slice(spec.vals);
    segment(out, 0xc4, &body);
}

/// Encode `rgba` (width * height * 4 bytes, rows top to bottom; alpha is
/// ignored) as a JPEG of the given quality (1..=100). Sides must be 1..=65535.
pub fn encode(rgba: &[u8], width: u32, height: u32, quality: i32) -> Vec<u8> {
    assert!((1..=65535).contains(&width) && (1..=65535).contains(&height));
    let (w, h) = (width as usize, height as usize);
    assert!(rgba.len() >= w * h * 4);

    let luma_q = scale_quant(&LUMA_QUANT, quality);
    let chroma_q = scale_quant(&CHROMA_QUANT, quality);

    let mut out = Vec::new();
    out.extend_from_slice(&[0xff, 0xd8]);
    // JFIF 1.01, no units, 1:1 density (jcmarker.c's emit_jfif_app0)
    segment(&mut out, 0xe0, &[b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0]);
    for (id, q) in [(0u8, &luma_q), (1, &chroma_q)] {
        let mut body = vec![id];
        body.extend(ZIGZAG.iter().map(|&k| q[k] as u8));
        segment(&mut out, 0xdb, &body);
    }
    let [w_hi, w_lo] = (width as u16).to_be_bytes();
    let [h_hi, h_lo] = (height as u16).to_be_bytes();
    segment(&mut out, 0xc0, &[8, h_hi, h_lo, w_hi, w_lo, 3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    dht(&mut out, 0x00, &DC_LUMA);
    dht(&mut out, 0x10, &AC_LUMA);
    dht(&mut out, 0x01, &DC_CHROMA);
    dht(&mut out, 0x11, &AC_CHROMA);
    segment(&mut out, 0xda, &[3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0]);

    // the DCT's basis: C(u)/2 cos((2x+1)u pi/16)
    let mut cos = [[0f32; 8]; 8];
    for (u, row) in cos.iter_mut().enumerate() {
        for (x, c) in row.iter_mut().enumerate() {
            let cu = if u == 0 { std::f32::consts::FRAC_1_SQRT_2 } else { 1.0 };
            *c = cu / 2.0 * q3core::libm::cos(((2 * x + 1) as f32 * u as f32 * std::f32::consts::PI / 16.0) as f64) as f32;
        }
    }

    // a pixel's Y, Cb, Cr (JFIF's conversion), edges repeated past the image
    let ycc = |x: usize, y: usize| -> [f32; 3] {
        let p = &rgba[(y.min(h - 1) * w + x.min(w - 1)) * 4..];
        let (r, g, b) = (p[0] as f32, p[1] as f32, p[2] as f32);
        [
            0.299 * r + 0.587 * g + 0.114 * b,
            -0.168_736 * r - 0.331_264 * g + 0.5 * b + 128.0,
            0.5 * r - 0.418_688 * g - 0.081_312 * b + 128.0,
        ]
    };

    let mut comps = [
        Component { quant: luma_q, dc: huff_codes(&DC_LUMA), ac: huff_codes(&AC_LUMA), pred: 0 },
        Component { quant: chroma_q, dc: huff_codes(&DC_CHROMA), ac: huff_codes(&AC_CHROMA), pred: 0 },
        Component { quant: chroma_q, dc: huff_codes(&DC_CHROMA), ac: huff_codes(&AC_CHROMA), pred: 0 },
    ];
    let mut bits = BitWriter { out, acc: 0, n: 0 };
    for my in (0..h).step_by(16) {
        for mx in (0..w).step_by(16) {
            let mut mcu = [[0f32; 3]; 256];
            for (i, px) in mcu.iter_mut().enumerate() {
                *px = ycc(mx + i % 16, my + i / 16);
            }
            for by in 0..2 {
                for bx in 0..2 {
                    let mut block = [0f32; 64];
                    for (i, s) in block.iter_mut().enumerate() {
                        *s = mcu[(by * 8 + i / 8) * 16 + bx * 8 + i % 8][0] - 128.0;
                    }
                    comps[0].encode_block(&mut bits, &block, &cos);
                }
            }
            for c in 1..3 {
                let mut block = [0f32; 64];
                for (i, s) in block.iter_mut().enumerate() {
                    let (x, y) = (i % 8 * 2, i / 8 * 2);
                    let sum = mcu[y * 16 + x][c]
                        + mcu[y * 16 + x + 1][c]
                        + mcu[(y + 1) * 16 + x][c]
                        + mcu[(y + 1) * 16 + x + 1][c];
                    *s = sum / 4.0 - 128.0;
                }
                comps[c].encode_block(&mut bits, &block, &cos);
            }
        }
    }
    bits.flush();
    let mut out = bits.out;
    out.extend_from_slice(&[0xff, 0xd9]);
    out
}

#[cfg(test)]
mod tests {
    use super::encode;

    /// What the encoder writes, the decoder reads back close to the original
    #[test]
    fn round_trip() {
        for (w, h) in [(1, 1), (17, 9), (64, 48), (100, 37)] {
            let mut rgba = Vec::new();
            for y in 0..h {
                for x in 0..w {
                    rgba.extend_from_slice(&[(x * 255 / w) as u8, (y * 255 / h) as u8, 128, 255]);
                }
            }
            let jpeg = encode(&rgba, w, h, 95);
            let image = crate::decode(&jpeg).expect("decodes");
            assert_eq!((image.width, image.height), (w, h));
            let worst = rgba.iter().zip(&image.rgba).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            assert!(worst <= 12, "{w}x{h}: off by {worst}");
        }
    }
}
