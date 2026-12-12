//! bg_lib.c as 1.32's QVMs link it (code/game/bg_lib.c: the QVMs have no
//! libc), the parts the modules compute with: rand() and srand(), tan(),
//! atof(), atoi() and sscanf(). The modules emulate their QVMs and take
//! these names over libc's.
//!
//! rand() is bg_lib.c's LCG, its seed private to the module, starting at 0
//! as the QVM's data does when the engine loads it (CG_Init and UI_Init
//! reset it, as a native module may stay loaded across a VM restart;
//! G_InitGame seeds it as the C does). A native build of id's C would call
//! libc's rand() instead, whose sequence differs and is shared with the
//! engine (and its botlib): every particle, spark, gib and smoke puff would
//! land elsewhere and four.dm_68 would draw differently from the QVM, and
//! bots would choose differently.
//!
//! q3lcc's double is a float, so tan() and atof() are float functions where
//! libc's are double ones, and sscanf() reads its floats as atof() does.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use std::sync::atomic::{AtomicI32, Ordering};

/// bg_lib.c's LCG, the seed of one module. Each module (qagame, cgame, ui)
/// has its own, as each has its own data in the QVM: the module declares
/// it with [`module_rand!`], which also defines the module's `rand()`,
/// `srand()`, `random()` and `crandom()`.
pub struct Lcg(&'static std::thread::LocalKey<std::cell::Cell<i32>>);

impl Lcg {
    #[doc(hidden)]
    pub const fn new(seed: &'static std::thread::LocalKey<std::cell::Cell<i32>>) -> Lcg {
        Lcg(seed)
    }

    /// `srand`: bg_lib.c's, not libc's
    pub fn srand(&self, seed: c_uint) {
        self.0.set(seed as c_int);
    }

    /// `rand`: bg_lib.c's LCG (69069 * seed + 1, int arithmetic, wrapping
    /// as the QVM's 32-bit multiply does), low 15 bits
    pub fn rand(&self) -> c_int {
        let r = 69069_i32.wrapping_mul(self.0.get()).wrapping_add(1);
        self.0.set(r);
        r & 0x7fff
    }
}

/// Defines the module's `rand()`, `srand()`, `random()` and `crandom()`
/// over a seed of its own (a static in the invoking module, per thread). They take
/// libc's names over for the module.
#[macro_export]
macro_rules! module_rand {
    () => {
        static RAND_SEED: $crate::bg_lib::Lcg = {
            ::std::thread_local! {
                static SEED: ::core::cell::Cell<i32> = const { ::core::cell::Cell::new(0) };
            }
            $crate::bg_lib::Lcg::new(&SEED)
        };

        /// `srand`: bg_lib.c's, not libc's
        pub fn srand(seed: ::std::ffi::c_uint) {
            RAND_SEED.srand(seed)
        }

        /// `rand`: bg_lib.c's, not libc's
        pub fn rand() -> ::std::ffi::c_int {
            RAND_SEED.rand()
        }

        /// `random()`: rand() & 0x7fff over 0x7fff, in float
        #[inline]
        pub fn random() -> f32 {
            (rand() & 0x7fff) as f32 / (0x7fff as f32)
        }

        /// `crandom()`: `2.0 * (random() - 0.5)`, in float as the QVMs
        /// compute it (q3lcc's double is a float; the native C's is a double)
        #[inline]
        pub fn crandom() -> f32 {
            2.0 * (random() - 0.5)
        }
    };
}

/// bg_lib.c's `tan()`, the QVM having no trap for it: the sin and cos traps,
/// each narrowed to float, divided in float
pub fn tan(x: f32) -> f32 {
    sin(x) / cos(x)
}

/// The character a string cursor is at, as C's signed `char` reads it; the
/// NUL where the string ends.
fn peek(s: &[u8]) -> c_int {
    s.first().map_or(0, |&b| b as c_char as c_int)
}

/// `*s++`, a cursor at the end staying there
fn bump(s: &mut &[u8]) -> c_int {
    let c = peek(s);
    if !s.is_empty() {
        *s = &s[1..];
    }
    c
}

/// skip whitespace (and, char being signed, every byte above 127); false at
/// the string's end
fn skip_space(s: &mut &[u8]) -> bool {
    while peek(s) <= b' ' as c_int {
        if s.is_empty() {
            return false;
        }
        *s = &s[1..];
    }
    true
}

/// the optional sign of a number
fn read_sign(s: &mut &[u8]) -> c_int {
    match peek(s) as u8 {
        b'+' => {
            *s = &s[1..];
            1
        }
        b'-' => {
            *s = &s[1..];
            -1
        }
        _ => 1,
    }
}

/// bg_lib.c's `atof()`, the one the QVM links: digits accumulated in float,
/// each decimal place a running `fraction *= 0.1`, no exponent. A decimal
/// lands on a different float than libc's correctly rounded strtod now and
/// then (`0.9`, `0.12`). Shadows libc's for the module.
pub fn atof(s: &CStr) -> f32 {
    let mut s = s.to_bytes();
    if !skip_space(&mut s) {
        return 0.0;
    }
    let sign: f32 = read_sign(&mut s) as f32;
    let mut value: f32 = 0.0;
    let mut c = peek(s);
    if c != b'.' as c_int {
        loop {
            c = bump(&mut s);
            if c < b'0' as c_int || c > b'9' as c_int {
                break;
            }
            value = value * 10.0 + (c - b'0' as c_int) as f32;
        }
    } else {
        bump(&mut s);
    }
    if c == b'.' as c_int {
        let mut fraction: f32 = 0.1;
        loop {
            c = bump(&mut s);
            if c < b'0' as c_int || c > b'9' as c_int {
                break;
            }
            value += (c - b'0' as c_int) as f32 * fraction;
            fraction *= 0.1;
        }
    }
    value * sign
}

/// bg_lib.c's `_atof()`: atof() on `*s`, leaving `*s` after the character
/// that ended the number. A number that starts with `.` reads as 0, the
/// `.` left unread (the C's `c` starts as '0', so the fraction is skipped).
/// The terminating NUL is not stepped over (the C steps over it, and a
/// format with more conversions than the string has numbers then reads past
/// the string's end in the QVM's memory; here those conversions read the NUL
/// again and give 0).
fn _atof(s: &mut &[u8]) -> f32 {
    if !skip_space(s) {
        return 0.0;
    }
    let sign: f32 = read_sign(s) as f32;
    let mut value: f32 = 0.0;
    let mut c = b'0' as c_int;
    if peek(s) != b'.' as c_int {
        loop {
            c = bump(s);
            if c < b'0' as c_int || c > b'9' as c_int {
                break;
            }
            value = value * 10.0 + (c - b'0' as c_int) as f32;
        }
    }
    if c == b'.' as c_int {
        let mut fraction: f32 = 0.1;
        loop {
            c = bump(s);
            if c < b'0' as c_int || c > b'9' as c_int {
                break;
            }
            value += (c - b'0' as c_int) as f32 * fraction;
            fraction *= 0.1;
        }
    }
    value * sign
}

/// bg_lib.c's `_atoi()`: digits after optional whitespace and sign, in
/// wrapping int arithmetic, leaving `*s` after the character that ended
/// them
fn _atoi(s: &mut &[u8]) -> c_int {
    if !skip_space(s) {
        return 0;
    }
    let sign: c_int = read_sign(s);
    let mut value: c_int = 0;
    loop {
        let c = bump(s);
        if c < b'0' as c_int || c > b'9' as c_int {
            break;
        }
        value = value.wrapping_mul(10).wrapping_add(c - b'0' as c_int);
    }
    value.wrapping_mul(sign)
}

/// bg_lib.c's `atoi()`, the one the QVMs link: _atoi() without the string
/// left behind. It skips every byte up to ' ' (and, char being signed,
/// every byte above 127) where libc's skips isspace(), and its digits wrap
/// in int arithmetic where libc's strtol saturates. Shadows libc's for the
/// module.
pub fn atoi(s: &CStr) -> c_int {
    _atoi(&mut s.to_bytes())
}

/// What a `%i`/`%d`/`%u` or `%f` of bg_lib.c's `sscanf()` stores through
pub enum ScanArg<'a> {
    Int(&'a mut c_int),
    Float(&'a mut f32),
}

/// bg_lib.c's `sscanf()`, which the game QVM links: each `%i`, `%d` or
/// `%u` in `fmt` is _atoi()'s, each `%f` _atof()'s (a float), stored
/// through the next of `args`; every other character of `fmt` is
/// skipped, and so is every other conversion, its argument too. It
/// returns 0, whatever it read, as the C does.
pub fn sscanf(buffer: &CStr, fmt: &CStr, args: &mut [ScanArg]) -> c_int {
    let mut buffer = buffer.to_bytes();
    let mut args = args.iter_mut();
    let mut fmt = fmt.to_bytes();
    while !fmt.is_empty() {
        if fmt[0] != b'%' {
            fmt = &fmt[1..];
            continue;
        }
        let cmd = fmt.get(1).copied().unwrap_or(0);
        fmt = fmt.get(2..).unwrap_or(&[]);
        let arg = args.next().expect("sscanf: fewer arguments than conversions");
        match (cmd, arg) {
            (b'i' | b'd' | b'u', ScanArg::Int(p)) => **p = _atoi(&mut buffer),
            (b'f', ScanArg::Float(p)) => **p = _atof(&mut buffer),
            _ => {}
        }
    }
    0
}
