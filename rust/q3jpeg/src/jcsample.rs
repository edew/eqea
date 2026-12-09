//! jcsample.c: downsampling routines, with the input smoothing variants
//! (INPUT_SMOOTHING_SUPPORTED).
//!
//! Copyright (C) 1991-1994, Thomas G. Lane. This file is part of the
//! Independent JPEG Group's software; see README.IJG.

use std::ffi::c_int;

use crate::jutils::jcopy_sample_rows;
use crate::*;

/// Pointer to routine to downsample a single component
type downsample1_ptr = Option<
    unsafe extern "C" fn(
        cinfo: j_compress_ptr,
        compptr: *mut jpeg_component_info,
        input_data: JSAMPARRAY,
        output_data: JSAMPARRAY,
    ),
>;

/// Private subobject
#[repr(C)]
struct my_downsampler {
    pub_: jpeg_downsampler, /* public fields */

    /* Downsampling method pointers, one per component */
    methods: [downsample1_ptr; MAX_COMPONENTS as usize],
}

type my_downsample_ptr = *mut my_downsampler;

/// Initialize for a downsampling pass.
unsafe extern "C" fn start_pass_downsample(cinfo: j_compress_ptr) {
    /* no work for now */
}

/// Expand a component horizontally from width input_cols to width output_cols,
/// by duplicating the rightmost samples.
unsafe fn expand_right_edge(image_data: JSAMPARRAY, num_rows: c_int, input_cols: JDIMENSION, output_cols: JDIMENSION) {
    let mut ptr: JSAMPROW;
    let mut pixval: JSAMPLE;
    let mut count: c_int;
    let mut row: c_int;
    let numcols: c_int = output_cols.wrapping_sub(input_cols) as c_int;

    if numcols > 0 {
        row = 0;
        while row < num_rows {
            ptr = (*image_data.offset(row as isize)).add(input_cols as usize);
            pixval = *ptr.offset(-1); /* don't need GETJSAMPLE() here */
            count = numcols;
            while count > 0 {
                *ptr = pixval;
                ptr = ptr.add(1);
                count -= 1;
            }
            row += 1;
        }
    }
}

/// Do downsampling for a whole row group (all components).
///
/// In this version we simply downsample each component independently.
unsafe extern "C" fn sep_downsample(
    cinfo: j_compress_ptr,
    input_buf: JSAMPIMAGE,
    in_row_index: JDIMENSION,
    output_buf: JSAMPIMAGE,
    out_row_group_index: JDIMENSION,
) {
    let downsample = (*cinfo).downsample as my_downsample_ptr;
    let mut ci: c_int;
    let mut compptr: *mut jpeg_component_info;
    let mut in_ptr: JSAMPARRAY;
    let mut out_ptr: JSAMPARRAY;

    ci = 0;
    compptr = (*cinfo).comp_info;
    while ci < (*cinfo).num_components {
        in_ptr = (*input_buf.add(ci as usize)).add(in_row_index as usize);
        out_ptr = (*output_buf.add(ci as usize))
            .add(out_row_group_index.wrapping_mul((*compptr).v_samp_factor as JDIMENSION) as usize);
        ((*downsample).methods[ci as usize].unwrap())(cinfo, compptr, in_ptr, out_ptr);
        ci += 1;
        compptr = compptr.add(1);
    }
}

/// Downsample pixel values of a single component.
/// This version handles the special case of a full-size component,
/// without smoothing.
unsafe extern "C" fn fullsize_downsample(
    cinfo: j_compress_ptr,
    compptr: *mut jpeg_component_info,
    input_data: JSAMPARRAY,
    output_data: JSAMPARRAY,
) {
    /* Copy the data */
    jcopy_sample_rows(input_data, 0, output_data, 0, (*cinfo).max_v_samp_factor, (*cinfo).image_width);
    /* Edge-expand */
    expand_right_edge(
        output_data,
        (*cinfo).max_v_samp_factor,
        (*cinfo).image_width,
        (*compptr).width_in_blocks.wrapping_mul(DCTSIZE as JDIMENSION),
    );
}

/// Downsample pixel values of a single component.
/// This version handles the standard case of 2:1 horizontal and 2:1 vertical,
/// without smoothing.
unsafe extern "C" fn h2v2_downsample(
    cinfo: j_compress_ptr,
    compptr: *mut jpeg_component_info,
    input_data: JSAMPARRAY,
    output_data: JSAMPARRAY,
) {
    let mut inrow: c_int;
    let mut outrow: c_int;
    let mut outcol: JDIMENSION;
    let output_cols: JDIMENSION = (*compptr).width_in_blocks.wrapping_mul(DCTSIZE as JDIMENSION);
    let mut inptr0: JSAMPROW;
    let mut inptr1: JSAMPROW;
    let mut outptr: JSAMPROW;
    let mut bias: c_int;

    /* Expand input data enough to let all the output samples be generated
     * by the standard loop.  Special-casing padded output would be more
     * efficient.
     */
    expand_right_edge(
        input_data,
        (*cinfo).max_v_samp_factor,
        (*cinfo).image_width,
        output_cols.wrapping_mul(2),
    );

    inrow = 0;
    outrow = 0;
    while outrow < (*compptr).v_samp_factor {
        outptr = *output_data.offset(outrow as isize);
        inptr0 = *input_data.offset(inrow as isize);
        inptr1 = *input_data.offset((inrow + 1) as isize);
        bias = 1; /* bias = 1,2,1,2,... for successive samples */
        outcol = 0;
        while outcol < output_cols {
            *outptr = ((GETJSAMPLE(*inptr0)
                + GETJSAMPLE(*inptr0.add(1))
                + GETJSAMPLE(*inptr1)
                + GETJSAMPLE(*inptr1.add(1))
                + bias)
                >> 2) as JSAMPLE;
            outptr = outptr.add(1);
            bias ^= 3; /* 1=>2, 2=>1 */
            inptr0 = inptr0.add(2);
            inptr1 = inptr1.add(2);
            outcol += 1;
        }
        inrow += 2;
        outrow += 1;
    }
}

/// Module initialization routine for downsampling.
/// Note that we must select a routine for each component.
pub unsafe extern "C" fn jinit_downsampler(cinfo: j_compress_ptr) {
    let downsample: my_downsample_ptr;
    let mut ci: c_int;
    let mut compptr: *mut jpeg_component_info;

    downsample = ((*(*cinfo).mem).alloc_small.unwrap())(
        cinfo as j_common_ptr,
        JPOOL_IMAGE,
        SIZEOF::<my_downsampler>(),
    ) as my_downsample_ptr;
    (*cinfo).downsample = downsample as *mut jpeg_downsampler;
    (*downsample).pub_.start_pass = Some(start_pass_downsample);
    (*downsample).pub_.downsample = Some(sep_downsample);
    (*downsample).pub_.need_context_rows = FALSE;

    if (*cinfo).CCIR601_sampling != 0 {
        ERREXIT!(cinfo, JERR_CCIR601_NOTIMPL);
    }

    /* Input smoothing is not compiled in */
    if (*cinfo).smoothing_factor != 0 {
        ERREXIT!(cinfo, JERR_NOT_COMPILED);
    }

    /* Verify we can handle the sampling factors, and set up method pointers:
     * full size and 2x2 (SaveJPG's YCbCr), not the C's h2v1 and integral
     * factors */
    ci = 0;
    compptr = (*cinfo).comp_info;
    while ci < (*cinfo).num_components {
        if (*compptr).h_samp_factor == (*cinfo).max_h_samp_factor
            && (*compptr).v_samp_factor == (*cinfo).max_v_samp_factor
        {
            (*downsample).methods[ci as usize] = Some(fullsize_downsample);
        } else if (*compptr).h_samp_factor * 2 == (*cinfo).max_h_samp_factor
            && (*compptr).v_samp_factor * 2 == (*cinfo).max_v_samp_factor
        {
            (*downsample).methods[ci as usize] = Some(h2v2_downsample);
        } else {
            ERREXIT!(cinfo, JERR_NOT_COMPILED);
        }
        ci += 1;
        compptr = compptr.add(1);
    }
}
