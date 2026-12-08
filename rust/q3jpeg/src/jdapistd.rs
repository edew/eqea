//! jdapistd.c: application interface code for the decompression half of
//! the JPEG library. These are the "standard" API routines that are used
//! in the normal full-decompression case. They are not used by a
//! transcoding-only application.
//!
//! Copyright (C) 1994-1995, Thomas G. Lane. This file is part of the
//! Independent JPEG Group's software; see README.IJG.
//!
//! Note that if an application links in jpeg_start_decompress, it will end
//! up linking in the entire decompressor.  We thus must separate this file
//! from jdapimin.c to avoid linking the whole decompression library into a
//! transcoder.
//!
//! As compiled here: no D_MULTISCAN_FILES_SUPPORTED, so a multi-scan file
//! is JERR_NOT_COMPILED at jpeg_start_decompress, there are no dummy passes
//! (QUANT_2PASS_SUPPORTED is off) and no buffered-image entry points
//! (jpeg_start_output, jpeg_finish_output).

use std::ffi::c_long;

use crate::jdmaster::jinit_master_decompress;
use crate::*;

/*
 * Decompression initialization.
 * jpeg_read_header must be completed before calling this.
 *
 * If a multipass operating mode was selected, this will do all but the
 * last pass, and thus may take a great deal of time.
 *
 * Returns FALSE if suspended.  The return value need be inspected only if
 * a suspending data source is used.
 */
#[no_mangle]
pub unsafe extern "C" fn jpeg_start_decompress(cinfo: j_decompress_ptr) -> boolean {
    if (*cinfo).global_state == DSTATE_READY {
        /* First call: initialize master control, select active modules */
        jinit_master_decompress(cinfo);
        if (*cinfo).buffered_image != 0 {
            /* No more work here; expecting jpeg_start_output next */
            (*cinfo).global_state = DSTATE_BUFIMAGE;
            return TRUE;
        }
        (*cinfo).global_state = DSTATE_PRELOAD;
    }
    if (*cinfo).global_state == DSTATE_PRELOAD {
        /* If file has multiple scans, absorb them all into the coef buffer */
        if (*(*cinfo).inputctl).has_multiple_scans != 0 {
            ERREXIT!(cinfo, JERR_NOT_COMPILED);
        }
        (*cinfo).output_scan_number = (*cinfo).input_scan_number;
    } else if (*cinfo).global_state != DSTATE_PRESCAN {
        ERREXIT1!(cinfo, JERR_BAD_STATE, (*cinfo).global_state);
    }
    /* Perform any dummy output passes, and set up for the final pass */
    output_pass_setup(cinfo)
}

/*
 * Set up for an output pass, and perform any dummy pass(es) needed.
 * Common subroutine for jpeg_start_decompress and jpeg_start_output.
 * Entry: global_state = DSTATE_PRESCAN only if previously suspended.
 * Exit: If done, returns TRUE and sets global_state for proper output mode.
 *       If suspended, returns FALSE and sets global_state = DSTATE_PRESCAN.
 */
unsafe fn output_pass_setup(cinfo: j_decompress_ptr) -> boolean {
    if (*cinfo).global_state != DSTATE_PRESCAN {
        /* First call: do pass setup */
        ((*(*cinfo).master).prepare_for_output_pass.unwrap())(cinfo);
        (*cinfo).output_scanline = 0;
        (*cinfo).global_state = DSTATE_PRESCAN;
    }
    /* Loop over any required dummy passes */
    while (*(*cinfo).master).is_dummy_pass != 0 {
        ERREXIT!(cinfo, JERR_NOT_COMPILED);
    }
    /* Ready for application to drive output pass through
     * jpeg_read_scanlines or jpeg_read_raw_data.
     */
    (*cinfo).global_state = if (*cinfo).raw_data_out != 0 {
        DSTATE_RAW_OK
    } else {
        DSTATE_SCANNING
    };
    TRUE
}

/*
 * Read some scanlines of data from the JPEG decompressor.
 *
 * The return value will be the number of lines actually read.
 * This may be less than the number requested in several cases,
 * including bottom of image, data source suspension, and operating
 * modes that emit multiple scanlines at a time.
 *
 * Note: we warn about excess calls to jpeg_read_scanlines() since
 * this likely signals an application programmer error.  However,
 * an oversize buffer (max_lines > scanlines remaining) is not an error.
 */
#[no_mangle]
pub unsafe extern "C" fn jpeg_read_scanlines(
    cinfo: j_decompress_ptr,
    scanlines: JSAMPARRAY,
    max_lines: JDIMENSION,
) -> JDIMENSION {
    let mut row_ctr: JDIMENSION;

    if (*cinfo).global_state != DSTATE_SCANNING {
        ERREXIT1!(cinfo, JERR_BAD_STATE, (*cinfo).global_state);
    }
    if (*cinfo).output_scanline >= (*cinfo).output_height {
        WARNMS!(cinfo, JWRN_TOO_MUCH_DATA);
        return 0;
    }

    /* Call progress monitor hook if present */
    if !(*cinfo).progress.is_null() {
        (*(*cinfo).progress).pass_counter = (*cinfo).output_scanline as c_long;
        (*(*cinfo).progress).pass_limit = (*cinfo).output_height as c_long;
        ((*(*cinfo).progress).progress_monitor.unwrap())(cinfo as j_common_ptr);
    }

    /* Process some data */
    row_ctr = 0;
    ((*(*cinfo).main).process_data.unwrap())(cinfo, scanlines, &mut row_ctr, max_lines);
    (*cinfo).output_scanline = (*cinfo).output_scanline.wrapping_add(row_ctr);
    row_ctr
}

/*
 * Alternate entry point to read raw data.
 * Processes exactly one iMCU row per call, unless suspended.
 */
#[no_mangle]
pub unsafe extern "C" fn jpeg_read_raw_data(
    cinfo: j_decompress_ptr,
    data: JSAMPIMAGE,
    max_lines: JDIMENSION,
) -> JDIMENSION {
    let lines_per_iMCU_row: JDIMENSION;

    if (*cinfo).global_state != DSTATE_RAW_OK {
        ERREXIT1!(cinfo, JERR_BAD_STATE, (*cinfo).global_state);
    }
    if (*cinfo).output_scanline >= (*cinfo).output_height {
        WARNMS!(cinfo, JWRN_TOO_MUCH_DATA);
        return 0;
    }

    /* Call progress monitor hook if present */
    if !(*cinfo).progress.is_null() {
        (*(*cinfo).progress).pass_counter = (*cinfo).output_scanline as c_long;
        (*(*cinfo).progress).pass_limit = (*cinfo).output_height as c_long;
        ((*(*cinfo).progress).progress_monitor.unwrap())(cinfo as j_common_ptr);
    }

    /* Verify that at least one iMCU row can be returned. */
    lines_per_iMCU_row = ((*cinfo).max_v_samp_factor * (*cinfo).min_DCT_scaled_size) as JDIMENSION;
    if max_lines < lines_per_iMCU_row {
        ERREXIT!(cinfo, JERR_BUFFER_SIZE);
    }

    /* Decompress directly into user's buffer. */
    if ((*(*cinfo).coef).decompress_data.unwrap())(cinfo, data) == 0 {
        return 0; /* suspension forced, can do nothing more */
    }

    /* OK, we processed one iMCU row. */
    (*cinfo).output_scanline = (*cinfo).output_scanline.wrapping_add(lines_per_iMCU_row);
    lines_per_iMCU_row
}

/* Additional entry points for buffered-image mode. */
/* (none: D_MULTISCAN_FILES_SUPPORTED is not defined) */
