//! What qcommon calls upward: the [`Platform`] (the one place effects enter:
//! the console's output, the clock, the event queue, files by name, UDP, and
//! the devices of a client: input, the window, the sound card, the renderer's
//! GetRefAPI), and the few things of the client and the server above it that
//! qcommon cannot name (it is below q3cl and q3sv): [`Hooks`], which
//! q3engine sets at Com_Init, and [`is_dedicated`], which is what `DEDICATED`
//! was in the C. The executable installs its platform once at start, before
//! Com_Init ([`install`]); a test installs its own.
//!
//! In the C the platform's functions were plain calls resolved by the
//! linker. The platform crates (q3platform, q3sdl, q3sim) implement the
//! trait and the engine reaches it through [`platform`], which journals
//! ([`journal`]).
//!
//! Every method is safe: strings are `&CStr`, buffers slices or `&mut`
//! structs, lists `Vec<CString>`, optional values `Option`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

pub mod journal;
pub mod travel;

use q3shared::modules::RefImport;
pub use q3shared::modules::{ModuleEntry, ModuleImports, MAX_VMSYSCALL_ARGS};

use q3shared::cvar::CvarCell;
use q3shared::error::ComResult;
use q3shared::local::LocalBool;
use q3types::{dma_t, netadr_t, qtime_t, sysEvent_t, vec3_t, RefExport};
use std::ffi::{c_int, CStr, CString};
use std::sync::RwLock;

/// The platform layer (unix_main.c, unix_shared.c, unix_net.c) and a
/// client's devices (sdl_input.c, sdl_glimp.c, sdl_snd.c): q3platform's
/// `Unix`, q3sdl's window, input and sound on top of it, q3sim's virtual one.
/// The devices default to none: a dedicated server has no input, no sound
/// and no window (code/null).
pub trait Platform: Sync {
    /// Sys_Print: the console's (tty's) output
    fn print(&self, msg: &CStr);
    /// Sys_Error, with the message already formatted: exits. (The client
    /// shuts down first; that is the engine's, q3engine's `Sys_Error`.)
    fn error(&self, msg: &CStr) -> !;
    /// Sys_Quit
    fn quit(&self) -> !;
    /// Sys_Milliseconds
    fn milliseconds(&self) -> c_int;
    /// time(NULL) and the local time (zero if there is none)
    fn real_time(&self) -> (c_int, qtime_t);
    /// Sys_GetEvent: the next queued event, or an SE_NONE one with the time
    fn get_event(&self) -> sysEvent_t;
    /// Sys_Init: the platform's commands and cvars, input
    fn init(&self);
    /// Sys_DefaultInstallPath
    fn default_install_path(&self) -> CString;
    /// Sys_DefaultHomePath
    fn default_home_path(&self) -> CString;
    /// Sys_ListFiles: the names found (with `filter`, the paths below
    /// `directory` it matches)
    fn list_files(
        &self,
        directory: &CStr,
        extension: Option<&CStr>,
        filter: Option<&CStr>,
        wantsubs: bool,
    ) -> Vec<CString>;
    /// Sys_SendPacket
    fn send_packet(&self, data: &[u8], to: netadr_t);
    /// Sys_StringToAdr
    fn string_to_adr(&self, s: &CStr) -> Option<netadr_t>;
    /// Sys_IsLANAddress
    fn is_lan_address(&self, adr: netadr_t) -> bool;
    /// Sys_ShowIP
    fn show_ip(&self);
    /// NET_Sleep: wait for a packet on the server socket, at most msec
    fn net_sleep(&self, msec: c_int);
    /// Sys_SnapVector: round the three floats to integers
    fn snap_vector(&self, v: &mut vec3_t);
    /// Sys_GetClipboardData
    fn get_clipboard_data(&self) -> Option<CString>;

    // The client's devices. Not journaled ([`devices`]).

    /// IN_Init
    fn in_init(&self) {}
    /// IN_Frame
    fn in_frame(&self) {}
    /// IN_Shutdown
    fn in_shutdown(&self) {}
    /// Sys_SendKeyEvents
    fn send_key_events(&self) {}
    /// GLimp_Shutdown
    fn glimp_shutdown(&self) {}
    /// SNDDMA_Init: sets up `dma` (the client's) and starts the device; no
    /// device by default
    fn snddma_init(&self, _dma: &mut dma_t) -> bool {
        false
    }
    /// SNDDMA_GetDMAPos
    fn snddma_get_dma_pos(&self) -> c_int {
        0
    }
    /// SNDDMA_Shutdown: stops the device and empties `dma`'s buffer
    fn snddma_shutdown(&self, _dma: &mut dma_t) {}
    /// SNDDMA_BeginPainting
    fn snddma_begin_painting(&self) {}
    /// SNDDMA_Submit: the mixer has painted `dma.buffer`; the device copies
    /// what it plays from it
    fn snddma_submit(&self, _dma: &dma_t) {}
    /// GetRefAPI: the renderer as the client loads it (q3renderer in
    /// quake3); none by default
    fn get_ref_api(
        &self,
        _api_version: c_int,
        _rimp: &'static &'static dyn RefImport,
    ) -> Option<&'static dyn RefExport> {
        None
    }
}

static PROCESS: RwLock<Option<&'static dyn Platform>> = RwLock::new(None);


q3shared::global! {
    /// this engine's own platform, over the process's
    static THREAD: Option<&'static dyn Platform> = None;
}

/// The installed platform, if any, as installed (not journaled)
pub fn installed() -> Option<&'static dyn Platform> {
    THREAD.with(|p| *p).or_else(|| *PROCESS.read().unwrap_or_else(|e| e.into_inner()))
}

/// The installed platform, as installed. Panics if none is: an executable
/// or test that calls into the engine installs one first.
pub fn raw_platform() -> &'static dyn Platform {
    match installed() {
        Some(p) => p,
        None => panic!("host: no platform installed (install one before Com_Init)"),
    }
}

/// The platform, through the journal ([`journal`]): what every caller uses
/// for the clock, events, files and the network
pub fn platform() -> &'static dyn Platform {
    &journal::JOURNALED
}

/// The platform's devices (input, window, sound, renderer): the installed
/// platform itself, which the journal does not touch
pub fn devices() -> &'static dyn Platform {
    raw_platform()
}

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
    *PROCESS.write().unwrap_or_else(|e| e.into_inner()) = Some(platform);
}

/// Installs the platform for the calling thread only, over the process's: an
/// engine of its own on a thread of a process that runs several (each with
/// its own platform, as q3fleet does).
pub fn install_for_thread(platform: &'static dyn Platform) {
    q3shared::q_shared::set_console(&ENGINE);
    THREAD.with(|p| *p = Some(platform));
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
