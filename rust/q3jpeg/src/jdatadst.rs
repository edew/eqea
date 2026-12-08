//! jdatadst.c: the compression data destination manager for stdio output
//! (jpeg_stdio_dest). tr_image.c's SaveJPG has its own destination manager;
//! this one is the library's.
//!
//! Copyright (C) 1994, Thomas G. Lane. This file is part of the Independent
//! JPEG Group's software; see README.IJG.

use std::ffi::c_void;

use crate::*;

/// Expanded data destination object for stdio output
#[repr(C)]
struct my_destination_mgr {
    pub_: jpeg_destination_mgr, /* public fields */

    outfile: *mut FILE,   /* target stream */
    buffer: *mut JOCTET,  /* start of buffer */
}

type my_dest_ptr = *mut my_destination_mgr;

const OUTPUT_BUF_SIZE: usize = 4096; /* choose an efficiently fwrite'able size */

/// Initialize destination --- called by jpeg_start_compress
/// before any data is actually written.
unsafe extern "C" fn init_destination(cinfo: j_compress_ptr) {
    let dest = (*cinfo).dest as my_dest_ptr;

    /* Allocate the output buffer --- it will be released when done with image */
    (*dest).buffer = ((*(*cinfo).mem).alloc_small.unwrap())(
        cinfo as j_common_ptr,
        JPOOL_IMAGE,
        OUTPUT_BUF_SIZE * SIZEOF::<JOCTET>(),
    ) as *mut JOCTET;

    (*dest).pub_.next_output_byte = (*dest).buffer;
    (*dest).pub_.free_in_buffer = OUTPUT_BUF_SIZE;
}

/// Empty the output buffer --- called whenever buffer fills up.
unsafe extern "C" fn empty_output_buffer(cinfo: j_compress_ptr) -> boolean {
    let dest = (*cinfo).dest as my_dest_ptr;

    if libc::fwrite((*dest).buffer as *const c_void, 1, OUTPUT_BUF_SIZE, (*dest).outfile) != OUTPUT_BUF_SIZE {
        ERREXIT!(cinfo, JERR_FILE_WRITE);
    }

    (*dest).pub_.next_output_byte = (*dest).buffer;
    (*dest).pub_.free_in_buffer = OUTPUT_BUF_SIZE;

    TRUE
}

/// Terminate destination --- called by jpeg_finish_compress
/// after all data has been written.  Usually needs to flush buffer.
///
/// NB: *not* called by jpeg_abort or jpeg_destroy; surrounding
/// application must deal with any cleanup that should happen even
/// for error exit.
unsafe extern "C" fn term_destination(cinfo: j_compress_ptr) {
    let dest = (*cinfo).dest as my_dest_ptr;
    let datacount: usize = OUTPUT_BUF_SIZE.wrapping_sub((*dest).pub_.free_in_buffer);

    /* Write any data remaining in the buffer */
    if datacount > 0 {
        if libc::fwrite((*dest).buffer as *const c_void, 1, datacount, (*dest).outfile) != datacount {
            ERREXIT!(cinfo, JERR_FILE_WRITE);
        }
    }
    libc::fflush((*dest).outfile);
    /* Make sure we wrote the output file OK */
    if libc::ferror((*dest).outfile) != 0 {
        ERREXIT!(cinfo, JERR_FILE_WRITE);
    }
}

/// Prepare for output to a stdio stream.
/// The caller must have already opened the stream, and is responsible
/// for closing it after finishing compression.
#[no_mangle]
pub unsafe extern "C" fn jpeg_stdio_dest(cinfo: j_compress_ptr, outfile: *mut FILE) {
    let dest: my_dest_ptr;

    /* The destination object is made permanent so that multiple JPEG images
     * can be written to the same file without re-executing jpeg_stdio_dest.
     * This makes it dangerous to use this manager and a different destination
     * manager serially with the same JPEG object, because their private object
     * sizes may be different.  Caveat programmer.
     */
    if (*cinfo).dest.is_null() {
        /* first time for this JPEG object? */
        (*cinfo).dest = ((*(*cinfo).mem).alloc_small.unwrap())(
            cinfo as j_common_ptr,
            JPOOL_PERMANENT,
            SIZEOF::<my_destination_mgr>(),
        ) as *mut jpeg_destination_mgr;
    }

    dest = (*cinfo).dest as my_dest_ptr;
    (*dest).pub_.init_destination = Some(init_destination);
    (*dest).pub_.empty_output_buffer = Some(empty_output_buffer);
    (*dest).pub_.term_destination = Some(term_destination);
    (*dest).outfile = outfile;
}
