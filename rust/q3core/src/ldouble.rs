//! `long double` as gcc has it on x86-64: the x87 80-bit extended format in
//! a 16-byte, 16-aligned slot (the top 6 bytes are padding). The script
//! tokenizer keeps every number's value in one (`token_t.floatvalue`) and
//! computes it in extended precision, and the clipper's split point needs
//! the same (a double is an ulp off). This is the x87 unit's arithmetic in
//! software: each operation is computed exactly and rounded once, to nearest
//! even, to the 64-bit mantissa the default control word sets, with the
//! 15-bit exponent range (denormals, infinities and NaNs as the x87
//! produces them). The tests run it against the x87 instructions.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::cmp::Ordering;

#[repr(C, align(16))]
#[derive(Clone, Copy, Default)]
pub struct LongDouble(pub [u8; 16]);

/// An unpacked value
#[derive(Clone, Copy)]
enum Class {
    /// sign, 64-bit significand (integer bit included)
    Nan(bool, u64),
    Inf(bool),
    Zero(bool),
    /// sign; the value is `m * 2^e`, `m != 0`, not necessarily normalised
    Fin(bool, u64, i32),
}

/// A rounded result: `kept * 2^q`
enum Rounded {
    Zero,
    Fin(u64, i32),
    Inf,
}

/// Rounds `(mant + sticky/2) * 2^exp` (`mant != 0`; `sticky`: nonzero
/// bits below `mant`'s) to nearest even in a format of `p` bits and least
/// normal exponent `emin`, with the largest at `emax`.
fn round(mant: u128, exp: i32, sticky: bool, p: i32, emin: i32, emax: i32) -> Rounded {
    let lz = mant.leading_zeros() as i32;
    let (m, exp) = (mant << lz, exp - lz);
    let q = (exp + 127 - (p - 1)).max(emin - (p - 1));
    let shift = q - exp;
    if shift >= 129 {
        return Rounded::Zero;
    }
    let shift = shift as u32;
    let (mut kept, rem) = if shift >= 128 { (0, m) } else { (m >> shift, m & ((1u128 << shift) - 1)) };
    let half = 1u128 << (shift - 1);
    if rem > half || (rem == half && (sticky || kept & 1 == 1)) {
        kept += 1;
    }
    let mut q = q;
    if kept == 1u128 << p {
        kept >>= 1;
        q += 1;
    }
    if kept == 0 {
        return Rounded::Zero;
    }
    if 128 - kept.leading_zeros() as i32 + q > emax + 1 {
        return Rounded::Inf;
    }
    Rounded::Fin(kept as u64, q)
}

/// Rounds to the 80-bit format
fn round80(mant: u128, exp: i32, sticky: bool) -> Rounded {
    round(mant, exp, sticky, 64, -16382, 16383)
}

impl LongDouble {
    pub const ZERO: LongDouble = LongDouble([0; 16]);

    /// The default NaN an invalid operation produces
    const INDEFINITE: (bool, u64) = (true, 0xc000_0000_0000_0000);

    fn make(sign: bool, ex: u16, mant: u64) -> LongDouble {
        let mut b = [0u8; 16];
        b[..8].copy_from_slice(&mant.to_le_bytes());
        b[8..10].copy_from_slice(&((sign as u16) << 15 | ex).to_le_bytes());
        LongDouble(b)
    }

    fn nan(n: (bool, u64)) -> LongDouble {
        Self::make(n.0, 0x7fff, n.1 | 1 << 62)
    }

    fn pack(sign: bool, r: Rounded) -> LongDouble {
        match r {
            Rounded::Zero => Self::make(sign, 0, 0),
            Rounded::Inf => Self::make(sign, 0x7fff, 1 << 63),
            // a denormal has no integer bit and exponent field 0
            Rounded::Fin(k, q) => Self::make(sign, if k >> 63 == 0 { 0 } else { (q + 63 + 16383) as u16 }, k),
        }
    }

    fn unpack(self) -> Class {
        let mant = u64::from_le_bytes(self.0[..8].try_into().unwrap());
        let se = u16::from_le_bytes([self.0[8], self.0[9]]);
        let (sign, ex) = (se >> 15 != 0, (se & 0x7fff) as i32);
        if ex == 0x7fff {
            if mant << 1 == 0 {
                Class::Inf(sign)
            } else {
                Class::Nan(sign, mant)
            }
        } else if mant == 0 {
            Class::Zero(sign)
        } else {
            Class::Fin(sign, mant, ex.max(1) - 16383 - 63)
        }
    }

    /// (long double) of an `unsigned long`: exact, as gcc's conversion is.
    pub fn from_u64(v: u64) -> LongDouble {
        if v == 0 {
            return Self::ZERO;
        }
        Self::pack(false, round80(v as u128, 0, false))
    }

    /// (long double) of a signed long (or int, widened first)
    pub fn from_i64(v: i64) -> LongDouble {
        if v == 0 {
            return Self::ZERO;
        }
        Self::pack(v < 0, round80(v.unsigned_abs() as u128, 0, false))
    }

    /// (long double) of a double: exact
    pub fn from_f64(v: f64) -> LongDouble {
        let bits = v.to_bits();
        let (sign, ex, frac) = (bits >> 63 != 0, (bits >> 52 & 0x7ff) as i32, bits & ((1 << 52) - 1));
        match ex {
            0x7ff if frac == 0 => Self::make(sign, 0x7fff, 1 << 63),
            // a signalling NaN is quieted by the load
            0x7ff => Self::make(sign, 0x7fff, 1 << 63 | 1 << 62 | frac << 11),
            0 if frac == 0 => Self::make(sign, 0, 0),
            _ => {
                let (m, e) = if ex == 0 { (frac, -1074) } else { (frac | 1 << 52, ex - 1075) };
                Self::pack(sign, round80(m as u128, e, false))
            }
        }
    }

    /// (float) of a long double: one rounding, as the C's store does
    pub fn to_f32(self) -> f32 {
        let (sign, bits) = self.to_narrow(24, -126, 127, 8);
        f32::from_bits((sign as u32) << 31 | bits as u32)
    }

    /// (double) of a long double
    pub fn to_f64(self) -> f64 {
        let (sign, bits) = self.to_narrow(53, -1022, 1023, 11);
        f64::from_bits((sign as u64) << 63 | bits)
    }

    /// The sign and the other bits of the IEEE format of `p` bits (with its
    /// integer bit) and `ebits` exponent bits
    fn to_narrow(self, p: i32, emin: i32, emax: i32, ebits: u32) -> (bool, u64) {
        let fbits = p as u32 - 1;
        let inf = ((1u64 << ebits) - 1) << fbits;
        match self.unpack() {
            // the payload's top bits, quieted
            Class::Nan(s, m) => (s, inf | 1 << (fbits - 1) | (m << 1 >> (64 - fbits))),
            Class::Inf(s) => (s, inf),
            Class::Zero(s) => (s, 0),
            Class::Fin(s, m, e) => (
                s,
                match round(m as u128, e, false, p, emin, emax) {
                    Rounded::Zero => 0,
                    Rounded::Inf => inf,
                    Rounded::Fin(k, q) => {
                        if k >> fbits == 0 {
                            k
                        } else {
                            ((q + fbits as i32 + emax) as u64) << fbits | (k & ((1 << fbits) - 1))
                        }
                    }
                },
            ),
        }
    }

    /// (long) of a long double, truncating; out of range gives LONG_MIN,
    /// as the x87 conversion does.
    pub fn to_i64(self) -> i64 {
        match self.unpack() {
            Class::Zero(_) => 0,
            Class::Fin(s, m, e) => {
                let mag: u128 = if e >= 0 {
                    if e > 64 {
                        return i64::MIN;
                    }
                    (m as u128) << e
                } else if e <= -64 {
                    0
                } else {
                    (m >> -e) as u128
                };
                if s && mag <= 1 << 63 {
                    (mag as u64).wrapping_neg() as i64
                } else if !s && mag < 1 << 63 {
                    mag as i64
                } else {
                    i64::MIN
                }
            }
            _ => i64::MIN,
        }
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

    /// The NaN a NaN operand gives: the larger significand, quieted
    /// (equal significands: the positive one)
    fn nan_of(a: Class, b: Class) -> Option<LongDouble> {
        match (a, b) {
            (Class::Nan(sa, ma), Class::Nan(sb, mb)) => Some(Self::nan(if ma > mb || (ma == mb && (!sa || sb)) { (sa, ma) } else { (sb, mb) })),
            (Class::Nan(s, m), _) | (_, Class::Nan(s, m)) => Some(Self::nan((s, m))),
            _ => None,
        }
    }

    /// self + b
    pub fn add(self, b: LongDouble) -> LongDouble {
        let (x, y) = (self.unpack(), b.unpack());
        if let Some(n) = Self::nan_of(x, y) {
            return n;
        }
        match (x, y) {
            (Class::Inf(s), Class::Inf(t)) if s != t => Self::nan(Self::INDEFINITE),
            (Class::Inf(s), _) | (_, Class::Inf(s)) => Self::make(s, 0x7fff, 1 << 63),
            (Class::Zero(s), Class::Zero(t)) => Self::make(s && t, 0, 0),
            (Class::Zero(_), Class::Fin(s, m, e)) | (Class::Fin(s, m, e), Class::Zero(_)) => {
                Self::pack(s, round80(m as u128, e, false))
            }
            (Class::Fin(sa, ma, ea), Class::Fin(sb, mb, eb)) => {
                // 62 bits of headroom below and 1 above; what shifts out
                // below is kept as a sticky bit
                let e = ea.max(eb);
                let align = |m: u64, ei: i32| -> u128 {
                    let v = (m as u128) << 62;
                    let d = (e - ei) as u32;
                    if d >= 128 {
                        1
                    } else {
                        v >> d | (v & ((1u128 << d) - 1) != 0) as u128
                    }
                };
                let (x, y) = (align(ma, ea), align(mb, eb));
                let (sign, mag) = if sa == sb {
                    (sa, x + y)
                } else if x >= y {
                    (sa, x - y)
                } else {
                    (sb, y - x)
                };
                if mag == 0 {
                    return Self::ZERO;
                }
                Self::pack(sign, round80(mag, e - 62, false))
            }
            _ => unreachable!(),
        }
    }

    /// self - b
    pub fn sub(self, b: LongDouble) -> LongDouble {
        let mut n = b;
        if !matches!(b.unpack(), Class::Nan(..)) {
            n.0[9] ^= 0x80;
        }
        self.add(n)
    }

    /// self * b
    pub fn mul(self, b: LongDouble) -> LongDouble {
        let (x, y) = (self.unpack(), b.unpack());
        if let Some(n) = Self::nan_of(x, y) {
            return n;
        }
        let sign = |c: Class| match c {
            Class::Inf(s) | Class::Zero(s) | Class::Fin(s, ..) => s,
            Class::Nan(s, _) => s,
        };
        let s = sign(x) != sign(y);
        match (x, y) {
            (Class::Inf(_), Class::Zero(_)) | (Class::Zero(_), Class::Inf(_)) => Self::nan(Self::INDEFINITE),
            (Class::Inf(_), _) | (_, Class::Inf(_)) => Self::make(s, 0x7fff, 1 << 63),
            (Class::Zero(_), _) | (_, Class::Zero(_)) => Self::make(s, 0, 0),
            (Class::Fin(_, ma, ea), Class::Fin(_, mb, eb)) => Self::pack(s, round80(ma as u128 * mb as u128, ea + eb, false)),
            _ => unreachable!(),
        }
    }

    /// self / b
    pub fn div(self, b: LongDouble) -> LongDouble {
        let (x, y) = (self.unpack(), b.unpack());
        if let Some(n) = Self::nan_of(x, y) {
            return n;
        }
        let sign = |c: Class| match c {
            Class::Inf(s) | Class::Zero(s) | Class::Fin(s, ..) => s,
            Class::Nan(s, _) => s,
        };
        let s = sign(x) != sign(y);
        match (x, y) {
            (Class::Inf(_), Class::Inf(_)) | (Class::Zero(_), Class::Zero(_)) => Self::nan(Self::INDEFINITE),
            (Class::Inf(_), _) | (_, Class::Zero(_)) => Self::make(s, 0x7fff, 1 << 63),
            (Class::Zero(_), _) | (_, Class::Inf(_)) => Self::make(s, 0, 0),
            (Class::Fin(_, ma, ea), Class::Fin(_, mb, eb)) => {
                // normalise both, then 128 bits of quotient by two 64-bit
                // long divisions: ma/mb * 2^127
                let (la, lb) = (ma.leading_zeros(), mb.leading_zeros());
                let (ma, mb) = ((ma << la) as u128, (mb << lb) as u128);
                let (ea, eb) = (ea - la as i32, eb - lb as i32);
                let n = ma << 63;
                let (q1, r1) = (n / mb, n % mb);
                let (q2, r2) = ((r1 << 64) / mb, (r1 << 64) % mb);
                Self::pack(s, round80(q1 << 64 | q2, ea - eb - 127, r2 != 0))
            }
            _ => unreachable!(),
        }
    }

    fn compare(self, b: LongDouble) -> Option<Ordering> {
        // (sign: -1, 0, 1; exponent of the leading bit; normalised significand)
        let key = |c: Class| match c {
            Class::Nan(..) => None,
            Class::Zero(_) => Some((0, 0, 0)),
            Class::Inf(s) => Some((if s { -1 } else { 1 }, i32::MAX, 0)),
            Class::Fin(s, m, e) => {
                let l = m.leading_zeros();
                Some((if s { -1 } else { 1 }, e + 63 - l as i32, m << l))
            }
        };
        let (x, y) = (key(self.unpack())?, key(b.unpack())?);
        Some(match x.0.cmp(&y.0) {
            Ordering::Equal if x.0 < 0 => (y.1, y.2).cmp(&(x.1, x.2)),
            Ordering::Equal => (x.1, x.2).cmp(&(y.1, y.2)),
            o => o,
        })
    }

    /// self >= b (false if either is a NaN)
    pub fn ge(self, b: LongDouble) -> bool {
        matches!(self.compare(b), Some(Ordering::Greater | Ordering::Equal))
    }

    pub fn is_nan(self) -> bool {
        matches!(self.unpack(), Class::Nan(..))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert!(same(a.add(b), xa.add(xb)), "add {} got {:02x?} want {:02x?}", ctx(), &a.add(b).0[..10], &xa.add(xb).0[..10]);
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
}
