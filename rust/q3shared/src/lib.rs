//! q_shared.c and q_math.c, the stateless support routines that the engine
//! and every game module link, plus what all the ports need to stand in for
//! C: variadic entry points (`variadic`), C's float-to-int conversion and
//! libc's string calls.
//!
//! One copy for the engine and the game modules linked into it. A function
//! or global keeps its C name (`#[no_mangle]`) only where C calls it by
//! name: the C oracles (rust/q3ref*) the tests link; everything else is
//! reached by Rust path.
//!
//! Part of the GPL Quake III Arena source port: GNU General Public License,
//! version 2 or later. The C it replaces is Copyright (C) 1999-2005 Id
//! Software, Inc.
#![allow(non_snake_case, non_upper_case_globals, clippy::missing_safety_doc)]

pub mod libc;
pub mod q_math;
pub mod q_shared;
pub mod variadic;

pub use variadic::VaList;

/// A C string literal.
#[macro_export]
macro_rules! c {
    ($s:literal) => {
        concat!($s, "\0").as_ptr() as *const std::ffi::c_char
    };
}

/// (int)f as x86 does it: NaN and out-of-range values give INT_MIN.
#[inline]
pub fn c_ftoi(f: f32) -> i32 {
    if f.is_nan() || f >= 2_147_483_648.0 || f < -2_147_483_648.0 {
        i32::MIN
    } else {
        f as i32
    }
}

/// The system call dispatchers' FloatAsInt (cl_cgame.c, cl_ui.c,
/// sv_game.c): `*(float *)&temp = f`, a float returned to a module as its
/// bits in an int.
#[inline]
pub fn FloatAsInt(f: f32) -> i32 {
    f.to_bits() as i32
}

/// (int)d as x86 does it: NaN and out-of-range values give INT_MIN.
#[inline]
pub fn c_dtoi(d: f64) -> i32 {
    if d.is_nan() || d >= 2_147_483_648.0 || d <= -2_147_483_649.0 {
        i32::MIN
    } else {
        d as i32
    }
}
