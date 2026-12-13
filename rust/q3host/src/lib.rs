//! The platform: everything the engine asks of the machine it runs on.
//! [`Platform`] is the one place effects enter: the console's output, the
//! clock, the event queue, files by name, UDP, and the devices of a client
//! (input, the window, the sound card, the renderer's GetRefAPI). The
//! executable installs its platform once at start, before Com_Init
//! ([`install`]); a test installs its own.
//!
//! In the C these were plain function calls resolved by the linker. Nothing
//! else of the engine is behind a trait: the crate above qcommon, q3cl and
//! q3sv (q3engine) calls the client and the server directly.
//!
//! The platform crates (q3platform, q3sdl) implement it and the engine
//! reaches it through [`platform`], which journals ([`journal`]).
//!
//! Every method is safe: strings are `&CStr`, buffers slices or `&mut`
//! structs, lists `Vec<CString>`, optional values `Option`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![forbid(unsafe_code)]
#![allow(non_camel_case_types)]

use std::ffi::{c_int, CStr, CString};
use std::sync::RwLock;

use q3shared::modules::RefImport;
use q3types::{dma_t, netadr_t, qtime_t, sysEvent_t, vec3_t, RefExport};

pub mod journal;
pub mod travel;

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

/// Installs the platform every call goes to: once, before Com_Init, in an
/// executable; a test may install another between tests.
pub fn install(platform: &'static dyn Platform) {
    *PROCESS.write().unwrap_or_else(|e| e.into_inner()) = Some(platform);
}

q3shared::global! {
    /// this engine's own platform, over the process's
    static THREAD: Option<&'static dyn Platform> = None;
}

/// Installs the platform for the calling thread only, over the process's: an
/// engine of its own on a thread of a process that runs several (each with
/// its own platform, as q3sim's fleet does).
pub fn install_for_thread(platform: &'static dyn Platform) {
    THREAD.with(|p| *p = Some(platform));
}

/// The installed platform, if any, as installed (not journaled)
pub fn installed() -> Option<&'static dyn Platform> {
    THREAD.with(|p| *p).or_else(|| *PROCESS.read().unwrap_or_else(|e| e.into_inner()))
}

/// The installed platform, as installed. Panics if none is: an executable
/// or test that calls into the engine installs one first.
pub fn raw() -> &'static dyn Platform {
    match installed() {
        Some(p) => p,
        None => panic!("q3host: no platform installed (install one before Com_Init)"),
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
    raw()
}
