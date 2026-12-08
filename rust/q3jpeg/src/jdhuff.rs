//! jdhuff.c and jdhuff.h: Huffman entropy decoding routines, and the
//! declarations shared with the progressive Huffman decoder (jdphuff.c,
//! not compiled here).
//!
//! Copyright (C) 1991-1995, Thomas G. Lane. This file is part of the
//! Independent JPEG Group's software; see README.IJG.
//!
//! Much of the complexity here has to do with supporting input suspension.
//! If the data source module demands suspension, we want to be able to back
//! up to the start of the current MCU.  To do this, we copy state variables
//! into local working storage, and update them back to the permanent
//! storage only upon successful completion of an MCU.
//!
//! jdhuff.h's macros (CHECK_BIT_BUFFER, GET_BITS, PEEK_BITS, DROP_BITS,
//! HUFF_DECODE, BITREAD_LOAD_STATE, BITREAD_SAVE_STATE) are macro_rules!
//! below with the bit buffer's locals passed in. bit_buf_type is INT32,
//! which is `long` (64 bits) here; BIT_BUF_SIZE stays 32 (MIN_GET_BITS 25),
//! so the buffer keeps old bits above bit 32 and `get_buffer << 8` drops
//! them off the top (defined with -fwrapv; Rust's `<<` does the same).
//!
//! Found in the C:
//!
//! - jpeg_make_d_derived_tbl: a DHT whose code lengths over-subscribe the
//!   code space (more codes of length l than 2^l allows, after the shorter
//!   ones) gives codes of l <= 8 bits whose value is 2^l or more, and the
//!   lookahead loop then writes look_nbits[] and look_sym[] past index 255,
//!   past the end of the d_derived_tbl (heap overflow). The port stops at
//!   the first such code with ERREXIT(JERR_DHT_COUNTS) (jpeg-6 has no
//!   JERR_BAD_HUFF_TABLE, which IJG 6b raises for these tables); if
//!   error_exit returns, that code's lookahead entries are not written.
//!   Over-subscribed codes longer than 8 bits are left as the C leaves them
//!   (see jpeg_huff_decode).
//!
//! - jpeg_huff_decode: with such a table the final index
//!   valptr[l] + (code - mincode[l]) can fall outside huffval[0..255]. The
//!   C then reads the byte there: bits[] before huffval, sent_table after
//!   it, or memory past the JHUFF_TBL. The port reads the same byte while
//!   it is inside the JHUFF_TBL (offsets -17..256, bit-exact with the C)
//!   and outside it does what the C does at the l > 16 sentinel:
//!   WARNMS(JWRN_HUFF_BAD_CODE) and a zero symbol.
//!
//! - decode_mcu: a DC symbol s above 15 (DC tables may hold any byte)
//!   indexes extend_test[]/extend_offset[] (16 entries) out of bounds and,
//!   above 25, makes GET_BITS shift by a negative count and by 32 or more.
//!   The port stops after CHECK_BIT_BUFFER (which is defined for any s) and
//!   before GET_BITS with ERREXIT(JERR_DHT_COUNTS); if error_exit returns,
//!   the difference is taken as 0 and no bits are used. AC symbols are
//!   masked to 4 bits, and k reaches at most 78, inside
//!   jpeg_natural_order's 80 entries, as the C intends.
//!
//! - The DC prediction last_dc_val accumulates in an int and can overflow
//!   on a long run of large differences (-fwrapv: it wraps); the port uses
//!   wrapping_add and, as the C, stores (JCOEF) s.

use std::ffi::{c_int, c_long, c_uint, c_void};

use crate::jutils::jpeg_natural_order;
use crate::*;

/* ---- jdhuff.h ---- */

/* Derived data constructed for each Huffman table */

pub const HUFF_LOOKAHEAD: c_int = 8; /* # of bits of lookahead */

#[repr(C)]
#[derive(Copy, Clone)]
pub struct d_derived_tbl {
    /* Basic tables: (element [0] of each array is unused) */
    pub mincode: [INT32; 17], /* smallest code of length k */
    pub maxcode: [INT32; 18], /* largest code of length k (-1 if none) */
    /* (maxcode[17] is a sentinel to ensure jpeg_huff_decode terminates) */
    pub valptr: [c_int; 17], /* huffval[] index of 1st symbol of length k */

    /* Link to public Huffman table (needed only in jpeg_huff_decode) */
    pub pub_: *mut JHUFF_TBL,

    /* Lookahead tables: indexed by the next HUFF_LOOKAHEAD bits of
     * the input data stream.  If the next Huffman code is no more
     * than HUFF_LOOKAHEAD bits long, we can obtain its length and
     * the corresponding symbol directly from these tables.
     */
    pub look_nbits: [c_int; 1 << HUFF_LOOKAHEAD], /* # bits, or 0 if too long */
    pub look_sym: [UINT8; 1 << HUFF_LOOKAHEAD],   /* symbol, or unused */
}

/*
 * Fetching the next N bits from the input stream is a time-critical operation
 * for the Huffman decoders.  We implement it with a combination of inline
 * macros and out-of-line subroutines.  Note that N (the number of bits
 * demanded at one time) never exceeds 15 for JPEG use.
 *
 * We read source bytes into get_buffer and dole out bits as needed.
 * If get_buffer already contains enough bits, they are fetched in-line
 * by the macros CHECK_BIT_BUFFER and GET_BITS.  When there aren't enough
 * bits, jpeg_fill_bit_buffer is called; it will attempt to fill get_buffer
 * as full as possible (not just to the number of bits needed; this
 * prefetching reduces the overhead cost of calling jpeg_fill_bit_buffer).
 * Note that jpeg_fill_bit_buffer may return FALSE to indicate suspension.
 * On TRUE return, jpeg_fill_bit_buffer guarantees that get_buffer contains
 * at least the requested number of bits --- dummy zeroes are inserted if
 * necessary.
 */

pub type bit_buf_type = INT32; /* type of bit-extraction buffer */
pub const BIT_BUF_SIZE: c_int = 32; /* size of buffer in bits */

/* If long is > 32 bits on your machine, and shifting/masking longs is
 * reasonably fast, making bit_buf_type be long and setting BIT_BUF_SIZE
 * appropriately should be a win.  Unfortunately we can't do this with
 * something like  #define BIT_BUF_SIZE (sizeof(bit_buf_type)*8)
 * because not all machines measure sizeof in 8-bit bytes.
 */

/// Bitreading state saved across MCUs
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bitread_perm_state {
    pub get_buffer: bit_buf_type, /* current bit-extraction buffer */
    pub bits_left: c_int,         /* # of unused bits in it */
    pub printed_eod: boolean,     /* flag to suppress multiple warning msgs */
}

/// Bitreading working state within an MCU
#[repr(C)]
#[derive(Copy, Clone)]
pub struct bitread_working_state {
    /* current data source state */
    pub next_input_byte: *const JOCTET, /* => next byte to read from source */
    pub bytes_in_buffer: usize,         /* # of bytes remaining in source buffer */
    pub unread_marker: c_int,           /* nonzero if we have hit a marker */
    /* bit input buffer --- note these values are kept in register variables,
     * not in this struct, inside the inner loops.
     */
    pub get_buffer: bit_buf_type, /* current bit-extraction buffer */
    pub bits_left: c_int,         /* # of unused bits in it */
    /* pointers needed by jpeg_fill_bit_buffer */
    pub cinfo: j_decompress_ptr,     /* back link to decompress master record */
    pub printed_eod_ptr: *mut boolean, /* => flag in permanent state */
}

/* Macros to declare and load/save bitread local variables. */
macro_rules! BITREAD_LOAD_STATE {
    ($cinfop:expr, $permstate:expr, $br_state:ident, $get_buffer:ident, $bits_left:ident) => {
        $br_state.cinfo = $cinfop;
        $br_state.next_input_byte = (*(*$cinfop).src).next_input_byte;
        $br_state.bytes_in_buffer = (*(*$cinfop).src).bytes_in_buffer;
        $br_state.unread_marker = (*$cinfop).unread_marker;
        $get_buffer = $permstate.get_buffer;
        $bits_left = $permstate.bits_left;
        $br_state.printed_eod_ptr = &mut $permstate.printed_eod;
    };
}

macro_rules! BITREAD_SAVE_STATE {
    ($cinfop:expr, $permstate:expr, $br_state:ident, $get_buffer:ident, $bits_left:ident) => {
        (*(*$cinfop).src).next_input_byte = $br_state.next_input_byte;
        (*(*$cinfop).src).bytes_in_buffer = $br_state.bytes_in_buffer;
        (*$cinfop).unread_marker = $br_state.unread_marker;
        $permstate.get_buffer = $get_buffer;
        $permstate.bits_left = $bits_left;
    };
}

/*
 * These macros provide the in-line portion of bit fetching.
 * Use CHECK_BIT_BUFFER to ensure there are N bits in get_buffer
 * before using GET_BITS, PEEK_BITS, or DROP_BITS.
 * The variables get_buffer and bits_left are assumed to be locals,
 * but the state struct might not be (jpeg_huff_decode needs this).
 *	CHECK_BIT_BUFFER(state,n,action);
 *		Ensure there are N bits in get_buffer; if suspend, take action.
 *      val = GET_BITS(n);
 *		Fetch next N bits.
 *      val = PEEK_BITS(n);
 *		Fetch next N bits without removing them from the buffer.
 *	DROP_BITS(n);
 *		Discard next N bits.
 * The value N should be a simple variable, not an expression, because it
 * is evaluated multiple times.
 */

macro_rules! CHECK_BIT_BUFFER {
    ($state:expr, $nbits:expr, $action:expr, $get_buffer:ident, $bits_left:ident) => {
        if $bits_left < ($nbits) {
            if jpeg_fill_bit_buffer(&mut $state, $get_buffer, $bits_left, $nbits) == 0 {
                $action;
            }
            $get_buffer = $state.get_buffer;
            $bits_left = $state.bits_left;
        }
    };
}

macro_rules! GET_BITS {
    ($nbits:expr, $get_buffer:ident, $bits_left:ident) => {{
        $bits_left -= $nbits;
        (($get_buffer >> $bits_left) as c_int) & ((1 << ($nbits)) - 1)
    }};
}

macro_rules! PEEK_BITS {
    ($nbits:expr, $get_buffer:ident, $bits_left:ident) => {
        (($get_buffer >> ($bits_left - ($nbits))) as c_int) & ((1 << ($nbits)) - 1)
    };
}

macro_rules! DROP_BITS {
    ($nbits:expr, $bits_left:ident) => {
        $bits_left -= $nbits
    };
}

/*
 * Code for extracting next Huffman-coded symbol from input bit stream.
 * Again, this is time-critical and we make the main paths be macros.
 *
 * We use a lookahead table to process codes of up to HUFF_LOOKAHEAD bits
 * without looping.  Usually, more than 95% of the Huffman codes will be 8
 * or fewer bits long.  The few overlength codes are handled with a loop,
 * which need not be inline code.
 *
 * Notes about the HUFF_DECODE macro:
 * 1. Near the end of the data segment, we may fail to get enough bits
 *    for a lookahead.  In that case, we do it the hard way.
 * 2. If the lookahead table contains no entry, the next code must be
 *    more than HUFF_LOOKAHEAD bits long.
 * 3. jpeg_huff_decode returns -1 if forced to suspend.
 */

macro_rules! HUFF_DECODE {
    ($result:ident, $state:ident, $htbl:expr, $failaction:expr, $get_buffer:ident, $bits_left:ident) => {{
        let mut nb: c_int = 0;
        let look: c_int;
        let mut slowlabel = false;
        if $bits_left < HUFF_LOOKAHEAD {
            if jpeg_fill_bit_buffer(&mut $state, $get_buffer, $bits_left, 0) == 0 {
                $failaction;
            }
            $get_buffer = $state.get_buffer;
            $bits_left = $state.bits_left;
            if $bits_left < HUFF_LOOKAHEAD {
                nb = 1;
                slowlabel = true;
            }
        }
        if !slowlabel {
            look = PEEK_BITS!(HUFF_LOOKAHEAD, $get_buffer, $bits_left);
            nb = (*$htbl).look_nbits[look as usize];
            if nb != 0 {
                DROP_BITS!(nb, $bits_left);
                $result = (*$htbl).look_sym[look as usize] as c_int;
            } else {
                nb = HUFF_LOOKAHEAD + 1;
                slowlabel = true;
            }
        }
        if slowlabel {
            $result = jpeg_huff_decode(&mut $state, $get_buffer, $bits_left, $htbl, nb);
            if $result < 0 {
                $failaction;
            }
            $get_buffer = $state.get_buffer;
            $bits_left = $state.bits_left;
        }
    }};
}

/* ---- jdhuff.c ---- */

/*
 * Expanded entropy decoder object for Huffman decoding.
 *
 * The savable_state subrecord contains fields that change within an MCU,
 * but must not be updated permanently until we complete the MCU.
 */

#[repr(C)]
#[derive(Copy, Clone)]
struct savable_state {
    last_dc_val: [c_int; MAX_COMPS_IN_SCAN as usize], /* last DC coef for each component */
}

#[repr(C)]
struct huff_entropy_decoder {
    pub_: jpeg_entropy_decoder, /* public fields */

    /* These fields are loaded into local variables at start of each MCU.
     * In case of suspension, we exit WITHOUT updating them.
     */
    bitstate: bitread_perm_state, /* Bit buffer at start of MCU */
    saved: savable_state,         /* Other state at start of MCU */

    /* These fields are NOT loaded into local working state. */
    restarts_to_go: c_uint, /* MCUs left in this restart interval */

    /* Pointers to derived tables (these workspaces have image lifespan) */
    dc_derived_tbls: [*mut d_derived_tbl; NUM_HUFF_TBLS as usize],
    ac_derived_tbls: [*mut d_derived_tbl; NUM_HUFF_TBLS as usize],
}

type huff_entropy_ptr = *mut huff_entropy_decoder;

/*
 * Initialize for a Huffman-compressed scan.
 */
unsafe extern "C" fn start_pass_huff_decoder(cinfo: j_decompress_ptr) {
    let entropy = (*cinfo).entropy as huff_entropy_ptr;
    let mut ci: c_int;
    let mut dctbl: c_int;
    let mut actbl: c_int;
    let mut compptr: *mut jpeg_component_info;

    /* Check that the scan parameters Ss, Se, Ah/Al are OK for sequential JPEG.
     * This ought to be an error condition, but we make it a warning because
     * there are some baseline files out there with all zeroes in these bytes.
     */
    if (*cinfo).Ss != 0 || (*cinfo).Se != DCTSIZE2 - 1 || (*cinfo).Ah != 0 || (*cinfo).Al != 0 {
        WARNMS!(cinfo, JWRN_NOT_SEQUENTIAL);
    }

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
        jpeg_make_d_derived_tbl(
            cinfo,
            (*cinfo).dc_huff_tbl_ptrs[dctbl as usize],
            &mut (*entropy).dc_derived_tbls[dctbl as usize],
        );
        jpeg_make_d_derived_tbl(
            cinfo,
            (*cinfo).ac_huff_tbl_ptrs[actbl as usize],
            &mut (*entropy).ac_derived_tbls[actbl as usize],
        );
        /* Initialize DC predictions to 0 */
        (*entropy).saved.last_dc_val[ci as usize] = 0;
        ci += 1;
    }

    /* Initialize bitread state variables */
    (*entropy).bitstate.bits_left = 0;
    (*entropy).bitstate.get_buffer = 0; /* unnecessary, but keeps Purify quiet */
    (*entropy).bitstate.printed_eod = FALSE;

    /* Initialize restart counter */
    (*entropy).restarts_to_go = (*cinfo).restart_interval;
}

/// Compute the derived values for a Huffman table.
/// Note this is also used by jdphuff.c.
#[no_mangle]
pub unsafe extern "C" fn jpeg_make_d_derived_tbl(
    cinfo: j_decompress_ptr,
    htbl: *mut JHUFF_TBL,
    pdtbl: *mut *mut d_derived_tbl,
) {
    let dtbl: *mut d_derived_tbl;
    let mut p: c_int;
    let mut i: c_int;
    let mut l: c_int;
    let mut si: c_int;
    let mut lookbits: c_int;
    let mut ctr: c_int;
    let mut huffsize: [i8; 257] = [0; 257];
    let mut huffcode: [c_uint; 257] = [0; 257];
    let mut code: c_uint;

    /* Allocate a workspace if we haven't already done so. */
    if (*pdtbl).is_null() {
        *pdtbl = ((*(*cinfo).mem).alloc_small.unwrap())(cinfo as j_common_ptr, JPOOL_IMAGE, SIZEOF::<d_derived_tbl>())
            as *mut d_derived_tbl;
    }
    dtbl = *pdtbl;
    (*dtbl).pub_ = htbl; /* fill in back link */

    /* Figure C.1: make table of Huffman code length for each symbol */
    /* Note that this is in code-length order. */

    p = 0;
    l = 1;
    while l <= 16 {
        i = 1;
        while i <= (*htbl).bits[l as usize] as c_int {
            huffsize[p as usize] = l as i8;
            p += 1;
            i += 1;
        }
        l += 1;
    }
    huffsize[p as usize] = 0;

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

    /* Figure F.15: generate decoding tables for bit-sequential decoding */

    p = 0;
    l = 1;
    while l <= 16 {
        if (*htbl).bits[l as usize] != 0 {
            (*dtbl).valptr[l as usize] = p; /* huffval[] index of 1st symbol of code length l */
            (*dtbl).mincode[l as usize] = huffcode[p as usize] as INT32; /* minimum code of length l */
            p += (*htbl).bits[l as usize] as c_int;
            (*dtbl).maxcode[l as usize] = huffcode[(p - 1) as usize] as INT32; /* maximum code of length l */
        } else {
            (*dtbl).maxcode[l as usize] = -1; /* -1 if no codes of this length */
        }
        l += 1;
    }
    (*dtbl).maxcode[17] = 0xFFFFF; /* ensures jpeg_huff_decode terminates */

    /* Compute lookahead tables to speed up decoding.
     * First we set all the table entries to 0, indicating "too long";
     * then we iterate through the Huffman codes that are short enough and
     * fill in all the entries that correspond to bit sequences starting
     * with that code.
     */

    MEMZERO((*dtbl).look_nbits.as_mut_ptr() as *mut c_void, SIZEOF::<[c_int; 1 << HUFF_LOOKAHEAD]>());

    p = 0;
    l = 1;
    while l <= HUFF_LOOKAHEAD {
        i = 1;
        while i <= (*htbl).bits[l as usize] as c_int {
            /* l = current code's length, p = its index in huffcode[] & huffval[]. */
            /* Not in the C: an over-subscribed code (see "Found in the C") */
            if huffcode[p as usize] >= (1 as c_uint) << l {
                ERREXIT!(cinfo, JERR_DHT_COUNTS);
                i += 1;
                p += 1;
                continue;
            }
            /* Generate left-justified code followed by all possible bit sequences */
            lookbits = (huffcode[p as usize] << (HUFF_LOOKAHEAD - l)) as c_int;
            ctr = 1 << (HUFF_LOOKAHEAD - l);
            while ctr > 0 {
                (*dtbl).look_nbits[lookbits as usize] = l;
                (*dtbl).look_sym[lookbits as usize] = (*htbl).huffval[p as usize];
                lookbits += 1;
                ctr -= 1;
            }
            i += 1;
            p += 1;
        }
        l += 1;
    }
}

/*
 * Out-of-line code for bit fetching (shared with jdphuff.c).
 * See jdhuff.h for info about usage.
 * Note: current values of get_buffer and bits_left are passed as parameters,
 * but are returned in the corresponding fields of the state struct.
 *
 * On most machines MIN_GET_BITS should be 25 to allow the full 32-bit width
 * of get_buffer to be used.  (On machines with wider words, an even larger
 * buffer could be used.)  However, on some machines 32-bit shifts are
 * quite slow and take time proportional to the number of places shifted.
 * (This is true with most PC compilers, for instance.)  In this case it may
 * be a win to set MIN_GET_BITS to the minimum value of 15.  This reduces the
 * average shift distance at the cost of more calls to jpeg_fill_bit_buffer.
 */

const MIN_GET_BITS: c_int = BIT_BUF_SIZE - 7;

/// Load up the bit buffer to a depth of at least nbits
#[no_mangle]
pub unsafe extern "C" fn jpeg_fill_bit_buffer(
    state: *mut bitread_working_state,
    mut get_buffer: bit_buf_type,
    mut bits_left: c_int,
    nbits: c_int,
) -> boolean {
    /* Copy heavily used state fields into locals (hopefully registers) */
    let mut next_input_byte: *const JOCTET = (*state).next_input_byte;
    let mut bytes_in_buffer: usize = (*state).bytes_in_buffer;
    let mut c: c_int;

    /* Attempt to load at least MIN_GET_BITS bits into get_buffer. */
    /* (It is assumed that no request will be for more than that many bits.) */

    'outer: while bits_left < MIN_GET_BITS {
        /* Attempt to read a byte */
        'load: {
            if (*state).unread_marker == 0 {
                if bytes_in_buffer == 0 {
                    if ((*(*(*state).cinfo).src).fill_input_buffer.unwrap())((*state).cinfo) == 0 {
                        return FALSE;
                    }
                    next_input_byte = (*(*(*state).cinfo).src).next_input_byte;
                    bytes_in_buffer = (*(*(*state).cinfo).src).bytes_in_buffer;
                }
                bytes_in_buffer -= 1;
                c = GETJOCTET(*next_input_byte) as c_int;
                next_input_byte = next_input_byte.add(1);

                /* If it's 0xFF, check and discard stuffed zero byte */
                if c != 0xFF {
                    break 'load;
                }
                loop {
                    if bytes_in_buffer == 0 {
                        if ((*(*(*state).cinfo).src).fill_input_buffer.unwrap())((*state).cinfo) == 0 {
                            return FALSE;
                        }
                        next_input_byte = (*(*(*state).cinfo).src).next_input_byte;
                        bytes_in_buffer = (*(*(*state).cinfo).src).bytes_in_buffer;
                    }
                    bytes_in_buffer -= 1;
                    c = GETJOCTET(*next_input_byte) as c_int;
                    next_input_byte = next_input_byte.add(1);
                    if c != 0xFF {
                        break;
                    }
                }

                if c == 0 {
                    /* Found FF/00, which represents an FF data byte */
                    c = 0xFF;
                    break 'load;
                }
                /* Oops, it's actually a marker indicating end of compressed data. */
                /* Better put it back for use later */
                (*state).unread_marker = c;
            }

            /* no_more_data: (can't advance past a marker) */
            /* There should be enough bits still left in the data segment; */
            /* if so, just break out of the outer while loop. */
            if bits_left >= nbits {
                break 'outer;
            }
            /* Uh-oh.  Report corrupted data to user and stuff zeroes into
             * the data stream, so that we can produce some kind of image.
             * Note that this code will be repeated for each byte demanded
             * for the rest of the segment.  We use a nonvolatile flag to ensure
             * that only one warning message appears.
             */
            if *(*state).printed_eod_ptr == 0 {
                WARNMS!((*state).cinfo, JWRN_HIT_MARKER);
                *(*state).printed_eod_ptr = TRUE;
            }
            c = 0; /* insert a zero byte into bit buffer */
        }

        /* OK, load c into get_buffer */
        get_buffer = (get_buffer << 8) | c as bit_buf_type;
        bits_left += 8;
    }

    /* Unload the local registers */
    (*state).next_input_byte = next_input_byte;
    (*state).bytes_in_buffer = bytes_in_buffer;
    (*state).get_buffer = get_buffer;
    (*state).bits_left = bits_left;

    TRUE
}

/// Out-of-line code for Huffman code decoding.
/// See jdhuff.h for info about usage.
#[no_mangle]
pub unsafe extern "C" fn jpeg_huff_decode(
    state: *mut bitread_working_state,
    mut get_buffer: bit_buf_type,
    mut bits_left: c_int,
    htbl: *mut d_derived_tbl,
    min_bits: c_int,
) -> c_int {
    let mut l: c_int = min_bits;
    let mut code: INT32;

    /* HUFF_DECODE has determined that the code is at least min_bits */
    /* bits long, so fetch that many bits in one swoop. */

    CHECK_BIT_BUFFER!(*state, l, return -1, get_buffer, bits_left);
    code = GET_BITS!(l, get_buffer, bits_left) as INT32;

    /* Collect the rest of the Huffman code one bit at a time. */
    /* This is per Figure F.16 in the JPEG spec. */

    while code > (*htbl).maxcode[l as usize] {
        code <<= 1;
        CHECK_BIT_BUFFER!(*state, 1, return -1, get_buffer, bits_left);
        code |= GET_BITS!(1, get_buffer, bits_left) as INT32;
        l += 1;
    }

    /* Unload the local registers */
    (*state).get_buffer = get_buffer;
    (*state).bits_left = bits_left;

    /* With garbage input we may reach the sentinel value l = 17. */

    if l > 16 {
        WARNMS!((*state).cinfo, JWRN_HUFF_BAD_CODE);
        return 0; /* fake a zero as the safest result */
    }

    let index: c_long = (*htbl).valptr[l as usize] as c_long + ((code - (*htbl).mincode[l as usize]) as c_int) as c_long;
    /* Not in the C: an index outside huffval[] (see "Found in the C") */
    const HUFFVAL_OFFSET: c_long = 17; /* offsetof(JHUFF_TBL, huffval) */
    if index < -HUFFVAL_OFFSET || index + HUFFVAL_OFFSET >= SIZEOF::<JHUFF_TBL>() as c_long {
        WARNMS!((*state).cinfo, JWRN_HUFF_BAD_CODE);
        return 0;
    }
    *((*htbl).pub_ as *const UINT8).offset((HUFFVAL_OFFSET + index) as isize) as c_int
}

/*
 * Figure F.12: extend sign bit.
 * On some machines, a shift and add will be faster than a table lookup.
 */

#[inline(always)]
fn HUFF_EXTEND(x: c_int, s: c_int) -> c_int {
    if x < extend_test[s as usize] {
        x + extend_offset[s as usize]
    } else {
        x
    }
}

static extend_test: [c_int; 16] = /* entry n is 2**(n-1) */
    [
        0, 0x0001, 0x0002, 0x0004, 0x0008, 0x0010, 0x0020, 0x0040, 0x0080, 0x0100, 0x0200, 0x0400, 0x0800, 0x1000,
        0x2000, 0x4000,
    ];

static extend_offset: [c_int; 16] = /* entry n is (-1 << n) + 1 */
    [
        0,
        ((-1) << 1) + 1,
        ((-1) << 2) + 1,
        ((-1) << 3) + 1,
        ((-1) << 4) + 1,
        ((-1) << 5) + 1,
        ((-1) << 6) + 1,
        ((-1) << 7) + 1,
        ((-1) << 8) + 1,
        ((-1) << 9) + 1,
        ((-1) << 10) + 1,
        ((-1) << 11) + 1,
        ((-1) << 12) + 1,
        ((-1) << 13) + 1,
        ((-1) << 14) + 1,
        ((-1) << 15) + 1,
    ];

/*
 * Check for a restart marker & resynchronize decoder.
 * Returns FALSE if must suspend.
 */
unsafe fn process_restart(cinfo: j_decompress_ptr) -> boolean {
    let entropy = (*cinfo).entropy as huff_entropy_ptr;
    let mut ci: c_int;

    /* Throw away any unused bits remaining in bit buffer; */
    /* include any full bytes in next_marker's count of discarded bytes */
    (*(*cinfo).marker).discarded_bytes =
        (*(*cinfo).marker).discarded_bytes.wrapping_add(((*entropy).bitstate.bits_left / 8) as c_uint);
    (*entropy).bitstate.bits_left = 0;

    /* Advance past the RSTn marker */
    if ((*(*cinfo).marker).read_restart_marker.unwrap())(cinfo) == 0 {
        return FALSE;
    }

    /* Re-initialize DC predictions to 0 */
    ci = 0;
    while ci < (*cinfo).comps_in_scan {
        (*entropy).saved.last_dc_val[ci as usize] = 0;
        ci += 1;
    }

    /* Reset restart counter */
    (*entropy).restarts_to_go = (*cinfo).restart_interval;

    /* Next segment can get another out-of-data warning */
    (*entropy).bitstate.printed_eod = FALSE;

    TRUE
}

/*
 * Decode and return one MCU's worth of Huffman-compressed coefficients.
 * The coefficients are reordered from zigzag order into natural array order,
 * but are not dequantized.
 *
 * The i'th block of the MCU is stored into the block pointed to by
 * MCU_data[i].  WE ASSUME THIS AREA HAS BEEN ZEROED BY THE CALLER.
 * (Wholesale zeroing is usually a little faster than retail...)
 *
 * Returns FALSE if data source requested suspension.  In that case no
 * changes have been made to permanent state.  (Exception: some output
 * coefficients may already have been assigned.  This is harmless for
 * this module, since we'll just re-assign them on the next call.)
 */
unsafe extern "C" fn decode_mcu(cinfo: j_decompress_ptr, MCU_data: *mut JBLOCKROW) -> boolean {
    let entropy = (*cinfo).entropy as huff_entropy_ptr;
    let mut s: c_int = 0;
    let mut k: c_int;
    let mut r: c_int;
    let mut blkn: c_int;
    let mut ci: c_int;
    let mut block: JBLOCKROW;
    /* BITREAD_STATE_VARS */
    let mut get_buffer: bit_buf_type;
    let mut bits_left: c_int;
    let mut br_state: bitread_working_state = std::mem::zeroed();
    let mut state: savable_state;
    let mut dctbl: *mut d_derived_tbl;
    let mut actbl: *mut d_derived_tbl;
    let mut compptr: *mut jpeg_component_info;

    /* Process restart marker if needed; may have to suspend */
    if (*cinfo).restart_interval != 0 {
        if (*entropy).restarts_to_go == 0 {
            if process_restart(cinfo) == 0 {
                return FALSE;
            }
        }
    }

    /* Load up working state */
    BITREAD_LOAD_STATE!(cinfo, (*entropy).bitstate, br_state, get_buffer, bits_left);
    state = (*entropy).saved; /* ASSIGN_STATE */

    /* Outer loop handles each block in the MCU */

    blkn = 0;
    while blkn < (*cinfo).blocks_in_MCU {
        block = *MCU_data.offset(blkn as isize);
        ci = (*cinfo).MCU_membership[blkn as usize];
        compptr = (*cinfo).cur_comp_info[ci as usize];
        dctbl = (*entropy).dc_derived_tbls[(*compptr).dc_tbl_no as usize];
        actbl = (*entropy).ac_derived_tbls[(*compptr).ac_tbl_no as usize];

        /* Decode a single block's worth of coefficients */

        /* Section F.2.2.1: decode the DC coefficient difference */
        HUFF_DECODE!(s, br_state, dctbl, return FALSE, get_buffer, bits_left);
        if s != 0 {
            CHECK_BIT_BUFFER!(br_state, s, return FALSE, get_buffer, bits_left);
            /* Not in the C: a DC symbol above 15 (see "Found in the C") */
            if s > 15 {
                ERREXIT!(cinfo, JERR_DHT_COUNTS);
                s = 0;
            } else {
                r = GET_BITS!(s, get_buffer, bits_left);
                s = HUFF_EXTEND(r, s);
            }
        }

        /* Shortcut if component's values are not interesting */
        let skip_ACs = (*compptr).component_needed == 0;

        if !skip_ACs {
            /* Convert DC difference to actual value, update last_dc_val */
            s = s.wrapping_add(state.last_dc_val[ci as usize]);
            state.last_dc_val[ci as usize] = s;
            /* Output the DC coefficient (assumes jpeg_natural_order[0] = 0) */
            (*block)[0] = s as JCOEF;
        }

        /* Do we need to decode the AC coefficients for this component? */
        if !skip_ACs && (*compptr).DCT_scaled_size > 1 {
            /* Section F.2.2.2: decode the AC coefficients */
            /* Since zeroes are skipped, output area must be cleared beforehand */
            k = 1;
            while k < DCTSIZE2 {
                HUFF_DECODE!(s, br_state, actbl, return FALSE, get_buffer, bits_left);

                r = s >> 4;
                s &= 15;

                if s != 0 {
                    k += r;
                    CHECK_BIT_BUFFER!(br_state, s, return FALSE, get_buffer, bits_left);
                    r = GET_BITS!(s, get_buffer, bits_left);
                    s = HUFF_EXTEND(r, s);
                    /* Output coefficient in natural (dezigzagged) order.
                     * Note: the extra entries in jpeg_natural_order[] will save us
                     * if k >= DCTSIZE2, which could happen if the data is corrupted.
                     */
                    (*block)[jpeg_natural_order[k as usize] as usize] = s as JCOEF;
                } else {
                    if r != 15 {
                        break;
                    }
                    k += 15;
                }
                k += 1;
            }
        } else {
            /* skip_ACs: */
            /* Section F.2.2.2: decode the AC coefficients */
            /* In this path we just discard the values */
            k = 1;
            while k < DCTSIZE2 {
                HUFF_DECODE!(s, br_state, actbl, return FALSE, get_buffer, bits_left);

                r = s >> 4;
                s &= 15;

                if s != 0 {
                    k += r;
                    CHECK_BIT_BUFFER!(br_state, s, return FALSE, get_buffer, bits_left);
                    DROP_BITS!(s, bits_left);
                } else {
                    if r != 15 {
                        break;
                    }
                    k += 15;
                }
                k += 1;
            }
        }
        blkn += 1;
    }

    /* Completed MCU, so update state */
    BITREAD_SAVE_STATE!(cinfo, (*entropy).bitstate, br_state, get_buffer, bits_left);
    (*entropy).saved = state; /* ASSIGN_STATE */

    /* Account for restart interval (no-op if not using restarts) */
    (*entropy).restarts_to_go = (*entropy).restarts_to_go.wrapping_sub(1);

    TRUE
}

/*
 * Module initialization routine for Huffman entropy decoding.
 */
#[no_mangle]
pub unsafe extern "C" fn jinit_huff_decoder(cinfo: j_decompress_ptr) {
    let entropy: huff_entropy_ptr;
    let mut i: c_int;

    entropy = ((*(*cinfo).mem).alloc_small.unwrap())(
        cinfo as j_common_ptr,
        JPOOL_IMAGE,
        SIZEOF::<huff_entropy_decoder>(),
    ) as huff_entropy_ptr;
    (*cinfo).entropy = entropy as *mut jpeg_entropy_decoder;
    (*entropy).pub_.start_pass = Some(start_pass_huff_decoder);
    (*entropy).pub_.decode_mcu = Some(decode_mcu);

    /* Mark tables unallocated */
    i = 0;
    while i < NUM_HUFF_TBLS {
        (*entropy).ac_derived_tbls[i as usize] = std::ptr::null_mut();
        (*entropy).dc_derived_tbls[i as usize] = std::ptr::null_mut();
        i += 1;
    }
}
