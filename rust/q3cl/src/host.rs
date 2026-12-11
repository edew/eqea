//! The client as qcommon calls it: q3host's Client, implemented by the
//! client's functions. quake3 installs [`CLIENT`].
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, c_uint};

use crate::shared::{fileHandle_t, msg_t, netadr_t};
use crate::{cl_cgame, cl_cin, cl_console, cl_input, cl_keys, cl_main, cl_ui, snd_dma};

/// q3cl's client
pub struct Cl;

pub static CLIENT: Cl = Cl;

impl qcommon::host::Client for Cl {
    fn is_dedicated(&self) -> bool {
        false
    }
    unsafe fn init(&self) -> ComResult<()> {
        cl_main::CL_Init()
    }
    unsafe fn shutdown(&self) -> ComResult<()> {
        cl_main::CL_Shutdown()
    }
    unsafe fn frame(&self, msec: c_int) -> ComResult<()> {
        cl_main::CL_Frame(msec)
    }
    unsafe fn console_print(&self, text: *mut c_char) {
        cl_console::CL_ConsolePrint(text)
    }
    unsafe fn disconnect(&self, show_main_menu: bool) -> ComResult<()> {
        cl_main::CL_Disconnect(show_main_menu as c_int)
    }
    unsafe fn flush_memory(&self) -> ComResult<()> {
        cl_main::CL_FlushMemory()
    }
    unsafe fn map_loading(&self) -> ComResult<()> {
        cl_main::CL_MapLoading()
    }
    unsafe fn shutdown_all(&self) -> ComResult<()> {
        cl_main::CL_ShutdownAll()
    }
    unsafe fn key_event(&self, key: c_int, down: bool, time: c_uint) -> ComResult<()> {
        cl_keys::CL_KeyEvent(key, down as c_int, time)
    }
    unsafe fn char_event(&self, key: c_int) -> ComResult<()> {
        cl_keys::CL_CharEvent(key)
    }
    unsafe fn mouse_event(&self, dx: c_int, dy: c_int, time: c_int) -> ComResult<()> {
        cl_input::CL_MouseEvent(dx, dy, time)
    }
    unsafe fn joystick_event(&self, axis: c_int, value: c_int, time: c_int) -> ComResult<()> {
        cl_input::CL_JoystickEvent(axis, value, time)
    }
    unsafe fn packet_event(&self, from: netadr_t, msg: *mut msg_t) -> ComResult<()> {
        cl_main::CL_PacketEvent(from, msg)
    }
    unsafe fn init_key_commands(&self) {
        cl_keys::CL_InitKeyCommands()
    }
    unsafe fn start_hunk_users(&self) -> ComResult<()> {
        cl_main::CL_StartHunkUsers()
    }
    unsafe fn cd_key_validate(&self, key: *const c_char, checksum: *const c_char) -> bool {
        cl_main::CL_CDKeyValidate(key, checksum) != 0
    }
    unsafe fn shutdown_cgame(&self) -> ComResult<()> {
        cl_cgame::CL_ShutdownCGame()
    }
    unsafe fn shutdown_ui(&self) -> ComResult<()> {
        cl_ui::CL_ShutdownUI()
    }
    unsafe fn cin_close_all_videos(&self) -> ComResult<()> {
        cl_cin::CIN_CloseAllVideos()
    }
    unsafe fn ui_uses_unique_cd_key(&self) -> ComResult<bool> {
        Ok(cl_ui::UI_usesUniqueCDKey()? != 0)
    }
    unsafe fn key_write_bindings(&self, f: fileHandle_t) -> ComResult<()> {
        cl_keys::Key_WriteBindings(f)
    }
    unsafe fn game_command(&self) -> ComResult<bool> {
        Ok(cl_cgame::CL_GameCommand()? != 0)
    }
    unsafe fn ui_game_command(&self) -> ComResult<bool> {
        Ok(cl_ui::UI_GameCommand()? != 0)
    }
    unsafe fn forward_command_to_server(&self, string: *const c_char) -> ComResult<()> {
        cl_main::CL_ForwardCommandToServer(string)
    }
    unsafe fn clear_sound_buffer(&self) {
        snd_dma::S_ClearSoundBuffer()
    }
    unsafe fn shownet(&self) -> c_int {
        cl_main::cl_shownet.try_get().map_or(0, |c| c.integer())
    }
    unsafe fn key_catchers(&self) -> c_int {
        cl_main::client!().cls.keyCatchers
    }
}
