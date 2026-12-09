//! jfdctflt.c: a floating-point implementation of the forward DCT (the
//! AA&N scaled DCT, Arai, Agui and Nakajima). The only forward DCT this
//! tree builds (DCT_FLOAT_SUPPORTED; FAST_FLOAT is float).
//!
//! Copyright (C) 1994, Thomas G. Lane. This file is part of the Independent
//! JPEG Group's software; see README.IJG.
//!
//! The C's two passes are the same 1-D DCT, written out twice: over each
//! row (elements 1 apart) and then over each column (elements DCTSIZE
//! apart). The port writes it once, dct_1d, with the element stride as a
//! parameter, and calls it from the two loops.
//! The constants are the C's double literals narrowed to float.

use crate::jpeglib::*;

// the C's literal, not std's FRAC_1_SQRT_2 (clippy's approx_constant): the
// two are different doubles, and the C's is the one the DCT multiplies by
#[allow(clippy::approx_constant)]
const C0_707106781: FAST_FLOAT = 0.707106781_f64 as FAST_FLOAT;
const C0_382683433: FAST_FLOAT = 0.382683433_f64 as FAST_FLOAT;
const C0_541196100: FAST_FLOAT = 0.541196100_f64 as FAST_FLOAT;
const C1_306562965: FAST_FLOAT = 1.306562965_f64 as FAST_FLOAT;

/// One 1-D DCT on the 8 elements d[0], d[s], ..., d[7*s]
#[inline(always)]
unsafe fn dct_1d(dataptr: *mut FAST_FLOAT, s: usize) {
    let d = |k: usize| *dataptr.add(k * s);
    let tmp0 = d(0) + d(7);
    let tmp7 = d(0) - d(7);
    let tmp1 = d(1) + d(6);
    let tmp6 = d(1) - d(6);
    let tmp2 = d(2) + d(5);
    let tmp5 = d(2) - d(5);
    let tmp3 = d(3) + d(4);
    let tmp4 = d(3) - d(4);

    /* Even part */

    let mut tmp10 = tmp0 + tmp3; /* phase 2 */
    let tmp13 = tmp0 - tmp3;
    let mut tmp11 = tmp1 + tmp2;
    let mut tmp12 = tmp1 - tmp2;

    *dataptr.add(0) = tmp10 + tmp11; /* phase 3 */
    *dataptr.add(4 * s) = tmp10 - tmp11;

    let z1 = (tmp12 + tmp13) * C0_707106781; /* c4 */
    *dataptr.add(2 * s) = tmp13 + z1; /* phase 5 */
    *dataptr.add(6 * s) = tmp13 - z1;

    /* Odd part */

    tmp10 = tmp4 + tmp5; /* phase 2 */
    tmp11 = tmp5 + tmp6;
    tmp12 = tmp6 + tmp7;

    /* The rotator is modified from fig 4-8 to avoid extra negations. */
    let z5 = (tmp10 - tmp12) * C0_382683433; /* c6 */
    let z2 = C0_541196100 * tmp10 + z5; /* c2-c6 */
    let z4 = C1_306562965 * tmp12 + z5; /* c2+c6 */
    let z3 = tmp11 * C0_707106781; /* c4 */

    let z11 = tmp7 + z3; /* phase 5 */
    let z13 = tmp7 - z3;

    *dataptr.add(5 * s) = z13 + z2; /* phase 6 */
    *dataptr.add(3 * s) = z13 - z2;
    *dataptr.add(1 * s) = z11 + z4;
    *dataptr.add(7 * s) = z11 - z4;
}

/// Perform the forward DCT on one block of samples.
pub unsafe extern "C" fn jpeg_fdct_float(data: *mut FAST_FLOAT) {
    let mut dataptr: *mut FAST_FLOAT;
    let mut ctr: i32;

    /* Pass 1: process rows. */

    dataptr = data;
    ctr = DCTSIZE - 1;
    while ctr >= 0 {
        dct_1d(dataptr, 1);
        dataptr = dataptr.add(DCTSIZE as usize); /* advance pointer to next row */
        ctr -= 1;
    }

    /* Pass 2: process columns. */

    dataptr = data;
    ctr = DCTSIZE - 1;
    while ctr >= 0 {
        dct_1d(dataptr, DCTSIZE as usize);
        dataptr = dataptr.add(1); /* advance pointer to next column */
        ctr -= 1;
    }
}
