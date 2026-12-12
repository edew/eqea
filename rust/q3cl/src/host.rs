//! The client as qcommon calls it: q3host's Client, implemented by the
//! client's functions. quake3 installs [`CLIENT`].
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::error::ComResult;
use std::ffi::{c_int, c_uint, CStr};

use crate::shared::{fileHandle_t, msg_t, netadr_t};
use crate::types::{enter, mirror_key_catchers};
use crate::{cl_cgame, cl_cin, cl_console, cl_input, cl_keys, cl_main, cl_ui, snd_dma};

/// q3cl's client
pub struct Cl;

pub static CLIENT: Cl = Cl;

impl qcommon::host::Client for Cl {
    fn is_dedicated(&self) -> bool {
        false
    }
    fn init(&self) -> ComResult<()> {
        cl_main::CL_Init()
    }
    fn shutdown(&self) -> ComResult<()> {
        cl_main::CL_Shutdown()
    }
    fn frame(&self, msec: c_int) -> ComResult<()> {
        crate::statehash::begin_frame();
        cl_main::CL_Frame(msec)
    }
    fn console_print(&self, text: &CStr) {
        cl_console::CL_ConsolePrint(text)
    }
    fn disconnect(&self, show_main_menu: bool) -> ComResult<()> {
        cl_main::CL_Disconnect(show_main_menu)
    }
    fn flush_memory(&self) -> ComResult<()> {
        cl_main::CL_FlushMemory()
    }
    fn map_loading(&self) -> ComResult<()> {
        cl_main::CL_MapLoading()
    }
    fn shutdown_all(&self) -> ComResult<()> {
        cl_main::CL_ShutdownAll()
    }
    fn key_event(&self, key: c_int, down: bool, time: c_uint) -> ComResult<()> {
        cl_keys::CL_KeyEvent(key, down as c_int, time)
    }
    fn char_event(&self, key: c_int) -> ComResult<()> {
        cl_keys::CL_CharEvent(key)
    }
    fn mouse_event(&self, dx: c_int, dy: c_int, time: c_int) -> ComResult<()> {
        cl_input::CL_MouseEvent(&mut enter(), dx, dy, time)
    }
    fn joystick_event(&self, axis: c_int, value: c_int, time: c_int) -> ComResult<()> {
        cl_input::CL_JoystickEvent(&mut enter(), axis, value, time)
    }
    fn packet_event(&self, from: netadr_t, msg: &mut msg_t) -> ComResult<()> {
        cl_main::CL_PacketEvent(from, msg)
    }
    fn init_key_commands(&self) {
        cl_keys::CL_InitKeyCommands()
    }
    fn start_hunk_users(&self) -> ComResult<()> {
        cl_main::CL_StartHunkUsers()
    }
    fn cd_key_validate(&self, key: &CStr, checksum: &CStr) -> bool {
        cl_main::CL_CDKeyValidate(key, Some(checksum))
    }
    fn shutdown_cgame(&self) -> ComResult<()> {
        cl_cgame::CL_ShutdownCGame(&mut enter())
    }
    fn shutdown_ui(&self) -> ComResult<()> {
        cl_ui::CL_ShutdownUI(&mut enter())
    }
    fn cin_close_all_videos(&self) -> ComResult<()> {
        cl_cin::CIN_CloseAllVideos()
    }
    fn ui_uses_unique_cd_key(&self) -> ComResult<bool> {
        cl_ui::UI_usesUniqueCDKey(&mut enter()).map(|v| v != 0)
    }
    fn key_write_bindings(&self, f: fileHandle_t) -> ComResult<()> {
        cl_keys::Key_WriteBindings(f)
    }
    fn game_command(&self) -> ComResult<bool> {
        cl_cgame::CL_GameCommand(&mut enter())
    }
    fn ui_game_command(&self) -> ComResult<bool> {
        cl_ui::UI_GameCommand(&mut enter()).map(|v| v != 0)
    }
    fn forward_command_to_server(&self, string: &CStr) -> ComResult<()> {
        cl_main::CL_ForwardCommandToServer(string)
    }
    fn clear_sound_buffer(&self) {
        snd_dma::S_ClearSoundBuffer()
    }
    fn shownet(&self) -> c_int {
        cl_main::cl_shownet.try_get().map_or(0, |c| c.integer())
    }
    fn key_catchers(&self) -> c_int {
        mirror_key_catchers()
    }
    fn state_hash(&self) -> u64 {
        crate::statehash::state_hash(&enter())
    }
}
