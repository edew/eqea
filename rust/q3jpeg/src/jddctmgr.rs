//! jddctmgr.c: the inverse-DCT management logic. This code selects a
//! particular IDCT implementation to be used, and it performs related
//! housekeeping chores. No code in this file is executed per IDCT step,
//! only during output pass setup.
//!
//! Copyright (C) 1994, Thomas G. Lane. This file is part of the Independent
//! JPEG Group's software; see README.IJG.
//!
//! As compiled here: only DCT_FLOAT_SUPPORTED, no IDCT_SCALING_SUPPORTED,
//! so the only routine is jpeg_idct_float at DCT_scaled_size DCTSIZE; any
//! other method is JERR_NOT_COMPILED and any other size JERR_BAD_DCTSIZE.

use std::ffi::{c_int, c_void};

use crate::jidctflt::jpeg_idct_float;
use crate::jutils::jpeg_zigzag_order;
use crate::*;

/*
 * The decompressor input side (jdinput.c) saves away the appropriate
 * quantization table for each component at the start of the first scan
 * involving that component.  (This is necessary in order to correctly
 * decode files that reuse Q-table slots.)
 * When we are ready to make an output pass, the saved Q-table is converted
 * to a multiplier table that will actually be used by the IDCT routine.
 * The multiplier table contents are IDCT-method-dependent.  To support
 * application changes in IDCT method between scans, we can remake the
 * multiplier tables if necessary.
 * In buffered-image mode, the first output pass may occur before any data
 * has been seen for some components, and thus before their Q-tables have
 * been saved away.  To handle this case, multiplier tables are preset
 * to zeroes; the result of the IDCT will be a neutral gray level.
 */

/* Private subobject for this module */

#[repr(C)]
struct my_idct_controller {
    pub_: jpeg_inverse_dct, /* public fields */

    /* This array contains the IDCT method code that each multiplier table
     * is currently set up for, or -1 if it's not yet set up.
     * The actual multiplier tables are pointed to by dct_table in the
     * per-component comp_info structures.
     */
    cur_method: [c_int; MAX_COMPONENTS as usize],
}

type my_idct_ptr = *mut my_idct_controller;

/* Allocated multiplier tables: big enough for any supported variant */

#[repr(C)]
union multiplier_table {
    islow_array: [ISLOW_MULT_TYPE; DCTSIZE2 as usize],
    float_array: [FLOAT_MULT_TYPE; DCTSIZE2 as usize],
}

/*
 * Prepare for an output pass.
 * Here we select the proper IDCT routine for each component and build
 * a matching multiplier table.
 */
unsafe extern "C" fn start_pass(cinfo: j_decompress_ptr) {
    let idct = (*cinfo).idct as my_idct_ptr;
    let mut ci: c_int;
    let mut i: c_int;
    let mut compptr: *mut jpeg_component_info;
    let mut method: c_int = 0;
    let mut method_ptr: inverse_DCT_method_ptr = None;
    let mut qtbl: *mut JQUANT_TBL;

    ci = 0;
    compptr = (*cinfo).comp_info;
    while ci < (*cinfo).num_components {
        /* Select the proper IDCT routine for this component's scaling */
        match (*compptr).DCT_scaled_size {
            DCTSIZE => match (*cinfo).dct_method {
                JDCT_FLOAT => {
                    method_ptr = Some(jpeg_idct_float);
                    method = JDCT_FLOAT as c_int;
                }
                _ => {
                    ERREXIT!(cinfo, JERR_NOT_COMPILED);
                }
            },
            _ => {
                ERREXIT1!(cinfo, JERR_BAD_DCTSIZE, (*compptr).DCT_scaled_size);
            }
        }
        (*idct).pub_.inverse_DCT[ci as usize] = method_ptr;
        /* Create multiplier table from quant table.
         * However, we can skip this if the component is uninteresting
         * or if we already built the table.  Also, if no quant table
         * has yet been saved for the component, we leave the
         * multiplier table all-zero; we'll be reading zeroes from the
         * coefficient controller's buffer anyway.
         */
        'next: {
            if (*compptr).component_needed == 0 || (*idct).cur_method[ci as usize] == method {
                break 'next;
            }
            qtbl = (*compptr).quant_table;
            if qtbl.is_null() {
                /* happens if no data yet for component */
                break 'next;
            }
            (*idct).cur_method[ci as usize] = method;
            match method as J_DCT_METHOD {
                JDCT_FLOAT => {
                    /* For float AA&N IDCT method, multipliers are equal to quantization
                     * coefficients scaled by scalefactor[row]*scalefactor[col], where
                     *   scalefactor[0] = 1
                     *   scalefactor[k] = cos(k*PI/16) * sqrt(2)    for k=1..7
                     * The multipliers are stored in natural order.
                     */
                    let fmtbl = (*compptr).dct_table as *mut FLOAT_MULT_TYPE;
                    static aanscalefactor: [f64; DCTSIZE as usize] = [
                        1.0, 1.387039845, 1.306562965, 1.175875602, 1.0, 0.785694958, 0.541196100,
                        0.275899379,
                    ];

                    i = 0;
                    for row in 0..DCTSIZE as usize {
                        for col in 0..DCTSIZE as usize {
                            *fmtbl.offset(i as isize) = ((*qtbl).quantval
                                [jpeg_zigzag_order[i as usize] as usize]
                                as f64
                                * aanscalefactor[row]
                                * aanscalefactor[col])
                                as FLOAT_MULT_TYPE;
                            i += 1;
                        }
                    }
                }
                _ => {
                    ERREXIT!(cinfo, JERR_NOT_COMPILED);
                }
            }
        }
        ci += 1;
        compptr = compptr.add(1);
    }
}

/*
 * Initialize IDCT manager.
 */
#[no_mangle]
pub unsafe extern "C" fn jinit_inverse_dct(cinfo: j_decompress_ptr) {
    let idct: my_idct_ptr;
    let mut ci: c_int;
    let mut compptr: *mut jpeg_component_info;

    idct = ((*(*cinfo).mem).alloc_small.unwrap())(
        cinfo as j_common_ptr,
        JPOOL_IMAGE,
        SIZEOF::<my_idct_controller>(),
    ) as my_idct_ptr;
    (*cinfo).idct = idct as *mut jpeg_inverse_dct;
    (*idct).pub_.start_pass = Some(start_pass);

    ci = 0;
    compptr = (*cinfo).comp_info;
    while ci < (*cinfo).num_components {
        /* Allocate and pre-zero a multiplier table for each component */
        (*compptr).dct_table = ((*(*cinfo).mem).alloc_small.unwrap())(
            cinfo as j_common_ptr,
            JPOOL_IMAGE,
            SIZEOF::<multiplier_table>(),
        );
        MEMZERO((*compptr).dct_table as *mut c_void, SIZEOF::<multiplier_table>());
        /* Mark multiplier table not yet set up for any method */
        (*idct).cur_method[ci as usize] = -1;
        ci += 1;
        compptr = compptr.add(1);
    }
}
