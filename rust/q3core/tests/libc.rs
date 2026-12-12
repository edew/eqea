//! glibc as the reference for q3core::libc (the real `rand`, `atof`, `atoi`, `ctime`).

use q3core::libc::*;
use std::ffi::CStr;
use std::ffi::{c_char, c_double, c_int, c_long, CString};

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
        "",
        "0",
        "  12",
        "-3.5",
        "+.5e1",
        "1.",
        ".",
        "-",
        "1e",
        "1e+",
        "1e5x",
        "1.5.5",
        "0x",
        "0x10",
        "0x1.8p3",
        "0X.8",
        "0x1p-2",
        "0xg",
        "inf",
        "-Infinity",
        "nan",
        "INFx",
        "1e999",
        "-1e999",
        "1e-999",
        "123456789012345678901234567890",
        "3.14159265358979323846",
        "0.1",
        "9223372036854775807",
        "9223372036854775808",
        "-9223372036854775809",
        "4294967296",
        "2147483648",
        "-2147483649",
        "\t\n 42abc",
        "007",
        "1_0",
        "0.000001",
        "5e-324",
        "2.4703282292062328e-324",
        "0x1.fffffffffffffp1023",
        "0x123456789abcdef01",
        "0x.0000001p20",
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
