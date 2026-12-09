//! The original C platform layer, built from upstream/code with this
//! branch's patches (upstream-patches/platform), every exported name
//! prefixed `ref_` (`refnull_` for code/null), for the q3platform and
//! q3null comparison tests. Not linked into the game.
//!
//! Also the engine both sides of a test call (src/shim.c, unrenamed): the
//! console output, cvars, the zone, files.c's path building, all logged to
//! one output buffer (`plt_take_output`).
//!
//! Structs passed by value have their C layout here ([`NetAdr`],
//! [`SysEvent`]); pointers to engine structs are `*mut c_void`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(non_snake_case, non_upper_case_globals, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void};

pub use q3shared;

/// `netadr_t`
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NetAdr {
    pub type_: c_uint,
    pub ip: [u8; 4],
    pub ipx: [u8; 10],
    pub port: u16,
}

/// `sysEvent_t`
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SysEvent {
    pub evTime: c_int,
    pub evType: c_uint,
    pub evValue: c_int,
    pub evValue2: c_int,
    pub evPtrLength: c_int,
    pub evPtr: *mut c_void,
}

pub type VmMainFn = Option<unsafe extern "C" fn(c_int, ...) -> isize>;
pub type SyscallFn = Option<unsafe extern "C" fn(isize, ...) -> isize>;

extern "C" {
    // ---- shim.c: the engine, shared ----
    pub fn plt_out_append(s: *const c_char, n: c_int);
    pub fn plt_output_length() -> c_int;
    pub fn plt_take_output(buf: *mut c_char, size: c_int) -> c_int;
    pub fn plt_flush_output();
    pub fn plt_cvar(name: *const c_char, value: *const c_char) -> *mut c_void;
    pub static mut plt_frames: c_int;
    pub static mut plt_zfree_count: c_int;
    pub static mut com_dedicated: *mut c_void;
    pub static mut Q3_DEDICATED_BUILD: c_int;
    pub fn Z_Malloc(size: c_int) -> *mut c_void;
    pub fn Z_Free(ptr: *mut c_void);
    pub fn CopyString(s: *const c_char) -> *mut c_char;

    // ---- unix_main.c ----
    pub fn ref_Sys_LowPhysicalMemory() -> c_int;
    pub fn ref_Sys_FunctionCmp(f1: *mut c_void, f2: *mut c_void) -> c_int;
    pub fn ref_Sys_FunctionCheckSum(f1: *mut c_void) -> c_int;
    pub fn ref_Sys_MonkeyShouldBeSpanked() -> c_int;
    pub fn ref_Sys_BeginProfiling();
    pub fn ref_Sys_In_Restart_f();
    pub fn ref_tty_FlushIn();
    pub fn ref_tty_Back();
    pub fn ref_tty_Hide();
    pub fn ref_tty_Show();
    pub fn ref_Sys_ConsoleInputShutdown();
    pub fn ref_Hist_Add(field: *mut c_void);
    pub fn ref_Hist_Prev() -> *mut c_void;
    pub fn ref_Hist_Next() -> *mut c_void;
    pub fn ref_Sys_Exit(ex: c_int) -> !;
    pub fn ref_Sys_Quit() -> !;
    pub fn ref_Sys_Init();
    pub fn ref_Sys_Error(error: *const c_char, ...) -> !;
    pub fn ref_Sys_Warn(warning: *const c_char, ...);
    pub fn ref_Sys_FileTime(path: *mut c_char) -> c_int;
    pub fn ref_floating_point_exception_handler(whatever: c_int);
    pub fn ref_Sys_ConsoleInputInit();
    pub fn ref_Sys_ConsoleInput() -> *mut c_char;
    pub fn ref_Sys_UnloadDll(dllHandle: *mut c_void);
    pub fn ref_Sys_LoadDll(
        name: *const c_char,
        fqpath: *mut c_char,
        entryPoint: *mut VmMainFn,
        systemcalls: SyscallFn,
    ) -> *mut c_void;
    pub fn ref_Sys_InitStreamThread();
    pub fn ref_Sys_ShutdownStreamThread();
    pub fn ref_Sys_BeginStreamedFile(f: c_int, readAhead: c_int);
    pub fn ref_Sys_EndStreamedFile(f: c_int);
    pub fn ref_Sys_StreamedRead(buffer: *mut c_void, size: c_int, count: c_int, f: c_int) -> c_int;
    pub fn ref_Sys_StreamSeek(f: c_int, offset: c_int, origin: c_int);
    pub fn ref_Sys_QueEvent(time: c_int, type_: c_uint, value: c_int, value2: c_int, ptrLength: c_int, ptr: *mut c_void);
    pub fn ref_Sys_GetEvent() -> SysEvent;
    pub fn ref_Sys_CheckCD() -> c_int;
    pub fn ref_Sys_AppActivate();
    pub fn ref_Sys_GetClipboardData() -> *mut c_char;
    pub fn ref_Sys_Print(msg: *const c_char);
    pub fn ref_Sys_ConfigureFPU();
    pub fn ref_Sys_PrintBinVersion(name: *const c_char);
    pub fn ref_Sys_ParseArgs(argc: c_int, argv: *mut *mut c_char);
    pub fn ref_main(argc: c_int, argv: *mut *mut c_char) -> c_int;
    pub static mut ref_sys_frame_time: c_uint;
    pub static mut ref_saved_euid: c_uint;
    pub static mut ref_stdin_active: c_int;
    pub static mut ref_eventQue: [SysEvent; 256];
    pub static mut ref_eventHead: c_int;
    pub static mut ref_eventTail: c_int;
    pub static mut ref_sys_packetReceived: [u8; 16384];
    // statics (unix_main_ref.c)
    pub fn ref_p_ttycon() -> *mut *mut c_void;
    pub fn ref_p_ttycon_on() -> *mut c_int;
    pub fn ref_p_ttycon_hide() -> *mut c_int;
    pub fn ref_p_tty_erase() -> *mut c_int;
    pub fn ref_p_tty_eof() -> *mut c_int;
    pub fn ref_p_tty_con() -> *mut c_void;
    pub fn ref_p_ttyEditLines() -> *mut c_void;
    pub fn ref_p_hist_current() -> *mut c_int;
    pub fn ref_p_hist_count() -> *mut c_int;
    pub fn ref_sizeof_sysEvent_t() -> c_int;
    pub fn ref_sizeof_netadr_t() -> c_int;
    pub fn ref_sizeof_field_t() -> c_int;
    pub fn ref_sizeof_msg_t() -> c_int;
    pub fn ref_sizeof_cvar_t() -> c_int;
    pub fn ref_max_ospath() -> c_int;

    // ---- unix_net.c ----
    pub fn ref_NetadrToSockadr(a: *mut NetAdr, s: *mut c_void);
    pub fn ref_SockadrToNetadr(s: *mut c_void, a: *mut NetAdr);
    pub fn ref_NET_BaseAdrToString(a: NetAdr) -> *mut c_char;
    pub fn ref_Sys_StringToSockaddr(s: *const c_char, sadr: *mut c_void) -> c_int;
    pub fn ref_Sys_StringToAdr(s: *const c_char, a: *mut NetAdr) -> c_int;
    pub fn ref_Sys_GetPacket(net_from: *mut NetAdr, net_message: *mut c_void) -> c_int;
    pub fn ref_Sys_SendPacket(length: c_int, data: *const c_void, to: NetAdr);
    pub fn ref_Sys_IsLANAddress(adr: NetAdr) -> c_int;
    pub fn ref_Sys_ShowIP();
    pub fn ref_NET_GetLocalAddress();
    pub fn ref_NET_OpenIP();
    pub fn ref_NET_Init();
    pub fn ref_NET_IPSocket(net_interface: *mut c_char, port: c_int) -> c_int;
    pub fn ref_NET_Shutdown();
    pub fn ref_NET_ErrorString() -> *mut c_char;
    pub fn ref_NET_Sleep(msec: c_int);
    pub static mut ref_net_local_adr: NetAdr;
    pub static mut ref_ip_socket: c_int;
    pub static mut ref_ipx_socket: c_int;
    pub fn ref_p_numIP() -> *mut c_int;
    pub fn ref_p_localIP() -> *mut u8;
    pub fn ref_p_noudp() -> *mut *mut c_void;

    // ---- unix_shared.c ----
    pub static mut ref_sys_timeBase: c_ulong;
    pub static mut ref_curtime: c_int;
    pub fn ref_Sys_Milliseconds() -> c_int;
    pub fn ref_Sys_SnapVector(v: *mut f32);
    pub fn ref_Sys_Mkdir(path: *const c_char);
    pub fn ref_strlwr(s: *mut c_char) -> *mut c_char;
    pub fn ref_Sys_ListFilteredFiles(
        basedir: *const c_char,
        subdirs: *mut c_char,
        filter: *mut c_char,
        list: *mut *mut c_char,
        numfiles: *mut c_int,
    );
    pub fn ref_Sys_ListFiles(
        directory: *const c_char,
        extension: *const c_char,
        filter: *mut c_char,
        numfiles: *mut c_int,
        wantsubs: c_int,
    ) -> *mut *mut c_char;
    pub fn ref_Sys_FreeFileList(list: *mut *mut c_char);
    pub fn ref_Sys_Cwd() -> *mut c_char;
    pub fn ref_Sys_SetDefaultCDPath(path: *const c_char);
    pub fn ref_Sys_DefaultCDPath() -> *mut c_char;
    pub fn ref_Sys_SetDefaultInstallPath(path: *const c_char);
    pub fn ref_Sys_DefaultInstallPath() -> *mut c_char;
    pub fn ref_Sys_SetDefaultHomePath(path: *const c_char);
    pub fn ref_Sys_DefaultHomePath() -> *mut c_char;
    pub fn ref_Sys_GetProcessorId() -> c_int;
    pub fn ref_Sys_ShowConsole(visLevel: c_int, quitOnClose: c_int);
    pub fn ref_Sys_GetCurrentUser() -> *mut c_char;
    pub fn ref_Sys_ProcessorCount() -> c_uint;
    pub fn ref_p_cdPath() -> *mut c_char;
    pub fn ref_p_installPath() -> *mut c_char;
    pub fn ref_p_homePath() -> *mut c_char;

    // ---- linux_common.c ----
    pub fn ref_Com_Memcpy(dest: *mut c_void, src: *const c_void, count: usize);
    pub fn ref_Com_Memset(dest: *mut c_void, val: c_int, count: usize);

    // ---- linux_signals.c ----
    pub fn ref_InitSig();
    pub fn ref_p_signalcaught() -> *mut c_int;

    // ---- null_client.c, null_input.c, null_snddma.c (DEDICATED) ----
    pub static mut refnull_cl_shownet: *mut c_void;
    pub fn refnull_CL_Shutdown();
    pub fn refnull_CL_Init();
    pub fn refnull_CL_MouseEvent(dx: c_int, dy: c_int, time: c_int);
    pub fn refnull_Key_WriteBindings(f: c_int);
    pub fn refnull_CL_Frame(msec: c_int);
    pub fn refnull_CL_PacketEvent(from: NetAdr, msg: *mut c_void);
    pub fn refnull_CL_CharEvent(key: c_int);
    pub fn refnull_CL_Disconnect(showMainMenu: c_int);
    pub fn refnull_CL_MapLoading();
    pub fn refnull_CL_GameCommand() -> c_int;
    pub fn refnull_CL_KeyEvent(key: c_int, down: c_int, time: c_uint);
    pub fn refnull_UI_GameCommand() -> c_int;
    pub fn refnull_CL_ForwardCommandToServer(string: *const c_char);
    pub fn refnull_CL_ConsolePrint(txt: *mut c_char);
    pub fn refnull_CL_JoystickEvent(axis: c_int, value: c_int, time: c_int);
    pub fn refnull_CL_InitKeyCommands();
    pub fn refnull_CL_CDDialog();
    pub fn refnull_CL_FlushMemory();
    pub fn refnull_CL_StartHunkUsers();
    pub fn refnull_CL_ShutdownAll();
    pub fn refnull_CL_CDKeyValidate(key: *const c_char, checksum: *const c_char) -> c_int;
    pub fn refnull_IN_Init();
    pub fn refnull_IN_Frame();
    pub fn refnull_IN_Shutdown();
    pub fn refnull_Sys_SendKeyEvents();
    pub fn refnull_SNDDMA_Init() -> c_int;
    pub fn refnull_SNDDMA_GetDMAPos() -> c_int;
    pub fn refnull_SNDDMA_Shutdown();
    pub fn refnull_SNDDMA_BeginPainting();
    pub fn refnull_SNDDMA_Submit();
    pub fn refnull_S_RegisterSound(name: *const c_char, compressed: c_int) -> c_int;
    pub fn refnull_S_StartLocalSound(sfxHandle: c_int, channelNum: c_int);
    pub fn refnull_S_ClearSoundBuffer();
}

/// The directory of the test game modules (src/testdll.c):
/// qagamex86_64.so (dllEntry, vmMain) and nomainx86_64.so (no vmMain)
pub const TESTDLL_DIR: &str = env!("Q3PLT_TESTDLL_DIR");

/// Everything printed or logged since the last call.
pub fn take_output() -> String {
    unsafe {
        let n = plt_output_length();
        let mut buf = vec![0 as c_char; n as usize + 1];
        let m = plt_take_output(buf.as_mut_ptr(), n + 1);
        let bytes: Vec<u8> = buf[..m as usize].iter().map(|&c| c as u8).collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

#[cfg(feature = "sdl-engine")]
extern "C" {
    // ---- shim_sdl.c: the renderer, client and sound globals q3sdl uses ----
    /// Sets ri (Printf, Error, Cvar_Get, Cvar_Set) and the r_* cvars.
    pub fn plt_sdl_init();
    pub fn plt_sizeof_glconfig_t() -> c_int;
    pub fn plt_sizeof_glstate_t() -> c_int;
    pub fn plt_sizeof_refimport_t() -> c_int;
    pub fn plt_sizeof_clientStatic_t() -> c_int;
    pub fn plt_offsetof_keyCatchers() -> c_int;
    pub fn plt_sizeof_dma_t() -> c_int;
}
