//! ui_sparena.c: starting a single player arena.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

#[no_mangle]
pub unsafe extern "C" fn UI_SPArena_Start(arenaInfo: *const c_char) {
    let map: *mut c_char;
    let mut level: c_int;
    let n: c_int;
    let txt: *mut c_char;

    n = c_ftoi(trap_Cvar_VariableValue(c!("sv_maxclients")));
    if n < 8 {
        trap_Cvar_SetValue(c!("sv_maxclients"), 8.0);
    }

    level = atoi(Info_ValueForKey(arenaInfo, c!("num")));
    txt = Info_ValueForKey(arenaInfo, c!("special"));
    if *txt != 0 {
        if Q_stricmp(txt, c!("training")) == 0 {
            level = -4;
        } else if Q_stricmp(txt, c!("final")) == 0 {
            level = UI_GetNumSPTiers() * ARENAS_PER_TIER;
        }
    }
    trap_Cvar_SetValue(c!("ui_spSelection"), level as f32);

    map = Info_ValueForKey(arenaInfo, c!("map"));
    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, va(c!("spmap %s\n"), map));
}
