//! What qcommon calls upward: q3host's traits and accessors, re-exported.
//! The executable installs its host before Com_Init (q3host::install).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

pub use q3host::{
    client, install, installed, is_dedicated, platform, server, Client, Devices, DrawPoly, Host, Platform, Renderer,
    Server, SyscallFn, VmMainFn,
};

/// The platform layer and the null client under the C's names, resolved by
/// the linker as before the host existed: what the executables install
/// until q3platform and q3null implement q3host's traits (transitional).
/// Only what qcommon itself called by name is forwarded.
pub mod linked {
    use std::ffi::{c_char, c_int, c_uint, c_void};

    use super::{SyscallFn, VmMainFn};
    use crate::sys::{fileHandle_t, msg_t, netadr_t, sysEvent_t};

    extern "C" {
        /// 1 in q3ded, 0 in quake3: defined by the q3server and q3client crates
        static Q3_DEDICATED_BUILD: c_int;

        fn Sys_Print(msg: *const c_char);
        fn Sys_Error(error: *const c_char, ...) -> !;
        fn Sys_Quit() -> !;
        fn Sys_Milliseconds() -> c_int;
        fn Sys_GetEvent() -> sysEvent_t;
        fn Sys_Init();
        fn Sys_ShowConsole(level: c_int, quit_on_close: c_int);
        fn Sys_DefaultInstallPath() -> *mut c_char;
        fn Sys_DefaultHomePath() -> *mut c_char;
        fn Sys_Mkdir(path: *const c_char);
        fn Sys_ListFiles(
            directory: *const c_char,
            extension: *const c_char,
            filter: *mut c_char,
            numfiles: *mut c_int,
            wantsubs: c_int,
        ) -> *mut *mut c_char;
        fn Sys_FreeFileList(list: *mut *mut c_char);
        fn Sys_SendPacket(length: c_int, data: *const c_void, to: netadr_t);
        fn Sys_StringToAdr(s: *const c_char, a: *mut netadr_t) -> c_int;
        fn Sys_LoadDll(
            name: *const c_char,
            fqpath: *mut c_char,
            entry_point: *mut VmMainFn,
            systemcalls: SyscallFn,
        ) -> *mut c_void;
        fn Sys_UnloadDll(handle: *mut c_void);

        fn CL_Init();
        fn CL_Shutdown();
        fn CL_Frame(msec: c_int);
        fn CL_ConsolePrint(text: *mut c_char);
        fn CL_Disconnect(show_main_menu: c_int);
        fn CL_FlushMemory();
        fn CL_KeyEvent(key: c_int, down: c_int, time: c_uint);
        fn CL_CharEvent(key: c_int);
        fn CL_MouseEvent(dx: c_int, dy: c_int, time: c_int);
        fn CL_JoystickEvent(axis: c_int, value: c_int, time: c_int);
        fn CL_PacketEvent(from: netadr_t, msg: *mut msg_t);
        fn CL_InitKeyCommands();
        fn CL_StartHunkUsers();
        fn CL_CDKeyValidate(key: *const c_char, checksum: *const c_char) -> c_int;
        fn CL_ShutdownCGame();
        fn CL_ShutdownUI();
        fn CIN_CloseAllVideos();
        fn UI_usesUniqueCDKey() -> c_int;
        fn Key_WriteBindings(f: fileHandle_t);
        fn CL_GameCommand() -> c_int;
        fn UI_GameCommand() -> c_int;
        fn CL_ForwardCommandToServer(string: *const c_char);
        fn S_ClearSoundBuffer();
        static mut cl_shownet: *mut crate::sys::cvar_t;

    }

    pub struct Linked;
    pub static LINKED: Linked = Linked;

    impl super::Devices for Linked {
        unsafe fn in_init(&self) {
            unimplemented!("IN_Init")
        }
        unsafe fn in_frame(&self) {
            unimplemented!("IN_Frame")
        }
        unsafe fn in_shutdown(&self) {
            unimplemented!("IN_Shutdown")
        }
        unsafe fn send_key_events(&self) {
            unimplemented!("Sys_SendKeyEvents")
        }
        unsafe fn glimp_shutdown(&self) {
            unimplemented!("GLimp_Shutdown")
        }
        unsafe fn snddma_init(&self) -> bool {
            unimplemented!("SNDDMA_Init")
        }
        unsafe fn snddma_get_dma_pos(&self) -> c_int {
            unimplemented!("SNDDMA_GetDMAPos")
        }
        unsafe fn snddma_shutdown(&self) {
            unimplemented!("SNDDMA_Shutdown")
        }
        unsafe fn snddma_begin_painting(&self) {
            unimplemented!("SNDDMA_BeginPainting")
        }
        unsafe fn snddma_submit(&self) {
            unimplemented!("SNDDMA_Submit")
        }
    }

    impl super::Platform for Linked {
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
        unsafe fn is_lan_address(&self, _adr: netadr_t) -> bool {
            unimplemented!("Sys_IsLANAddress: install a host")
        }
        unsafe fn show_ip(&self) {
            unimplemented!("Sys_ShowIP: install a host")
        }
        unsafe fn net_sleep(&self, msec: c_int) {
            unimplemented!("NET_Sleep({msec}): install a host")
        }
        unsafe fn snap_vector(&self, v: *mut f32) {
            unimplemented!("Sys_SnapVector({v:?}): install a host")
        }
        unsafe fn get_clipboard_data(&self) -> *mut c_char {
            unimplemented!("Sys_GetClipboardData: install a host")
        }
        unsafe fn begin_profiling(&self) {
            unimplemented!("Sys_BeginProfiling: install a host")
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

    impl super::Client for Linked {
        fn is_dedicated(&self) -> bool {
            unsafe { Q3_DEDICATED_BUILD != 0 }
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
            unimplemented!("CL_MapLoading: install a host")
        }
        unsafe fn shutdown_all(&self) {
            unimplemented!("CL_ShutdownAll: install a host")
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
            let c = cl_shownet;
            if c.is_null() {
                0
            } else {
                (*c).integer
            }
        }
    }
}

/// The transitional host's parts, for an executable to put together with
/// the client and server it has.
pub use linked::LINKED;
