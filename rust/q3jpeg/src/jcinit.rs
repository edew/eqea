//! jcinit.c: master control for compression: the modules
//! jpeg_start_compress needs (tr_image.c's, as jcapistd.c is not built).
//!
//! Copyright (C) 1991-1994, Thomas G. Lane. This file is part of the
//! Independent JPEG Group's software; see README.IJG.

use crate::*;

/// Master selection of compression modules.
/// This is done once at the start of processing an image.  We determine
/// which modules will be used and give them appropriate initialization calls.
#[no_mangle]
pub unsafe extern "C" fn jinit_compress_master(cinfo: j_compress_ptr) {
    /* Initialize master control (includes parameter checking/processing) */
    crate::jcmaster::jinit_c_master_control(cinfo);

    /* Preprocessing */
    if (*cinfo).raw_data_in == 0 {
        crate::jccolor::jinit_color_converter(cinfo);
        crate::jcsample::jinit_downsampler(cinfo);
        crate::jcprepct::jinit_c_prep_controller(cinfo);
    }
    /* Forward DCT */
    crate::jcdctmgr::jinit_forward_dct(cinfo);
    /* Entropy encoding: either Huffman or arithmetic coding. */
    if (*cinfo).arith_code != 0 {
        ERREXIT!(cinfo, JERR_ARITH_NOTIMPL);
    } else {
        /* (progressive mode: jcmaster stopped it) */
        crate::jchuff::jinit_huff_encoder(cinfo);
    }

    /* One pass: no full-image coefficient buffer */
    crate::jccoefct::jinit_c_coef_controller(cinfo);
    crate::jcmainct::jinit_c_main_controller(cinfo, FALSE /* never need full buffer here */);

    crate::jcmarker::jinit_marker_writer(cinfo);

    /* Write the datastream header (SOI) immediately.
     * Frame and scan headers are postponed till later.
     * This lets application insert special markers after the SOI.
     */
    ((*(*cinfo).marker).write_file_header.unwrap())(cinfo);
}
