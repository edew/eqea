//! jdcoefct.c: the coefficient buffer controller for decompression. This
//! controller is the top level of the JPEG decompressor proper. The
//! coefficient buffer lies between entropy decoding and inverse-DCT steps.
//!
//! Copyright (C) 1994-1995, Thomas G. Lane. This file is part of the
//! Independent JPEG Group's software; see README.IJG.
//!
//! In buffered-image mode, this controller is the interface between
//! input-oriented processing and output-oriented processing.
//! Also, the input side (only) is used when reading a file for transcoding.
//!
//! As compiled here: no D_MULTISCAN_FILES_SUPPORTED and no
//! BLOCK_SMOOTHING_SUPPORTED, so there is only the single-MCU buffer
//! (decompress_onepass); a full buffer (multi-scan, buffered image,
//! transcoding) is JERR_NOT_COMPILED.
//!
//! Found in the C: decompress_onepass writes the IDCT output of the scan's
//! ci'th component (cur_comp_info[ci]) into output_buf[ci], the plane
//! sized for the image's ci'th component (jpeg-6b indexes it by
//! component_index instead). A one-scan file whose SOS lists the
//! components in another order, or one of them twice, gets its planes
//! swapped, which is defined when each scan component is no bigger than
//! the plane it lands in; when its h_samp_factor or v_samp_factor is
//! bigger, the C writes past the plane's rows or row pointers (heap
//! overflow). The port does what the C does in the first case (planes
//! swapped, bit for bit) and in the second stops with
//! ERREXIT1(JERR_BAD_COMPONENT_ID, component_id) before the IDCT; if
//! error_exit returns, that component's blocks are skipped.

use std::ffi::{c_int, c_void};

use crate::jutils::jzero_far;
use crate::*;

/* Block smoothing is only applicable for progressive JPEG, so: */

/* Private buffer controller object */

#[repr(C)]
struct my_coef_controller {
    pub_: jpeg_d_coef_controller, /* public fields */

    /* These variables keep track of the current location of the input side. */
    /* cinfo->input_iMCU_row is also used for this. */
    MCU_ctr: JDIMENSION,         /* counts MCUs processed in current row */
    MCU_vert_offset: c_int,      /* counts MCU rows within iMCU row */
    MCU_rows_per_iMCU_row: c_int, /* number of such rows needed */

    /* The output side's location is represented by cinfo->output_iMCU_row. */

    /* In single-pass modes, it's sufficient to buffer just one MCU.
     * We allocate a workspace of D_MAX_BLOCKS_IN_MCU coefficient blocks,
     * and let the entropy decoder write into that workspace each time.
     * (On 80x86, the workspace is FAR even though it's not really very big;
     * this is to keep the module interfaces unchanged when a large coefficient
     * buffer is necessary.)
     * In multi-pass modes, this array points to the current MCU's blocks
     * within the virtual arrays; it is used only by the input side.
     */
    MCU_buffer: [JBLOCKROW; D_MAX_BLOCKS_IN_MCU as usize],
}

type my_coef_ptr = *mut my_coef_controller;

/// Reset within-iMCU-row counters for a new row (input side)
unsafe fn start_iMCU_row(cinfo: j_decompress_ptr) {
    let coef = (*cinfo).coef as my_coef_ptr;

    /* In an interleaved scan, an MCU row is the same as an iMCU row.
     * In a noninterleaved scan, an iMCU row has v_samp_factor MCU rows.
     * But at the bottom of the image, process only what's left.
     */
    if (*cinfo).comps_in_scan > 1 {
        (*coef).MCU_rows_per_iMCU_row = 1;
    } else {
        if (*cinfo).input_iMCU_row < (*cinfo).total_iMCU_rows.wrapping_sub(1) {
            (*coef).MCU_rows_per_iMCU_row = (*(*cinfo).cur_comp_info[0]).v_samp_factor;
        } else {
            (*coef).MCU_rows_per_iMCU_row = (*(*cinfo).cur_comp_info[0]).last_row_height;
        }
    }

    (*coef).MCU_ctr = 0;
    (*coef).MCU_vert_offset = 0;
}

/*
 * Initialize for an input processing pass.
 */
unsafe extern "C" fn start_input_pass(cinfo: j_decompress_ptr) {
    (*cinfo).input_iMCU_row = 0;
    start_iMCU_row(cinfo);
}

/*
 * Initialize for an output processing pass.
 */
unsafe extern "C" fn start_output_pass(cinfo: j_decompress_ptr) {
    (*cinfo).output_iMCU_row = 0;
}

/// Not in the C: whether the IDCT output of scan component `compptr`
/// fits the plane `output_buf[ci]`, which was sized for the image's
/// component `ci` (see "Found in the C" above).
#[inline]
unsafe fn plane_fits(cinfo: j_decompress_ptr, ci: c_int, compptr: *mut jpeg_component_info) -> bool {
    let plane = (*cinfo).comp_info.offset(ci as isize);
    plane == compptr
        || ((*compptr).h_samp_factor <= (*plane).h_samp_factor
            && (*compptr).v_samp_factor <= (*plane).v_samp_factor)
}

/*
 * Decompress and return some data in the single-pass case.
 * Always attempts to emit one fully interleaved MCU row ("iMCU" row).
 * Input and output must run in lockstep since we have only a one-MCU buffer.
 * Return value is JPEG_ROW_COMPLETED, JPEG_SCAN_COMPLETED, or JPEG_SUSPENDED.
 *
 * NB: output_buf contains a plane for each component in image.
 * For single pass, this is the same as the components in the scan.
 */
unsafe extern "C" fn decompress_onepass(cinfo: j_decompress_ptr, output_buf: JSAMPIMAGE) -> c_int {
    let coef = (*cinfo).coef as my_coef_ptr;
    let mut MCU_col_num: JDIMENSION; /* index of current MCU within row */
    let last_MCU_col: JDIMENSION = (*cinfo).MCUs_per_row.wrapping_sub(1);
    let last_iMCU_row: JDIMENSION = (*cinfo).total_iMCU_rows.wrapping_sub(1);
    let mut blkn: c_int;
    let mut ci: c_int;
    let mut xindex: c_int;
    let mut yindex: c_int;
    let mut yoffset: c_int;
    let mut useful_width: c_int;
    let mut output_ptr: JSAMPARRAY;
    let mut start_col: JDIMENSION;
    let mut output_col: JDIMENSION;
    let mut compptr: *mut jpeg_component_info;
    let mut inverse_DCT: inverse_DCT_method_ptr;

    /* Loop to process as much as one whole iMCU row */
    yoffset = (*coef).MCU_vert_offset;
    while yoffset < (*coef).MCU_rows_per_iMCU_row {
        MCU_col_num = (*coef).MCU_ctr;
        while MCU_col_num <= last_MCU_col {
            /* Try to fetch an MCU.  Entropy decoder expects buffer to be zeroed. */
            jzero_far(
                (*coef).MCU_buffer[0] as *mut c_void,
                ((*cinfo).blocks_in_MCU as usize).wrapping_mul(SIZEOF::<JBLOCK>()),
            );
            if ((*(*cinfo).entropy).decode_mcu.unwrap())(cinfo, (*coef).MCU_buffer.as_mut_ptr()) == 0 {
                /* Suspension forced; update state counters and exit */
                (*coef).MCU_vert_offset = yoffset;
                (*coef).MCU_ctr = MCU_col_num;
                return JPEG_SUSPENDED;
            }
            /* Determine where data should go in output_buf and do the IDCT thing.
             * We skip dummy blocks at the right and bottom edges (but blkn gets
             * incremented past them!).  Note the inner loop relies on having
             * allocated the MCU_buffer[] blocks sequentially.
             */
            blkn = 0; /* index of current DCT block within MCU */
            ci = 0;
            while ci < (*cinfo).comps_in_scan {
                compptr = (*cinfo).cur_comp_info[ci as usize];
                /* Don't bother to IDCT an uninteresting component. */
                if (*compptr).component_needed == 0 {
                    blkn += (*compptr).MCU_blocks;
                    ci += 1;
                    continue;
                }
                /* Not in the C: see "Found in the C" above */
                if !plane_fits(cinfo, ci, compptr) {
                    ERREXIT1!(cinfo, JERR_BAD_COMPONENT_ID, (*compptr).component_id);
                    blkn += (*compptr).MCU_blocks;
                    ci += 1;
                    continue;
                }
                inverse_DCT = (*(*cinfo).idct).inverse_DCT[(*compptr).component_index as usize];
                useful_width = if MCU_col_num < last_MCU_col {
                    (*compptr).MCU_width
                } else {
                    (*compptr).last_col_width
                };
                output_ptr = (*output_buf.offset(ci as isize))
                    .offset((yoffset * (*compptr).DCT_scaled_size) as isize);
                start_col = MCU_col_num.wrapping_mul((*compptr).MCU_sample_width as JDIMENSION);
                yindex = 0;
                while yindex < (*compptr).MCU_height {
                    if (*cinfo).input_iMCU_row < last_iMCU_row
                        || yoffset + yindex < (*compptr).last_row_height
                    {
                        output_col = start_col;
                        xindex = 0;
                        while xindex < useful_width {
                            (inverse_DCT.unwrap())(
                                cinfo,
                                compptr,
                                (*coef).MCU_buffer[(blkn + xindex) as usize] as JCOEFPTR,
                                output_ptr,
                                output_col,
                            );
                            output_col = output_col.wrapping_add((*compptr).DCT_scaled_size as JDIMENSION);
                            xindex += 1;
                        }
                    }
                    blkn += (*compptr).MCU_width;
                    output_ptr = output_ptr.offset((*compptr).DCT_scaled_size as isize);
                    yindex += 1;
                }
                ci += 1;
            }
            MCU_col_num = MCU_col_num.wrapping_add(1);
        }
        /* Completed an MCU row, but perhaps not an iMCU row */
        (*coef).MCU_ctr = 0;
        yoffset += 1;
    }
    /* Completed the iMCU row, advance counters for next one */
    (*cinfo).output_iMCU_row = (*cinfo).output_iMCU_row.wrapping_add(1);
    (*cinfo).input_iMCU_row = (*cinfo).input_iMCU_row.wrapping_add(1);
    if (*cinfo).input_iMCU_row < (*cinfo).total_iMCU_rows {
        start_iMCU_row(cinfo);
        return JPEG_ROW_COMPLETED;
    }
    /* Completed the scan */
    ((*(*cinfo).inputctl).finish_input_pass.unwrap())(cinfo);
    JPEG_SCAN_COMPLETED
}

/*
 * Dummy consume-input routine for single-pass operation.
 */
unsafe extern "C" fn dummy_consume_data(cinfo: j_decompress_ptr) -> c_int {
    JPEG_SUSPENDED /* Always indicate nothing was done */
}

/*
 * Initialize coefficient buffer controller.
 */
#[no_mangle]
pub unsafe extern "C" fn jinit_d_coef_controller(cinfo: j_decompress_ptr, need_full_buffer: boolean) {
    let coef: my_coef_ptr;

    coef = ((*(*cinfo).mem).alloc_small.unwrap())(
        cinfo as j_common_ptr,
        JPOOL_IMAGE,
        SIZEOF::<my_coef_controller>(),
    ) as my_coef_ptr;
    (*cinfo).coef = coef as *mut jpeg_d_coef_controller;
    (*coef).pub_.start_input_pass = Some(start_input_pass);
    (*coef).pub_.start_output_pass = Some(start_output_pass);

    /* Create the coefficient buffer. */
    if need_full_buffer != 0 {
        ERREXIT!(cinfo, JERR_NOT_COMPILED);
    } else {
        /* We only need a single-MCU buffer. */
        let buffer: JBLOCKROW;
        let mut i: c_int;

        buffer = ((*(*cinfo).mem).alloc_large.unwrap())(
            cinfo as j_common_ptr,
            JPOOL_IMAGE,
            D_MAX_BLOCKS_IN_MCU as usize * SIZEOF::<JBLOCK>(),
        ) as JBLOCKROW;
        i = 0;
        while i < D_MAX_BLOCKS_IN_MCU {
            (*coef).MCU_buffer[i as usize] = buffer.offset(i as isize);
            i += 1;
        }
        (*coef).pub_.consume_data = Some(dummy_consume_data);
        (*coef).pub_.decompress_data = Some(decompress_onepass);
        (*coef).pub_.coef_arrays = std::ptr::null_mut(); /* flag for no virtual arrays */
    }
}
