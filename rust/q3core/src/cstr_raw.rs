//! Copies of `c_char` buffers as bytes and back, and the C string in a
//! buffer. (std has no safe borrowed view of `[c_char]` as `[u8]`.)

#![allow(non_snake_case)]

use std::ffi::{c_char, CStr, CString};

/// A copy of a `c_char` buffer as bytes
#[inline]
pub fn bytes(buf: &[c_char]) -> Vec<u8> {
    buf.iter().map(|&c| c as u8).collect()
}

/// Runs `f` on a copy of the buffer as bytes and copies it back
#[inline]
pub fn with_bytes_mut<R>(buf: &mut [c_char], f: impl FnOnce(&mut [u8]) -> R) -> R {
    let mut b = bytes(buf);
    let r = f(&mut b);
    buf.iter_mut().zip(&b).for_each(|(d, &s)| *d = s as c_char);
    r
}

/// A C string's characters (without the terminator)
#[inline]
pub fn chars(s: &CStr) -> Vec<c_char> {
    s.to_bytes().iter().map(|&b| b as c_char).collect()
}

/// The bytes up to their first NUL, as a C string (what C reads from a
/// byte buffer)
pub fn cstring(b: impl AsRef<[u8]>) -> CString {
    let b = b.as_ref();
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    CString::new(&b[..end]).unwrap_or_default()
}

/// A copy of the C string in a buffer: up to its first NUL (the whole
/// buffer is one string with no NUL: the empty string)
#[inline]
pub fn cstr(buf: &[c_char]) -> CString {
    match buf.iter().position(|&c| c == 0) {
        Some(n) => CString::new(bytes(&buf[..n])).unwrap_or_default(),
        None => CString::default(),
    }
}
