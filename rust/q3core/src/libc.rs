//! The C library behaviour the ports keep, in safe Rust where std can do it
//! (glibc's `rand` sequence, `atof`/`atoi`'s parsing, `ctime`'s text) and
//! as the three calls std cannot make: variadic `snprintf` (the `cfmt!`
//! formatter), `localtime_r` (std has no local time zone) and `raise`.
use std::ffi::{c_char, c_double, c_int, c_long, CString};
use std::sync::Mutex;

extern "C" {
    /// The formatter behind `cfmt!`, so glibc's formatting and truncation
    /// stay exactly the C's. Variadic: no safe std equivalent.
    pub fn snprintf(d: *mut c_char, n: usize, fmt: *const c_char, ...) -> c_int;
    fn localtime_r(t: *const c_long, out: *mut CTm) -> *mut CTm;
}

extern "C-unwind" {
    fn raise(sig: c_int) -> c_int;
}

/// glibc's `random()` in its default TYPE_3 mode (degree 31, separation 3),
/// which is what `rand()` and `srand()` run: `r[i] = r[i-3] + r[i-31]`.
struct Rng {
    r: [u32; 31],
    f: usize,
    b: usize,
}

impl Rng {
    fn new(seed: u32) -> Rng {
        let seed = if seed == 0 { 1 } else { seed };
        let mut r = [0u32; 31];
        r[0] = seed;
        let mut word = seed as i32 as i64;
        for x in r.iter_mut().skip(1) {
            // 16807 * word % 2147483647, by Schrage's method as glibc does
            let (hi, lo) = (word / 127773, word % 127773);
            word = 16807 * lo - 2836 * hi;
            if word < 0 {
                word += 2147483647;
            }
            *x = word as u32;
        }
        let mut g = Rng { r, f: 3, b: 0 };
        for _ in 0..310 {
            g.next();
        }
        g
    }

    fn next(&mut self) -> c_int {
        let v = self.r[self.f].wrapping_add(self.r[self.b]);
        self.r[self.f] = v;
        self.f = (self.f + 1) % 31;
        self.b = (self.b + 1) % 31;
        (v >> 1) as c_int
    }
}

static RNG: Mutex<Option<Rng>> = Mutex::new(None);

/// libc's `rand()`: glibc's sequence, seeded 1 until `c_srand`
pub fn c_rand() -> c_int {
    RNG.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(|| Rng::new(1)).next()
}

/// libc's `srand(seed)`
pub fn c_srand(seed: u32) {
    *RNG.lock().unwrap_or_else(|e| e.into_inner()) = Some(Rng::new(seed));
}

fn skip_space(b: &[u8]) -> &[u8] {
    let n = b.iter().take_while(|c| matches!(c, b' ' | b'\t'..=b'\r')).count();
    &b[n..]
}

fn starts_with_ci(b: &[u8], p: &[u8]) -> bool {
    b.len() >= p.len() && b.iter().zip(p).all(|(a, b)| a.to_ascii_lowercase() == *b)
}

/// strtod's value of the prefix of `b` that is a number (0 if none)
fn strtod(b: &[u8]) -> c_double {
    let b = skip_space(b);
    let (neg, b) = match b.first() {
        Some(b'-') => (true, &b[1..]),
        Some(b'+') => (false, &b[1..]),
        _ => (false, b),
    };
    let v = if starts_with_ci(b, b"inf") {
        f64::INFINITY
    } else if starts_with_ci(b, b"nan") {
        f64::NAN
    } else if starts_with_ci(b, b"0x") && hex_start(&b[2..]) {
        strtod_hex(&b[2..])
    } else if let Some(v) = strtod_dec(b) {
        v
    } else {
        return 0.0; // no number: +0 whatever the sign
    };
    if neg {
        -v
    } else {
        v
    }
}

fn hex_start(b: &[u8]) -> bool {
    match b {
        [c, ..] if c.is_ascii_hexdigit() => true,
        [b'.', c, ..] => c.is_ascii_hexdigit(),
        _ => false,
    }
}

/// The decimal prefix of `b` (digits, point, exponent), by Rust's
/// correctly rounded parse, as glibc's is.
fn strtod_dec(b: &[u8]) -> Option<c_double> {
    let digits = |from: usize| b[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let int = digits(0);
    let mut end = int;
    let mut frac = 0;
    if b.get(end) == Some(&b'.') {
        frac = digits(end + 1);
        end += 1 + frac;
    }
    if int + frac == 0 {
        return None;
    }
    if matches!(b.get(end), Some(b'e' | b'E')) {
        let mut e = end + 1;
        if matches!(b.get(e), Some(b'+' | b'-')) {
            e += 1;
        }
        let n = digits(e);
        if n > 0 {
            end = e + n;
        }
    }
    // all ASCII
    std::str::from_utf8(&b[..end]).ok().and_then(|s| s.parse().ok())
}

/// A hexadecimal float after its `0x`: hex digits, point, `p` exponent
fn strtod_hex(b: &[u8]) -> c_double {
    let (mut mant, mut sticky, mut exp, mut i, mut point) = (0u64, false, 0i64, 0, false);
    while let Some(&c) = b.get(i) {
        if c == b'.' && !point {
            point = true;
        } else if let Some(d) = (c as char).to_digit(16) {
            if mant >> 60 == 0 {
                mant = mant << 4 | d as u64;
                exp -= 4 * point as i64;
            } else {
                sticky |= d != 0;
                exp += 4 * !point as i64;
            }
        } else {
            break;
        }
        i += 1;
    }
    if matches!(b.get(i), Some(b'p' | b'P')) {
        let mut j = i + 1;
        let neg = b.get(j) == Some(&b'-');
        if matches!(b.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        let n = b[j..].iter().take_while(|c| c.is_ascii_digit()).count();
        if n > 0 {
            let e = b[j..j + n].iter().fold(0i64, |a, c| a.saturating_mul(10).saturating_add((c - b'0') as i64));
            exp = exp.saturating_add(if neg { -e } else { e });
        }
    }
    // the sticky bit keeps the one rounding right
    let mut v = (mant | sticky as u64) as f64;
    let mut e = exp.clamp(-2200, 2200);
    while e != 0 {
        let step = e.clamp(-1000, 1000);
        v *= 2f64.powi(step as i32);
        e -= step;
    }
    v
}

/// libc's `atof(s)`
pub fn c_atof(s: &std::ffi::CStr) -> c_double {
    strtod(s.to_bytes())
}

/// libc's `atoi(s)`: strtol's long, cut to int
pub fn c_atoi(s: &std::ffi::CStr) -> c_int {
    let b = skip_space(s.to_bytes());
    let (neg, b) = match b.first() {
        Some(b'-') => (true, &b[1..]),
        Some(b'+') => (false, &b[1..]),
        _ => (false, b),
    };
    let mut v: i64 = 0;
    for c in b.iter().take_while(|c| c.is_ascii_digit()) {
        let d = (c - b'0') as i64;
        v = if neg { v.saturating_mul(10).saturating_sub(d) } else { v.saturating_mul(10).saturating_add(d) };
    }
    v as c_int
}

/// libc's `time(NULL)`
pub fn c_time() -> c_long {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as c_long)
}

/// glibc's struct tm
#[repr(C)]
struct CTm {
    tm_sec: c_int,
    tm_min: c_int,
    tm_hour: c_int,
    tm_mday: c_int,
    tm_mon: c_int,
    tm_year: c_int,
    tm_wday: c_int,
    tm_yday: c_int,
    tm_isdst: c_int,
    tm_gmtoff: c_long,
    tm_zone: *const c_char,
}

/// libc's `localtime(&t)`: `[tm_sec, tm_min, tm_hour, tm_mday, tm_mon,
/// tm_year, tm_wday, tm_yday, tm_isdst]`; `None` if it failed
pub fn c_localtime(t: c_long) -> Option<[c_int; 9]> {
    let mut tm = CTm {
        tm_sec: 0,
        tm_min: 0,
        tm_hour: 0,
        tm_mday: 0,
        tm_mon: 0,
        tm_year: 0,
        tm_wday: 0,
        tm_yday: 0,
        tm_isdst: 0,
        tm_gmtoff: 0,
        tm_zone: std::ptr::null(),
    };
    // SAFETY: localtime_r reads t and fills tm (tm_zone points into libc's
    // zone table, which is never read here)
    let p = unsafe { localtime_r(&t, &mut tm) };
    if p.is_null() {
        return None;
    }
    Some([tm.tm_sec, tm.tm_min, tm.tm_hour, tm.tm_mday, tm.tm_mon, tm.tm_year, tm.tm_wday, tm.tm_yday, tm.tm_isdst])
}

/// libc's `ctime(&t)` of `time(NULL)`: "Sun Sep 16 01:03:52 1973\n"
pub fn c_ctime_now() -> CString {
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let Some(tm) = c_localtime(c_time()) else { return CString::default() };
    let day = DAYS[tm[6].rem_euclid(7) as usize];
    let month = MONTHS[tm[4].rem_euclid(12) as usize];
    let s = format!("{day} {month}{:3} {:02}:{:02}:{:02} {}\n", tm[3], tm[2], tm[1], tm[0], tm[5] as i64 + 1900);
    CString::new(s).unwrap_or_default()
}

/// libc's `raise(sig)`
pub fn c_raise(sig: c_int) {
    // SAFETY: raising a signal in this process, as the C's crash command did
    unsafe {
        raise(sig);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    extern "C" {
        fn atof(s: *const c_char) -> c_double;
        fn atoi(s: *const c_char) -> c_int;
        fn rand() -> c_int;
        fn srand(seed: u32);
        fn ctime(t: *const c_long) -> *mut c_char;
    }

    #[test]
    fn rand_is_glibcs() {
        for seed in [1u32, 0, 7, 12345, 0xdead_beef, u32::MAX] {
            unsafe { srand(seed) };
            c_srand(seed);
            for _ in 0..2000 {
                assert_eq!(c_rand(), unsafe { rand() }, "seed {seed}");
            }
        }
    }

    #[test]
    fn atof_atoi_are_glibcs() {
        let cases = [
            "", "0", "  12", "-3.5", "+.5e1", "1.", ".", "-", "1e", "1e+", "1e5x", "1.5.5", "0x", "0x10", "0x1.8p3",
            "0X.8", "0x1p-2", "0xg", "inf", "-Infinity", "nan", "INFx", "1e999", "-1e999", "1e-999", "123456789012345678901234567890",
            "3.14159265358979323846", "0.1", "9223372036854775807", "9223372036854775808", "-9223372036854775809",
            "4294967296", "2147483648", "-2147483649", "\t\n 42abc", "007", "1_0", "0.000001", "5e-324", "2.4703282292062328e-324",
            "0x1.fffffffffffffp1023", "0x123456789abcdef01", "0x.0000001p20",
        ];
        for s in cases {
            let c = CString::new(s).unwrap();
            let (a, b) = (c_atof(&c), unsafe { atof(c.as_ptr()) });
            assert!(a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()), "atof {s:?}: {a} vs {b}");
            assert_eq!(c_atoi(&c), unsafe { atoi(c.as_ptr()) }, "atoi {s:?}");
        }
    }

    #[test]
    fn atof_atoi_random_strings() {
        let alpha = b"0123456789012345.eE+- xXaAfpP";
        let mut x = 0x2545f4914f6cdd1du64;
        for _ in 0..200_000 {
            let mut s = Vec::new();
            for _ in 0..(1 + x % 24) {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                s.push(alpha[(x >> 20) as usize % alpha.len()]);
            }
            let c = CString::new(s).unwrap();
            let (a, b) = (c_atof(&c), unsafe { atof(c.as_ptr()) });
            assert!(a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()), "atof {c:?}: {a} vs {b}");
            assert_eq!(c_atoi(&c), unsafe { atoi(c.as_ptr()) }, "atoi {c:?}");
        }
    }

    #[test]
    fn ctime_is_glibcs() {
        let t = c_time();
        let want = unsafe { CStr::from_ptr(ctime(&t)) }.to_owned();
        let got = c_ctime_now();
        // the clock may have ticked between the two
        assert_eq!(got.as_bytes().len(), want.as_bytes().len());
        assert_eq!(&got.as_bytes()[..10], &want.as_bytes()[..10]);
    }
}
