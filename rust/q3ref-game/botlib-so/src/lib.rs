//! q3botlib (the Rust botlib) as a shared object for the lockstep test in
//! q3ref-game: the botlib keeps its state in globals, and the test runs two
//! or three engine hosts side by side, so it loads one copy of this file
//! per host (dlopen of a copy, RTLD_LOCAL | RTLD_DEEPBIND) and reaches it
//! through `GetBotLibAPI` with botlib.h's C tables, as the C engine does
//! (sv_bot.c's SV_BotInitBotLib): q3botlib's C-table adapter (feature
//! `c-abi`) over its Rust interface.
//!
//! What the engine gives a botlib besides the import table, `Com_Printf`
//! and `Com_Error` (q_shared.c's functions and the botlib call them), is in
//! engine.c: they go to the host through `lockstep_botlib_hooks`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_void};

pub use q3botlib;
pub use q3shared;

/// GetBotLibAPI, under a name of this object's own.
///
/// # Safety
/// `import` is a botlib_import_t that outlives the library's use.
#[no_mangle]
pub unsafe extern "C" fn lockstep_GetBotLibAPI(version: c_int, import: *mut c_void) -> *mut c_void {
    q3botlib::c_abi::GetBotLibAPI(version, import as *const _) as *mut c_void
}

extern "C" {
    fn lockstep_botlib_hooks(print: unsafe extern "C" fn(*const c_char), error: unsafe extern "C" fn(c_int, *const c_char));
}

/// Where Com_Printf's and Com_Error's messages go (engine.c).
///
/// # Safety
/// `error` must not return.
#[no_mangle]
pub unsafe extern "C" fn lockstep_botlib_set_hooks(
    print: unsafe extern "C" fn(*const c_char),
    error: unsafe extern "C" fn(c_int, *const c_char),
) {
    lockstep_botlib_hooks(print, error)
}
