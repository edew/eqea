//! The original C of the ported files, as `ref_*` functions, for
//! comparison tests. Not linked into the game.
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use std::ffi::{c_int, c_uint, c_void};

extern "C" {
    pub fn ref_Com_BlockChecksum(buffer: *const c_void, length: c_int) -> c_uint;
    pub fn ref_Com_BlockChecksumKey(buffer: *const c_void, length: c_int, key: c_int) -> c_uint;
}
