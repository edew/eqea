//! jchuff.c (and jchuff.h): Huffman entropy encoding routines.
//!
//! Copyright (C) 1991-1995, Thomas G. Lane. This file is part of the
//! Independent JPEG Group's software; see README.IJG.
//!
//! Much of the complexity here has to do with supporting output suspension.
//! If the data destination module demands suspension, we want to be able to
//! back up to the start of the current MCU. To do this, we copy state
//! variables into local working storage, and update them back to the
//! permanent JPEG objects only upon successful completion of an MCU.
//!
//! jchuff.h's c_derived_tbl and jpeg_make_c_derived_tbl are here too. The
//! C's statistics gathering for optimized tables (encode_mcu_gather,
//! htest_one_block, jpeg_gen_optimal_table) is not: SaveJPG does not
//! optimize, and jcmaster refuses it.
//!
//! Found in the C:
//! - jpeg_make_c_derived_tbl writes huffsize[257] without a bound: a table
//!   whose bits[] add up to more than 256 (only an application's own
//!   table can; the standard, optimal and decoded ones cannot) writes past
//!   the array. The port indexes the array, so it stops (a panic, which
//!   aborts in an extern "C" fn) at the first write past the end.
//! - encode_one_block indexes ehufco[256]/ehufsi[256] with (r << 4) + nbits,
//!   which is 256 when r is 15 and a coefficient is -32768 (nbits 16; only
//!   coefficients that come from outside, as jctrans's, can be). The port
//!   stops there as above.

use std::ffi::{c_char, c_int, c_long, c_uint, c_void};

use crate::jutils::jpeg_natural_order;
use crate::*;

/* Derived data constructed for each Huffman table */

#[repr(C)]
#[derive(Copy, Clone)]
pub struct c_derived_tbl {
    pub ehufco: [c_uint; 256], /* code for each symbol */
    pub ehufsi: [c_char; 256], /* length of code for each symbol */
    /* If no code has been allocated for a symbol S, ehufsi[S] contains 0 */
}

/// Expanded entropy encoder object for Huffman encoding.
///
/// The savable_state subrecord contains fields that change within an MCU,
/// but must not be updated permanently until we complete the MCU.
#[repr(C)]
#[derive(Copy, Clone)]
struct savable_state {
    put_buffer: INT32,                           /* current bit-accumulation buffer */
    put_bits: c_int,                             /* # of bits now in it */
    last_dc_val: [c_int; MAX_COMPS_IN_SCAN as usize], /* last DC coef for each component */
}

/* This macro is to work around compilers with missing or broken
 * structure assignment.  You'll need to fix this code if you have
 * such a compiler and you change MAX_COMPS_IN_SCAN.
 */
// ASSIGN_STATE(dest,src) is ((dest) = (src)): savable_state is Copy.

#[repr(C)]
struct huff_entropy_encoder {
    pub_: jpeg_entropy_encoder, /* public fields */

    saved: savable_state, /* Bit buffer & DC state at start of MCU */

    /* These fields are NOT loaded into local working state. */
    restarts_to_go: c_uint, /* MCUs left in this restart interval */
    next_restart_num: c_int, /* next restart number to write (0-7) */

    /* Pointers to derived tables (these workspaces have image lifespan) */
    dc_derived_tbls: [*mut c_derived_tbl; NUM_HUFF_TBLS as usize],
    ac_derived_tbls: [*mut c_derived_tbl; NUM_HUFF_TBLS as usize],

    /* ENTROPY_OPT_SUPPORTED */
    /* Statistics tables for optimization */
    dc_count_ptrs: [*mut c_long; NUM_HUFF_TBLS as usize],
    ac_count_ptrs: [*mut c_long; NUM_HUFF_TBLS as usize],
}

type huff_entropy_ptr = *mut huff_entropy_encoder;

/* Working state while writing an MCU.
 * This struct contains all the fields that are needed by subroutines.
 */
#[repr(C)]
struct working_state {
    next_output_byte: *mut JOCTET, /* => next byte to write in buffer */
    free_in_buffer: usize,         /* # of byte spaces remaining in buffer */
    cur: savable_state,            /* Current bit buffer & DC state */
    cinfo: j_compress_ptr,         /* dump_buffer needs access to this */
}

/// Initialize for a Huffman-compressed scan (gather_statistics, for
/// optimized tables, is not compiled in).
unsafe extern "C" fn start_pass_huff(cinfo: j_compress_ptr, gather_statistics: boolean) {
    let entropy = (*cinfo).entropy as huff_entropy_ptr;
    let mut ci: c_int;
    let mut dctbl: c_int;
    let mut actbl: c_int;
    let mut compptr: *mut jpeg_component_info;

    if gather_statistics != 0 {
        ERREXIT!(cinfo, JERR_NOT_COMPILED);
    }
    (*entropy).pub_.encode_mcu = Some(encode_mcu_huff);
    (*entropy).pub_.finish_pass = Some(finish_pass_huff);

    ci = 0;
    while ci < (*cinfo).comps_in_scan {
        compptr = (*cinfo).cur_comp_info[ci as usize];
        dctbl = (*compptr).dc_tbl_no;
        actbl = (*compptr).ac_tbl_no;
        /* Make sure requested tables are present */
        if dctbl < 0 || dctbl >= NUM_HUFF_TBLS || (*cinfo).dc_huff_tbl_ptrs[dctbl as usize].is_null() {
            ERREXIT1!(cinfo, JERR_NO_HUFF_TABLE, dctbl);
        }
        if actbl < 0 || actbl >= NUM_HUFF_TBLS || (*cinfo).ac_huff_tbl_ptrs[actbl as usize].is_null() {
            ERREXIT1!(cinfo, JERR_NO_HUFF_TABLE, actbl);
        }
        /* Compute derived values for Huffman tables */
        /* We may do this more than once for a table, but it's not expensive */
        jpeg_make_c_derived_tbl(
            cinfo,
            (*cinfo).dc_huff_tbl_ptrs[dctbl as usize],
            &mut (*entropy).dc_derived_tbls[dctbl as usize],
        );
        jpeg_make_c_derived_tbl(
            cinfo,
            (*cinfo).ac_huff_tbl_ptrs[actbl as usize],
            &mut (*entropy).ac_derived_tbls[actbl as usize],
        );
        /* Initialize DC predictions to 0 */
        (*entropy).saved.last_dc_val[ci as usize] = 0;
        ci += 1;
    }

    /* Initialize bit buffer to empty */
    (*entropy).saved.put_buffer = 0;
    (*entropy).saved.put_bits = 0;

    /* Initialize restart stuff */
    (*entropy).restarts_to_go = (*cinfo).restart_interval;
    (*entropy).next_restart_num = 0;
}

/// Compute the derived values for a Huffman table.
/// Note this is also used by jcphuff.c.
pub unsafe extern "C" fn jpeg_make_c_derived_tbl(
    cinfo: j_compress_ptr,
    htbl: *mut JHUFF_TBL,
    pdtbl: *mut *mut c_derived_tbl,
) {
    let dtbl: *mut c_derived_tbl;
    let mut p: c_int;
    let mut i: c_int;
    let mut l: c_int;
    let lastp: c_int;
    let mut si: c_int;
    let mut huffsize: [c_char; 257] = [0; 257];
    let mut huffcode: [c_uint; 257] = [0; 257];
    let mut code: c_uint;

    /* Allocate a workspace if we haven't already done so. */
    if (*pdtbl).is_null() {
        *pdtbl = ((*(*cinfo).mem).alloc_small.unwrap())(
            cinfo as j_common_ptr,
            JPOOL_IMAGE,
            SIZEOF::<c_derived_tbl>(),
        ) as *mut c_derived_tbl;
    }
    dtbl = *pdtbl;

    /* Figure C.1: make table of Huffman code length for each symbol */
    /* Note that this is in code-length order. */

    p = 0;
    l = 1;
    while l <= 16 {
        i = 1;
        while i <= (*htbl).bits[l as usize] as c_int {
            huffsize[p as usize] = l as c_char;
            p += 1;
            i += 1;
        }
        l += 1;
    }
    huffsize[p as usize] = 0;
    lastp = p;

    /* Figure C.2: generate the codes themselves */
    /* Note that this is in code-length order. */

    code = 0;
    si = huffsize[0] as c_int;
    p = 0;
    while huffsize[p as usize] != 0 {
        while huffsize[p as usize] as c_int == si {
            huffcode[p as usize] = code;
            p += 1;
            code = code.wrapping_add(1);
        }
        code <<= 1;
        si += 1;
    }

    /* Figure C.3: generate encoding tables */
    /* These are code and size indexed by symbol value */

    /* Set any codeless symbols to have code length 0;
     * this allows emit_bits to detect any attempt to emit such symbols.
     */
    MEMZERO((*dtbl).ehufsi.as_mut_ptr() as *mut c_void, SIZEOF::<[c_char; 256]>());

    p = 0;
    while p < lastp {
        (*dtbl).ehufco[(*htbl).huffval[p as usize] as usize] = huffcode[p as usize];
        (*dtbl).ehufsi[(*htbl).huffval[p as usize] as usize] = huffsize[p as usize];
        p += 1;
    }
}

/* Outputting bytes to the file */

/* Emit a byte, taking 'action' if must suspend. */
macro_rules! emit_byte {
    ($state:expr, $val:expr, $action:expr) => {{
        *(*$state).next_output_byte = ($val) as JOCTET;
        (*$state).next_output_byte = (*$state).next_output_byte.add(1);
        (*$state).free_in_buffer -= 1;
        if (*$state).free_in_buffer == 0 {
            if dump_buffer($state) == 0 {
                $action;
            }
        }
    }};
}

/// Empty the output buffer; return TRUE if successful, FALSE if must suspend
unsafe fn dump_buffer(state: *mut working_state) -> boolean {
    let dest: *mut jpeg_destination_mgr = (*(*state).cinfo).dest;

    if ((*dest).empty_output_buffer.unwrap())((*state).cinfo) == 0 {
        return FALSE;
    }
    /* After a successful buffer dump, must reset buffer pointers */
    (*state).next_output_byte = (*dest).next_output_byte;
    (*state).free_in_buffer = (*dest).free_in_buffer;
    TRUE
}

/* Outputting bits to the file */

/* Only the right 24 bits of put_buffer are used; the valid bits are
 * left-justified in this part.  At most 16 bits can be passed to emit_bits
 * in one call, and we never retain more than 7 bits in put_buffer
 * between calls, so 24 bits are sufficient.
 */

/// Emit some bits; return TRUE if successful, FALSE if must suspend
#[inline]
unsafe fn emit_bits(state: *mut working_state, code: c_uint, size: c_int) -> boolean {
    /* This routine is heavily used, so it's worth coding tightly. */
    let mut put_buffer: INT32 = code as INT32;
    let mut put_bits: c_int = (*state).cur.put_bits;

    /* if size is 0, caller used an invalid Huffman table entry */
    if size == 0 {
        ERREXIT!((*state).cinfo, JERR_HUFF_MISSING_CODE);
    }

    put_buffer &= ((1 as INT32) << size) - 1; /* mask off any extra bits in code */

    put_bits += size; /* new number of bits in buffer */

    put_buffer <<= 24 - put_bits; /* align incoming bits */

    put_buffer |= (*state).cur.put_buffer; /* and merge with old buffer contents */

    while put_bits >= 8 {
        let c: c_int = ((put_buffer >> 16) & 0xFF) as c_int;

        emit_byte!(state, c, return FALSE);
        if c == 0xFF {
            /* need to stuff a zero byte? */
            emit_byte!(state, 0, return FALSE);
        }
        put_buffer <<= 8;
        put_bits -= 8;
    }

    (*state).cur.put_buffer = put_buffer; /* update state variables */
    (*state).cur.put_bits = put_bits;

    TRUE
}

unsafe fn flush_bits(state: *mut working_state) -> boolean {
    if emit_bits(state, 0x7F, 7) == 0 {
        /* fill any partial byte with ones */
        return FALSE;
    }
    (*state).cur.put_buffer = 0; /* and reset bit-buffer to empty */
    (*state).cur.put_bits = 0;
    TRUE
}

/// Encode a single block's worth of coefficients
unsafe fn encode_one_block(
    state: *mut working_state,
    block: JCOEFPTR,
    last_dc_val: c_int,
    dctbl: *mut c_derived_tbl,
    actbl: *mut c_derived_tbl,
) -> boolean {
    let mut temp: c_int;
    let mut temp2: c_int;
    let mut nbits: c_int;
    let mut k: c_int;
    let mut r: c_int;
    let mut i: c_int;

    /* Encode the DC coefficient difference per section F.1.2.1 */

    temp2 = *block.offset(0) as c_int - last_dc_val;
    temp = temp2;

    if temp < 0 {
        temp = -temp; /* temp is abs value of input */
        /* For a negative input, want temp2 = bitwise complement of abs(input) */
        /* This code assumes we are on a two's complement machine */
        temp2 -= 1;
    }

    /* Find the number of bits needed for the magnitude of the coefficient */
    nbits = 0;
    while temp != 0 {
        nbits += 1;
        temp >>= 1;
    }

    /* Emit the Huffman-coded symbol for the number of bits */
    if emit_bits(
        state,
        (*dctbl).ehufco[nbits as usize],
        (*dctbl).ehufsi[nbits as usize] as c_int,
    ) == 0
    {
        return FALSE;
    }

    /* Emit that number of bits of the value, if positive, */
    /* or the complement of its magnitude, if negative. */
    if nbits != 0 {
        /* emit_bits rejects calls with size 0 */
        if emit_bits(state, temp2 as c_uint, nbits) == 0 {
            return FALSE;
        }
    }

    /* Encode the AC coefficients per section F.1.2.2 */

    r = 0; /* r = run length of zeros */

    k = 1;
    while k < DCTSIZE2 {
        temp = *block.offset(jpeg_natural_order[k as usize] as isize) as c_int;
        if temp == 0 {
            r += 1;
        } else {
            /* if run length > 15, must emit special run-length-16 codes (0xF0) */
            while r > 15 {
                if emit_bits(state, (*actbl).ehufco[0xF0], (*actbl).ehufsi[0xF0] as c_int) == 0 {
                    return FALSE;
                }
                r -= 16;
            }

            temp2 = temp;
            if temp < 0 {
                temp = -temp; /* temp is abs value of input */
                /* This code assumes we are on a two's complement machine */
                temp2 -= 1;
            }

            /* Find the number of bits needed for the magnitude of the coefficient */
            nbits = 1; /* there must be at least one 1 bit */
            loop {
                temp >>= 1;
                if temp == 0 {
                    break;
                }
                nbits += 1;
            }

            /* Emit Huffman symbol for run length / number of bits */
            i = (r << 4) + nbits;
            if emit_bits(state, (*actbl).ehufco[i as usize], (*actbl).ehufsi[i as usize] as c_int) == 0 {
                return FALSE;
            }

            /* Emit that number of bits of the value, if positive, */
            /* or the complement of its magnitude, if negative. */
            if emit_bits(state, temp2 as c_uint, nbits) == 0 {
                return FALSE;
            }

            r = 0;
        }
        k += 1;
    }

    /* If the last coef(s) were zero, emit an end-of-block code */
    if r > 0 {
        if emit_bits(state, (*actbl).ehufco[0], (*actbl).ehufsi[0] as c_int) == 0 {
            return FALSE;
        }
    }

    TRUE
}

/// Emit a restart marker & resynchronize predictions.
unsafe fn emit_restart(state: *mut working_state, restart_num: c_int) -> boolean {
    let mut ci: c_int;

    if flush_bits(state) == 0 {
        return FALSE;
    }

    emit_byte!(state, 0xFF, return FALSE);
    emit_byte!(state, JPEG_RST0 + restart_num, return FALSE);

    /* Re-initialize DC predictions to 0 */
    ci = 0;
    while ci < (*(*state).cinfo).comps_in_scan {
        (*state).cur.last_dc_val[ci as usize] = 0;
        ci += 1;
    }

    /* The restart counter is not updated until we successfully write the MCU. */

    TRUE
}

/// Encode and output one MCU's worth of Huffman-compressed coefficients.
unsafe extern "C" fn encode_mcu_huff(cinfo: j_compress_ptr, MCU_data: *mut JBLOCKROW) -> boolean {
    let entropy = (*cinfo).entropy as huff_entropy_ptr;
    let mut state: working_state;
    let mut blkn: c_int;
    let mut ci: c_int;
    let mut compptr: *mut jpeg_component_info;

    /* Load up working state */
    state = working_state {
        next_output_byte: (*(*cinfo).dest).next_output_byte,
        free_in_buffer: (*(*cinfo).dest).free_in_buffer,
        cur: (*entropy).saved, /* ASSIGN_STATE(state.cur, entropy->saved) */
        cinfo,
    };

    /* Emit restart marker if needed */
    if (*cinfo).restart_interval != 0 {
        if (*entropy).restarts_to_go == 0 {
            if emit_restart(&mut state, (*entropy).next_restart_num) == 0 {
                return FALSE;
            }
        }
    }

    /* Encode the MCU data blocks */
    blkn = 0;
    while blkn < (*cinfo).blocks_in_MCU {
        ci = (*cinfo).MCU_membership[blkn as usize];
        compptr = (*cinfo).cur_comp_info[ci as usize];
        if encode_one_block(
            &mut state,
            (*MCU_data.offset(blkn as isize)) as JCOEFPTR,
            state.cur.last_dc_val[ci as usize],
            (*entropy).dc_derived_tbls[(*compptr).dc_tbl_no as usize],
            (*entropy).ac_derived_tbls[(*compptr).ac_tbl_no as usize],
        ) == 0
        {
            return FALSE;
        }
        /* Update last_dc_val */
        state.cur.last_dc_val[ci as usize] = (*(*MCU_data.offset(blkn as isize)))[0] as c_int;
        blkn += 1;
    }

    /* Completed MCU, so update state */
    (*(*cinfo).dest).next_output_byte = state.next_output_byte;
    (*(*cinfo).dest).free_in_buffer = state.free_in_buffer;
    (*entropy).saved = state.cur; /* ASSIGN_STATE(entropy->saved, state.cur) */

    /* Update restart-interval state too */
    if (*cinfo).restart_interval != 0 {
        if (*entropy).restarts_to_go == 0 {
            (*entropy).restarts_to_go = (*cinfo).restart_interval;
            (*entropy).next_restart_num += 1;
            (*entropy).next_restart_num &= 7;
        }
        (*entropy).restarts_to_go = (*entropy).restarts_to_go.wrapping_sub(1);
    }

    TRUE
}

/// Finish up at the end of a Huffman-compressed scan.
unsafe extern "C" fn finish_pass_huff(cinfo: j_compress_ptr) {
    let entropy = (*cinfo).entropy as huff_entropy_ptr;
    let mut state: working_state;

    /* Load up working state ... flush_bits needs it */
    state = working_state {
        next_output_byte: (*(*cinfo).dest).next_output_byte,
        free_in_buffer: (*(*cinfo).dest).free_in_buffer,
        cur: (*entropy).saved,
        cinfo,
    };

    /* Flush out the last data */
    if flush_bits(&mut state) == 0 {
        ERREXIT!(cinfo, JERR_CANT_SUSPEND);
    }

    /* Update state */
    (*(*cinfo).dest).next_output_byte = state.next_output_byte;
    (*(*cinfo).dest).free_in_buffer = state.free_in_buffer;
    (*entropy).saved = state.cur;
}

/*
 * Huffman coding optimization.
 *
 * This actually is optimization, in the sense that we find the best possible
 * Huffman table(s) for the given data.  We first scan the supplied data and
 * count the number of uses of each symbol that is to be Huffman-coded.
 * (This process must agree with the code above.)  Then we build an
 * optimal Huffman coding tree for the observed counts.
 *
 * The JPEG standard requires Huffman codes to be no more than 16 bits long.
 * If some symbols have a very small but nonzero probability, the Huffman tree
 * must be adjusted to meet the code length restriction.  We currently use
 * the adjustment method suggested in the JPEG spec.  This method is *not*
 * optimal; it may not choose the best possible limited-length code.  But
 * since the symbols involved are infrequently used, it's not clear that
 * going to extra trouble is worthwhile.
 */

/* ENTROPY_OPT_SUPPORTED */

/// Module initialization routine for Huffman entropy encoding.
pub unsafe extern "C" fn jinit_huff_encoder(cinfo: j_compress_ptr) {
    let entropy: huff_entropy_ptr;
    let mut i: c_int;

    entropy = ((*(*cinfo).mem).alloc_small.unwrap())(
        cinfo as j_common_ptr,
        JPOOL_IMAGE,
        SIZEOF::<huff_entropy_encoder>(),
    ) as huff_entropy_ptr;
    (*cinfo).entropy = entropy as *mut jpeg_entropy_encoder;
    (*entropy).pub_.start_pass = Some(start_pass_huff);

    /* Mark tables unallocated */
    i = 0;
    while i < NUM_HUFF_TBLS {
        (*entropy).ac_derived_tbls[i as usize] = std::ptr::null_mut();
        (*entropy).dc_derived_tbls[i as usize] = std::ptr::null_mut();
        (*entropy).ac_count_ptrs[i as usize] = std::ptr::null_mut();
        (*entropy).dc_count_ptrs[i as usize] = std::ptr::null_mut();
        i += 1;
    }
}
