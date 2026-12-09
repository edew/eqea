//! The compressor of the Independent JPEG Group's JPEG library, release
//! 6, as Quake III Arena builds it (code/jpeg-6), ported from C file by
//! file: what tr_image.c's SaveJPG (screenshots) calls, with the C's names
//! and struct layouts (`jpeglib`), so the renderer's SaveJPG (with its own
//! jpeg_start_compress and jpeg_write_scanlines) calls it as the C does.
//! The functions keep the C ABI (the tests hand them to a C driver) but
//! are reached by Rust path. JPEGs are decoded by the q3jpeg-dec crate.
//!
//! Only what SaveJPG reaches is here: RGBX input converted to YCbCr,
//! 2x2/1x1/1x1 sampling, the float DCT, one sequential scan with the
//! standard Huffman tables, written to the caller's destination manager.
//! The library's other features (other colour spaces and sampling
//! factors, input smoothing, optimized and progressive Huffman coding,
//! multi-scan scripts, virtual arrays, transcoding, the stdio destination,
//! jpeg_write_marker and jpeg_write_tables) end in JERR_NOT_COMPILED or are
//! gone, as features jmorecfg.h leaves out are in the C. Memory comes from
//! the renderer's `ri.Malloc`/`ri.Free` (jmemnobs.c) and errors end in
//! `ri.Error(ERR_FATAL, ..)` (jerror.c), so the library needs the `ri` the
//! renderer defines.
//!
//! This software is based in part on the work of the Independent JPEG
//! Group: see README.IJG for the IJG's copyright and conditions, which this
//! port keeps. The port is part of the GPL Quake III Arena source port: GNU
//! General Public License, version 2 or later.
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types, static_mut_refs)]
#![allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
// The port keeps the C's shape line by line: index loops, late
// initialisation, nested ifs, pointer walks, casts that are no-ops here.
#![allow(
    clippy::needless_range_loop,
    clippy::needless_late_init,
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::unnecessary_cast,
    clippy::identity_op,
    clippy::erasing_op,
    clippy::assign_op_pattern,
    clippy::manual_range_contains,
    clippy::precedence,
    clippy::neg_multiply,
    clippy::if_same_then_else,
    unused_assignments,
    unused_mut,
    unused_variables,
    unused_parens
)]

use std::ffi::{c_int, c_long, c_void};

pub mod jpeglib;

use jpeglib::*;

// ---------------------------------------------------------------------------
// The renderer's imports (code/renderer/tr_public.h): jerror.c and
// jmemnobs.c call ri.Error, ri.Printf, ri.Malloc and ri.Free.

pub use q3types::refimport_t;

extern "C" {
    /// the renderer's (tr_main.c's), reached by name: the renderer calls
    /// this crate, so this is the one reference back up (the tests' support
    /// defines one)
    pub static mut ri: refimport_t;
}

/// q_shared.h's errorParm_t and printParm_t values the library uses, as
/// the ints ri.Error and ri.Printf take
pub const ERR_FATAL: c_int = q3types::ERR_FATAL as c_int;
pub const PRINT_ALL: c_int = q3types::PRINT_ALL as c_int;

// ---------------------------------------------------------------------------
// jerror.h's macros. The error_exit and emit_message methods are called
// through the error manager as the C calls them; if an application's
// error_exit returned, the code after an ERREXIT would run on, as in the C
// (the standard one, jerror.c's, never returns).

#[macro_export]
macro_rules! ERREXIT {
    ($cinfo:expr, $code:expr) => {{
        let cinfo_ = $cinfo as $crate::jpeglib::j_common_ptr;
        (*(*cinfo_).err).msg_code = $code as ::std::ffi::c_int;
        ((*(*cinfo_).err).error_exit.unwrap())(cinfo_);
    }};
}

#[macro_export]
macro_rules! ERREXIT1 {
    ($cinfo:expr, $code:expr, $p1:expr) => {{
        let cinfo_ = $cinfo as $crate::jpeglib::j_common_ptr;
        (*(*cinfo_).err).msg_code = $code as ::std::ffi::c_int;
        (*(*cinfo_).err).msg_parm.i[0] = $p1 as ::std::ffi::c_int;
        ((*(*cinfo_).err).error_exit.unwrap())(cinfo_);
    }};
}

#[macro_export]
macro_rules! ERREXIT2 {
    ($cinfo:expr, $code:expr, $p1:expr, $p2:expr) => {{
        let cinfo_ = $cinfo as $crate::jpeglib::j_common_ptr;
        (*(*cinfo_).err).msg_code = $code as ::std::ffi::c_int;
        (*(*cinfo_).err).msg_parm.i[0] = $p1 as ::std::ffi::c_int;
        (*(*cinfo_).err).msg_parm.i[1] = $p2 as ::std::ffi::c_int;
        ((*(*cinfo_).err).error_exit.unwrap())(cinfo_);
    }};
}

#[macro_export]
macro_rules! TRACEMS {
    ($cinfo:expr, $lvl:expr, $code:expr) => {{
        let cinfo_ = $cinfo as $crate::jpeglib::j_common_ptr;
        (*(*cinfo_).err).msg_code = $code as ::std::ffi::c_int;
        ((*(*cinfo_).err).emit_message.unwrap())(cinfo_, $lvl);
    }};
}

// ---------------------------------------------------------------------------
// jinclude.h, jmorecfg.h, jpegint.h and jdct.h helpers

/// MEMZERO
#[inline]
pub unsafe fn MEMZERO(target: *mut c_void, size: usize) {
    std::ptr::write_bytes(target as *mut u8, 0, size);
}

/// MEMCOPY (memmove: the C's memcpy calls never overlap)
#[inline]
pub unsafe fn MEMCOPY(dest: *mut c_void, src: *const c_void, size: usize) {
    std::ptr::copy(src as *const u8, dest as *mut u8, size);
}

/// SIZEOF
#[inline]
pub const fn SIZEOF<T>() -> usize {
    std::mem::size_of::<T>()
}

/// GETJSAMPLE: JSAMPLE is unsigned char
#[inline(always)]
pub fn GETJSAMPLE(v: JSAMPLE) -> c_int {
    v as c_int
}

/// jpegint.h's RIGHT_SHIFT: an arithmetic shift (RIGHT_SHIFT_IS_UNSIGNED is
/// not defined)
#[inline(always)]
pub fn RIGHT_SHIFT(x: INT32, shft: c_int) -> INT32 {
    x >> shft
}

/// jpegint.h's MAX and MIN
#[inline(always)]
pub fn MAX<T: PartialOrd>(a: T, b: T) -> T {
    if a > b {
        a
    } else {
        b
    }
}
#[inline(always)]
pub fn MIN<T: PartialOrd>(a: T, b: T) -> T {
    if a < b {
        a
    } else {
        b
    }
}

/// (int)f as x86 does it (cvttss2si): NaN and out-of-range give INT_MIN
#[inline(always)]
pub fn c_ftoi(f: f32) -> c_int {
    if f.is_nan() || f >= 2_147_483_648.0 || f < -2_147_483_648.0 {
        c_int::MIN
    } else {
        f as c_int
    }
}

/// (long)d as x86-64 does it
#[inline(always)]
pub fn c_dtol(d: f64) -> c_long {
    // 2^63, exactly
    const LIMIT: f64 = (1u64 << 63) as f64;
    if d.is_nan() || d >= LIMIT || d < -LIMIT {
        c_long::MIN
    } else {
        d as c_long
    }
}

// ---------------------------------------------------------------------------
// The modules, one per C file

// common
mod jcomapi;
mod jerror;
mod jmemmgr;
mod jmemnobs;
mod jutils;

// compression
mod jcapimin;
mod jccoefct;
mod jccolor;
mod jcdctmgr;
mod jchuff;
mod jcinit;
mod jcmainct;
mod jcmarker;
mod jcmaster;
mod jcparam;
mod jcprepct;
mod jcsample;
mod jfdctflt;

/// What tr_image.c's SaveJPG calls (with its own jpeg_start_compress and
/// jpeg_write_scanlines)
pub use jcapimin::{jpeg_create_compress, jpeg_destroy_compress, jpeg_finish_compress, jpeg_suppress_tables};
pub use jcinit::jinit_compress_master;
pub use jcparam::{jpeg_set_defaults, jpeg_set_quality};
pub use jerror::jpeg_std_error;
