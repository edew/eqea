//! jmemmgr.c: the JPEG system-independent memory management routines:
//! small and large objects in pools freed all at once, and sample and
//! coefficient-block arrays. The C's virtual arrays (and their backing
//! store) are not here: only the multi-pass modes, which SaveJPG does not
//! use, request them. The manager object keeps the C's size (its virtual
//! array lists stay, empty), so the allocations are the C's.
//!
//! Copyright (C) 1991-1995, Thomas G. Lane. This file is part of the
//! Independent JPEG Group's software; see README.IJG.
//!
//! The pool headers are unions with a double (ALIGN_TYPE), 24 bytes here,
//! and every object is rounded up to a multiple of 8, as in the C.

use std::ffi::{c_char, c_int, c_long, c_void};

use crate::jmemnobs::*;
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

    /* The C's virtual array lists: always empty here (no virtual arrays),
     * kept so the object has the C's size */
    virt_sarray_list: *mut c_void,
    virt_barray_list: *mut c_void,

    /* This counts total space obtained from jpeg_get_small/large */
    total_space_allocated: c_long,

    /* alloc_sarray and alloc_barray set this value for use by virtual
     * array routines.
     */
    last_rowsperchunk: JDIMENSION, /* from most recent alloc_sarray/barray */
}

type my_mem_ptr = *mut my_memory_mgr;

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

/// Release all objects belonging to a specified pool.
unsafe extern "C" fn free_pool(cinfo: j_common_ptr, pool_id: c_int) {
    let mem = (*cinfo).mem as my_mem_ptr;
    let mut shdr_ptr: small_pool_ptr;
    let mut lhdr_ptr: large_pool_ptr;
    let mut space_freed: usize;

    if pool_id < 0 || pool_id >= JPOOL_NUMPOOLS {
        ERREXIT1!(cinfo, JERR_BAD_POOL_ID, pool_id); /* safety check */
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
    if test_mac as c_long != MAX_ALLOC_CHUNK || !(MAX_ALLOC_CHUNK as usize).is_multiple_of(SIZEOF::<ALIGN_TYPE>()) {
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
    (*mem).pub_.request_virt_sarray = None; /* no virtual arrays */
    (*mem).pub_.request_virt_barray = None; /* no virtual arrays */
    (*mem).pub_.realize_virt_arrays = None; /* no virtual arrays */
    (*mem).pub_.access_virt_sarray = None; /* no virtual arrays */
    (*mem).pub_.access_virt_barray = None; /* no virtual arrays */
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
