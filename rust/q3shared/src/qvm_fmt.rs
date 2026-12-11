//! printf-style formatting as 1.32's QVMs do it, for the native modules
//! that emulate them (the game, the uis and the cgames: their `va!`,
//! `com_sprintf!` and print macros, through [`qvm_format!`](crate::qvm_format)).
//!
//! The QVMs have no libc: their vsprintf is bg_lib.c's, whose `%f` is
//! AddFloat. It reads a float (q3lcc's double is a float), writes the
//! integer part padded with spaces to the width (the width counts the
//! integer part only), then `prec` fraction digits (6 by default), each
//! taken from the float with `fval -= (int)fval; fval *= 10`: truncated,
//! never rounded. libc's `%5.2f` of 0.999 is ` 1.00`; the QVM's is
//! `    0.99`. The other conversions (d i u x X o c s %) are formatted here
//! with the flags `-+ #0`, a width, a precision and the l/h/ll length
//! modifiers, as C's printf does; no libc.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, CStr, CString};

use crate::c_ftoi;
use q3core::cstr_raw::bytes;

/// One argument of a formatted call, as the C passes it to `...`
pub trait QvmArg {
    /// an integer argument, sign- or zero-extended to 64 bits (an
    /// unsigned long's bits as they are)
    fn as_int(&self) -> Option<i64> {
        None
    }
    /// the float a QVM's `%f` reads
    fn as_float(&self) -> Option<f32> {
        None
    }
    /// a string argument's bytes, without the terminator
    fn as_str(&self) -> Option<&[u8]> {
        None
    }
}

macro_rules! int_arg {
    ($($t:ty),*) => {$(
        impl QvmArg for $t {
            fn as_int(&self) -> Option<i64> {
                Some(*self as i64)
            }
        }
    )*};
}
int_arg!(i8, u8, i16, u16, c_int, c_uint, c_long, c_ulong, isize, usize);

impl QvmArg for f64 {
    fn as_float(&self) -> Option<f32> {
        Some(*self as f32)
    }
}

impl QvmArg for f32 {
    fn as_float(&self) -> Option<f32> {
        Some(*self)
    }
}

impl QvmArg for &CStr {
    fn as_str(&self) -> Option<&[u8]> {
        Some(self.to_bytes())
    }
}

impl QvmArg for &CString {
    fn as_str(&self) -> Option<&[u8]> {
        Some(self.to_bytes())
    }
}

impl QvmArg for CString {
    fn as_str(&self) -> Option<&[u8]> {
        Some(self.to_bytes())
    }
}

impl QvmArg for &str {
    fn as_str(&self) -> Option<&[u8]> {
        Some(self.as_bytes())
    }
}

/// a NUL-terminated buffer, for `%s` of a char array
fn until_nul(b: &[u8]) -> &[u8] {
    &b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]
}

impl QvmArg for &[c_char] {
    fn as_str(&self) -> Option<&[u8]> {
        Some(until_nul(bytes(self)))
    }
}

impl QvmArg for &mut [c_char] {
    fn as_str(&self) -> Option<&[u8]> {
        Some(until_nul(bytes(self)))
    }
}

impl<const N: usize> QvmArg for &[c_char; N] {
    fn as_str(&self) -> Option<&[u8]> {
        Some(until_nul(bytes(&self[..])))
    }
}

impl<const N: usize> QvmArg for [c_char; N] {
    fn as_str(&self) -> Option<&[u8]> {
        Some(until_nul(bytes(self)))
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

#[derive(Default)]
struct Spec {
    minus: bool,
    plus: bool,
    space: bool,
    alt: bool,
    zero: bool,
    width: usize,
    prec: Option<usize>,
    long: bool,
}

/// `body` (the digits or characters) with its sign or prefix, padded to
/// the width as printf pads
fn pad(out: &mut Vec<u8>, s: &Spec, prefix: &[u8], body: &[u8], zero_ok: bool) {
    let len = prefix.len() + body.len();
    let fill = s.width.saturating_sub(len);
    if s.minus {
        out.extend_from_slice(prefix);
        out.extend_from_slice(body);
        out.extend(std::iter::repeat_n(b' ', fill));
    } else if s.zero && zero_ok {
        out.extend_from_slice(prefix);
        out.extend(std::iter::repeat_n(b'0', fill));
        out.extend_from_slice(body);
    } else {
        out.extend(std::iter::repeat_n(b' ', fill));
        out.extend_from_slice(prefix);
        out.extend_from_slice(body);
    }
}

/// An integer's digits with the precision's minimum number of them
fn digits(mut v: u64, base: u64, upper: bool, prec: Option<usize>) -> Vec<u8> {
    let mut d: Vec<u8> = Vec::new();
    while v != 0 {
        let x = (v % base) as u8;
        d.push(if x < 10 {
            b'0' + x
        } else if upper {
            b'A' + x - 10
        } else {
            b'a' + x - 10
        });
        v /= base;
    }
    if let Some(p) = prec {
        while d.len() < p {
            d.push(b'0');
        }
    } else if d.is_empty() {
        d.push(b'0');
    }
    d.reverse();
    d
}

fn format_int(out: &mut Vec<u8>, s: &Spec, conv: u8, v: i64) {
    let (prefix, body): (Vec<u8>, Vec<u8>) = match conv {
        b'd' | b'i' => {
            let v = if s.long { v } else { v as c_int as i64 };
            let sign: &[u8] = if v < 0 {
                b"-"
            } else if s.plus {
                b"+"
            } else if s.space {
                b" "
            } else {
                b""
            };
            (sign.to_vec(), digits(v.unsigned_abs(), 10, false, s.prec))
        }
        _ => {
            let v = if s.long { v as u64 } else { v as c_int as c_uint as u64 };
            let (base, upper) = match conv {
                b'u' => (10, false),
                b'o' => (8, false),
                b'X' => (16, true),
                _ => (16, false),
            };
            let mut d = digits(v, base, upper, s.prec);
            let mut prefix = Vec::new();
            if s.alt {
                if conv == b'o' {
                    if d[0] != b'0' {
                        d.insert(0, b'0');
                    }
                } else if (conv == b'x' || conv == b'X') && v != 0 {
                    prefix.extend_from_slice(if upper { b"0X" } else { b"0x" });
                }
            }
            (prefix, d)
        }
    };
    // a precision of 0 prints no digits for a value of 0
    let body = if s.prec == Some(0) && body == b"0" && !(conv == b'o' && s.alt) { Vec::new() } else { body };
    pad(out, s, &prefix, &body, s.prec.is_none());
}

/// `printf(fmt, args...)` with the QVM's `%f`: the formatted bytes
pub fn qvm_format(fmt: &CStr, args: &[&dyn QvmArg]) -> Vec<u8> {
    let fmt = fmt.to_bytes();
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
        let mut s = Spec::default();
        while i < fmt.len() && b"-+ #0".contains(&fmt[i]) {
            match fmt[i] {
                b'-' => s.minus = true,
                b'+' => s.plus = true,
                b' ' => s.space = true,
                b'#' => s.alt = true,
                _ => s.zero = true,
            }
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
            if b"lLqjzt".contains(&fmt[i]) {
                s.long = true;
            }
            i += 1;
        }
        if i >= fmt.len() {
            out.extend_from_slice(&fmt[start..]);
            break;
        }
        let conv = fmt[i];
        i += 1;
        let Some(arg) = args.next() else {
            panic!("qvm_format: fewer arguments than conversions in {:?}", String::from_utf8_lossy(fmt));
        };
        s.width = width.max(0) as usize;
        s.prec = if prec < 0 { None } else { Some(prec as usize) };
        match conv {
            b'f' => {
                if let Some(f) = arg.as_float() {
                    add_float(&mut out, f, width, prec)
                }
            }
            b'd' | b'i' | b'u' | b'x' | b'X' | b'o' => {
                if let Some(v) = arg.as_int() {
                    format_int(&mut out, &s, conv, v)
                }
            }
            b'c' => {
                if let Some(v) = arg.as_int() {
                    pad(&mut out, &s, b"", &[v as u8], false)
                }
            }
            b's' => {
                if let Some(b) = arg.as_str() {
                    let b = &b[..s.prec.map_or(b.len(), |p| p.min(b.len()))];
                    pad(&mut out, &s, b"", b, false)
                }
            }
            _ => out.extend_from_slice(&fmt[start..i]),
        }
    }
    out
}

/// A C string of formatted bytes: up to the first NUL, as a C string
/// ends there
pub fn to_cstring(mut v: Vec<u8>) -> CString {
    if let Some(n) = v.iter().position(|&c| c == 0) {
        v.truncate(n);
    }
    CString::new(v).unwrap_or_default()
}

/// [`qvm_format`] as a C string
pub fn qvm_format_cstring(fmt: &CStr, args: &[&dyn QvmArg]) -> CString {
    to_cstring(qvm_format(fmt, args))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(fmt: &CStr, args: &[&dyn QvmArg]) -> String {
        String::from_utf8(qvm_format(fmt, args)).unwrap()
    }

    #[test]
    fn add_float_as_bg_lib() {
        assert_eq!(f(c"%5.2f", &[&(0.999f32 as f64)]), "    0.99");
        assert_eq!(f(c"%5.2f", &[&(0.7f32 as f64)]), "    0.70");
        assert_eq!(f(c"%1.2f", &[&4.0f64]), "4.00");
        assert_eq!(f(c"%f", &[&-1.5f64]), "-1.500000");
        assert_eq!(f(c"%.1f%%", &[&12.25f64]), "12.2%");
        assert_eq!(f(c"%s=%i:%f", &[&c"a", &7, &0.5f64]), "a=7:0.500000");
        assert_eq!(f(c"%3i|%-3s|", &[&5, &c"x"]), "  5|x  |");
    }

    #[test]
    fn integers_and_chars() {
        assert_eq!(f(c"%x %X %o %u", &[&255, &255, &8, &-1]), "ff FF 10 4294967295");
        assert_eq!(f(c"%#x|%05d|%+d|% d|%-5d|", &[&255, &-42, &3, &3, &7]), "0xff|-0042|+3| 3|7    |");
        assert_eq!(f(c"%c%c|%3c", &[&65, &66, &67]), "AB|  C");
        assert_eq!(f(c"%.3d|%.0d|%ld", &[&5, &0, &-5_000_000_000i64]), "005||-5000000000");
        assert_eq!(f(c"%.2s|%5s", &[&c"hello", &"ab"]), "he|   ab");
    }

    #[test]
    fn char_arrays_and_truncation() {
        let buf: [c_char; 8] = [b'h' as c_char, b'i' as c_char, 0, b'x' as c_char, 0, 0, 0, 0];
        assert_eq!(f(c"[%s]", &[&buf]), "[hi]");
        let s = qvm_format_cstring(c"%s%s", &[&c"ab", &c"cd"]);
        assert_eq!(s.to_bytes(), b"abcd");
        assert_eq!(to_cstring(b"ab\0cd".to_vec()).to_bytes(), b"ab");
    }
}
