//! shim.c as q3host's platform, server, devices and renderer: what the
//! port's client and qcommon call upward in a q3cl test binary goes to the
//! same C functions the oracle client calls by name, so both sides log the
//! same things. q3cl's tests install it with q3cl's own client
//! ([`host_with`]).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_void};

use qcommon::host::{Client, Devices, DrawPoly, Host, Platform, Renderer, Server, SyscallFn, VmMainFn};
use qcommon::sys::{botlib_export_t, glconfig_t, msg_t, netadr_t, pc_token_t, refexport_t, refimport_t, sysEvent_t};

extern "C" {
    static mut botlib_export: *mut botlib_export_t;
    fn Sys_Milliseconds() -> c_int;
    fn Sys_Print(msg: *const c_char);
    fn Sys_Error(error: *const c_char, ...) -> !;
    fn Sys_Quit() -> !;
    fn Sys_Init();
    fn Sys_ShowConsole(level: c_int, quit_on_close: c_int);
    fn Sys_GetEvent() -> sysEvent_t;
    fn Sys_SendPacket(length: c_int, data: *const c_void, to: netadr_t);
    fn Sys_StringToAdr(s: *const c_char, a: *mut netadr_t) -> c_int;
    fn Sys_IsLANAddress(adr: netadr_t) -> c_int;
    fn Sys_ShowIP();
    fn Sys_LoadDll(name: *const c_char, fqpath: *mut c_char, entry_point: *mut VmMainFn, systemcalls: SyscallFn)
        -> *mut c_void;
    fn Sys_UnloadDll(handle: *mut c_void);
    fn Sys_GetClipboardData() -> *mut c_char;
    fn Sys_BeginProfiling();
    fn Sys_SnapVector(v: *mut f32);
    fn Sys_Mkdir(path: *const c_char);
    fn Sys_DefaultInstallPath() -> *mut c_char;
    fn Sys_DefaultHomePath() -> *mut c_char;
    fn Sys_ListFiles(
        directory: *const c_char,
        extension: *const c_char,
        filter: *mut c_char,
        numfiles: *mut c_int,
        wantsubs: c_int,
    ) -> *mut *mut c_char;
    fn Sys_FreeFileList(list: *mut *mut c_char);

    fn SNDDMA_Init() -> c_int;
    fn SNDDMA_GetDMAPos() -> c_int;
    fn SNDDMA_Shutdown();
    fn SNDDMA_BeginPainting();
    fn SNDDMA_Submit();
    fn IN_Init();
    fn IN_Shutdown();
    fn IN_Frame();

    fn SV_Init();
    fn SV_Frame(msec: c_int);
    fn SV_Shutdown(finalmsg: *const c_char);
    fn SV_PacketEvent(from: netadr_t, msg: *mut msg_t);
    fn SV_ShutdownGameProgs();
    fn SV_GameCommand() -> c_int;

    fn GetRefAPI(api_version: c_int, rimp: *mut refimport_t) -> *mut refexport_t;
}

/// shim.c
pub struct Shim;

pub static SHIM: Shim = Shim;

/// A host of shim.c and `client`
pub const fn host_with(client: &'static dyn Client) -> Host {
    Host { platform: &SHIM, client, server: &SHIM, devices: &SHIM, renderer: Some(&SHIM) }
}

impl Platform for Shim {
    unsafe fn print(&self, msg: *const c_char) {
        Sys_Print(msg)
    }
    unsafe fn error(&self, msg: *const c_char) -> ! {
        Sys_Error(c"%s".as_ptr(), msg)
    }
    unsafe fn quit(&self) -> ! {
        Sys_Quit()
    }
    unsafe fn milliseconds(&self) -> c_int {
        Sys_Milliseconds()
    }
    unsafe fn get_event(&self) -> sysEvent_t {
        Sys_GetEvent()
    }
    unsafe fn init(&self) {
        Sys_Init()
    }
    unsafe fn show_console(&self, level: c_int, quit_on_close: bool) {
        Sys_ShowConsole(level, quit_on_close as c_int)
    }
    unsafe fn default_install_path(&self) -> *mut c_char {
        Sys_DefaultInstallPath()
    }
    unsafe fn default_home_path(&self) -> *mut c_char {
        Sys_DefaultHomePath()
    }
    unsafe fn mkdir(&self, path: *const c_char) {
        Sys_Mkdir(path)
    }
    unsafe fn list_files(
        &self,
        directory: *const c_char,
        extension: *const c_char,
        filter: *mut c_char,
        numfiles: *mut c_int,
        wantsubs: bool,
    ) -> *mut *mut c_char {
        Sys_ListFiles(directory, extension, filter, numfiles, wantsubs as c_int)
    }
    unsafe fn free_file_list(&self, list: *mut *mut c_char) {
        Sys_FreeFileList(list)
    }
    unsafe fn send_packet(&self, length: c_int, data: *const c_void, to: netadr_t) {
        Sys_SendPacket(length, data, to)
    }
    unsafe fn string_to_adr(&self, s: *const c_char, a: *mut netadr_t) -> bool {
        Sys_StringToAdr(s, a) != 0
    }
    unsafe fn is_lan_address(&self, adr: netadr_t) -> bool {
        Sys_IsLANAddress(adr) != 0
    }
    unsafe fn show_ip(&self) {
        Sys_ShowIP()
    }
    unsafe fn net_sleep(&self, _msec: c_int) {
        unimplemented!("NET_Sleep in q3cl's tests")
    }
    unsafe fn snap_vector(&self, v: *mut f32) {
        Sys_SnapVector(v)
    }
    unsafe fn get_clipboard_data(&self) -> *mut c_char {
        Sys_GetClipboardData()
    }
    unsafe fn begin_profiling(&self) {
        Sys_BeginProfiling()
    }
    unsafe fn load_dll(
        &self,
        name: *const c_char,
        fqpath: *mut c_char,
        entry_point: *mut VmMainFn,
        systemcalls: SyscallFn,
    ) -> *mut c_void {
        Sys_LoadDll(name, fqpath, entry_point, systemcalls)
    }
    unsafe fn unload_dll(&self, handle: *mut c_void) {
        Sys_UnloadDll(handle)
    }
}

impl Server for Shim {
    unsafe fn init(&self) {
        SV_Init()
    }
    unsafe fn shutdown(&self, finalmsg: *const c_char) {
        SV_Shutdown(finalmsg)
    }
    unsafe fn frame(&self, msec: c_int) {
        SV_Frame(msec)
    }
    unsafe fn packet_event(&self, from: netadr_t, msg: *mut msg_t) {
        SV_PacketEvent(from, msg)
    }
    unsafe fn shutdown_game_progs(&self) {
        SV_ShutdownGameProgs()
    }
    unsafe fn game_command(&self) -> bool {
        SV_GameCommand() != 0
    }
    unsafe fn bot_draw_debug_polygons(&self, _draw_poly: DrawPoly, _value: c_int) {
        unimplemented!("BotDrawDebugPolygons in q3cl's tests")
    }
    // shim.c's botlib stand-in, which the C oracle reaches by name
    unsafe fn pc_add_global_define(&self, string: *mut c_char) -> c_int {
        (*botlib_export).PC_AddGlobalDefine.unwrap()(string)
    }
    unsafe fn pc_load_source_handle(&self, filename: *const c_char) -> c_int {
        (*botlib_export).PC_LoadSourceHandle.unwrap()(filename)
    }
    unsafe fn pc_free_source_handle(&self, handle: c_int) -> c_int {
        (*botlib_export).PC_FreeSourceHandle.unwrap()(handle)
    }
    unsafe fn pc_read_token_handle(&self, handle: c_int, pc_token: *mut pc_token_t) -> c_int {
        (*botlib_export).PC_ReadTokenHandle.unwrap()(handle, pc_token)
    }
    unsafe fn pc_source_file_and_line(&self, handle: c_int, filename: *mut c_char, line: *mut c_int) -> c_int {
        (*botlib_export).PC_SourceFileAndLine.unwrap()(handle, filename, line)
    }
}

impl Devices for Shim {
    unsafe fn in_init(&self) {
        IN_Init()
    }
    unsafe fn in_frame(&self) {
        IN_Frame()
    }
    unsafe fn in_shutdown(&self) {
        IN_Shutdown()
    }
    unsafe fn send_key_events(&self) {
        unimplemented!("Sys_SendKeyEvents in q3cl's tests")
    }
    unsafe fn glimp_shutdown(&self) {
        unimplemented!("GLimp_Shutdown in q3cl's tests")
    }
    unsafe fn snddma_init(&self) -> bool {
        SNDDMA_Init() != 0
    }
    unsafe fn snddma_get_dma_pos(&self) -> c_int {
        SNDDMA_GetDMAPos()
    }
    unsafe fn snddma_shutdown(&self) {
        SNDDMA_Shutdown()
    }
    unsafe fn snddma_begin_painting(&self) {
        SNDDMA_BeginPainting()
    }
    unsafe fn snddma_submit(&self) {
        SNDDMA_Submit()
    }
}

impl Renderer for Shim {
    unsafe fn get_ref_api(&self, api_version: c_int, rimp: *mut refimport_t) -> *mut refexport_t {
        GetRefAPI(api_version, rimp)
    }
    unsafe fn glconfig(&self) -> *mut glconfig_t {
        std::ptr::addr_of_mut!(crate::glConfig) as *mut glconfig_t
    }
}
