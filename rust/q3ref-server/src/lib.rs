//! The original C server (code/server), built from upstream/code with this
//! branch's patches, every exported name prefixed `ref_` (src/rename.h),
//! for the q3sv comparison tests. Not linked into the game.
//!
//! Each C file is compiled through `src/wrap_sv_*.c`, which includes it and
//! adds `ref_w_*` entry points to its static functions; the tests declare
//! the `ref_*` functions they call themselves, with q3sv's types.
//! `src/support.c` (names unchanged) is what both servers call outside the
//! server and qcommon: the platform, the client, the botlib and the game
//! module, logging everything observable to one output buffer (see its
//! header comment). qcommon itself is rust/qcommon's, shared by both
//! sides. `src/layout.c` has the C's struct sizes and offsets.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(non_snake_case, non_upper_case_globals, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int, c_void};

pub mod host;

pub use q3shared;
pub use qcommon;

/// One entry of `sup_layout`: "type" (its size) or "type.field" (the
/// field's offset); the list ends with a NULL name.
#[repr(C)]
pub struct Layout {
    pub name: *const c_char,
    pub value: usize,
}

extern "C" {
    // layout.c
    pub static sup_layout: [Layout; 0];

    // support.c: the output buffer
    pub fn sup_append(s: *const c_char);
    pub fn sup_append_n(s: *const c_char, n: c_int);
    pub fn sup_output_length() -> c_int;
    pub fn sup_take_output(buf: *mut c_char, size: c_int) -> c_int;

    // errors: called (with com_errorEntered cleared) for ERR_DROP and
    // ERR_FATAL; must longjmp back to the test
    pub static mut sup_on_error: Option<unsafe extern "C" fn()>;

    // the platform
    pub static mut sup_msec: c_int;

    // the game module
    pub static mut sup_gentities: [u8; 0];
    pub static mut sup_gameclients: [u8; 0];
    pub static mut sup_num_gentities: c_int;
    pub static sup_gent_size: c_int;
    pub static sup_client_size: c_int;
    pub static mut sup_deny: [*const c_char; 64];
    pub static mut sup_console_command_ret: isize;
    pub fn sup_vmMain() -> *mut c_void;
    /// The engine's system call function, the 16 arguments as an array; the
    /// fake module calls it through a C variadic, as id's dllEntry ABI
    pub fn sup_set_game_syscall(syscall: unsafe extern "C" fn(args: *mut isize) -> isize);

    // the botlib
    pub static mut sup_import_c: [u8; 0];
    pub static mut sup_import_c_set: c_int;
    pub static mut sup_fake_export: *mut c_void;
    pub fn sup_fake_export_init();
    pub fn sup_call_print(import: *mut c_void, type_: c_int, fmt: *const c_char, s: *const c_char, i: c_int, d: f64);
    pub fn sup_draw_poly(color: c_int, numPoints: c_int, points: *mut f32);
}

/// Everything printed or logged since the last call.
pub fn take_output() -> String {
    unsafe {
        let n = sup_output_length();
        let mut buf = vec![0u8; n as usize + 1];
        let got = sup_take_output(buf.as_mut_ptr() as *mut c_char, n + 1);
        buf.truncate(got as usize);
        String::from_utf8_lossy(&buf).into_owned()
    }
}
