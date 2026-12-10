//! be_aas_debug.c: the debug lines the movement code and the reachability
//! compiler draw through the engine. The C's drawing of faces, areas,
//! reachabilities and floods (`AAS_Show*`, `AAS_Draw*`, `AAS_FloodAreas`)
//! is reachable only from `BotExportTest`, which returns 0, so the port
//! leaves it out.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::c_int;

use crate::shared::*;
use crate::be_aas_main::AasWorld;

const MAX_DEBUGLINES: usize = 1024;


pub(crate) unsafe fn AAS_DebugLine(start: *mut f32, end: *mut f32, color: c_int, aasworld: &mut AasWorld) {
    for line in 0..MAX_DEBUGLINES {
        if aasworld.debuglines[line] == 0 {
            aasworld.debuglines[line] = botimport().DebugLineCreate();
            aasworld.debuglinevisible[line] = qfalse;
            aasworld.numdebuglines = aasworld.numdebuglines.wrapping_add(1);
        }
        if aasworld.debuglinevisible[line] == 0 {
            botimport().DebugLineShow(aasworld.debuglines[line], start, end, color);
            aasworld.debuglinevisible[line] = qtrue;
            return;
        }
    }
}

pub(crate) unsafe fn AAS_PermanentLine(start: *mut f32, end: *mut f32, color: c_int) {
    let line = botimport().DebugLineCreate();
    botimport().DebugLineShow(line, start, end, color);
}

