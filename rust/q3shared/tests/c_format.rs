//! (An integration test: q3shared forbids unsafe code, the libc call needs it.)
//!
//! `c_snprintf` against the real glibc `snprintf`: every conversion and
//! flag the formatter handles, with boundary values and many random ones
//! (every f64 bit pattern: denormals, infinities, NaNs of both signs,
//! -0.0), and the truncation and return value.

use q3shared::qvm_fmt::{c_snprintf, QvmArg};
use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, CStr, CString};

extern "C" {
    fn snprintf(d: *mut c_char, n: usize, fmt: *const c_char, ...) -> c_int;
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() >> 11) as usize % n
    }
}

/// An argument as the real `snprintf` takes it (`cval`: the C's types, raw
/// pointers included) and as `c_snprintf` takes it (`ours`: `&CStr`,
/// `Option<&CStr>` for NULL, an address for `%p`)
trait Arg: Copy {
    type C;
    type O: QvmArg;
    fn cval(self) -> Self::C;
    fn ours(self) -> Self::O;
}

macro_rules! plain_arg {
    ($($t:ty),*) => {$(
        impl Arg for $t {
            type C = $t;
            type O = $t;
            fn cval(self) -> $t {
                self
            }
            fn ours(self) -> $t {
                self
            }
        }
    )*};
}
plain_arg!(c_int, c_long, c_uint, c_ulong, usize, f64, &'static str);

/// A `char *` argument: a string or NULL
#[derive(Clone, Copy, Debug)]
struct S<'a>(Option<&'a CStr>);

impl<'a> Arg for S<'a> {
    type C = *const c_char;
    type O = Option<&'a CStr>;
    fn cval(self) -> *const c_char {
        self.0.map_or(std::ptr::null(), CStr::as_ptr)
    }
    fn ours(self) -> Self::O {
        self.0
    }
}

/// A `%p` argument: a pointer, or `c_snprintf`'s address
#[derive(Clone, Copy, Debug)]
struct P(*const u8);

impl Arg for P {
    type C = *const u8;
    type O = usize;
    fn cval(self) -> *const u8 {
        self.0
    }
    fn ours(self) -> usize {
        self.0 as usize
    }
}

/// Both formatters on `fmt` and the arguments into a buffer of `n` bytes
macro_rules! same {
    ($n:expr, $fmt:expr $(, $a:expr)*) => {{
        let fmt: &str = &$fmt;
        let f = CString::new(fmt).unwrap();
        let mut want = vec![0x55 as c_char; $n];
        // SAFETY: the format and the arguments agree, as written by the caller
        let wn = unsafe { snprintf(want.as_mut_ptr(), want.len(), f.as_ptr() $(, Arg::cval($a))*) };
        let mut got = vec![0x55 as c_char; $n];
        let gn = c_snprintf(&mut got, &f, &[$(&Arg::ours($a) as &dyn QvmArg),*]);
        let show = |b: &[c_char]| String::from_utf8_lossy(&b.iter().map(|&c| c as u8).collect::<Vec<u8>>()).into_owned();
        let args: Vec<String> = vec![$(format!("{:?}", $a)),*];
        assert_eq!((wn, show(&want)), (gn, show(&got)), "format {fmt:?} args {args:?}");
    }};
}

fn spec(r: &mut Rng, conv: &str, allowed: &str, lens: &[&str]) -> String {
    let mut s = String::from("%");
    for fl in allowed.chars() {
        if r.below(4) == 0 {
            s.push(fl);
        }
    }
    if r.below(2) == 0 {
        s += &[0, 1, 2, 5, 8, 12, 25][r.below(7)].to_string();
    }
    if r.below(2) == 0 {
        s += &format!(".{}", [0, 1, 2, 3, 6, 10, 17, 25][r.below(8)]);
    }
    s += lens[r.below(lens.len())];
    s + conv
}

const SIZES: [usize; 4] = [1024, 1024, 1024, 0];

fn some_size(r: &mut Rng) -> usize {
    match r.below(6) {
        0 => r.below(40),
        _ => SIZES[r.below(3)],
    }
}

fn double(r: &mut Rng) -> f64 {
    match r.below(10) {
        0 => f64::from_bits(r.next()),
        1 => f64::from_bits(r.next() & 0x800f_ffff_ffff_ffff), // denormal
        2 => (r.next() as i64 % 2_000_000) as f64 / 1000.0,
        3 => (r.next() as i64 % 100_000) as f64 / 8.0, // exact ties
        4 => ((r.next() as i64) >> r.below(60)) as f64,
        5 => (r.below(4000) as f64 - 2000.0) / 10f64.powi(r.below(12) as i32),
        6 => f64::from_bits(r.next() & 0xbfff_ffff_ffff_ffff | 0x3c00_0000_0000_0000),
        7 => 10f64.powi(r.below(80) as i32 - 40) * (r.below(100) as f64),
        8 => f32::from_bits(r.next() as u32) as f64,
        _ => (r.next() as f64) / (r.next() as f64),
    }
}

const SPECIAL: [f64; 28] = [
    0.0,
    -0.0,
    1.0,
    -1.0,
    0.5,
    -0.5,
    1.5,
    2.5,
    0.125,
    0.375,
    9.5,
    99.5,
    999999.5,
    9999995.0,
    0.0001,
    0.00001,
    0.000099999,
    123456.0,
    1234567.0,
    100000.0,
    999999.9999,
    1e15,
    1e16,
    1e22,
    1e23,
    f64::MAX,
    f64::MIN_POSITIVE,
    5e-324,
];

#[test]
fn floats_special_values_every_conversion() {
    let flags = ["", "-", "+", " ", "#", "0", "+0", "-+", "#0", " 0", "#+", "-#"];
    let precs = ["", ".0", ".1", ".2", ".5", ".6", ".10", ".17", ".20"];
    let widths = ["", "1", "6", "12", "30"];
    let specials = [f64::INFINITY, f64::NEG_INFINITY, f64::NAN, -f64::NAN, f64::from_bits(0x7ff0_0000_0000_0001)];
    for conv in ["f", "F", "e", "E", "g", "G"] {
        for fl in flags {
            for w in widths {
                for p in precs {
                    let f = format!("[%{fl}{w}{p}{conv}]");
                    for v in SPECIAL.into_iter().chain(specials) {
                        same!(1024, f, v);
                        same!(1024, f, -v);
                    }
                }
            }
        }
    }
}

#[test]
fn floats_random() {
    let mut r = Rng(0x9e37_79b9_7f4a_7c15);
    for _ in 0..600_000 {
        let conv = ["f", "F", "e", "E", "g", "G"][r.below(6)];
        let f = spec(&mut r, conv, "-+ #0", &[""]);
        let (v, n) = (double(&mut r), some_size(&mut r));
        same!(1024, format!("<{f}>"), v);
        if n < 64 {
            same!(n, format!("<{f}>"), v);
        }
    }
}

#[test]
fn floats_the_games_formats() {
    let mut r = Rng(12345);
    for f in ["%f", "%.2f", "%5.2f", "%3.1f", "%.0f", "%g", "%.3g", "%e"] {
        for _ in 0..20000 {
            let v = double(&mut r);
            same!(1024, f, v);
        }
        for i in -3000..3000 {
            let v = i as f64 / 16.0;
            same!(1024, f, v);
            let v = i as f32 as f64 * 0.1f32 as f64;
            same!(1024, f, v);
        }
    }
}

const INTS: [i64; 22] = [
    0,
    1,
    -1,
    7,
    -7,
    9,
    10,
    255,
    256,
    -255,
    32767,
    32768,
    -32768,
    65535,
    65536,
    i32::MAX as i64,
    i32::MIN as i64,
    u32::MAX as i64,
    i64::MAX,
    i64::MIN,
    0x1_0000_0000,
    -0x1_0000_0001,
];

fn int_value(r: &mut Rng) -> c_long {
    match r.below(4) {
        0 => INTS[r.below(INTS.len())],
        1 => (r.next() as i64) >> r.below(63),
        2 => r.next() as i32 as i64,
        _ => r.below(2000) as i64 - 1000,
    }
}

#[test]
fn integers_boundaries() {
    for conv in ["d", "i", "u", "x", "X", "o"] {
        for len in ["", "h", "hh", "l", "ll", "z", "j", "t"] {
            for fl in ["", "-", "+", " ", "#", "0", "+0", "-#", " 0", "#0"] {
                for w in ["", "1", "5", "12"] {
                    for p in ["", ".0", ".1", ".5", ".12"] {
                        let f = format!("[%{fl}{w}{p}{len}{conv}]");
                        for v in INTS {
                            same!(256, f, v);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn integers_random_and_int_arguments() {
    let mut r = Rng(777);
    for _ in 0..300_000 {
        let conv = ["d", "i", "u", "x", "X", "o"][r.below(6)];
        let f = spec(&mut r, conv, "-+ #0", &["", "", "h", "hh", "l", "ll", "z"]);
        let v = int_value(&mut r);
        let n = some_size(&mut r);
        same!(n, format!("<{f}>"), v);
        // a plain int argument with an int conversion, as the call sites pass
        let f = spec(&mut r, conv, "-+ #0", &[""]);
        let v = v as c_int;
        same!(n, format!("<{f}>"), v);
    }
}

#[test]
fn chars_strings_pointers_percent() {
    let strs: [&CStr; 6] = [c"", c"a", c"hello", c"hello, world: 0123456789", c"%d%s", c"\xff\x01tail"];
    let mut r = Rng(4242);
    for s in strs {
        for fl in ["", "-", "0", "-0"] {
            for w in ["", "1", "3", "9", "30"] {
                for p in ["", ".0", ".1", ".3", ".5", ".6", ".7", ".30"] {
                    let f = format!("[%{fl}{w}{p}s]");
                    let sp = S(Some(s));
                    same!(256, f, sp);
                    same!(4, f, sp);
                }
            }
        }
    }
    // NULL strings
    let null = S(None);
    for f in ["%s", "%10s", "%-10s", "%.3s", "%.5s", "%.6s", "%.9s", "%.0s", "%8.2s", "%-8.7s"] {
        same!(256, f, null);
    }
    for f in ["%c", "%3c", "%-3c", "%c%c%c", "[%5c]"] {
        let (a, b, c) = (65 as c_int, 0x7e as c_int, 200 as c_int);
        same!(256, f, a, b, c);
    }
    same!(256, "%c|", 0 as c_int);
    same!(256, "%c|x", 321 as c_int);
    same!(256, "100%%|%5%|%-5%|%%%d", 3 as c_int);
    same!(256, "%s=%i (%u) %x %-24s|", S(Some(c"a")), -5 as c_int, 3 as c_int, 0xbeef as c_int, S(Some(c"left")));
    // %p
    let x = 5u32;
    for (f, p) in [("%p", P(&x as *const u32 as *const u8)), ("%20p", P(&x as *const u32 as *const u8)), ("%-20p|", P(&x as *const u32 as *const u8)), ("%p", P(std::ptr::null())), ("%12p", P(std::ptr::null())), ("%-12p|", P(std::ptr::null()))] {
        same!(256, f, p);
    }
    same!(256, "%p", P(usize::MAX as *const u8));
    // * width and precision
    for (w, p) in [(5 as c_int, 2 as c_int), (-5, 2), (5, -2), (0, 0), (-12, 3), (20, 0)] {
        same!(256, "[%*d|%-*d|%.*s|%*.*s|%*.*f]", w, 42 as c_int, w, 42 as c_int, p, S(Some(c"abcdef")), w, p, S(Some(c"abcdef")), w, p, 3.14159f64);
    }
    // plain text, no conversions, and nothing at all
    same!(256, "{}", "");
    same!(256, "plain\n");
    same!(0, "plain\n");
    same!(1, "plain\n");
    // truncation and the full length
    for n in 0..30 {
        same!(n, "%s-%d-%f-%x", S(Some(c"truncate me please")), 12345 as c_int, 2.5f64, 255 as c_int);
    }
    let long = CString::new("x".repeat(5000)).unwrap();
    same!(4095, "%s", S(Some(&long)));
    same!(4095, "pre %s post", S(Some(&long)));
    let _ = &mut r;
}

#[test]
fn trailing_percent_is_literal_as_glibc_prints_it() {
    // the C leaves these undefined; the formatter echoes them
    let mut got = [0 as c_char; 16];
    c_snprintf(&mut got, c"50%", &[]);
    assert_eq!(q3shared::q_shared::cstr(&got).to_bytes(), b"50%");
}
