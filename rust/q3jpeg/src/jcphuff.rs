//! jcphuff.c: Huffman entropy encoding routines for progressive JPEG
//! (C_PROGRESSIVE_SUPPORTED).
//!
//! Copyright (C) 1995, Thomas G. Lane. This file is part of the
//! Independent JPEG Group's software; see README.IJG.
//!
//! We do not support output suspension in this module, since the library
//! currently does not allow multiple-scan files to be written with output
//! suspension.
//!
//! IRIGHT_SHIFT is `(x) >> (shft)` (RIGHT_SHIFT_IS_UNSIGNED is not
//! defined): an arithmetic shift of an int, as Rust's `>>` on c_int.
//!
//! Found in the C:
//! - emit_symbol indexes ehufco[256]/ehufsi[256] with (r << 4) + nbits,
//!   which is 256 when r is 15 and a coefficient is -32768 with Al 0 (only
//!   coefficients from outside, as jctrans's, can be). The port indexes the
//!   arrays, so it stops there (a panic, which aborts in an extern "C" fn).
//!   When gathering statistics the count tables have 257 entries, so the
//!   same symbol is counted as the C counts it.

use std::ffi::{c_char, c_int, c_long, c_uint, c_void};

use crate::jchuff::{c_derived_tbl, jpeg_gen_optimal_table, jpeg_make_c_derived_tbl};
use crate::jcomapi::jpeg_alloc_huff_table;
use crate::jutils::jpeg_natural_order;
use crate::*;

/// Expanded entropy encoder object for progressive Huffman encoding.
#[repr(C)]
struct phuff_entropy_encoder {
    pub_: jpeg_entropy_encoder, /* public fields */

    /* Mode flag: TRUE for optimization, FALSE for actual data output */
    gather_statistics: boolean,

    /* Bit-level coding status.
     * next_output_byte/free_in_buffer are local copies of cinfo->dest fields.
     */
    next_output_byte: *mut JOCTET, /* => next byte to write in buffer */
    free_in_buffer: usize,         /* # of byte spaces remaining in buffer */
    put_buffer: INT32,             /* current bit-accumulation buffer */
    put_bits: c_int,               /* # of bits now in it */
    cinfo: j_compress_ptr,         /* link to cinfo (needed for dump_buffer) */

    /* Coding status for DC components */
    last_dc_val: [c_int; MAX_COMPS_IN_SCAN as usize], /* last DC coef for each component */

    /* Coding status for AC components */
    ac_tbl_no: c_int,  /* the table number of the single component */
    EOBRUN: c_uint,    /* run length of EOBs */
    BE: c_uint,        /* # of buffered correction bits before MCU */
    bit_buffer: *mut c_char, /* buffer for correction bits (1 per char) */
    /* packing correction bits tightly would save some space but cost time... */
    restarts_to_go: c_uint, /* MCUs left in this restart interval */
    next_restart_num: c_int, /* next restart number to write (0-7) */

    /* Pointers to derived tables (these workspaces have image lifespan).
     * Since any one scan codes only DC or only AC, we only need one set
     * of tables, not one for DC and one for AC.
     */
    derived_tbls: [*mut c_derived_tbl; NUM_HUFF_TBLS as usize],

    /* Statistics tables for optimization; again, one set is enough */
    count_ptrs: [*mut c_long; NUM_HUFF_TBLS as usize],
}

type phuff_entropy_ptr = *mut phuff_entropy_encoder;

/* MAX_CORR_BITS is the number of bits the AC refinement correction-bit
 * buffer can hold.  Larger sizes may slightly improve compression, but
 * 1000 is already well into the realm of overkill.
 * The minimum safe size is 64 bits.
 */
const MAX_CORR_BITS: c_int = 1000; /* Max # of correction bits I can buffer */

/// Initialize for a Huffman-compressed scan using progressive JPEG.
unsafe extern "C" fn start_pass_phuff(cinfo: j_compress_ptr, gather_statistics: boolean) {
    let entropy = (*cinfo).entropy as phuff_entropy_ptr;
    let is_DC_band: boolean;
    let mut ci: c_int;
    let mut tbl: c_int;
    let mut compptr: *mut jpeg_component_info;

    (*entropy).cinfo = cinfo;
    (*entropy).gather_statistics = gather_statistics;

    is_DC_band = ((*cinfo).Ss == 0) as boolean;

    /* We assume jcmaster.c already validated the scan parameters. */

    /* Select execution routines */
    if (*cinfo).Ah == 0 {
        if is_DC_band != 0 {
            (*entropy).pub_.encode_mcu = Some(encode_mcu_DC_first);
        } else {
            (*entropy).pub_.encode_mcu = Some(encode_mcu_AC_first);
        }
    } else if is_DC_band != 0 {
        (*entropy).pub_.encode_mcu = Some(encode_mcu_DC_refine);
    } else {
        (*entropy).pub_.encode_mcu = Some(encode_mcu_AC_refine);
        /* AC refinement needs a correction bit buffer */
        if (*entropy).bit_buffer.is_null() {
            (*entropy).bit_buffer = ((*(*cinfo).mem).alloc_small.unwrap())(
                cinfo as j_common_ptr,
                JPOOL_IMAGE,
                MAX_CORR_BITS as usize * SIZEOF::<c_char>(),
            ) as *mut c_char;
        }
    }
    if gather_statistics != 0 {
        (*entropy).pub_.finish_pass = Some(finish_pass_gather_phuff);
    } else {
        (*entropy).pub_.finish_pass = Some(finish_pass_phuff);
    }

    /* Only DC coefficients may be interleaved, so cinfo->comps_in_scan = 1
     * for AC coefficients.
     */
    ci = 0;
    while ci < (*cinfo).comps_in_scan {
        compptr = (*cinfo).cur_comp_info[ci as usize];
        /* Initialize DC predictions to 0 */
        (*entropy).last_dc_val[ci as usize] = 0;
        /* Make sure requested tables are present */
        /* (In gather mode, tables need not be allocated yet) */
        if is_DC_band != 0 {
            if (*cinfo).Ah != 0 {
                /* DC refinement needs no table */
                ci += 1;
                continue;
            }
            tbl = (*compptr).dc_tbl_no;
            if tbl < 0
                || tbl >= NUM_HUFF_TBLS
                || ((*cinfo).dc_huff_tbl_ptrs[tbl as usize].is_null() && gather_statistics == 0)
            {
                ERREXIT1!(cinfo, JERR_NO_HUFF_TABLE, tbl);
            }
        } else {
            tbl = (*compptr).ac_tbl_no;
            (*entropy).ac_tbl_no = tbl;
            if tbl < 0
                || tbl >= NUM_HUFF_TBLS
                || ((*cinfo).ac_huff_tbl_ptrs[tbl as usize].is_null() && gather_statistics == 0)
            {
                ERREXIT1!(cinfo, JERR_NO_HUFF_TABLE, tbl);
            }
        }
        if gather_statistics != 0 {
            /* Allocate and zero the statistics tables */
            /* Note that jpeg_gen_optimal_table expects 257 entries in each table! */
            if (*entropy).count_ptrs[tbl as usize].is_null() {
                (*entropy).count_ptrs[tbl as usize] = ((*(*cinfo).mem).alloc_small.unwrap())(
                    cinfo as j_common_ptr,
                    JPOOL_IMAGE,
                    257 * SIZEOF::<c_long>(),
                ) as *mut c_long;
            }
            MEMZERO((*entropy).count_ptrs[tbl as usize] as *mut c_void, 257 * SIZEOF::<c_long>());
        } else {
            /* Compute derived values for Huffman table */
            /* We may do this more than once for a table, but it's not expensive */
            if is_DC_band != 0 {
                jpeg_make_c_derived_tbl(
                    cinfo,
                    (*cinfo).dc_huff_tbl_ptrs[tbl as usize],
                    &mut (*entropy).derived_tbls[tbl as usize],
                );
            } else {
                jpeg_make_c_derived_tbl(
                    cinfo,
                    (*cinfo).ac_huff_tbl_ptrs[tbl as usize],
                    &mut (*entropy).derived_tbls[tbl as usize],
                );
            }
        }
        ci += 1;
    }

    /* Initialize AC stuff */
    (*entropy).EOBRUN = 0;
    (*entropy).BE = 0;

    /* Initialize bit buffer to empty */
    (*entropy).put_buffer = 0;
    (*entropy).put_bits = 0;

    /* Initialize restart stuff */
    (*entropy).restarts_to_go = (*cinfo).restart_interval;
    (*entropy).next_restart_num = 0;
}

/* Outputting bytes to the file.
 * NB: these must be called only when actually outputting,
 * that is, entropy->gather_statistics == FALSE.
 */

/* Emit a byte */
macro_rules! emit_byte {
    ($entropy:expr, $val:expr) => {{
        *(*$entropy).next_output_byte = ($val) as JOCTET;
        (*$entropy).next_output_byte = (*$entropy).next_output_byte.add(1);
        (*$entropy).free_in_buffer -= 1;
        if (*$entropy).free_in_buffer == 0 {
            dump_buffer($entropy);
        }
    }};
}

/// Empty the output buffer; we do not support suspension in this module.
unsafe fn dump_buffer(entropy: phuff_entropy_ptr) {
    let dest: *mut jpeg_destination_mgr = (*(*entropy).cinfo).dest;

    if ((*dest).empty_output_buffer.unwrap())((*entropy).cinfo) == 0 {
        ERREXIT!((*entropy).cinfo, JERR_CANT_SUSPEND);
    }
    /* After a successful buffer dump, must reset buffer pointers */
    (*entropy).next_output_byte = (*dest).next_output_byte;
    (*entropy).free_in_buffer = (*dest).free_in_buffer;
}

/* Outputting bits to the file */

/* Only the right 24 bits of put_buffer are used; the valid bits are
 * left-justified in this part.  At most 16 bits can be passed to emit_bits
 * in one call, and we never retain more than 7 bits in put_buffer
 * between calls, so 24 bits are sufficient.
 */

/// Emit some bits, unless we are in gather mode
#[inline]
unsafe fn emit_bits(entropy: phuff_entropy_ptr, code: c_uint, size: c_int) {
    /* This routine is heavily used, so it's worth coding tightly. */
    let mut put_buffer: INT32 = code as INT32;
    let mut put_bits: c_int = (*entropy).put_bits;

    /* if size is 0, caller used an invalid Huffman table entry */
    if size == 0 {
        ERREXIT!((*entropy).cinfo, JERR_HUFF_MISSING_CODE);
    }

    if (*entropy).gather_statistics != 0 {
        return; /* do nothing if we're only getting stats */
    }

    put_buffer &= ((1 as INT32) << size) - 1; /* mask off any extra bits in code */

    put_bits += size; /* new number of bits in buffer */

    put_buffer <<= 24 - put_bits; /* align incoming bits */

    put_buffer |= (*entropy).put_buffer; /* and merge with old buffer contents */

    while put_bits >= 8 {
        let c: c_int = ((put_buffer >> 16) & 0xFF) as c_int;

        emit_byte!(entropy, c);
        if c == 0xFF {
            /* need to stuff a zero byte? */
            emit_byte!(entropy, 0);
        }
        put_buffer <<= 8;
        put_bits -= 8;
    }

    (*entropy).put_buffer = put_buffer; /* update variables */
    (*entropy).put_bits = put_bits;
}

unsafe fn flush_bits(entropy: phuff_entropy_ptr) {
    emit_bits(entropy, 0x7F, 7); /* fill any partial byte with ones */
    (*entropy).put_buffer = 0; /* and reset bit-buffer to empty */
    (*entropy).put_bits = 0;
}

/// Emit (or just count) a Huffman symbol.
#[inline]
unsafe fn emit_symbol(entropy: phuff_entropy_ptr, tbl_no: c_int, symbol: c_int) {
    if (*entropy).gather_statistics != 0 {
        *(*entropy).count_ptrs[tbl_no as usize].offset(symbol as isize) += 1;
    } else {
        let tbl: *mut c_derived_tbl = (*entropy).derived_tbls[tbl_no as usize];
        emit_bits(entropy, (*tbl).ehufco[symbol as usize], (*tbl).ehufsi[symbol as usize] as c_int);
    }
}

/// Emit bits from a correction bit buffer.
unsafe fn emit_buffered_bits(entropy: phuff_entropy_ptr, mut bufstart: *mut c_char, mut nbits: c_uint) {
    if (*entropy).gather_statistics != 0 {
        return; /* no real work */
    }

    while nbits > 0 {
        emit_bits(entropy, (*bufstart) as c_uint, 1);
        bufstart = bufstart.add(1);
        nbits -= 1;
    }
}

/// Emit any pending EOBRUN symbol.
unsafe fn emit_eobrun(entropy: phuff_entropy_ptr) {
    let mut temp: c_int;
    let mut nbits: c_int;

    if (*entropy).EOBRUN > 0 {
        /* if there is any pending EOBRUN */
        temp = (*entropy).EOBRUN as c_int;
        nbits = 0;
        loop {
            temp >>= 1;
            if temp == 0 {
                break;
            }
            nbits += 1;
        }

        emit_symbol(entropy, (*entropy).ac_tbl_no, nbits << 4);
        if nbits != 0 {
            emit_bits(entropy, (*entropy).EOBRUN, nbits);
        }

        (*entropy).EOBRUN = 0;

        /* Emit any buffered correction bits */
        emit_buffered_bits(entropy, (*entropy).bit_buffer, (*entropy).BE);
        (*entropy).BE = 0;
    }
}

/// Emit a restart marker & resynchronize predictions.
unsafe fn emit_restart(entropy: phuff_entropy_ptr, restart_num: c_int) {
    let mut ci: c_int;

    emit_eobrun(entropy);

    if (*entropy).gather_statistics == 0 {
        flush_bits(entropy);
        emit_byte!(entropy, 0xFF);
        emit_byte!(entropy, JPEG_RST0 + restart_num);
    }

    if (*(*entropy).cinfo).Ss == 0 {
        /* Re-initialize DC predictions to 0 */
        ci = 0;
        while ci < (*(*entropy).cinfo).comps_in_scan {
            (*entropy).last_dc_val[ci as usize] = 0;
            ci += 1;
        }
    } else {
        /* Re-initialize all AC-related fields to 0 */
        (*entropy).EOBRUN = 0;
        (*entropy).BE = 0;
    }
}

/// MCU encoding for DC initial scan (either spectral selection,
/// or first pass of successive approximation).
unsafe extern "C" fn encode_mcu_DC_first(cinfo: j_compress_ptr, MCU_data: *mut JBLOCKROW) -> boolean {
    let entropy = (*cinfo).entropy as phuff_entropy_ptr;
    let mut temp: c_int;
    let mut temp2: c_int;
    let mut nbits: c_int;
    let mut blkn: c_int;
    let mut ci: c_int;
    let Al: c_int = (*cinfo).Al;
    let mut block: JBLOCKROW;
    let mut compptr: *mut jpeg_component_info;

    (*entropy).next_output_byte = (*(*cinfo).dest).next_output_byte;
    (*entropy).free_in_buffer = (*(*cinfo).dest).free_in_buffer;

    /* Emit restart marker if needed */
    if (*cinfo).restart_interval != 0 {
        if (*entropy).restarts_to_go == 0 {
            emit_restart(entropy, (*entropy).next_restart_num);
        }
    }

    /* Encode the MCU data blocks */
    blkn = 0;
    while blkn < (*cinfo).blocks_in_MCU {
        block = *MCU_data.offset(blkn as isize);
        ci = (*cinfo).MCU_membership[blkn as usize];
        compptr = (*cinfo).cur_comp_info[ci as usize];

        /* Compute the DC value after the required point transform by Al.
         * This is simply an arithmetic right shift.
         */
        temp2 = ((*block)[0] as c_int) >> Al; /* IRIGHT_SHIFT */

        /* DC differences are figured on the point-transformed values. */
        temp = temp2 - (*entropy).last_dc_val[ci as usize];
        (*entropy).last_dc_val[ci as usize] = temp2;

        /* Encode the DC coefficient difference per section G.1.2.1 */
        temp2 = temp;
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

        /* Count/emit the Huffman-coded symbol for the number of bits */
        emit_symbol(entropy, (*compptr).dc_tbl_no, nbits);

        /* Emit that number of bits of the value, if positive, */
        /* or the complement of its magnitude, if negative. */
        if nbits != 0 {
            /* emit_bits rejects calls with size 0 */
            emit_bits(entropy, temp2 as c_uint, nbits);
        }
        blkn += 1;
    }

    (*(*cinfo).dest).next_output_byte = (*entropy).next_output_byte;
    (*(*cinfo).dest).free_in_buffer = (*entropy).free_in_buffer;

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

/// MCU encoding for AC initial scan (either spectral selection,
/// or first pass of successive approximation).
unsafe extern "C" fn encode_mcu_AC_first(cinfo: j_compress_ptr, MCU_data: *mut JBLOCKROW) -> boolean {
    let entropy = (*cinfo).entropy as phuff_entropy_ptr;
    let mut temp: c_int;
    let mut temp2: c_int;
    let mut nbits: c_int;
    let mut r: c_int;
    let mut k: c_int;
    let Se: c_int = (*cinfo).Se;
    let Al: c_int = (*cinfo).Al;
    let block: JBLOCKROW;

    (*entropy).next_output_byte = (*(*cinfo).dest).next_output_byte;
    (*entropy).free_in_buffer = (*(*cinfo).dest).free_in_buffer;

    /* Emit restart marker if needed */
    if (*cinfo).restart_interval != 0 {
        if (*entropy).restarts_to_go == 0 {
            emit_restart(entropy, (*entropy).next_restart_num);
        }
    }

    /* Encode the MCU data block */
    block = *MCU_data.offset(0);

    /* Encode the AC coefficients per section G.1.2.2, fig. G.3 */

    r = 0; /* r = run length of zeros */

    k = (*cinfo).Ss;
    while k <= Se {
        temp = (*block)[jpeg_natural_order[k as usize] as usize] as c_int;
        if temp == 0 {
            r += 1;
            k += 1;
            continue;
        }
        /* We must apply the point transform by Al.  For AC coefficients this
         * is an integer division with rounding towards 0.  To do this portably
         * in C, we shift after obtaining the absolute value; so the code is
         * interwoven with finding the abs value (temp) and output bits (temp2).
         */
        if temp < 0 {
            temp = -temp; /* temp is abs value of input */
            temp >>= Al; /* apply the point transform */
            /* For a negative coef, want temp2 = bitwise complement of abs(coef) */
            temp2 = !temp;
        } else {
            temp >>= Al; /* apply the point transform */
            temp2 = temp;
        }
        /* Watch out for case that nonzero coef is zero after point transform */
        if temp == 0 {
            r += 1;
            k += 1;
            continue;
        }

        /* Emit any pending EOBRUN */
        if (*entropy).EOBRUN > 0 {
            emit_eobrun(entropy);
        }
        /* if run length > 15, must emit special run-length-16 codes (0xF0) */
        while r > 15 {
            emit_symbol(entropy, (*entropy).ac_tbl_no, 0xF0);
            r -= 16;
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

        /* Count/emit Huffman symbol for run length / number of bits */
        emit_symbol(entropy, (*entropy).ac_tbl_no, (r << 4) + nbits);

        /* Emit that number of bits of the value, if positive, */
        /* or the complement of its magnitude, if negative. */
        emit_bits(entropy, temp2 as c_uint, nbits);

        r = 0; /* reset zero run length */
        k += 1;
    }

    if r > 0 {
        /* If there are trailing zeroes, */
        (*entropy).EOBRUN += 1; /* count an EOB */
        if (*entropy).EOBRUN == 0x7FFF {
            emit_eobrun(entropy); /* force it out to avoid overflow */
        }
    }

    (*(*cinfo).dest).next_output_byte = (*entropy).next_output_byte;
    (*(*cinfo).dest).free_in_buffer = (*entropy).free_in_buffer;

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

/// MCU encoding for DC successive approximation refinement scan.
/// Note: we assume such scans can be multi-component, although the spec
/// is not very clear on the point.
unsafe extern "C" fn encode_mcu_DC_refine(cinfo: j_compress_ptr, MCU_data: *mut JBLOCKROW) -> boolean {
    let entropy = (*cinfo).entropy as phuff_entropy_ptr;
    let mut temp: c_int;
    let mut blkn: c_int;
    let Al: c_int = (*cinfo).Al;
    let mut block: JBLOCKROW;

    (*entropy).next_output_byte = (*(*cinfo).dest).next_output_byte;
    (*entropy).free_in_buffer = (*(*cinfo).dest).free_in_buffer;

    /* Emit restart marker if needed */
    if (*cinfo).restart_interval != 0 {
        if (*entropy).restarts_to_go == 0 {
            emit_restart(entropy, (*entropy).next_restart_num);
        }
    }

    /* Encode the MCU data blocks */
    blkn = 0;
    while blkn < (*cinfo).blocks_in_MCU {
        block = *MCU_data.offset(blkn as isize);

        /* We simply emit the Al'th bit of the DC coefficient value. */
        temp = (*block)[0] as c_int;
        emit_bits(entropy, (temp >> Al) as c_uint, 1);
        blkn += 1;
    }

    (*(*cinfo).dest).next_output_byte = (*entropy).next_output_byte;
    (*(*cinfo).dest).free_in_buffer = (*entropy).free_in_buffer;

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

/// MCU encoding for AC successive approximation refinement scan.
unsafe extern "C" fn encode_mcu_AC_refine(cinfo: j_compress_ptr, MCU_data: *mut JBLOCKROW) -> boolean {
    let entropy = (*cinfo).entropy as phuff_entropy_ptr;
    let mut temp: c_int;
    let mut r: c_int;
    let mut k: c_int;
    let mut EOB: c_int;
    let mut BR_buffer: *mut c_char;
    let mut BR: c_uint;
    let Se: c_int = (*cinfo).Se;
    let Al: c_int = (*cinfo).Al;
    let block: JBLOCKROW;
    let mut absvalues: [c_int; DCTSIZE2 as usize] = [0; DCTSIZE2 as usize];

    (*entropy).next_output_byte = (*(*cinfo).dest).next_output_byte;
    (*entropy).free_in_buffer = (*(*cinfo).dest).free_in_buffer;

    /* Emit restart marker if needed */
    if (*cinfo).restart_interval != 0 {
        if (*entropy).restarts_to_go == 0 {
            emit_restart(entropy, (*entropy).next_restart_num);
        }
    }

    /* Encode the MCU data block */
    block = *MCU_data.offset(0);

    /* It is convenient to make a pre-pass to determine the transformed
     * coefficients' absolute values and the EOB position.
     */
    EOB = 0;
    k = (*cinfo).Ss;
    while k <= Se {
        temp = (*block)[jpeg_natural_order[k as usize] as usize] as c_int;
        /* We must apply the point transform by Al.  For AC coefficients this
         * is an integer division with rounding towards 0.  To do this portably
         * in C, we shift after obtaining the absolute value.
         */
        if temp < 0 {
            temp = -temp; /* temp is abs value of input */
        }
        temp >>= Al; /* apply the point transform */
        absvalues[k as usize] = temp; /* save abs value for main pass */
        if temp == 1 {
            EOB = k; /* EOB = index of last newly-nonzero coef */
        }
        k += 1;
    }

    /* Encode the AC coefficients per section G.1.2.3, fig. G.7 */

    r = 0; /* r = run length of zeros */
    BR = 0; /* BR = count of buffered bits added now */
    BR_buffer = (*entropy).bit_buffer.add((*entropy).BE as usize); /* Append bits to buffer */

    k = (*cinfo).Ss;
    while k <= Se {
        temp = absvalues[k as usize];
        if temp == 0 {
            r += 1;
            k += 1;
            continue;
        }

        /* Emit any required ZRLs, but not if they can be folded into EOB */
        while r > 15 && k <= EOB {
            /* emit any pending EOBRUN and the BE correction bits */
            emit_eobrun(entropy);
            /* Emit ZRL */
            emit_symbol(entropy, (*entropy).ac_tbl_no, 0xF0);
            r -= 16;
            /* Emit buffered correction bits that must be associated with ZRL */
            emit_buffered_bits(entropy, BR_buffer, BR);
            BR_buffer = (*entropy).bit_buffer; /* BE bits are gone now */
            BR = 0;
        }

        /* If the coef was previously nonzero, it only needs a correction bit.
         * NOTE: a straight translation of the spec's figure G.7 would suggest
         * that we also need to test r > 15.  But if r > 15, we can only get here
         * if k > EOB, which implies that this coefficient is not 1.
         */
        if temp > 1 {
            /* The correction bit is the next bit of the absolute value. */
            *BR_buffer.offset(BR as isize) = (temp & 1) as c_char;
            BR += 1;
            k += 1;
            continue;
        }

        /* Emit any pending EOBRUN and the BE correction bits */
        emit_eobrun(entropy);

        /* Count/emit Huffman symbol for run length / number of bits */
        emit_symbol(entropy, (*entropy).ac_tbl_no, (r << 4) + 1);

        /* Emit output bit for newly-nonzero coef */
        temp = if ((*block)[jpeg_natural_order[k as usize] as usize]) < 0 { 0 } else { 1 };
        emit_bits(entropy, temp as c_uint, 1);

        /* Emit buffered correction bits that must be associated with this code */
        emit_buffered_bits(entropy, BR_buffer, BR);
        BR_buffer = (*entropy).bit_buffer; /* BE bits are gone now */
        BR = 0;
        r = 0; /* reset zero run length */
        k += 1;
    }

    if r > 0 || BR > 0 {
        /* If there are trailing zeroes, */
        (*entropy).EOBRUN += 1; /* count an EOB */
        (*entropy).BE += BR; /* concat my correction bits to older ones */
        /* We force out the EOB if we risk either:
         * 1. overflow of the EOB counter;
         * 2. overflow of the correction bit buffer during the next MCU.
         */
        if (*entropy).EOBRUN == 0x7FFF || (*entropy).BE > (MAX_CORR_BITS - DCTSIZE2 + 1) as c_uint {
            emit_eobrun(entropy);
        }
    }

    (*(*cinfo).dest).next_output_byte = (*entropy).next_output_byte;
    (*(*cinfo).dest).free_in_buffer = (*entropy).free_in_buffer;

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

/// Finish up at the end of a Huffman-compressed progressive scan.
unsafe extern "C" fn finish_pass_phuff(cinfo: j_compress_ptr) {
    let entropy = (*cinfo).entropy as phuff_entropy_ptr;

    (*entropy).next_output_byte = (*(*cinfo).dest).next_output_byte;
    (*entropy).free_in_buffer = (*(*cinfo).dest).free_in_buffer;

    /* Flush out any buffered data */
    emit_eobrun(entropy);
    flush_bits(entropy);

    (*(*cinfo).dest).next_output_byte = (*entropy).next_output_byte;
    (*(*cinfo).dest).free_in_buffer = (*entropy).free_in_buffer;
}

/// Finish up a statistics-gathering pass and create the new Huffman tables.
unsafe extern "C" fn finish_pass_gather_phuff(cinfo: j_compress_ptr) {
    let entropy = (*cinfo).entropy as phuff_entropy_ptr;
    let is_DC_band: boolean;
    let mut ci: c_int;
    let mut tbl: c_int;
    let mut compptr: *mut jpeg_component_info;
    let mut htblptr: *mut *mut JHUFF_TBL;
    let mut did: [boolean; NUM_HUFF_TBLS as usize] = [0; NUM_HUFF_TBLS as usize];

    /* Flush out buffered data (all we care about is counting the EOB symbol) */
    emit_eobrun(entropy);

    is_DC_band = ((*cinfo).Ss == 0) as boolean;

    /* It's important not to apply jpeg_gen_optimal_table more than once
     * per table, because it clobbers the input frequency counts!
     */
    MEMZERO(did.as_mut_ptr() as *mut c_void, SIZEOF::<[boolean; NUM_HUFF_TBLS as usize]>());

    ci = 0;
    while ci < (*cinfo).comps_in_scan {
        compptr = (*cinfo).cur_comp_info[ci as usize];
        if is_DC_band != 0 {
            if (*cinfo).Ah != 0 {
                /* DC refinement needs no table */
                ci += 1;
                continue;
            }
            tbl = (*compptr).dc_tbl_no;
        } else {
            tbl = (*compptr).ac_tbl_no;
        }
        if did[tbl as usize] == 0 {
            if is_DC_band != 0 {
                htblptr = &mut (*cinfo).dc_huff_tbl_ptrs[tbl as usize];
            } else {
                htblptr = &mut (*cinfo).ac_huff_tbl_ptrs[tbl as usize];
            }
            if (*htblptr).is_null() {
                *htblptr = jpeg_alloc_huff_table(cinfo as j_common_ptr);
            }
            jpeg_gen_optimal_table(cinfo, *htblptr, (*entropy).count_ptrs[tbl as usize]);
            did[tbl as usize] = TRUE;
        }
        ci += 1;
    }
}

/// Module initialization routine for progressive Huffman entropy encoding.
#[no_mangle]
pub unsafe extern "C" fn jinit_phuff_encoder(cinfo: j_compress_ptr) {
    let entropy: phuff_entropy_ptr;
    let mut i: c_int;

    entropy = ((*(*cinfo).mem).alloc_small.unwrap())(
        cinfo as j_common_ptr,
        JPOOL_IMAGE,
        SIZEOF::<phuff_entropy_encoder>(),
    ) as phuff_entropy_ptr;
    (*cinfo).entropy = entropy as *mut jpeg_entropy_encoder;
    (*entropy).pub_.start_pass = Some(start_pass_phuff);

    /* Mark tables unallocated */
    i = 0;
    while i < NUM_HUFF_TBLS {
        (*entropy).derived_tbls[i as usize] = std::ptr::null_mut();
        (*entropy).count_ptrs[i as usize] = std::ptr::null_mut();
        i += 1;
    }
    (*entropy).bit_buffer = std::ptr::null_mut(); /* needed only in AC refinement scan */
}
