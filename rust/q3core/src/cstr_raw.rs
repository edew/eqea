//! Safe views of `c_char` buffers for the `forbid(unsafe_code)` crates,
//! which cannot reinterpret `[c_char]` as `[u8]` themselves.

#![allow(non_snake_case)]

use std::ffi::{c_char, CStr};

/// A `c_char` buffer as bytes
#[inline]
pub fn bytes(buf: &[c_char]) -> &[u8] {
    // SAFETY: c_char and u8 have the same size, alignment and validity
    unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, buf.len()) }
}

/// A `c_char` buffer as mutable bytes
#[inline]
pub fn bytes_mut(buf: &mut [c_char]) -> &mut [u8] {
    // SAFETY: c_char and u8 have the same size, alignment and validity
    unsafe { std::slice::from_raw_parts_mut(buf.as_mut_ptr() as *mut u8, buf.len()) }
}

/// A C string's characters (without the terminator)
#[inline]
pub fn chars(s: &CStr) -> &[c_char] {
    let b = s.to_bytes();
    // SAFETY: c_char and u8 have the same size, alignment and validity
    unsafe { std::slice::from_raw_parts(b.as_ptr() as *const c_char, b.len()) }
}

/// The C string in a buffer: up to its first NUL (the whole buffer is one
/// string with no NUL: the empty string)
#[inline]
pub fn cstr(buf: &[c_char]) -> &CStr {
    CStr::from_bytes_until_nul(bytes(buf)).unwrap_or(c"")
}

/// The C string a pointer points to (`None` for NULL): what `cfmt!`'s `%s`
/// reads from the pointers the call sites pass, the `c!` literals and the
/// `.as_ptr()` of C strings and buffers.
///
/// Safe in signature because the call sites' pointers are always those: a
/// pointer to a NUL-terminated string that outlives the call. This is the
/// one raw dereference left of what `snprintf` was.
#[inline]
pub fn cstr_at<'a>(p: *const c_char) -> Option<&'a CStr> {
    if p.is_null() {
        return None;
    }
    // SAFETY: as above, p points to a NUL-terminated string that lives
    // through the formatting call
    Some(unsafe { CStr::from_ptr(p) })
}
