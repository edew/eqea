//! msg_t from qcommon.h, for the functions that take one.

use std::ffi::c_int;

#[repr(C)]
pub struct Msg {
    pub allowoverflow: c_int,
    pub overflowed: c_int,
    pub oob: c_int,
    pub data: *mut u8,
    pub maxsize: c_int,
    pub cursize: c_int,
    pub readcount: c_int,
    pub bit: c_int,
}
