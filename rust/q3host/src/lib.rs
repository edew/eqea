//! What qcommon (and the client and server beside it) call *upward*: the
//! platform layer, the client, the server, the client's devices and the
//! renderer, as Rust traits. The executable installs its implementations
//! once at start, before Com_Init ([`install`]); a test installs its own.
//! The game modules it links (qagame, cgame, ui for baseq3 and missionpack:
//! what id dlopened as `<name>x86_64.so`) are installed the same way
//! ([`install_modules`]) and VM_Create runs them for `vm_<module> 0`.
//!
//! In the C these were plain function calls resolved by the linker:
//! quake3 linked the client, q3ded null_client.c in its place, and
//! `#ifdef DEDICATED` chose between the two at compile time. Here quake3
//! installs q3cl's client and q3sdl's devices, q3ded q3server's null ones, and
//! [`Client::is_dedicated`] is what `DEDICATED` was.
//!
//! The traits live in their own crate rather than in qcommon so that the
//! platform layer (q3platform, q3sdl) can implement them without
//! linking qcommon. qcommon re-exports this crate as `qcommon::host`.
//!
//! Every method is safe: strings are `&CStr`, buffers slices or `&mut`
//! structs, lists `Vec<CString>`, optional values `Option`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![forbid(unsafe_code)]
#![allow(non_camel_case_types)]

use q3shared::error::ComResult;
use std::ffi::{c_int, c_uint, CStr, CString};
use std::sync::RwLock;

use q3shared::cvar::{CvarCell, CvarRef};
use q3types::{qtime_t, dma_t, field_t, fileHandle_t, msg_t, netadr_t, pc_token_t, sysEvent_t, vec3_t, RefExport, };

pub mod journal;

pub use q3shared::modules::{RefImport, ModuleEntry, ModuleImports, MAX_VMSYSCALL_ARGS};

/// A console command's handler (cmd.c's xcommand_t)
pub type CmdFn = fn() -> ComResult<()>;

/// CM_DrawDebugSurface's callback, which BotDrawDebugPolygons calls per
/// polygon: the colour and the polygon's points
pub type DrawPoly<'a> = &'a mut dyn FnMut(c_int, &[vec3_t]);

/// qcommon itself, as the platform layer and the SDL layer call it (they
/// sit below qcommon and do not link it): common.c, cvar.c, cmd.c, msg.c,
/// net_chan.c. Its console printing is q3shared's [`Console`], which
/// [`install`] sets.
pub trait Engine: q3shared::q_shared::Console {
    /// Com_Init
    fn com_init(&self, command_line: &CStr);
    /// Com_Frame
    fn com_frame(&self);
    /// Com_FilterPath
    fn com_filter_path(&self, filter: &CStr, name: &CStr, casesensitive: bool) -> bool;
    /// Field_Clear
    fn field_clear(&self, edit: &mut field_t);
    /// Field_CompleteCommand
    fn field_complete_command(&self, edit: &mut field_t);
    /// `com_dedicated`
    fn com_dedicated(&self) -> &'static CvarCell;
    /// Cvar_Get
    fn cvar_get(&self, var_name: &CStr, value: &CStr, flags: c_int) -> ComResult<CvarRef>;
    /// Cvar_Set
    fn cvar_set(&self, var_name: &CStr, value: &CStr);
    /// Cvar_SetValue
    fn cvar_set_value(&self, var_name: &CStr, value: f32);
    /// Cvar_VariableValue
    fn cvar_variable_value(&self, var_name: &CStr) -> f32;
    /// Cmd_AddCommand
    fn cmd_add_command(&self, cmd_name: &CStr, function: CmdFn);
    /// Cbuf_ExecuteText
    fn cbuf_execute_text(&self, exec_when: c_int, text: &CStr);
    /// NET_AdrToString
    fn net_adr_to_string(&self, a: netadr_t) -> CString;
}

/// The platform layer (unix_main.c, unix_shared.c, unix_net.c): q3platform,
/// in both executables.
pub trait Platform: Sync {
    /// Sys_Print: the console's (tty's) output
    fn print(&self, msg: &CStr);
    /// Sys_Error, with the message already formatted: shuts down and exits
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
}

/// The client (cl_*.c and what qcommon.h declares of the console, keys,
/// ui and sound): q3cl in quake3, q3server's null client in q3ded.
pub trait Client: Sync {
    /// `DEDICATED` in the C: true for the null client q3ded installs
    fn is_dedicated(&self) -> bool;
    /// CL_Init
    fn init(&self) -> ComResult<()>;
    /// CL_Shutdown
    fn shutdown(&self) -> ComResult<()>;
    /// CL_Frame
    fn frame(&self, msec: c_int) -> ComResult<()>;
    /// CL_ConsolePrint
    fn console_print(&self, text: &CStr);
    /// CL_Disconnect
    fn disconnect(&self, show_main_menu: bool) -> ComResult<()>;
    /// CL_FlushMemory
    fn flush_memory(&self) -> ComResult<()>;
    /// CL_MapLoading
    fn map_loading(&self) -> ComResult<()>;
    /// CL_ShutdownAll
    fn shutdown_all(&self) -> ComResult<()>;
    /// CL_KeyEvent
    fn key_event(&self, key: c_int, down: bool, time: c_uint) -> ComResult<()>;
    /// CL_CharEvent
    fn char_event(&self, key: c_int) -> ComResult<()>;
    /// CL_MouseEvent
    fn mouse_event(&self, dx: c_int, dy: c_int, time: c_int) -> ComResult<()>;
    /// CL_JoystickEvent
    fn joystick_event(&self, axis: c_int, value: c_int, time: c_int) -> ComResult<()>;
    /// CL_PacketEvent
    fn packet_event(&self, from: netadr_t, msg: &mut msg_t) -> ComResult<()>;
    /// CL_InitKeyCommands
    fn init_key_commands(&self);
    /// CL_StartHunkUsers
    fn start_hunk_users(&self) -> ComResult<()>;
    /// CL_CDKeyValidate
    fn cd_key_validate(&self, key: &CStr, checksum: &CStr) -> bool;
    /// UI_usesUniqueCDKey
    fn ui_uses_unique_cd_key(&self) -> ComResult<bool>;
    /// Key_WriteBindings
    fn key_write_bindings(&self, f: fileHandle_t) -> ComResult<()>;
    /// CL_GameCommand
    fn game_command(&self) -> ComResult<bool>;
    /// UI_GameCommand
    fn ui_game_command(&self) -> ComResult<bool>;
    /// CL_ForwardCommandToServer
    fn forward_command_to_server(&self, string: &CStr) -> ComResult<()>;
    /// S_ClearSoundBuffer
    fn clear_sound_buffer(&self);
    /// cl_shownet's integer (0 before CL_Init), which msg.c reads
    fn shownet(&self) -> c_int;
    /// cls.keyCatchers, which the platform layer's IN_Frame reads
    fn key_catchers(&self) -> c_int;
    /// A fixed-hasher hash of the client's state: the last snapshot, the
    /// usercmds, the connection, and the refdefs the cgame drew this frame
    /// (which carry its prediction). `com_statehash` prints it per frame.
    fn state_hash(&self) -> u64 {
        0
    }
    /// The state as named fields, as the server's `state_dump`
    fn state_dump(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

/// The server (sv_*.c): q3sv, in both executables.
pub trait Server: Sync {
    /// SV_Init
    fn init(&self) -> ComResult<()>;
    /// SV_Shutdown
    fn shutdown(&self, finalmsg: Option<&CStr>) -> ComResult<()>;
    /// SV_Frame
    fn frame(&self, msec: c_int) -> ComResult<()>;
    /// SV_PacketEvent
    fn packet_event(&self, from: netadr_t, msg: &mut msg_t) -> ComResult<()>;
    /// A fixed-hasher hash of the server's state: time, entities, player
    /// states and clients (0 when no server runs). `com_statehash` prints
    /// it per frame.
    fn state_hash(&self) -> u64 {
        0
    }
    /// The state as named fields (`ent[3].s.pos.trBase[0]`, value), what
    /// `com_statehash 2` prints the changes of, per frame.
    fn state_dump(&self) -> Vec<(String, String)> {
        Vec::new()
    }
    /// SV_GameCommand
    fn game_command(&self) -> ComResult<bool>;
    /// BotDrawDebugPolygons (sv_bot.c), for CM_DrawDebugSurface
    fn bot_draw_debug_polygons(&self, draw_poly: Option<DrawPoly<'_>>, value: c_int) -> ComResult<()>;

    // The server's botlib's script parser (botlib_export->PC_*), which the
    // client's cgame and ui system calls use
    /// PC_AddGlobalDefine
    fn pc_add_global_define(&self, string: &CStr) -> c_int;
    /// PC_LoadSourceHandle
    fn pc_load_source_handle(&self, filename: &CStr) -> c_int;
    /// PC_FreeSourceHandle
    fn pc_free_source_handle(&self, handle: c_int) -> c_int;
    /// PC_ReadTokenHandle: the next token of the source, or None at its end
    fn pc_read_token_handle(&self, handle: c_int) -> Option<pc_token_t>;
    /// PC_SourceFileAndLine: the file and the line the source is at
    fn pc_source_file_and_line(&self, handle: c_int) -> Option<(CString, c_int)>;
}

/// The client's devices: input (sdl_input.c), the window's shutdown
/// (sdl_glimp.c) and the sound device (sdl_snd.c); q3sdl in quake3,
/// q3server's null ones (code/null) in q3ded.
pub trait Devices: Sync {
    /// IN_Init
    fn in_init(&self);
    /// IN_Frame
    fn in_frame(&self);
    /// IN_Shutdown
    fn in_shutdown(&self);
    /// Sys_SendKeyEvents
    fn send_key_events(&self);
    /// GLimp_Shutdown
    fn glimp_shutdown(&self);
    /// SNDDMA_Init: sets up `dma` (the client's) and starts the device
    fn snddma_init(&self, dma: &mut dma_t) -> bool;
    /// SNDDMA_GetDMAPos
    fn snddma_get_dma_pos(&self) -> c_int;
    /// SNDDMA_Shutdown: stops the device and empties `dma`'s buffer
    fn snddma_shutdown(&self, dma: &mut dma_t);
    /// SNDDMA_BeginPainting
    fn snddma_begin_painting(&self);
    /// SNDDMA_Submit: the mixer has painted `dma.buffer`; the device copies
    /// what it plays from it
    fn snddma_submit(&self, dma: &dma_t);
}

/// The renderer as the client loads it: its GetRefAPI. q3renderer in
/// quake3; q3ded has none.
pub trait Renderer: Sync {
    /// GetRefAPI
    fn get_ref_api(&self, api_version: c_int, rimp: &'static &'static dyn RefImport)
        -> Option<&'static dyn RefExport>;
}

/// One executable's implementations.
pub struct Host {
    pub engine: &'static dyn Engine,
    pub platform: &'static dyn Platform,
    pub client: &'static dyn Client,
    pub server: &'static dyn Server,
    pub devices: &'static dyn Devices,
    pub renderer: Option<&'static dyn Renderer>,
}

static HOST: RwLock<Option<&'static Host>> = RwLock::new(None);

/// Installs the implementations every upward call goes to: once, before
/// Com_Init, in an executable; a test may install another between tests.
pub fn install(host: &'static Host) {
    q3shared::q_shared::set_console(host.engine);
    *HOST.write().unwrap_or_else(|e| e.into_inner()) = Some(host);
}

q3shared::global! {
    /// this engine's own host, over the process's
    static THREAD_HOST: Option<&'static Host> = None;
}

/// Installs the implementations for the calling thread only, over the
/// process's: an engine of its own on a thread of a process that runs
/// several (each with its own platform, as q3sim's fleet does).
pub fn install_for_thread(host: &'static Host) {
    q3shared::q_shared::set_console(host.engine);
    THREAD_HOST.with(|h| *h = Some(host));
}

/// A game module linked into the executable: what VM_Create runs for
/// `vm_<module> 0` (native) where id's dlopened `<name>x86_64.so` from the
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

static MODULES: std::sync::RwLock<&'static [NativeModule]> = std::sync::RwLock::new(&[]);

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

/// The installed host, if any
pub fn installed() -> Option<&'static Host> {
    THREAD_HOST.with(|h| *h).or_else(|| *HOST.read().unwrap_or_else(|e| e.into_inner()))
}

/// The installed host. Panics if none is: an executable or test that calls
/// into the engine installs one first.
pub fn host() -> &'static Host {
    match installed() {
        Some(h) => h,
        None => panic!("q3host: no host installed (q3host::install before Com_Init)"),
    }
}

pub fn engine() -> &'static dyn Engine {
    host().engine
}

/// The platform, through the journal ([`journal`]): what every caller uses
pub fn platform() -> &'static dyn Platform {
    &journal::JOURNALED
}

pub fn client() -> &'static dyn Client {
    host().client
}

pub fn server() -> &'static dyn Server {
    host().server
}

pub fn devices() -> &'static dyn Devices {
    host().devices
}

/// The renderer. Panics in an executable without one (q3ded), which never
/// starts the client that asks.
pub fn renderer() -> &'static dyn Renderer {
    match host().renderer {
        Some(r) => r,
        None => panic!("q3host: no renderer installed"),
    }
}

/// `DEDICATED` in the C: whether the installed client is the null client
pub fn is_dedicated() -> bool {
    client().is_dedicated()
}
