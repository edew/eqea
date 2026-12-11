//! The server as qcommon calls it: q3host's Server, implemented by the
//! server's functions. Both executables install [`SERVER`]; q3sv's tests
//! install it too, beside the test platform and client.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, CStr};

use q3types::{msg_t, netadr_t, pc_token_t, MAX_QPATH};

use crate::{sv_bot, sv_game, sv_init, sv_main};

/// q3sv's server
pub struct Sv;

pub static SERVER: Sv = Sv;

impl qcommon::host::Server for Sv {
    unsafe fn init(&self) -> ComResult<()> {
        sv_init::SV_Init()
    }
    unsafe fn shutdown(&self, finalmsg: *const c_char) -> ComResult<()> {
        sv_init::SV_Shutdown(finalmsg as *mut c_char)
    }
    unsafe fn frame(&self, msec: c_int) -> ComResult<()> {
        sv_main::SV_Frame(msec)
    }
    unsafe fn packet_event(&self, from: netadr_t, msg: *mut msg_t) -> ComResult<()> {
        sv_main::SV_PacketEvent(from, msg)
    }
    unsafe fn shutdown_game_progs(&self) -> ComResult<()> {
        sv_game::SV_ShutdownGameProgs()
    }
    unsafe fn game_command(&self) -> ComResult<bool> {
        Ok(sv_game::SV_GameCommand()? != 0)
    }
    unsafe fn bot_draw_debug_polygons(&self, draw_poly: qcommon::host::DrawPoly, value: c_int) -> ComResult<()> {
        sv_bot::BotDrawDebugPolygons(draw_poly, value)
    }
    unsafe fn pc_add_global_define(&self, string: *mut c_char) -> c_int {
        sv_game::botlib().PC_AddGlobalDefine(CStr::from_ptr(string))
    }
    unsafe fn pc_load_source_handle(&self, filename: *const c_char) -> c_int {
        sv_game::botlib().PC_LoadSourceHandle(CStr::from_ptr(filename))
    }
    unsafe fn pc_free_source_handle(&self, handle: c_int) -> c_int {
        sv_game::botlib().PC_FreeSourceHandle(handle)
    }
    unsafe fn pc_read_token_handle(&self, handle: c_int, pc_token: *mut pc_token_t) -> c_int {
        sv_game::botlib().PC_ReadTokenHandle(handle, &mut *pc_token)
    }
    unsafe fn pc_source_file_and_line(&self, handle: c_int, filename: *mut c_char, line: *mut c_int) -> c_int {
        // the callers' filename is MAX_QPATH long
        sv_game::botlib().PC_SourceFileAndLine(
            handle,
            std::slice::from_raw_parts_mut(filename, MAX_QPATH as usize),
            &mut *line,
        )
    }
}
