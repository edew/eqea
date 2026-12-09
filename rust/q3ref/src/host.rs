//! The host the port's qcommon runs on in every test binary that links
//! q3ref (qcommon's, q3botlib's, q3ref-game's, -cgame's and -ui's tests):
//! q3host's traits, installed before the tests run (lib.rs's .init_array).
//!
//! It runs qcommon as the client of a quake3 with no client: printing goes
//! to the buffer the reference's Com_Printf prints to (shim.c's
//! ref_shim_append); the error paths, which the tests keep both sides off,
//! print com_errorMessage and abort. What the C reference shares with the
//! port (shim.c's command hooks, cl_shownet and the bot polygons;
//! platform_stubs.h's packets, addresses and DLLs; listfiles.c's directory
//! listing) the host calls in that C, so both sides do the same thing.
//! What qcommon's tests never reach panics.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_uint, c_void, CStr};

use q3host::{Client, Devices, DrawPoly, Host, Platform, Server, SyscallFn, VmMainFn};
use q3types::{cvar_t, fileHandle_t, msg_t, netadr_t, sysEvent_t};

extern "C" {
    fn ref_shim_append(msg: *const c_char);
    /// common.c's (the port's), where Com_Error formats the message
    static com_errorMessage: [c_char; 4096];

    // shim.c, unrenamed: shared by the reference and the port
    fn CL_GameCommand() -> c_int;
    fn SV_GameCommand() -> c_int;
    fn UI_GameCommand() -> c_int;
    fn CL_ForwardCommandToServer(string: *const c_char);
    fn BotDrawDebugPolygons(draw_poly: DrawPoly, value: c_int);
    fn Sys_Mkdir(path: *const c_char);
    fn Sys_DefaultInstallPath() -> *mut c_char;
    fn Sys_DefaultHomePath() -> *mut c_char;
    static cl_shownet: *mut cvar_t;

    // shim_rust.c: platform_stubs.h's and listfiles.c's, the port's copies
    fn rust_Sys_SendPacket(length: c_int, data: *const c_void, to: netadr_t);
    fn rust_Sys_StringToAdr(s: *const c_char, a: *mut netadr_t) -> c_int;
    fn rust_Sys_LoadDll(
        name: *const c_char,
        fqpath: *mut c_char,
        entry_point: *mut VmMainFn,
        systemcalls: SyscallFn,
    ) -> *mut c_void;
    fn rust_Sys_UnloadDll(handle: *mut c_void);
    fn rust_Sys_ListFiles(
        directory: *const c_char,
        extension: *const c_char,
        filter: *mut c_char,
        numfiles: *mut c_int,
        wantsubs: c_int,
    ) -> *mut *mut c_char;
    fn rust_Sys_FreeFileList(list: *mut *mut c_char);
}

/// An error path a test reached: the message, and abort
fn die() -> ! {
    unsafe {
        eprintln!("{}", CStr::from_ptr(std::ptr::addr_of!(com_errorMessage) as *const c_char).to_string_lossy());
    }
    std::process::abort()
}

pub struct TestHost;

pub static HOST: Host = Host {
    platform: &TestHost,
    client: &TestHost,
    server: &TestHost,
    devices: &TestHost,
    renderer: None,
};

impl Platform for TestHost {
    unsafe fn print(&self, msg: *const c_char) {
        ref_shim_append(msg)
    }
    unsafe fn error(&self, msg: *const c_char) -> ! {
        eprintln!("{}", CStr::from_ptr(msg).to_string_lossy());
        std::process::abort()
    }
    unsafe fn quit(&self) -> ! {
        eprintln!("Sys_Quit");
        std::process::abort()
    }
    unsafe fn milliseconds(&self) -> c_int {
        0
    }
    unsafe fn get_event(&self) -> sysEvent_t {
        std::mem::zeroed()
    }
    unsafe fn init(&self) {}
    unsafe fn show_console(&self, _level: c_int, _quit_on_close: bool) {}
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
        rust_Sys_ListFiles(directory, extension, filter, numfiles, wantsubs as c_int)
    }
    unsafe fn free_file_list(&self, list: *mut *mut c_char) {
        rust_Sys_FreeFileList(list)
    }
    unsafe fn send_packet(&self, length: c_int, data: *const c_void, to: netadr_t) {
        rust_Sys_SendPacket(length, data, to)
    }
    unsafe fn string_to_adr(&self, s: *const c_char, a: *mut netadr_t) -> bool {
        rust_Sys_StringToAdr(s, a) != 0
    }
    unsafe fn is_lan_address(&self, _adr: netadr_t) -> bool {
        unimplemented!("Sys_IsLANAddress in qcommon's tests")
    }
    unsafe fn show_ip(&self) {
        unimplemented!("Sys_ShowIP in qcommon's tests")
    }
    unsafe fn net_sleep(&self, _msec: c_int) {
        unimplemented!("NET_Sleep in qcommon's tests")
    }
    unsafe fn snap_vector(&self, _v: *mut f32) {
        unimplemented!("Sys_SnapVector in qcommon's tests")
    }
    unsafe fn get_clipboard_data(&self) -> *mut c_char {
        unimplemented!("Sys_GetClipboardData in qcommon's tests")
    }
    unsafe fn begin_profiling(&self) {}
    unsafe fn load_dll(
        &self,
        name: *const c_char,
        fqpath: *mut c_char,
        entry_point: *mut VmMainFn,
        systemcalls: SyscallFn,
    ) -> *mut c_void {
        rust_Sys_LoadDll(name, fqpath, entry_point, systemcalls)
    }
    unsafe fn unload_dll(&self, handle: *mut c_void) {
        rust_Sys_UnloadDll(handle)
    }
}

impl Client for TestHost {
    fn is_dedicated(&self) -> bool {
        false
    }
    unsafe fn init(&self) {
        unimplemented!("CL_Init in qcommon's tests")
    }
    unsafe fn shutdown(&self) {}
    unsafe fn frame(&self, _msec: c_int) {
        unimplemented!("CL_Frame in qcommon's tests")
    }
    unsafe fn console_print(&self, _text: *mut c_char) {}
    unsafe fn disconnect(&self, _show_main_menu: bool) {
        die()
    }
    unsafe fn flush_memory(&self) {
        die()
    }
    unsafe fn map_loading(&self) {
        unimplemented!("CL_MapLoading in qcommon's tests")
    }
    unsafe fn shutdown_all(&self) {
        unimplemented!("CL_ShutdownAll in qcommon's tests")
    }
    unsafe fn key_event(&self, _key: c_int, _down: bool, _time: c_uint) {
        unimplemented!("CL_KeyEvent in qcommon's tests")
    }
    unsafe fn char_event(&self, _key: c_int) {
        unimplemented!("CL_CharEvent in qcommon's tests")
    }
    unsafe fn mouse_event(&self, _dx: c_int, _dy: c_int, _time: c_int) {
        unimplemented!("CL_MouseEvent in qcommon's tests")
    }
    unsafe fn joystick_event(&self, _axis: c_int, _value: c_int, _time: c_int) {
        unimplemented!("CL_JoystickEvent in qcommon's tests")
    }
    unsafe fn packet_event(&self, _from: netadr_t, _msg: *mut msg_t) {
        unimplemented!("CL_PacketEvent in qcommon's tests")
    }
    unsafe fn init_key_commands(&self) {
        unimplemented!("CL_InitKeyCommands in qcommon's tests")
    }
    unsafe fn start_hunk_users(&self) {
        unimplemented!("CL_StartHunkUsers in qcommon's tests")
    }
    unsafe fn cd_key_validate(&self, _key: *const c_char, _checksum: *const c_char) -> bool {
        true
    }
    unsafe fn shutdown_cgame(&self) {}
    unsafe fn shutdown_ui(&self) {}
    unsafe fn cin_close_all_videos(&self) {}
    unsafe fn ui_uses_unique_cd_key(&self) -> bool {
        false
    }
    unsafe fn key_write_bindings(&self, _f: fileHandle_t) {
        unimplemented!("Key_WriteBindings in qcommon's tests")
    }
    unsafe fn game_command(&self) -> bool {
        CL_GameCommand() != 0
    }
    unsafe fn ui_game_command(&self) -> bool {
        UI_GameCommand() != 0
    }
    unsafe fn forward_command_to_server(&self, string: *const c_char) {
        CL_ForwardCommandToServer(string)
    }
    unsafe fn clear_sound_buffer(&self) {}
    unsafe fn shownet(&self) -> c_int {
        (*cl_shownet).integer
    }
}

impl Server for TestHost {
    unsafe fn init(&self) {
        unimplemented!("SV_Init in qcommon's tests")
    }
    unsafe fn shutdown(&self, _finalmsg: *const c_char) {
        die()
    }
    unsafe fn frame(&self, _msec: c_int) {
        unimplemented!("SV_Frame in qcommon's tests")
    }
    unsafe fn packet_event(&self, _from: netadr_t, _msg: *mut msg_t) {
        unimplemented!("SV_PacketEvent in qcommon's tests")
    }
    unsafe fn shutdown_game_progs(&self) {}
    unsafe fn game_command(&self) -> bool {
        SV_GameCommand() != 0
    }
    unsafe fn bot_draw_debug_polygons(&self, draw_poly: DrawPoly, value: c_int) {
        BotDrawDebugPolygons(draw_poly, value)
    }
    unsafe fn pc_add_global_define(&self, _string: *mut c_char) -> c_int {
        unimplemented!("in qcommon's tests: PC_AddGlobalDefine")
    }
    unsafe fn pc_load_source_handle(&self, _filename: *const c_char) -> c_int {
        unimplemented!("in qcommon's tests: PC_LoadSourceHandle")
    }
    unsafe fn pc_free_source_handle(&self, _handle: c_int) -> c_int {
        unimplemented!("in qcommon's tests: PC_FreeSourceHandle")
    }
    unsafe fn pc_read_token_handle(&self, _handle: c_int, _pc_token: *mut q3types::pc_token_t) -> c_int {
        unimplemented!("in qcommon's tests: PC_ReadTokenHandle")
    }
    unsafe fn pc_source_file_and_line(&self, _handle: c_int, _filename: *mut c_char, _line: *mut c_int) -> c_int {
        unimplemented!("in qcommon's tests: PC_SourceFileAndLine")
    }
}

impl Devices for TestHost {
    unsafe fn in_init(&self) {
        unimplemented!("IN_Init in qcommon's tests")
    }
    unsafe fn in_frame(&self) {
        unimplemented!("IN_Frame in qcommon's tests")
    }
    unsafe fn in_shutdown(&self) {
        unimplemented!("IN_Shutdown in qcommon's tests")
    }
    unsafe fn send_key_events(&self) {
        unimplemented!("Sys_SendKeyEvents in qcommon's tests")
    }
    unsafe fn glimp_shutdown(&self) {
        unimplemented!("GLimp_Shutdown in qcommon's tests")
    }
    unsafe fn snddma_init(&self) -> bool {
        unimplemented!("SNDDMA_Init in qcommon's tests")
    }
    unsafe fn snddma_get_dma_pos(&self) -> c_int {
        unimplemented!("SNDDMA_GetDMAPos in qcommon's tests")
    }
    unsafe fn snddma_shutdown(&self) {
        unimplemented!("SNDDMA_Shutdown in qcommon's tests")
    }
    unsafe fn snddma_begin_painting(&self) {
        unimplemented!("SNDDMA_BeginPainting in qcommon's tests")
    }
    unsafe fn snddma_submit(&self) {
        unimplemented!("SNDDMA_Submit in qcommon's tests")
    }
}
