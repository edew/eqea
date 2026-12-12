//! What the server calls above it: the client (q3cl in quake3, q3server's null client in
//! q3ded) and the platform layer, through the host the executable
//! installed (q3host's traits, `qcommon::host`), under the C's names.

use q3shared::error::ComResult;
use std::ffi::c_int;

use q3types::{netadr_t, vec3_t};

use qcommon::host::{client, platform};

// the client: cl_main.c in quake3, null_client.c in q3ded
pub(crate) fn CL_MapLoading() -> ComResult<()> {
    client().map_loading()
}
pub(crate) fn CL_ShutdownAll() -> ComResult<()> {
    client().shutdown_all()
}
pub(crate) fn CL_Disconnect(showMainMenu: c_int) -> ComResult<()> {
    client().disconnect(showMainMenu != 0)
}

// the platform
pub(crate) fn Sys_IsLANAddress(adr: netadr_t) -> c_int {
    platform().is_lan_address(adr) as c_int
}
pub(crate) fn Sys_SnapVector(v: &mut vec3_t) {
    platform().snap_vector(v)
}
pub(crate) fn Sys_Milliseconds() -> c_int {
    platform().milliseconds()
}
pub(crate) fn NET_Sleep(msec: c_int) {
    platform().net_sleep(msec)
}
