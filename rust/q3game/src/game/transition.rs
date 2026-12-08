//! While g_main.c is C, its vmMain is compiled as vmMain_c (build.rs) and
//! this is the exported entry point: the cdylib exports only Rust's
//! symbols.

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
