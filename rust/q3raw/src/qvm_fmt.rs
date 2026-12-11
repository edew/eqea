//! printf-style formatting as 1.32's QVMs do it, for the native modules
//! that emulate them (the game, the uis and the cgames: their `va!`,
//! `com_sprintf!` and print macros, through `qvm_cfmt!`).
//!
//! The QVMs have no libc: their vsprintf is bg_lib.c's, whose `%f` is
//! AddFloat. It reads a float (q3lcc's double is a float), writes the
//! integer part padded with spaces to the width (the width counts the
//! integer part only), then `prec` fraction digits (6 by default), each
//! taken from the float with `fval -= (int)fval; fval *= 10`: truncated,
//! never rounded. libc's `%5.2f` of 0.999 is ` 1.00`; the QVM's is
//! `    0.99`. Every other conversion is formatted by libc's snprintf, one
//! conversion at a time.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};

use crate::c_ftoi;

/// One argument of a formatted call: its libc formatting by one conversion
/// spec, and its value as `%f` reads it
pub trait QvmArg {
    /// snprintf(spec, self), appended to `out`
    fn c_format(&self, spec: &[u8], out: &mut Vec<u8>);
    /// the float a QVM's `%f` reads
    fn as_float(&self) -> Option<f32> {
        None
    }
}

/// snprintf of one conversion spec and one argument, appended to `out`
fn snprintf1<T: Copy>(spec: &[u8], v: T, out: &mut Vec<u8>) {
    let mut fmt = spec.to_vec();
    fmt.push(0);
    let fmt = fmt.as_ptr() as *const c_char;
    // SAFETY: fmt is one conversion spec for one argument of v's C type
    // (the caller's format and argument, as the C passes them); the first
    // call measures, the second writes into a buffer that size
    unsafe {
        let n = crate::libc::snprintf(std::ptr::null_mut(), 0, fmt, v);
        if n < 0 {
            return;
        }
        let mut buf = vec![0u8; n as usize + 1];
        crate::libc::snprintf(buf.as_mut_ptr() as *mut c_char, buf.len(), fmt, v);
        out.extend_from_slice(&buf[..n as usize]);
    }
}

macro_rules! qvm_arg {
    ($($t:ty),*) => {$(
        impl QvmArg for $t {
            fn c_format(&self, spec: &[u8], out: &mut Vec<u8>) {
                snprintf1(spec, *self, out)
            }
        }
    )*};
}
qvm_arg!(c_int, c_uint, c_long, c_ulong, *const c_char, *mut c_char, *const u8, *mut u8, *const c_void, *mut c_void);

impl QvmArg for f64 {
    fn c_format(&self, spec: &[u8], out: &mut Vec<u8>) {
        snprintf1(spec, *self, out)
    }
    fn as_float(&self) -> Option<f32> {
        Some(*self as f32)
    }
}

/// bg_lib.c's AddFloat: `fval` with `width` and `prec` (-1: none)
pub fn add_float(out: &mut Vec<u8>, mut fval: f32, mut width: c_int, mut prec: c_int) {
    let mut text: Vec<u8> = Vec::with_capacity(32);
    let signed_val = fval;
    if fval < 0.0 {
        fval = -fval;
    }
    let mut val = c_ftoi(fval);
    loop {
        text.push((b'0' as c_int).wrapping_add(val % 10) as u8);
        val /= 10;
        if val == 0 {
            break;
        }
    }
    if signed_val < 0.0 {
        text.push(b'-');
    }
    while (text.len() as c_int) < width {
        out.push(b' ');
        width -= 1;
    }
    out.extend(text.iter().rev());

    if prec < 0 {
        prec = 6;
    }
    text.clear();
    while (text.len() as c_int) < prec {
        fval -= c_ftoi(fval) as f32;
        fval *= 10.0;
        let val = c_ftoi(fval);
        text.push((b'0' as c_int).wrapping_add(val % 10) as u8);
    }
    if !text.is_empty() {
        out.push(b'.');
        out.extend_from_slice(&text);
    }
}

/// `snprintf(buf, size, fmt, args...)` with the QVM's `%f`: the whole
/// output's length, at most size - 1 bytes of it written, NUL-terminated
///
/// # Safety
/// `fmt` is a NUL-terminated format whose conversions take `args` in order
/// (as the C's call passes them); `buf` holds `size` bytes.
pub unsafe fn qvm_snprintf(buf: *mut c_char, size: usize, fmt: *const c_char, args: &[&dyn QvmArg]) -> c_int {
    let fmt = std::ffi::CStr::from_ptr(fmt).to_bytes();
    let mut args = args.iter();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < fmt.len() {
        if fmt[i] != b'%' {
            out.push(fmt[i]);
            i += 1;
            continue;
        }
        if fmt.get(i + 1) == Some(&b'%') {
            out.push(b'%');
            i += 2;
            continue;
        }
        // the spec: flags, width, precision, length, conversion
        let start = i;
        i += 1;
        while i < fmt.len() && b"-+ #0".contains(&fmt[i]) {
            i += 1;
        }
        let (mut width, mut prec) = (0, -1);
        while i < fmt.len() && fmt[i].is_ascii_digit() {
            width = width * 10 + (fmt[i] - b'0') as c_int;
            i += 1;
        }
        if i < fmt.len() && fmt[i] == b'.' {
            i += 1;
            prec = 0;
            while i < fmt.len() && fmt[i].is_ascii_digit() {
                prec = prec * 10 + (fmt[i] - b'0') as c_int;
                i += 1;
            }
        }
        while i < fmt.len() && b"hlLqjzt".contains(&fmt[i]) {
            i += 1;
        }
        if i >= fmt.len() {
            out.extend_from_slice(&fmt[start..]);
            break;
        }
        let conv = fmt[i];
        i += 1;
        let Some(arg) = args.next() else {
            panic!("qvm_snprintf: fewer arguments than conversions in {:?}", String::from_utf8_lossy(fmt));
        };
        match (conv, arg.as_float()) {
            (b'f', Some(f)) => add_float(&mut out, f, width, prec),
            _ => arg.c_format(&fmt[start..i], &mut out),
        }
    }
    if size > 0 {
        let n = out.len().min(size - 1);
        std::ptr::copy_nonoverlapping(out.as_ptr() as *const c_char, buf, n);
        *buf.add(n) = 0;
    }
    out.len() as c_int
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(fmt: &std::ffi::CStr, args: &[&dyn QvmArg]) -> String {
        let mut buf = [0 as c_char; 64];
        unsafe { qvm_snprintf(buf.as_mut_ptr(), buf.len(), fmt.as_ptr(), args) };
        unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().into_owned()
    }

    #[test]
    fn add_float_as_bg_lib() {
        assert_eq!(f(c"%5.2f", &[&(0.999f32 as f64)]), "    0.99");
        assert_eq!(f(c"%5.2f", &[&(0.7f32 as f64)]), "    0.70");
        assert_eq!(f(c"%1.2f", &[&4.0f64]), "4.00");
        assert_eq!(f(c"%f", &[&-1.5f64]), "-1.500000");
        assert_eq!(f(c"%.1f%%", &[&12.25f64]), "12.2%");
        assert_eq!(f(c"%s=%i:%f", &[&c"a".as_ptr(), &7, &0.5f64]), "a=7:0.500000");
        assert_eq!(f(c"%3i|%-3s|", &[&5, &c"x".as_ptr()]), "  5|x  |");
    }
}
