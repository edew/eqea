//! q3null: the client, input and sound stubs q3ded links instead of the
//! real ones (code/null: null_client.c, null_input.c, null_snddma.c),
//! ported from C, plus the one function the platform layer needs from the
//! client side that none of those files has (GLimp_Shutdown, see below).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(non_snake_case, non_upper_case_globals, non_camel_case_types, clippy::missing_safety_doc)]

pub mod null_client;
pub mod null_input;
pub mod null_snddma;

/// linux_signals.c's handler calls GLimp_Shutdown in the client only (`#ifndef
/// DEDICATED`); the port decides that at run time (`Q3_DEDICATED_BUILD`), so
/// q3ded must still link a GLimp_Shutdown. Never called there.
#[no_mangle]
pub extern "C" fn GLimp_Shutdown() {}
