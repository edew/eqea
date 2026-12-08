//! `long double` as gcc has it on x86-64: the x87 80-bit extended format in
//! a 16-byte, 16-aligned slot (the top 6 bytes are padding). The script
//! tokenizer keeps every number's value in one (`token_t.floatvalue`) and
//! computes it in extended precision, so the port does the same arithmetic
//! on the x87 unit, one instruction per C operation, rounding to the 64-bit
//! mantissa the default control word sets.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::arch::asm;

#[repr(C, align(16))]
#[derive(Clone, Copy, Default)]
pub struct LongDouble(pub [u8; 16]);

impl LongDouble {
    pub const ZERO: LongDouble = LongDouble([0; 16]);

    /// The 10 bytes that hold the value (the rest is padding).
    pub fn bits(&self) -> [u8; 10] {
        let mut b = [0u8; 10];
        b.copy_from_slice(&self.0[..10]);
        b
    }

    /// (long double) of an `unsigned long`: exact, as gcc's conversion is.
    pub fn from_u64(v: u64) -> LongDouble {
        let mut r = LongDouble::ZERO;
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
    pub fn from_i64(v: i64) -> LongDouble {
        let mut r = LongDouble::ZERO;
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
    pub fn from_f64(v: f64) -> LongDouble {
        let mut r = LongDouble::ZERO;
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
        let two63 = LongDouble::from_u64(1 << 63);
        if self.ge(two63) {
            (self.sub(two63).to_i64() as u64) ^ (1 << 63)
        } else {
            self.to_i64() as u64
        }
    }

    fn op(self, b: LongDouble, which: u8) -> LongDouble {
        let mut r = LongDouble::ZERO;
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
    pub fn add(self, b: LongDouble) -> LongDouble {
        self.op(b, 0)
    }
    /// self - b
    pub fn sub(self, b: LongDouble) -> LongDouble {
        self.op(b, 1)
    }
    /// self * b
    pub fn mul(self, b: LongDouble) -> LongDouble {
        self.op(b, 2)
    }
    /// self / b
    pub fn div(self, b: LongDouble) -> LongDouble {
        self.op(b, 3)
    }

    /// self >= b (false if either is a NaN)
    pub fn ge(self, b: LongDouble) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
