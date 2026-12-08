//! jcprepct.c: the compression preprocessing controller: colour conversion
//! and downsampling, with the bottom-edge padding, and the context rows the
//! input smoothing needs (INPUT_SMOOTHING_SUPPORTED, so
//! CONTEXT_ROWS_SUPPORTED).
//!
//! Copyright (C) 1994, Thomas G. Lane. This file is part of the Independent
//! JPEG Group's software; see README.IJG.

use std::ffi::{c_int, c_long};

use crate::jutils::jcopy_sample_rows;
use crate::*;

/// Private buffer controller object
#[repr(C)]
struct my_prep_controller {
    pub_: jpeg_c_prep_controller, /* public fields */

    /* Downsampling input buffer.  This buffer holds color-converted data
     * until we have enough to do a downsample step.
     */
    color_buf: [JSAMPARRAY; MAX_COMPONENTS as usize],

    rows_to_go: JDIMENSION, /* counts rows remaining in source image */
    next_buf_row: c_int,    /* index of next row to store in color_buf */

    this_row_group: c_int, /* starting row index of group to process */
    next_buf_stop: c_int,  /* downsample when we reach this index */
}

type my_prep_ptr = *mut my_prep_controller;

/// Initialize for a processing pass.
unsafe extern "C" fn start_pass_prep(cinfo: j_compress_ptr, pass_mode: J_BUF_MODE) {
    let prep = (*cinfo).prep as my_prep_ptr;

    if pass_mode != JBUF_PASS_THRU {
        ERREXIT!(cinfo, JERR_BAD_BUFFER_MODE);
    }

    /* Initialize total-height counter for detecting bottom of image */
    (*prep).rows_to_go = (*cinfo).image_height;
    /* Mark the conversion buffer empty */
    (*prep).next_buf_row = 0;
    /* Preset additional state variables for context mode.
     * These aren't used in non-context mode, so we needn't test which mode.
     */
    (*prep).this_row_group = 0;
    /* Set next_buf_stop to stop after two row groups have been read in. */
    (*prep).next_buf_stop = 2 * (*cinfo).max_v_samp_factor;
}

/// Expand an image vertically from height input_rows to height output_rows,
/// by duplicating the bottom row.
unsafe fn expand_bottom_edge(image_data: JSAMPARRAY, num_cols: JDIMENSION, input_rows: c_int, output_rows: c_int) {
    let mut row: c_int;

    row = input_rows;
    while row < output_rows {
        jcopy_sample_rows(image_data, input_rows - 1, image_data, row, 1, num_cols);
        row += 1;
    }
}

/// Process some data in the simple no-context case.
///
/// Preprocessor output data is counted in "row groups".  A row group
/// is defined to be v_samp_factor sample rows of each component.
/// Downsampling will produce this much data from each max_v_samp_factor
/// input rows.
unsafe extern "C" fn pre_process_data(
    cinfo: j_compress_ptr,
    input_buf: JSAMPARRAY,
    in_row_ctr: *mut JDIMENSION,
    in_rows_avail: JDIMENSION,
    output_buf: JSAMPIMAGE,
    out_row_group_ctr: *mut JDIMENSION,
    out_row_groups_avail: JDIMENSION,
) {
    let prep = (*cinfo).prep as my_prep_ptr;
    let mut numrows: c_int;
    let mut ci: c_int;
    let mut inrows: JDIMENSION;
    let mut compptr: *mut jpeg_component_info;

    while *in_row_ctr < in_rows_avail && *out_row_group_ctr < out_row_groups_avail {
        /* Do color conversion to fill the conversion buffer. */
        inrows = in_rows_avail - *in_row_ctr;
        numrows = (*cinfo).max_v_samp_factor - (*prep).next_buf_row;
        numrows = MIN(numrows as JDIMENSION, inrows) as c_int;
        ((*(*cinfo).cconvert).color_convert.unwrap())(
            cinfo,
            input_buf.add(*in_row_ctr as usize),
            (*prep).color_buf.as_mut_ptr(),
            (*prep).next_buf_row as JDIMENSION,
            numrows,
        );
        *in_row_ctr = (*in_row_ctr).wrapping_add(numrows as JDIMENSION);
        (*prep).next_buf_row += numrows;
        (*prep).rows_to_go = (*prep).rows_to_go.wrapping_sub(numrows as JDIMENSION);
        /* If at bottom of image, pad to fill the conversion buffer. */
        if (*prep).rows_to_go == 0 && (*prep).next_buf_row < (*cinfo).max_v_samp_factor {
            ci = 0;
            while ci < (*cinfo).num_components {
                expand_bottom_edge(
                    (*prep).color_buf[ci as usize],
                    (*cinfo).image_width,
                    (*prep).next_buf_row,
                    (*cinfo).max_v_samp_factor,
                );
                ci += 1;
            }
            (*prep).next_buf_row = (*cinfo).max_v_samp_factor;
        }
        /* If we've filled the conversion buffer, empty it. */
        if (*prep).next_buf_row == (*cinfo).max_v_samp_factor {
            ((*(*cinfo).downsample).downsample.unwrap())(
                cinfo,
                (*prep).color_buf.as_mut_ptr(),
                0 as JDIMENSION,
                output_buf,
                *out_row_group_ctr,
            );
            (*prep).next_buf_row = 0;
            *out_row_group_ctr = (*out_row_group_ctr).wrapping_add(1);
        }
        /* If at bottom of image, pad the output to a full iMCU height.
         * Note we assume the caller is providing a one-iMCU-height output buffer!
         */
        if (*prep).rows_to_go == 0 && *out_row_group_ctr < out_row_groups_avail {
            ci = 0;
            compptr = (*cinfo).comp_info;
            while ci < (*cinfo).num_components {
                expand_bottom_edge(
                    *output_buf.add(ci as usize),
                    (*compptr).width_in_blocks.wrapping_mul(DCTSIZE as JDIMENSION),
                    (*out_row_group_ctr).wrapping_mul((*compptr).v_samp_factor as JDIMENSION) as c_int,
                    out_row_groups_avail.wrapping_mul((*compptr).v_samp_factor as JDIMENSION) as c_int,
                );
                ci += 1;
                compptr = compptr.add(1);
            }
            *out_row_group_ctr = out_row_groups_avail;
            break; /* can exit outer loop without test */
        }
    }
}

/// Process some data in the context case.
unsafe extern "C" fn pre_process_context(
    cinfo: j_compress_ptr,
    input_buf: JSAMPARRAY,
    in_row_ctr: *mut JDIMENSION,
    in_rows_avail: JDIMENSION,
    output_buf: JSAMPIMAGE,
    out_row_group_ctr: *mut JDIMENSION,
    out_row_groups_avail: JDIMENSION,
) {
    let prep = (*cinfo).prep as my_prep_ptr;
    let mut numrows: c_int;
    let mut ci: c_int;
    let buf_height: c_int = (*cinfo).max_v_samp_factor * 3;
    let mut inrows: JDIMENSION;
    let mut compptr: *mut jpeg_component_info;

    while *out_row_group_ctr < out_row_groups_avail {
        if *in_row_ctr < in_rows_avail {
            /* Do color conversion to fill the conversion buffer. */
            inrows = in_rows_avail - *in_row_ctr;
            numrows = (*prep).next_buf_stop - (*prep).next_buf_row;
            numrows = MIN(numrows as JDIMENSION, inrows) as c_int;
            ((*(*cinfo).cconvert).color_convert.unwrap())(
                cinfo,
                input_buf.add(*in_row_ctr as usize),
                (*prep).color_buf.as_mut_ptr(),
                (*prep).next_buf_row as JDIMENSION,
                numrows,
            );
            /* Pad at top of image, if first time through */
            if (*prep).rows_to_go == (*cinfo).image_height {
                ci = 0;
                while ci < (*cinfo).num_components {
                    let mut row: c_int;
                    row = 1;
                    while row <= (*cinfo).max_v_samp_factor {
                        jcopy_sample_rows(
                            (*prep).color_buf[ci as usize],
                            0,
                            (*prep).color_buf[ci as usize],
                            -row,
                            1,
                            (*cinfo).image_width,
                        );
                        row += 1;
                    }
                    ci += 1;
                }
            }
            *in_row_ctr = (*in_row_ctr).wrapping_add(numrows as JDIMENSION);
            (*prep).next_buf_row += numrows;
            (*prep).rows_to_go = (*prep).rows_to_go.wrapping_sub(numrows as JDIMENSION);
        } else {
            /* Return for more data, unless we are at the bottom of the image. */
            if (*prep).rows_to_go != 0 {
                break;
            }
        }
        /* If at bottom of image, pad to fill the conversion buffer. */
        if (*prep).rows_to_go == 0 && (*prep).next_buf_row < (*prep).next_buf_stop {
            ci = 0;
            while ci < (*cinfo).num_components {
                expand_bottom_edge(
                    (*prep).color_buf[ci as usize],
                    (*cinfo).image_width,
                    (*prep).next_buf_row,
                    (*prep).next_buf_stop,
                );
                ci += 1;
            }
            (*prep).next_buf_row = (*prep).next_buf_stop;
        }
        /* If we've gotten enough data, downsample a row group. */
        if (*prep).next_buf_row == (*prep).next_buf_stop {
            ((*(*cinfo).downsample).downsample.unwrap())(
                cinfo,
                (*prep).color_buf.as_mut_ptr(),
                (*prep).this_row_group as JDIMENSION,
                output_buf,
                *out_row_group_ctr,
            );
            *out_row_group_ctr = (*out_row_group_ctr).wrapping_add(1);
            /* Advance pointers with wraparound as necessary. */
            (*prep).this_row_group += (*cinfo).max_v_samp_factor;
            if (*prep).this_row_group >= buf_height {
                (*prep).this_row_group = 0;
            }
            if (*prep).next_buf_row >= buf_height {
                (*prep).next_buf_row = 0;
            }
            (*prep).next_buf_stop = (*prep).next_buf_row + (*cinfo).max_v_samp_factor;
        }
        /* If at bottom of image, pad the output to a full iMCU height.
         * Note we assume the caller is providing a one-iMCU-height output buffer!
         */
        if (*prep).rows_to_go == 0 && *out_row_group_ctr < out_row_groups_avail {
            ci = 0;
            compptr = (*cinfo).comp_info;
            while ci < (*cinfo).num_components {
                expand_bottom_edge(
                    *output_buf.add(ci as usize),
                    (*compptr).width_in_blocks.wrapping_mul(DCTSIZE as JDIMENSION),
                    (*out_row_group_ctr).wrapping_mul((*compptr).v_samp_factor as JDIMENSION) as c_int,
                    out_row_groups_avail.wrapping_mul((*compptr).v_samp_factor as JDIMENSION) as c_int,
                );
                ci += 1;
                compptr = compptr.add(1);
            }
            *out_row_group_ctr = out_row_groups_avail;
            break; /* can exit outer loop without test */
        }
    }
}

/// Create the wrapped-around downsampling input buffer needed for context mode.
unsafe fn create_context_buffer(cinfo: j_compress_ptr) {
    let prep = (*cinfo).prep as my_prep_ptr;
    let rgroup_height: c_int = (*cinfo).max_v_samp_factor;
    let mut ci: c_int;
    let mut i: c_int;
    let mut compptr: *mut jpeg_component_info;
    let mut true_buffer: JSAMPARRAY;
    let mut fake_buffer: JSAMPARRAY;

    /* Grab enough space for fake row pointers for all the components;
     * we need five row groups' worth of pointers for each component.
     */
    fake_buffer = ((*(*cinfo).mem).alloc_small.unwrap())(
        cinfo as j_common_ptr,
        JPOOL_IMAGE,
        (((*cinfo).num_components * 5 * rgroup_height) as usize).wrapping_mul(SIZEOF::<JSAMPROW>()),
    ) as JSAMPARRAY;

    ci = 0;
    compptr = (*cinfo).comp_info;
    while ci < (*cinfo).num_components {
        /* Allocate the actual buffer space (3 row groups) for this component.
         * We make the buffer wide enough to allow the downsampler to edge-expand
         * horizontally within the buffer, if it so chooses.
         */
        true_buffer = ((*(*cinfo).mem).alloc_sarray.unwrap())(
            cinfo as j_common_ptr,
            JPOOL_IMAGE,
            (((*compptr).width_in_blocks as c_long * DCTSIZE as c_long * (*cinfo).max_h_samp_factor as c_long)
                / (*compptr).h_samp_factor as c_long) as JDIMENSION,
            (3 * rgroup_height) as JDIMENSION,
        );
        /* Copy true buffer row pointers into the middle of the fake row array */
        MEMCOPY(
            fake_buffer.offset(rgroup_height as isize) as *mut std::ffi::c_void,
            true_buffer as *const std::ffi::c_void,
            ((3 * rgroup_height) as usize).wrapping_mul(SIZEOF::<JSAMPROW>()),
        );
        /* Fill in the above and below wraparound pointers */
        i = 0;
        while i < rgroup_height {
            *fake_buffer.offset(i as isize) = *true_buffer.offset((2 * rgroup_height + i) as isize);
            *fake_buffer.offset((4 * rgroup_height + i) as isize) = *true_buffer.offset(i as isize);
            i += 1;
        }
        (*prep).color_buf[ci as usize] = fake_buffer.offset(rgroup_height as isize);
        fake_buffer = fake_buffer.offset((5 * rgroup_height) as isize); /* point to space for next component */
        ci += 1;
        compptr = compptr.add(1);
    }
}

/// Initialize preprocessing controller.
#[no_mangle]
pub unsafe extern "C" fn jinit_c_prep_controller(cinfo: j_compress_ptr, need_full_buffer: boolean) {
    let prep: my_prep_ptr;
    let mut ci: c_int;
    let mut compptr: *mut jpeg_component_info;

    if need_full_buffer != 0 {
        /* safety check */
        ERREXIT!(cinfo, JERR_BAD_BUFFER_MODE);
    }

    prep = ((*(*cinfo).mem).alloc_small.unwrap())(
        cinfo as j_common_ptr,
        JPOOL_IMAGE,
        SIZEOF::<my_prep_controller>(),
    ) as my_prep_ptr;
    (*cinfo).prep = prep as *mut jpeg_c_prep_controller;
    (*prep).pub_.start_pass = Some(start_pass_prep);

    /* Allocate the color conversion buffer.
     * We make the buffer wide enough to allow the downsampler to edge-expand
     * horizontally within the buffer, if it so chooses.
     */
    if (*(*cinfo).downsample).need_context_rows != 0 {
        /* Set up to provide context rows */
        (*prep).pub_.pre_process_data = Some(pre_process_context);
        create_context_buffer(cinfo);
    } else {
        /* No context, just make it tall enough for one row group */
        (*prep).pub_.pre_process_data = Some(pre_process_data);
        ci = 0;
        compptr = (*cinfo).comp_info;
        while ci < (*cinfo).num_components {
            (*prep).color_buf[ci as usize] = ((*(*cinfo).mem).alloc_sarray.unwrap())(
                cinfo as j_common_ptr,
                JPOOL_IMAGE,
                (((*compptr).width_in_blocks as c_long * DCTSIZE as c_long * (*cinfo).max_h_samp_factor as c_long)
                    / (*compptr).h_samp_factor as c_long) as JDIMENSION,
                (*cinfo).max_v_samp_factor as JDIMENSION,
            );
            ci += 1;
            compptr = compptr.add(1);
        }
    }
}
