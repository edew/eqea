//! bg_lib.c's rand() and srand(), the ones 1.32's cgame.qvm links (the QVM
//! has no libc: code/cgame/cgame.q3asm links bg_lib, whose LCG keeps its
//! seed in the module's own data). A native build of id's C would call
//! libc's rand() instead, whose sequence differs and is shared with the
//! engine, so every particle, spark, gib and smoke puff lands elsewhere
//! and four.dm_68 draws differently from the QVM. The module emulates
//! 1.32's QVM: this LCG, its seed private to the module, starting at 0 as
//! the QVM's data does when the engine loads it (CG_Init resets it, as a
//! native module may stay loaded across a VM restart).
//!
//! Also the rest of what the QVM computes in its own float arithmetic:
//! crandom(), bg_lib.c's tan() and atof(), and acos() (a trap).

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

/// `crandom()` as the QVM computes it: in float, lcc's double being a float
/// (q_shared.h's macro, `2.0 * (random() - 0.5)`, is a double natively).
/// Shadows q_shared_h's for the module.
pub unsafe fn crandom() -> f32 {
    2.0 * (random() - 0.5)
}

/// bg_lib.c's `tan()`, the QVM having no trap for it: the sin and cos traps,
/// each narrowed to float, divided in float
pub fn tan(x: f32) -> f32 {
    sin(x) / cos(x)
}

/// `acos()`: cg_syscalls.asm maps it to the engine's CG_ACOS trap, Q_acos
pub fn acos(x: f32) -> f32 {
    Q_acos(x)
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
