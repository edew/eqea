//! q3shared (linked in with the Rust module) calls Com_Printf and Com_Error
//! by name: in quake3 and q3ded the engine's (qcommon's; each module's own
//! have no C symbol), so a test that does not link qcommon defines these,
//! doing what the module's do: a G_PRINT / G_ERROR syscall of the text.

use std::ffi::{c_char, c_int};

unsafe fn text(fmt: *const c_char, ap: q3shared::VaList) -> [c_char; 1024] {
    let mut t = [0 as c_char; 1024];
    q3shared::libc::vsnprintf(t.as_mut_ptr(), t.len(), fmt, ap);
    t
}

unsafe extern "C" fn com_printf(fmt: *const c_char, ap: q3shared::VaList) {
    q3ref_game::q3rg_syscall(0, text(fmt, ap).as_ptr());
}

unsafe extern "C" fn com_error(_level: c_int, fmt: *const c_char, ap: q3shared::VaList) {
    q3ref_game::q3rg_syscall(1, text(fmt, ap).as_ptr());
}

q3shared::variadic!(Com_Printf / 1 => com_printf);
q3shared::variadic!(Com_Error / 2 => com_error);

// what q3shared's com_printf! and com_error! call: the same, the message
// formatted
unsafe fn text_of(msg: *const c_char) -> [c_char; 1024] {
    let mut t = [0 as c_char; 1024];
    q3shared::libc::snprintf(t.as_mut_ptr(), t.len(), c"%s".as_ptr(), msg);
    t
}

#[no_mangle]
unsafe extern "C" fn Com_PrintString(msg: *const c_char) {
    q3ref_game::q3rg_syscall(0, text_of(msg).as_ptr());
}

#[no_mangle]
unsafe extern "C" fn Com_ErrorString(_level: c_int, msg: *const c_char) {
    q3ref_game::q3rg_syscall(1, text_of(msg).as_ptr());
}
