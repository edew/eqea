//! The server as the engine above it (q3engine) and the client call it: plain
//! functions. Each is an entry point: it enters the server's state itself.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::error::ComResult;
use std::ffi::{c_int, CStr, CString};

use q3types::{msg_t, netadr_t, pc_token_t, MAX_QPATH};

use crate::state::enter;
use crate::{sv_bot, sv_game, sv_init, sv_main};

pub fn init() -> ComResult<()> {
    sv_init::SV_Init(&mut enter())
}

pub fn shutdown(finalmsg: Option<&CStr>) -> ComResult<()> {
    sv_init::SV_Shutdown(&mut enter(), finalmsg)
}

pub fn frame(msec: c_int) -> ComResult<()> {
    sv_main::SV_Frame(&mut enter(), msec)
}

pub fn packet_event(from: netadr_t, msg: &mut msg_t) -> ComResult<()> {
    sv_main::SV_PacketEvent(&mut enter(), from, msg)
}

pub fn game_command() -> ComResult<bool> {
    Ok(sv_game::SV_GameCommand(&mut enter())? != 0)
}

pub fn bot_draw_debug_polygons(draw_poly: Option<qcommon::host::DrawPoly<'_>>, value: c_int) -> ComResult<()> {
    sv_bot::BotDrawDebugPolygons(&mut enter(), draw_poly, value)
}

pub fn state_hash() -> u64 {
    crate::statehash::state_hash(&enter())
}

pub fn state_dump() -> Vec<(String, String)> {
    crate::statehash::state_dump(&enter())
}

pub fn pc_add_global_define(string: &CStr) -> c_int {
    sv_game::botlib().PC_AddGlobalDefine(string)
}

pub fn pc_load_source_handle(filename: &CStr) -> c_int {
    sv_game::botlib().PC_LoadSourceHandle(filename)
}

pub fn pc_free_source_handle(handle: c_int) -> c_int {
    sv_game::botlib().PC_FreeSourceHandle(handle)
}

pub fn pc_read_token_handle(handle: c_int) -> Option<pc_token_t> {
    let mut token = pc_token_t::default();
    (sv_game::botlib().PC_ReadTokenHandle(handle, &mut token) != 0).then_some(token)
}

pub fn pc_source_file_and_line(handle: c_int) -> Option<(CString, c_int)> {
    // the callers' filename is MAX_QPATH long
    let mut filename = [0; MAX_QPATH as usize];
    let mut line = 0;
    (sv_game::botlib().PC_SourceFileAndLine(handle, &mut filename, &mut line) != 0)
        .then(|| (q3core::cstr_raw::cstr(&filename).to_owned(), line))
}

/// Whether a player in another process is connected (a state that cannot be
/// put back to an earlier one: his connection has moved on)
pub fn has_remote_players() -> bool {
    use q3types::{NA_BOT, NA_LOOPBACK};
    let sv = enter();
    sv.svs.clients.iter().any(|c| c.state != 0 && c.netchan.remoteAddress.type_ != NA_LOOPBACK && c.netchan.remoteAddress.type_ != NA_BOT)
}
