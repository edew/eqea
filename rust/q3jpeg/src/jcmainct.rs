//! jcmainct.c: the main buffer controller for compression: between the
//! pre-processor and the JPEG compressor proper. FULL_MAIN_BUFFER_SUPPORTED
//! is not defined, so there is only the single-strip pass-through mode.
//!
//! Copyright (C) 1994, Thomas G. Lane. This file is part of the Independent
//! JPEG Group's software; see README.IJG.

use std::ffi::c_int;

use crate::*;

/// Private buffer controller object
#[repr(C)]
struct my_main_controller {
    pub_: jpeg_c_main_controller, /* public fields */

    cur_iMCU_row: JDIMENSION, /* number of current iMCU row */
    rowgroup_ctr: JDIMENSION, /* counts row groups received in iMCU row */
    suspended: boolean,       /* remember if we suspended output */
    pass_mode: J_BUF_MODE,    /* current operating mode */

    /* If using just a strip buffer, this points to the entire set of buffers
     * (we allocate one for each component).  In the full-image case, this
     * points to the currently accessible strips of the virtual arrays.
     */
    buffer: [JSAMPARRAY; MAX_COMPONENTS as usize],
}

type my_main_ptr = *mut my_main_controller;

/// Initialize for a processing pass.
unsafe extern "C" fn start_pass_main(cinfo: j_compress_ptr, pass_mode: J_BUF_MODE) {
    let jmain = (*cinfo).main as my_main_ptr;

    /* Do nothing in raw-data mode. */
    if (*cinfo).raw_data_in != 0 {
        return;
    }

    (*jmain).cur_iMCU_row = 0; /* initialize counters */
    (*jmain).rowgroup_ctr = 0;
    (*jmain).suspended = FALSE;
    (*jmain).pass_mode = pass_mode; /* save mode for use by process_data */

    match pass_mode {
        JBUF_PASS_THRU => {
            (*jmain).pub_.process_data = Some(process_data_simple_main);
        }
        _ => {
            ERREXIT!(cinfo, JERR_BAD_BUFFER_MODE);
        }
    }
}

/// Process some data.
/// This routine handles the simple pass-through mode,
/// where we have only a strip buffer.
unsafe extern "C" fn process_data_simple_main(
    cinfo: j_compress_ptr,
    input_buf: JSAMPARRAY,
    in_row_ctr: *mut JDIMENSION,
    in_rows_avail: JDIMENSION,
) {
    let jmain = (*cinfo).main as my_main_ptr;

    while (*jmain).cur_iMCU_row < (*cinfo).total_iMCU_rows {
        /* Read input data if we haven't filled the main buffer yet */
        if (*jmain).rowgroup_ctr < DCTSIZE as JDIMENSION {
            ((*(*cinfo).prep).pre_process_data.unwrap())(
                cinfo,
                input_buf,
                in_row_ctr,
                in_rows_avail,
                (*jmain).buffer.as_mut_ptr(),
                &mut (*jmain).rowgroup_ctr,
                DCTSIZE as JDIMENSION,
            );
        }

        /* If we don't have a full iMCU row buffered, return to application for
         * more data.  Note that preprocessor will always pad to fill the iMCU row
         * at the bottom of the image.
         */
        if (*jmain).rowgroup_ctr != DCTSIZE as JDIMENSION {
            return;
        }

        /* Send the completed row to the compressor */
        if ((*(*cinfo).coef).compress_data.unwrap())(cinfo, (*jmain).buffer.as_mut_ptr()) == 0 {
            /* If compressor did not consume the whole row, then we must need to
             * suspend processing and return to the application.  In this situation
             * we pretend we didn't yet consume the last input row; otherwise, if
             * it happened to be the last row of the image, the application would
             * think we were done.
             */
            if (*jmain).suspended == 0 {
                *in_row_ctr = (*in_row_ctr).wrapping_sub(1);
                (*jmain).suspended = TRUE;
            }
            return;
        }
        /* We did finish the row.  Undo our little suspension hack if a previous
         * call suspended; then mark the main buffer empty.
         */
        if (*jmain).suspended != 0 {
            *in_row_ctr = (*in_row_ctr).wrapping_add(1);
            (*jmain).suspended = FALSE;
        }
        (*jmain).rowgroup_ctr = 0;
        (*jmain).cur_iMCU_row += 1;
    }
}

/// Initialize main buffer controller.
#[no_mangle]
pub unsafe extern "C" fn jinit_c_main_controller(cinfo: j_compress_ptr, need_full_buffer: boolean) {
    let jmain: my_main_ptr;
    let mut ci: c_int;
    let mut compptr: *mut jpeg_component_info;

    jmain = ((*(*cinfo).mem).alloc_small.unwrap())(
        cinfo as j_common_ptr,
        JPOOL_IMAGE,
        SIZEOF::<my_main_controller>(),
    ) as my_main_ptr;
    (*cinfo).main = jmain as *mut jpeg_c_main_controller;
    (*jmain).pub_.start_pass = Some(start_pass_main);

    /* We don't need to create a buffer in raw-data mode. */
    if (*cinfo).raw_data_in != 0 {
        return;
    }

    /* Create the buffer.  It holds downsampled data, so each component
     * may be of a different size.
     */
    if need_full_buffer != 0 {
        ERREXIT!(cinfo, JERR_BAD_BUFFER_MODE);
    } else {
        /* Allocate a strip buffer for each component */
        ci = 0;
        compptr = (*cinfo).comp_info;
        while ci < (*cinfo).num_components {
            (*jmain).buffer[ci as usize] = ((*(*cinfo).mem).alloc_sarray.unwrap())(
                cinfo as j_common_ptr,
                JPOOL_IMAGE,
                (*compptr).width_in_blocks.wrapping_mul(DCTSIZE as JDIMENSION),
                ((*compptr).v_samp_factor.wrapping_mul(DCTSIZE)) as JDIMENSION,
            );
            ci += 1;
            compptr = compptr.add(1);
        }
    }
}
