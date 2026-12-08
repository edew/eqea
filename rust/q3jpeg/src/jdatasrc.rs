//! jdatasrc.c: the decompression data source manager, as id changed it to
//! read from a buffer in memory (the file LoadJPG has read whole) instead
//! of a stdio stream. jpeg_stdio_src keeps the C's signature: a pointer and
//! no length.
//!
//! Copyright (C) 1994, Thomas G. Lane. This file is part of the Independent
//! JPEG Group's software; see README.IJG.
//!
//! Found in the C: fill_input_buffer copies INPUT_BUF_SIZE (4096) bytes
//! from the buffer whatever its length, so it reads past the end of the
//! file's buffer on almost every file (the bytes past the EOI marker are
//! never used) and, on a truncated or corrupt file, decodes whatever memory
//! follows. jpeg_stdio_src does the same here (its callers must give it a
//! buffer readable that far). jpeg_q3_mem_src is the bounded form the port
//! adds: it reads only the `len` bytes it is given and supplies EOI markers
//! (FF D9 FF D9 ...) after them, the nearest defined behaviour: on any file
//! it gives what jpeg_stdio_src gives on the same bytes followed by FF D9s.

use std::ffi::{c_long, c_void};

use crate::jdmarker::jpeg_resync_to_restart;
use crate::*;

/// Expanded data source object for stdio input
#[repr(C)]
struct my_source_mgr {
    pub_: jpeg_source_mgr, /* public fields */

    infile: *mut u8,       /* source stream */
    buffer: *mut JOCTET,   /* start of buffer */
    start_of_file: boolean, /* have we gotten any data yet? */
}

type my_src_ptr = *mut my_source_mgr;

const INPUT_BUF_SIZE: usize = 4096; /* choose an efficiently fread'able size */

/*
 * Initialize source --- called by jpeg_read_header
 * before any data is actually read.
 */
unsafe extern "C" fn init_source(cinfo: j_decompress_ptr) {
    let src = (*cinfo).src as my_src_ptr;

    /* We reset the empty-input-file flag for each image,
     * but we don't clear the input buffer.
     * This is correct behavior for reading a series of images from one source.
     */
    (*src).start_of_file = TRUE;
}

/*
 * Fill the input buffer --- called whenever buffer is emptied.
 *
 * In typical applications, this should read fresh data into the buffer
 * (ignoring the current state of next_input_byte & bytes_in_buffer),
 * reset the pointer & count to the start of the buffer, and return TRUE
 * indicating that the buffer has been reloaded.  It is not necessary to
 * fill the buffer entirely, only to obtain at least one more byte.
 *
 * id's version copies the next INPUT_BUF_SIZE bytes of the memory buffer,
 * and never reports end of file.
 */
unsafe extern "C" fn fill_input_buffer(cinfo: j_decompress_ptr) -> boolean {
    let src = (*cinfo).src as my_src_ptr;

    MEMCOPY((*src).buffer as *mut c_void, (*src).infile as *const c_void, INPUT_BUF_SIZE);

    (*src).infile = (*src).infile.add(INPUT_BUF_SIZE);

    (*src).pub_.next_input_byte = (*src).buffer;
    (*src).pub_.bytes_in_buffer = INPUT_BUF_SIZE;
    (*src).start_of_file = FALSE;

    TRUE
}

/*
 * Skip data --- used to skip over a potentially large amount of
 * uninteresting data (such as an APPn marker).
 *
 * Writers of suspendable-input applications must note that skip_input_data
 * is not granted the right to give a suspension return.  If the skip extends
 * beyond the data currently in the buffer, the buffer can be marked empty so
 * that the next read will cause a fill_input_buffer call that can suspend.
 * Arranging for additional bytes to be discarded before reloading the input
 * buffer is the application writer's problem.
 */
unsafe extern "C" fn skip_input_data(cinfo: j_decompress_ptr, mut num_bytes: c_long) {
    let src = (*cinfo).src as my_src_ptr;

    /* Just a dumb implementation for now.  Could use fseek() except
     * it doesn't work on pipes.  Not clear that being smart is worth
     * any trouble anyway --- large skips are infrequent.
     */
    if num_bytes > 0 {
        while num_bytes > (*src).pub_.bytes_in_buffer as c_long {
            num_bytes -= (*src).pub_.bytes_in_buffer as c_long;
            ((*src).pub_.fill_input_buffer.unwrap())(cinfo);
            /* note we assume that fill_input_buffer will never return FALSE,
             * so suspension need not be handled.
             */
        }
        (*src).pub_.next_input_byte = (*src).pub_.next_input_byte.add(num_bytes as usize);
        (*src).pub_.bytes_in_buffer -= num_bytes as usize;
    }
}

/*
 * An additional method that can be provided by data source modules is the
 * resync_to_restart method for error recovery in the presence of RST markers.
 * For the moment, this source module just uses the default resync method
 * provided by the JPEG library.  That method assumes that no backtracking
 * is possible.
 */

/*
 * Terminate source --- called by jpeg_finish_decompress
 * after all data has been read.  Often a no-op.
 *
 * NB: *not* called by jpeg_abort or jpeg_destroy; surrounding
 * application must deal with any cleanup that should happen even
 * for error exit.
 */
unsafe extern "C" fn term_source(cinfo: j_decompress_ptr) {
    /* no work necessary here */
}

/// Prepare for input from a stdio stream.
/// The caller must have already opened the stream, and is responsible
/// for closing it after finishing decompression.
///
/// (id's: infile is the whole file in memory, readable INPUT_BUF_SIZE
/// bytes past wherever the decoder stops.)
#[no_mangle]
pub unsafe extern "C" fn jpeg_stdio_src(cinfo: j_decompress_ptr, infile: *mut u8) {
    let mut src: my_src_ptr;

    /* The source object and input buffer are made permanent so that a series
     * of JPEG images can be read from the same file by calling jpeg_stdio_src
     * only before the first one.  (If we discarded the buffer at the end of
     * one image, we'd likely lose the start of the next one.)
     * This makes it unsafe to use this manager and a different source
     * manager serially with the same JPEG object.  Caveat programmer.
     */
    if (*cinfo).src.is_null() {
        /* first time for this JPEG object? */
        (*cinfo).src = ((*(*cinfo).mem).alloc_small.unwrap())(
            cinfo as j_common_ptr,
            JPOOL_PERMANENT,
            SIZEOF::<my_source_mgr>(),
        ) as *mut jpeg_source_mgr;
        src = (*cinfo).src as my_src_ptr;
        (*src).buffer = ((*(*cinfo).mem).alloc_small.unwrap())(
            cinfo as j_common_ptr,
            JPOOL_PERMANENT,
            INPUT_BUF_SIZE * SIZEOF::<JOCTET>(),
        ) as *mut JOCTET;
    }

    src = (*cinfo).src as my_src_ptr;
    (*src).pub_.init_source = Some(init_source);
    (*src).pub_.fill_input_buffer = Some(fill_input_buffer);
    (*src).pub_.skip_input_data = Some(skip_input_data);
    (*src).pub_.resync_to_restart = Some(jpeg_resync_to_restart); /* use default method */
    (*src).pub_.term_source = Some(term_source);
    (*src).infile = infile;
    (*src).pub_.bytes_in_buffer = 0; /* forces fill_input_buffer on first read */
    (*src).pub_.next_input_byte = std::ptr::null(); /* until buffer loaded */
}

// ---------------------------------------------------------------------------
// The port's bounded source (not in the C)

/// my_source_mgr plus the bound
#[repr(C)]
struct q3_mem_source_mgr {
    m: my_source_mgr,
    remaining: usize, /* bytes of the file not yet copied */
    past_end: usize,  /* bytes supplied after the end of the file */
}

/// fill_input_buffer within the file's bytes: what is left of the file,
/// then FF D9 (EOI) repeated, so a reader past the end finds EOI markers
unsafe extern "C" fn fill_input_buffer_bounded(cinfo: j_decompress_ptr) -> boolean {
    let src = (*cinfo).src as *mut q3_mem_source_mgr;
    let n = MIN(INPUT_BUF_SIZE, (*src).remaining);

    MEMCOPY((*src).m.buffer as *mut c_void, (*src).m.infile as *const c_void, n);
    (*src).m.infile = (*src).m.infile.add(n);
    (*src).remaining -= n;
    for i in n..INPUT_BUF_SIZE {
        *(*src).m.buffer.add(i) = if (*src).past_end % 2 == 0 { 0xFF } else { 0xD9 };
        (*src).past_end += 1;
    }

    (*src).m.pub_.next_input_byte = (*src).m.buffer;
    (*src).m.pub_.bytes_in_buffer = INPUT_BUF_SIZE;
    (*src).m.start_of_file = FALSE;

    TRUE
}

/// jpeg_stdio_src over exactly `len` bytes at `infile`: the same data
/// source, except that it never reads past the end (see the module doc).
#[no_mangle]
pub unsafe extern "C" fn jpeg_q3_mem_src(cinfo: j_decompress_ptr, infile: *const u8, len: usize) {
    let src: *mut q3_mem_source_mgr;

    if (*cinfo).src.is_null() {
        /* first time for this JPEG object? */
        (*cinfo).src = ((*(*cinfo).mem).alloc_small.unwrap())(
            cinfo as j_common_ptr,
            JPOOL_PERMANENT,
            SIZEOF::<q3_mem_source_mgr>(),
        ) as *mut jpeg_source_mgr;
        let s = (*cinfo).src as *mut q3_mem_source_mgr;
        (*s).m.buffer = ((*(*cinfo).mem).alloc_small.unwrap())(
            cinfo as j_common_ptr,
            JPOOL_PERMANENT,
            INPUT_BUF_SIZE * SIZEOF::<JOCTET>(),
        ) as *mut JOCTET;
    }

    src = (*cinfo).src as *mut q3_mem_source_mgr;
    (*src).m.pub_.init_source = Some(init_source);
    (*src).m.pub_.fill_input_buffer = Some(fill_input_buffer_bounded);
    (*src).m.pub_.skip_input_data = Some(skip_input_data);
    (*src).m.pub_.resync_to_restart = Some(jpeg_resync_to_restart); /* use default method */
    (*src).m.pub_.term_source = Some(term_source);
    (*src).m.infile = infile as *mut u8;
    (*src).remaining = len;
    (*src).past_end = 0;
    (*src).m.pub_.bytes_in_buffer = 0; /* forces fill_input_buffer on first read */
    (*src).m.pub_.next_input_byte = std::ptr::null(); /* until buffer loaded */
}
