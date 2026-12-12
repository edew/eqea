//! The server as qcommon calls it: q3host's Server, implemented by the
//! server's functions. Both executables install [`SERVER`]; q3sv's tests
//! install it too, beside the test platform and client. Each method is an
//! entry point: it enters the server's state itself.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::error::ComResult;
use std::ffi::{c_int, CStr, CString};

use q3types::{msg_t, netadr_t, pc_token_t, MAX_QPATH};

use crate::state::enter;
use crate::{sv_bot, sv_game, sv_init, sv_main};

/// q3sv's server
pub struct Sv;

pub static SERVER: Sv = Sv;

impl qcommon::host::Server for Sv {
    fn init(&self) -> ComResult<()> {
        sv_init::SV_Init(&mut enter())
    }
    fn shutdown(&self, finalmsg: Option<&CStr>) -> ComResult<()> {
        sv_init::SV_Shutdown(&mut enter(), finalmsg)
    }
    fn frame(&self, msec: c_int) -> ComResult<()> {
        sv_main::SV_Frame(&mut enter(), msec)
    }
    fn packet_event(&self, from: netadr_t, msg: &mut msg_t) -> ComResult<()> {
        sv_main::SV_PacketEvent(&mut enter(), from, msg)
    }
    fn shutdown_game_progs(&self) -> ComResult<()> {
        sv_game::SV_ShutdownGameProgs(&mut enter())
    }
    fn game_command(&self) -> ComResult<bool> {
        Ok(sv_game::SV_GameCommand(&mut enter())? != 0)
    }
    fn bot_draw_debug_polygons(&self, draw_poly: Option<qcommon::host::DrawPoly<'_>>, value: c_int) -> ComResult<()> {
        sv_bot::BotDrawDebugPolygons(&mut enter(), draw_poly, value)
    }
    fn state_hash(&self) -> u64 {
        crate::statehash::state_hash(&enter())
    }
    fn pc_add_global_define(&self, string: &CStr) -> c_int {
        sv_game::botlib().PC_AddGlobalDefine(string)
    }
    fn pc_load_source_handle(&self, filename: &CStr) -> c_int {
        sv_game::botlib().PC_LoadSourceHandle(filename)
    }
    fn pc_free_source_handle(&self, handle: c_int) -> c_int {
        sv_game::botlib().PC_FreeSourceHandle(handle)
    }
    fn pc_read_token_handle(&self, handle: c_int) -> Option<pc_token_t> {
        let mut token = pc_token_t::default();
        (sv_game::botlib().PC_ReadTokenHandle(handle, &mut token) != 0).then_some(token)
    }
    fn pc_source_file_and_line(&self, handle: c_int) -> Option<(CString, c_int)> {
        // the callers' filename is MAX_QPATH long
        let mut filename = [0; MAX_QPATH as usize];
        let mut line = 0;
        (sv_game::botlib().PC_SourceFileAndLine(handle, &mut filename, &mut line) != 0)
            .then(|| (q3core::cstr_raw::cstr(&filename).to_owned(), line))
    }
}
