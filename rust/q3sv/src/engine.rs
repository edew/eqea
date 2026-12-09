//! What the server calls outside the Rust engine (qcommon) and q3shared:
//! the platform layer and the client (null_client.c in q3ded).
//! They are resolved when the crate is linked into q3ded or quake3.

use std::ffi::c_int;

use q3types::netadr_t;

extern "C" {
    // the client: cl_main.c in quake3, null_client.c in q3ded
    pub(crate) fn CL_MapLoading();
    pub(crate) fn CL_ShutdownAll();
    pub(crate) fn CL_Disconnect(showMainMenu: c_int);

    // the platform
    pub(crate) fn Sys_IsLANAddress(adr: netadr_t) -> c_int;
    pub(crate) fn Sys_SnapVector(v: *mut f32);
    pub(crate) fn Sys_Milliseconds() -> c_int;
    pub(crate) fn NET_Sleep(msec: c_int);
}
