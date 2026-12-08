//! jccoefct.c: the coefficient buffer controller for compression: between
//! the forward-DCT and the entropy encoder, with the full-image buffer the
//! multi-pass modes need (FULL_COEF_BUFFER_SUPPORTED: ENTROPY_OPT_SUPPORTED
//! and C_MULTISCAN_FILES_SUPPORTED are both defined).
//!
//! Copyright (C) 1994-1995, Thomas G. Lane. This file is part of the
//! Independent JPEG Group's software; see README.IJG.

use std::ffi::{c_int, c_long, c_void};

use crate::jutils::{jround_up, jzero_far};
use crate::*;

/// Private buffer controller object
#[repr(C)]
struct my_coef_controller {
    pub_: jpeg_c_coef_controller, /* public fields */

    iMCU_row_num: JDIMENSION,    /* iMCU row # within image */
    mcu_ctr: JDIMENSION,         /* counts MCUs processed in current row */
    MCU_vert_offset: c_int,      /* counts MCU rows within iMCU row */
    MCU_rows_per_iMCU_row: c_int, /* number of such rows needed */

    /* For single-pass compression, it's sufficient to buffer just one MCU
     * (although this may prove a bit slow in practice).  We allocate a
     * workspace of C_MAX_BLOCKS_IN_MCU coefficient blocks, and reuse it for each
     * MCU constructed and sent.  (On 80x86, the workspace is FAR even though
     * it's not really very big; this is to keep the module interfaces unchanged
     * when a large coefficient buffer is necessary.)
     * In multi-pass modes, this array points to the current MCU's blocks
     * within the virtual arrays.
     */
    MCU_buffer: [JBLOCKROW; C_MAX_BLOCKS_IN_MCU as usize],

    /* In multi-pass modes, we need a virtual block array for each component. */
    whole_image: [jvirt_barray_ptr; MAX_COMPONENTS as usize],
}

type my_coef_ptr = *mut my_coef_controller;

/// Reset within-iMCU-row counters for a new row
unsafe fn start_iMCU_row(cinfo: j_compress_ptr) {
    let coef = (*cinfo).coef as my_coef_ptr;

    /* In an interleaved scan, an MCU row is the same as an iMCU row.
     * In a noninterleaved scan, an iMCU row has v_samp_factor MCU rows.
     * But at the bottom of the image, process only what's left.
     */
    if (*cinfo).comps_in_scan > 1 {
        (*coef).MCU_rows_per_iMCU_row = 1;
    } else {
        if (*coef).iMCU_row_num < (*cinfo).total_iMCU_rows.wrapping_sub(1) {
            (*coef).MCU_rows_per_iMCU_row = (*(*cinfo).cur_comp_info[0]).v_samp_factor;
        } else {
            (*coef).MCU_rows_per_iMCU_row = (*(*cinfo).cur_comp_info[0]).last_row_height;
        }
    }

    (*coef).mcu_ctr = 0;
    (*coef).MCU_vert_offset = 0;
}

/// Initialize for a processing pass.
unsafe extern "C" fn start_pass_coef(cinfo: j_compress_ptr, pass_mode: J_BUF_MODE) {
    let coef = (*cinfo).coef as my_coef_ptr;

    (*coef).iMCU_row_num = 0;
    start_iMCU_row(cinfo);

    match pass_mode {
        JBUF_PASS_THRU => {
            if !(*coef).whole_image[0].is_null() {
                ERREXIT!(cinfo, JERR_BAD_BUFFER_MODE);
            }
            (*coef).pub_.compress_data = Some(compress_data);
        }
        JBUF_SAVE_AND_PASS => {
            if (*coef).whole_image[0].is_null() {
                ERREXIT!(cinfo, JERR_BAD_BUFFER_MODE);
            }
            (*coef).pub_.compress_data = Some(compress_first_pass);
        }
        JBUF_CRANK_DEST => {
            if (*coef).whole_image[0].is_null() {
                ERREXIT!(cinfo, JERR_BAD_BUFFER_MODE);
            }
            (*coef).pub_.compress_data = Some(compress_output);
        }
        _ => {
            ERREXIT!(cinfo, JERR_BAD_BUFFER_MODE);
        }
    }
}

/// Process some data in the single-pass case.
/// We process the equivalent of one fully interleaved MCU row ("iMCU" row)
/// per call, ie, v_samp_factor block rows for each component in the image.
/// Returns TRUE if the iMCU row is completed, FALSE if suspended.
///
/// NB: input_buf contains a plane for each component in image.
/// For single pass, this is the same as the components in the scan.
unsafe extern "C" fn compress_data(cinfo: j_compress_ptr, input_buf: JSAMPIMAGE) -> boolean {
    let coef = (*cinfo).coef as my_coef_ptr;
    let mut MCU_col_num: JDIMENSION; /* index of current MCU within row */
    let last_MCU_col: JDIMENSION = (*cinfo).MCUs_per_row.wrapping_sub(1);
    let last_iMCU_row: JDIMENSION = (*cinfo).total_iMCU_rows.wrapping_sub(1);
    let mut blkn: c_int;
    let mut bi: c_int;
    let mut ci: c_int;
    let mut yindex: c_int;
    let mut yoffset: c_int;
    let mut blockcnt: c_int;
    let mut ypos: JDIMENSION;
    let mut xpos: JDIMENSION;
    let mut compptr: *mut jpeg_component_info;

    /* Loop to write as much as one whole iMCU row */
    yoffset = (*coef).MCU_vert_offset;
    while yoffset < (*coef).MCU_rows_per_iMCU_row {
        MCU_col_num = (*coef).mcu_ctr;
        while MCU_col_num <= last_MCU_col {
            /* Determine where data comes from in input_buf and do the DCT thing.
             * Each call on forward_DCT processes a horizontal row of DCT blocks
             * as wide as an MCU; we rely on having allocated the MCU_buffer[] blocks
             * sequentially.  Dummy blocks at the right or bottom edge are filled in
             * specially.  The data in them does not matter for image reconstruction,
             * so we fill them with values that will encode to the smallest amount of
             * data, viz: all zeroes in the AC entries, DC entries equal to previous
             * block's DC value.  (Thanks to Thomas Kinsman for this idea.)
             */
            blkn = 0;
            ci = 0;
            while ci < (*cinfo).comps_in_scan {
                compptr = (*cinfo).cur_comp_info[ci as usize];
                blockcnt = if MCU_col_num < last_MCU_col { (*compptr).MCU_width } else { (*compptr).last_col_width };
                xpos = MCU_col_num.wrapping_mul((*compptr).MCU_sample_width as JDIMENSION);
                ypos = (yoffset as JDIMENSION).wrapping_mul(DCTSIZE as JDIMENSION);
                yindex = 0;
                while yindex < (*compptr).MCU_height {
                    if (*coef).iMCU_row_num < last_iMCU_row || yoffset + yindex < (*compptr).last_row_height {
                        ((*(*cinfo).fdct).forward_DCT.unwrap())(
                            cinfo,
                            compptr,
                            *input_buf.add(ci as usize),
                            (*coef).MCU_buffer[blkn as usize],
                            ypos,
                            xpos,
                            blockcnt as JDIMENSION,
                        );
                        if blockcnt < (*compptr).MCU_width {
                            /* Create some dummy blocks at the right edge of the image. */
                            jzero_far(
                                (*coef).MCU_buffer[(blkn + blockcnt) as usize] as *mut c_void,
                                (((*compptr).MCU_width - blockcnt) as usize).wrapping_mul(SIZEOF::<JBLOCK>()),
                            );
                            bi = blockcnt;
                            while bi < (*compptr).MCU_width {
                                (*(*coef).MCU_buffer[(blkn + bi) as usize])[0] =
                                    (*(*coef).MCU_buffer[(blkn + bi - 1) as usize])[0];
                                bi += 1;
                            }
                        }
                    } else {
                        /* Create a row of dummy blocks at the bottom of the image. */
                        jzero_far(
                            (*coef).MCU_buffer[blkn as usize] as *mut c_void,
                            ((*compptr).MCU_width as usize).wrapping_mul(SIZEOF::<JBLOCK>()),
                        );
                        bi = 0;
                        while bi < (*compptr).MCU_width {
                            (*(*coef).MCU_buffer[(blkn + bi) as usize])[0] =
                                (*(*coef).MCU_buffer[(blkn - 1) as usize])[0];
                            bi += 1;
                        }
                    }
                    blkn += (*compptr).MCU_width;
                    ypos = ypos.wrapping_add(DCTSIZE as JDIMENSION);
                    yindex += 1;
                }
                ci += 1;
            }
            /* Try to write the MCU.  In event of a suspension failure, we will
             * re-DCT the MCU on restart (a bit inefficient, could be fixed...)
             */
            if ((*(*cinfo).entropy).encode_mcu.unwrap())(cinfo, (*coef).MCU_buffer.as_mut_ptr()) == 0 {
                /* Suspension forced; update state counters and exit */
                (*coef).MCU_vert_offset = yoffset;
                (*coef).mcu_ctr = MCU_col_num;
                return FALSE;
            }
            MCU_col_num = MCU_col_num.wrapping_add(1);
        }
        /* Completed an MCU row, but perhaps not an iMCU row */
        (*coef).mcu_ctr = 0;
        yoffset += 1;
    }
    /* Completed the iMCU row, advance counters for next one */
    (*coef).iMCU_row_num = (*coef).iMCU_row_num.wrapping_add(1);
    start_iMCU_row(cinfo);
    TRUE
}

/// Process some data in the first pass of a multi-pass case.
/// We process the equivalent of one fully interleaved MCU row ("iMCU" row)
/// per call, ie, v_samp_factor block rows for each component in the image.
/// This amount of data is read from the source buffer, DCT'd and quantized,
/// and saved into the virtual arrays.  We also generate suitable dummy blocks
/// as needed at the right and lower edges.  (The dummy blocks are constructed
/// in the virtual arrays, which have been padded appropriately.)  This makes
/// it possible for subsequent passes not to worry about real vs. dummy blocks.
///
/// We must also emit the data to the entropy encoder.  This is conveniently
/// done by calling compress_output() after we've loaded the current strip
/// of the virtual arrays.
///
/// NB: input_buf contains a plane for each component in image.  All
/// components are DCT'd and loaded into the virtual arrays in this pass.
/// However, it may be that only a subset of the components are emitted to
/// the entropy encoder during this first pass; be careful about looking
/// at the scan-dependent variables (MCU dimensions, etc).
unsafe extern "C" fn compress_first_pass(cinfo: j_compress_ptr, input_buf: JSAMPIMAGE) -> boolean {
    let coef = (*cinfo).coef as my_coef_ptr;
    let last_iMCU_row: JDIMENSION = (*cinfo).total_iMCU_rows.wrapping_sub(1);
    let mut blocks_across: JDIMENSION;
    let mut MCUs_across: JDIMENSION;
    let mut MCUindex: JDIMENSION;
    let mut bi: c_int;
    let mut ci: c_int;
    let mut h_samp_factor: c_int;
    let mut block_row: c_int;
    let mut block_rows: c_int;
    let mut ndummy: c_int;
    let mut lastDC: JCOEF;
    let mut compptr: *mut jpeg_component_info;
    let mut buffer: JBLOCKARRAY;
    let mut thisblockrow: JBLOCKROW;
    let mut lastblockrow: JBLOCKROW;

    ci = 0;
    compptr = (*cinfo).comp_info;
    while ci < (*cinfo).num_components {
        /* Align the virtual buffer for this component. */
        buffer = ((*(*cinfo).mem).access_virt_barray.unwrap())(
            cinfo as j_common_ptr,
            (*coef).whole_image[ci as usize],
            (*coef).iMCU_row_num.wrapping_mul((*compptr).v_samp_factor as JDIMENSION),
            (*compptr).v_samp_factor as JDIMENSION,
            TRUE,
        );
        /* Count non-dummy DCT block rows in this iMCU row. */
        if (*coef).iMCU_row_num < last_iMCU_row {
            block_rows = (*compptr).v_samp_factor;
        } else {
            /* NB: can't use last_row_height here, since may not be set! */
            block_rows = ((*compptr).height_in_blocks % (*compptr).v_samp_factor as JDIMENSION) as c_int;
            if block_rows == 0 {
                block_rows = (*compptr).v_samp_factor;
            }
        }
        blocks_across = (*compptr).width_in_blocks;
        h_samp_factor = (*compptr).h_samp_factor;
        /* Count number of dummy blocks to be added at the right margin. */
        ndummy = (blocks_across % h_samp_factor as JDIMENSION) as c_int;
        if ndummy > 0 {
            ndummy = h_samp_factor - ndummy;
        }
        /* Perform DCT for all non-dummy blocks in this iMCU row.  Each call
         * on forward_DCT processes a complete horizontal row of DCT blocks.
         */
        block_row = 0;
        while block_row < block_rows {
            thisblockrow = *buffer.offset(block_row as isize);
            ((*(*cinfo).fdct).forward_DCT.unwrap())(
                cinfo,
                compptr,
                *input_buf.add(ci as usize),
                thisblockrow,
                (block_row * DCTSIZE) as JDIMENSION,
                0 as JDIMENSION,
                blocks_across,
            );
            if ndummy > 0 {
                /* Create dummy blocks at the right edge of the image. */
                thisblockrow = thisblockrow.add(blocks_across as usize); /* => first dummy block */
                jzero_far(thisblockrow as *mut c_void, (ndummy as usize).wrapping_mul(SIZEOF::<JBLOCK>()));
                lastDC = (*thisblockrow.offset(-1))[0];
                bi = 0;
                while bi < ndummy {
                    (*thisblockrow.offset(bi as isize))[0] = lastDC;
                    bi += 1;
                }
            }
            block_row += 1;
        }
        /* If at end of image, create dummy block rows as needed.
         * The tricky part here is that within each MCU, we want the DC values
         * of the dummy blocks to match the last real block's DC value.
         * This squeezes a few more bytes out of the resulting file...
         */
        if (*coef).iMCU_row_num == last_iMCU_row {
            blocks_across = blocks_across.wrapping_add(ndummy as JDIMENSION); /* include lower right corner */
            MCUs_across = blocks_across / h_samp_factor as JDIMENSION;
            block_row = block_rows;
            while block_row < (*compptr).v_samp_factor {
                thisblockrow = *buffer.offset(block_row as isize);
                lastblockrow = *buffer.offset((block_row - 1) as isize);
                jzero_far(thisblockrow as *mut c_void, (blocks_across as usize).wrapping_mul(SIZEOF::<JBLOCK>()));
                MCUindex = 0;
                while MCUindex < MCUs_across {
                    lastDC = (*lastblockrow.offset((h_samp_factor - 1) as isize))[0];
                    bi = 0;
                    while bi < h_samp_factor {
                        (*thisblockrow.offset(bi as isize))[0] = lastDC;
                        bi += 1;
                    }
                    thisblockrow = thisblockrow.offset(h_samp_factor as isize);
                    lastblockrow = lastblockrow.offset(h_samp_factor as isize);
                    MCUindex += 1;
                }
                block_row += 1;
            }
        }
        ci += 1;
        compptr = compptr.add(1);
    }
    /* NB: compress_output will increment iMCU_row_num if successful.
     * A suspension return will result in redoing all the work above next time.
     */

    /* Emit data to the entropy encoder, sharing code with subsequent passes */
    compress_output(cinfo, input_buf)
}

/// Process some data in subsequent passes of a multi-pass case.
/// We process the equivalent of one fully interleaved MCU row ("iMCU" row)
/// per call, ie, v_samp_factor block rows for each component in the scan.
/// The data is obtained from the virtual arrays and fed to the entropy coder.
/// Returns TRUE if the iMCU row is completed, FALSE if suspended.
///
/// NB: input_buf is ignored; it is likely to be a NULL pointer.
unsafe extern "C" fn compress_output(cinfo: j_compress_ptr, input_buf: JSAMPIMAGE) -> boolean {
    let coef = (*cinfo).coef as my_coef_ptr;
    let mut MCU_col_num: JDIMENSION; /* index of current MCU within row */
    let mut blkn: c_int;
    let mut ci: c_int;
    let mut xindex: c_int;
    let mut yindex: c_int;
    let mut yoffset: c_int;
    let mut start_col: JDIMENSION;
    let mut buffer: [JBLOCKARRAY; MAX_COMPS_IN_SCAN as usize] = [std::ptr::null_mut(); MAX_COMPS_IN_SCAN as usize];
    let mut buffer_ptr: JBLOCKROW;
    let mut compptr: *mut jpeg_component_info;

    /* Align the virtual buffers for the components used in this scan.
     * NB: during first pass, this is safe only because the buffers will
     * already be aligned properly, so jmemmgr.c won't need to do any I/O.
     */
    ci = 0;
    while ci < (*cinfo).comps_in_scan {
        compptr = (*cinfo).cur_comp_info[ci as usize];
        buffer[ci as usize] = ((*(*cinfo).mem).access_virt_barray.unwrap())(
            cinfo as j_common_ptr,
            (*coef).whole_image[(*compptr).component_index as usize],
            (*coef).iMCU_row_num.wrapping_mul((*compptr).v_samp_factor as JDIMENSION),
            (*compptr).v_samp_factor as JDIMENSION,
            FALSE,
        );
        ci += 1;
    }

    /* Loop to process one whole iMCU row */
    yoffset = (*coef).MCU_vert_offset;
    while yoffset < (*coef).MCU_rows_per_iMCU_row {
        MCU_col_num = (*coef).mcu_ctr;
        while MCU_col_num < (*cinfo).MCUs_per_row {
            /* Construct list of pointers to DCT blocks belonging to this MCU */
            blkn = 0; /* index of current DCT block within MCU */
            ci = 0;
            while ci < (*cinfo).comps_in_scan {
                compptr = (*cinfo).cur_comp_info[ci as usize];
                start_col = MCU_col_num.wrapping_mul((*compptr).MCU_width as JDIMENSION);
                yindex = 0;
                while yindex < (*compptr).MCU_height {
                    buffer_ptr = (*buffer[ci as usize].offset((yindex + yoffset) as isize)).add(start_col as usize);
                    xindex = 0;
                    while xindex < (*compptr).MCU_width {
                        (*coef).MCU_buffer[blkn as usize] = buffer_ptr;
                        blkn += 1;
                        buffer_ptr = buffer_ptr.add(1);
                        xindex += 1;
                    }
                    yindex += 1;
                }
                ci += 1;
            }
            /* Try to write the MCU. */
            if ((*(*cinfo).entropy).encode_mcu.unwrap())(cinfo, (*coef).MCU_buffer.as_mut_ptr()) == 0 {
                /* Suspension forced; update state counters and exit */
                (*coef).MCU_vert_offset = yoffset;
                (*coef).mcu_ctr = MCU_col_num;
                return FALSE;
            }
            MCU_col_num = MCU_col_num.wrapping_add(1);
        }
        /* Completed an MCU row, but perhaps not an iMCU row */
        (*coef).mcu_ctr = 0;
        yoffset += 1;
    }
    /* Completed the iMCU row, advance counters for next one */
    (*coef).iMCU_row_num = (*coef).iMCU_row_num.wrapping_add(1);
    start_iMCU_row(cinfo);
    TRUE
}

/// Initialize coefficient buffer controller.
#[no_mangle]
pub unsafe extern "C" fn jinit_c_coef_controller(cinfo: j_compress_ptr, need_full_buffer: boolean) {
    let coef: my_coef_ptr;

    coef = ((*(*cinfo).mem).alloc_small.unwrap())(
        cinfo as j_common_ptr,
        JPOOL_IMAGE,
        SIZEOF::<my_coef_controller>(),
    ) as my_coef_ptr;
    (*cinfo).coef = coef as *mut jpeg_c_coef_controller;
    (*coef).pub_.start_pass = Some(start_pass_coef);

    /* Create the coefficient buffer. */
    if need_full_buffer != 0 {
        /* Allocate a full-image virtual array for each component, */
        /* padded to a multiple of samp_factor DCT blocks in each direction. */
        let mut ci: c_int;
        let mut compptr: *mut jpeg_component_info;

        ci = 0;
        compptr = (*cinfo).comp_info;
        while ci < (*cinfo).num_components {
            (*coef).whole_image[ci as usize] = ((*(*cinfo).mem).request_virt_barray.unwrap())(
                cinfo as j_common_ptr,
                JPOOL_IMAGE,
                FALSE,
                jround_up((*compptr).width_in_blocks as c_long, (*compptr).h_samp_factor as c_long) as JDIMENSION,
                jround_up((*compptr).height_in_blocks as c_long, (*compptr).v_samp_factor as c_long) as JDIMENSION,
                (*compptr).v_samp_factor as JDIMENSION,
            );
            ci += 1;
            compptr = compptr.add(1);
        }
    } else {
        /* We only need a single-MCU buffer. */
        let buffer: JBLOCKROW;
        let mut i: c_int;

        buffer = ((*(*cinfo).mem).alloc_large.unwrap())(
            cinfo as j_common_ptr,
            JPOOL_IMAGE,
            C_MAX_BLOCKS_IN_MCU as usize * SIZEOF::<JBLOCK>(),
        ) as JBLOCKROW;
        i = 0;
        while i < C_MAX_BLOCKS_IN_MCU {
            (*coef).MCU_buffer[i as usize] = buffer.offset(i as isize);
            i += 1;
        }
        (*coef).whole_image[0] = std::ptr::null_mut();
    }
}
