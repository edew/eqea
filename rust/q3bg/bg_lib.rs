//! bg_lib.c as 1.32's QVMs link it (code/game/bg_lib.c: the QVMs have no
//! libc), the parts the modules compute with: rand() and srand(), tan(),
//! atof(), atoi() and sscanf(). The modules that include this file emulate
//! their QVMs and take these names over libc's.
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

/// the LCG's seed: a Global of its own, as q3bg's code calls rand() too,
/// without a Cx
static randSeed: q3shared::global::Global<c_int> = q3shared::global::Global::new(0);

/// `srand`: bg_lib.c's, not libc's
pub unsafe fn srand(seed: c_uint) {
    *randSeed.get() = seed as c_int;
}

/// `rand`: bg_lib.c's LCG (69069 * seed + 1, int arithmetic, wrapping as
/// the QVM's 32-bit multiply does), low 15 bits
pub unsafe fn rand() -> c_int {
    let r = randSeed.get();
    *r = 69069_i32.wrapping_mul(*r).wrapping_add(1);
    *r & 0x7fff
}

/// bg_lib.c's `tan()`, the QVM having no trap for it: the sin and cos traps,
/// each narrowed to float, divided in float
pub fn tan(x: f32) -> f32 {
    sin(x) / cos(x)
}

/// bg_lib.c's `atof()`, the one the QVM links: digits accumulated in float,
/// each decimal place a running `fraction *= 0.1`, no exponent. A decimal
/// lands on a different float than libc's correctly rounded strtod now and
/// then (`0.9`, `0.12`). Shadows libc's for the module.
pub unsafe fn atof(mut s: *const c_char) -> f32 {
    // skip whitespace (and, char being signed, every byte above 127)
    while *s <= b' ' as c_char {
        if *s == 0 {
            return 0.0;
        }
        s = s.add(1);
    }
    let sign: f32 = match *s as u8 {
        b'+' => {
            s = s.add(1);
            1.0
        }
        b'-' => {
            s = s.add(1);
            -1.0
        }
        _ => 1.0,
    };
    let mut value: f32 = 0.0;
    let mut c = *s as c_int;
    if c != b'.' as c_int {
        loop {
            c = *s as c_int;
            s = s.add(1);
            if c < b'0' as c_int || c > b'9' as c_int {
                break;
            }
            value = value * 10.0 + (c - b'0' as c_int) as f32;
        }
    } else {
        s = s.add(1);
    }
    if c == b'.' as c_int {
        let mut fraction: f32 = 0.1;
        loop {
            c = *s as c_int;
            s = s.add(1);
            if c < b'0' as c_int || c > b'9' as c_int {
                break;
            }
            value += (c - b'0' as c_int) as f32 * fraction;
            fraction *= 0.1;
        }
    }
    value * sign
}

/// The next character of a string bg_lib.c's _atof() and _atoi() read:
/// `*string++`, except that the terminating NUL is not stepped over. The
/// C steps over it, and a format with more conversions than the string
/// has numbers then reads past the string's end in the QVM's memory; here
/// those conversions read the NUL again and give 0.
unsafe fn next_char(s: &mut *const c_char) -> c_int {
    let c = **s as c_int;
    if c != 0 {
        *s = s.add(1);
    }
    c
}

/// bg_lib.c's `_atof()`: atof() on `*s`, leaving `*s` after the character
/// that ended the number. A number that starts with `.` reads as 0, the
/// `.` left unread (the C's `c` starts as '0', so the fraction is skipped).
unsafe fn _atof(s: &mut *const c_char) -> f32 {
    while **s <= b' ' as c_char {
        if **s == 0 {
            return 0.0;
        }
        *s = s.add(1);
    }
    let sign: f32 = match **s as u8 {
        b'+' => {
            *s = s.add(1);
            1.0
        }
        b'-' => {
            *s = s.add(1);
            -1.0
        }
        _ => 1.0,
    };
    let mut value: f32 = 0.0;
    let mut c = b'0' as c_int;
    if **s != b'.' as c_char {
        loop {
            c = next_char(s);
            if c < b'0' as c_int || c > b'9' as c_int {
                break;
            }
            value = value * 10.0 + (c - b'0' as c_int) as f32;
        }
    }
    if c == b'.' as c_int {
        let mut fraction: f32 = 0.1;
        loop {
            c = next_char(s);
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
unsafe fn _atoi(s: &mut *const c_char) -> c_int {
    while **s <= b' ' as c_char {
        if **s == 0 {
            return 0;
        }
        *s = s.add(1);
    }
    let sign: c_int = match **s as u8 {
        b'+' => {
            *s = s.add(1);
            1
        }
        b'-' => {
            *s = s.add(1);
            -1
        }
        _ => 1,
    };
    let mut value: c_int = 0;
    loop {
        let c = next_char(s);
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
pub unsafe fn atoi(mut s: *const c_char) -> c_int {
    _atoi(&mut s)
}

/// bg_lib.c's `sscanf()`, which the game QVM links: each `%i`, `%d` or
/// `%u` in `fmt` is _atoi()'s, each `%f` _atof()'s (a float), stored
/// through the next of `args`; every other character of `fmt` is
/// skipped, and so is every other conversion, its argument too. It
/// returns 0, whatever it read, as the C does.
pub unsafe fn sscanf(mut buffer: *const c_char, mut fmt: *const c_char, args: &[*mut c_void]) -> c_int {
    let mut args = args.iter();
    while *fmt != 0 {
        if *fmt != b'%' as c_char {
            fmt = fmt.add(1);
            continue;
        }
        let cmd = *fmt.add(1) as u8;
        fmt = fmt.add(2);
        let arg = *args.next().expect("sscanf: fewer arguments than conversions");
        match cmd {
            b'i' | b'd' | b'u' => *(arg as *mut c_int) = _atoi(&mut buffer),
            b'f' => *(arg as *mut f32) = _atof(&mut buffer),
            _ => {}
        }
    }
    0
}
