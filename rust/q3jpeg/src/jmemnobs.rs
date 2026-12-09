//! jmemnobs.c: the "no backing store" system-dependent memory routines,
//! taking memory from the renderer's `ri.Malloc` and returning it with
//! `ri.Free`. jpeg_mem_available promises all that is asked, so the
//! backing store is never used.
//!
//! Copyright (C) 1992-1994, Thomas G. Lane. This file is part of the
//! Independent JPEG Group's software; see README.IJG.

use std::ffi::{c_int, c_long, c_void};

use crate::*;

/*
 * Memory allocation and ri.Freeing are controlled by the regular library
 * routines ri.Malloc() and ri.Free().
 */

/// The size goes to ri.Malloc as an int, as the C passes it.
pub unsafe extern "C" fn jpeg_get_small(cinfo: j_common_ptr, sizeofobject: usize) -> *mut c_void {
    (ri.Malloc.unwrap())(sizeofobject as c_int)
}

pub unsafe extern "C" fn jpeg_free_small(cinfo: j_common_ptr, object: *mut c_void, sizeofobject: usize) {
    (ri.Free.unwrap())(object);
}

/*
 * "Large" objects are treated the same as "small" ones.
 * NB: although we include FAR keywords in the routine declarations,
 * this file won't actually work in 80x86 small/medium model; at least,
 * you probably won't be able to process useful-size images in only 64KB.
 */

pub unsafe extern "C" fn jpeg_get_large(cinfo: j_common_ptr, sizeofobject: usize) -> *mut c_void {
    (ri.Malloc.unwrap())(sizeofobject as c_int)
}

pub unsafe extern "C" fn jpeg_free_large(cinfo: j_common_ptr, object: *mut c_void, sizeofobject: usize) {
    (ri.Free.unwrap())(object);
}

/// These routines take care of any system-dependent initialization and
/// cleanup required.  Here, there isn't any.
pub unsafe extern "C" fn jpeg_mem_init(cinfo: j_common_ptr) -> c_long {
    0 /* just set max_memory_to_use to 0 */
}

pub unsafe extern "C" fn jpeg_mem_term(cinfo: j_common_ptr) {
    /* no work */
}
