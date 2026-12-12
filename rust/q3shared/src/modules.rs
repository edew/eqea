//! The engine and the game modules linked into it, as Rust traits: what a
//! module calls in the engine (its imports: id's system calls, the
//! `trap_` functions) and what the engine calls in a module (its exports:
//! id's vmMain commands).
//!
//! In id's C both went through one integer interface, so that a QVM and a
//! native .so looked alike: the module called `syscall(G_TRACE, ...)` with
//! every argument cast to an intptr_t, and the engine called
//! `vmMain(GAME_RUN_FRAME, time, ...)`. A native module here is linked into
//! the same executable, so it calls the engine's methods with their own
//! types, and the engine calls the module's. A QVM still speaks the
//! integers (the engine's `*_SystemCalls` and `vm_call`).
//!
//! An import that can fail returns a [`ComResult`]; the module raises the
//! error (`or_raise`), and the engine's call into the module catches it, as
//! it caught a native module's syscall error before.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(non_snake_case, clippy::too_many_arguments, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int, c_long, c_ulong, CStr};

use crate::error::ComResult;
use q3types::*;

pub use q3core::global::Slot;

crate::game_imports! { crate::gen_imports_trait;
    /// What the game module (qagame) calls in the server: g_public.h's
    /// gameImport_t, under the trap_ functions' names, from the table in
    /// [`crate::game_table`]. A pointer the C passes as an out-buffer and its
    /// size is a slice here.
    pub trait GameImports;
}

/// What the server calls in the game module: g_public.h's gameExport_t
/// (vmMain's commands).
pub trait GameExports: Sync {
    /// GAME_INIT
    fn Init(&self, levelTime: c_int, randomSeed: c_int, restart: bool);
    /// GAME_SHUTDOWN
    fn Shutdown(&self, restart: bool);
    /// GAME_CLIENT_CONNECT: None, or the reason the client is refused
    fn ClientConnect(&self, clientNum: c_int, firstTime: bool, isBot: bool) -> Option<std::ffi::CString>;
    /// GAME_CLIENT_BEGIN
    fn ClientBegin(&self, clientNum: c_int);
    /// GAME_CLIENT_USERINFO_CHANGED
    fn ClientUserinfoChanged(&self, clientNum: c_int);
    /// GAME_CLIENT_DISCONNECT
    fn ClientDisconnect(&self, clientNum: c_int);
    /// GAME_CLIENT_COMMAND
    fn ClientCommand(&self, clientNum: c_int);
    /// GAME_CLIENT_THINK
    fn ClientThink(&self, clientNum: c_int);
    /// GAME_RUN_FRAME
    fn RunFrame(&self, levelTime: c_int);
    /// GAME_CONSOLE_COMMAND: whether the game took the command
    fn ConsoleCommand(&self) -> bool;
    /// BOTAI_START_FRAME
    fn BotAIStartFrame(&self, time: c_int) -> c_int;
}

crate::cgame_imports! { crate::gen_imports_trait;
    /// What the cgame module calls in the client: cg_public.h's
    /// cgameImport_t, under the trap_ functions' names, from the table in
    /// [`crate::cgame_table`].
    pub trait CgameImports;
}

/// What the client calls in the cgame module: cg_public.h's cgameExport_t
/// (vmMain's commands).
pub trait CgameExports: Sync {
    /// CG_INIT
    fn Init(&self, serverMessageNum: c_int, serverCommandSequence: c_int, clientNum: c_int);
    /// CG_SHUTDOWN
    fn Shutdown(&self);
    /// CG_CONSOLE_COMMAND: whether the cgame took the command
    fn ConsoleCommand(&self) -> bool;
    /// CG_DRAW_ACTIVE_FRAME
    fn DrawActiveFrame(&self, serverTime: c_int, stereoView: stereoFrame_t, demoPlayback: bool);
    /// CG_CROSSHAIR_PLAYER
    fn CrosshairPlayer(&self) -> c_int;
    /// CG_LAST_ATTACKER
    fn LastAttacker(&self) -> c_int;
    /// CG_KEY_EVENT
    fn KeyEvent(&self, key: c_int, down: bool);
    /// CG_MOUSE_EVENT
    fn MouseEvent(&self, dx: c_int, dy: c_int);
    /// CG_EVENT_HANDLING
    fn EventHandling(&self, type_: c_int);
}

crate::ui_imports! { crate::gen_imports_trait;
    /// What the ui module calls in the client: ui_public.h's uiImport_t,
    /// under the trap_ functions' names, from the table in
    /// [`crate::ui_table`].
    pub trait UiImports;
}

/// What the client calls in the ui module: ui_public.h's uiExport_t
/// (vmMain's commands).
pub trait UiExports: Sync {
    /// UI_GETAPIVERSION
    fn GetApiVersion(&self) -> c_int;
    /// UI_INIT
    fn Init(&self, inGameLoad: bool);
    /// UI_SHUTDOWN
    fn Shutdown(&self);
    /// UI_KEY_EVENT
    fn KeyEvent(&self, key: c_int, down: bool);
    /// UI_MOUSE_EVENT
    fn MouseEvent(&self, dx: c_int, dy: c_int);
    /// UI_REFRESH
    fn Refresh(&self, realtime: c_int);
    /// UI_IS_FULLSCREEN
    fn IsFullscreen(&self) -> bool;
    /// UI_SET_ACTIVE_MENU
    fn SetActiveMenu(&self, menu: uiMenuCommand_t);
    /// UI_CONSOLE_COMMAND: whether the ui took the command
    fn ConsoleCommand(&self, realTime: c_int) -> bool;
    /// UI_DRAW_CONNECT_SCREEN
    fn DrawConnectScreen(&self, overlay: bool);
    /// UI_HASUNIQUECDKEY
    fn HasUniqueCDKey(&self) -> bool;
}

/// The most arguments a system call takes, the call number included
/// (vm_local.h's MAX_VMSYSCALL_ARGS)
pub const MAX_VMSYSCALL_ARGS: usize = q3types::MAX_VMSYSCALL_ARGS as usize;
/// How the engine enters a module linked into the executable.
pub enum ModuleEntry {
    /// The game module: `set_imports` takes the server's imports, and the
    /// server calls `exports`
    Game { set_imports: fn(&'static &'static dyn GameImports), exports: &'static dyn GameExports },
    /// The cgame module, likewise with the client's imports
    Cgame { set_imports: fn(&'static &'static dyn CgameImports), exports: &'static dyn CgameExports },
    /// The ui module, likewise with the client's imports
    Ui { set_imports: fn(&'static &'static dyn UiImports), exports: &'static dyn UiExports },
}

/// The imports the engine hands the module it creates (VM_Create): the
/// trait the module's [`ModuleEntry`] takes. A QVM gets the system call
/// handler instead.
#[derive(Clone, Copy)]
pub enum ModuleImports {
    Game(&'static &'static dyn GameImports),
    Cgame(&'static &'static dyn CgameImports),
    Ui(&'static &'static dyn UiImports),
}

/// The arguments of `re.UploadCinematic` (see [`RefImport::CIN_UploadCinematic`])
pub struct CinUpload {
    pub w: c_int,
    pub h: c_int,
    pub cols: c_int,
    pub rows: c_int,
    pub data: Vec<u8>,
    pub client: c_int,
    pub dirty: qboolean,
}

/// What the client gives the renderer (tr_public.h's refimport_t, to
/// GetRefAPI): the engine functions it calls. It lives here and not with
/// `RefExport` in q3types because `Cvar_Get` returns a q3core `CvarRef`.
/// There is no Hunk_Alloc, Malloc or Free (the renderer owns its data), and
/// a file is read whole into a `Vec`, a directory listing is a `Vec` of
/// names (nothing to free).
pub trait RefImport: Sync {
    fn Printf(&self, printLevel: c_int, msg: &CStr);
    /// does not return (the engine's Com_Error raises)
    fn Error(&self, errorLevel: c_int, msg: &CStr);
    fn Milliseconds(&self) -> c_int;
    fn Cvar_Get(&self, name: &CStr, value: &CStr, flags: c_int) -> q3core::cvar::CvarRef;
    fn Cvar_Set(&self, name: &CStr, value: Option<&CStr>);
    fn Cmd_AddCommand(&self, name: &CStr, cmd: fn());
    fn Cmd_RemoveCommand(&self, name: &CStr);
    fn Cmd_Argc(&self) -> c_int;
    fn Cmd_Argv(&self, i: c_int) -> std::ffi::CString;
    /// CM_DrawDebugSurface: calls `drawPoly(color, points)` for each polygon
    /// of the debug surface (r_debugSurface)
    fn CM_DrawDebugSurface(&self, drawPoly: &mut dyn FnMut(c_int, &[vec3_t]));
    /// the whole file, or None if there is none
    fn FS_ReadFile(&self, name: &CStr) -> Option<Vec<u8>>;
    fn FS_ListFiles(&self, name: &CStr, extension: &CStr) -> Vec<std::ffi::CString>;
    fn FS_WriteFile(&self, qpath: &CStr, buffer: &[u8]);
    fn FS_FileExists(&self, file: &CStr) -> qboolean;
    /// CIN_UploadCinematic: the frame the video wants uploaded, or None
    /// (the C called `re.UploadCinematic` with it from inside; the renderer
    /// cannot be entered twice, so the renderer makes that call itself)
    fn CIN_UploadCinematic(&self, handle: c_int) -> Option<CinUpload>;
    fn CIN_PlayCinematic(
        &self,
        arg0: &CStr,
        xpos: c_int,
        ypos: c_int,
        width: c_int,
        height: c_int,
        bits: c_int,
    ) -> c_int;
    fn CIN_RunCinematic(&self, handle: c_int) -> e_status;
}
