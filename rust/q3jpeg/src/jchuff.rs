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
//! jchuff.h's c_derived_tbl, jpeg_make_c_derived_tbl and
//! jpeg_gen_optimal_table are here too (jcphuff uses them).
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
//!   stops there as above. htest_one_block's ac_counts[] has 257 entries,
//!   so the same index is in bounds there and the port counts it as the C.
//! - jpeg_gen_optimal_table's `while (bits[i] == 0) i--;` runs off the
//!   front of bits[] when no symbol was counted (cannot happen from this
//!   library: every block counts a DC symbol and an AC symbol or EOB). The
//!   port stops at index -1 as above.

use std::ffi::{c_char, c_int, c_long, c_uint, c_void};

use crate::jcomapi::jpeg_alloc_huff_table;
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

/// Initialize for a Huffman-compressed scan.
/// If gather_statistics is TRUE, we do not output anything during the scan,
/// just count the Huffman symbols used and generate Huffman code tables.
unsafe extern "C" fn start_pass_huff(cinfo: j_compress_ptr, gather_statistics: boolean) {
    let entropy = (*cinfo).entropy as huff_entropy_ptr;
    let mut ci: c_int;
    let mut dctbl: c_int;
    let mut actbl: c_int;
    let mut compptr: *mut jpeg_component_info;

    if gather_statistics != 0 {
        (*entropy).pub_.encode_mcu = Some(encode_mcu_gather);
        (*entropy).pub_.finish_pass = Some(finish_pass_gather);
    } else {
        (*entropy).pub_.encode_mcu = Some(encode_mcu_huff);
        (*entropy).pub_.finish_pass = Some(finish_pass_huff);
    }

    ci = 0;
    while ci < (*cinfo).comps_in_scan {
        compptr = (*cinfo).cur_comp_info[ci as usize];
        dctbl = (*compptr).dc_tbl_no;
        actbl = (*compptr).ac_tbl_no;
        /* Make sure requested tables are present */
        /* (In gather mode, tables need not be allocated yet) */
        if dctbl < 0
            || dctbl >= NUM_HUFF_TBLS
            || ((*cinfo).dc_huff_tbl_ptrs[dctbl as usize].is_null() && gather_statistics == 0)
        {
            ERREXIT1!(cinfo, JERR_NO_HUFF_TABLE, dctbl);
        }
        if actbl < 0
            || actbl >= NUM_HUFF_TBLS
            || ((*cinfo).ac_huff_tbl_ptrs[actbl as usize].is_null() && gather_statistics == 0)
        {
            ERREXIT1!(cinfo, JERR_NO_HUFF_TABLE, actbl);
        }
        if gather_statistics != 0 {
            /* Allocate and zero the statistics tables */
            /* Note that jpeg_gen_optimal_table expects 257 entries in each table! */
            if (*entropy).dc_count_ptrs[dctbl as usize].is_null() {
                (*entropy).dc_count_ptrs[dctbl as usize] = ((*(*cinfo).mem).alloc_small.unwrap())(
                    cinfo as j_common_ptr,
                    JPOOL_IMAGE,
                    257 * SIZEOF::<c_long>(),
                ) as *mut c_long;
            }
            MEMZERO((*entropy).dc_count_ptrs[dctbl as usize] as *mut c_void, 257 * SIZEOF::<c_long>());
            if (*entropy).ac_count_ptrs[actbl as usize].is_null() {
                (*entropy).ac_count_ptrs[actbl as usize] = ((*(*cinfo).mem).alloc_small.unwrap())(
                    cinfo as j_common_ptr,
                    JPOOL_IMAGE,
                    257 * SIZEOF::<c_long>(),
                ) as *mut c_long;
            }
            MEMZERO((*entropy).ac_count_ptrs[actbl as usize] as *mut c_void, 257 * SIZEOF::<c_long>());
        } else {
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
        }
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
#[no_mangle]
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

/// Process a single block's worth of coefficients
unsafe fn htest_one_block(
    block: JCOEFPTR,
    last_dc_val: c_int,
    dc_counts: *mut c_long,
    ac_counts: *mut c_long,
) {
    let mut temp: c_int;
    let mut nbits: c_int;
    let mut k: c_int;
    let mut r: c_int;

    /* Encode the DC coefficient difference per section F.1.2.1 */

    temp = *block.offset(0) as c_int - last_dc_val;
    if temp < 0 {
        temp = -temp;
    }

    /* Find the number of bits needed for the magnitude of the coefficient */
    nbits = 0;
    while temp != 0 {
        nbits += 1;
        temp >>= 1;
    }

    /* Count the Huffman symbol for the number of bits */
    *dc_counts.offset(nbits as isize) += 1;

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
                *ac_counts.offset(0xF0) += 1;
                r -= 16;
            }

            /* Find the number of bits needed for the magnitude of the coefficient */
            if temp < 0 {
                temp = -temp;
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

            /* Count Huffman symbol for run length / number of bits */
            *ac_counts.offset(((r << 4) + nbits) as isize) += 1;

            r = 0;
        }
        k += 1;
    }

    /* If the last coef(s) were zero, emit an end-of-block code */
    if r > 0 {
        *ac_counts.offset(0) += 1;
    }
}

/// Trial-encode one MCU's worth of Huffman-compressed coefficients.
/// No data is actually output, so no suspension return is possible.
unsafe extern "C" fn encode_mcu_gather(cinfo: j_compress_ptr, MCU_data: *mut JBLOCKROW) -> boolean {
    let entropy = (*cinfo).entropy as huff_entropy_ptr;
    let mut blkn: c_int;
    let mut ci: c_int;
    let mut compptr: *mut jpeg_component_info;

    /* Take care of restart intervals if needed */
    if (*cinfo).restart_interval != 0 {
        if (*entropy).restarts_to_go == 0 {
            /* Re-initialize DC predictions to 0 */
            ci = 0;
            while ci < (*cinfo).comps_in_scan {
                (*entropy).saved.last_dc_val[ci as usize] = 0;
                ci += 1;
            }
            /* Update restart state */
            (*entropy).restarts_to_go = (*cinfo).restart_interval;
        }
        (*entropy).restarts_to_go = (*entropy).restarts_to_go.wrapping_sub(1);
    }

    blkn = 0;
    while blkn < (*cinfo).blocks_in_MCU {
        ci = (*cinfo).MCU_membership[blkn as usize];
        compptr = (*cinfo).cur_comp_info[ci as usize];
        htest_one_block(
            (*MCU_data.offset(blkn as isize)) as JCOEFPTR,
            (*entropy).saved.last_dc_val[ci as usize],
            (*entropy).dc_count_ptrs[(*compptr).dc_tbl_no as usize],
            (*entropy).ac_count_ptrs[(*compptr).ac_tbl_no as usize],
        );
        (*entropy).saved.last_dc_val[ci as usize] = (*(*MCU_data.offset(blkn as isize)))[0] as c_int;
        blkn += 1;
    }

    TRUE
}

/// Generate the optimal coding for the given counts, fill htbl.
/// Note this is also used by jcphuff.c.
#[no_mangle]
pub unsafe extern "C" fn jpeg_gen_optimal_table(
    cinfo: j_compress_ptr,
    htbl: *mut JHUFF_TBL,
    freq: *mut c_long,
) {
    const MAX_CLEN: c_int = 32; /* assumed maximum initial code length */
    let mut bits: [UINT8; MAX_CLEN as usize + 1] = [0; MAX_CLEN as usize + 1]; /* bits[k] = # of symbols with code length k */
    let mut codesize: [c_int; 257] = [0; 257]; /* codesize[k] = code length of symbol k */
    let mut others: [c_int; 257] = [0; 257]; /* next symbol in current branch of tree */
    let mut c1: c_int;
    let mut c2: c_int;
    let mut p: c_int;
    let mut i: c_int;
    let mut j: c_int;
    let mut v: c_long;

    /* This algorithm is explained in section K.2 of the JPEG standard */

    MEMZERO(bits.as_mut_ptr() as *mut c_void, SIZEOF::<[UINT8; MAX_CLEN as usize + 1]>());
    MEMZERO(codesize.as_mut_ptr() as *mut c_void, SIZEOF::<[c_int; 257]>());
    i = 0;
    while i < 257 {
        others[i as usize] = -1; /* init links to empty */
        i += 1;
    }

    *freq.offset(256) = 1; /* make sure there is a nonzero count */
    /* Including the pseudo-symbol 256 in the Huffman procedure guarantees
     * that no real symbol is given code-value of all ones, because 256
     * will be placed in the largest codeword category.
     */

    /* Huffman's basic algorithm to assign optimal code lengths to symbols */

    loop {
        /* Find the smallest nonzero frequency, set c1 = its symbol */
        /* In case of ties, take the larger symbol number */
        c1 = -1;
        v = 1000000000;
        i = 0;
        while i <= 256 {
            if *freq.offset(i as isize) != 0 && *freq.offset(i as isize) <= v {
                v = *freq.offset(i as isize);
                c1 = i;
            }
            i += 1;
        }

        /* Find the next smallest nonzero frequency, set c2 = its symbol */
        /* In case of ties, take the larger symbol number */
        c2 = -1;
        v = 1000000000;
        i = 0;
        while i <= 256 {
            if *freq.offset(i as isize) != 0 && *freq.offset(i as isize) <= v && i != c1 {
                v = *freq.offset(i as isize);
                c2 = i;
            }
            i += 1;
        }

        /* Done if we've merged everything into one frequency */
        if c2 < 0 {
            break;
        }

        /* Else merge the two counts/trees */
        *freq.offset(c1 as isize) = (*freq.offset(c1 as isize)).wrapping_add(*freq.offset(c2 as isize));
        *freq.offset(c2 as isize) = 0;

        /* Increment the codesize of everything in c1's tree branch */
        codesize[c1 as usize] += 1;
        while others[c1 as usize] >= 0 {
            c1 = others[c1 as usize];
            codesize[c1 as usize] += 1;
        }

        others[c1 as usize] = c2; /* chain c2 onto c1's tree branch */

        /* Increment the codesize of everything in c2's tree branch */
        codesize[c2 as usize] += 1;
        while others[c2 as usize] >= 0 {
            c2 = others[c2 as usize];
            codesize[c2 as usize] += 1;
        }
    }

    /* Now count the number of symbols of each code length */
    i = 0;
    while i <= 256 {
        if codesize[i as usize] != 0 {
            /* The JPEG standard seems to think that this can't happen, */
            /* but I'm paranoid... */
            if codesize[i as usize] > MAX_CLEN {
                ERREXIT!(cinfo, JERR_HUFF_CLEN_OVERFLOW);
            }

            bits[codesize[i as usize] as usize] = bits[codesize[i as usize] as usize].wrapping_add(1);
        }
        i += 1;
    }

    /* JPEG doesn't allow symbols with code lengths over 16 bits, so if the pure
     * Huffman procedure assigned any such lengths, we must adjust the coding.
     * Here is what the JPEG spec says about how this next bit works:
     * Since symbols are paired for the longest Huffman code, the symbols are
     * removed from this length category two at a time.  The prefix for the pair
     * (which is one bit shorter) is allocated to one of the pair; then,
     * skipping the BITS entry for that prefix length, a code word from the next
     * shortest nonzero BITS entry is converted into a prefix for two code words
     * one bit longer.
     */

    i = MAX_CLEN;
    while i > 16 {
        while bits[i as usize] > 0 {
            j = i - 2; /* find length of new prefix to be used */
            while bits[j as usize] == 0 {
                j -= 1;
            }

            bits[i as usize] = bits[i as usize].wrapping_sub(2); /* remove two symbols */
            bits[(i - 1) as usize] = bits[(i - 1) as usize].wrapping_add(1); /* one goes in this length */
            bits[(j + 1) as usize] = bits[(j + 1) as usize].wrapping_add(2); /* two new symbols in this length */
            bits[j as usize] = bits[j as usize].wrapping_sub(1); /* symbol of this length is now a prefix */
        }
        i -= 1;
    }

    /* Remove the count for the pseudo-symbol 256 from the largest codelength */
    while bits[i as usize] == 0 {
        /* find largest codelength still in use */
        i -= 1;
    }
    bits[i as usize] = bits[i as usize].wrapping_sub(1);

    /* Return final symbol counts (only for lengths 0..16) */
    MEMCOPY(
        (*htbl).bits.as_mut_ptr() as *mut c_void,
        bits.as_ptr() as *const c_void,
        SIZEOF::<[UINT8; 17]>(),
    );

    /* Return a list of the symbols sorted by code length */
    /* It's not real clear to me why we don't need to consider the codelength
     * changes made above, but the JPEG spec seems to think this works.
     */
    p = 0;
    i = 1;
    while i <= MAX_CLEN {
        j = 0;
        while j <= 255 {
            if codesize[j as usize] == i {
                (*htbl).huffval[p as usize] = j as UINT8;
                p += 1;
            }
            j += 1;
        }
        i += 1;
    }

    /* Set sent_table FALSE so updated table will be written to JPEG file. */
    (*htbl).sent_table = FALSE;
}

/// Finish up a statistics-gathering pass and create the new Huffman tables.
unsafe extern "C" fn finish_pass_gather(cinfo: j_compress_ptr) {
    let entropy = (*cinfo).entropy as huff_entropy_ptr;
    let mut ci: c_int;
    let mut dctbl: c_int;
    let mut actbl: c_int;
    let mut compptr: *mut jpeg_component_info;
    let mut htblptr: *mut *mut JHUFF_TBL;
    let mut did_dc: [boolean; NUM_HUFF_TBLS as usize] = [0; NUM_HUFF_TBLS as usize];
    let mut did_ac: [boolean; NUM_HUFF_TBLS as usize] = [0; NUM_HUFF_TBLS as usize];

    /* It's important not to apply jpeg_gen_optimal_table more than once
     * per table, because it clobbers the input frequency counts!
     */
    MEMZERO(did_dc.as_mut_ptr() as *mut c_void, SIZEOF::<[boolean; NUM_HUFF_TBLS as usize]>());
    MEMZERO(did_ac.as_mut_ptr() as *mut c_void, SIZEOF::<[boolean; NUM_HUFF_TBLS as usize]>());

    ci = 0;
    while ci < (*cinfo).comps_in_scan {
        compptr = (*cinfo).cur_comp_info[ci as usize];
        dctbl = (*compptr).dc_tbl_no;
        actbl = (*compptr).ac_tbl_no;
        if did_dc[dctbl as usize] == 0 {
            htblptr = &mut (*cinfo).dc_huff_tbl_ptrs[dctbl as usize];
            if (*htblptr).is_null() {
                *htblptr = jpeg_alloc_huff_table(cinfo as j_common_ptr);
            }
            jpeg_gen_optimal_table(cinfo, *htblptr, (*entropy).dc_count_ptrs[dctbl as usize]);
            did_dc[dctbl as usize] = TRUE;
        }
        if did_ac[actbl as usize] == 0 {
            htblptr = &mut (*cinfo).ac_huff_tbl_ptrs[actbl as usize];
            if (*htblptr).is_null() {
                *htblptr = jpeg_alloc_huff_table(cinfo as j_common_ptr);
            }
            jpeg_gen_optimal_table(cinfo, *htblptr, (*entropy).ac_count_ptrs[actbl as usize]);
            did_ac[actbl as usize] = TRUE;
        }
        ci += 1;
    }
}

/// Module initialization routine for Huffman entropy encoding.
#[no_mangle]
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
