//! The platform layer as qcommon (and the client and server) call it:
//! q3host's Platform, implemented by unix_main.c's, unix_shared.c's and
//! unix_net.c's functions. Both executables install [`PLATFORM`].
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_void};

use q3host::{SyscallFn, VmMainFn};

use crate::sys::{netadr_t, sysEvent_t};
use crate::{unix_main, unix_net, unix_shared};

extern "C" {
    // unix_main.rs's variadic entry point, for calling from Rust
    #[link_name = "Sys_Error"]
    fn sys_error(error: *const c_char, ...) -> !;
}

/// The Unix platform layer
pub struct Unix;

pub static PLATFORM: Unix = Unix;

impl q3host::Platform for Unix {
    unsafe fn print(&self, msg: *const c_char) {
        unix_main::Sys_Print(msg)
    }
    unsafe fn error(&self, msg: *const c_char) -> ! {
        sys_error(c"%s".as_ptr(), msg)
    }
    unsafe fn quit(&self) -> ! {
        unix_main::Sys_Quit()
    }
    unsafe fn milliseconds(&self) -> c_int {
        unix_shared::Sys_Milliseconds()
    }
    unsafe fn get_event(&self) -> sysEvent_t {
        unix_main::Sys_GetEvent()
    }
    unsafe fn init(&self) {
        unix_main::Sys_Init()
    }
    unsafe fn show_console(&self, level: c_int, quit_on_close: bool) {
        unix_shared::Sys_ShowConsole(level, quit_on_close as c_int)
    }
    unsafe fn default_install_path(&self) -> *mut c_char {
        unix_shared::Sys_DefaultInstallPath()
    }
    unsafe fn default_home_path(&self) -> *mut c_char {
        unix_shared::Sys_DefaultHomePath()
    }
    unsafe fn mkdir(&self, path: *const c_char) {
        unix_shared::Sys_Mkdir(path)
    }
    unsafe fn list_files(
        &self,
        directory: *const c_char,
        extension: *const c_char,
        filter: *mut c_char,
        numfiles: *mut c_int,
        wantsubs: bool,
    ) -> *mut *mut c_char {
        unix_shared::Sys_ListFiles(directory, extension, filter, numfiles, wantsubs as c_int)
    }
    unsafe fn free_file_list(&self, list: *mut *mut c_char) {
        unix_shared::Sys_FreeFileList(list)
    }
    unsafe fn send_packet(&self, length: c_int, data: *const c_void, to: netadr_t) {
        unix_net::Sys_SendPacket(length, data, to)
    }
    unsafe fn string_to_adr(&self, s: *const c_char, a: *mut netadr_t) -> bool {
        unix_net::Sys_StringToAdr(s, a) != 0
    }
    unsafe fn is_lan_address(&self, adr: netadr_t) -> bool {
        unix_net::Sys_IsLANAddress(adr) != 0
    }
    unsafe fn show_ip(&self) {
        unix_net::Sys_ShowIP()
    }
    unsafe fn net_sleep(&self, msec: c_int) {
        unix_net::NET_Sleep(msec)
    }
    unsafe fn snap_vector(&self, v: *mut f32) {
        unix_shared::Sys_SnapVector(v)
    }
    unsafe fn get_clipboard_data(&self) -> *mut c_char {
        unix_main::Sys_GetClipboardData()
    }
    unsafe fn begin_profiling(&self) {
        unix_main::Sys_BeginProfiling()
    }
    unsafe fn load_dll(
        &self,
        name: *const c_char,
        fqpath: *mut c_char,
        entry_point: *mut VmMainFn,
        systemcalls: SyscallFn,
    ) -> *mut c_void {
        unix_main::Sys_LoadDll(name, fqpath, entry_point, Some(systemcalls))
    }
    unsafe fn unload_dll(&self, handle: *mut c_void) {
        unix_main::Sys_UnloadDll(handle)
    }
}
