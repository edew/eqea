//! glibc's `%f %F %e %E %g %G` in safe Rust, for [`c_format`](crate::qvm_fmt::c_format).
//!
//! Rust's `{:.*}` and `{:.*e}` convert the exact binary value to decimal
//! and round it to nearest, ties to even, as glibc does in the default
//! rounding mode; so the digits are the same for every double, denormals
//! included. What is done here is C's layout around them: the exponent's
//! form (`e+05`), `%g`'s choice of style and its trailing zeros, the `#`,
//! `+`, space, `0` and `-` flags, and `inf` and `nan` (with a `-` for a
//! negative one, as glibc prints it).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use crate::qvm_fmt::{pad, Spec};

/// `%f`'s digits of the non-negative `a`
fn fixed(a: f64, prec: usize, alt: bool) -> Vec<u8> {
    // Rust's formatter panics for a precision above u16::MAX; a double has
    // no digit past the 1074th fraction digit, so the rest is zeros
    let p = prec.min(1100);
    let mut s = format!("{a:.p$}").into_bytes();
    s.resize(s.len() + (prec - p), b'0');
    if alt && prec == 0 {
        s.push(b'.');
    }
    s
}

/// `a` as Rust's `{:.*e}` writes it: the mantissa digits and the exponent
fn sci(a: f64, prec: usize) -> (String, i32) {
    // as `fixed`: no double has more than 767 significant digits
    let p = prec.min(800);
    let s = format!("{a:.p$e}");
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    let mut m = m.to_string();
    if prec > p {
        if !m.contains('.') {
            m.push('.');
        }
        m.extend(std::iter::repeat_n('0', prec - p));
    }
    (m, e.parse().unwrap_or(0))
}

/// `d.ddd` and its exponent as `d.ddde+XX`
fn expo_text(mut mant: String, exp: i32, alt: bool, upper: bool) -> Vec<u8> {
    if alt && !mant.contains('.') {
        mant.push('.');
    }
    let sign = if exp < 0 { '-' } else { '+' };
    let e = if upper { 'E' } else { 'e' };
    format!("{mant}{e}{sign}{:02}", exp.unsigned_abs()).into_bytes()
}

/// `%g`'s removal of trailing fraction zeros (and the point they leave)
fn strip(s: &mut String) {
    if s.contains('.') {
        let n = s.trim_end_matches('0').trim_end_matches('.').len();
        s.truncate(n);
    }
}

/// `v` formatted by the conversion `conv` (one of `fFeEgG`) with the flags,
/// width and precision of `s`
pub(crate) fn format_float(out: &mut Vec<u8>, s: &Spec, conv: u8, v: f64) {
    let upper = conv.is_ascii_uppercase();
    let sign: &[u8] = if v.is_sign_negative() {
        b"-"
    } else if s.plus {
        b"+"
    } else if s.space {
        b" "
    } else {
        b""
    };
    if !v.is_finite() {
        let body: &[u8] = match (v.is_nan(), upper) {
            (true, false) => b"nan",
            (true, true) => b"NAN",
            (false, false) => b"inf",
            (false, true) => b"INF",
        };
        pad(out, s, sign, body, false);
        return;
    }
    let a = v.abs();
    let body = match conv.to_ascii_lowercase() {
        b'f' => fixed(a, s.prec.unwrap_or(6), s.alt),
        b'e' => {
            let (m, e) = sci(a, s.prec.unwrap_or(6));
            expo_text(m, e, s.alt, upper)
        }
        _ => {
            // %g: precision P (0 is 1); the exponent X of %e at P-1 digits
            // picks the style
            let p = s.prec.unwrap_or(6).max(1);
            let (m, x) = sci(a, p - 1);
            if x >= -4 && x < p.min(i32::MAX as usize) as i32 {
                let mut f = String::from_utf8(fixed(a, (p as i32 - 1 - x) as usize, false)).unwrap_or_default();
                if !s.alt {
                    strip(&mut f);
                } else if !f.contains('.') {
                    f.push('.');
                }
                f.into_bytes()
            } else {
                let mut m = m;
                if !s.alt {
                    strip(&mut m);
                } else if x == p as i32 && sci(a, 40).1 == x - 1 {
                    // glibc's quirk: %g picks fixed by the unrounded exponent,
                    // and when rounding then carries to the next power of ten
                    // (999999.5 with %#g) it prints "1." + "e+06", the zeros lost
                    m = String::from("1");
                }
                expo_text(m, x, s.alt, upper)
            }
        }
    };
    pad(out, s, sign, &body, true);
}
