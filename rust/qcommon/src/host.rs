//! What qcommon calls upward: q3host's platform, and the few things of the
//! client and the server above it that it cannot name (qcommon is below
//! q3cl and q3sv): [`Hooks`], which q3engine sets at Com_Init, and
//! [`is_dedicated`], which is what `DEDICATED` was in the C.
//! The executable installs its platform before Com_Init ([`install`]).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

pub use q3host::{devices, installed, platform, raw as raw_platform, Platform};
pub use q3shared::modules::{ModuleEntry, ModuleImports, RefImport, MAX_VMSYSCALL_ARGS};

use q3shared::cvar::CvarCell;
use q3shared::error::ComResult;
use q3shared::local::LocalBool;
use q3types::vec3_t;
use std::ffi::{c_int, CStr};
use std::sync::RwLock;

/// CM_DrawDebugSurface's callback, which BotDrawDebugPolygons calls per
/// polygon: the colour and the polygon's points
pub type DrawPoly<'a> = &'a mut dyn FnMut(c_int, &[vec3_t]);

/// qcommon's console printing, as q3shared's [`Console`](q3shared::q_shared::Console)
/// (what the crates below qcommon print through)
pub struct QCommon;

pub static ENGINE: QCommon = QCommon;

impl q3shared::q_shared::Console for QCommon {
    fn print(&self, msg: &CStr) {
        crate::common::Com_PrintString(msg)
    }

    fn dprint(&self, msg: &CStr) {
        crate::common::Com_DPrintString(msg)
    }
}

/// Installs the platform every upward call goes to (and the console the
/// crates below print through): once, before Com_Init, in an executable; a
/// test may install another between tests.
pub fn install(platform: &'static dyn Platform) {
    q3shared::q_shared::set_console(&ENGINE);
    q3host::install(platform);
}

/// Installs the platform for the calling thread only, over the process's: an
/// engine of its own on a thread of a process that runs several (each with
/// its own platform, as q3fleet does).
pub fn install_for_thread(platform: &'static dyn Platform) {
    q3shared::q_shared::set_console(&ENGINE);
    q3host::install_for_thread(platform);
}

// ---- the game modules linked into the executable ----

/// A game module linked into the executable: what VM_Create runs for
/// `vm_<module> 0` (native) where id dlopened `<name>x86_64.so` from the
/// game directory.
pub struct NativeModule {
    /// VM_Create's module name: "qagame", "cgame" or "ui"
    pub name: &'static str,
    /// The game directory whose .so it stands for: "baseq3" or "missionpack"
    pub game: &'static str,
    /// How the engine enters it
    pub entry: ModuleEntry,
    /// Puts the module's globals back to their values at startup, as id's
    /// dlclose and the next dlopen did: VM_Create calls it before dllEntry
    pub reset: fn(),
}

static MODULES: RwLock<&'static [NativeModule]> = RwLock::new(&[]);

/// Installs the game modules the executable links (none by default: then
/// every module is a QVM). Once, before Com_Init; a test may install others.
pub fn install_modules(modules: &'static [NativeModule]) {
    *MODULES.write().unwrap_or_else(|e| e.into_inner()) = modules;
}

/// The linked module `name` ("qagame", "cgame", "ui") for game directory
/// `game`, if there is one
pub fn native_module(name: &str, game: &str) -> Option<&'static NativeModule> {
    MODULES.read().unwrap_or_else(|e| e.into_inner()).iter().find(|m| m.name == name && m.game == game)
}

// ---- the client, from below ----

static DEDICATED: LocalBool = q3shared::local_bool!(false);

/// `DEDICATED` in the C: this engine has no client (q3ded, q3sim, a fleet's
/// server), whatever the cvar says. Set once, by q3engine's Com_Init.
pub fn is_dedicated() -> bool {
    DEDICATED.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_dedicated(dedicated: bool) {
    DEDICATED.store(dedicated, std::sync::atomic::Ordering::Relaxed)
}

/// cl_shownet (the client's cvar, which msg.c reads; a dedicated server
/// registers it too, as null_client.c did)
#[allow(non_upper_case_globals)]
pub static cl_shownet: CvarCell = CvarCell::new();

/// cl_shownet's integer, 0 before it is registered
pub fn shownet() -> c_int {
    cl_shownet.try_get().map_or(0, |c| c.integer())
}

/// What qcommon and q3sv, below the client, call up into it. q3engine sets
/// them in Com_Init (a dedicated server's are the nothing a default
/// does); they are a value of the engine, so a copy of it has the same.
#[derive(Clone, Copy)]
pub struct Hooks {
    /// CL_ConsolePrint: what Com_Printf prints to the client's console
    pub console_print: fn(&CStr),
    /// S_ClearSoundBuffer: before a file is read, so the sound does not loop
    pub clear_sound_buffer: fn(),
    /// What Cmd_ExecuteString does with a command that no handler and no
    /// cvar took: the cgame's, the game's and the ui's commands, then the
    /// server's
    pub unknown_command: fn(&CStr) -> ComResult<()>,
    /// CL_MapLoading, from SV_SpawnServer
    pub map_loading: fn() -> ComResult<()>,
    /// CL_ShutdownAll, from SV_SpawnServer
    pub shutdown_all: fn() -> ComResult<()>,
    /// CL_Disconnect(showMainMenu), from SV_Shutdown
    pub disconnect: fn(bool) -> ComResult<()>,
}

impl Hooks {
    /// No client: nothing is done
    pub const NONE: Hooks = Hooks {
        console_print: |_| {},
        clear_sound_buffer: || {},
        unknown_command: |_| Ok(()),
        map_loading: || Ok(()),
        shutdown_all: || Ok(()),
        disconnect: |_| Ok(()),
    };
}

q3shared::global!(static HOOKS: Hooks = Hooks::NONE;);

/// The engine's hooks
pub fn hooks() -> Hooks {
    HOOKS.with(|h| *h)
}

/// Sets the engine's hooks (Com_Init)
pub fn set_hooks(hooks: Hooks) {
    HOOKS.with(|h| *h = hooks)
}
