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
//! Every method is `unsafe`: the implementations are the engine's, which
//! work on raw pointers and global state, and the caller keeps the C's
//! contract (valid NUL-terminated strings, the C's buffer sizes).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(non_camel_case_types, clippy::missing_safety_doc)]

use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, c_uint, c_void};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, Ordering};

use q3shared::cvar::CvarCell;
use q3types::{
    cvar_t, dma_t, field_t, fileHandle_t, msg_t, netadr_t, pc_token_t, sysEvent_t, xcommand_t, RefExport, RefImport,
};

pub use q3shared::modules::{ModuleEntry, ModuleImports, MAX_VMSYSCALL_ARGS};
/// CM_DrawDebugSurface's callback, which BotDrawDebugPolygons calls per
/// polygon
pub type DrawPoly = Option<unsafe fn(color: c_int, num_points: c_int, points: *mut f32)>;

/// qcommon itself, as the platform layer and the SDL layer call it (they
/// sit below qcommon and do not link it): common.c, cvar.c, cmd.c, msg.c,
/// net_chan.c. Its console printing is q3shared's [`Console`], which
/// [`install`] sets.
pub trait Engine: q3shared::q_shared::Console {
    /// Com_Init
    unsafe fn com_init(&self, command_line: *mut c_char);
    /// Com_Frame
    unsafe fn com_frame(&self);
    /// Com_FilterPath
    unsafe fn com_filter_path(&self, filter: *mut c_char, name: *mut c_char, casesensitive: c_int) -> c_int;
    /// CopyString
    unsafe fn copy_string(&self, s: *const c_char) -> *mut c_char;
    /// Z_Malloc
    unsafe fn z_malloc(&self, size: c_int) -> *mut c_void;
    /// Z_Free
    unsafe fn z_free(&self, ptr: *mut c_void);
    /// Field_Clear
    unsafe fn field_clear(&self, edit: *mut field_t);
    /// Field_CompleteCommand
    unsafe fn field_complete_command(&self, edit: *mut field_t);
    /// `com_dedicated`
    fn com_dedicated(&self) -> &'static CvarCell;
    /// Cvar_Get
    unsafe fn cvar_get(&self, var_name: *const c_char, value: *const c_char, flags: c_int) -> *mut cvar_t;
    /// Cvar_Set
    unsafe fn cvar_set(&self, var_name: *const c_char, value: *const c_char);
    /// Cvar_SetValue
    unsafe fn cvar_set_value(&self, var_name: *const c_char, value: f32);
    /// Cvar_VariableValue
    unsafe fn cvar_variable_value(&self, var_name: *const c_char) -> f32;
    /// Cmd_AddCommand
    unsafe fn cmd_add_command(&self, cmd_name: *const c_char, function: xcommand_t);
    /// Cbuf_ExecuteText
    unsafe fn cbuf_execute_text(&self, exec_when: c_int, text: *const c_char);
    /// MSG_Init
    unsafe fn msg_init(&self, buf: *mut msg_t, data: *mut u8, length: c_int);
    /// NET_AdrToString
    unsafe fn net_adr_to_string(&self, a: netadr_t) -> *const c_char;
}

/// The platform layer (unix_main.c, unix_shared.c, unix_net.c): q3platform,
/// in both executables.
pub trait Platform: Sync {
    /// Sys_Print: the console's (tty's) output
    unsafe fn print(&self, msg: *const c_char);
    /// Sys_Error, with the message already formatted: shuts down and exits
    unsafe fn error(&self, msg: *const c_char) -> !;
    /// Sys_Quit
    unsafe fn quit(&self) -> !;
    /// Sys_Milliseconds
    unsafe fn milliseconds(&self) -> c_int;
    /// Sys_GetEvent: the next queued event, or an SE_NONE one with the time
    unsafe fn get_event(&self) -> sysEvent_t;
    /// Sys_Init: the platform's commands and cvars, input
    unsafe fn init(&self);
    /// Sys_DefaultInstallPath
    unsafe fn default_install_path(&self) -> *mut c_char;
    /// Sys_DefaultHomePath
    unsafe fn default_home_path(&self) -> *mut c_char;
    /// Sys_Mkdir
    unsafe fn mkdir(&self, path: *const c_char);
    /// Sys_ListFiles: a Z_Malloc'd, NULL-terminated list (or NULL), its
    /// length in `*numfiles`
    unsafe fn list_files(
        &self,
        directory: *const c_char,
        extension: *const c_char,
        filter: *mut c_char,
        numfiles: *mut c_int,
        wantsubs: bool,
    ) -> *mut *mut c_char;
    /// Sys_FreeFileList
    unsafe fn free_file_list(&self, list: *mut *mut c_char);
    /// Sys_SendPacket
    unsafe fn send_packet(&self, length: c_int, data: *const c_void, to: netadr_t);
    /// Sys_StringToAdr
    unsafe fn string_to_adr(&self, s: *const c_char, a: *mut netadr_t) -> bool;
    /// Sys_IsLANAddress
    unsafe fn is_lan_address(&self, adr: netadr_t) -> bool;
    /// Sys_ShowIP
    unsafe fn show_ip(&self);
    /// NET_Sleep: wait for a packet on the server socket, at most msec
    unsafe fn net_sleep(&self, msec: c_int);
    /// Sys_SnapVector: round the three floats to integers
    unsafe fn snap_vector(&self, v: *mut f32);
    /// Sys_GetClipboardData: a Z_Malloc'd string, or NULL
    unsafe fn get_clipboard_data(&self) -> *mut c_char;
}

/// The client (cl_*.c and what qcommon.h declares of the console, keys,
/// ui and sound): q3cl in quake3, q3server's null client in q3ded.
pub trait Client: Sync {
    /// `DEDICATED` in the C: true for the null client q3ded installs
    fn is_dedicated(&self) -> bool;
    /// CL_Init
    unsafe fn init(&self) -> ComResult<()>;
    /// CL_Shutdown
    unsafe fn shutdown(&self) -> ComResult<()>;
    /// CL_Frame
    unsafe fn frame(&self, msec: c_int) -> ComResult<()>;
    /// CL_ConsolePrint
    unsafe fn console_print(&self, text: *mut c_char);
    /// CL_Disconnect
    unsafe fn disconnect(&self, show_main_menu: bool) -> ComResult<()>;
    /// CL_FlushMemory
    unsafe fn flush_memory(&self) -> ComResult<()>;
    /// CL_MapLoading
    unsafe fn map_loading(&self) -> ComResult<()>;
    /// CL_ShutdownAll
    unsafe fn shutdown_all(&self) -> ComResult<()>;
    /// CL_KeyEvent
    unsafe fn key_event(&self, key: c_int, down: bool, time: c_uint) -> ComResult<()>;
    /// CL_CharEvent
    unsafe fn char_event(&self, key: c_int) -> ComResult<()>;
    /// CL_MouseEvent
    unsafe fn mouse_event(&self, dx: c_int, dy: c_int, time: c_int) -> ComResult<()>;
    /// CL_JoystickEvent
    unsafe fn joystick_event(&self, axis: c_int, value: c_int, time: c_int) -> ComResult<()>;
    /// CL_PacketEvent
    unsafe fn packet_event(&self, from: netadr_t, msg: *mut msg_t) -> ComResult<()>;
    /// CL_InitKeyCommands
    unsafe fn init_key_commands(&self);
    /// CL_StartHunkUsers
    unsafe fn start_hunk_users(&self) -> ComResult<()>;
    /// CL_CDKeyValidate
    unsafe fn cd_key_validate(&self, key: *const c_char, checksum: *const c_char) -> bool;
    /// CL_ShutdownCGame
    unsafe fn shutdown_cgame(&self) -> ComResult<()>;
    /// CL_ShutdownUI
    unsafe fn shutdown_ui(&self) -> ComResult<()>;
    /// CIN_CloseAllVideos
    unsafe fn cin_close_all_videos(&self) -> ComResult<()>;
    /// UI_usesUniqueCDKey
    unsafe fn ui_uses_unique_cd_key(&self) -> ComResult<bool>;
    /// Key_WriteBindings
    unsafe fn key_write_bindings(&self, f: fileHandle_t) -> ComResult<()>;
    /// CL_GameCommand
    unsafe fn game_command(&self) -> ComResult<bool>;
    /// UI_GameCommand
    unsafe fn ui_game_command(&self) -> ComResult<bool>;
    /// CL_ForwardCommandToServer
    unsafe fn forward_command_to_server(&self, string: *const c_char) -> ComResult<()>;
    /// S_ClearSoundBuffer
    unsafe fn clear_sound_buffer(&self);
    /// cl_shownet's integer (0 before CL_Init), which msg.c reads
    unsafe fn shownet(&self) -> c_int;
    /// cls.keyCatchers, which the platform layer's IN_Frame reads
    unsafe fn key_catchers(&self) -> c_int;
}

/// The server (sv_*.c): q3sv, in both executables.
pub trait Server: Sync {
    /// SV_Init
    unsafe fn init(&self) -> ComResult<()>;
    /// SV_Shutdown
    unsafe fn shutdown(&self, finalmsg: *const c_char) -> ComResult<()>;
    /// SV_Frame
    unsafe fn frame(&self, msec: c_int) -> ComResult<()>;
    /// SV_PacketEvent
    unsafe fn packet_event(&self, from: netadr_t, msg: *mut msg_t) -> ComResult<()>;
    /// SV_ShutdownGameProgs
    unsafe fn shutdown_game_progs(&self) -> ComResult<()>;
    /// SV_GameCommand
    unsafe fn game_command(&self) -> ComResult<bool>;
    /// BotDrawDebugPolygons (sv_bot.c), for CM_DrawDebugSurface
    unsafe fn bot_draw_debug_polygons(&self, draw_poly: DrawPoly, value: c_int) -> ComResult<()>;

    // The server's botlib's script parser (botlib_export->PC_*), which the
    // client's cgame and ui system calls use
    /// PC_AddGlobalDefine
    unsafe fn pc_add_global_define(&self, string: *mut c_char) -> c_int;
    /// PC_LoadSourceHandle
    unsafe fn pc_load_source_handle(&self, filename: *const c_char) -> c_int;
    /// PC_FreeSourceHandle
    unsafe fn pc_free_source_handle(&self, handle: c_int) -> c_int;
    /// PC_ReadTokenHandle
    unsafe fn pc_read_token_handle(&self, handle: c_int, pc_token: *mut pc_token_t) -> c_int;
    /// PC_SourceFileAndLine
    unsafe fn pc_source_file_and_line(&self, handle: c_int, filename: *mut c_char, line: *mut c_int) -> c_int;
}

/// The client's devices: input (sdl_input.c), the window's shutdown
/// (sdl_glimp.c) and the sound device (sdl_snd.c); q3sdl in quake3,
/// q3server's null ones (code/null) in q3ded.
pub trait Devices: Sync {
    /// IN_Init
    unsafe fn in_init(&self);
    /// IN_Frame
    unsafe fn in_frame(&self);
    /// IN_Shutdown
    unsafe fn in_shutdown(&self);
    /// Sys_SendKeyEvents
    unsafe fn send_key_events(&self);
    /// GLimp_Shutdown
    unsafe fn glimp_shutdown(&self);
    /// SNDDMA_Init: sets up `dma` (the client's) and starts the device
    unsafe fn snddma_init(&self, dma: &mut dma_t) -> bool;
    /// SNDDMA_GetDMAPos
    unsafe fn snddma_get_dma_pos(&self) -> c_int;
    /// SNDDMA_Shutdown: stops the device and frees `dma`'s buffer
    unsafe fn snddma_shutdown(&self, dma: &mut dma_t);
    /// SNDDMA_BeginPainting
    unsafe fn snddma_begin_painting(&self);
    /// SNDDMA_Submit
    unsafe fn snddma_submit(&self);
}

/// The renderer as the client loads it: its GetRefAPI. q3renderer in
/// quake3; q3ded has none.
pub trait Renderer: Sync {
    /// GetRefAPI
    unsafe fn get_ref_api(
        &self,
        api_version: c_int,
        rimp: &'static &'static dyn RefImport,
    ) -> Option<&'static dyn RefExport>;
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

static HOST: AtomicPtr<Host> = AtomicPtr::new(null_mut());

/// Installs the implementations every upward call goes to: once, before
/// Com_Init, in an executable; a test may install another between tests.
pub fn install(host: &'static Host) {
    q3shared::q_shared::set_console(host.engine);
    HOST.store(host as *const Host as *mut Host, Ordering::Release);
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
    pub reset: unsafe fn(),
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
    // SAFETY: only install stores, and only &'static Hosts
    unsafe { HOST.load(Ordering::Acquire).as_ref() }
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

pub fn platform() -> &'static dyn Platform {
    host().platform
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
