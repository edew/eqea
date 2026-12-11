//! ui_main.c: vmMain (the module's UiExports), the only way control
//! passes into the module, and
//! the ui's cvars.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use q3shared::modules::{ModuleEntry, UiExports};

/// vmMain: the client's calls into the module (q3shared's UiExports).
struct UiModule;

/// The state, at an entry point: the engine's one entry into the module,
/// and nothing in the module calls back into it, so the only borrow
fn entry() -> &'static mut Ui {
    // SAFETY: see above
    let ui = unsafe { UI.get() };
    ui.end_call();
    ui
}

impl UiExports for UiModule {
    fn GetApiVersion(&self) -> c_int {
        entry();
        UI_API_VERSION
    }
    fn Init(&self, _inGameLoad: bool) {
        unsafe { UI_Init(entry()) }
    }
    fn Shutdown(&self) {
        entry();
        UI_Shutdown()
    }
    fn KeyEvent(&self, key: c_int, down: bool) {
        unsafe { UI_KeyEvent(entry(), key, down as c_int) }
    }
    fn MouseEvent(&self, dx: c_int, dy: c_int) {
        unsafe { UI_MouseEvent(entry(), dx, dy) }
    }
    fn Refresh(&self, realtime: c_int) {
        unsafe { UI_Refresh(entry(), realtime) }
    }
    fn IsFullscreen(&self) -> bool {
        unsafe { UI_IsFullscreen(entry()) != 0 }
    }
    fn SetActiveMenu(&self, menu: uiMenuCommand_t) {
        unsafe { UI_SetActiveMenu(entry(), menu) }
    }
    fn ConsoleCommand(&self, realTime: c_int) -> bool {
        unsafe { UI_ConsoleCommand(entry(), realTime) != 0 }
    }
    fn DrawConnectScreen(&self, overlay: bool) {
        unsafe { UI_DrawConnectScreen(entry(), overlay as qboolean) }
    }
    fn HasUniqueCDKey(&self) -> bool {
        entry();
        // mod authors need to observe this
        true // bk010117 - change this to qfalse for mods!
    }
}

/// How the engine enters the module (q3platform's native_module!)
pub const ENTRY: ModuleEntry = ModuleEntry::Ui { set_imports: super::ui_syscalls::set_imports, exports: &UiModule };

/*
================
cvars
================
*/

/// `ui_cvars! { field: "name", "default", flags; ... }`: the cvars as
/// fields of UiCvars, and the C's cvarTable (in its order) as UiCvars::table
macro_rules! ui_cvars {
    ($($v:ident: $name:literal, $def:literal, $flags:expr;)*) => {
        /// ui_main.c's vmCvar_t globals
        pub struct UiCvars {
            $(pub $v: vmCvar_t,)*
        }

        impl UiCvars {
            pub const fn new() -> UiCvars {
                // SAFETY: vmCvar_t is plain data, zero as the C's statics start
                UiCvars { $($v: unsafe { std::mem::zeroed() },)* }
            }

            /// cvarTable: each cvar with its name, default and flags
            fn table(&mut self) -> [(&mut vmCvar_t, &'static CStr, &'static CStr, c_int); 47] {
                [$((&mut self.$v, $name, $def, $flags),)*]
            }
        }
    };
}

ui_cvars! {
    ui_ffa_fraglimit: c"ui_ffa_fraglimit", c"20", CVAR_ARCHIVE;
    ui_ffa_timelimit: c"ui_ffa_timelimit", c"0", CVAR_ARCHIVE;
    ui_tourney_fraglimit: c"ui_tourney_fraglimit", c"0", CVAR_ARCHIVE;
    ui_tourney_timelimit: c"ui_tourney_timelimit", c"15", CVAR_ARCHIVE;
    ui_team_fraglimit: c"ui_team_fraglimit", c"0", CVAR_ARCHIVE;
    ui_team_timelimit: c"ui_team_timelimit", c"20", CVAR_ARCHIVE;
    ui_team_friendly: c"ui_team_friendly", c"1", CVAR_ARCHIVE;
    ui_ctf_capturelimit: c"ui_ctf_capturelimit", c"8", CVAR_ARCHIVE;
    ui_ctf_timelimit: c"ui_ctf_timelimit", c"30", CVAR_ARCHIVE;
    ui_ctf_friendly: c"ui_ctf_friendly", c"0", CVAR_ARCHIVE;
    ui_arenasFile: c"g_arenasFile", c"", CVAR_INIT | CVAR_ROM;
    ui_botsFile: c"g_botsFile", c"", CVAR_INIT | CVAR_ROM;
    ui_spScores1: c"g_spScores1", c"", CVAR_ARCHIVE | CVAR_ROM;
    ui_spScores2: c"g_spScores2", c"", CVAR_ARCHIVE | CVAR_ROM;
    ui_spScores3: c"g_spScores3", c"", CVAR_ARCHIVE | CVAR_ROM;
    ui_spScores4: c"g_spScores4", c"", CVAR_ARCHIVE | CVAR_ROM;
    ui_spScores5: c"g_spScores5", c"", CVAR_ARCHIVE | CVAR_ROM;
    ui_spAwards: c"g_spAwards", c"", CVAR_ARCHIVE | CVAR_ROM;
    ui_spVideos: c"g_spVideos", c"", CVAR_ARCHIVE | CVAR_ROM;
    ui_spSkill: c"g_spSkill", c"2", CVAR_ARCHIVE | CVAR_LATCH;
    ui_spSelection: c"ui_spSelection", c"", CVAR_ROM;
    ui_browserMaster: c"ui_browserMaster", c"0", CVAR_ARCHIVE;
    ui_browserGameType: c"ui_browserGameType", c"0", CVAR_ARCHIVE;
    ui_browserSortKey: c"ui_browserSortKey", c"4", CVAR_ARCHIVE;
    ui_browserShowFull: c"ui_browserShowFull", c"1", CVAR_ARCHIVE;
    ui_browserShowEmpty: c"ui_browserShowEmpty", c"1", CVAR_ARCHIVE;
    ui_brassTime: c"cg_brassTime", c"2500", CVAR_ARCHIVE;
    ui_drawCrosshair: c"cg_drawCrosshair", c"4", CVAR_ARCHIVE;
    ui_drawCrosshairNames: c"cg_drawCrosshairNames", c"1", CVAR_ARCHIVE;
    ui_marks: c"cg_marks", c"1", CVAR_ARCHIVE;
    ui_server1: c"server1", c"", CVAR_ARCHIVE;
    ui_server2: c"server2", c"", CVAR_ARCHIVE;
    ui_server3: c"server3", c"", CVAR_ARCHIVE;
    ui_server4: c"server4", c"", CVAR_ARCHIVE;
    ui_server5: c"server5", c"", CVAR_ARCHIVE;
    ui_server6: c"server6", c"", CVAR_ARCHIVE;
    ui_server7: c"server7", c"", CVAR_ARCHIVE;
    ui_server8: c"server8", c"", CVAR_ARCHIVE;
    ui_server9: c"server9", c"", CVAR_ARCHIVE;
    ui_server10: c"server10", c"", CVAR_ARCHIVE;
    ui_server11: c"server11", c"", CVAR_ARCHIVE;
    ui_server12: c"server12", c"", CVAR_ARCHIVE;
    ui_server13: c"server13", c"", CVAR_ARCHIVE;
    ui_server14: c"server14", c"", CVAR_ARCHIVE;
    ui_server15: c"server15", c"", CVAR_ARCHIVE;
    ui_server16: c"server16", c"", CVAR_ARCHIVE;
    ui_cdkeychecked: c"ui_cdkeychecked", c"0", CVAR_ROM;
}

/*
=================
UI_RegisterCvars
=================
*/
pub fn UI_RegisterCvars(ui: &mut Ui) {
    for (cv, name, def, flags) in ui.cv.table() {
        trap_Cvar_Register(Some(cv), name, def, flags);
    }
}

/*
=================
UI_UpdateCvars
=================
*/
pub fn UI_UpdateCvars(ui: &mut Ui) {
    for (cv, ..) in ui.cv.table() {
        trap_Cvar_Update(cv);
    }
}
