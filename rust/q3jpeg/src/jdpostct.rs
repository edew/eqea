//! jdpostct.c: the decompression postprocessing controller. This
//! controller manages the upsampling, color conversion, and color
//! quantization/reduction steps; specifically, it controls the buffering
//! between upsample/color conversion and color quantization/reduction.
//!
//! Copyright (C) 1994, Thomas G. Lane. This file is part of the Independent
//! JPEG Group's software; see README.IJG.
//!
//! If no color quantization/reduction is required, then this module has no
//! work to do, and it just hands off to the upsample/color conversion code.
//! An integrated upsample/convert/quantize process would replace this
//! module entirely.
//!
//! As compiled here: no QUANT_2PASS_SUPPORTED, so there are no
//! post_process_prepass and post_process_2pass, and a full buffer is
//! JERR_BAD_BUFFER_MODE.

use std::ffi::c_int;

use crate::*;

/* Private buffer controller object */

#[repr(C)]
struct my_post_controller {
    pub_: jpeg_d_post_controller, /* public fields */

    /* Color quantization source buffer: this holds output data from
     * the upsample/color conversion step to be passed to the quantizer.
     * For two-pass color quantization, we need a full-image buffer;
     * for one-pass operation, a strip buffer is sufficient.
     */
    whole_image: jvirt_sarray_ptr, /* virtual array, or NULL if one-pass */
    buffer: JSAMPARRAY,            /* strip buffer, or current strip of virtual */
    strip_height: JDIMENSION,      /* buffer size in rows */
    /* for two-pass mode only: */
    starting_row: JDIMENSION, /* row # of first row in current strip */
    next_row: JDIMENSION,     /* index of next row to fill/empty in strip */
}

type my_post_ptr = *mut my_post_controller;

/*
 * Initialize for a processing pass.
 */
unsafe extern "C" fn start_pass_dpost(cinfo: j_decompress_ptr, pass_mode: J_BUF_MODE) {
    let post = (*cinfo).post as my_post_ptr;

    match pass_mode {
        JBUF_PASS_THRU => {
            if (*cinfo).quantize_colors != 0 {
                /* Single-pass processing with color quantization. */
                (*post).pub_.post_process_data = Some(post_process_1pass);
                /* We could be doing buffered-image output before starting a 2-pass
                 * color quantization; in that case, jinit_d_post_controller did not
                 * allocate a strip buffer.  Use the virtual-array buffer as workspace.
                 */
                if (*post).buffer.is_null() {
                    (*post).buffer = ((*(*cinfo).mem).access_virt_sarray.unwrap())(
                        cinfo as j_common_ptr,
                        (*post).whole_image,
                        0 as JDIMENSION,
                        (*post).strip_height,
                        TRUE,
                    );
                }
            } else {
                /* For single-pass processing without color quantization,
                 * I have no work to do; just call the upsampler directly.
                 */
                (*post).pub_.post_process_data = (*(*cinfo).upsample).upsample;
            }
        }
        _ => {
            ERREXIT!(cinfo, JERR_BAD_BUFFER_MODE);
        }
    }
    (*post).next_row = 0;
    (*post).starting_row = 0;
}

/*
 * Process some data in the one-pass (strip buffer) case.
 * This is used for color precision reduction as well as one-pass quantization.
 */
unsafe extern "C" fn post_process_1pass(
    cinfo: j_decompress_ptr,
    input_buf: JSAMPIMAGE,
    in_row_group_ctr: *mut JDIMENSION,
    in_row_groups_avail: JDIMENSION,
    output_buf: JSAMPARRAY,
    out_row_ctr: *mut JDIMENSION,
    out_rows_avail: JDIMENSION,
) {
    let post = (*cinfo).post as my_post_ptr;
    let mut num_rows: JDIMENSION;
    let mut max_rows: JDIMENSION;

    /* Fill the buffer, but not more than what we can dump out in one go. */
    /* Note we rely on the upsampler to detect bottom of image. */
    max_rows = out_rows_avail.wrapping_sub(*out_row_ctr);
    if max_rows > (*post).strip_height {
        max_rows = (*post).strip_height;
    }
    num_rows = 0;
    ((*(*cinfo).upsample).upsample.unwrap())(
        cinfo,
        input_buf,
        in_row_group_ctr,
        in_row_groups_avail,
        (*post).buffer,
        &mut num_rows,
        max_rows,
    );
    /* Quantize and emit data. */
    ((*(*cinfo).cquantize).color_quantize.unwrap())(
        cinfo,
        (*post).buffer,
        output_buf.offset(*out_row_ctr as isize),
        num_rows as c_int,
    );
    *out_row_ctr = (*out_row_ctr).wrapping_add(num_rows);
}

/*
 * Initialize postprocessing controller.
 */
#[no_mangle]
pub unsafe extern "C" fn jinit_d_post_controller(cinfo: j_decompress_ptr, need_full_buffer: boolean) {
    let post: my_post_ptr;

    post = ((*(*cinfo).mem).alloc_small.unwrap())(
        cinfo as j_common_ptr,
        JPOOL_IMAGE,
        SIZEOF::<my_post_controller>(),
    ) as my_post_ptr;
    (*cinfo).post = post as *mut jpeg_d_post_controller;
    (*post).pub_.start_pass = Some(start_pass_dpost);
    (*post).whole_image = std::ptr::null_mut(); /* flag for no virtual arrays */
    (*post).buffer = std::ptr::null_mut(); /* flag for no strip buffer */

    /* Create the quantization buffer, if needed */
    if (*cinfo).quantize_colors != 0 {
        /* The buffer strip height is max_v_samp_factor, which is typically
         * an efficient number of rows for upsampling to return.
         * (In the presence of output rescaling, we might want to be smarter?)
         */
        (*post).strip_height = (*cinfo).max_v_samp_factor as JDIMENSION;
        if need_full_buffer != 0 {
            /* Two-pass color quantization: need full-image storage. */
            /* We round up the number of rows to a multiple of the strip height. */
            ERREXIT!(cinfo, JERR_BAD_BUFFER_MODE);
        } else {
            /* One-pass color quantization: just make a strip buffer. */
            (*post).buffer = ((*(*cinfo).mem).alloc_sarray.unwrap())(
                cinfo as j_common_ptr,
                JPOOL_IMAGE,
                (*cinfo).output_width.wrapping_mul((*cinfo).out_color_components as JDIMENSION),
                (*post).strip_height,
            );
        }
    }
}
