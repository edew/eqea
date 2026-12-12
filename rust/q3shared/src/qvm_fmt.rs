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
//! The same code formats for `cfmt!` (the engine's `com_printf!` and the
//! other print macros) as glibc's `snprintf` does: [`c_format`] adds `%p`,
//! `*`, the `h` and `hh` modifiers, the NULL `%s` and `%f %F %e %E %g %G`
//! (in [`cfloat`](crate::cfloat), exactly rounded), and writes into the
//! caller's buffer with snprintf's truncation and return value
//! ([`c_snprintf`]).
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
    /// the double a glibc `%f`, `%e` or `%g` reads
    fn as_double(&self) -> Option<f64> {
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
    fn as_double(&self) -> Option<f64> {
        Some(*self)
    }
}

impl QvmArg for f32 {
    fn as_float(&self) -> Option<f32> {
        Some(*self)
    }
    fn as_double(&self) -> Option<f64> {
        Some(*self as f64)
    }
}

/// A C pointer argument: `%p` prints the address; `%s` of a `char *` (the
/// `c!` literals and `.as_ptr()` the call sites pass) reads the
/// NUL-terminated string it points to (see [`q3core::cstr_raw::cstr_at`]).
macro_rules! ptr_arg {
    ($($p:ident),*) => {$(
        impl<T: 'static> QvmArg for *$p T {
            fn as_int(&self) -> Option<i64> {
                Some(*self as *const u8 as usize as i64)
            }
            fn as_str(&self) -> Option<&[u8]> {
                if std::any::TypeId::of::<T>() != std::any::TypeId::of::<c_char>() {
                    return None;
                }
                q3core::cstr_raw::cstr_at(*self as *const c_char).map(CStr::to_bytes)
            }
        }
    )*};
}
ptr_arg!(const, mut);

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
pub(crate) struct Spec {
    pub(crate) minus: bool,
    pub(crate) plus: bool,
    pub(crate) space: bool,
    pub(crate) alt: bool,
    pub(crate) zero: bool,
    pub(crate) width: usize,
    pub(crate) prec: Option<usize>,
    long: bool,
    /// glibc only: 1 for `h`, 2 for `hh`
    short: u8,
}

/// `body` (the digits or characters) with its sign or prefix, padded to
/// the width as printf pads
pub(crate) fn pad(out: &mut Vec<u8>, s: &Spec, prefix: &[u8], body: &[u8], zero_ok: bool) {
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
            let v = match (s.long, s.short) {
                (true, _) => v,
                (_, 1) => v as i16 as i64,
                (_, 2) => v as i8 as i64,
                _ => v as c_int as i64,
            };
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
            let v = match (s.long, s.short) {
                (true, _) => v as u64,
                (_, 1) => v as u16 as u64,
                (_, 2) => v as u8 as u64,
                _ => v as c_int as c_uint as u64,
            };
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
                    if d.first() != Some(&b'0') {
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
    format_impl(fmt.to_bytes(), args, false)
}

/// `printf(fmt, args...)` as glibc formats it: the formatted bytes
pub fn c_format(fmt: &[u8], args: &[&dyn QvmArg]) -> Vec<u8> {
    format_impl(fmt, args, true)
}

/// `snprintf(buf, buf.len(), fmt, args...)`: the output cut to fit with a
/// terminator, and the length the whole output has (what snprintf returns).
/// `fmt` is the C pointer the call-site macros hand over (NULL: empty).
pub fn c_snprintf(buf: &mut [c_char], fmt: *const c_char, args: &[&dyn QvmArg]) -> c_int {
    let fmt = q3core::cstr_raw::cstr_at(fmt).map_or(&b""[..], CStr::to_bytes);
    let out = c_format(fmt, args);
    if let Some(room) = buf.len().checked_sub(1) {
        let n = out.len().min(room);
        for (d, &s) in buf.iter_mut().zip(&out[..n]) {
            *d = s as c_char;
        }
        buf[n] = 0;
    }
    out.len() as c_int
}

/// A conversion's width or precision: digits, or `*` taking an int argument
fn number(fmt: &[u8], i: &mut usize) -> usize {
    let mut n = 0usize;
    while *i < fmt.len() && fmt[*i].is_ascii_digit() {
        n = n.saturating_mul(10).saturating_add((fmt[*i] - b'0') as usize);
        *i += 1;
    }
    n
}

fn format_impl(fmt: &[u8], args: &[&dyn QvmArg], glibc: bool) -> Vec<u8> {
    let mut args = args.iter();
    let mut next_arg = || match args.next() {
        Some(a) => *a,
        None => panic!("qvm_format: fewer arguments than conversions in {:?}", String::from_utf8_lossy(fmt)),
    };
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
        // the QVM's AddFloat takes the width and precision as ints
        let width: usize;
        let mut prec: Option<usize> = None;
        if glibc && fmt.get(i) == Some(&b'*') {
            i += 1;
            let w = next_arg().as_int().unwrap_or(0) as c_int;
            s.minus |= w < 0;
            width = w.unsigned_abs() as usize;
        } else {
            width = number(fmt, &mut i);
        }
        if i < fmt.len() && fmt[i] == b'.' {
            i += 1;
            if glibc && fmt.get(i) == Some(&b'*') {
                i += 1;
                let p = next_arg().as_int().unwrap_or(0) as c_int;
                prec = if p < 0 { None } else { Some(p as usize) };
            } else {
                prec = Some(number(fmt, &mut i));
            }
        }
        while i < fmt.len() && b"hlLqjzt".contains(&fmt[i]) {
            match fmt[i] {
                b'h' if glibc => s.short += 1,
                b'h' => {}
                _ => s.long = true,
            }
            i += 1;
        }
        if i >= fmt.len() {
            out.extend_from_slice(&fmt[start..]);
            break;
        }
        let conv = fmt[i];
        i += 1;
        let float = glibc && b"fFeEgG".contains(&conv);
        if conv == b'%' {
            out.push(b'%');
            continue;
        }
        s.width = width;
        s.prec = prec;
        let arg = next_arg();
        match conv {
            b'f' if !glibc => {
                if let Some(f) = arg.as_float() {
                    add_float(&mut out, f, width as c_int, prec.map_or(-1, |p| p as c_int))
                }
            }
            _ if float => {
                if let Some(f) = arg.as_double() {
                    crate::cfloat::format_float(&mut out, &s, conv, f)
                }
            }
            b'd' | b'i' | b'u' | b'x' | b'X' | b'o' => {
                if let Some(v) = arg.as_int() {
                    format_int(&mut out, &s, conv, v)
                }
            }
            b'p' if glibc => {
                let v = arg.as_int().unwrap_or(0);
                if v == 0 {
                    pad(&mut out, &s, b"", b"(nil)", false)
                } else {
                    s.alt = true;
                    s.long = true;
                    format_int(&mut out, &s, b'x', v)
                }
            }
            b'c' => {
                if let Some(v) = arg.as_int() {
                    pad(&mut out, &s, b"", &[v as u8], false)
                }
            }
            b's' => match arg.as_str() {
                Some(b) => {
                    let b = &b[..s.prec.map_or(b.len(), |p| p.min(b.len()))];
                    pad(&mut out, &s, b"", b, false)
                }
                // glibc's NULL: "(null)", or nothing for a precision under 6
                None if glibc && arg.as_int() == Some(0) => {
                    let b: &[u8] = if s.prec.is_none_or(|p| p >= 6) { b"(null)" } else { b"" };
                    pad(&mut out, &s, b"", b, false)
                }
                None => {}
            },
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
