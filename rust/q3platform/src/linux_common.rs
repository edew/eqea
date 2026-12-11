//! linux_common.c: Com_Memcpy and Com_Memset, as the x64 build compiles
//! them (the `#if 1` branch: plain memcpy and memset; the i386 MMX
//! assembly in the `#else` branch is not built).
//!
//! The tree's version skips a count of 0, since callers pass NULL with a
//! count of 0 (an empty array), which memcpy and memset do not allow.

use std::ffi::{c_int, c_void};

pub unsafe extern "C-unwind" fn Com_Memcpy(dest: *mut c_void, src: *const c_void, count: usize) {
    if count != 0 {
        std::ptr::copy_nonoverlapping(src as *const u8, dest as *mut u8, count);
    }
}

pub unsafe extern "C-unwind" fn Com_Memset(dest: *mut c_void, val: c_int, count: usize) {
    if count != 0 {
        std::ptr::write_bytes(dest as *mut u8, val as u8, count);
    }
}
