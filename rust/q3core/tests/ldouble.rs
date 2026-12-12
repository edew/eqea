//! The x87 instructions as the reference for the software `LongDouble`.

use q3core::ldouble::*;

/// The x87 instructions themselves, which the software above must match
/// bit for bit
mod x87 {
    use std::arch::asm;
    #[repr(C, align(16))]
    #[derive(Clone, Copy, Default)]
    pub struct X87(pub [u8; 16]);

    impl X87 {
        pub const ZERO: X87 = X87([0; 16]);

        /// (long double) of an `unsigned long`: exact, as gcc's conversion is.
        pub fn from_u64(v: u64) -> X87 {
            let mut r = X87::ZERO;
            let two64: f32 = 18446744073709551616.0;
            unsafe {
                asm!(
                    "fild qword ptr [{v}]",
                    "test byte ptr [{v} + 7], 0x80",
                    "jz 2f",
                    "fadd dword ptr [{c}]",
                    "2:",
                    "fstp tbyte ptr [{r}]",
                    v = in(reg) &v,
                    c = in(reg) &two64,
                    r = in(reg) r.0.as_mut_ptr(),
                    out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
                    out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
                    options(nostack),
                );
            }
            r
        }

        /// (long double) of a signed long (or int, widened first)
        pub fn from_i64(v: i64) -> X87 {
            let mut r = X87::ZERO;
            unsafe {
                asm!(
                    "fild qword ptr [{v}]",
                    "fstp tbyte ptr [{r}]",
                    v = in(reg) &v,
                    r = in(reg) r.0.as_mut_ptr(),
                    out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
                    out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
                    options(nostack),
                );
            }
            r
        }

        /// (long double) of a double: exact
        pub fn from_f64(v: f64) -> X87 {
            let mut r = X87::ZERO;
            unsafe {
                asm!(
                    "fld qword ptr [{v}]",
                    "fstp tbyte ptr [{r}]",
                    v = in(reg) &v,
                    r = in(reg) r.0.as_mut_ptr(),
                    out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
                    out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
                    options(nostack),
                );
            }
            r
        }

        /// (float) of a long double: one rounding, as the C's store does
        pub fn to_f32(self) -> f32 {
            let mut r: f32 = 0.0;
            unsafe {
                asm!(
                    "fld tbyte ptr [{v}]",
                    "fstp dword ptr [{r}]",
                    v = in(reg) self.0.as_ptr(),
                    r = in(reg) &mut r,
                    out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
                    out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
                    options(nostack),
                );
            }
            r
        }

        /// (double) of a long double
        pub fn to_f64(self) -> f64 {
            let mut r: f64 = 0.0;
            unsafe {
                asm!(
                    "fld tbyte ptr [{v}]",
                    "fstp qword ptr [{r}]",
                    v = in(reg) self.0.as_ptr(),
                    r = in(reg) &mut r,
                    out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
                    out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
                    options(nostack),
                );
            }
            r
        }

        /// (long) of a long double, truncating; out of range gives LONG_MIN,
        /// as the x87 conversion does.
        pub fn to_i64(self) -> i64 {
            let mut r: i64 = 0;
            unsafe {
                asm!(
                    "fld tbyte ptr [{v}]",
                    "fisttp qword ptr [{r}]",
                    v = in(reg) self.0.as_ptr(),
                    r = in(reg) &mut r,
                    out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
                    out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
                    options(nostack),
                );
            }
            r
        }

        /// (unsigned long) of a long double, as gcc converts it: values from
        /// 2^63 up go through x - 2^63; the rest (negative ones included, which
        /// the C leaves undefined) are converted as a signed long.
        pub fn to_u64(self) -> u64 {
            let two63 = X87::from_u64(1 << 63);
            if self.ge(two63) {
                (self.sub(two63).to_i64() as u64) ^ (1 << 63)
            } else {
                self.to_i64() as u64
            }
        }

        fn op(self, b: X87, which: u8) -> X87 {
            let mut r = X87::ZERO;
            unsafe {
                match which {
                    0 => asm!(
                        "fld tbyte ptr [{a}]",
                        "fld tbyte ptr [{b}]",
                        "faddp st(1), st",
                        "fstp tbyte ptr [{r}]",
                        a = in(reg) self.0.as_ptr(), b = in(reg) b.0.as_ptr(), r = in(reg) r.0.as_mut_ptr(),
                        out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
                        out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
                        options(nostack),
                    ),
                    1 => asm!(
                        "fld tbyte ptr [{a}]",
                        "fld tbyte ptr [{b}]",
                        "fsubp st(1), st",
                        "fstp tbyte ptr [{r}]",
                        a = in(reg) self.0.as_ptr(), b = in(reg) b.0.as_ptr(), r = in(reg) r.0.as_mut_ptr(),
                        out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
                        out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
                        options(nostack),
                    ),
                    2 => asm!(
                        "fld tbyte ptr [{a}]",
                        "fld tbyte ptr [{b}]",
                        "fmulp st(1), st",
                        "fstp tbyte ptr [{r}]",
                        a = in(reg) self.0.as_ptr(), b = in(reg) b.0.as_ptr(), r = in(reg) r.0.as_mut_ptr(),
                        out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
                        out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
                        options(nostack),
                    ),
                    _ => asm!(
                        "fld tbyte ptr [{a}]",
                        "fld tbyte ptr [{b}]",
                        "fdivp st(1), st",
                        "fstp tbyte ptr [{r}]",
                        a = in(reg) self.0.as_ptr(), b = in(reg) b.0.as_ptr(), r = in(reg) r.0.as_mut_ptr(),
                        out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
                        out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
                        options(nostack),
                    ),
                }
            }
            r
        }

        /// self + b
        pub fn add(self, b: X87) -> X87 {
            self.op(b, 0)
        }
        /// self - b
        pub fn sub(self, b: X87) -> X87 {
            self.op(b, 1)
        }
        /// self * b
        pub fn mul(self, b: X87) -> X87 {
            self.op(b, 2)
        }
        /// self / b
        pub fn div(self, b: X87) -> X87 {
            self.op(b, 3)
        }

        /// self >= b (false if either is a NaN)
        pub fn ge(self, b: X87) -> bool {
            let r: u8;
            unsafe {
                asm!(
                    "fld tbyte ptr [{b}]",
                    "fld tbyte ptr [{a}]",
                    "fucomip st, st(1)",
                    "fstp st(0)",
                    "setae {r}",
                    a = in(reg) self.0.as_ptr(), b = in(reg) b.0.as_ptr(), r = out(reg_byte) r,
                    out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
                    out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
                    options(nostack),
                );
            }
            // fucomip sets CF for unordered as well; exclude NaNs (PF)
            r != 0 && !self.is_nan() && !b.is_nan()
        }

        pub fn is_nan(self) -> bool {
            let exp = u16::from_le_bytes([self.0[8], self.0[9]]) & 0x7fff;
            let mant = u64::from_le_bytes(self.0[..8].try_into().unwrap());
            exp == 0x7fff && (mant << 1) != 0
        }
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// A random extended value, biased to the interesting ones: denormals,
/// the exponent extremes, zeros, infinities, NaNs, small integers
fn rand_ld(r: &mut Rng) -> LongDouble {
    let (a, b) = (r.next(), r.next());
    let sign = (a >> 63) as u16;
    let ex: u16 = match a % 16 {
        0 => 0,
        1 => 0x7fff,
        2 => 1,
        3 => 0x7ffe,
        4 => 16383 - 70 + (b % 140) as u16,
        5 => 16383 - 3 + (b % 7) as u16,
        _ => (b >> 20) as u16 % 0x7fff,
    };
    let mut mant = match (a >> 8) % 8 {
        0 => 1 << 63,
        1 => (1 << 63) | (b & 0xff),
        2 => u64::MAX,
        3 => (1 << 63) | (b >> 3 << 3 << 40),
        _ => b | 1 << 63,
    };
    if ex == 0 {
        mant = match (a >> 16) % 4 {
            0 => 0,
            1 => mant >> (b % 64),
            _ => mant & !(1 << 63),
        };
    }
    if ex == 0x7fff && (a >> 24) % 2 == 0 {
        mant = 1 << 63; // infinity
    }
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&mant.to_le_bytes());
    bytes[8..10].copy_from_slice(&(sign << 15 | ex).to_le_bytes());
    LongDouble(bytes)
}

fn same(a: LongDouble, b: x87::X87) -> bool {
    a.0[..10] == b.0[..10]
}

#[test]
fn arithmetic_matches_the_x87() {
    let mut r = Rng(0x9e3779b97f4a7c15);
    for i in 0..4_000_000 {
        let a = rand_ld(&mut r);
        let b = match i % 4 {
            // near a, or near -a: cancellation; small integers: exact ties
            1 => {
                let mut b = a;
                b.0[0] ^= (r.next() % 8) as u8;
                b.0[9] ^= 0x80 * (r.next() % 2) as u8;
                b
            }
            2 => LongDouble::from_i64((r.next() % 2000) as i64 - 1000),
            _ => rand_ld(&mut r),
        };
        let a = if i % 4 == 2 { LongDouble::from_i64((r.next() % 100_000) as i64 - 50_000) } else { a };
        let (xa, xb) = (x87::X87(a.0), x87::X87(b.0));
        let ctx = || format!("{:02x?} {:02x?}", &a.0[..10], &b.0[..10]);
        assert!(
            same(a.add(b), xa.add(xb)),
            "add {} got {:02x?} want {:02x?}",
            ctx(),
            &a.add(b).0[..10],
            &xa.add(xb).0[..10]
        );
        assert!(same(a.sub(b), xa.sub(xb)), "sub {}", ctx());
        assert!(same(a.mul(b), xa.mul(xb)), "mul {}", ctx());
        assert!(same(a.div(b), xa.div(xb)), "div {}", ctx());
        assert_eq!(a.ge(b), xa.ge(xb), "ge {}", ctx());
        assert_eq!(a.to_f32().to_bits(), xa.to_f32().to_bits(), "to_f32 {}", ctx());
        assert_eq!(a.to_f64().to_bits(), xa.to_f64().to_bits(), "to_f64 {}", ctx());
        assert_eq!(a.to_i64(), xa.to_i64(), "to_i64 {}", ctx());
        if !a.is_nan() {
            assert_eq!(a.to_u64(), xa.to_u64(), "to_u64 {}", ctx());
        }
        assert_eq!(a.is_nan(), xa.is_nan());
    }
}

#[test]
fn conversions_match_the_x87() {
    let mut r = Rng(0x1234_5678_9abc_def1);
    for i in 0..2_000_000u64 {
        let v = r.next() >> (i % 64);
        assert!(same(LongDouble::from_u64(v), x87::X87::from_u64(v)), "from_u64 {v}");
        assert!(same(LongDouble::from_i64(v as i64), x87::X87::from_i64(v as i64)), "from_i64 {v}");
        assert!(same(LongDouble::from_i64(-(v as i64)), x87::X87::from_i64(-(v as i64))), "from_i64 -{v}");
        let f = f64::from_bits(r.next());
        assert!(same(LongDouble::from_f64(f), x87::X87::from_f64(f)), "from_f64 {:#x}", f.to_bits());
        let g = f64::from_bits(r.next() & !(0x7ff << 52) | (i % 3) << 52);
        assert!(same(LongDouble::from_f64(g), x87::X87::from_f64(g)), "from_f64 {:#x}", g.to_bits());
    }
    for v in [i64::MIN, i64::MAX, 0, -1, 1] {
        assert!(same(LongDouble::from_i64(v), x87::X87::from_i64(v)));
    }
    for v in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN, -0.0, 0.0, f64::MIN_POSITIVE, 5e-324, f64::MAX] {
        assert!(same(LongDouble::from_f64(v), x87::X87::from_f64(v)));
    }
}

#[test]
fn round_trips() {
    for v in [0.0f64, 1.0, -2.5, 1e300, 0.1, 123456789.123] {
        assert_eq!(LongDouble::from_f64(v).to_f64(), v);
    }
    for v in [0u64, 1, 10, u64::MAX, 1 << 63, (1 << 63) + 12345, 0x7fff_ffff_ffff_ffff] {
        assert_eq!(LongDouble::from_u64(v).to_u64(), v);
    }
    assert_eq!(LongDouble::from_i64(-7).to_i64(), -7);
    let tenth = LongDouble::from_u64(1).div(LongDouble::from_u64(10));
    assert_ne!(tenth.to_f64().to_bits(), 0);
    assert_eq!(tenth.to_f32(), 0.1f32);
    assert!(LongDouble::from_u64(3).ge(LongDouble::from_u64(3)));
    assert!(!LongDouble::from_u64(2).ge(LongDouble::from_u64(3)));
}
