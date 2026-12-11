//! q_shared.h's constants that the string and parsing routines (the
//! [`q_str`](crate::q_str) module) and the modules share, and the three
//! pointer-signature string functions the crates not yet on safe Rust
//! (q3sdl) call, from q3core.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int};

pub use q3core::cstr_raw::{Q_stricmp, Q_strlwr, Q_strncpyz};

// q_shared.h's values (q3types), typed for array lengths and as the ints
// Com_Error takes
pub const MAX_TOKEN_CHARS: usize = q3types::MAX_TOKEN_CHARS as usize;
pub const MAX_INFO_STRING: usize = q3types::MAX_INFO_STRING as usize;
pub const MAX_INFO_KEY: usize = q3types::MAX_INFO_KEY as usize;
pub const MAX_INFO_VALUE: usize = q3types::MAX_INFO_VALUE as usize;
pub const BIG_INFO_STRING: usize = q3types::BIG_INFO_STRING as usize;
pub const BIG_INFO_KEY: usize = q3types::BIG_INFO_KEY as usize;
pub const BIG_INFO_VALUE: usize = q3types::BIG_INFO_VALUE as usize;
pub const MAX_QPATH: usize = q3types::MAX_QPATH as usize;
pub const Q_COLOR_ESCAPE: c_char = q3types::Q_COLOR_ESCAPE as c_char;

pub const ERR_FATAL: c_int = q3types::ERR_FATAL as c_int;
pub const ERR_DROP: c_int = q3types::ERR_DROP as c_int;

/// common.c's MAXPRINTMSG: the buffer Com_Printf, Com_DPrintf and
/// Com_Error format into
pub const MAXPRINTMSG: usize = 4096;
