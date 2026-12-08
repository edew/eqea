//! jcdctmgr.c: the forward-DCT management logic: sample extraction,
//! quantization and the divisor tables. Only the float DCT is built
//! (DCT_FLOAT_SUPPORTED; ISLOW and IFAST are not), so the integer
//! forward_DCT (under `#if 0` in this tree) and its tables are absent and
//! any other dct_method is JERR_NOT_COMPILED.
//!
//! Copyright (C) 1994-1995, Thomas G. Lane. This file is part of the
//! Independent JPEG Group's software; see README.IJG.
//!
//! Quantization is `(JCOEF) ((int) (temp + (FAST_FLOAT) 16384.5) - 16384)`
//! in float, the (int) as x86 does it (c_ftoi: INT_MIN for NaN or out of
//! range, then the subtraction wraps), the (JCOEF) a truncation to 16 bits.
//! A quantization value of 0 gives an infinite divisor; the C's arithmetic
//! on it is defined (IEEE) and the port's is the same.

use std::ffi::c_int;

use crate::jutils::jpeg_zigzag_order;
use crate::*;

/// Private subobject for this module
#[repr(C)]
struct my_fdct_controller {
    pub_: jpeg_forward_dct, /* public fields */

    /* Pointer to the DCT routine actually in use */
    do_dct: forward_DCT_method_ptr,

    /* The actual post-DCT divisors --- not identical to the quant table
     * entries, because of scaling (especially for an unnormalized DCT).
     * Each table is given in normal array order; note that this must
     * be converted from the zigzag order of the quantization tables.
     */
    divisors: [*mut DCTELEM; NUM_QUANT_TBLS as usize],

    /* Same as above for the floating-point case. */
    do_float_dct: float_DCT_method_ptr,
    float_divisors: [*mut FAST_FLOAT; NUM_QUANT_TBLS as usize],
}

type my_fdct_ptr = *mut my_fdct_controller;

/// For float AA&N IDCT method, divisors are equal to quantization
/// coefficients scaled by scalefactor[row]*scalefactor[col], where
///   scalefactor[0] = 1
///   scalefactor[k] = cos(k*PI/16) * sqrt(2)    for k=1..7
/// We apply a further scale factor of 8.
/// What's actually stored is 1/divisor so that the inner loop can
/// use a multiplication rather than a division.
static aanscalefactor: [f64; DCTSIZE as usize] =
    [1.0, 1.387039845, 1.306562965, 1.175875602, 1.0, 0.785694958, 0.541196100, 0.275899379];

/// Initialize for a processing pass.
/// Verify that all referenced Q-tables are present, and set up
/// the divisor table for each one.
/// In the current implementation, DCT of all components is done during
/// the first pass, even if only some components will be output in the
/// first scan.  Hence all components should be examined here.
unsafe extern "C" fn start_pass_fdctmgr(cinfo: j_compress_ptr) {
    let fdct = (*cinfo).fdct as my_fdct_ptr;
    let mut ci: c_int;
    let mut qtblno: c_int;
    let mut i: c_int;
    let mut compptr: *mut jpeg_component_info;
    let mut qtbl: *mut JQUANT_TBL;

    ci = 0;
    compptr = (*cinfo).comp_info;
    while ci < (*cinfo).num_components {
        qtblno = (*compptr).quant_tbl_no;
        /* Make sure specified quantization table is present */
        if qtblno < 0 || qtblno >= NUM_QUANT_TBLS || (*cinfo).quant_tbl_ptrs[qtblno as usize].is_null() {
            ERREXIT1!(cinfo, JERR_NO_QUANT_TABLE, qtblno);
        }
        qtbl = (*cinfo).quant_tbl_ptrs[qtblno as usize];
        /* Compute divisors for this quant table */
        /* We may do this more than once for same table, but it's not a big deal */
        match (*cinfo).dct_method {
            JDCT_FLOAT => {
                let fdtbl: *mut FAST_FLOAT;
                let mut row: c_int;
                let mut col: c_int;

                if (*fdct).float_divisors[qtblno as usize].is_null() {
                    (*fdct).float_divisors[qtblno as usize] = ((*(*cinfo).mem).alloc_small.unwrap())(
                        cinfo as j_common_ptr,
                        JPOOL_IMAGE,
                        DCTSIZE2 as usize * SIZEOF::<FAST_FLOAT>(),
                    ) as *mut FAST_FLOAT;
                }
                fdtbl = (*fdct).float_divisors[qtblno as usize];
                i = 0;
                row = 0;
                while row < DCTSIZE {
                    col = 0;
                    while col < DCTSIZE {
                        *fdtbl.offset(i as isize) = (1.0
                            / ((*qtbl).quantval[jpeg_zigzag_order[i as usize] as usize] as f64
                                * aanscalefactor[row as usize]
                                * aanscalefactor[col as usize]
                                * 8.0)) as FAST_FLOAT;
                        i += 1;
                        col += 1;
                    }
                    row += 1;
                }
            }
            _ => {
                ERREXIT!(cinfo, JERR_NOT_COMPILED);
            }
        }
        ci += 1;
        compptr = compptr.add(1);
    }
}

/// Perform forward DCT on one or more blocks of a component.
///
/// The input samples are taken from the sample_data[] array starting at
/// position start_row/start_col, and moving to the right for any additional
/// blocks. The quantized coefficients are returned in coef_blocks[].
unsafe extern "C" fn forward_DCT_float(
    cinfo: j_compress_ptr,
    compptr: *mut jpeg_component_info,
    mut sample_data: JSAMPARRAY,
    coef_blocks: JBLOCKROW,
    start_row: JDIMENSION,
    mut start_col: JDIMENSION,
    num_blocks: JDIMENSION,
) {
    /* This routine is heavily used, so it's worth coding it tightly. */
    let fdct = (*cinfo).fdct as my_fdct_ptr;
    let do_dct: float_DCT_method_ptr = (*fdct).do_float_dct;
    let divisors: *mut FAST_FLOAT = (*fdct).float_divisors[(*compptr).quant_tbl_no as usize];
    let mut workspace: [FAST_FLOAT; DCTSIZE2 as usize] = [0.0; DCTSIZE2 as usize]; /* work area for FDCT subroutine */
    let mut bi: JDIMENSION;

    sample_data = sample_data.add(start_row as usize); /* fold in the vertical offset once */

    bi = 0;
    while bi < num_blocks {
        /* Load data into workspace, applying unsigned->signed conversion */
        {
            let mut workspaceptr: *mut FAST_FLOAT;
            let mut elemptr: JSAMPROW;
            let mut elemr: c_int;

            workspaceptr = workspace.as_mut_ptr();
            elemr = 0;
            while elemr < DCTSIZE {
                elemptr = (*sample_data.offset(elemr as isize)).add(start_col as usize);
                let mut k = 0;
                while k < 8 {
                    *workspaceptr = (GETJSAMPLE(*elemptr) - CENTERJSAMPLE) as FAST_FLOAT;
                    workspaceptr = workspaceptr.add(1);
                    elemptr = elemptr.add(1);
                    k += 1;
                }
                elemr += 1;
            }
        }

        /* Perform the DCT */
        (do_dct.unwrap())(workspace.as_mut_ptr());

        /* Quantize/descale the coefficients, and store into coef_blocks[] */
        {
            let mut temp: FAST_FLOAT;
            let mut i: c_int;
            let output_ptr: JCOEFPTR = coef_blocks.add(bi as usize) as JCOEFPTR;

            i = 0;
            while i < DCTSIZE2 {
                /* Apply the quantization and scaling factor */
                temp = workspace[i as usize] * *divisors.offset(i as isize);
                /* Round to nearest integer.
                 * Since C does not specify the direction of rounding for negative
                 * quotients, we have to force the dividend positive for portability.
                 * The maximum coefficient size is +-16K (for 12-bit data), so this
                 * code should work for either 16-bit or 32-bit ints.
                 */
                *output_ptr.offset(i as isize) =
                    c_ftoi(temp + 16384.5 as FAST_FLOAT).wrapping_sub(16384) as JCOEF;
                i += 1;
            }
        }
        bi += 1;
        start_col = start_col.wrapping_add(DCTSIZE as JDIMENSION);
    }
}

/// Initialize FDCT manager.
#[no_mangle]
pub unsafe extern "C" fn jinit_forward_dct(cinfo: j_compress_ptr) {
    let fdct: my_fdct_ptr;
    let mut i: c_int;

    fdct = ((*(*cinfo).mem).alloc_small.unwrap())(
        cinfo as j_common_ptr,
        JPOOL_IMAGE,
        SIZEOF::<my_fdct_controller>(),
    ) as my_fdct_ptr;
    (*cinfo).fdct = fdct as *mut jpeg_forward_dct;
    (*fdct).pub_.start_pass = Some(start_pass_fdctmgr);

    match (*cinfo).dct_method {
        JDCT_FLOAT => {
            (*fdct).pub_.forward_DCT = Some(forward_DCT_float);
            (*fdct).do_float_dct = Some(crate::jfdctflt::jpeg_fdct_float);
        }
        _ => {
            ERREXIT!(cinfo, JERR_NOT_COMPILED);
        }
    }

    /* Mark divisor tables unallocated */
    i = 0;
    while i < NUM_QUANT_TBLS {
        (*fdct).divisors[i as usize] = std::ptr::null_mut();
        (*fdct).float_divisors[i as usize] = std::ptr::null_mut();
        i += 1;
    }
}
