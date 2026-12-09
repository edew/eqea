//! be_aas_debug.c: the debug lines the movement code and the reachability
//! compiler draw through the engine. The C's drawing of faces, areas,
//! reachabilities and floods (`AAS_Show*`, `AAS_Draw*`, `AAS_FloodAreas`)
//! is reachable only from `BotExportTest`, which returns 0, so the port
//! leaves it out.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::c_int;

use crate::shared::*;

const MAX_DEBUGLINES: usize = 1024;

#[no_mangle]
pub static mut debuglines: [c_int; MAX_DEBUGLINES] = [0; MAX_DEBUGLINES];
#[no_mangle]
pub static mut debuglinevisible: [c_int; MAX_DEBUGLINES] = [0; MAX_DEBUGLINES];
#[no_mangle]
pub static mut numdebuglines: c_int = 0;

#[no_mangle]
pub unsafe extern "C" fn AAS_DebugLine(start: *mut f32, end: *mut f32, color: c_int) {
    for line in 0..MAX_DEBUGLINES {
        if debuglines[line] == 0 {
            debuglines[line] = (botimport.DebugLineCreate.unwrap())();
            debuglinevisible[line] = qfalse;
            numdebuglines = numdebuglines.wrapping_add(1);
        }
        if debuglinevisible[line] == 0 {
            (botimport.DebugLineShow.unwrap())(debuglines[line], start, end, color);
            debuglinevisible[line] = qtrue;
            return;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_PermanentLine(start: *mut f32, end: *mut f32, color: c_int) {
    let line = (botimport.DebugLineCreate.unwrap())();
    (botimport.DebugLineShow.unwrap())(line, start, end, color);
}

