//! C-string helpers: three pointer-signature routines (q_shared.c's
//! Q_stricmp, Q_strlwr and Q_strncpyz) for the crates still on raw
//! pointers (q3sdl), and safe views of `c_char` buffers for the
//! `forbid(unsafe_code)` crates, which cannot reinterpret `[c_char]` as
//! `[u8]` themselves.

#![allow(non_snake_case)]

use crate::libc::{strncpy, tolower};
use std::ffi::{c_char, c_int, CStr};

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

unsafe fn at(p: *const c_char) -> c_int {
    *p as c_int
}

pub unsafe fn Q_strncpyz(dest: *mut c_char, src: *const c_char, destsize: c_int) {
    if dest.is_null() {
        panic!("Q_strncpyz: NULL dest");
    }
    if src.is_null() {
        panic!("Q_strncpyz: NULL src");
    }
    if destsize < 1 {
        panic!("Q_strncpyz: destsize < 1");
    }
    strncpy(dest, src, (destsize - 1) as usize);
    *dest.add((destsize - 1) as usize) = 0;
}

unsafe fn Q_stricmpn(mut s1: *const c_char, mut s2: *const c_char, mut n: c_int) -> c_int {
    if s1.is_null() {
        return if s2.is_null() { 0 } else { -1 };
    } else if s2.is_null() {
        return 1;
    }
    loop {
        let mut c1 = at(s1);
        let mut c2 = at(s2);
        s1 = s1.add(1);
        s2 = s2.add(1);

        let was = n;
        n = n.wrapping_sub(1);
        if was == 0 {
            return 0; // strings are equal until end point
        }

        if c1 != c2 {
            if (b'a' as c_int..=b'z' as c_int).contains(&c1) {
                c1 -= (b'a' - b'A') as c_int;
            }
            if (b'a' as c_int..=b'z' as c_int).contains(&c2) {
                c2 -= (b'a' - b'A') as c_int;
            }
            if c1 != c2 {
                return if c1 < c2 { -1 } else { 1 };
            }
        }
        if c1 == 0 {
            break;
        }
    }
    0 // strings are equal
}

pub unsafe fn Q_stricmp(s1: *const c_char, s2: *const c_char) -> c_int {
    if !s1.is_null() && !s2.is_null() {
        Q_stricmpn(s1, s2, 99999)
    } else {
        -1
    }
}

pub unsafe fn Q_strlwr(s1: *mut c_char) -> *mut c_char {
    let mut s = s1;
    while *s != 0 {
        *s = tolower(at(s)) as c_char;
        s = s.add(1);
    }
    s1
}
