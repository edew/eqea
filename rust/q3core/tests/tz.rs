//! q3core::tz against glibc's localtime_r, in the zones $TZ names (each zone
//! is read once per process, so each runs in a process of its own).
use std::ffi::{c_char, c_int, c_long};

#[repr(C)]
struct Tm {
    sec: c_int,
    min: c_int,
    hour: c_int,
    mday: c_int,
    mon: c_int,
    year: c_int,
    wday: c_int,
    yday: c_int,
    isdst: c_int,
    gmtoff: c_long,
    zone: *const c_char,
}

extern "C" {
    fn localtime_r(t: *const c_long, out: *mut Tm) -> *mut Tm;
    fn tzset();
}

fn check(tz: Option<&str>) {
    match tz {
        Some(v) => unsafe { std::env::set_var("TZ", v) },
        None => unsafe { std::env::remove_var("TZ") },
    }
    unsafe { tzset() };
    let mut x = 0x2545f4914f6cdd1du64;
    let mut times: Vec<i64> = (0..40_000).map(|i| i * 86_400 / 3 - 1_000_000_000).collect();
    for _ in 0..20_000 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        times.push((x % 4_000_000_000) as i64 + 100_000_000);
    }
    // a POSIX rule string has no history before 1970
    let posix = tz.is_some_and(|v| !v.contains('/') && v != "UTC");
    for t in times.into_iter().filter(|&t| !posix || t >= 0) {
        let c = t as c_long;
        let mut tm = Tm { sec: 0, min: 0, hour: 0, mday: 0, mon: 0, year: 0, wday: 0, yday: 0, isdst: 0, gmtoff: 0, zone: std::ptr::null() };
        assert!(!unsafe { localtime_r(&c, &mut tm) }.is_null());
        let want = [tm.sec, tm.min, tm.hour, tm.mday, tm.mon, tm.year, tm.wday, tm.yday, tm.isdst];
        let got = q3core::tz::localtime(t);
        assert_eq!(got, want, "TZ={tz:?} t={t}");
    }
}

#[test]
fn local_zone() {
    // the first zone this process uses is the one set here
    check(match std::env::var("Q3_TEST_TZ") {
        Ok(v) if v == "unset" => None,
        Ok(v) => Some(Box::leak(v.into_boxed_str())),
        Err(_) => None,
    });
}
