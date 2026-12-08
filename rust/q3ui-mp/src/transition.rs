//! The module's entry point while ui_main.c is C: build.rs compiles its
//! vmMain as vmMain_c, and this forwards to it (a cdylib exports only the
//! Rust module's own symbols). Goes when ui_main.c is ported.

use super::*;

extern "C" {
    fn vmMain_c(
        command: c_int, arg0: c_int, arg1: c_int, arg2: c_int, arg3: c_int, arg4: c_int, arg5: c_int, arg6: c_int,
        arg7: c_int, arg8: c_int, arg9: c_int, arg10: c_int, arg11: c_int,
    ) -> isize;
}

#[no_mangle]
pub unsafe extern "C" fn vmMain(
    command: c_int, arg0: c_int, arg1: c_int, arg2: c_int, arg3: c_int, arg4: c_int, arg5: c_int, arg6: c_int,
    arg7: c_int, arg8: c_int, arg9: c_int, arg10: c_int, arg11: c_int,
) -> isize {
    vmMain_c(command, arg0, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9, arg10, arg11)
}
