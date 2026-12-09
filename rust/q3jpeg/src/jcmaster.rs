//! jcmaster.c: master control logic for the JPEG compressor. These
//! routines are concerned with parameter validation, initial setup, and
//! inter-pass control (determining the number of passes and the work to be
//! done in each pass).
//!
//! Copyright (C) 1991-1995, Thomas G. Lane. This file is part of the
//! Independent JPEG Group's software; see README.IJG.
//!
//! Only what tr_image.c's SaveJPG reaches: one sequential scan, Huffman
//! tables not optimized, so one pass. The C's multi-scan scripts
//! (validate_script), progressive mode and the Huffman optimization passes
//! end in JERR_NOT_COMPILED here, as features jmorecfg.h leaves out do in
//! the C.

use std::ffi::{c_int, c_long, c_uint};

use crate::jutils::jdiv_round_up;
use crate::*;

/* Private state */

type c_pass_type = c_uint;
const main_pass: c_pass_type = 0; /* input data, also do first output step */
const output_pass: c_pass_type = 2; /* data output pass */

#[repr(C)]
struct my_comp_master {
    pub_: jpeg_comp_master, /* public fields */

    pass_type: c_pass_type, /* the type of the current pass */

    pass_number: c_int,  /* # of passes completed */
    total_passes: c_int, /* total # of passes needed */

    scan_number: c_int, /* current index in scan_info[] */
}

type my_master_ptr = *mut my_comp_master;

/*
 * Support routines that do various essential calculations.
 */

/// Do computations that are needed before master selection phase
unsafe fn initial_setup(cinfo: j_compress_ptr) {
    let mut ci: c_int;
    let mut compptr: *mut jpeg_component_info;
    let samplesperrow: c_long;
    let jd_samplesperrow: JDIMENSION;

    /* Sanity check on image dimensions */
    if (*cinfo).image_height == 0
        || (*cinfo).image_width == 0
        || (*cinfo).num_components <= 0
        || (*cinfo).input_components <= 0
    {
        ERREXIT!(cinfo, JERR_EMPTY_IMAGE);
    }

    /* Make sure image isn't bigger than I can handle */
    if (*cinfo).image_height as c_long > JPEG_MAX_DIMENSION
        || (*cinfo).image_width as c_long > JPEG_MAX_DIMENSION
    {
        ERREXIT1!(cinfo, JERR_IMAGE_TOO_BIG, JPEG_MAX_DIMENSION as c_uint);
    }

    /* Width of an input scanline must be representable as JDIMENSION. */
    samplesperrow = ((*cinfo).image_width as c_long).wrapping_mul((*cinfo).input_components as c_long);
    jd_samplesperrow = samplesperrow as JDIMENSION;
    if jd_samplesperrow as c_long != samplesperrow {
        ERREXIT!(cinfo, JERR_WIDTH_OVERFLOW);
    }

    /* For now, precision must match compiled-in value... */
    if (*cinfo).data_precision != BITS_IN_JSAMPLE {
        ERREXIT1!(cinfo, JERR_BAD_PRECISION, (*cinfo).data_precision);
    }

    /* Check that number of components won't exceed internal array sizes */
    if (*cinfo).num_components > MAX_COMPONENTS {
        ERREXIT2!(cinfo, JERR_COMPONENT_COUNT, (*cinfo).num_components, MAX_COMPONENTS);
    }

    /* Compute maximum sampling factors; check factor validity */
    (*cinfo).max_h_samp_factor = 1;
    (*cinfo).max_v_samp_factor = 1;
    ci = 0;
    compptr = (*cinfo).comp_info;
    while ci < (*cinfo).num_components {
        if (*compptr).h_samp_factor <= 0
            || (*compptr).h_samp_factor > MAX_SAMP_FACTOR
            || (*compptr).v_samp_factor <= 0
            || (*compptr).v_samp_factor > MAX_SAMP_FACTOR
        {
            ERREXIT!(cinfo, JERR_BAD_SAMPLING);
        }
        (*cinfo).max_h_samp_factor = MAX((*cinfo).max_h_samp_factor, (*compptr).h_samp_factor);
        (*cinfo).max_v_samp_factor = MAX((*cinfo).max_v_samp_factor, (*compptr).v_samp_factor);
        ci += 1;
        compptr = compptr.add(1);
    }

    /* Compute dimensions of components */
    ci = 0;
    compptr = (*cinfo).comp_info;
    while ci < (*cinfo).num_components {
        /* Fill in the correct component_index value; don't rely on application */
        (*compptr).component_index = ci;
        /* For compression, we never do DCT scaling. */
        (*compptr).DCT_scaled_size = DCTSIZE;
        /* Size in DCT blocks */
        (*compptr).width_in_blocks = jdiv_round_up(
            (*cinfo).image_width as c_long * (*compptr).h_samp_factor as c_long,
            ((*cinfo).max_h_samp_factor * DCTSIZE) as c_long,
        ) as JDIMENSION;
        (*compptr).height_in_blocks = jdiv_round_up(
            (*cinfo).image_height as c_long * (*compptr).v_samp_factor as c_long,
            ((*cinfo).max_v_samp_factor * DCTSIZE) as c_long,
        ) as JDIMENSION;
        /* Size in samples */
        (*compptr).downsampled_width = jdiv_round_up(
            (*cinfo).image_width as c_long * (*compptr).h_samp_factor as c_long,
            (*cinfo).max_h_samp_factor as c_long,
        ) as JDIMENSION;
        (*compptr).downsampled_height = jdiv_round_up(
            (*cinfo).image_height as c_long * (*compptr).v_samp_factor as c_long,
            (*cinfo).max_v_samp_factor as c_long,
        ) as JDIMENSION;
        /* Mark component needed (this flag isn't actually used for compression) */
        (*compptr).component_needed = TRUE;
        ci += 1;
        compptr = compptr.add(1);
    }

    /* Compute number of fully interleaved MCU rows (number of times that
     * main controller will call coefficient controller).
     */
    (*cinfo).total_iMCU_rows = jdiv_round_up(
        (*cinfo).image_height as c_long,
        ((*cinfo).max_v_samp_factor * DCTSIZE) as c_long,
    ) as JDIMENSION;
}

/// Set up the scan parameters for the current scan
unsafe fn select_scan_parameters(cinfo: j_compress_ptr) {
    let mut ci: c_int;

    /* Prepare for single sequential-JPEG scan containing all components */
    if (*cinfo).num_components > MAX_COMPS_IN_SCAN {
        ERREXIT2!(cinfo, JERR_COMPONENT_COUNT, (*cinfo).num_components, MAX_COMPS_IN_SCAN);
    }
    (*cinfo).comps_in_scan = (*cinfo).num_components;
    ci = 0;
    while ci < (*cinfo).num_components {
        (*cinfo).cur_comp_info[ci as usize] = (*cinfo).comp_info.offset(ci as isize);
        ci += 1;
    }
    (*cinfo).Ss = 0;
    (*cinfo).Se = DCTSIZE2 - 1;
    (*cinfo).Ah = 0;
    (*cinfo).Al = 0;
}

/// Do computations that are needed before processing a JPEG scan
/// cinfo->comps_in_scan and cinfo->cur_comp_info[] are already set
unsafe fn per_scan_setup(cinfo: j_compress_ptr) {
    let mut ci: c_int;
    let mut mcublks: c_int;
    let mut tmp: c_int;
    let mut compptr: *mut jpeg_component_info;

    if (*cinfo).comps_in_scan == 1 {
        /* Noninterleaved (single-component) scan */
        compptr = (*cinfo).cur_comp_info[0];

        /* Overall image size in MCUs */
        (*cinfo).MCUs_per_row = (*compptr).width_in_blocks;
        (*cinfo).MCU_rows_in_scan = (*compptr).height_in_blocks;

        /* For noninterleaved scan, always one block per MCU */
        (*compptr).MCU_width = 1;
        (*compptr).MCU_height = 1;
        (*compptr).MCU_blocks = 1;
        (*compptr).MCU_sample_width = DCTSIZE;
        (*compptr).last_col_width = 1;
        /* For noninterleaved scans, it is convenient to define last_row_height
         * as the number of block rows present in the last iMCU row.
         */
        tmp = ((*compptr).height_in_blocks % (*compptr).v_samp_factor as JDIMENSION) as c_int;
        if tmp == 0 {
            tmp = (*compptr).v_samp_factor;
        }
        (*compptr).last_row_height = tmp;

        /* Prepare array describing MCU composition */
        (*cinfo).blocks_in_MCU = 1;
        (*cinfo).MCU_membership[0] = 0;
    } else {
        /* Interleaved (multi-component) scan */
        if (*cinfo).comps_in_scan <= 0 || (*cinfo).comps_in_scan > MAX_COMPS_IN_SCAN {
            ERREXIT2!(cinfo, JERR_COMPONENT_COUNT, (*cinfo).comps_in_scan, MAX_COMPS_IN_SCAN);
        }

        /* Overall image size in MCUs */
        (*cinfo).MCUs_per_row = jdiv_round_up(
            (*cinfo).image_width as c_long,
            ((*cinfo).max_h_samp_factor * DCTSIZE) as c_long,
        ) as JDIMENSION;
        (*cinfo).MCU_rows_in_scan = jdiv_round_up(
            (*cinfo).image_height as c_long,
            ((*cinfo).max_v_samp_factor * DCTSIZE) as c_long,
        ) as JDIMENSION;

        (*cinfo).blocks_in_MCU = 0;

        ci = 0;
        while ci < (*cinfo).comps_in_scan {
            compptr = (*cinfo).cur_comp_info[ci as usize];
            /* Sampling factors give # of blocks of component in each MCU */
            (*compptr).MCU_width = (*compptr).h_samp_factor;
            (*compptr).MCU_height = (*compptr).v_samp_factor;
            (*compptr).MCU_blocks = (*compptr).MCU_width * (*compptr).MCU_height;
            (*compptr).MCU_sample_width = (*compptr).MCU_width * DCTSIZE;
            /* Figure number of non-dummy blocks in last MCU column & row */
            tmp = ((*compptr).width_in_blocks % (*compptr).MCU_width as JDIMENSION) as c_int;
            if tmp == 0 {
                tmp = (*compptr).MCU_width;
            }
            (*compptr).last_col_width = tmp;
            tmp = ((*compptr).height_in_blocks % (*compptr).MCU_height as JDIMENSION) as c_int;
            if tmp == 0 {
                tmp = (*compptr).MCU_height;
            }
            (*compptr).last_row_height = tmp;
            /* Prepare array describing MCU composition */
            mcublks = (*compptr).MCU_blocks;
            if (*cinfo).blocks_in_MCU + mcublks > C_MAX_BLOCKS_IN_MCU {
                ERREXIT!(cinfo, JERR_BAD_MCU_SIZE);
            }
            loop {
                let m = mcublks;
                mcublks -= 1;
                if m <= 0 {
                    break;
                }
                (*cinfo).MCU_membership[(*cinfo).blocks_in_MCU as usize] = ci;
                (*cinfo).blocks_in_MCU += 1;
            }
            ci += 1;
        }
    }

    /* Convert restart specified in rows to actual MCU count. */
    /* Note that count must fit in 16 bits, so we provide limiting. */
    if (*cinfo).restart_in_rows > 0 {
        let nominal: c_long = ((*cinfo).restart_in_rows as c_long).wrapping_mul((*cinfo).MCUs_per_row as c_long);
        (*cinfo).restart_interval = MIN(nominal, 65535) as c_uint;
    }
}

/// Per-pass setup.
/// This is called at the beginning of each pass.  We determine which modules
/// will be active during this pass and give them appropriate start_pass calls.
/// We also set is_last_pass to indicate whether any more passes will be
/// required.
unsafe extern "C" fn prepare_for_pass(cinfo: j_compress_ptr) {
    let master = (*cinfo).master as my_master_ptr;

    match (*master).pass_type {
        main_pass => {
            /* The pass: input data and output of the scan */
            select_scan_parameters(cinfo);
            per_scan_setup(cinfo);
            if (*cinfo).raw_data_in == 0 {
                ((*(*cinfo).cconvert).start_pass.unwrap())(cinfo);
                ((*(*cinfo).downsample).start_pass.unwrap())(cinfo);
                ((*(*cinfo).prep).start_pass.unwrap())(cinfo, JBUF_PASS_THRU);
            }
            ((*(*cinfo).fdct).start_pass.unwrap())(cinfo);
            ((*(*cinfo).entropy).start_pass.unwrap())(cinfo, FALSE);
            ((*(*cinfo).coef).start_pass.unwrap())(cinfo, JBUF_PASS_THRU);
            ((*(*cinfo).main).start_pass.unwrap())(cinfo, JBUF_PASS_THRU);
            /* Will write frame/scan headers at first jpeg_write_scanlines call */
            (*master).pub_.call_pass_startup = TRUE;
        }
        _ => {
            ERREXIT!(cinfo, JERR_NOT_COMPILED);
        }
    }

    (*master).pub_.is_last_pass = ((*master).pass_number == (*master).total_passes - 1) as boolean;

    /* Set up progress monitor's pass info if present */
    if !(*cinfo).progress.is_null() {
        (*(*cinfo).progress).completed_passes = (*master).pass_number;
        (*(*cinfo).progress).total_passes = (*master).total_passes;
    }
}

/// Special start-of-pass hook.
/// This is called by jpeg_write_scanlines if call_pass_startup is TRUE.
/// In single-pass processing, we need this hook because we don't want to
/// write frame/scan headers during jpeg_start_compress; we want to let the
/// application write COM markers etc. between jpeg_start_compress and the
/// jpeg_write_scanlines loop.
/// In multi-pass processing, this routine is not used.
unsafe extern "C" fn pass_startup(cinfo: j_compress_ptr) {
    (*(*cinfo).master).call_pass_startup = FALSE; /* reset flag so call only once */

    ((*(*cinfo).marker).write_frame_header.unwrap())(cinfo);
    ((*(*cinfo).marker).write_scan_header.unwrap())(cinfo);
}

/// Finish up at end of pass.
unsafe extern "C" fn finish_pass_master(cinfo: j_compress_ptr) {
    let master = (*cinfo).master as my_master_ptr;

    /* The entropy coder always needs an end-of-pass call,
     * either to analyze statistics or to flush its output buffer.
     */
    ((*(*cinfo).entropy).finish_pass.unwrap())(cinfo);

    /* Update state for next pass: there is none (no optimization pass, one
     * scan) */
    if (*master).pass_type == main_pass {
        (*master).pass_type = output_pass;
        (*master).scan_number += 1;
    }

    (*master).pass_number += 1;
}

/// Initialize master compression control.
pub unsafe extern "C" fn jinit_c_master_control(cinfo: j_compress_ptr) {
    let master: my_master_ptr;

    master = ((*(*cinfo).mem).alloc_small.unwrap())(
        cinfo as j_common_ptr,
        JPOOL_IMAGE,
        SIZEOF::<my_comp_master>(),
    ) as my_master_ptr;
    (*cinfo).master = master as *mut jpeg_comp_master;
    (*master).pub_.prepare_for_pass = Some(prepare_for_pass);
    (*master).pub_.pass_startup = Some(pass_startup);
    (*master).pub_.finish_pass = Some(finish_pass_master);
    (*master).pub_.is_last_pass = FALSE;

    /* Validate parameters, determine derived values */
    initial_setup(cinfo);

    /* Multi-scan scripts, progressive mode and Huffman optimization are not
     * compiled in */
    if !(*cinfo).scan_info.is_null() || (*cinfo).optimize_coding != 0 {
        ERREXIT!(cinfo, JERR_NOT_COMPILED);
    }
    (*cinfo).progressive_mode = FALSE;
    (*cinfo).num_scans = 1;

    /* Initialize my private state: one pass */
    (*master).pass_type = main_pass;
    (*master).scan_number = 0;
    (*master).pass_number = 0;
    (*master).total_passes = 1;
}
