//! Dequantization and the float AA&N inverse DCT (jddctmgr.c's multiplier
//! table, jidctflt.c), with jdmaster.c's range-limit table. FAST_FLOAT is
//! float: every operation is an f32 operation in the C's order (Rust does
//! not contract a*b+c into a fused multiply-add, and gcc does not on x86-64
//! without FMA), so the results are the C's bit for bit.

/// jutils.c's jpeg_zigzag_order: the zigzag (file) position of each
/// natural-order coefficient
const ZIGZAG_ORDER: [usize; 64] = [
    0, 1, 5, 6, 14, 15, 27, 28, 2, 4, 7, 13, 16, 26, 29, 42, 3, 8, 12, 17, 25, 30, 41, 43, 9, 11, 18, 24, 31, 40, 44,
    53, 10, 19, 23, 32, 39, 45, 52, 54, 20, 22, 33, 38, 46, 51, 55, 60, 21, 34, 37, 47, 50, 56, 59, 61, 35, 36, 48, 49,
    57, 58, 62, 63,
];

/// jddctmgr.c's float multiplier table: the quantization table (file order)
/// scaled by aanscalefactor[row] * aanscalefactor[col], in natural order;
/// the product in double, stored as float
pub(crate) fn multipliers(quant: &[u16; 64]) -> [f32; 64] {
    const AANSCALEFACTOR: [f64; 8] =
        [1.0, 1.387039845, 1.306562965, 1.175875602, 1.0, 0.785694958, 0.541196100, 0.275899379];
    let mut t = [0f32; 64];
    for (row, &r) in AANSCALEFACTOR.iter().enumerate() {
        for (col, &c) in AANSCALEFACTOR.iter().enumerate() {
            let i = row * 8 + col;
            t[i] = (quant[ZIGZAG_ORDER[i]] as f64 * r * c) as f32;
        }
    }
    t
}

/// The range-limit table the IDCT indexes with (x >> 3) & RANGE_MASK
/// (jdmaster.c's prepare_range_limit_table from sample_range_limit +
/// CENTERJSAMPLE): the 10-bit value taken as signed, plus 128, clamped to
/// 0..255
const IDCT_LIMIT: [u8; 1024] = {
    let mut t = [0u8; 1024];
    let mut i = 0;
    while i < 1024 {
        t[i] = if i < 128 {
            (i + 128) as u8
        } else if i < 512 {
            255
        } else if i < 896 {
            0
        } else {
            (i - 896) as u8
        };
        i += 1;
    }
    t
};

/// (FAST_FLOAT) of a double constant: rounded to double, then to float
fn f(x: f64) -> f32 {
    x as f32
}

/// jpeg_idct_float: one block of coefficients (natural order) into 8 rows
/// of 8 samples at out[at..], rows `stride` apart
pub(crate) fn idct_float(coef: &[i16; 64], quant: &[f32; 64], out: &mut [u8], at: usize, stride: usize) {
    // jidctflt.c's constants, as written there
    #[allow(clippy::approx_constant)]
    let (c1_414, c1_847, c1_082, c2_613) = (f(1.414213562), f(1.847759065), f(1.082392200), f(-2.613125930));
    let mut ws = [0f32; 64];
    let deq = |i: usize| coef[i] as f32 * quant[i];

    // Pass 1: columns from the input into the work array
    for c in 0..8 {
        if coef[8 + c] == 0
            && coef[16 + c] == 0
            && coef[24 + c] == 0
            && coef[32 + c] == 0
            && coef[40 + c] == 0
            && coef[48 + c] == 0
            && coef[56 + c] == 0
        {
            // AC terms all zero
            let dc = deq(c);
            for r in 0..8 {
                ws[r * 8 + c] = dc;
            }
            continue;
        }
        // even part
        let tmp0 = deq(c);
        let tmp1 = deq(16 + c);
        let tmp2 = deq(32 + c);
        let tmp3 = deq(48 + c);
        let tmp10 = tmp0 + tmp2;
        let tmp11 = tmp0 - tmp2;
        let tmp13 = tmp1 + tmp3;
        let tmp12 = (tmp1 - tmp3) * c1_414 - tmp13;
        let tmp0 = tmp10 + tmp13;
        let tmp3 = tmp10 - tmp13;
        let tmp1 = tmp11 + tmp12;
        let tmp2 = tmp11 - tmp12;
        // odd part
        let tmp4 = deq(8 + c);
        let tmp5 = deq(24 + c);
        let tmp6 = deq(40 + c);
        let tmp7 = deq(56 + c);
        let z13 = tmp6 + tmp5;
        let z10 = tmp6 - tmp5;
        let z11 = tmp4 + tmp7;
        let z12 = tmp4 - tmp7;
        let tmp7 = z11 + z13;
        let tmp11 = (z11 - z13) * c1_414;
        let z5 = (z10 + z12) * c1_847;
        let tmp10 = c1_082 * z12 - z5;
        let tmp12 = c2_613 * z10 + z5;
        let tmp6 = tmp12 - tmp7;
        let tmp5 = tmp11 - tmp6;
        let tmp4 = tmp10 + tmp5;
        ws[c] = tmp0 + tmp7;
        ws[56 + c] = tmp0 - tmp7;
        ws[8 + c] = tmp1 + tmp6;
        ws[48 + c] = tmp1 - tmp6;
        ws[16 + c] = tmp2 + tmp5;
        ws[40 + c] = tmp2 - tmp5;
        ws[32 + c] = tmp3 + tmp4;
        ws[24 + c] = tmp3 - tmp4;
    }

    // Pass 2: rows from the work array into the output, descaled by 8 and
    // range-limited. (INT32) is long: |x| stays far below 2^63, so the
    // truncating conversion is the C's.
    let limit = |x: f32| IDCT_LIMIT[(((x as i64) + 4) >> 3) as usize & 1023];
    for r in 0..8 {
        let w = &ws[r * 8..r * 8 + 8];
        let tmp10 = w[0] + w[4];
        let tmp11 = w[0] - w[4];
        let tmp13 = w[2] + w[6];
        let tmp12 = (w[2] - w[6]) * c1_414 - tmp13;
        let tmp0 = tmp10 + tmp13;
        let tmp3 = tmp10 - tmp13;
        let tmp1 = tmp11 + tmp12;
        let tmp2 = tmp11 - tmp12;
        let z13 = w[5] + w[3];
        let z10 = w[5] - w[3];
        let z11 = w[1] + w[7];
        let z12 = w[1] - w[7];
        let tmp7 = z11 + z13;
        let tmp11 = (z11 - z13) * c1_414;
        let z5 = (z10 + z12) * c1_847;
        let tmp10 = c1_082 * z12 - z5;
        let tmp12 = c2_613 * z10 + z5;
        let tmp6 = tmp12 - tmp7;
        let tmp5 = tmp11 - tmp6;
        let tmp4 = tmp10 + tmp5;
        let o = &mut out[at + r * stride..at + r * stride + 8];
        o[0] = limit(tmp0 + tmp7);
        o[7] = limit(tmp0 - tmp7);
        o[1] = limit(tmp1 + tmp6);
        o[6] = limit(tmp1 - tmp6);
        o[2] = limit(tmp2 + tmp5);
        o[5] = limit(tmp2 - tmp5);
        o[4] = limit(tmp3 + tmp4);
        o[3] = limit(tmp3 - tmp4);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ZIGZAG_ORDER is the inverse of the decoder's natural order
    #[test]
    fn zigzag_inverts_natural_order() {
        let natural = [
            0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7,
            14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46,
            53, 60, 61, 54, 47, 55, 62, 63,
        ];
        for (zz, &n) in natural.iter().enumerate() {
            assert_eq!(ZIGZAG_ORDER[n], zz);
        }
    }

    /// The table prepare_range_limit_table builds, indexed as the IDCT does
    #[test]
    fn range_limit_is_jdmasters() {
        // sample_range_limit L, from L[-256]: 256 zeros, 0..255, then from
        // L + 128: 255 up to L[639], zeros to L[1023], and L[0..128] again
        let mut t = vec![0u8; 256];
        t.extend(0..=255u8);
        let base = 256 + 128; // L + CENTERJSAMPLE, as an index into t
        t.resize(base + 1152, 0);
        for i in 128..512 {
            t[base + i] = 255;
        }
        for i in 512..896 {
            t[base + i] = 0;
        }
        for i in 0..128 {
            t[base + 896 + i] = t[256 + i];
        }
        for v in 0..1024 {
            assert_eq!(IDCT_LIMIT[v], t[base + v], "{v}");
        }
    }
}
