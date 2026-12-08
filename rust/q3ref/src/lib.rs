//! The original C of the ported files, as `ref_*` functions, for
//! comparison tests. Not linked into the game.
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use std::ffi::{c_int, c_uint, c_void};

extern "C" {
    pub fn ref_Com_BlockChecksum(buffer: *const c_void, length: c_int) -> c_uint;
    pub fn ref_Com_BlockChecksumKey(buffer: *const c_void, length: c_int, key: c_int) -> c_uint;

    pub fn ref_sizeof_huffman_t() -> usize;
    pub fn ref_sizeof_node_t() -> usize;
    pub fn ref_Huff_Init(huff: *mut c_void);
    pub fn ref_Huff_addRef(huff: *mut c_void, ch: u8);
    pub fn ref_Huff_offsetTransmit(huff: *mut c_void, ch: c_int, fout: *mut u8, offset: *mut c_int);
    pub fn ref_Huff_offsetReceive(node: *mut c_void, ch: *mut c_int, fin: *mut u8, offset: *mut c_int);
    pub fn ref_Huff_putBit(bit: c_int, fout: *mut u8, offset: *mut c_int);
    pub fn ref_Huff_getBit(fin: *mut u8, offset: *mut c_int) -> c_int;
    pub fn ref_Huff_Compress(mbuf: *mut c_void, offset: c_int);
    pub fn ref_Huff_Decompress(mbuf: *mut c_void, offset: c_int);
}
