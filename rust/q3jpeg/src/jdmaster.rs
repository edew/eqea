//! jdmaster.c: master control logic for the JPEG decompressor. These
//! routines are concerned with selecting the modules to be executed and
//! with determining the number of passes and the work to be done in each
//! pass.
//!
//! Copyright (C) 1991-1995, Thomas G. Lane. This file is part of the
//! Independent JPEG Group's software; see README.IJG.
//!
//! As compiled here: no merged upsampling (use_merged_upsample is always
//! FALSE), no IDCT scaling (output is image size), no colour quantizers
//! (any quantization is JERR_NOT_COMPILED), no progressive decoding and
//! no multi-scan progress accounting, and no jpeg_new_colormap.

use std::ffi::{c_int, c_long, c_void};

use crate::jdcoefct::jinit_d_coef_controller;
use crate::jdcolor::jinit_color_deconverter;
use crate::jddctmgr::jinit_inverse_dct;
use crate::jdhuff::jinit_huff_decoder;
use crate::jdmainct::jinit_d_main_controller;
use crate::jdpostct::jinit_d_post_controller;
use crate::jdsample::jinit_upsampler;
use crate::*;

/* Private state */

#[repr(C)]
struct my_decomp_master {
    pub_: jpeg_decomp_master, /* public fields */

    pass_number: c_int, /* # of passes completed */

    using_merged_upsample: boolean, /* TRUE if using merged upsample/cconvert */

    /* Saved references to initialized quantizer modules,
     * in case we need to switch modes.
     */
    quantizer_1pass: *mut jpeg_color_quantizer,
    quantizer_2pass: *mut jpeg_color_quantizer,
}

type my_master_ptr = *mut my_decomp_master;

/*
 * Determine whether merged upsample/color conversion should be used.
 * CRUCIAL: this must match the actual capabilities of jdmerge.c!
 */
unsafe fn use_merged_upsample(cinfo: j_decompress_ptr) -> boolean {
    FALSE
}

/// Compute output image dimensions and related values.
/// NOTE: this is exported for possible use by application.
/// Hence it mustn't do anything that can't be done twice.
/// Also note that it may be called before the master module is initialized!
///
/// Do computations that are needed before master selection phase
#[no_mangle]
pub unsafe extern "C" fn jpeg_calc_output_dimensions(cinfo: j_decompress_ptr) {
    /* Prevent application from calling me at wrong times */
    if (*cinfo).global_state != DSTATE_READY {
        ERREXIT1!(cinfo, JERR_BAD_STATE, (*cinfo).global_state);
    }

    /* Hardwire it to "no scaling" */
    (*cinfo).output_width = (*cinfo).image_width;
    (*cinfo).output_height = (*cinfo).image_height;
    /* jdinput.c has already initialized DCT_scaled_size to DCTSIZE,
     * and has computed unscaled downsampled_width and downsampled_height.
     */

    /* Report number of components in selected colorspace. */
    /* Probably this should be in the color conversion module... */
    match (*cinfo).out_color_space {
        JCS_GRAYSCALE => {
            (*cinfo).out_color_components = 1;
        }
        JCS_RGB => {
            /* RGB_PIXELSIZE != 3 */
            (*cinfo).out_color_components = RGB_PIXELSIZE;
        }
        JCS_YCbCr => {
            (*cinfo).out_color_components = 3;
        }
        JCS_CMYK | JCS_YCCK => {
            (*cinfo).out_color_components = 4;
        }
        _ => {
            /* else must be same colorspace as in file */
            (*cinfo).out_color_components = (*cinfo).num_components;
        }
    }
    (*cinfo).output_components = if (*cinfo).quantize_colors != 0 {
        1
    } else {
        (*cinfo).out_color_components
    };

    /* See if upsampler will want to emit more than one row at a time */
    if use_merged_upsample(cinfo) != 0 {
        (*cinfo).rec_outbuf_height = (*cinfo).max_v_samp_factor;
    } else {
        (*cinfo).rec_outbuf_height = 1;
    }
}

/*
 * Several decompression processes need to range-limit values to the range
 * 0..MAXJSAMPLE; the input value may fall somewhat outside this range
 * due to noise introduced by quantization, roundoff error, etc.  These
 * processes are inner loops and need to be as fast as possible.  On most
 * machines, particularly CPUs with pipelines or instruction prefetch,
 * a (subscript-check-less) C table lookup
 *		x = sample_range_limit[x];
 * is faster than explicit tests
 *		if (x < 0)  x = 0;
 *		else if (x > MAXJSAMPLE)  x = MAXJSAMPLE;
 * These processes all use a common table prepared by the routine below.
 *
 * For most steps we can mathematically guarantee that the initial value
 * of x is within MAXJSAMPLE+1 of the legal range, so a table running from
 * -(MAXJSAMPLE+1) to 2*MAXJSAMPLE+1 is sufficient.  But for the initial
 * limiting step (just after the IDCT), a wildly out-of-range value is
 * possible if the input data is corrupt.  To avoid any chance of indexing
 * off the end of memory and getting a bad-pointer trap, we perform the
 * post-IDCT limiting thus:
 *		x = range_limit[x & MASK];
 * where MASK is 2 bits wider than legal sample data, ie 10 bits for 8-bit
 * samples.  Under normal circumstances this is more than enough range and
 * a correct output will be generated; with bogus input data the mask will
 * cause wraparound, and we will safely generate a bogus-but-in-range output.
 * For the post-IDCT step, we want to convert the data from signed to unsigned
 * representation by adding CENTERJSAMPLE at the same time that we limit it.
 * So the post-IDCT limiting table ends up looking like this:
 *   CENTERJSAMPLE,CENTERJSAMPLE+1,...,MAXJSAMPLE,
 *   MAXJSAMPLE (repeat 2*(MAXJSAMPLE+1)-CENTERJSAMPLE times),
 *   0          (repeat 2*(MAXJSAMPLE+1)-CENTERJSAMPLE times),
 *   0,1,...,CENTERJSAMPLE-1
 * Negative inputs select values from the upper half of the table after
 * masking.
 *
 * We can save some space by overlapping the start of the post-IDCT table
 * with the simpler range limiting table.  The post-IDCT table begins at
 * sample_range_limit + CENTERJSAMPLE.
 *
 * Note that the table is allocated in near data space on PCs; it's small
 * enough and used often enough to justify this.
 */

/// Allocate and fill in the sample_range_limit table
unsafe fn prepare_range_limit_table(cinfo: j_decompress_ptr) {
    let mut table: *mut JSAMPLE;
    let mut i: c_int;

    table = ((*(*cinfo).mem).alloc_small.unwrap())(
        cinfo as j_common_ptr,
        JPOOL_IMAGE,
        (5 * (MAXJSAMPLE + 1) + CENTERJSAMPLE) as usize * SIZEOF::<JSAMPLE>(),
    ) as *mut JSAMPLE;
    table = table.offset((MAXJSAMPLE + 1) as isize); /* allow negative subscripts of simple table */
    (*cinfo).sample_range_limit = table;
    /* First segment of "simple" table: limit[x] = 0 for x < 0 */
    MEMZERO(
        table.offset(-((MAXJSAMPLE + 1) as isize)) as *mut c_void,
        (MAXJSAMPLE + 1) as usize * SIZEOF::<JSAMPLE>(),
    );
    /* Main part of "simple" table: limit[x] = x */
    i = 0;
    while i <= MAXJSAMPLE {
        *table.offset(i as isize) = i as JSAMPLE;
        i += 1;
    }
    table = table.offset(CENTERJSAMPLE as isize); /* Point to where post-IDCT table starts */
    /* End of simple table, rest of first half of post-IDCT table */
    i = CENTERJSAMPLE;
    while i < 2 * (MAXJSAMPLE + 1) {
        *table.offset(i as isize) = MAXJSAMPLE as JSAMPLE;
        i += 1;
    }
    /* Second half of post-IDCT table */
    MEMZERO(
        table.offset((2 * (MAXJSAMPLE + 1)) as isize) as *mut c_void,
        (2 * (MAXJSAMPLE + 1) - CENTERJSAMPLE) as usize * SIZEOF::<JSAMPLE>(),
    );
    MEMCOPY(
        table.offset((4 * (MAXJSAMPLE + 1) - CENTERJSAMPLE) as isize) as *mut c_void,
        (*cinfo).sample_range_limit as *const c_void,
        CENTERJSAMPLE as usize * SIZEOF::<JSAMPLE>(),
    );
}

/*
 * Master selection of decompression modules.
 * This is done once at jpeg_start_decompress time.  We determine
 * which modules will be used and give them appropriate initialization calls.
 * We also initialize the decompressor input side to begin consuming data.
 *
 * Since jpeg_read_header has finished, we know what is in the SOF
 * and (first) SOS markers.  We also have all the application parameter
 * settings.
 */
unsafe fn master_selection(cinfo: j_decompress_ptr) {
    let master = (*cinfo).master as my_master_ptr;
    let use_c_buffer: boolean;
    let samplesperrow: c_long;
    let jd_samplesperrow: JDIMENSION;

    /* Initialize dimensions and other stuff */
    jpeg_calc_output_dimensions(cinfo);
    prepare_range_limit_table(cinfo);

    /* Width of an output scanline must be representable as JDIMENSION. */
    samplesperrow = ((*cinfo).output_width as c_long).wrapping_mul((*cinfo).out_color_components as c_long);
    jd_samplesperrow = samplesperrow as JDIMENSION;
    if jd_samplesperrow as c_long != samplesperrow {
        ERREXIT!(cinfo, JERR_WIDTH_OVERFLOW);
    }

    /* Initialize my private state */
    (*master).pass_number = 0;
    (*master).using_merged_upsample = use_merged_upsample(cinfo);

    /* Color quantizer selection */
    (*master).quantizer_1pass = std::ptr::null_mut();
    (*master).quantizer_2pass = std::ptr::null_mut();
    /* No mode changes if not using buffered-image mode. */
    if (*cinfo).quantize_colors == 0 || (*cinfo).buffered_image == 0 {
        (*cinfo).enable_1pass_quant = FALSE;
        (*cinfo).enable_external_quant = FALSE;
        (*cinfo).enable_2pass_quant = FALSE;
    }
    if (*cinfo).quantize_colors != 0 {
        if (*cinfo).raw_data_out != 0 {
            ERREXIT!(cinfo, JERR_NOTIMPL);
        }
        /* 2-pass quantizer only works in 3-component color space. */
        if (*cinfo).out_color_components != 3 {
            (*cinfo).enable_1pass_quant = TRUE;
            (*cinfo).enable_external_quant = FALSE;
            (*cinfo).enable_2pass_quant = FALSE;
            (*cinfo).colormap = std::ptr::null_mut();
        } else if !(*cinfo).colormap.is_null() {
            (*cinfo).enable_external_quant = TRUE;
        } else if (*cinfo).two_pass_quantize != 0 {
            (*cinfo).enable_2pass_quant = TRUE;
        } else {
            (*cinfo).enable_1pass_quant = TRUE;
        }

        if (*cinfo).enable_1pass_quant != 0 {
            ERREXIT!(cinfo, JERR_NOT_COMPILED);
        }

        /* We use the 2-pass code to map to external colormaps. */
        if (*cinfo).enable_2pass_quant != 0 || (*cinfo).enable_external_quant != 0 {
            ERREXIT!(cinfo, JERR_NOT_COMPILED);
        }
        /* If both quantizers are initialized, the 2-pass one is left active;
         * this is necessary for starting with quantization to an external map.
         */
    }

    /* Post-processing: in particular, color conversion first */
    if (*cinfo).raw_data_out == 0 {
        if (*master).using_merged_upsample != 0 {
            ERREXIT!(cinfo, JERR_NOT_COMPILED);
        } else {
            jinit_color_deconverter(cinfo);
            jinit_upsampler(cinfo);
        }
        jinit_d_post_controller(cinfo, (*cinfo).enable_2pass_quant);
    }
    /* Inverse DCT */
    jinit_inverse_dct(cinfo);
    /* Entropy decoding: either Huffman or arithmetic coding. */
    if (*cinfo).arith_code != 0 {
        ERREXIT!(cinfo, JERR_ARITH_NOTIMPL);
    } else {
        if (*cinfo).progressive_mode != 0 {
            ERREXIT!(cinfo, JERR_NOT_COMPILED);
        } else {
            jinit_huff_decoder(cinfo);
        }
    }

    /* Initialize principal buffer controllers. */
    use_c_buffer = ((*(*cinfo).inputctl).has_multiple_scans != 0 || (*cinfo).buffered_image != 0) as boolean;
    jinit_d_coef_controller(cinfo, use_c_buffer);

    if (*cinfo).raw_data_out == 0 {
        jinit_d_main_controller(cinfo, FALSE /* never need full buffer here */);
    }

    /* We can now tell the memory manager to allocate virtual arrays. */
    ((*(*cinfo).mem).realize_virt_arrays.unwrap())(cinfo as j_common_ptr);

    /* Initialize input side of decompressor to consume first scan. */
    ((*(*cinfo).inputctl).start_input_pass.unwrap())(cinfo);
}

/*
 * Per-pass setup.
 * This is called at the beginning of each output pass.  We determine which
 * modules will be active during this pass and give them appropriate
 * start_pass calls.  We also set is_dummy_pass to indicate whether this
 * is a "real" output pass or a dummy pass for color quantization.
 * (In the latter case, jdapi.c will crank the pass to completion.)
 */
unsafe extern "C" fn prepare_for_output_pass(cinfo: j_decompress_ptr) {
    let master = (*cinfo).master as my_master_ptr;

    if (*master).pub_.is_dummy_pass != 0 {
        ERREXIT!(cinfo, JERR_NOT_COMPILED);
    } else {
        if (*cinfo).quantize_colors != 0 && (*cinfo).colormap.is_null() {
            /* Select new quantization method */
            if (*cinfo).two_pass_quantize != 0 && (*cinfo).enable_2pass_quant != 0 {
                (*cinfo).cquantize = (*master).quantizer_2pass;
                (*master).pub_.is_dummy_pass = TRUE;
            } else if (*cinfo).enable_1pass_quant != 0 {
                (*cinfo).cquantize = (*master).quantizer_1pass;
            } else {
                ERREXIT!(cinfo, JERR_MODE_CHANGE);
            }
        }
        ((*(*cinfo).idct).start_pass.unwrap())(cinfo);
        ((*(*cinfo).coef).start_output_pass.unwrap())(cinfo);
        if (*cinfo).raw_data_out == 0 {
            if (*master).using_merged_upsample == 0 {
                ((*(*cinfo).cconvert).start_pass.unwrap())(cinfo);
            }
            ((*(*cinfo).upsample).start_pass.unwrap())(cinfo);
            if (*cinfo).quantize_colors != 0 {
                ((*(*cinfo).cquantize).start_pass.unwrap())(cinfo, (*master).pub_.is_dummy_pass);
            }
            ((*(*cinfo).post).start_pass.unwrap())(
                cinfo,
                if (*master).pub_.is_dummy_pass != 0 {
                    JBUF_SAVE_AND_PASS
                } else {
                    JBUF_PASS_THRU
                },
            );
            ((*(*cinfo).main).start_pass.unwrap())(cinfo, JBUF_PASS_THRU);
        }
    }

    /* Set up progress monitor's pass info if present */
    if !(*cinfo).progress.is_null() {
        (*(*cinfo).progress).completed_passes = (*master).pass_number;
        (*(*cinfo).progress).total_passes =
            (*master).pass_number + if (*master).pub_.is_dummy_pass != 0 { 2 } else { 1 };
        /* In buffered-image mode, we assume one more output pass if EOI not
         * yet reached, but no more passes if EOI has been reached.
         */
        if (*cinfo).buffered_image != 0 && (*(*cinfo).inputctl).eoi_reached == 0 {
            (*(*cinfo).progress).total_passes += if (*cinfo).enable_2pass_quant != 0 { 2 } else { 1 };
        }
    }
}

/*
 * Finish up at end of an output pass.
 */
unsafe extern "C" fn finish_output_pass(cinfo: j_decompress_ptr) {
    let master = (*cinfo).master as my_master_ptr;

    if (*cinfo).quantize_colors != 0 {
        ((*(*cinfo).cquantize).finish_pass.unwrap())(cinfo);
    }
    (*master).pass_number += 1;
}

/*
 * Initialize master decompression control and select active modules.
 * This is performed at the start of jpeg_start_decompress.
 */
#[no_mangle]
pub unsafe extern "C" fn jinit_master_decompress(cinfo: j_decompress_ptr) {
    let master: my_master_ptr;

    master = ((*(*cinfo).mem).alloc_small.unwrap())(
        cinfo as j_common_ptr,
        JPOOL_IMAGE,
        SIZEOF::<my_decomp_master>(),
    ) as my_master_ptr;
    (*cinfo).master = master as *mut jpeg_decomp_master;
    (*master).pub_.prepare_for_output_pass = Some(prepare_for_output_pass);
    (*master).pub_.finish_output_pass = Some(finish_output_pass);

    (*master).pub_.is_dummy_pass = FALSE;

    master_selection(cinfo);
}
