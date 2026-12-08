//! The original C client and sound code (code/client), built from
//! upstream/code with this branch's patches, every exported name prefixed
//! `ref_` (src/rename.h), for the q3cl comparison tests. Not linked into
//! the game.
//!
//! Each C file is compiled through `src/<file>_ref.c`, which includes it
//! and adds accessors for its static state; the tests declare the `ref_*`
//! functions they call themselves. `src/shim.c` is what both clients call
//! outside the client and qcommon (platform, server, renderer, botlib),
//! names unchanged, logging everything observable to one buffer. qcommon
//! itself is rust/qcommon's, shared by both sides.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(non_snake_case, non_upper_case_globals, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int, c_void};

pub use q3shared;
pub use qcommon;

/// The patched oracle tree (OUT_DIR/oracle/code) and the files copied into
/// it, relative to code/.
pub const ORACLE_DIR: &str = env!("Q3REF_CLIENT_ORACLE");
pub const ORACLE_FILES: &str = env!("Q3REF_CLIENT_FILES");

extern "C" {
    pub fn shim_log(s: *const c_char);
    pub fn shim_log_length() -> c_int;
    pub fn shim_take_log(buf: *mut c_char, size: c_int) -> c_int;
    pub static mut shim_log_on: c_int;
    pub static mut shim_msec: c_int;
    pub static mut shim_dma_pos: c_int;
    pub static mut shim_lan_address: c_int;
    pub static mut shim_clipboard: [c_char; 256];
    pub static mut shim_basepath: [c_char; 256];
    pub static mut shim_register_next: c_int;
    /// the renderer's refexport_t, every call logged
    pub fn shim_get_re(out: *mut c_void);
    pub fn shim_init_botlib();
    pub static mut glConfig: [u8; 0];
}

/// Takes the log (printed text, renderer and DMA calls, packets) and
/// clears it.
pub fn take_log() -> String {
    unsafe {
        let n = shim_log_length();
        let mut buf = vec![0u8; n as usize + 1];
        let got = shim_take_log(buf.as_mut_ptr() as *mut c_char, n + 1);
        buf.truncate(got as usize);
        String::from_utf8_lossy(&buf).into_owned()
    }
}
