//! jcsample.c: downsampling routines, with the input smoothing variants
//! (INPUT_SMOOTHING_SUPPORTED).
//!
//! Copyright (C) 1991-1994, Thomas G. Lane. This file is part of the
//! Independent JPEG Group's software; see README.IJG.

use std::ffi::{c_int, c_long};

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
/// One row group is processed per call.
/// This version handles arbitrary integral sampling ratios, without smoothing.
/// Note that this version is not actually used for customary sampling ratios.
unsafe extern "C" fn int_downsample(
    cinfo: j_compress_ptr,
    compptr: *mut jpeg_component_info,
    input_data: JSAMPARRAY,
    output_data: JSAMPARRAY,
) {
    let mut inrow: c_int;
    let mut outrow: c_int;
    let h_expand: c_int;
    let v_expand: c_int;
    let numpix: c_int;
    let numpix2: c_int;
    let mut h: c_int;
    let mut v: c_int;
    let mut outcol: JDIMENSION;
    let mut outcol_h: JDIMENSION; /* outcol_h == outcol*h_expand */
    let output_cols: JDIMENSION = (*compptr).width_in_blocks.wrapping_mul(DCTSIZE as JDIMENSION);
    let mut inptr: JSAMPROW;
    let mut outptr: JSAMPROW;
    let mut outvalue: INT32;

    h_expand = (*cinfo).max_h_samp_factor / (*compptr).h_samp_factor;
    v_expand = (*cinfo).max_v_samp_factor / (*compptr).v_samp_factor;
    numpix = h_expand * v_expand;
    numpix2 = numpix / 2;

    /* Expand input data enough to let all the output samples be generated
     * by the standard loop.  Special-casing padded output would be more
     * efficient.
     */
    expand_right_edge(
        input_data,
        (*cinfo).max_v_samp_factor,
        (*cinfo).image_width,
        output_cols.wrapping_mul(h_expand as JDIMENSION),
    );

    inrow = 0;
    outrow = 0;
    while outrow < (*compptr).v_samp_factor {
        outptr = *output_data.offset(outrow as isize);
        outcol = 0;
        outcol_h = 0;
        while outcol < output_cols {
            outvalue = 0;
            v = 0;
            while v < v_expand {
                inptr = (*input_data.offset((inrow + v) as isize)).add(outcol_h as usize);
                h = 0;
                while h < h_expand {
                    outvalue += GETJSAMPLE(*inptr) as INT32;
                    inptr = inptr.add(1);
                    h += 1;
                }
                v += 1;
            }
            *outptr = ((outvalue + numpix2 as INT32) / numpix as INT32) as JSAMPLE;
            outptr = outptr.add(1);
            outcol += 1;
            outcol_h = outcol_h.wrapping_add(h_expand as JDIMENSION);
        }
        inrow += v_expand;
        outrow += 1;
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
/// This version handles the common case of 2:1 horizontal and 1:1 vertical,
/// without smoothing.
///
/// A note about the "bias" calculations: when rounding fractional values to
/// integer, we do not want to always round 0.5 up to the next integer.
/// If we did that, we'd introduce a noticeable bias towards larger values.
/// Instead, this code is arranged so that 0.5 will be rounded up or down at
/// alternate pixel locations (a simple ordered dither pattern).
unsafe extern "C" fn h2v1_downsample(
    cinfo: j_compress_ptr,
    compptr: *mut jpeg_component_info,
    input_data: JSAMPARRAY,
    output_data: JSAMPARRAY,
) {
    let mut outrow: c_int;
    let mut outcol: JDIMENSION;
    let output_cols: JDIMENSION = (*compptr).width_in_blocks.wrapping_mul(DCTSIZE as JDIMENSION);
    let mut inptr: JSAMPROW;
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

    outrow = 0;
    while outrow < (*compptr).v_samp_factor {
        outptr = *output_data.offset(outrow as isize);
        inptr = *input_data.offset(outrow as isize);
        bias = 0; /* bias = 0,1,0,1,... for successive samples */
        outcol = 0;
        while outcol < output_cols {
            *outptr = ((GETJSAMPLE(*inptr) + GETJSAMPLE(*inptr.add(1)) + bias) >> 1) as JSAMPLE;
            outptr = outptr.add(1);
            bias ^= 1; /* 0=>1, 1=>0 */
            inptr = inptr.add(2);
            outcol += 1;
        }
        outrow += 1;
    }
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

/// Downsample pixel values of a single component.
/// This version handles the standard case of 2:1 horizontal and 2:1 vertical,
/// with smoothing.  One row of context is required.
unsafe extern "C" fn h2v2_smooth_downsample(
    cinfo: j_compress_ptr,
    compptr: *mut jpeg_component_info,
    input_data: JSAMPARRAY,
    output_data: JSAMPARRAY,
) {
    let mut inrow: c_int;
    let mut outrow: c_int;
    let mut colctr: JDIMENSION;
    let output_cols: JDIMENSION = (*compptr).width_in_blocks.wrapping_mul(DCTSIZE as JDIMENSION);
    let mut inptr0: JSAMPROW;
    let mut inptr1: JSAMPROW;
    let mut above_ptr: JSAMPROW;
    let mut below_ptr: JSAMPROW;
    let mut outptr: JSAMPROW;
    let mut membersum: INT32;
    let mut neighsum: INT32;
    let memberscale: INT32;
    let neighscale: INT32;
    let g = |p: JSAMPROW, k: isize| GETJSAMPLE(*p.offset(k)) as INT32;

    /* Expand input data enough to let all the output samples be generated
     * by the standard loop.  Special-casing padded output would be more
     * efficient.
     */
    expand_right_edge(
        input_data.offset(-1),
        (*cinfo).max_v_samp_factor + 2,
        (*cinfo).image_width,
        output_cols.wrapping_mul(2),
    );

    /* We don't bother to form the individual "smoothed" input pixel values;
     * we can directly compute the output which is the average of the four
     * smoothed values.  Each of the four member pixels contributes a fraction
     * (1-8*SF) to its own smoothed image and a fraction SF to each of the three
     * other smoothed pixels, therefore a total fraction (1-5*SF)/4 to the final
     * output.  The four corner-adjacent neighbor pixels contribute a fraction
     * SF to just one smoothed pixel, or SF/4 to the final output; while the
     * eight edge-adjacent neighbors contribute SF to each of two smoothed
     * pixels, or SF/2 overall.  In order to use integer arithmetic, these
     * factors are scaled by 2^16 = 65536.
     * Also recall that SF = smoothing_factor / 1024.
     */

    memberscale = (16384 as c_int).wrapping_sub((*cinfo).smoothing_factor.wrapping_mul(80)) as INT32; /* scaled (1-5*SF)/4 */
    neighscale = (*cinfo).smoothing_factor.wrapping_mul(16) as INT32; /* scaled SF/4 */

    inrow = 0;
    outrow = 0;
    while outrow < (*compptr).v_samp_factor {
        outptr = *output_data.offset(outrow as isize);
        inptr0 = *input_data.offset(inrow as isize);
        inptr1 = *input_data.offset((inrow + 1) as isize);
        above_ptr = *input_data.offset((inrow - 1) as isize);
        below_ptr = *input_data.offset((inrow + 2) as isize);

        /* Special case for first column: pretend column -1 is same as column 0 */
        membersum = g(inptr0, 0) + g(inptr0, 1) + g(inptr1, 0) + g(inptr1, 1);
        neighsum = g(above_ptr, 0)
            + g(above_ptr, 1)
            + g(below_ptr, 0)
            + g(below_ptr, 1)
            + g(inptr0, 0)
            + g(inptr0, 2)
            + g(inptr1, 0)
            + g(inptr1, 2);
        neighsum += neighsum;
        neighsum += g(above_ptr, 0) + g(above_ptr, 2) + g(below_ptr, 0) + g(below_ptr, 2);
        membersum = membersum.wrapping_mul(memberscale).wrapping_add(neighsum.wrapping_mul(neighscale));
        *outptr = (membersum.wrapping_add(32768) >> 16) as JSAMPLE;
        outptr = outptr.add(1);
        inptr0 = inptr0.add(2);
        inptr1 = inptr1.add(2);
        above_ptr = above_ptr.add(2);
        below_ptr = below_ptr.add(2);

        colctr = output_cols.wrapping_sub(2);
        while colctr > 0 {
            /* sum of pixels directly mapped to this output element */
            membersum = g(inptr0, 0) + g(inptr0, 1) + g(inptr1, 0) + g(inptr1, 1);
            /* sum of edge-neighbor pixels */
            neighsum = g(above_ptr, 0)
                + g(above_ptr, 1)
                + g(below_ptr, 0)
                + g(below_ptr, 1)
                + g(inptr0, -1)
                + g(inptr0, 2)
                + g(inptr1, -1)
                + g(inptr1, 2);
            /* The edge-neighbors count twice as much as corner-neighbors */
            neighsum += neighsum;
            /* Add in the corner-neighbors */
            neighsum += g(above_ptr, -1) + g(above_ptr, 2) + g(below_ptr, -1) + g(below_ptr, 2);
            /* form final output scaled up by 2^16 */
            membersum = membersum.wrapping_mul(memberscale).wrapping_add(neighsum.wrapping_mul(neighscale));
            /* round, descale and output it */
            *outptr = (membersum.wrapping_add(32768) >> 16) as JSAMPLE;
            outptr = outptr.add(1);
            inptr0 = inptr0.add(2);
            inptr1 = inptr1.add(2);
            above_ptr = above_ptr.add(2);
            below_ptr = below_ptr.add(2);
            colctr -= 1;
        }

        /* Special case for last column */
        membersum = g(inptr0, 0) + g(inptr0, 1) + g(inptr1, 0) + g(inptr1, 1);
        neighsum = g(above_ptr, 0)
            + g(above_ptr, 1)
            + g(below_ptr, 0)
            + g(below_ptr, 1)
            + g(inptr0, -1)
            + g(inptr0, 1)
            + g(inptr1, -1)
            + g(inptr1, 1);
        neighsum += neighsum;
        neighsum += g(above_ptr, -1) + g(above_ptr, 1) + g(below_ptr, -1) + g(below_ptr, 1);
        membersum = membersum.wrapping_mul(memberscale).wrapping_add(neighsum.wrapping_mul(neighscale));
        *outptr = (membersum.wrapping_add(32768) >> 16) as JSAMPLE;

        inrow += 2;
        outrow += 1;
    }
}

/// Downsample pixel values of a single component.
/// This version handles the special case of a full-size component,
/// with smoothing.  One row of context is required.
unsafe extern "C" fn fullsize_smooth_downsample(
    cinfo: j_compress_ptr,
    compptr: *mut jpeg_component_info,
    input_data: JSAMPARRAY,
    output_data: JSAMPARRAY,
) {
    let mut outrow: c_int;
    let mut colctr: JDIMENSION;
    let output_cols: JDIMENSION = (*compptr).width_in_blocks.wrapping_mul(DCTSIZE as JDIMENSION);
    let mut inptr: JSAMPROW;
    let mut above_ptr: JSAMPROW;
    let mut below_ptr: JSAMPROW;
    let mut outptr: JSAMPROW;
    let mut membersum: INT32;
    let mut neighsum: INT32;
    let memberscale: INT32;
    let neighscale: INT32;
    let mut colsum: c_int;
    let mut lastcolsum: c_int;
    let mut nextcolsum: c_int;

    /* Expand input data enough to let all the output samples be generated
     * by the standard loop.  Special-casing padded output would be more
     * efficient.
     */
    expand_right_edge(
        input_data.offset(-1),
        (*cinfo).max_v_samp_factor + 2,
        (*cinfo).image_width,
        output_cols,
    );

    /* Each of the eight neighbor pixels contributes a fraction SF to the
     * smoothed pixel, while the main pixel contributes (1-8*SF).  In order
     * to use integer arithmetic, these factors are multiplied by 2^16 = 65536.
     * Also recall that SF = smoothing_factor / 1024.
     */

    memberscale = (65536 as c_long).wrapping_sub(((*cinfo).smoothing_factor as c_long).wrapping_mul(512)); /* scaled 1-8*SF */
    neighscale = (*cinfo).smoothing_factor.wrapping_mul(64) as INT32; /* scaled SF */

    outrow = 0;
    while outrow < (*compptr).v_samp_factor {
        outptr = *output_data.offset(outrow as isize);
        inptr = *input_data.offset(outrow as isize);
        above_ptr = *input_data.offset((outrow - 1) as isize);
        below_ptr = *input_data.offset((outrow + 1) as isize);

        /* Special case for first column */
        colsum = GETJSAMPLE(*above_ptr) + GETJSAMPLE(*below_ptr) + GETJSAMPLE(*inptr);
        above_ptr = above_ptr.add(1);
        below_ptr = below_ptr.add(1);
        membersum = GETJSAMPLE(*inptr) as INT32;
        inptr = inptr.add(1);
        nextcolsum = GETJSAMPLE(*above_ptr) + GETJSAMPLE(*below_ptr) + GETJSAMPLE(*inptr);
        neighsum = colsum as INT32 + (colsum as INT32 - membersum) + nextcolsum as INT32;
        membersum = membersum.wrapping_mul(memberscale).wrapping_add(neighsum.wrapping_mul(neighscale));
        *outptr = (membersum.wrapping_add(32768) >> 16) as JSAMPLE;
        outptr = outptr.add(1);
        lastcolsum = colsum;
        colsum = nextcolsum;

        colctr = output_cols.wrapping_sub(2);
        while colctr > 0 {
            membersum = GETJSAMPLE(*inptr) as INT32;
            inptr = inptr.add(1);
            above_ptr = above_ptr.add(1);
            below_ptr = below_ptr.add(1);
            nextcolsum = GETJSAMPLE(*above_ptr) + GETJSAMPLE(*below_ptr) + GETJSAMPLE(*inptr);
            neighsum = lastcolsum as INT32 + (colsum as INT32 - membersum) + nextcolsum as INT32;
            membersum = membersum.wrapping_mul(memberscale).wrapping_add(neighsum.wrapping_mul(neighscale));
            *outptr = (membersum.wrapping_add(32768) >> 16) as JSAMPLE;
            outptr = outptr.add(1);
            lastcolsum = colsum;
            colsum = nextcolsum;
            colctr -= 1;
        }

        /* Special case for last column */
        membersum = GETJSAMPLE(*inptr) as INT32;
        neighsum = lastcolsum as INT32 + (colsum as INT32 - membersum) + colsum as INT32;
        membersum = membersum.wrapping_mul(memberscale).wrapping_add(neighsum.wrapping_mul(neighscale));
        *outptr = (membersum.wrapping_add(32768) >> 16) as JSAMPLE;

        outrow += 1;
    }
}

/// Module initialization routine for downsampling.
/// Note that we must select a routine for each component.
#[no_mangle]
pub unsafe extern "C" fn jinit_downsampler(cinfo: j_compress_ptr) {
    let downsample: my_downsample_ptr;
    let mut ci: c_int;
    let mut compptr: *mut jpeg_component_info;
    let mut smoothok: boolean = TRUE;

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

    /* Verify we can handle the sampling factors, and set up method pointers */
    ci = 0;
    compptr = (*cinfo).comp_info;
    while ci < (*cinfo).num_components {
        if (*compptr).h_samp_factor == (*cinfo).max_h_samp_factor
            && (*compptr).v_samp_factor == (*cinfo).max_v_samp_factor
        {
            if (*cinfo).smoothing_factor != 0 {
                (*downsample).methods[ci as usize] = Some(fullsize_smooth_downsample);
                (*downsample).pub_.need_context_rows = TRUE;
            } else {
                (*downsample).methods[ci as usize] = Some(fullsize_downsample);
            }
        } else if (*compptr).h_samp_factor * 2 == (*cinfo).max_h_samp_factor
            && (*compptr).v_samp_factor == (*cinfo).max_v_samp_factor
        {
            smoothok = FALSE;
            (*downsample).methods[ci as usize] = Some(h2v1_downsample);
        } else if (*compptr).h_samp_factor * 2 == (*cinfo).max_h_samp_factor
            && (*compptr).v_samp_factor * 2 == (*cinfo).max_v_samp_factor
        {
            if (*cinfo).smoothing_factor != 0 {
                (*downsample).methods[ci as usize] = Some(h2v2_smooth_downsample);
                (*downsample).pub_.need_context_rows = TRUE;
            } else {
                (*downsample).methods[ci as usize] = Some(h2v2_downsample);
            }
        } else if ((*cinfo).max_h_samp_factor % (*compptr).h_samp_factor) == 0
            && ((*cinfo).max_v_samp_factor % (*compptr).v_samp_factor) == 0
        {
            smoothok = FALSE;
            (*downsample).methods[ci as usize] = Some(int_downsample);
        } else {
            ERREXIT!(cinfo, JERR_FRACT_SAMPLE_NOTIMPL);
        }
        ci += 1;
        compptr = compptr.add(1);
    }

    if (*cinfo).smoothing_factor != 0 && smoothok == 0 {
        TRACEMS!(cinfo, 0, JTRC_SMOOTH_NOTIMPL);
    }
}
