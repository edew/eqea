//! jmemmgr.c: the JPEG system-independent memory management routines:
//! small and large objects in pools freed all at once, sample and
//! coefficient-block arrays, and virtual arrays (whose backing store
//! jmemnobs never needs).
//!
//! Copyright (C) 1991-1995, Thomas G. Lane. This file is part of the
//! Independent JPEG Group's software; see README.IJG.
//!
//! The pool headers are unions with a double (ALIGN_TYPE), 24 bytes here,
//! and every object is rounded up to a multiple of 8, as in the C.

use std::ffi::{c_char, c_int, c_long, c_void};

use crate::jmemnobs::*;
use crate::jutils::jzero_far;
use crate::*;

/// ALIGN_TYPE (double)
type ALIGN_TYPE = f64;

#[repr(C)]
#[derive(Copy, Clone)]
struct pool_hdr {
    next: *mut small_pool_hdr,
    bytes_used: usize,
    bytes_left: usize,
}

/// small_pool_struct: the header, as a union with ALIGN_TYPE
#[repr(C)]
#[derive(Copy, Clone)]
union small_pool_hdr {
    hdr: pool_hdr,
    dummy: ALIGN_TYPE,
}
type small_pool_ptr = *mut small_pool_hdr;

/// large_pool_struct: the same layout
type large_pool_hdr = small_pool_hdr;
type large_pool_ptr = *mut large_pool_hdr;

#[repr(C)]
struct my_memory_mgr {
    pub_: jpeg_memory_mgr, /* public fields */

    /* Each pool identifier (lifetime class) names a linked list of pools. */
    small_list: [small_pool_ptr; JPOOL_NUMPOOLS as usize],
    large_list: [large_pool_ptr; JPOOL_NUMPOOLS as usize],

    /* Since we only have one lifetime class of virtual arrays, only one
     * linked list is necessary (for each datatype).  Note that the virtual
     * array control blocks being linked together are actually stored somewhere
     * in the small-pool list.
     */
    virt_sarray_list: *mut jvirt_sarray_control_,
    virt_barray_list: *mut jvirt_barray_control_,

    /* This counts total space obtained from jpeg_get_small/large */
    total_space_allocated: c_long,

    /* alloc_sarray and alloc_barray set this value for use by virtual
     * array routines.
     */
    last_rowsperchunk: JDIMENSION, /* from most recent alloc_sarray/barray */
}

type my_mem_ptr = *mut my_memory_mgr;

/// struct jvirt_sarray_control (jpeglib.h has it opaque)
#[repr(C)]
pub struct jvirt_sarray_control_ {
    mem_buffer: JSAMPARRAY,       /* => the in-memory buffer */
    rows_in_array: JDIMENSION,    /* total virtual array height */
    samplesperrow: JDIMENSION,    /* width of array (and of memory buffer) */
    maxaccess: JDIMENSION,        /* max rows accessed by access_virt_sarray */
    rows_in_mem: JDIMENSION,      /* height of memory buffer */
    rowsperchunk: JDIMENSION,     /* allocation chunk size in mem_buffer */
    cur_start_row: JDIMENSION,    /* first logical row # in the buffer */
    first_undef_row: JDIMENSION,  /* row # of first uninitialized row */
    pre_zero: boolean,            /* pre-zero mode requested? */
    dirty: boolean,               /* do current buffer contents need written? */
    b_s_open: boolean,            /* is backing-store data valid? */
    next: *mut jvirt_sarray_control_, /* link to next virtual sarray control block */
    b_s_info: backing_store_info, /* System-dependent control info */
}

/// struct jvirt_barray_control
#[repr(C)]
pub struct jvirt_barray_control_ {
    mem_buffer: JBLOCKARRAY,      /* => the in-memory buffer */
    rows_in_array: JDIMENSION,    /* total virtual array height */
    blocksperrow: JDIMENSION,     /* width of array (and of memory buffer) */
    maxaccess: JDIMENSION,        /* max rows accessed by access_virt_barray */
    rows_in_mem: JDIMENSION,      /* height of memory buffer */
    rowsperchunk: JDIMENSION,     /* allocation chunk size in mem_buffer */
    cur_start_row: JDIMENSION,    /* first logical row # in the buffer */
    first_undef_row: JDIMENSION,  /* row # of first uninitialized row */
    pre_zero: boolean,            /* pre-zero mode requested? */
    dirty: boolean,               /* do current buffer contents need written? */
    b_s_open: boolean,            /* is backing-store data valid? */
    next: *mut jvirt_barray_control_, /* link to next virtual barray control block */
    b_s_info: backing_store_info, /* System-dependent control info */
}

/// Report an out-of-memory error and stop execution
/// If we compiled MEM_STATS support, report alloc requests before dying
unsafe fn out_of_memory(cinfo: j_common_ptr, which: c_int) {
    ERREXIT1!(cinfo, JERR_OUT_OF_MEMORY, which);
}

/*
 * Allocation of "small" objects.
 *
 * For these, we use pooled storage.  When a new pool must be created,
 * we try to get enough space for the current request plus a "slop" factor,
 * where the slop will be the amount of leftover space in the new pool.
 * The speed vs. space tradeoff is largely determined by the slop values.
 * A different slop value is provided for each pool class (lifetime),
 * and we also distinguish the first pool of a class from later ones.
 * NOTE: the values given work fairly well on both 16- and 32-bit-int
 * machines, but may be too small if longs are 64 bits or more.
 */

static first_pool_slop: [usize; JPOOL_NUMPOOLS as usize] = [
    1600,  /* first PERMANENT pool */
    16000, /* first IMAGE pool */
];

static extra_pool_slop: [usize; JPOOL_NUMPOOLS as usize] = [
    0,    /* additional PERMANENT pools */
    5000, /* additional IMAGE pools */
];

const MIN_SLOP: usize = 50; /* greater than 0 to avoid futile looping */

/// Allocate a "small" object
unsafe extern "C" fn alloc_small(cinfo: j_common_ptr, pool_id: c_int, mut sizeofobject: usize) -> *mut c_void {
    let mem = (*cinfo).mem as my_mem_ptr;
    let mut hdr_ptr: small_pool_ptr;
    let mut prev_hdr_ptr: small_pool_ptr;
    let mut data_ptr: *mut c_char;
    let odd_bytes: usize;
    let min_request: usize;
    let mut slop: usize;

    /* Check for unsatisfiable request (do now to ensure no overflow below) */
    if sizeofobject > (MAX_ALLOC_CHUNK as usize).wrapping_sub(SIZEOF::<small_pool_hdr>()) {
        out_of_memory(cinfo, 1); /* request exceeds malloc's ability */
    }

    /* Round up the requested size to a multiple of SIZEOF(ALIGN_TYPE) */
    odd_bytes = sizeofobject % SIZEOF::<ALIGN_TYPE>();
    if odd_bytes > 0 {
        sizeofobject = sizeofobject.wrapping_add(SIZEOF::<ALIGN_TYPE>() - odd_bytes);
    }

    /* See if space is available in any existing pool */
    if pool_id < 0 || pool_id >= JPOOL_NUMPOOLS {
        ERREXIT1!(cinfo, JERR_BAD_POOL_ID, pool_id); /* safety check */
    }
    prev_hdr_ptr = std::ptr::null_mut();
    hdr_ptr = (*mem).small_list[pool_id as usize];
    while !hdr_ptr.is_null() {
        if (*hdr_ptr).hdr.bytes_left >= sizeofobject {
            break; /* found pool with enough space */
        }
        prev_hdr_ptr = hdr_ptr;
        hdr_ptr = (*hdr_ptr).hdr.next;
    }

    /* Time to make a new pool? */
    if hdr_ptr.is_null() {
        /* min_request is what we need now, slop is what will be leftover */
        min_request = sizeofobject.wrapping_add(SIZEOF::<small_pool_hdr>());
        if prev_hdr_ptr.is_null() {
            /* first pool in class? */
            slop = first_pool_slop[pool_id as usize];
        } else {
            slop = extra_pool_slop[pool_id as usize];
        }
        /* Don't ask for more than MAX_ALLOC_CHUNK */
        if slop > (MAX_ALLOC_CHUNK as usize).wrapping_sub(min_request) {
            slop = (MAX_ALLOC_CHUNK as usize).wrapping_sub(min_request);
        }
        /* Try to get space, if fail reduce slop and try again */
        loop {
            hdr_ptr = jpeg_get_small(cinfo, min_request.wrapping_add(slop)) as small_pool_ptr;
            if !hdr_ptr.is_null() {
                break;
            }
            slop /= 2;
            if slop < MIN_SLOP {
                /* give up when it gets real small */
                out_of_memory(cinfo, 2);
            }
        }
        (*mem).total_space_allocated =
            ((*mem).total_space_allocated as usize).wrapping_add(min_request.wrapping_add(slop)) as c_long;
        /* Success, initialize the new pool header and add to end of list */
        (*hdr_ptr).hdr.next = std::ptr::null_mut();
        (*hdr_ptr).hdr.bytes_used = 0;
        (*hdr_ptr).hdr.bytes_left = sizeofobject.wrapping_add(slop);
        if prev_hdr_ptr.is_null() {
            /* first pool in class? */
            (*mem).small_list[pool_id as usize] = hdr_ptr;
        } else {
            (*prev_hdr_ptr).hdr.next = hdr_ptr;
        }
    }

    /* OK, allocate the object from the current pool */
    data_ptr = hdr_ptr.add(1) as *mut c_char; /* point to first data byte in pool */
    data_ptr = data_ptr.add((*hdr_ptr).hdr.bytes_used); /* point to place for object */
    (*hdr_ptr).hdr.bytes_used = (*hdr_ptr).hdr.bytes_used.wrapping_add(sizeofobject);
    (*hdr_ptr).hdr.bytes_left = (*hdr_ptr).hdr.bytes_left.wrapping_sub(sizeofobject);

    data_ptr as *mut c_void
}

/*
 * Allocation of "large" objects.
 *
 * The external semantics of these are the same as "small" objects,
 * except that FAR pointers are used on 80x86.  However the pool
 * management heuristics are quite different.  We assume that each
 * request is large enough that it may as well be passed directly to
 * jpeg_get_large; the pool management just links everything together
 * so that we can free it all on demand.
 * Note: the major use of "large" objects is in JSAMPARRAY and JBLOCKARRAY
 * structures.  The routines that create these structures (see below)
 * deliberately bunch rows together to ensure a large request size.
 */

/// Allocate a "large" object
unsafe extern "C" fn alloc_large(cinfo: j_common_ptr, pool_id: c_int, mut sizeofobject: usize) -> *mut c_void {
    let mem = (*cinfo).mem as my_mem_ptr;
    let hdr_ptr: large_pool_ptr;
    let odd_bytes: usize;

    /* Check for unsatisfiable request (do now to ensure no overflow below) */
    if sizeofobject > (MAX_ALLOC_CHUNK as usize).wrapping_sub(SIZEOF::<large_pool_hdr>()) {
        out_of_memory(cinfo, 3); /* request exceeds malloc's ability */
    }

    /* Round up the requested size to a multiple of SIZEOF(ALIGN_TYPE) */
    odd_bytes = sizeofobject % SIZEOF::<ALIGN_TYPE>();
    if odd_bytes > 0 {
        sizeofobject = sizeofobject.wrapping_add(SIZEOF::<ALIGN_TYPE>() - odd_bytes);
    }

    /* Always make a new pool */
    if pool_id < 0 || pool_id >= JPOOL_NUMPOOLS {
        ERREXIT1!(cinfo, JERR_BAD_POOL_ID, pool_id); /* safety check */
    }

    hdr_ptr = jpeg_get_large(cinfo, sizeofobject.wrapping_add(SIZEOF::<large_pool_hdr>())) as large_pool_ptr;
    if hdr_ptr.is_null() {
        out_of_memory(cinfo, 4); /* jpeg_get_large failed */
    }
    (*mem).total_space_allocated = ((*mem).total_space_allocated as usize)
        .wrapping_add(sizeofobject.wrapping_add(SIZEOF::<large_pool_hdr>()))
        as c_long;

    /* Success, initialize the new pool header and add to list */
    (*hdr_ptr).hdr.next = (*mem).large_list[pool_id as usize];
    /* We maintain space counts in each pool header for statistical purposes,
     * even though they are not needed for allocation.
     */
    (*hdr_ptr).hdr.bytes_used = sizeofobject;
    (*hdr_ptr).hdr.bytes_left = 0;
    (*mem).large_list[pool_id as usize] = hdr_ptr;

    hdr_ptr.add(1) as *mut c_void /* point to first data byte in pool */
}

/*
 * Creation of 2-D sample arrays.
 * The pointers are in near heap, the samples themselves in FAR heap.
 *
 * To minimize allocation overhead and to allow I/O of large contiguous
 * blocks, we allocate the sample rows in groups of as many rows as possible
 * without exceeding MAX_ALLOC_CHUNK total bytes per allocation request.
 * NB: the virtual array control routines, later in this file, know about
 * this chunking of rows.  The rowsperchunk value is left in the mem manager
 * object so that it can be saved away if this sarray is the workspace for
 * a virtual array.
 */

/// Allocate a 2-D sample array
unsafe extern "C" fn alloc_sarray(
    cinfo: j_common_ptr,
    pool_id: c_int,
    samplesperrow: JDIMENSION,
    numrows: JDIMENSION,
) -> JSAMPARRAY {
    let mem = (*cinfo).mem as my_mem_ptr;
    let result: JSAMPARRAY;
    let mut workspace: JSAMPROW;
    let mut rowsperchunk: JDIMENSION;
    let mut currow: JDIMENSION;
    let mut i: JDIMENSION;
    let ltemp: c_long;

    /* Calculate max # of rows allowed in one allocation chunk */
    /* (unsigned arithmetic, as the C's long - size_t) */
    ltemp = ((MAX_ALLOC_CHUNK as u64).wrapping_sub(SIZEOF::<large_pool_hdr>() as u64)
        / ((samplesperrow as c_long as u64).wrapping_mul(SIZEOF::<JSAMPLE>() as u64))) as c_long;
    if ltemp <= 0 {
        ERREXIT!(cinfo, JERR_WIDTH_OVERFLOW);
    }
    if ltemp < numrows as c_long {
        rowsperchunk = ltemp as JDIMENSION;
    } else {
        rowsperchunk = numrows;
    }
    (*mem).last_rowsperchunk = rowsperchunk;

    /* Get space for row pointers (small object) */
    result = alloc_small(cinfo, pool_id, (numrows as usize).wrapping_mul(SIZEOF::<JSAMPROW>())) as JSAMPARRAY;

    /* Get the rows themselves (large objects) */
    currow = 0;
    while currow < numrows {
        rowsperchunk = MIN(rowsperchunk, numrows - currow);
        workspace = alloc_large(
            cinfo,
            pool_id,
            (rowsperchunk as usize)
                .wrapping_mul(samplesperrow as usize)
                .wrapping_mul(SIZEOF::<JSAMPLE>()),
        ) as JSAMPROW;
        i = rowsperchunk;
        while i > 0 {
            *result.add(currow as usize) = workspace;
            currow += 1;
            workspace = workspace.add(samplesperrow as usize);
            i -= 1;
        }
    }

    result
}

/*
 * Creation of 2-D coefficient-block arrays.
 * This is essentially the same as the code for sample arrays, above.
 */

/// Allocate a 2-D coefficient-block array
unsafe extern "C" fn alloc_barray(
    cinfo: j_common_ptr,
    pool_id: c_int,
    blocksperrow: JDIMENSION,
    numrows: JDIMENSION,
) -> JBLOCKARRAY {
    let mem = (*cinfo).mem as my_mem_ptr;
    let result: JBLOCKARRAY;
    let mut workspace: JBLOCKROW;
    let mut rowsperchunk: JDIMENSION;
    let mut currow: JDIMENSION;
    let mut i: JDIMENSION;
    let ltemp: c_long;

    /* Calculate max # of rows allowed in one allocation chunk */
    ltemp = ((MAX_ALLOC_CHUNK as u64).wrapping_sub(SIZEOF::<large_pool_hdr>() as u64)
        / ((blocksperrow as c_long as u64).wrapping_mul(SIZEOF::<JBLOCK>() as u64))) as c_long;
    if ltemp <= 0 {
        ERREXIT!(cinfo, JERR_WIDTH_OVERFLOW);
    }
    if ltemp < numrows as c_long {
        rowsperchunk = ltemp as JDIMENSION;
    } else {
        rowsperchunk = numrows;
    }
    (*mem).last_rowsperchunk = rowsperchunk;

    /* Get space for row pointers (small object) */
    result = alloc_small(cinfo, pool_id, (numrows as usize).wrapping_mul(SIZEOF::<JBLOCKROW>())) as JBLOCKARRAY;

    /* Get the rows themselves (large objects) */
    currow = 0;
    while currow < numrows {
        rowsperchunk = MIN(rowsperchunk, numrows - currow);
        workspace = alloc_large(
            cinfo,
            pool_id,
            (rowsperchunk as usize)
                .wrapping_mul(blocksperrow as usize)
                .wrapping_mul(SIZEOF::<JBLOCK>()),
        ) as JBLOCKROW;
        i = rowsperchunk;
        while i > 0 {
            *result.add(currow as usize) = workspace;
            currow += 1;
            workspace = workspace.add(blocksperrow as usize);
            i -= 1;
        }
    }

    result
}

/*
 * About virtual array management:
 *
 * The above "normal" array routines are only used to allocate strip buffers
 * (as wide as the image, but just a few rows high).  Full-image-sized buffers
 * are handled as "virtual" arrays.  The array is still accessed a strip at a
 * time, but the memory manager must save the whole array for repeated
 * accesses.  The intended implementation is that there is a strip buffer in
 * memory (as high as is possible given the desired memory limit), plus a
 * backing file that holds the rest of the array.
 *
 * The request_virt_array routines are told the total size of the image and
 * the maximum number of rows that will be accessed at once.  The in-memory
 * buffer must be at least as large as the maxaccess value.
 *
 * The request routines create control blocks but not the in-memory buffers.
 * That is postponed until realize_virt_arrays is called.  At that time the
 * total amount of space needed is known (approximately, anyway), so free
 * memory can be divided up fairly.
 *
 * The access_virt_array routines are responsible for making a specific strip
 * area accessible (after reading or writing the backing file, if necessary).
 * Note that the access routines are told whether the caller intends to modify
 * the accessed strip; during a read-only pass this saves having to rewrite
 * data to disk.  The access routines are also responsible for pre-zeroing
 * any newly accessed rows, if pre-zeroing was requested.
 *
 * In current usage, the access requests are usually for nonoverlapping
 * strips; that is, successive access start_row numbers differ by exactly
 * num_rows = maxaccess.  This means we can get good performance with simple
 * buffer dump/reload logic, by making the in-memory buffer be a multiple
 * of the access height; then there will never be accesses across bufferload
 * boundaries.  The code will still work with overlapping access requests,
 * but it doesn't handle bufferload overlaps very efficiently.
 */

/// Request a virtual 2-D sample array
unsafe extern "C" fn request_virt_sarray(
    cinfo: j_common_ptr,
    pool_id: c_int,
    pre_zero: boolean,
    samplesperrow: JDIMENSION,
    numrows: JDIMENSION,
    maxaccess: JDIMENSION,
) -> jvirt_sarray_ptr {
    let mem = (*cinfo).mem as my_mem_ptr;
    let result: *mut jvirt_sarray_control_;

    /* Only IMAGE-lifetime virtual arrays are currently supported */
    if pool_id != JPOOL_IMAGE {
        ERREXIT1!(cinfo, JERR_BAD_POOL_ID, pool_id); /* safety check */
    }

    /* get control block */
    result = alloc_small(cinfo, pool_id, SIZEOF::<jvirt_sarray_control_>()) as *mut jvirt_sarray_control_;

    (*result).mem_buffer = std::ptr::null_mut(); /* marks array not yet realized */
    (*result).rows_in_array = numrows;
    (*result).samplesperrow = samplesperrow;
    (*result).maxaccess = maxaccess;
    (*result).pre_zero = pre_zero;
    (*result).b_s_open = FALSE; /* no associated backing-store object */
    (*result).next = (*mem).virt_sarray_list; /* add to list of virtual arrays */
    (*mem).virt_sarray_list = result;

    result as jvirt_sarray_ptr
}

/// Request a virtual 2-D coefficient-block array
unsafe extern "C" fn request_virt_barray(
    cinfo: j_common_ptr,
    pool_id: c_int,
    pre_zero: boolean,
    blocksperrow: JDIMENSION,
    numrows: JDIMENSION,
    maxaccess: JDIMENSION,
) -> jvirt_barray_ptr {
    let mem = (*cinfo).mem as my_mem_ptr;
    let result: *mut jvirt_barray_control_;

    /* Only IMAGE-lifetime virtual arrays are currently supported */
    if pool_id != JPOOL_IMAGE {
        ERREXIT1!(cinfo, JERR_BAD_POOL_ID, pool_id); /* safety check */
    }

    /* get control block */
    result = alloc_small(cinfo, pool_id, SIZEOF::<jvirt_barray_control_>()) as *mut jvirt_barray_control_;

    (*result).mem_buffer = std::ptr::null_mut(); /* marks array not yet realized */
    (*result).rows_in_array = numrows;
    (*result).blocksperrow = blocksperrow;
    (*result).maxaccess = maxaccess;
    (*result).pre_zero = pre_zero;
    (*result).b_s_open = FALSE; /* no associated backing-store object */
    (*result).next = (*mem).virt_barray_list; /* add to list of virtual arrays */
    (*mem).virt_barray_list = result;

    result as jvirt_barray_ptr
}

/// Allocate the in-memory buffers for any unrealized virtual arrays
unsafe extern "C" fn realize_virt_arrays(cinfo: j_common_ptr) {
    let mem = (*cinfo).mem as my_mem_ptr;
    let mut space_per_minheight: c_long;
    let mut maximum_space: c_long;
    let avail_mem: c_long;
    let mut minheights: c_long;
    let max_minheights: c_long;
    let mut sptr: *mut jvirt_sarray_control_;
    let mut bptr: *mut jvirt_barray_control_;

    /* Compute the minimum space needed (maxaccess rows in each buffer)
     * and the maximum space needed (full image height in each buffer).
     * These may be of use to the system-dependent jpeg_mem_available routine.
     */
    space_per_minheight = 0;
    maximum_space = 0;
    sptr = (*mem).virt_sarray_list;
    while !sptr.is_null() {
        if (*sptr).mem_buffer.is_null() {
            /* if not realized yet */
            space_per_minheight = space_per_minheight.wrapping_add(
                ((*sptr).maxaccess as c_long).wrapping_mul((*sptr).samplesperrow as c_long)
                    .wrapping_mul(SIZEOF::<JSAMPLE>() as c_long),
            );
            maximum_space = maximum_space.wrapping_add(
                ((*sptr).rows_in_array as c_long).wrapping_mul((*sptr).samplesperrow as c_long)
                    .wrapping_mul(SIZEOF::<JSAMPLE>() as c_long),
            );
        }
        sptr = (*sptr).next;
    }
    bptr = (*mem).virt_barray_list;
    while !bptr.is_null() {
        if (*bptr).mem_buffer.is_null() {
            /* if not realized yet */
            space_per_minheight = space_per_minheight.wrapping_add(
                ((*bptr).maxaccess as c_long).wrapping_mul((*bptr).blocksperrow as c_long)
                    .wrapping_mul(SIZEOF::<JBLOCK>() as c_long),
            );
            maximum_space = maximum_space.wrapping_add(
                ((*bptr).rows_in_array as c_long).wrapping_mul((*bptr).blocksperrow as c_long)
                    .wrapping_mul(SIZEOF::<JBLOCK>() as c_long),
            );
        }
        bptr = (*bptr).next;
    }

    if space_per_minheight <= 0 {
        return; /* no unrealized arrays, no work */
    }

    /* Determine amount of memory to actually use; this is system-dependent. */
    avail_mem = jpeg_mem_available(cinfo, space_per_minheight, maximum_space, (*mem).total_space_allocated);

    /* If the maximum space needed is available, make all the buffers full
     * height; otherwise parcel it out with the same number of minheights
     * in each buffer.
     */
    if avail_mem >= maximum_space {
        max_minheights = 1000000000;
    } else {
        let mut m = avail_mem / space_per_minheight;
        /* If there doesn't seem to be enough space, try to get the minimum
         * anyway.  This allows a "stub" implementation of jpeg_mem_available().
         */
        if m <= 0 {
            m = 1;
        }
        max_minheights = m;
    }

    /* Allocate the in-memory buffers and initialize backing store as needed. */

    sptr = (*mem).virt_sarray_list;
    while !sptr.is_null() {
        if (*sptr).mem_buffer.is_null() {
            /* if not realized yet */
            minheights = ((*sptr).rows_in_array as c_long - 1) / (*sptr).maxaccess as c_long + 1;
            if minheights <= max_minheights {
                /* This buffer fits in memory */
                (*sptr).rows_in_mem = (*sptr).rows_in_array;
            } else {
                /* It doesn't fit in memory, create backing store. */
                (*sptr).rows_in_mem = max_minheights.wrapping_mul((*sptr).maxaccess as c_long) as JDIMENSION;
                jpeg_open_backing_store(
                    cinfo,
                    &mut (*sptr).b_s_info,
                    ((*sptr).rows_in_array as c_long)
                        .wrapping_mul((*sptr).samplesperrow as c_long)
                        .wrapping_mul(SIZEOF::<JSAMPLE>() as c_long),
                );
                (*sptr).b_s_open = TRUE;
            }
            (*sptr).mem_buffer = alloc_sarray(cinfo, JPOOL_IMAGE, (*sptr).samplesperrow, (*sptr).rows_in_mem);
            (*sptr).rowsperchunk = (*mem).last_rowsperchunk;
            (*sptr).cur_start_row = 0;
            (*sptr).first_undef_row = 0;
            (*sptr).dirty = FALSE;
        }
        sptr = (*sptr).next;
    }

    bptr = (*mem).virt_barray_list;
    while !bptr.is_null() {
        if (*bptr).mem_buffer.is_null() {
            /* if not realized yet */
            minheights = ((*bptr).rows_in_array as c_long - 1) / (*bptr).maxaccess as c_long + 1;
            if minheights <= max_minheights {
                /* This buffer fits in memory */
                (*bptr).rows_in_mem = (*bptr).rows_in_array;
            } else {
                /* It doesn't fit in memory, create backing store. */
                (*bptr).rows_in_mem = max_minheights.wrapping_mul((*bptr).maxaccess as c_long) as JDIMENSION;
                jpeg_open_backing_store(
                    cinfo,
                    &mut (*bptr).b_s_info,
                    ((*bptr).rows_in_array as c_long)
                        .wrapping_mul((*bptr).blocksperrow as c_long)
                        .wrapping_mul(SIZEOF::<JBLOCK>() as c_long),
                );
                (*bptr).b_s_open = TRUE;
            }
            (*bptr).mem_buffer = alloc_barray(cinfo, JPOOL_IMAGE, (*bptr).blocksperrow, (*bptr).rows_in_mem);
            (*bptr).rowsperchunk = (*mem).last_rowsperchunk;
            (*bptr).cur_start_row = 0;
            (*bptr).first_undef_row = 0;
            (*bptr).dirty = FALSE;
        }
        bptr = (*bptr).next;
    }
}

/// Do backing store read or write of a virtual sample array
unsafe fn do_sarray_io(cinfo: j_common_ptr, ptr: *mut jvirt_sarray_control_, writing: boolean) {
    let bytesperrow: c_long;
    let mut file_offset: c_long;
    let mut byte_count: c_long;
    let mut rows: c_long;
    let mut thisrow: c_long;
    let mut i: c_long;

    bytesperrow = (*ptr).samplesperrow as c_long * SIZEOF::<JSAMPLE>() as c_long;
    file_offset = (*ptr).cur_start_row as c_long * bytesperrow;
    /* Loop to read or write each allocation chunk in mem_buffer */
    i = 0;
    while i < (*ptr).rows_in_mem as c_long {
        /* One chunk, but check for short chunk at end of buffer */
        rows = MIN((*ptr).rowsperchunk as c_long, (*ptr).rows_in_mem as c_long - i);
        /* Transfer no more than is currently defined */
        thisrow = (*ptr).cur_start_row as c_long + i;
        rows = MIN(rows, (*ptr).first_undef_row as c_long - thisrow);
        /* Transfer no more than fits in file */
        rows = MIN(rows, (*ptr).rows_in_array as c_long - thisrow);
        if rows <= 0 {
            /* this chunk might be past end of file! */
            break;
        }
        byte_count = rows * bytesperrow;
        if writing != 0 {
            ((*ptr).b_s_info.write_backing_store.unwrap())(
                cinfo,
                &mut (*ptr).b_s_info,
                *(*ptr).mem_buffer.offset(i as isize) as *mut c_void,
                file_offset,
                byte_count,
            );
        } else {
            ((*ptr).b_s_info.read_backing_store.unwrap())(
                cinfo,
                &mut (*ptr).b_s_info,
                *(*ptr).mem_buffer.offset(i as isize) as *mut c_void,
                file_offset,
                byte_count,
            );
        }
        file_offset += byte_count;
        i += (*ptr).rowsperchunk as c_long;
    }
}

/// Do backing store read or write of a virtual coefficient-block array
unsafe fn do_barray_io(cinfo: j_common_ptr, ptr: *mut jvirt_barray_control_, writing: boolean) {
    let bytesperrow: c_long;
    let mut file_offset: c_long;
    let mut byte_count: c_long;
    let mut rows: c_long;
    let mut thisrow: c_long;
    let mut i: c_long;

    bytesperrow = (*ptr).blocksperrow as c_long * SIZEOF::<JBLOCK>() as c_long;
    file_offset = (*ptr).cur_start_row as c_long * bytesperrow;
    /* Loop to read or write each allocation chunk in mem_buffer */
    i = 0;
    while i < (*ptr).rows_in_mem as c_long {
        /* One chunk, but check for short chunk at end of buffer */
        rows = MIN((*ptr).rowsperchunk as c_long, (*ptr).rows_in_mem as c_long - i);
        /* Transfer no more than is currently defined */
        thisrow = (*ptr).cur_start_row as c_long + i;
        rows = MIN(rows, (*ptr).first_undef_row as c_long - thisrow);
        /* Transfer no more than fits in file */
        rows = MIN(rows, (*ptr).rows_in_array as c_long - thisrow);
        if rows <= 0 {
            /* this chunk might be past end of file! */
            break;
        }
        byte_count = rows * bytesperrow;
        if writing != 0 {
            ((*ptr).b_s_info.write_backing_store.unwrap())(
                cinfo,
                &mut (*ptr).b_s_info,
                *(*ptr).mem_buffer.offset(i as isize) as *mut c_void,
                file_offset,
                byte_count,
            );
        } else {
            ((*ptr).b_s_info.read_backing_store.unwrap())(
                cinfo,
                &mut (*ptr).b_s_info,
                *(*ptr).mem_buffer.offset(i as isize) as *mut c_void,
                file_offset,
                byte_count,
            );
        }
        file_offset += byte_count;
        i += (*ptr).rowsperchunk as c_long;
    }
}

/// Access the part of a virtual sample array starting at start_row
/// and extending for num_rows rows.  writable is true if
/// caller intends to modify the accessed area.
unsafe extern "C" fn access_virt_sarray(
    cinfo: j_common_ptr,
    ptr_: jvirt_sarray_ptr,
    start_row: JDIMENSION,
    num_rows: JDIMENSION,
    writable: boolean,
) -> JSAMPARRAY {
    let ptr = ptr_ as *mut jvirt_sarray_control_;
    let mut end_row: JDIMENSION = start_row.wrapping_add(num_rows);
    let mut undef_row: JDIMENSION;

    /* debugging check */
    if end_row > (*ptr).rows_in_array || num_rows > (*ptr).maxaccess || (*ptr).mem_buffer.is_null() {
        ERREXIT!(cinfo, JERR_BAD_VIRTUAL_ACCESS);
    }

    /* Make the desired part of the virtual array accessible */
    if start_row < (*ptr).cur_start_row || end_row > (*ptr).cur_start_row.wrapping_add((*ptr).rows_in_mem) {
        if (*ptr).b_s_open == 0 {
            ERREXIT!(cinfo, JERR_VIRTUAL_BUG);
        }
        /* Flush old buffer contents if necessary */
        if (*ptr).dirty != 0 {
            do_sarray_io(cinfo, ptr, TRUE);
            (*ptr).dirty = FALSE;
        }
        /* Decide what part of virtual array to access.
         * Algorithm: if target address > current window, assume forward scan,
         * load starting at target address.  If target address < current window,
         * assume backward scan, load so that target area is top of window.
         * Note that when switching from forward write to forward read, will have
         * start_row = 0, so the limiting case applies and we load from 0 anyway.
         */
        if start_row > (*ptr).cur_start_row {
            (*ptr).cur_start_row = start_row;
        } else {
            /* use long arithmetic here to avoid overflow & unsigned problems */
            let mut ltemp: c_long;

            ltemp = end_row as c_long - (*ptr).rows_in_mem as c_long;
            if ltemp < 0 {
                ltemp = 0; /* don't fall off front end of file */
            }
            (*ptr).cur_start_row = ltemp as JDIMENSION;
        }
        /* Read in the selected part of the array.
         * During the initial write pass, we will do no actual read
         * because the selected part is all undefined.
         */
        do_sarray_io(cinfo, ptr, FALSE);
    }
    /* Ensure the accessed part of the array is defined; prezero if needed.
     * To improve locality of access, we only prezero the part of the array
     * that the caller is about to access, not the entire in-memory array.
     */
    if (*ptr).first_undef_row < end_row {
        if (*ptr).first_undef_row < start_row {
            if writable != 0 {
                /* writer skipped over a section of array */
                ERREXIT!(cinfo, JERR_BAD_VIRTUAL_ACCESS);
            }
            undef_row = start_row; /* but reader is allowed to read ahead */
        } else {
            undef_row = (*ptr).first_undef_row;
        }
        if writable != 0 {
            (*ptr).first_undef_row = end_row;
        }
        if (*ptr).pre_zero != 0 {
            let bytesperrow: usize = (*ptr).samplesperrow as usize * SIZEOF::<JSAMPLE>();
            undef_row = undef_row.wrapping_sub((*ptr).cur_start_row); /* make indexes relative to buffer */
            end_row = end_row.wrapping_sub((*ptr).cur_start_row);
            while undef_row < end_row {
                jzero_far(*(*ptr).mem_buffer.add(undef_row as usize) as *mut c_void, bytesperrow);
                undef_row += 1;
            }
        } else {
            if writable == 0 {
                /* reader looking at undefined data */
                ERREXIT!(cinfo, JERR_BAD_VIRTUAL_ACCESS);
            }
        }
    }
    /* Flag the buffer dirty if caller will write in it */
    if writable != 0 {
        (*ptr).dirty = TRUE;
    }
    /* Return address of proper part of the buffer */
    (*ptr).mem_buffer.add(start_row.wrapping_sub((*ptr).cur_start_row) as usize)
}

/// Access the part of a virtual block array starting at start_row
/// and extending for num_rows rows.  writable is true if
/// caller intends to modify the accessed area.
unsafe extern "C" fn access_virt_barray(
    cinfo: j_common_ptr,
    ptr_: jvirt_barray_ptr,
    start_row: JDIMENSION,
    num_rows: JDIMENSION,
    writable: boolean,
) -> JBLOCKARRAY {
    let ptr = ptr_ as *mut jvirt_barray_control_;
    let mut end_row: JDIMENSION = start_row.wrapping_add(num_rows);
    let mut undef_row: JDIMENSION;

    /* debugging check */
    if end_row > (*ptr).rows_in_array || num_rows > (*ptr).maxaccess || (*ptr).mem_buffer.is_null() {
        ERREXIT!(cinfo, JERR_BAD_VIRTUAL_ACCESS);
    }

    /* Make the desired part of the virtual array accessible */
    if start_row < (*ptr).cur_start_row || end_row > (*ptr).cur_start_row.wrapping_add((*ptr).rows_in_mem) {
        if (*ptr).b_s_open == 0 {
            ERREXIT!(cinfo, JERR_VIRTUAL_BUG);
        }
        /* Flush old buffer contents if necessary */
        if (*ptr).dirty != 0 {
            do_barray_io(cinfo, ptr, TRUE);
            (*ptr).dirty = FALSE;
        }
        /* Decide what part of virtual array to access. */
        if start_row > (*ptr).cur_start_row {
            (*ptr).cur_start_row = start_row;
        } else {
            /* use long arithmetic here to avoid overflow & unsigned problems */
            let mut ltemp: c_long;

            ltemp = end_row as c_long - (*ptr).rows_in_mem as c_long;
            if ltemp < 0 {
                ltemp = 0; /* don't fall off front end of file */
            }
            (*ptr).cur_start_row = ltemp as JDIMENSION;
        }
        /* Read in the selected part of the array. */
        do_barray_io(cinfo, ptr, FALSE);
    }
    /* Ensure the accessed part of the array is defined; prezero if needed. */
    if (*ptr).first_undef_row < end_row {
        if (*ptr).first_undef_row < start_row {
            if writable != 0 {
                /* writer skipped over a section of array */
                ERREXIT!(cinfo, JERR_BAD_VIRTUAL_ACCESS);
            }
            undef_row = start_row; /* but reader is allowed to read ahead */
        } else {
            undef_row = (*ptr).first_undef_row;
        }
        if writable != 0 {
            (*ptr).first_undef_row = end_row;
        }
        if (*ptr).pre_zero != 0 {
            let bytesperrow: usize = (*ptr).blocksperrow as usize * SIZEOF::<JBLOCK>();
            undef_row = undef_row.wrapping_sub((*ptr).cur_start_row); /* make indexes relative to buffer */
            end_row = end_row.wrapping_sub((*ptr).cur_start_row);
            while undef_row < end_row {
                jzero_far(*(*ptr).mem_buffer.add(undef_row as usize) as *mut c_void, bytesperrow);
                undef_row += 1;
            }
        } else {
            if writable == 0 {
                /* reader looking at undefined data */
                ERREXIT!(cinfo, JERR_BAD_VIRTUAL_ACCESS);
            }
        }
    }
    /* Flag the buffer dirty if caller will write in it */
    if writable != 0 {
        (*ptr).dirty = TRUE;
    }
    /* Return address of proper part of the buffer */
    (*ptr).mem_buffer.add(start_row.wrapping_sub((*ptr).cur_start_row) as usize)
}

/// Release all objects belonging to a specified pool.
unsafe extern "C" fn free_pool(cinfo: j_common_ptr, pool_id: c_int) {
    let mem = (*cinfo).mem as my_mem_ptr;
    let mut shdr_ptr: small_pool_ptr;
    let mut lhdr_ptr: large_pool_ptr;
    let mut space_freed: usize;

    if pool_id < 0 || pool_id >= JPOOL_NUMPOOLS {
        ERREXIT1!(cinfo, JERR_BAD_POOL_ID, pool_id); /* safety check */
    }

    /* If freeing IMAGE pool, close any virtual arrays first */
    if pool_id == JPOOL_IMAGE {
        let mut sptr: *mut jvirt_sarray_control_;
        let mut bptr: *mut jvirt_barray_control_;

        sptr = (*mem).virt_sarray_list;
        while !sptr.is_null() {
            if (*sptr).b_s_open != 0 {
                /* there may be no backing store */
                (*sptr).b_s_open = FALSE; /* prevent recursive close if error */
                ((*sptr).b_s_info.close_backing_store.unwrap())(cinfo, &mut (*sptr).b_s_info);
            }
            sptr = (*sptr).next;
        }
        (*mem).virt_sarray_list = std::ptr::null_mut();
        bptr = (*mem).virt_barray_list;
        while !bptr.is_null() {
            if (*bptr).b_s_open != 0 {
                /* there may be no backing store */
                (*bptr).b_s_open = FALSE; /* prevent recursive close if error */
                ((*bptr).b_s_info.close_backing_store.unwrap())(cinfo, &mut (*bptr).b_s_info);
            }
            bptr = (*bptr).next;
        }
        (*mem).virt_barray_list = std::ptr::null_mut();
    }

    /* Release large objects */
    lhdr_ptr = (*mem).large_list[pool_id as usize];
    (*mem).large_list[pool_id as usize] = std::ptr::null_mut();

    while !lhdr_ptr.is_null() {
        let next_lhdr_ptr: large_pool_ptr = (*lhdr_ptr).hdr.next;
        space_freed = (*lhdr_ptr)
            .hdr
            .bytes_used
            .wrapping_add((*lhdr_ptr).hdr.bytes_left)
            .wrapping_add(SIZEOF::<large_pool_hdr>());
        jpeg_free_large(cinfo, lhdr_ptr as *mut c_void, space_freed);
        (*mem).total_space_allocated = ((*mem).total_space_allocated as usize).wrapping_sub(space_freed) as c_long;
        lhdr_ptr = next_lhdr_ptr;
    }

    /* Release small objects */
    shdr_ptr = (*mem).small_list[pool_id as usize];
    (*mem).small_list[pool_id as usize] = std::ptr::null_mut();

    while !shdr_ptr.is_null() {
        let next_shdr_ptr: small_pool_ptr = (*shdr_ptr).hdr.next;
        space_freed = (*shdr_ptr)
            .hdr
            .bytes_used
            .wrapping_add((*shdr_ptr).hdr.bytes_left)
            .wrapping_add(SIZEOF::<small_pool_hdr>());
        jpeg_free_small(cinfo, shdr_ptr as *mut c_void, space_freed);
        (*mem).total_space_allocated = ((*mem).total_space_allocated as usize).wrapping_sub(space_freed) as c_long;
        shdr_ptr = next_shdr_ptr;
    }
}

/// Close up shop entirely.
/// Note that this cannot be called unless cinfo->mem is non-NULL.
unsafe extern "C" fn self_destruct(cinfo: j_common_ptr) {
    let mut pool: c_int;

    /* Close all backing store, release all memory.
     * Releasing pools in reverse order might help avoid fragmentation
     * with some (brain-damaged) malloc libraries.
     */
    pool = JPOOL_NUMPOOLS - 1;
    while pool >= JPOOL_PERMANENT {
        free_pool(cinfo, pool);
        pool -= 1;
    }

    /* Release the memory manager control block too. */
    jpeg_free_small(cinfo, (*cinfo).mem as *mut c_void, SIZEOF::<my_memory_mgr>());
    (*cinfo).mem = std::ptr::null_mut(); /* ensures I will be called only once */

    jpeg_mem_term(cinfo); /* system-dependent cleanup */
}

/// Memory manager initialization.
/// When this is called, only the error manager pointer is valid in cinfo!
#[no_mangle]
pub unsafe extern "C" fn jinit_memory_mgr(cinfo: j_common_ptr) {
    let mem: my_mem_ptr;
    let mut max_to_use: c_long;
    let mut pool: c_int;
    let test_mac: usize;

    (*cinfo).mem = std::ptr::null_mut(); /* for safety if init fails */

    /* Check for configuration errors.
     * SIZEOF(ALIGN_TYPE) should be a power of 2; otherwise, it probably
     * doesn't reflect any real hardware alignment requirement.
     * The test is a little tricky: for X>0, X and X-1 have no one-bits
     * in common if and only if X is a power of 2, ie has only one one-bit.
     * Some compilers may give an "unreachable code" warning here; ignore it.
     */
    if (SIZEOF::<ALIGN_TYPE>() & (SIZEOF::<ALIGN_TYPE>() - 1)) != 0 {
        ERREXIT!(cinfo, JERR_BAD_ALIGN_TYPE);
    }
    /* MAX_ALLOC_CHUNK must be representable as type size_t, and must be
     * a multiple of SIZEOF(ALIGN_TYPE).
     * Again, an "unreachable code" warning may be ignored here.
     * But a "constant too large" warning means you need to fix MAX_ALLOC_CHUNK.
     */
    test_mac = MAX_ALLOC_CHUNK as usize;
    if test_mac as c_long != MAX_ALLOC_CHUNK || (MAX_ALLOC_CHUNK as usize % SIZEOF::<ALIGN_TYPE>()) != 0 {
        ERREXIT!(cinfo, JERR_BAD_ALLOC_CHUNK);
    }

    max_to_use = jpeg_mem_init(cinfo); /* system-dependent initialization */

    /* Attempt to allocate memory manager's control block */
    mem = jpeg_get_small(cinfo, SIZEOF::<my_memory_mgr>()) as my_mem_ptr;

    if mem.is_null() {
        jpeg_mem_term(cinfo); /* system-dependent cleanup */
        ERREXIT1!(cinfo, JERR_OUT_OF_MEMORY, 0);
    }

    /* OK, fill in the method pointers */
    (*mem).pub_.alloc_small = Some(alloc_small);
    (*mem).pub_.alloc_large = Some(alloc_large);
    (*mem).pub_.alloc_sarray = Some(alloc_sarray);
    (*mem).pub_.alloc_barray = Some(alloc_barray);
    (*mem).pub_.request_virt_sarray = Some(request_virt_sarray);
    (*mem).pub_.request_virt_barray = Some(request_virt_barray);
    (*mem).pub_.realize_virt_arrays = Some(realize_virt_arrays);
    (*mem).pub_.access_virt_sarray = Some(access_virt_sarray);
    (*mem).pub_.access_virt_barray = Some(access_virt_barray);
    (*mem).pub_.free_pool = Some(free_pool);
    (*mem).pub_.self_destruct = Some(self_destruct);

    /* Initialize working state */
    (*mem).pub_.max_memory_to_use = max_to_use;

    pool = JPOOL_NUMPOOLS - 1;
    while pool >= JPOOL_PERMANENT {
        (*mem).small_list[pool as usize] = std::ptr::null_mut();
        (*mem).large_list[pool as usize] = std::ptr::null_mut();
        pool -= 1;
    }
    (*mem).virt_sarray_list = std::ptr::null_mut();
    (*mem).virt_barray_list = std::ptr::null_mut();

    (*mem).total_space_allocated = SIZEOF::<my_memory_mgr>() as c_long;

    /* Declare ourselves open for business */
    (*cinfo).mem = &mut (*mem).pub_;

    /* Check for an environment variable JPEGMEM; if found, override the
     * default max_memory_to_use setting.
     * Note that the surrounding application may again override this value.
     * If your system doesn't support getenv(), define NO_GETENV to disable
     * this feature.
     */
    {
        let memenv: *mut c_char;

        memenv = libc::getenv(c"JPEGMEM".as_ptr());
        if !memenv.is_null() {
            let mut ch: c_char = b'x' as c_char;

            if libc::sscanf(memenv, c"%ld%c".as_ptr(), &mut max_to_use as *mut c_long, &mut ch as *mut c_char) > 0 {
                if ch == b'm' as c_char || ch == b'M' as c_char {
                    max_to_use = max_to_use.wrapping_mul(1000);
                }
                (*mem).pub_.max_memory_to_use = max_to_use.wrapping_mul(1000);
            }
        }
    }
}
