//! The platform layer as qcommon (and the client and server) call it:
//! q3host's Platform, implemented by unix_main.c's, unix_shared.c's and
//! unix_net.c's functions. Both executables install [`PLATFORM`].
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_int, CStr, CString};

use crate::sys::{netadr_t, sysEvent_t};
use crate::{unix_main, unix_net, unix_shared};

/// The Unix platform layer
pub struct Unix;

pub static PLATFORM: Unix = Unix;

impl q3host::Platform for Unix {
    fn print(&self, msg: &CStr) {
        unix_main::Sys_Print(msg)
    }
    fn error(&self, msg: &CStr) -> ! {
        unix_main::Sys_Error(msg)
    }
    fn quit(&self) -> ! {
        unix_main::Sys_Quit()
    }
    fn milliseconds(&self) -> c_int {
        unix_shared::Sys_Milliseconds()
    }
    fn real_time(&self) -> (c_int, q3types::qtime_t) {
        unix_shared::Sys_RealTime()
    }
    fn get_event(&self) -> sysEvent_t {
        unix_main::Sys_GetEvent()
    }
    fn init(&self) {
        unix_main::Sys_Init()
    }
    fn default_install_path(&self) -> CString {
        unix_shared::Sys_DefaultInstallPath()
    }
    fn default_home_path(&self) -> CString {
        unix_shared::Sys_DefaultHomePath()
    }
    fn mkdir(&self, path: &CStr) {
        unix_shared::Sys_Mkdir(path)
    }
    fn list_files(
        &self,
        directory: &CStr,
        extension: Option<&CStr>,
        filter: Option<&CStr>,
        wantsubs: bool,
    ) -> Vec<CString> {
        unix_shared::Sys_ListFiles(directory, extension, filter, wantsubs)
    }
    fn send_packet(&self, data: &[u8], to: netadr_t) {
        unix_net::Sys_SendPacket(data, to)
    }
    fn string_to_adr(&self, s: &CStr) -> Option<netadr_t> {
        unix_net::Sys_StringToAdr(s)
    }
    fn is_lan_address(&self, adr: netadr_t) -> bool {
        unix_net::Sys_IsLANAddress(adr)
    }
    fn show_ip(&self) {
        unix_net::Sys_ShowIP()
    }
    fn net_sleep(&self, msec: c_int) {
        unix_net::NET_Sleep(msec)
    }
    fn snap_vector(&self, v: &mut q3types::vec3_t) {
        unix_shared::Sys_SnapVector(v)
    }
    fn get_clipboard_data(&self) -> Option<CString> {
        unix_main::Sys_GetClipboardData()
    }
}
