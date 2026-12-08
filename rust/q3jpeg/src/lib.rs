//! The Independent JPEG Group's JPEG library, release 6, as Quake III Arena
//! builds it (code/jpeg-6: the 36 files of CMakeLists.txt's JPEG set),
//! ported from C file by file. Each module replaces one C file and exports
//! the same functions under the same names with the same struct layouts
//! (`jpeglib`), so tr_image.c (LoadJPG, SaveJPG and its own
//! jpeg_start_compress and jpeg_write_scanlines) links against it unchanged.
//!
//! The configuration is the tree's (jconfig.h, jmorecfg.h): 8-bit samples,
//! RGB_PIXELSIZE 4 (RGBX output), the float DCT only (JDCT_DEFAULT and
//! JDCT_FASTEST are JDCT_FLOAT), no multi-scan or progressive decoding, no
//! colour quantization, no IDCT scaling or merged upsampling; the encoder
//! has multi-scan, progressive, entropy optimisation and input smoothing.
//! Memory comes from the renderer's `ri.Malloc`/`ri.Free` (jmemnobs.c) and
//! errors end in `ri.Error(ERR_FATAL, ..)` (jerror.c), so the library needs
//! the `ri` the renderer defines.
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

use std::ffi::{c_char, c_int, c_long, c_void};

pub mod jpeglib;

use jpeglib::*;

// ---------------------------------------------------------------------------
// The renderer's imports (code/renderer/tr_public.h): jerror.c and
// jmemnobs.c call ri.Error, ri.Printf, ri.Malloc and ri.Free.

pub type ri_fn = Option<unsafe extern "C" fn()>;

/// refimport_t, as tr_public.h lays it out (the members the library does
/// not call are untyped pointers of the same size)
#[repr(C)]
pub struct refimport_t {
    pub Printf: Option<unsafe extern "C" fn(printLevel: c_int, fmt: *const c_char, ...)>,
    pub Error: Option<unsafe extern "C" fn(errorLevel: c_int, fmt: *const c_char, ...)>,
    pub Milliseconds: ri_fn,
    pub Hunk_Alloc: ri_fn,
    pub Hunk_AllocateTempMemory: ri_fn,
    pub Hunk_FreeTempMemory: ri_fn,
    pub Malloc: Option<unsafe extern "C" fn(bytes: c_int) -> *mut c_void>,
    pub Free: Option<unsafe extern "C" fn(buf: *mut c_void)>,
    pub Cvar_Get: ri_fn,
    pub Cvar_Set: ri_fn,
    pub Cmd_AddCommand: ri_fn,
    pub Cmd_RemoveCommand: ri_fn,
    pub Cmd_Argc: ri_fn,
    pub Cmd_Argv: ri_fn,
    pub Cmd_ExecuteText: ri_fn,
    pub CM_DrawDebugSurface: ri_fn,
    pub FS_FileIsInPAK: ri_fn,
    pub FS_ReadFile: ri_fn,
    pub FS_FreeFile: ri_fn,
    pub FS_ListFiles: ri_fn,
    pub FS_FreeFileList: ri_fn,
    pub FS_WriteFile: ri_fn,
    pub FS_FileExists: ri_fn,
    pub CIN_UploadCinematic: ri_fn,
    pub CIN_PlayCinematic: ri_fn,
    pub CIN_RunCinematic: ri_fn,
}

extern "C" {
    /// tr_init.c's (the tests' support defines one)
    pub static mut ri: refimport_t;
}

/// q_shared.h's errorParm_t and printParm_t values the library uses
pub const ERR_FATAL: c_int = 0;
pub const PRINT_ALL: c_int = 0;

// ---------------------------------------------------------------------------
// jerror.h's macros. The error_exit and emit_message methods are called
// through the error manager as the C calls them; if an application's
// error_exit returned, the code after an ERREXIT would run on, as in the C
// (the standard one, jerror.c's, never returns).

#[macro_export]
#[doc(hidden)]
macro_rules! __err_mgr {
    ($cinfo:expr) => {
        (*($cinfo as $crate::jpeglib::j_common_ptr)).err
    };
}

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
macro_rules! ERREXIT3 {
    ($cinfo:expr, $code:expr, $p1:expr, $p2:expr, $p3:expr) => {{
        let cinfo_ = $cinfo as $crate::jpeglib::j_common_ptr;
        (*(*cinfo_).err).msg_code = $code as ::std::ffi::c_int;
        (*(*cinfo_).err).msg_parm.i[0] = $p1 as ::std::ffi::c_int;
        (*(*cinfo_).err).msg_parm.i[1] = $p2 as ::std::ffi::c_int;
        (*(*cinfo_).err).msg_parm.i[2] = $p3 as ::std::ffi::c_int;
        ((*(*cinfo_).err).error_exit.unwrap())(cinfo_);
    }};
}

#[macro_export]
macro_rules! ERREXIT4 {
    ($cinfo:expr, $code:expr, $p1:expr, $p2:expr, $p3:expr, $p4:expr) => {{
        let cinfo_ = $cinfo as $crate::jpeglib::j_common_ptr;
        (*(*cinfo_).err).msg_code = $code as ::std::ffi::c_int;
        (*(*cinfo_).err).msg_parm.i[0] = $p1 as ::std::ffi::c_int;
        (*(*cinfo_).err).msg_parm.i[1] = $p2 as ::std::ffi::c_int;
        (*(*cinfo_).err).msg_parm.i[2] = $p3 as ::std::ffi::c_int;
        (*(*cinfo_).err).msg_parm.i[3] = $p4 as ::std::ffi::c_int;
        ((*(*cinfo_).err).error_exit.unwrap())(cinfo_);
    }};
}

#[macro_export]
macro_rules! ERREXITS {
    ($cinfo:expr, $code:expr, $str:expr) => {{
        let cinfo_ = $cinfo as $crate::jpeglib::j_common_ptr;
        (*(*cinfo_).err).msg_code = $code as ::std::ffi::c_int;
        ::libc::strncpy(
            (*(*cinfo_).err).msg_parm.s.as_mut_ptr(),
            $str,
            $crate::jpeglib::JMSG_STR_PARM_MAX as usize,
        );
        ((*(*cinfo_).err).error_exit.unwrap())(cinfo_);
    }};
}

#[macro_export]
macro_rules! WARNMS {
    ($cinfo:expr, $code:expr) => {{
        let cinfo_ = $cinfo as $crate::jpeglib::j_common_ptr;
        (*(*cinfo_).err).msg_code = $code as ::std::ffi::c_int;
        ((*(*cinfo_).err).emit_message.unwrap())(cinfo_, -1);
    }};
}

#[macro_export]
macro_rules! WARNMS1 {
    ($cinfo:expr, $code:expr, $p1:expr) => {{
        let cinfo_ = $cinfo as $crate::jpeglib::j_common_ptr;
        (*(*cinfo_).err).msg_code = $code as ::std::ffi::c_int;
        (*(*cinfo_).err).msg_parm.i[0] = $p1 as ::std::ffi::c_int;
        ((*(*cinfo_).err).emit_message.unwrap())(cinfo_, -1);
    }};
}

#[macro_export]
macro_rules! WARNMS2 {
    ($cinfo:expr, $code:expr, $p1:expr, $p2:expr) => {{
        let cinfo_ = $cinfo as $crate::jpeglib::j_common_ptr;
        (*(*cinfo_).err).msg_code = $code as ::std::ffi::c_int;
        (*(*cinfo_).err).msg_parm.i[0] = $p1 as ::std::ffi::c_int;
        (*(*cinfo_).err).msg_parm.i[1] = $p2 as ::std::ffi::c_int;
        ((*(*cinfo_).err).emit_message.unwrap())(cinfo_, -1);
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

#[macro_export]
macro_rules! TRACEMS1 {
    ($cinfo:expr, $lvl:expr, $code:expr, $p1:expr) => {{
        let cinfo_ = $cinfo as $crate::jpeglib::j_common_ptr;
        (*(*cinfo_).err).msg_code = $code as ::std::ffi::c_int;
        (*(*cinfo_).err).msg_parm.i[0] = $p1 as ::std::ffi::c_int;
        ((*(*cinfo_).err).emit_message.unwrap())(cinfo_, $lvl);
    }};
}

#[macro_export]
macro_rules! TRACEMS2 {
    ($cinfo:expr, $lvl:expr, $code:expr, $p1:expr, $p2:expr) => {{
        let cinfo_ = $cinfo as $crate::jpeglib::j_common_ptr;
        (*(*cinfo_).err).msg_code = $code as ::std::ffi::c_int;
        (*(*cinfo_).err).msg_parm.i[0] = $p1 as ::std::ffi::c_int;
        (*(*cinfo_).err).msg_parm.i[1] = $p2 as ::std::ffi::c_int;
        ((*(*cinfo_).err).emit_message.unwrap())(cinfo_, $lvl);
    }};
}

/// TRACEMS3..8 set the parameters before the code, as the C does
#[macro_export]
macro_rules! TRACEMS3 {
    ($cinfo:expr, $lvl:expr, $code:expr, $p1:expr, $p2:expr, $p3:expr) => {{
        let cinfo_ = $cinfo as $crate::jpeglib::j_common_ptr;
        let mp_ = &mut (*(*cinfo_).err).msg_parm.i;
        mp_[0] = $p1 as ::std::ffi::c_int;
        mp_[1] = $p2 as ::std::ffi::c_int;
        mp_[2] = $p3 as ::std::ffi::c_int;
        (*(*cinfo_).err).msg_code = $code as ::std::ffi::c_int;
        ((*(*cinfo_).err).emit_message.unwrap())(cinfo_, $lvl);
    }};
}

#[macro_export]
macro_rules! TRACEMS4 {
    ($cinfo:expr, $lvl:expr, $code:expr, $p1:expr, $p2:expr, $p3:expr, $p4:expr) => {{
        let cinfo_ = $cinfo as $crate::jpeglib::j_common_ptr;
        let mp_ = &mut (*(*cinfo_).err).msg_parm.i;
        mp_[0] = $p1 as ::std::ffi::c_int;
        mp_[1] = $p2 as ::std::ffi::c_int;
        mp_[2] = $p3 as ::std::ffi::c_int;
        mp_[3] = $p4 as ::std::ffi::c_int;
        (*(*cinfo_).err).msg_code = $code as ::std::ffi::c_int;
        ((*(*cinfo_).err).emit_message.unwrap())(cinfo_, $lvl);
    }};
}

#[macro_export]
macro_rules! TRACEMS8 {
    ($cinfo:expr, $lvl:expr, $code:expr, $p1:expr, $p2:expr, $p3:expr, $p4:expr,
     $p5:expr, $p6:expr, $p7:expr, $p8:expr) => {{
        let cinfo_ = $cinfo as $crate::jpeglib::j_common_ptr;
        let mp_ = &mut (*(*cinfo_).err).msg_parm.i;
        mp_[0] = $p1 as ::std::ffi::c_int;
        mp_[1] = $p2 as ::std::ffi::c_int;
        mp_[2] = $p3 as ::std::ffi::c_int;
        mp_[3] = $p4 as ::std::ffi::c_int;
        mp_[4] = $p5 as ::std::ffi::c_int;
        mp_[5] = $p6 as ::std::ffi::c_int;
        mp_[6] = $p7 as ::std::ffi::c_int;
        mp_[7] = $p8 as ::std::ffi::c_int;
        (*(*cinfo_).err).msg_code = $code as ::std::ffi::c_int;
        ((*(*cinfo_).err).emit_message.unwrap())(cinfo_, $lvl);
    }};
}

#[macro_export]
macro_rules! TRACEMSS {
    ($cinfo:expr, $lvl:expr, $code:expr, $str:expr) => {{
        let cinfo_ = $cinfo as $crate::jpeglib::j_common_ptr;
        (*(*cinfo_).err).msg_code = $code as ::std::ffi::c_int;
        ::libc::strncpy(
            (*(*cinfo_).err).msg_parm.s.as_mut_ptr(),
            $str,
            $crate::jpeglib::JMSG_STR_PARM_MAX as usize,
        );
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

/// GETJOCTET
#[inline(always)]
pub fn GETJOCTET(v: JOCTET) -> JOCTET {
    v
}

/// jpegint.h's RIGHT_SHIFT: an arithmetic shift (RIGHT_SHIFT_IS_UNSIGNED is
/// not defined)
#[inline(always)]
pub fn RIGHT_SHIFT(x: INT32, shft: c_int) -> INT32 {
    x >> shft
}

/// jdct.h's ONE and DESCALE, in INT32 (long)
pub const ONE: INT32 = 1;
#[inline(always)]
pub fn DESCALE(x: INT32, n: c_int) -> INT32 {
    RIGHT_SHIFT(x.wrapping_add(ONE << (n - 1)), n)
}

/// jdct.h's IDCT_range_limit: the sample range-limit table, offset so that
/// index 0 is CENTERJSAMPLE
#[inline(always)]
pub unsafe fn IDCT_range_limit(cinfo: j_decompress_ptr) -> *mut JSAMPLE {
    (*cinfo).sample_range_limit.offset(CENTERJSAMPLE as isize)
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

/// (long)f, (INT32)f as x86-64 does it (cvttss2si, 64-bit)
#[inline(always)]
pub fn c_ftol(f: f32) -> c_long {
    if f.is_nan() || f >= 9.223_372e18 || f < -9.223_372e18 {
        c_long::MIN
    } else {
        f as c_long
    }
}

/// (int)d as x86 does it (cvttsd2si)
#[inline(always)]
pub fn c_dtoi(d: f64) -> c_int {
    if d.is_nan() || d >= 2_147_483_648.0 || d <= -2_147_483_649.0 {
        c_int::MIN
    } else {
        d as c_int
    }
}

/// (long)d as x86-64 does it
#[inline(always)]
pub fn c_dtol(d: f64) -> c_long {
    if d.is_nan() || d >= 9.223_372_036_854_775_808e18 || d < -9.223_372_036_854_775_808e18 {
        c_long::MIN
    } else {
        d as c_long
    }
}

// ---------------------------------------------------------------------------
// The modules, one per C file

// common
pub mod jcomapi;
pub mod jerror;
pub mod jmemmgr;
pub mod jmemnobs;
pub mod jutils;

// compression
#[cfg(feature = "enc")]
pub mod jcapimin;
#[cfg(feature = "enc")]
pub mod jccoefct;
#[cfg(feature = "enc")]
pub mod jccolor;
#[cfg(feature = "enc")]
pub mod jcdctmgr;
#[cfg(feature = "enc")]
pub mod jchuff;
#[cfg(feature = "enc")]
pub mod jcinit;
#[cfg(feature = "enc")]
pub mod jcmainct;
#[cfg(feature = "enc")]
pub mod jcmarker;
#[cfg(feature = "enc")]
pub mod jcmaster;
#[cfg(feature = "enc")]
pub mod jcparam;
#[cfg(feature = "enc")]
pub mod jcphuff;
#[cfg(feature = "enc")]
pub mod jcprepct;
#[cfg(feature = "enc")]
pub mod jcsample;
#[cfg(feature = "enc")]
pub mod jctrans;
#[cfg(feature = "enc")]
pub mod jdatadst;
#[cfg(feature = "enc")]
pub mod jfdctflt;

// decompression
#[cfg(feature = "dec")]
pub mod jdapimin;
#[cfg(feature = "dec")]
pub mod jdapistd;
#[cfg(feature = "dec")]
pub mod jdatasrc;
#[cfg(feature = "dec")]
pub mod jdcoefct;
#[cfg(feature = "dec")]
pub mod jdcolor;
#[cfg(feature = "dec")]
pub mod jddctmgr;
#[cfg(feature = "dec")]
pub mod jdhuff;
#[cfg(feature = "dec")]
pub mod jdinput;
#[cfg(feature = "dec")]
pub mod jdmainct;
#[cfg(feature = "dec")]
pub mod jdmarker;
#[cfg(feature = "dec")]
pub mod jdmaster;
#[cfg(feature = "dec")]
pub mod jdpostct;
#[cfg(feature = "dec")]
pub mod jdsample;
#[cfg(feature = "dec")]
pub mod jdtrans;
#[cfg(feature = "dec")]
pub mod jidctflt;
