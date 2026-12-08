//! jidctflt.c: a floating-point implementation of the inverse DCT (Discrete
//! Cosine Transform), the AA&N scaled IDCT (Arai, Agui and Nakajima). In the
//! IJG code this routine must also perform dequantization of the input
//! coefficients. The only inverse DCT this tree builds (DCT_FLOAT_SUPPORTED;
//! FAST_FLOAT and FLOAT_MULT_TYPE are float).
//!
//! Copyright (C) 1994, Thomas G. Lane. This file is part of the Independent
//! JPEG Group's software; see README.IJG.
//!
//! The constants are the C's double literals narrowed to float, as
//! `(FAST_FLOAT) 1.414213562` is. The final `(INT32)` casts are x86-64's
//! (cvttss2si, `c_ftol`): out-of-range values (from huge dequantized
//! coefficients) become LONG_MIN as in the C, then DESCALE wraps (-fwrapv)
//! and `& RANGE_MASK` keeps the index in the table.

use std::ffi::c_int;

use crate::*;

const C1_414213562: FAST_FLOAT = 1.414213562_f64 as FAST_FLOAT;
const C1_847759065: FAST_FLOAT = 1.847759065_f64 as FAST_FLOAT;
const C1_082392200: FAST_FLOAT = 1.082392200_f64 as FAST_FLOAT;
const CM2_613125930: FAST_FLOAT = -2.613125930_f64 as FAST_FLOAT;

/// Dequantize a coefficient by multiplying it by the multiplier-table
/// entry; produce a float result.
#[inline(always)]
fn DEQUANTIZE(coef: JCOEF, quantval: FLOAT_MULT_TYPE) -> FAST_FLOAT {
    (coef as FAST_FLOAT) * quantval
}

/// The final output stage: scale down by a factor of 8 and range-limit
#[inline(always)]
unsafe fn output(range_limit: *mut JSAMPLE, x: FAST_FLOAT) -> JSAMPLE {
    *range_limit.offset(((DESCALE(c_ftol(x), 3) as c_int) & RANGE_MASK) as isize)
}

/// Perform dequantization and inverse DCT on one block of coefficients.
#[no_mangle]
pub unsafe extern "C" fn jpeg_idct_float(
    cinfo: j_decompress_ptr,
    compptr: *mut jpeg_component_info,
    coef_block: JCOEFPTR,
    output_buf: JSAMPARRAY,
    output_col: JDIMENSION,
) {
    let mut tmp0: FAST_FLOAT;
    let mut tmp1: FAST_FLOAT;
    let mut tmp2: FAST_FLOAT;
    let mut tmp3: FAST_FLOAT;
    let mut tmp4: FAST_FLOAT;
    let mut tmp5: FAST_FLOAT;
    let mut tmp6: FAST_FLOAT;
    let mut tmp7: FAST_FLOAT;
    let mut tmp10: FAST_FLOAT;
    let mut tmp11: FAST_FLOAT;
    let mut tmp12: FAST_FLOAT;
    let mut tmp13: FAST_FLOAT;
    let mut z5: FAST_FLOAT;
    let mut z10: FAST_FLOAT;
    let mut z11: FAST_FLOAT;
    let mut z12: FAST_FLOAT;
    let mut z13: FAST_FLOAT;
    let mut inptr: JCOEFPTR;
    let mut quantptr: *mut FLOAT_MULT_TYPE;
    let mut wsptr: *mut FAST_FLOAT;
    let mut outptr: JSAMPROW;
    let range_limit: *mut JSAMPLE = IDCT_range_limit(cinfo);
    let mut ctr: c_int;
    let mut workspace: [FAST_FLOAT; DCTSIZE2 as usize] = [0.0; DCTSIZE2 as usize]; /* buffers data between passes */

    const D: usize = DCTSIZE as usize;

    /* Pass 1: process columns from input, store into work array. */

    inptr = coef_block;
    quantptr = (*compptr).dct_table as *mut FLOAT_MULT_TYPE;
    wsptr = workspace.as_mut_ptr();
    ctr = DCTSIZE;
    while ctr > 0 {
        /* Due to quantization, we will usually find that many of the input
         * coefficients are zero, especially the AC terms.  We can exploit this
         * by short-circuiting the IDCT calculation for any column in which all
         * the AC terms are zero.  In that case each output is equal to the
         * DC coefficient (with scale factor as needed).
         * With typical images and quantization tables, half or more of the
         * column DCT calculations can be simplified this way.
         */

        if (*inptr.add(D * 1)
            | *inptr.add(D * 2)
            | *inptr.add(D * 3)
            | *inptr.add(D * 4)
            | *inptr.add(D * 5)
            | *inptr.add(D * 6)
            | *inptr.add(D * 7))
            == 0
        {
            /* AC terms all zero */
            let dcval: FAST_FLOAT = DEQUANTIZE(*inptr.add(D * 0), *quantptr.add(D * 0));

            *wsptr.add(D * 0) = dcval;
            *wsptr.add(D * 1) = dcval;
            *wsptr.add(D * 2) = dcval;
            *wsptr.add(D * 3) = dcval;
            *wsptr.add(D * 4) = dcval;
            *wsptr.add(D * 5) = dcval;
            *wsptr.add(D * 6) = dcval;
            *wsptr.add(D * 7) = dcval;

            inptr = inptr.add(1); /* advance pointers to next column */
            quantptr = quantptr.add(1);
            wsptr = wsptr.add(1);
            ctr -= 1;
            continue;
        }

        /* Even part */

        tmp0 = DEQUANTIZE(*inptr.add(D * 0), *quantptr.add(D * 0));
        tmp1 = DEQUANTIZE(*inptr.add(D * 2), *quantptr.add(D * 2));
        tmp2 = DEQUANTIZE(*inptr.add(D * 4), *quantptr.add(D * 4));
        tmp3 = DEQUANTIZE(*inptr.add(D * 6), *quantptr.add(D * 6));

        tmp10 = tmp0 + tmp2; /* phase 3 */
        tmp11 = tmp0 - tmp2;

        tmp13 = tmp1 + tmp3; /* phases 5-3 */
        tmp12 = (tmp1 - tmp3) * C1_414213562 - tmp13; /* 2*c4 */

        tmp0 = tmp10 + tmp13; /* phase 2 */
        tmp3 = tmp10 - tmp13;
        tmp1 = tmp11 + tmp12;
        tmp2 = tmp11 - tmp12;

        /* Odd part */

        tmp4 = DEQUANTIZE(*inptr.add(D * 1), *quantptr.add(D * 1));
        tmp5 = DEQUANTIZE(*inptr.add(D * 3), *quantptr.add(D * 3));
        tmp6 = DEQUANTIZE(*inptr.add(D * 5), *quantptr.add(D * 5));
        tmp7 = DEQUANTIZE(*inptr.add(D * 7), *quantptr.add(D * 7));

        z13 = tmp6 + tmp5; /* phase 6 */
        z10 = tmp6 - tmp5;
        z11 = tmp4 + tmp7;
        z12 = tmp4 - tmp7;

        tmp7 = z11 + z13; /* phase 5 */
        tmp11 = (z11 - z13) * C1_414213562; /* 2*c4 */

        z5 = (z10 + z12) * C1_847759065; /* 2*c2 */
        tmp10 = C1_082392200 * z12 - z5; /* 2*(c2-c6) */
        tmp12 = CM2_613125930 * z10 + z5; /* -2*(c2+c6) */

        tmp6 = tmp12 - tmp7; /* phase 2 */
        tmp5 = tmp11 - tmp6;
        tmp4 = tmp10 + tmp5;

        *wsptr.add(D * 0) = tmp0 + tmp7;
        *wsptr.add(D * 7) = tmp0 - tmp7;
        *wsptr.add(D * 1) = tmp1 + tmp6;
        *wsptr.add(D * 6) = tmp1 - tmp6;
        *wsptr.add(D * 2) = tmp2 + tmp5;
        *wsptr.add(D * 5) = tmp2 - tmp5;
        *wsptr.add(D * 4) = tmp3 + tmp4;
        *wsptr.add(D * 3) = tmp3 - tmp4;

        inptr = inptr.add(1); /* advance pointers to next column */
        quantptr = quantptr.add(1);
        wsptr = wsptr.add(1);
        ctr -= 1;
    }

    /* Pass 2: process rows from work array, store into output array. */
    /* Note that we must descale the results by a factor of 8 == 2**3. */

    wsptr = workspace.as_mut_ptr();
    ctr = 0;
    while ctr < DCTSIZE {
        outptr = (*output_buf.offset(ctr as isize)).offset(output_col as isize);
        /* Rows of zeroes can be exploited in the same way as we did with columns.
         * However, the column calculation has created many nonzero AC terms, so
         * the simplification applies less often (typically 5% to 10% of the time).
         * And testing floats for zero is relatively expensive, so we don't bother.
         */
        let w = |k: usize| *wsptr.add(k);

        /* Even part */

        tmp10 = w(0) + w(4);
        tmp11 = w(0) - w(4);

        tmp13 = w(2) + w(6);
        tmp12 = (w(2) - w(6)) * C1_414213562 - tmp13;

        tmp0 = tmp10 + tmp13;
        tmp3 = tmp10 - tmp13;
        tmp1 = tmp11 + tmp12;
        tmp2 = tmp11 - tmp12;

        /* Odd part */

        z13 = w(5) + w(3);
        z10 = w(5) - w(3);
        z11 = w(1) + w(7);
        z12 = w(1) - w(7);

        tmp7 = z11 + z13;
        tmp11 = (z11 - z13) * C1_414213562;

        z5 = (z10 + z12) * C1_847759065; /* 2*c2 */
        tmp10 = C1_082392200 * z12 - z5; /* 2*(c2-c6) */
        tmp12 = CM2_613125930 * z10 + z5; /* -2*(c2+c6) */

        tmp6 = tmp12 - tmp7;
        tmp5 = tmp11 - tmp6;
        tmp4 = tmp10 + tmp5;

        /* Final output stage: scale down by a factor of 8 and range-limit */

        *outptr.add(0) = output(range_limit, tmp0 + tmp7);
        *outptr.add(7) = output(range_limit, tmp0 - tmp7);
        *outptr.add(1) = output(range_limit, tmp1 + tmp6);
        *outptr.add(6) = output(range_limit, tmp1 - tmp6);
        *outptr.add(2) = output(range_limit, tmp2 + tmp5);
        *outptr.add(5) = output(range_limit, tmp2 - tmp5);
        *outptr.add(4) = output(range_limit, tmp3 + tmp4);
        *outptr.add(3) = output(range_limit, tmp3 - tmp4);

        wsptr = wsptr.add(D); /* advance pointer to next row */
        ctr += 1;
    }
}
