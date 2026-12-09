//! null_client.c: the client functions the server and qcommon call, as
//! no-ops (CL_Init registers cl_shownet, which msg.c reads), and q3host's
//! Client made of them: [`NULL_CLIENT`], which q3ded installs.

use std::ffi::{c_char, c_int, c_uint};
use std::ptr::null_mut;

use q3types::{cvar_t, fileHandle_t, msg_t, netadr_t, CVAR_TEMP};

// qcommon's, resolved by name at link time (q3null's tests run on
// q3ref-platform's shim of it)
extern "C" {
    fn Cvar_Get(var_name: *const c_char, value: *const c_char, flags: c_int) -> *mut cvar_t;
}

pub static mut cl_shownet: *mut cvar_t = null_mut();

pub fn CL_Shutdown() {}

pub unsafe fn CL_Init() {
    cl_shownet = Cvar_Get(c"cl_shownet".as_ptr(), c"0".as_ptr(), CVAR_TEMP);
}

pub fn CL_MouseEvent(_dx: c_int, _dy: c_int, _time: c_int) {}

pub fn Key_WriteBindings(_f: c_int) {}

pub fn CL_Frame(_msec: c_int) {}

pub fn CL_PacketEvent(_from: netadr_t, _msg: *mut msg_t) {}

pub fn CL_CharEvent(_key: c_int) {}

pub fn CL_Disconnect(_showMainMenu: c_int) {}

pub fn CL_MapLoading() {}

pub fn CL_GameCommand() -> c_int {
    0 // bk001204 - non-void
}

pub fn CL_KeyEvent(_key: c_int, _down: c_int, _time: c_uint) {}

pub fn UI_GameCommand() -> c_int {
    0
}

pub fn CL_ForwardCommandToServer(_string: *const c_char) {}

pub fn CL_ConsolePrint(_txt: *mut c_char) {}

pub fn CL_JoystickEvent(_axis: c_int, _value: c_int, _time: c_int) {}

pub fn CL_InitKeyCommands() {}

pub fn CL_FlushMemory() {}

pub fn CL_StartHunkUsers() {}

// bk001119 - added new dummy for sv_init.c
pub fn CL_ShutdownAll() {}

// bk001208 - added new dummy (RC4)
pub fn CL_CDKeyValidate(_key: *const c_char, _checksum: *const c_char) -> c_int {
    1
}

/// null_client.c as q3host's Client: the dedicated server's
pub struct NullClient;

pub static NULL_CLIENT: NullClient = NullClient;

impl q3host::Client for NullClient {
    /// `DEDICATED`
    fn is_dedicated(&self) -> bool {
        true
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
    // qcommon calls the next four only in the client (`#ifndef DEDICATED`
    // in common.c): null_client.c has none of them
    unsafe fn shutdown_cgame(&self) {}
    unsafe fn shutdown_ui(&self) {}
    unsafe fn cin_close_all_videos(&self) {}
    unsafe fn ui_uses_unique_cd_key(&self) -> bool {
        false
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
        crate::null_snddma::S_ClearSoundBuffer()
    }
    unsafe fn shownet(&self) -> c_int {
        if cl_shownet.is_null() {
            0
        } else {
            (*cl_shownet).integer
        }
    }
}
