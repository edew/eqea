//! The client as the engine above it (q3engine) calls it: plain functions.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::error::ComResult;
use std::ffi::{c_int, c_uint, CStr};

use crate::shared::{fileHandle_t, msg_t, netadr_t};
use crate::types::{enter};
use crate::{cl_cgame, cl_cin, cl_console, cl_input, cl_keys, cl_main, cl_ui, snd_dma};

pub fn init() -> ComResult<()> {
    cl_main::CL_Init()
}

pub fn shutdown() -> ComResult<()> {
    cl_main::CL_Shutdown()
}

pub fn frame(msec: c_int) -> ComResult<()> {
    crate::statehash::begin_frame();
    cl_main::CL_Frame(msec)
}

pub fn console_print(text: &CStr) {
    cl_console::CL_ConsolePrint(text)
}

pub fn disconnect(show_main_menu: bool) -> ComResult<()> {
    cl_main::CL_Disconnect(show_main_menu)
}

pub fn flush_memory() -> ComResult<()> {
    cl_main::CL_FlushMemory()
}

pub fn map_loading() -> ComResult<()> {
    cl_main::CL_MapLoading()
}

pub fn shutdown_all() -> ComResult<()> {
    cl_main::CL_ShutdownAll()
}

pub fn key_event(key: c_int, down: bool, time: c_uint) -> ComResult<()> {
    cl_keys::CL_KeyEvent(key, down as c_int, time)
}

pub fn char_event(key: c_int) -> ComResult<()> {
    cl_keys::CL_CharEvent(key)
}

pub fn mouse_event(dx: c_int, dy: c_int, time: c_int) -> ComResult<()> {
    cl_input::CL_MouseEvent(&mut enter(), dx, dy, time)
}

pub fn joystick_event(axis: c_int, value: c_int, time: c_int) -> ComResult<()> {
    cl_input::CL_JoystickEvent(&mut enter(), axis, value, time)
}

pub fn packet_event(from: netadr_t, msg: &mut msg_t) -> ComResult<()> {
    cl_main::CL_PacketEvent(from, msg)
}

pub fn init_key_commands() {
    cl_keys::CL_InitKeyCommands()
}

pub fn start_hunk_users() -> ComResult<()> {
    cl_main::CL_StartHunkUsers()
}

pub fn ui_uses_unique_cd_key() -> ComResult<bool> {
    cl_ui::UI_usesUniqueCDKey(&mut enter()).map(|v| v != 0)
}

pub fn key_write_bindings(f: fileHandle_t) -> ComResult<()> {
    cl_keys::Key_WriteBindings(f)
}

pub fn game_command() -> ComResult<bool> {
    cl_cgame::CL_GameCommand(&mut enter())
}

pub fn ui_game_command() -> ComResult<bool> {
    cl_ui::UI_GameCommand(&mut enter()).map(|v| v != 0)
}

pub fn forward_command_to_server(string: &CStr) -> ComResult<()> {
    cl_main::CL_ForwardCommandToServer(string)
}

pub fn clear_sound_buffer() {
    snd_dma::S_ClearSoundBuffer()
}

pub fn state_hash() -> u64 {
    crate::statehash::state_hash(&enter())
}

pub fn state_dump() -> Vec<(String, String)> {
    crate::statehash::state_dump(&enter())
}

/// A replay went live: the sound device has gone on
pub fn went_live() {
    snd_dma::S_Resync();
}

/// The engine was put back to an earlier copy of itself, about to replay
/// forward: the sound device's play position is not the one the mixer last saw
pub fn restored() {
    snd_dma::S_Resync();
}

/// Whether the client is connected to a server in another process (a state
/// that cannot be put back to an earlier one: the peer has moved on)
pub fn is_remote() -> bool {
    let g = enter();
    g.cls.state >= crate::shared::CA_CONNECTING
        && g.cls.state != crate::shared::CA_CINEMATIC
        && g.clc.demoplaying == 0
        && qcommon::common::com_sv_running.get().integer() == 0
}
