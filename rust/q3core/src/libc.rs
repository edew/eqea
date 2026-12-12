//! The C library behaviour the ports keep, in safe Rust: glibc's `rand`
//! sequence, `atof`/`atoi`'s parsing, `ctime`'s text, `localtime` (the TZif
//! file $TZ or /etc/localtime names, read by [`crate::tz`]) and `raise`
//! (an abort). (`cfmt!`'s `snprintf` is q3shared's.)
use std::ffi::{c_double, c_int, c_long, CString};
use std::cell::RefCell;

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

thread_local! {
    /// each thread's (each engine's) own generator
    static RNG: RefCell<Option<Rng>> = const { RefCell::new(None) };
}

/// libc's `rand()`: glibc's sequence, seeded 1 until `c_srand`
pub fn c_rand() -> c_int {
    RNG.with_borrow_mut(|r| r.get_or_insert_with(|| Rng::new(1)).next())
}

/// libc's `srand(seed)`
pub fn c_srand(seed: u32) {
    RNG.with_borrow_mut(|r| *r = Some(Rng::new(seed)));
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

/// libc's `localtime(&t)`: `[tm_sec, tm_min, tm_hour, tm_mday, tm_mon,
/// tm_year, tm_wday, tm_yday, tm_isdst]`; `None` if it failed
pub fn c_localtime(t: c_long) -> Option<[c_int; 9]> {
    Some(crate::tz::localtime(t as i64))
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

/// libc's `raise(sig)`, for SIGFPE (8) and SIGSEGV (11): the C's crash command
/// and the x86 divide fault killed the process; this does too (SIGABRT, as
/// std has no other way to raise a signal). Does not return.
pub fn c_raise(_sig: c_int) -> ! {
    std::process::abort()
}
