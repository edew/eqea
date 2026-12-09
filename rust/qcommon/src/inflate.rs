//! The inflate that unzip.c embeds: zlib 1.1.3's inflate.c, infblock.c,
//! infcodes.c, inffast.c, inftrees.c and infutil.c, Copyright (C) 1995-1998
//! Jean-loup Gailly and Mark Adler, under the zlib licence, which allows this
//! use. The port keeps the C's structures (with the C layout, allocated in
//! the zone through Z_Malloc as the C's zcalloc does), its pointers and its
//! order of work, so it reads the same input and writes the same output as
//! the C for any stream, broken ones included.
//!
//! Where it differs:
//! - Only raw deflate (inflateInit2 with negative window bits) is ported:
//!   unzip opens nothing else. The zlib header and adler32 check states
//!   are not, and a non-negative window size is Z_STREAM_ERROR.
//! - When building a dynamic block's trees runs out of table space
//!   (Z_MEM_ERROR, reachable only by a corrupt stream), the C frees the
//!   code lengths but stays in DTREE, so the next call reads them freed and
//!   the end frees them again. The port goes to BAD instead.
//! - When the codes end with a whole byte still in the bit buffer, the C
//!   hands the byte back by stepping the input pointer back one. If a new
//!   read buffer was loaded since that byte was read, the step lands on the
//!   byte before the buffer (the zone block header, always 0, so the bit
//!   buffer is unchanged). The port does the same read.

#![allow(unused_macros)] // inflate_io! declares all the C macros in each function

use std::ffi::{c_int, c_uint, c_ulong, c_void};
use std::mem::size_of;
use std::ptr::{copy_nonoverlapping, null, null_mut};

use crate::common::Z_Free;
use crate::sys::{internal_state, z_stream};

extern "C" {
    fn Z_Malloc(size: c_int) -> *mut c_void;
}

pub const Z_OK: c_int = 0;
pub const Z_STREAM_END: c_int = 1;
pub const Z_STREAM_ERROR: c_int = -2;
pub const Z_DATA_ERROR: c_int = -3;
pub const Z_MEM_ERROR: c_int = -4;
pub const Z_BUF_ERROR: c_int = -5;
pub const Z_SYNC_FLUSH: c_int = 2;
pub const Z_FINISH: c_int = 4;
pub const MAX_WBITS: c_int = 15;

/// inflate_huft: a Huffman table entry. The C's union pads exop and bits
/// to a uInt.
#[repr(C)]
#[derive(Clone, Copy)]
struct Huft {
    exop: u8,
    bits: u8,
    pad: u16,
    base: u32,
}

const fn h(exop: u8, bits: u8, base: u32) -> Huft {
    Huft { exop, bits, pad: 0, base }
}

/// The most table entries a dynamic block may use.
const MANY: u32 = 1440;
const BMAX: usize = 15;

/// Order of the bit length code lengths.
static BORDER: [u32; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

static INFLATE_MASK: [u32; 17] = [
    0x0000, 0x0001, 0x0003, 0x0007, 0x000f, 0x001f, 0x003f, 0x007f, 0x00ff, 0x01ff, 0x03ff, 0x07ff, 0x0fff,
    0x1fff, 0x3fff, 0x7fff, 0xffff,
];

/// Copy lengths for literal codes 257..285.
static CPLENS: [u32; 31] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195,
    227, 258, 0, 0,
];
/// Extra bits for literal codes 257..285 (112 is invalid).
static CPLEXT: [u32; 31] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0, 112, 112,
];
/// Copy offsets for distance codes 0..29.
static CPDIST: [u32; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073,
    4097, 6145, 8193, 12289, 16385, 24577,
];
/// Extra bits for distance codes.
static CPDEXT: [u32; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13,
];

const FIXED_BL: u32 = 9;
const FIXED_BD: u32 = 5;
static FIXED_TL: [Huft; 512] = [
    h(96, 7, 256), h(0, 8, 80), h(0, 8, 16), h(84, 8, 115), h(82, 7, 31), h(0, 8, 112),
    h(0, 8, 48), h(0, 9, 192), h(80, 7, 10), h(0, 8, 96), h(0, 8, 32), h(0, 9, 160), h(0, 8, 0),
    h(0, 8, 128), h(0, 8, 64), h(0, 9, 224), h(80, 7, 6), h(0, 8, 88), h(0, 8, 24),
    h(0, 9, 144), h(83, 7, 59), h(0, 8, 120), h(0, 8, 56), h(0, 9, 208), h(81, 7, 17),
    h(0, 8, 104), h(0, 8, 40), h(0, 9, 176), h(0, 8, 8), h(0, 8, 136), h(0, 8, 72),
    h(0, 9, 240), h(80, 7, 4), h(0, 8, 84), h(0, 8, 20), h(85, 8, 227), h(83, 7, 43),
    h(0, 8, 116), h(0, 8, 52), h(0, 9, 200), h(81, 7, 13), h(0, 8, 100), h(0, 8, 36),
    h(0, 9, 168), h(0, 8, 4), h(0, 8, 132), h(0, 8, 68), h(0, 9, 232), h(80, 7, 8), h(0, 8, 92),
    h(0, 8, 28), h(0, 9, 152), h(84, 7, 83), h(0, 8, 124), h(0, 8, 60), h(0, 9, 216),
    h(82, 7, 23), h(0, 8, 108), h(0, 8, 44), h(0, 9, 184), h(0, 8, 12), h(0, 8, 140),
    h(0, 8, 76), h(0, 9, 248), h(80, 7, 3), h(0, 8, 82), h(0, 8, 18), h(85, 8, 163),
    h(83, 7, 35), h(0, 8, 114), h(0, 8, 50), h(0, 9, 196), h(81, 7, 11), h(0, 8, 98),
    h(0, 8, 34), h(0, 9, 164), h(0, 8, 2), h(0, 8, 130), h(0, 8, 66), h(0, 9, 228), h(80, 7, 7),
    h(0, 8, 90), h(0, 8, 26), h(0, 9, 148), h(84, 7, 67), h(0, 8, 122), h(0, 8, 58),
    h(0, 9, 212), h(82, 7, 19), h(0, 8, 106), h(0, 8, 42), h(0, 9, 180), h(0, 8, 10),
    h(0, 8, 138), h(0, 8, 74), h(0, 9, 244), h(80, 7, 5), h(0, 8, 86), h(0, 8, 22),
    h(192, 8, 0), h(83, 7, 51), h(0, 8, 118), h(0, 8, 54), h(0, 9, 204), h(81, 7, 15),
    h(0, 8, 102), h(0, 8, 38), h(0, 9, 172), h(0, 8, 6), h(0, 8, 134), h(0, 8, 70),
    h(0, 9, 236), h(80, 7, 9), h(0, 8, 94), h(0, 8, 30), h(0, 9, 156), h(84, 7, 99),
    h(0, 8, 126), h(0, 8, 62), h(0, 9, 220), h(82, 7, 27), h(0, 8, 110), h(0, 8, 46),
    h(0, 9, 188), h(0, 8, 14), h(0, 8, 142), h(0, 8, 78), h(0, 9, 252), h(96, 7, 256),
    h(0, 8, 81), h(0, 8, 17), h(85, 8, 131), h(82, 7, 31), h(0, 8, 113), h(0, 8, 49),
    h(0, 9, 194), h(80, 7, 10), h(0, 8, 97), h(0, 8, 33), h(0, 9, 162), h(0, 8, 1),
    h(0, 8, 129), h(0, 8, 65), h(0, 9, 226), h(80, 7, 6), h(0, 8, 89), h(0, 8, 25),
    h(0, 9, 146), h(83, 7, 59), h(0, 8, 121), h(0, 8, 57), h(0, 9, 210), h(81, 7, 17),
    h(0, 8, 105), h(0, 8, 41), h(0, 9, 178), h(0, 8, 9), h(0, 8, 137), h(0, 8, 73),
    h(0, 9, 242), h(80, 7, 4), h(0, 8, 85), h(0, 8, 21), h(80, 8, 258), h(83, 7, 43),
    h(0, 8, 117), h(0, 8, 53), h(0, 9, 202), h(81, 7, 13), h(0, 8, 101), h(0, 8, 37),
    h(0, 9, 170), h(0, 8, 5), h(0, 8, 133), h(0, 8, 69), h(0, 9, 234), h(80, 7, 8), h(0, 8, 93),
    h(0, 8, 29), h(0, 9, 154), h(84, 7, 83), h(0, 8, 125), h(0, 8, 61), h(0, 9, 218),
    h(82, 7, 23), h(0, 8, 109), h(0, 8, 45), h(0, 9, 186), h(0, 8, 13), h(0, 8, 141),
    h(0, 8, 77), h(0, 9, 250), h(80, 7, 3), h(0, 8, 83), h(0, 8, 19), h(85, 8, 195),
    h(83, 7, 35), h(0, 8, 115), h(0, 8, 51), h(0, 9, 198), h(81, 7, 11), h(0, 8, 99),
    h(0, 8, 35), h(0, 9, 166), h(0, 8, 3), h(0, 8, 131), h(0, 8, 67), h(0, 9, 230), h(80, 7, 7),
    h(0, 8, 91), h(0, 8, 27), h(0, 9, 150), h(84, 7, 67), h(0, 8, 123), h(0, 8, 59),
    h(0, 9, 214), h(82, 7, 19), h(0, 8, 107), h(0, 8, 43), h(0, 9, 182), h(0, 8, 11),
    h(0, 8, 139), h(0, 8, 75), h(0, 9, 246), h(80, 7, 5), h(0, 8, 87), h(0, 8, 23),
    h(192, 8, 0), h(83, 7, 51), h(0, 8, 119), h(0, 8, 55), h(0, 9, 206), h(81, 7, 15),
    h(0, 8, 103), h(0, 8, 39), h(0, 9, 174), h(0, 8, 7), h(0, 8, 135), h(0, 8, 71),
    h(0, 9, 238), h(80, 7, 9), h(0, 8, 95), h(0, 8, 31), h(0, 9, 158), h(84, 7, 99),
    h(0, 8, 127), h(0, 8, 63), h(0, 9, 222), h(82, 7, 27), h(0, 8, 111), h(0, 8, 47),
    h(0, 9, 190), h(0, 8, 15), h(0, 8, 143), h(0, 8, 79), h(0, 9, 254), h(96, 7, 256),
    h(0, 8, 80), h(0, 8, 16), h(84, 8, 115), h(82, 7, 31), h(0, 8, 112), h(0, 8, 48),
    h(0, 9, 193), h(80, 7, 10), h(0, 8, 96), h(0, 8, 32), h(0, 9, 161), h(0, 8, 0),
    h(0, 8, 128), h(0, 8, 64), h(0, 9, 225), h(80, 7, 6), h(0, 8, 88), h(0, 8, 24),
    h(0, 9, 145), h(83, 7, 59), h(0, 8, 120), h(0, 8, 56), h(0, 9, 209), h(81, 7, 17),
    h(0, 8, 104), h(0, 8, 40), h(0, 9, 177), h(0, 8, 8), h(0, 8, 136), h(0, 8, 72),
    h(0, 9, 241), h(80, 7, 4), h(0, 8, 84), h(0, 8, 20), h(85, 8, 227), h(83, 7, 43),
    h(0, 8, 116), h(0, 8, 52), h(0, 9, 201), h(81, 7, 13), h(0, 8, 100), h(0, 8, 36),
    h(0, 9, 169), h(0, 8, 4), h(0, 8, 132), h(0, 8, 68), h(0, 9, 233), h(80, 7, 8), h(0, 8, 92),
    h(0, 8, 28), h(0, 9, 153), h(84, 7, 83), h(0, 8, 124), h(0, 8, 60), h(0, 9, 217),
    h(82, 7, 23), h(0, 8, 108), h(0, 8, 44), h(0, 9, 185), h(0, 8, 12), h(0, 8, 140),
    h(0, 8, 76), h(0, 9, 249), h(80, 7, 3), h(0, 8, 82), h(0, 8, 18), h(85, 8, 163),
    h(83, 7, 35), h(0, 8, 114), h(0, 8, 50), h(0, 9, 197), h(81, 7, 11), h(0, 8, 98),
    h(0, 8, 34), h(0, 9, 165), h(0, 8, 2), h(0, 8, 130), h(0, 8, 66), h(0, 9, 229), h(80, 7, 7),
    h(0, 8, 90), h(0, 8, 26), h(0, 9, 149), h(84, 7, 67), h(0, 8, 122), h(0, 8, 58),
    h(0, 9, 213), h(82, 7, 19), h(0, 8, 106), h(0, 8, 42), h(0, 9, 181), h(0, 8, 10),
    h(0, 8, 138), h(0, 8, 74), h(0, 9, 245), h(80, 7, 5), h(0, 8, 86), h(0, 8, 22),
    h(192, 8, 0), h(83, 7, 51), h(0, 8, 118), h(0, 8, 54), h(0, 9, 205), h(81, 7, 15),
    h(0, 8, 102), h(0, 8, 38), h(0, 9, 173), h(0, 8, 6), h(0, 8, 134), h(0, 8, 70),
    h(0, 9, 237), h(80, 7, 9), h(0, 8, 94), h(0, 8, 30), h(0, 9, 157), h(84, 7, 99),
    h(0, 8, 126), h(0, 8, 62), h(0, 9, 221), h(82, 7, 27), h(0, 8, 110), h(0, 8, 46),
    h(0, 9, 189), h(0, 8, 14), h(0, 8, 142), h(0, 8, 78), h(0, 9, 253), h(96, 7, 256),
    h(0, 8, 81), h(0, 8, 17), h(85, 8, 131), h(82, 7, 31), h(0, 8, 113), h(0, 8, 49),
    h(0, 9, 195), h(80, 7, 10), h(0, 8, 97), h(0, 8, 33), h(0, 9, 163), h(0, 8, 1),
    h(0, 8, 129), h(0, 8, 65), h(0, 9, 227), h(80, 7, 6), h(0, 8, 89), h(0, 8, 25),
    h(0, 9, 147), h(83, 7, 59), h(0, 8, 121), h(0, 8, 57), h(0, 9, 211), h(81, 7, 17),
    h(0, 8, 105), h(0, 8, 41), h(0, 9, 179), h(0, 8, 9), h(0, 8, 137), h(0, 8, 73),
    h(0, 9, 243), h(80, 7, 4), h(0, 8, 85), h(0, 8, 21), h(80, 8, 258), h(83, 7, 43),
    h(0, 8, 117), h(0, 8, 53), h(0, 9, 203), h(81, 7, 13), h(0, 8, 101), h(0, 8, 37),
    h(0, 9, 171), h(0, 8, 5), h(0, 8, 133), h(0, 8, 69), h(0, 9, 235), h(80, 7, 8), h(0, 8, 93),
    h(0, 8, 29), h(0, 9, 155), h(84, 7, 83), h(0, 8, 125), h(0, 8, 61), h(0, 9, 219),
    h(82, 7, 23), h(0, 8, 109), h(0, 8, 45), h(0, 9, 187), h(0, 8, 13), h(0, 8, 141),
    h(0, 8, 77), h(0, 9, 251), h(80, 7, 3), h(0, 8, 83), h(0, 8, 19), h(85, 8, 195),
    h(83, 7, 35), h(0, 8, 115), h(0, 8, 51), h(0, 9, 199), h(81, 7, 11), h(0, 8, 99),
    h(0, 8, 35), h(0, 9, 167), h(0, 8, 3), h(0, 8, 131), h(0, 8, 67), h(0, 9, 231), h(80, 7, 7),
    h(0, 8, 91), h(0, 8, 27), h(0, 9, 151), h(84, 7, 67), h(0, 8, 123), h(0, 8, 59),
    h(0, 9, 215), h(82, 7, 19), h(0, 8, 107), h(0, 8, 43), h(0, 9, 183), h(0, 8, 11),
    h(0, 8, 139), h(0, 8, 75), h(0, 9, 247), h(80, 7, 5), h(0, 8, 87), h(0, 8, 23),
    h(192, 8, 0), h(83, 7, 51), h(0, 8, 119), h(0, 8, 55), h(0, 9, 207), h(81, 7, 15),
    h(0, 8, 103), h(0, 8, 39), h(0, 9, 175), h(0, 8, 7), h(0, 8, 135), h(0, 8, 71),
    h(0, 9, 239), h(80, 7, 9), h(0, 8, 95), h(0, 8, 31), h(0, 9, 159), h(84, 7, 99),
    h(0, 8, 127), h(0, 8, 63), h(0, 9, 223), h(82, 7, 27), h(0, 8, 111), h(0, 8, 47),
    h(0, 9, 191), h(0, 8, 15), h(0, 8, 143), h(0, 8, 79), h(0, 9, 255),
];

static FIXED_TD: [Huft; 32] = [
    h(80, 5, 1), h(87, 5, 257), h(83, 5, 17), h(91, 5, 4097), h(81, 5, 5), h(89, 5, 1025),
    h(85, 5, 65), h(93, 5, 16385), h(80, 5, 3), h(88, 5, 513), h(84, 5, 33), h(92, 5, 8193),
    h(82, 5, 9), h(90, 5, 2049), h(86, 5, 129), h(192, 5, 24577), h(80, 5, 2), h(87, 5, 385),
    h(83, 5, 25), h(91, 5, 6145), h(81, 5, 7), h(89, 5, 1537), h(85, 5, 97), h(93, 5, 24577),
    h(80, 5, 4), h(88, 5, 769), h(84, 5, 49), h(92, 5, 12289), h(82, 5, 13), h(90, 5, 3073),
    h(86, 5, 193), h(192, 5, 24577),
];

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // zeroed memory starts in Type
enum BlockMode {
    Type,
    Lens,
    Stored,
    Table,
    Btree,
    Dtree,
    Codes,
    Dry,
    Done,
    Bad,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Trees {
    table: u32,
    index: u32,
    blens: *mut u32,
    bb: u32,
    tb: *mut Huft,
}

#[repr(C)]
union BlocksSub {
    left: u32,
    trees: Trees,
    codes: *mut Codes,
}

/// inflate_blocks_state.
#[repr(C)]
struct Blocks {
    mode: BlockMode,
    sub: BlocksSub,
    last: u32,
    bitk: u32,
    bitb: c_ulong,
    hufts: *mut Huft,
    window: *mut u8,
    end: *mut u8,
    read: *mut u8,
    write: *mut u8,
    /// Always NULL: raw deflate has no check.
    checkfn: *const c_void,
    check: c_ulong,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum CodesMode {
    Start,
    Len,
    LenExt,
    Dist,
    DistExt,
    Copy,
    Lit,
    Wash,
    End,
    BadCode,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Code {
    tree: *const Huft,
    need: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CopyInfo {
    get: u32,
    dist: u32,
}

#[repr(C)]
union CodesSub {
    code: Code,
    lit: u32,
    copy: CopyInfo,
}

/// inflate_codes_state.
#[repr(C)]
struct Codes {
    mode: CodesMode,
    len: u32,
    sub: CodesSub,
    lbits: u8,
    dbits: u8,
    ltree: *const Huft,
    dtree: *const Huft,
}

const IM_METHOD: c_int = 0;
const IM_BLOCKS: c_int = 7;
const IM_DONE: c_int = 12;
const IM_BAD: c_int = 13;

/// internal_state: the inflate mode, then the C's union of method byte,
/// check values and sync marker.
#[repr(C)]
struct InternalState {
    mode: c_int,
    sub: [c_ulong; 2],
    nowrap: c_int,
    wbits: u32,
    blocks: *mut Blocks,
}

unsafe extern "C" fn zcalloc(_opaque: *mut c_void, items: c_uint, size: c_uint) -> *mut c_void {
    Z_Malloc(items.wrapping_mul(size) as c_int)
}

unsafe extern "C" fn zcfree(_opaque: *mut c_void, ptr: *mut c_void) {
    Z_Free(ptr);
}

unsafe fn zalloc(z: *mut z_stream, items: usize, size: usize) -> *mut c_void {
    ((*z).zalloc.unwrap())((*z).opaque as *mut c_void, items as c_uint, size as c_uint)
}

unsafe fn zfree<T>(z: *mut z_stream, addr: *mut T) {
    ((*z).zfree.unwrap())((*z).opaque as *mut c_void, addr as *mut c_void);
}

unsafe fn state(z: *mut z_stream) -> *mut InternalState {
    (*z).state as *mut InternalState
}

// ---- infblock.c ----

unsafe fn inflate_blocks_reset(s: *mut Blocks, z: *mut z_stream, c: *mut c_ulong) {
    if !c.is_null() {
        *c = (*s).check;
    }
    if (*s).mode == BlockMode::Btree || (*s).mode == BlockMode::Dtree {
        zfree(z, (*s).sub.trees.blens);
    }
    if (*s).mode == BlockMode::Codes {
        inflate_codes_free((*s).sub.codes, z);
    }
    (*s).mode = BlockMode::Type;
    (*s).bitk = 0;
    (*s).bitb = 0;
    (*s).write = (*s).window;
    (*s).read = (*s).window;
}

unsafe fn inflate_blocks_new(z: *mut z_stream, w: u32) -> *mut Blocks {
    let s = zalloc(z, 1, size_of::<Blocks>()) as *mut Blocks;
    if s.is_null() {
        return s;
    }
    (*s).hufts = zalloc(z, size_of::<Huft>(), MANY as usize) as *mut Huft;
    if (*s).hufts.is_null() {
        zfree(z, s);
        return null_mut();
    }
    (*s).window = zalloc(z, 1, w as usize) as *mut u8;
    if (*s).window.is_null() {
        zfree(z, (*s).hufts);
        zfree(z, s);
        return null_mut();
    }
    (*s).end = (*s).window.add(w as usize);
    (*s).checkfn = null();
    (*s).mode = BlockMode::Type;
    inflate_blocks_reset(s, z, null_mut());
    s
}

unsafe fn inflate_blocks_free(s: *mut Blocks, z: *mut z_stream) -> c_int {
    inflate_blocks_reset(s, z, null_mut());
    zfree(z, (*s).window);
    zfree(z, (*s).hufts);
    zfree(z, s);
    Z_OK
}

/// The input, output and bit buffer macros of infutil.h, over the locals
/// of the function they are declared in.
macro_rules! inflate_io {
    ($s:ident, $z:ident, $r:ident, $b:ident, $k:ident, $p:ident, $n:ident, $q:ident, $m:ident) => {
        macro_rules! updbits {
            () => {
                (*$s).bitb = $b;
                (*$s).bitk = $k;
            };
        }
        macro_rules! updin {
            () => {
                (*$z).avail_in = $n;
                (*$z).total_in = (*$z).total_in.wrapping_add($p.offset_from((*$z).next_in) as c_ulong);
                (*$z).next_in = $p;
            };
        }
        macro_rules! updout {
            () => {
                (*$s).write = $q;
            };
        }
        macro_rules! update {
            () => {
                updbits!();
                updin!();
                updout!();
            };
        }
        macro_rules! leave {
            () => {{
                update!();
                return inflate_flush($s, $z, $r);
            }};
        }
        macro_rules! loadin {
            () => {
                $p = (*$z).next_in;
                $n = (*$z).avail_in;
                $b = (*$s).bitb;
                $k = (*$s).bitk;
            };
        }
        macro_rules! needbyte {
            () => {
                if $n != 0 {
                    $r = Z_OK;
                } else {
                    leave!()
                }
            };
        }
        macro_rules! nextbyte {
            () => {{
                $n -= 1;
                let v = *$p;
                $p = $p.add(1);
                v
            }};
        }
        macro_rules! needbits {
            ($j:expr) => {
                while $k < ($j) {
                    needbyte!();
                    $b |= (nextbyte!() as c_ulong) << $k;
                    $k += 8;
                }
            };
        }
        macro_rules! dumpbits {
            ($j:expr) => {
                let j: u32 = $j as u32;
                $b >>= j;
                $k -= j;
            };
        }
        macro_rules! wavail {
            () => {
                (if $q < (*$s).read { (*$s).read.offset_from($q) - 1 } else { (*$s).end.offset_from($q) }) as u32
            };
        }
        macro_rules! loadout {
            () => {
                $q = (*$s).write;
                $m = wavail!();
            };
        }
        macro_rules! wrap {
            () => {
                if $q == (*$s).end && (*$s).read != (*$s).window {
                    $q = (*$s).window;
                    $m = wavail!();
                }
            };
        }
        macro_rules! flush {
            () => {
                updout!();
                $r = inflate_flush($s, $z, $r);
                loadout!();
            };
        }
        macro_rules! needout {
            () => {
                if $m == 0 {
                    wrap!();
                    if $m == 0 {
                        flush!();
                        wrap!();
                        if $m == 0 {
                            leave!()
                        }
                    }
                }
                $r = Z_OK;
            };
        }
        macro_rules! outbyte {
            ($a:expr) => {
                *$q = ($a) as u8;
                $q = $q.add(1);
                $m -= 1;
            };
        }
        macro_rules! load {
            () => {
                loadin!();
                loadout!();
            };
        }
    };
}

unsafe fn inflate_blocks(s: *mut Blocks, z: *mut z_stream, mut r: c_int) -> c_int {
    let mut t: u32;
    let mut b: c_ulong;
    let mut k: u32;
    let mut p: *mut u8;
    let mut n: u32;
    let mut q: *mut u8;
    let mut m: u32;
    inflate_io!(s, z, r, b, k, p, n, q, m);

    load!();
    loop {
        match (*s).mode {
            BlockMode::Type => {
                needbits!(3);
                t = b as u32 & 7;
                (*s).last = t & 1;
                match t >> 1 {
                    0 => {
                        // stored: go to the byte boundary, then the length
                        dumpbits!(3);
                        t = k & 7;
                        dumpbits!(t);
                        (*s).mode = BlockMode::Lens;
                    }
                    1 => {
                        let (mut bl, mut bd) = (0u32, 0u32);
                        let (mut tl, mut td) = (null::<Huft>(), null::<Huft>());
                        inflate_trees_fixed(&mut bl, &mut bd, &mut tl, &mut td);
                        (*s).sub.codes = inflate_codes_new(bl, bd, tl, td, z);
                        if (*s).sub.codes.is_null() {
                            r = Z_MEM_ERROR;
                            leave!()
                        }
                        dumpbits!(3);
                        (*s).mode = BlockMode::Codes;
                    }
                    2 => {
                        dumpbits!(3);
                        (*s).mode = BlockMode::Table;
                    }
                    _ => {
                        dumpbits!(3);
                        (*s).mode = BlockMode::Bad;
                        r = Z_DATA_ERROR;
                        leave!()
                    }
                }
            }
            BlockMode::Lens => {
                needbits!(32);
                if ((!b) >> 16) & 0xffff != b & 0xffff {
                    (*s).mode = BlockMode::Bad;
                    r = Z_DATA_ERROR;
                    leave!()
                }
                (*s).sub.left = b as u32 & 0xffff;
                b = 0;
                k = 0;
                (*s).mode = if (*s).sub.left != 0 {
                    BlockMode::Stored
                } else if (*s).last != 0 {
                    BlockMode::Dry
                } else {
                    BlockMode::Type
                };
            }
            BlockMode::Stored => {
                if n == 0 {
                    leave!()
                }
                needout!();
                t = (*s).sub.left;
                if t > n {
                    t = n;
                }
                if t > m {
                    t = m;
                }
                copy_nonoverlapping(p, q, t as usize);
                p = p.add(t as usize);
                n -= t;
                q = q.add(t as usize);
                m -= t;
                (*s).sub.left -= t;
                if (*s).sub.left != 0 {
                    continue;
                }
                (*s).mode = if (*s).last != 0 { BlockMode::Dry } else { BlockMode::Type };
            }
            BlockMode::Table => {
                needbits!(14);
                t = b as u32 & 0x3fff;
                (*s).sub.trees.table = t;
                if (t & 0x1f) > 29 || ((t >> 5) & 0x1f) > 29 {
                    (*s).mode = BlockMode::Bad;
                    r = Z_DATA_ERROR;
                    leave!()
                }
                t = 258 + (t & 0x1f) + ((t >> 5) & 0x1f);
                (*s).sub.trees.blens = zalloc(z, t as usize, size_of::<u32>()) as *mut u32;
                if (*s).sub.trees.blens.is_null() {
                    r = Z_MEM_ERROR;
                    leave!()
                }
                dumpbits!(14);
                (*s).sub.trees.index = 0;
                (*s).mode = BlockMode::Btree;
            }
            BlockMode::Btree => {
                while (*s).sub.trees.index < 4 + ((*s).sub.trees.table >> 10) {
                    needbits!(3);
                    let i = (*s).sub.trees.index;
                    (*s).sub.trees.index += 1;
                    *(*s).sub.trees.blens.add(BORDER[i as usize] as usize) = b as u32 & 7;
                    dumpbits!(3);
                }
                while (*s).sub.trees.index < 19 {
                    let i = (*s).sub.trees.index;
                    (*s).sub.trees.index += 1;
                    *(*s).sub.trees.blens.add(BORDER[i as usize] as usize) = 0;
                }
                (*s).sub.trees.bb = 7;
                let rt = inflate_trees_bits(
                    (*s).sub.trees.blens,
                    &mut (*s).sub.trees.bb,
                    &mut (*s).sub.trees.tb,
                    (*s).hufts,
                    z,
                );
                if rt != Z_OK {
                    zfree(z, (*s).sub.trees.blens);
                    r = rt;
                    // the C stays in BTREE, holding the freed lengths, on
                    // anything but Z_DATA_ERROR; only Z_DATA_ERROR can
                    // happen for the bit length tree
                    (*s).mode = BlockMode::Bad;
                    leave!()
                }
                (*s).sub.trees.index = 0;
                (*s).mode = BlockMode::Dtree;
            }
            BlockMode::Dtree => {
                loop {
                    t = (*s).sub.trees.table;
                    if (*s).sub.trees.index >= 258 + (t & 0x1f) + ((t >> 5) & 0x1f) {
                        break;
                    }
                    t = (*s).sub.trees.bb;
                    needbits!(t);
                    let hh = (*s).sub.trees.tb.add((b as u32 & INFLATE_MASK[t as usize]) as usize);
                    t = (*hh).bits as u32;
                    let mut c = (*hh).base;
                    if c < 16 {
                        dumpbits!(t);
                        let i = (*s).sub.trees.index;
                        (*s).sub.trees.index += 1;
                        *(*s).sub.trees.blens.add(i as usize) = c;
                    } else {
                        // c == 16..18
                        let mut i = if c == 18 { 7 } else { c - 14 };
                        let mut j = if c == 18 { 11 } else { 3 };
                        needbits!(t + i);
                        dumpbits!(t);
                        j += b as u32 & INFLATE_MASK[i as usize];
                        dumpbits!(i);
                        i = (*s).sub.trees.index;
                        t = (*s).sub.trees.table;
                        if i + j > 258 + (t & 0x1f) + ((t >> 5) & 0x1f) || (c == 16 && i < 1) {
                            zfree(z, (*s).sub.trees.blens);
                            (*s).mode = BlockMode::Bad;
                            r = Z_DATA_ERROR;
                            leave!()
                        }
                        c = if c == 16 { *(*s).sub.trees.blens.add(i as usize - 1) } else { 0 };
                        loop {
                            *(*s).sub.trees.blens.add(i as usize) = c;
                            i += 1;
                            j -= 1;
                            if j == 0 {
                                break;
                            }
                        }
                        (*s).sub.trees.index = i;
                    }
                }
                (*s).sub.trees.tb = null_mut();
                {
                    let mut bl: u32 = 9;
                    let mut bd: u32 = 6;
                    let mut tl: *const Huft = null();
                    let mut td: *const Huft = null();
                    t = (*s).sub.trees.table;
                    let rt = inflate_trees_dynamic(
                        257 + (t & 0x1f),
                        1 + ((t >> 5) & 0x1f),
                        (*s).sub.trees.blens,
                        &mut bl,
                        &mut bd,
                        &mut tl,
                        &mut td,
                        (*s).hufts,
                        z,
                    );
                    zfree(z, (*s).sub.trees.blens);
                    if rt != Z_OK {
                        // the C stays in DTREE with the lengths freed on
                        // Z_MEM_ERROR: see the module notes
                        (*s).mode = BlockMode::Bad;
                        r = rt;
                        leave!()
                    }
                    let c = inflate_codes_new(bl, bd, tl, td, z);
                    if c.is_null() {
                        (*s).mode = BlockMode::Bad;
                        r = Z_MEM_ERROR;
                        leave!()
                    }
                    (*s).sub.codes = c;
                }
                (*s).mode = BlockMode::Codes;
            }
            BlockMode::Codes => {
                update!();
                r = inflate_codes(s, z, r);
                if r != Z_STREAM_END {
                    return inflate_flush(s, z, r);
                }
                r = Z_OK;
                inflate_codes_free((*s).sub.codes, z);
                load!();
                (*s).mode = if (*s).last == 0 { BlockMode::Type } else { BlockMode::Dry };
            }
            BlockMode::Dry => {
                flush!();
                if (*s).read != (*s).write {
                    leave!()
                }
                (*s).mode = BlockMode::Done;
            }
            BlockMode::Done => {
                r = Z_STREAM_END;
                leave!()
            }
            BlockMode::Bad => {
                r = Z_DATA_ERROR;
                leave!()
            }
        }
    }
}

/// Copies as much as possible from the sliding window to the output.
unsafe fn inflate_flush(s: *mut Blocks, z: *mut z_stream, mut r: c_int) -> c_int {
    let mut p = (*z).next_out;
    let mut q = (*s).read;

    // as far as the end of the window
    let mut n = (if q <= (*s).write { (*s).write } else { (*s).end }).offset_from(q) as u32;
    if n > (*z).avail_out {
        n = (*z).avail_out;
    }
    if n != 0 && r == Z_BUF_ERROR {
        r = Z_OK;
    }
    (*z).avail_out -= n;
    (*z).total_out = (*z).total_out.wrapping_add(n as c_ulong);
    copy_nonoverlapping(q, p, n as usize);
    p = p.add(n as usize);
    q = q.add(n as usize);

    // then from the start of the window
    if q == (*s).end {
        q = (*s).window;
        if (*s).write == (*s).end {
            (*s).write = (*s).window;
        }
        n = (*s).write.offset_from(q) as u32;
        if n > (*z).avail_out {
            n = (*z).avail_out;
        }
        if n != 0 && r == Z_BUF_ERROR {
            r = Z_OK;
        }
        (*z).avail_out -= n;
        (*z).total_out = (*z).total_out.wrapping_add(n as c_ulong);
        copy_nonoverlapping(q, p, n as usize);
        p = p.add(n as usize);
        q = q.add(n as usize);
    }

    (*z).next_out = p;
    (*s).read = q;
    r
}

// ---- inftrees.c ----

/// Builds the tables that decode the code lengths in b (n of them, the
/// first s simple-valued, the rest with base d and extra bits e) into hp:
/// Z_OK, Z_BUF_ERROR for an incomplete set (the tables are still built),
/// Z_DATA_ERROR for an over-subscribed one, Z_MEM_ERROR when hp is full.
#[allow(clippy::too_many_arguments)]
unsafe fn huft_build(
    b: *const u32,
    mut n: u32,
    s: u32,
    d: *const u32,
    e: *const u32,
    t: *mut *const Huft,
    m: *mut u32,
    hp: *mut Huft,
    hn: *mut u32,
    v: *mut u32,
) -> c_int {
    let mut c = [0u32; BMAX + 1]; // bit length counts
    let mut x = [0u32; BMAX + 1]; // bit offsets, then code stack
    let mut u: [*mut Huft; BMAX] = [null_mut(); BMAX]; // table stack
    let mut r = h(0, 0, 0); // the C leaves it uninitialised

    // counts for each bit length
    let mut p = b;
    let mut i = n;
    loop {
        c[*p as usize] += 1;
        p = p.add(1);
        i -= 1;
        if i == 0 {
            break;
        }
    }
    if c[0] == n {
        // no codes at all
        *t = null();
        *m = 0;
        return Z_OK;
    }

    // minimum and maximum lengths, bounding *m
    let mut l = *m as i32;
    let mut j: u32 = 1;
    while j as usize <= BMAX {
        if c[j as usize] != 0 {
            break;
        }
        j += 1;
    }
    let mut k = j as i32; // minimum code length
    if (l as u32) < j {
        l = j as i32;
    }
    i = BMAX as u32;
    while i != 0 {
        if c[i as usize] != 0 {
            break;
        }
        i -= 1;
    }
    let g = i as i32; // maximum code length
    if (l as u32) > i {
        l = i as i32;
    }
    *m = l as u32;

    // fill out the last length's count with dummy codes
    let mut y: i32 = 1 << j;
    while j < i {
        y = y.wrapping_sub(c[j as usize] as i32);
        if y < 0 {
            return Z_DATA_ERROR;
        }
        j += 1;
        y <<= 1;
    }
    y = y.wrapping_sub(c[i as usize] as i32);
    if y < 0 {
        return Z_DATA_ERROR;
    }
    c[i as usize] = c[i as usize].wrapping_add(y as u32);

    // starting offsets into the value table for each length
    x[1] = 0;
    j = 0;
    let mut pc = 1;
    let mut xp = 2;
    i -= 1;
    while i != 0 {
        j += c[pc];
        pc += 1;
        x[xp] = j;
        xp += 1;
        i -= 1;
    }

    // the values in order of bit length
    p = b;
    i = 0;
    loop {
        j = *p;
        p = p.add(1);
        if j != 0 {
            *v.add(x[j as usize] as usize) = i;
            x[j as usize] += 1;
        }
        i += 1;
        if i >= n {
            break;
        }
    }
    n = x[g as usize];

    // the Huffman codes, and for each the table entries
    x[0] = 0;
    i = 0;
    let mut pv = v as *const u32;
    let mut hl: i32 = -1; // table level
    let mut w: i32 = -l; // bits decoded == l * hl
    let mut q: *mut Huft = null_mut();
    let mut z: u32 = 0;
    let mut f: u32;
    while k <= g {
        let mut a = c[k as usize];
        while a != 0 {
            a -= 1;
            // i is the k-bit Huffman code for *pv: make tables up to its level
            while k > w + l {
                hl += 1;
                w += l;
                // the smallest table of at most l bits that fits
                z = (g - w) as u32;
                z = if z > l as u32 { l as u32 } else { z };
                j = (k - w) as u32;
                f = 1 << j;
                if f > a + 1 {
                    // too few codes for a k-w bit table
                    f -= a + 1;
                    let mut xpc = k as usize;
                    if j < z {
                        loop {
                            j += 1;
                            if j >= z {
                                break;
                            }
                            f <<= 1;
                            xpc += 1;
                            if f <= c[xpc] {
                                break;
                            }
                            f -= c[xpc];
                        }
                    }
                }
                z = 1 << j;

                if *hn + z > MANY {
                    return Z_MEM_ERROR;
                }
                q = hp.add(*hn as usize);
                u[hl as usize] = q;
                *hn += z;

                // link it from the previous table
                if hl != 0 {
                    x[hl as usize] = i;
                    r.bits = l as u8;
                    r.exop = j as u8;
                    j = i >> (w - l);
                    r.base = (q.offset_from(u[hl as usize - 1]) - j as isize) as u32;
                    *u[hl as usize - 1].add(j as usize) = r;
                } else {
                    *t = q;
                }
            }

            // the entry
            r.bits = (k - w) as u8;
            if pv >= v.add(n as usize) {
                r.exop = 128 + 64; // out of values: invalid code
            } else if *pv < s {
                r.exop = if *pv < 256 { 0 } else { 32 + 64 }; // 256 is end-of-block
                r.base = *pv;
                pv = pv.add(1);
            } else {
                r.exop = (*e.add((*pv - s) as usize) + 16 + 64) as u8;
                r.base = *d.add((*pv - s) as usize);
                pv = pv.add(1);
            }

            // into every slot it covers
            f = 1 << (k - w);
            j = i >> w;
            while j < z {
                *q.add(j as usize) = r;
                j += f;
            }

            // the next k-bit code, counting backwards from the top bit
            j = 1 << (k - 1);
            while i & j != 0 {
                i ^= j;
                j >>= 1;
            }
            i ^= j;

            // back up over finished tables
            let mut mask = (1u32 << w) - 1;
            while (i & mask) != x[hl as usize] {
                hl -= 1;
                w -= l;
                mask = (1u32 << w) - 1;
            }
        }
        k += 1;
    }

    if y != 0 && g != 1 {
        Z_BUF_ERROR
    } else {
        Z_OK
    }
}

unsafe fn inflate_trees_bits(
    c: *mut u32,
    bb: *mut u32,
    tb: *mut *mut Huft,
    hp: *mut Huft,
    z: *mut z_stream,
) -> c_int {
    let mut hn: u32 = 0;
    let v = zalloc(z, 19, size_of::<u32>()) as *mut u32;
    if v.is_null() {
        return Z_MEM_ERROR;
    }
    let mut r = huft_build(c, 19, 19, null(), null(), tb as *mut *const Huft, bb, hp, &mut hn, v);
    if r == Z_DATA_ERROR {
        // oversubscribed dynamic bit lengths tree
    } else if r == Z_BUF_ERROR || *bb == 0 {
        // incomplete dynamic bit lengths tree
        r = Z_DATA_ERROR;
    }
    zfree(z, v);
    r
}

#[allow(clippy::too_many_arguments)]
unsafe fn inflate_trees_dynamic(
    nl: u32,
    nd: u32,
    c: *mut u32,
    bl: *mut u32,
    bd: *mut u32,
    tl: *mut *const Huft,
    td: *mut *const Huft,
    hp: *mut Huft,
    z: *mut z_stream,
) -> c_int {
    let mut hn: u32 = 0;
    let v = zalloc(z, 288, size_of::<u32>()) as *mut u32;
    if v.is_null() {
        return Z_MEM_ERROR;
    }

    // literal/length tree
    let mut r = huft_build(c, nl, 257, CPLENS.as_ptr(), CPLEXT.as_ptr(), tl, bl, hp, &mut hn, v);
    if r != Z_OK || *bl == 0 {
        if r == Z_DATA_ERROR {
            // oversubscribed literal/length tree
        } else if r != Z_MEM_ERROR {
            // incomplete literal/length tree
            r = Z_DATA_ERROR;
        }
        zfree(z, v);
        return r;
    }

    // distance tree
    r = huft_build(c.add(nl as usize), nd, 0, CPDIST.as_ptr(), CPDEXT.as_ptr(), td, bd, hp, &mut hn, v);
    if r != Z_OK || (*bd == 0 && nl > 257) {
        if r == Z_DATA_ERROR {
            // oversubscribed distance tree
        } else if r == Z_BUF_ERROR {
            // incomplete distance tree
            r = Z_DATA_ERROR;
        } else if r != Z_MEM_ERROR {
            // empty distance tree with lengths
            r = Z_DATA_ERROR;
        }
        zfree(z, v);
        return r;
    }

    zfree(z, v);
    Z_OK
}

unsafe fn inflate_trees_fixed(bl: *mut u32, bd: *mut u32, tl: *mut *const Huft, td: *mut *const Huft) -> c_int {
    *bl = FIXED_BL;
    *bd = FIXED_BD;
    *tl = FIXED_TL.as_ptr();
    *td = FIXED_TD.as_ptr();
    Z_OK
}

// ---- inffast.c ----

/// Decodes until fewer than 258 bytes of window or 10 of input are left,
/// with no checks on either within a code.
unsafe fn inflate_fast(bl: u32, bd: u32, tl: *const Huft, td: *const Huft, s: *mut Blocks, z: *mut z_stream) -> c_int {
    let mut t: *const Huft;
    let mut e: u32;
    let mut b: c_ulong;
    let mut k: u32;
    let mut p: *mut u8;
    let mut n: u32;
    let mut q: *mut u8;
    let mut m: u32;
    let mut c: u32;
    let mut d: u32;
    let mut r: *mut u8;
    #[allow(unused_mut, unused_variables, unused_assignments)]
    let mut rc: c_int = Z_OK;
    inflate_io!(s, z, rc, b, k, p, n, q, m);
    macro_rules! grabbits {
        ($j:expr) => {
            while k < ($j) {
                b |= (nextbyte!() as c_ulong) << k;
                k += 8;
            }
        };
    }
    macro_rules! ungrab {
        () => {
            c = (*z).avail_in - n;
            c = if (k >> 3) < c { k >> 3 } else { c };
            n += c;
            p = p.sub(c as usize);
            k -= c << 3;
        };
    }

    load!();
    let ml = INFLATE_MASK[bl as usize];
    let md = INFLATE_MASK[bd as usize];

    loop {
        // a literal/length code
        grabbits!(20);
        t = tl.add((b as u32 & ml) as usize);
        e = (*t).exop as u32;
        if e == 0 {
            dumpbits!((*t).bits);
            *q = (*t).base as u8;
            q = q.add(1);
            m -= 1;
        } else {
            loop {
                dumpbits!((*t).bits);
                if e & 16 != 0 {
                    // a length, then its distance
                    e &= 15;
                    c = (*t).base + (b as u32 & INFLATE_MASK[e as usize]);
                    dumpbits!(e);
                    grabbits!(15);
                    t = td.add((b as u32 & md) as usize);
                    e = (*t).exop as u32;
                    loop {
                        dumpbits!((*t).bits);
                        if e & 16 != 0 {
                            e &= 15;
                            grabbits!(e);
                            d = (*t).base + (b as u32 & INFLATE_MASK[e as usize]);
                            dumpbits!(e);

                            // the copy
                            m -= c;
                            if q.offset_from((*s).window) as u32 >= d {
                                r = q.sub(d as usize);
                                *q = *r;
                                q = q.add(1);
                                r = r.add(1);
                                c -= 1;
                                *q = *r;
                                q = q.add(1);
                                r = r.add(1);
                                c -= 1;
                            } else {
                                // the source wraps round the window
                                e = d - q.offset_from((*s).window) as u32;
                                r = (*s).end.sub(e as usize);
                                if c > e {
                                    c -= e;
                                    loop {
                                        *q = *r;
                                        q = q.add(1);
                                        r = r.add(1);
                                        e -= 1;
                                        if e == 0 {
                                            break;
                                        }
                                    }
                                    r = (*s).window;
                                }
                            }
                            loop {
                                *q = *r;
                                q = q.add(1);
                                r = r.add(1);
                                c -= 1;
                                if c == 0 {
                                    break;
                                }
                            }
                            break;
                        } else if e & 64 == 0 {
                            t = t.add((*t).base as usize);
                            t = t.add((b as u32 & INFLATE_MASK[e as usize]) as usize);
                            e = (*t).exop as u32;
                        } else {
                            // invalid distance code
                            ungrab!();
                            update!();
                            return Z_DATA_ERROR;
                        }
                    }
                    break;
                }
                if e & 64 == 0 {
                    t = t.add((*t).base as usize);
                    t = t.add((b as u32 & INFLATE_MASK[e as usize]) as usize);
                    e = (*t).exop as u32;
                    if e == 0 {
                        dumpbits!((*t).bits);
                        *q = (*t).base as u8;
                        q = q.add(1);
                        m -= 1;
                        break;
                    }
                } else if e & 32 != 0 {
                    // end of block
                    ungrab!();
                    update!();
                    return Z_STREAM_END;
                } else {
                    // invalid literal/length code
                    ungrab!();
                    update!();
                    return Z_DATA_ERROR;
                }
            }
        }
        if !(m >= 258 && n >= 10) {
            break;
        }
    }

    // not enough input or output left
    ungrab!();
    update!();
    Z_OK
}

// ---- infcodes.c ----

unsafe fn inflate_codes_new(bl: u32, bd: u32, tl: *const Huft, td: *const Huft, z: *mut z_stream) -> *mut Codes {
    let c = zalloc(z, 1, size_of::<Codes>()) as *mut Codes;
    if !c.is_null() {
        (*c).mode = CodesMode::Start;
        (*c).lbits = bl as u8;
        (*c).dbits = bd as u8;
        (*c).ltree = tl;
        (*c).dtree = td;
    }
    c
}

unsafe fn inflate_codes(s: *mut Blocks, z: *mut z_stream, mut r: c_int) -> c_int {
    let mut j: u32;
    let mut t: *const Huft;
    let mut e: u32;
    let mut b: c_ulong;
    let mut k: u32;
    let mut p: *mut u8;
    let mut n: u32;
    let mut q: *mut u8;
    let mut m: u32;
    let mut f: *mut u8;
    let c = (*s).sub.codes;
    inflate_io!(s, z, r, b, k, p, n, q, m);

    load!();
    loop {
        match (*c).mode {
            CodesMode::Start => {
                if m >= 258 && n >= 10 {
                    update!();
                    r = inflate_fast((*c).lbits as u32, (*c).dbits as u32, (*c).ltree, (*c).dtree, s, z);
                    load!();
                    if r != Z_OK {
                        (*c).mode = if r == Z_STREAM_END { CodesMode::Wash } else { CodesMode::BadCode };
                        continue;
                    }
                }
                (*c).sub.code.need = (*c).lbits as u32;
                (*c).sub.code.tree = (*c).ltree;
                (*c).mode = CodesMode::Len;
            }
            CodesMode::Len => {
                j = (*c).sub.code.need;
                needbits!(j);
                t = (*c).sub.code.tree.add((b as u32 & INFLATE_MASK[j as usize]) as usize);
                dumpbits!((*t).bits);
                e = (*t).exop as u32;
                if e == 0 {
                    (*c).sub.lit = (*t).base;
                    (*c).mode = CodesMode::Lit;
                    continue;
                }
                if e & 16 != 0 {
                    (*c).sub.copy.get = e & 15;
                    (*c).len = (*t).base;
                    (*c).mode = CodesMode::LenExt;
                    continue;
                }
                if e & 64 == 0 {
                    // next table
                    (*c).sub.code.need = e;
                    (*c).sub.code.tree = t.add((*t).base as usize);
                    continue;
                }
                if e & 32 != 0 {
                    (*c).mode = CodesMode::Wash;
                    continue;
                }
                // invalid literal/length code
                (*c).mode = CodesMode::BadCode;
                r = Z_DATA_ERROR;
                leave!()
            }
            CodesMode::LenExt => {
                j = (*c).sub.copy.get;
                needbits!(j);
                (*c).len += b as u32 & INFLATE_MASK[j as usize];
                dumpbits!(j);
                (*c).sub.code.need = (*c).dbits as u32;
                (*c).sub.code.tree = (*c).dtree;
                (*c).mode = CodesMode::Dist;
            }
            CodesMode::Dist => {
                j = (*c).sub.code.need;
                needbits!(j);
                t = (*c).sub.code.tree.add((b as u32 & INFLATE_MASK[j as usize]) as usize);
                dumpbits!((*t).bits);
                e = (*t).exop as u32;
                if e & 16 != 0 {
                    (*c).sub.copy.get = e & 15;
                    (*c).sub.copy.dist = (*t).base;
                    (*c).mode = CodesMode::DistExt;
                    continue;
                }
                if e & 64 == 0 {
                    (*c).sub.code.need = e;
                    (*c).sub.code.tree = t.add((*t).base as usize);
                    continue;
                }
                // invalid distance code
                (*c).mode = CodesMode::BadCode;
                r = Z_DATA_ERROR;
                leave!()
            }
            CodesMode::DistExt => {
                j = (*c).sub.copy.get;
                needbits!(j);
                (*c).sub.copy.dist += b as u32 & INFLATE_MASK[j as usize];
                dumpbits!(j);
                (*c).mode = CodesMode::Copy;
            }
            CodesMode::Copy => {
                let back = q.offset_from((*s).window);
                let dist = (*c).sub.copy.dist;
                f = if (back as u32) < dist {
                    (*s).end.offset(-(dist as isize - back))
                } else {
                    q.sub(dist as usize)
                };
                while (*c).len != 0 {
                    needout!();
                    outbyte!(*f);
                    f = f.add(1);
                    if f == (*s).end {
                        f = (*s).window;
                    }
                    (*c).len -= 1;
                }
                (*c).mode = CodesMode::Start;
            }
            CodesMode::Lit => {
                needout!();
                outbyte!((*c).sub.lit);
                (*c).mode = CodesMode::Start;
            }
            CodesMode::Wash => {
                // give back a whole unused byte: see the module notes
                if k > 7 {
                    k -= 8;
                    n += 1;
                    p = p.sub(1);
                }
                flush!();
                if (*s).read != (*s).write {
                    leave!()
                }
                (*c).mode = CodesMode::End;
            }
            CodesMode::End => {
                r = Z_STREAM_END;
                leave!()
            }
            CodesMode::BadCode => {
                r = Z_DATA_ERROR;
                leave!()
            }
        }
    }
}

unsafe fn inflate_codes_free(c: *mut Codes, z: *mut z_stream) {
    zfree(z, c);
}

// ---- inflate.c ----

unsafe fn inflate_reset(z: *mut z_stream) -> c_int {
    if z.is_null() || (*z).state.is_null() {
        return Z_STREAM_ERROR;
    }
    (*z).total_in = 0;
    (*z).total_out = 0;
    (*z).msg = null_mut();
    (*state(z)).mode = if (*state(z)).nowrap != 0 { IM_BLOCKS } else { IM_METHOD };
    inflate_blocks_reset((*state(z)).blocks, z, null_mut());
    Z_OK
}

/// inflateEnd: frees the stream's state.
pub unsafe fn inflate_end(z: *mut z_stream) -> c_int {
    if z.is_null() || (*z).state.is_null() || (*z).zfree.is_none() {
        return Z_STREAM_ERROR;
    }
    if !(*state(z)).blocks.is_null() {
        inflate_blocks_free((*state(z)).blocks, z);
    }
    zfree(z, (*z).state);
    (*z).state = null_mut();
    Z_OK
}

/// inflateInit2: w is the window size in bits, negative for raw deflate,
/// the only kind ported.
pub unsafe fn inflate_init2(z: *mut z_stream, mut w: c_int) -> c_int {
    if z.is_null() {
        return Z_STREAM_ERROR;
    }
    (*z).msg = null_mut();
    if (*z).zalloc.is_none() {
        (*z).zalloc = Some(zcalloc);
        (*z).opaque = null_mut();
    }
    if (*z).zfree.is_none() {
        (*z).zfree = Some(zcfree);
    }
    (*z).state = zalloc(z, 1, size_of::<InternalState>()) as *mut internal_state;
    if (*z).state.is_null() {
        return Z_MEM_ERROR;
    }
    let st = state(z);
    (*st).blocks = null_mut();

    (*st).nowrap = 0;
    if w < 0 {
        w = -w;
        (*st).nowrap = 1;
    }
    if !(8..=15).contains(&w) || (*st).nowrap == 0 {
        inflate_end(z);
        return Z_STREAM_ERROR;
    }
    (*st).wbits = w as u32;

    (*st).blocks = inflate_blocks_new(z, 1u32 << w);
    if (*st).blocks.is_null() {
        inflate_end(z);
        return Z_MEM_ERROR;
    }

    inflate_reset(z);
    Z_OK
}

/// inflate: decompresses as much as the input and output allow.
pub unsafe fn inflate(z: *mut z_stream, f: c_int) -> c_int {
    if z.is_null() || (*z).state.is_null() || (*z).next_in.is_null() {
        return Z_STREAM_ERROR;
    }
    let f = if f == Z_FINISH { Z_BUF_ERROR } else { Z_OK };
    let mut r = Z_BUF_ERROR;
    let st = state(z);
    loop {
        match (*st).mode {
            IM_BLOCKS => {
                r = inflate_blocks((*st).blocks, z, r);
                if r == Z_DATA_ERROR {
                    (*st).mode = IM_BAD;
                    (*st).sub[0] = 0; // marker: can try inflateSync
                    continue;
                }
                if r == Z_OK {
                    r = f;
                }
                if r != Z_STREAM_END {
                    return r;
                }
                inflate_blocks_reset((*st).blocks, z, &mut (*st).sub[0]);
                // raw deflate: no check value follows
                (*st).mode = IM_DONE;
            }
            IM_DONE => return Z_STREAM_END,
            IM_BAD => return Z_DATA_ERROR,
            _ => return Z_STREAM_ERROR,
        }
    }
}
