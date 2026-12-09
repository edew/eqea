//! support.c as q3host's platform and client: what qcommon and the port's
//! server call upward in a q3sv test binary goes to the same C functions
//! the oracle server calls by name, so both sides log the same things.
//! q3sv's tests install it with q3sv's own server ([`host_with`]).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_uint, c_void};

use qcommon::host::{Client, Devices, Host, Platform, Server, SyscallFn, VmMainFn};
use qcommon::sys::{fileHandle_t, msg_t, netadr_t, sysEvent_t};

extern "C" {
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
    fn NET_Sleep(msec: c_int);
    fn Sys_LoadDll(name: *const c_char, fqpath: *mut c_char, entry_point: *mut VmMainFn, systemcalls: SyscallFn)
        -> *mut c_void;
    fn Sys_UnloadDll(handle: *mut c_void);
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

    fn CL_ConsolePrint(text: *mut c_char);
    fn CL_MapLoading();
    fn CL_ShutdownAll();
    fn CL_Disconnect(show_main_menu: c_int);
    fn CL_FlushMemory();
    fn CL_Shutdown();
    fn CL_CDKeyValidate(key: *const c_char, checksum: *const c_char) -> c_int;
    fn CL_Init();
    fn CL_Frame(msec: c_int);
    fn CL_KeyEvent(key: c_int, down: c_int, time: c_uint);
    fn CL_CharEvent(key: c_int);
    fn CL_MouseEvent(dx: c_int, dy: c_int, time: c_int);
    fn CL_JoystickEvent(axis: c_int, value: c_int, time: c_int);
    fn CL_PacketEvent(from: netadr_t, msg: *mut msg_t);
    fn CL_InitKeyCommands();
    fn CL_StartHunkUsers();
    fn CL_ShutdownCGame();
    fn CL_ShutdownUI();
    fn CIN_CloseAllVideos();
    fn UI_usesUniqueCDKey() -> c_int;
    fn Key_WriteBindings(f: fileHandle_t);
    fn CL_GameCommand() -> c_int;
    fn CL_ForwardCommandToServer(string: *const c_char);
    fn S_ClearSoundBuffer();
    fn UI_GameCommand() -> c_int;
}

/// support.c
pub struct Support;

pub static SUPPORT: Support = Support;

/// A host of support.c and `server`
pub const fn host_with(server: &'static dyn Server) -> Host {
    Host { platform: &SUPPORT, client: &SUPPORT, server, devices: &SUPPORT, renderer: None }
}

impl Platform for Support {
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
        unimplemented!("Sys_ShowIP in q3sv's tests")
    }
    unsafe fn net_sleep(&self, msec: c_int) {
        NET_Sleep(msec)
    }
    unsafe fn snap_vector(&self, v: *mut f32) {
        Sys_SnapVector(v)
    }
    unsafe fn get_clipboard_data(&self) -> *mut c_char {
        unimplemented!("Sys_GetClipboardData in q3sv's tests")
    }
    unsafe fn begin_profiling(&self) {
        unimplemented!("Sys_BeginProfiling in q3sv's tests")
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

impl Client for Support {
    fn is_dedicated(&self) -> bool {
        false
    }
    unsafe fn init(&self) {
        CL_Init()
    }
    unsafe fn shutdown(&self) {
        CL_Shutdown()
    }
    unsafe fn frame(&self, msec: c_int) {
        CL_Frame(msec)
    }
    unsafe fn console_print(&self, text: *mut c_char) {
        CL_ConsolePrint(text)
    }
    unsafe fn disconnect(&self, show_main_menu: bool) {
        CL_Disconnect(show_main_menu as c_int)
    }
    unsafe fn flush_memory(&self) {
        CL_FlushMemory()
    }
    unsafe fn map_loading(&self) {
        CL_MapLoading()
    }
    unsafe fn shutdown_all(&self) {
        CL_ShutdownAll()
    }
    unsafe fn key_event(&self, key: c_int, down: bool, time: c_uint) {
        CL_KeyEvent(key, down as c_int, time)
    }
    unsafe fn char_event(&self, key: c_int) {
        CL_CharEvent(key)
    }
    unsafe fn mouse_event(&self, dx: c_int, dy: c_int, time: c_int) {
        CL_MouseEvent(dx, dy, time)
    }
    unsafe fn joystick_event(&self, axis: c_int, value: c_int, time: c_int) {
        CL_JoystickEvent(axis, value, time)
    }
    unsafe fn packet_event(&self, from: netadr_t, msg: *mut msg_t) {
        CL_PacketEvent(from, msg)
    }
    unsafe fn init_key_commands(&self) {
        CL_InitKeyCommands()
    }
    unsafe fn start_hunk_users(&self) {
        CL_StartHunkUsers()
    }
    unsafe fn cd_key_validate(&self, key: *const c_char, checksum: *const c_char) -> bool {
        CL_CDKeyValidate(key, checksum) != 0
    }
    unsafe fn shutdown_cgame(&self) {
        CL_ShutdownCGame()
    }
    unsafe fn shutdown_ui(&self) {
        CL_ShutdownUI()
    }
    unsafe fn cin_close_all_videos(&self) {
        CIN_CloseAllVideos()
    }
    unsafe fn ui_uses_unique_cd_key(&self) -> bool {
        UI_usesUniqueCDKey() != 0
    }
    unsafe fn key_write_bindings(&self, f: fileHandle_t) {
        Key_WriteBindings(f)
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
    unsafe fn clear_sound_buffer(&self) {
        S_ClearSoundBuffer()
    }
    unsafe fn shownet(&self) -> c_int {
        0
    }
}

impl Devices for Support {
    unsafe fn in_init(&self) {
        unimplemented!("in_init in q3sv's tests")
    }
    unsafe fn in_frame(&self) {
        unimplemented!("in_frame in q3sv's tests")
    }
    unsafe fn in_shutdown(&self) {
        unimplemented!("in_shutdown in q3sv's tests")
    }
    unsafe fn send_key_events(&self) {
        unimplemented!("send_key_events in q3sv's tests")
    }
    unsafe fn glimp_shutdown(&self) {
        unimplemented!("glimp_shutdown in q3sv's tests")
    }
    unsafe fn snddma_init(&self) -> bool {
        unimplemented!("SNDDMA_Init in q3sv's tests")
    }
    unsafe fn snddma_get_dma_pos(&self) -> c_int {
        unimplemented!("SNDDMA_GetDMAPos in q3sv's tests")
    }
    unsafe fn snddma_shutdown(&self) {
        unimplemented!("snddma_shutdown in q3sv's tests")
    }
    unsafe fn snddma_begin_painting(&self) {
        unimplemented!("snddma_begin_painting in q3sv's tests")
    }
    unsafe fn snddma_submit(&self) {
        unimplemented!("snddma_submit in q3sv's tests")
    }
}
