//! The engine side of one ui module: one `Host` per participant, each with
//! its own client state (cvars, key bindings and catcher, the command
//! buffer, configstrings, the connection state, the server browser's
//! lists and ping queue, the cd key, registered handles), so that two
//! modules fed the same inputs can be run one after the other and
//! compared. The code follows code/client (cl_ui.c's CL_UISystemCalls,
//! cl_keys.c, cl_main.c's pings and cd key check) and code/qcommon
//! (cvar.c, cmd.c), with files from qcommon::files (the real paks), and
//! these approximations: no renderer or sound (handles are numbered by
//! first registration; a shader, model or skin whose file is not in the
//! paks gets 0, as the renderer's default would; draw calls are recorded),
//! no network (the server lists and ping replies are made up by the case),
//! LerpTag answers a made-up orientation, and engine commands the ui
//! sends are recorded, and some are carried out (cvar commands, the
//! server browser's, vid_restart and snd_restart restart the module,
//! disconnect).
//!
//! Every syscall is recorded as a normalised `Rec` (see `A`), so two
//! modules' streams compare whatever their address spaces.

#![allow(dead_code, clippy::missing_safety_doc)]

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::ptr::null_mut;

use crate::native::{CallEnd, Native};
use crate::state::{show_bytes, Objects};

extern "C" {
    fn atof(s: *const c_char) -> f64;
    fn atoi(s: *const c_char) -> c_int;
    fn initstate(seed: u32, state: *mut c_char, n: usize) -> *mut c_char;
    fn setstate(state: *mut c_char) -> *mut c_char;
    fn snprintf(s: *mut c_char, n: usize, fmt: *const c_char, ...) -> c_int;
}

pub const MAX_CONFIGSTRINGS: usize = 1024;
pub const MAX_PINGREQUESTS: usize = 32;
pub const CS_SERVERINFO: usize = 0;
pub const CS_SYSTEMINFO: usize = 1;
pub const CS_PLAYERS: usize = 544;

pub const CVAR_ARCHIVE: i32 = 1;
pub const CVAR_USERINFO: i32 = 2;
pub const CVAR_SERVERINFO: i32 = 4;
pub const CVAR_SYSTEMINFO: i32 = 8;
pub const CVAR_INIT: i32 = 16;
pub const CVAR_LATCH: i32 = 32;
pub const CVAR_ROM: i32 = 64;
pub const CVAR_USER_CREATED: i32 = 128;
pub const CVAR_TEMP: i32 = 256;
pub const CVAR_CHEAT: i32 = 512;

pub const KEYCATCH_UI: i32 = 2;

// vmMain commands (ui_public.h)
pub const UI_GETAPIVERSION: i32 = 0;
pub const UI_INIT: i32 = 1;
pub const UI_SHUTDOWN: i32 = 2;
pub const UI_KEY_EVENT: i32 = 3;
pub const UI_MOUSE_EVENT: i32 = 4;
pub const UI_REFRESH: i32 = 5;
pub const UI_IS_FULLSCREEN: i32 = 6;
pub const UI_SET_ACTIVE_MENU: i32 = 7;
pub const UI_CONSOLE_COMMAND: i32 = 8;
pub const UI_DRAW_CONNECT_SCREEN: i32 = 9;
pub const UI_HASUNIQUECDKEY: i32 = 10;

// connstate_t
pub const CA_UNINITIALIZED: i32 = 0;
pub const CA_DISCONNECTED: i32 = 1;
pub const CA_AUTHORIZING: i32 = 2;
pub const CA_CONNECTING: i32 = 3;
pub const CA_CHALLENGING: i32 = 4;
pub const CA_CONNECTED: i32 = 5;
pub const CA_LOADING: i32 = 6;
pub const CA_PRIMED: i32 = 7;
pub const CA_ACTIVE: i32 = 8;
pub const CA_CINEMATIC: i32 = 9;

pub fn ui_cmd_name(c: i32) -> &'static str {
    [
        "UI_GETAPIVERSION", "UI_INIT", "UI_SHUTDOWN", "UI_KEY_EVENT", "UI_MOUSE_EVENT", "UI_REFRESH",
        "UI_IS_FULLSCREEN", "UI_SET_ACTIVE_MENU", "UI_CONSOLE_COMMAND", "UI_DRAW_CONNECT_SCREEN",
        "UI_HASUNIQUECDKEY",
    ]
    .get(c as usize)
    .copied()
    .unwrap_or("?")
}

/// The syscall names, from ui_public.h's uiImport_t.
pub fn syscall_name(n: i32) -> String {
    static T: std::sync::OnceLock<HashMap<i32, String>> = std::sync::OnceLock::new();
    let t = T.get_or_init(|| {
        let h = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../upstream/code/ui/ui_public.h"));
        let body = &h[h.find("UI_ERROR,").unwrap()..h.find("} uiImport_t;").unwrap()];
        let mut m = HashMap::new();
        let mut v = 0;
        for line in body.lines() {
            let l = line.trim();
            if !l.starts_with("UI_") {
                continue;
            }
            let l = l.trim_end_matches(',');
            let (name, val) = match l.split_once('=') {
                Some((a, b)) => (a.trim(), Some(b.trim().parse::<i32>().unwrap())),
                None => (l, None),
            };
            if let Some(x) = val {
                v = x;
            }
            m.insert(v, name.to_string());
            v += 1;
        }
        m
    });
    t.get(&n).cloned().unwrap_or_else(|| format!("syscall {n}"))
}

/// keycodes.h's names and values, and cl_keys.c's key names.
pub struct Keys {
    pub value: HashMap<String, i32>,
    pub names: Vec<(i32, String)>,
}

pub fn keys() -> &'static Keys {
    static K: std::sync::OnceLock<Keys> = std::sync::OnceLock::new();
    K.get_or_init(|| {
        let h = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../upstream/code/q3_ui/keycodes.h"));
        let body = &h[h.find("typedef enum {").unwrap() + 14..h.find("} keyNum_t;").unwrap()];
        let mut value = HashMap::new();
        let mut v = 0;
        for line in body.lines() {
            let l = line.split("//").next().unwrap().trim().trim_end_matches(',');
            if !l.starts_with("K_") {
                continue;
            }
            let (name, val) = match l.split_once('=') {
                Some((a, b)) => (a.trim(), Some(b.trim().parse::<i32>().unwrap())),
                None => (l, None),
            };
            if let Some(x) = val {
                v = x;
            }
            value.insert(name.to_string(), v);
            v += 1;
        }
        let c = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../upstream/code/client/cl_keys.c"));
        let t = &c[c.find("keyname_t keynames[] =").unwrap()..];
        let t = &t[..t.find("{NULL,0}").unwrap()];
        let mut names = Vec::new();
        for part in t.split('{').skip(2) {
            let Some(q) = part.strip_prefix('"') else { continue };
            let Some((name, rest)) = q.split_once('"') else { continue };
            let k = rest.trim_start_matches(',').trim();
            let k = k.split('}').next().unwrap().trim();
            let n = if let Some(ch) = k.strip_prefix('\'') {
                ch.as_bytes()[0] as i32
            } else {
                *value.get(k).unwrap_or_else(|| panic!("key {k}"))
            };
            names.push((n, name.to_string()));
        }
        Keys { value, names }
    })
}

pub fn key(name: &str) -> i32 {
    *keys().value.get(name).unwrap_or_else(|| panic!("no key {name}"))
}

/// Key_KeynumToString
pub fn keynum_to_string(keynum: i32) -> Vec<u8> {
    if keynum == -1 {
        return b"<KEY NOT FOUND>".to_vec();
    }
    if !(0..=255).contains(&keynum) {
        return b"<OUT OF RANGE>".to_vec();
    }
    if keynum > 32 && keynum < 127 && keynum != b'"' as i32 && keynum != b';' as i32 {
        return vec![keynum as u8];
    }
    for (n, s) in &keys().names {
        if *n == keynum {
            return s.as_bytes().to_vec();
        }
    }
    let i = keynum >> 4;
    let j = keynum & 15;
    let h = |x: i32| if x > 9 { (x - 10) as u8 + b'a' } else { x as u8 + b'0' };
    vec![b'0', b'x', h(i), h(j)]
}

/// A normalised syscall argument or output.
#[derive(Clone, PartialEq, Debug)]
pub enum A {
    I(i32),
    /// float bits
    F(u32),
    S(Vec<u8>),
    Null,
    /// a pointer into the module, by the data object it points into
    Ptr(String),
    /// floats, by their bits
    Fs(Vec<u32>),
    /// raw bytes of a struct with no pointers (refEntity_t, refdef_t,
    /// vmCvar_t, a file's bytes ...)
    Bytes(&'static str, Vec<u8>),
}

impl A {
    pub fn show(&self) -> String {
        match self {
            A::I(x) => format!("{x}"),
            A::F(b) => format!("{}f({b:#x})", f32::from_bits(*b)),
            A::S(s) => format!("\"{}\"", show_bytes(s)),
            A::Null => "NULL".into(),
            A::Ptr(s) => format!("&{s}"),
            A::Fs(v) => format!("({})", v.iter().map(|b| format!("{}", f32::from_bits(*b))).collect::<Vec<_>>().join(" ")),
            A::Bytes(t, b) => {
                if b.len() <= 64 {
                    format!("{t}[{}]", b.iter().map(|x| format!("{x:02x}")).collect::<String>())
                } else {
                    format!("{t}[{} bytes]", b.len())
                }
            }
        }
    }
}

/// One syscall as the engine sees it.
#[derive(Clone, PartialEq, Debug)]
pub struct Rec {
    pub num: i32,
    pub args: Vec<A>,
    /// what the host wrote back into the module
    pub out: Vec<A>,
    pub ret: i64,
}

impl Rec {
    pub fn show(&self) -> String {
        let mut s = format!("{}({})", syscall_name(self.num), self.args.iter().map(|a| a.show()).collect::<Vec<_>>().join(", "));
        if !self.out.is_empty() {
            s += &format!(" -> out {}", self.out.iter().map(|a| a.show()).collect::<Vec<_>>().join(", "));
        }
        s += &format!(" = {}", self.ret);
        s
    }
}

/// What happens across the module interface, in order.
#[derive(Clone, PartialEq, Debug)]
pub enum Ev {
    /// vmMain(cmd, args...) entered
    Call(i32, Vec<i32>),
    Sys(Rec),
    Ret(i64),
    /// vmMain abandoned (UI_ERROR, a crash)
    Aborted,
    /// something the engine did
    Engine(String),
}

impl Ev {
    pub fn show(&self) -> String {
        match self {
            Ev::Call(c, a) => format!("vmMain({}, {a:?})", ui_cmd_name(*c)),
            Ev::Sys(r) => format!("  {}", r.show()),
            Ev::Ret(v) => format!("  return {v}"),
            Ev::Aborted => "  (abandoned)".into(),
            Ev::Engine(s) => format!("engine: {s}"),
        }
    }
}

pub struct Cvar {
    pub name: Vec<u8>,
    pub string: Vec<u8>,
    pub reset: Vec<u8>,
    pub latched: Option<Vec<u8>>,
    pub flags: i32,
    pub modified: bool,
    pub modification_count: i32,
    pub value: f32,
    pub integer: i32,
}

pub fn cstr(b: &[u8]) -> Vec<u8> {
    let mut v = b.to_vec();
    v.push(0);
    v
}

pub unsafe fn c_atof(b: &[u8]) -> f32 {
    let s = cstr(b);
    atof(s.as_ptr() as *const c_char) as f32
}

pub unsafe fn c_atoi(b: &[u8]) -> i32 {
    let s = cstr(b);
    atoi(s.as_ptr() as *const c_char)
}

pub fn lower(b: &[u8]) -> Vec<u8> {
    b.iter().map(|c| c.to_ascii_lowercase()).collect()
}

pub unsafe fn read_cstr(p: *const u8) -> Vec<u8> {
    if p.is_null() {
        return Vec::new();
    }
    CStr::from_ptr(p as *const c_char).to_bytes().to_vec()
}

/// cmd.c's Cmd_TokenizeString, through qcommon's (the same code).
pub unsafe fn tokenize(text: &[u8]) -> Vec<Vec<u8>> {
    let t = cstr(text);
    qcommon::cmd::Cmd_TokenizeString(t.as_ptr() as *const c_char);
    (0..qcommon::cmd::Cmd_Argc()).map(|i| read_cstr(qcommon::cmd::Cmd_Argv(i) as *const u8)).collect()
}

/// libc's random() state while no module runs: initstate / setstate write
/// the old state's position into the old buffer, so libc must never be left
/// pointing into a host that may be freed.
unsafe fn rand_idle() {
    static mut IDLE: [u32; 64] = [0; 64];
    static mut IDLE_UP: bool = false;
    let p = std::ptr::addr_of_mut!(IDLE) as *mut c_char;
    if !IDLE_UP {
        IDLE_UP = true;
        initstate(1, p, 256);
    } else {
        setstate(p);
    }
}

/// A made-up server: its address, its reply to a ping (None: no reply),
/// its info string.
#[derive(Clone)]
pub struct FakeServer {
    pub adr: Vec<u8>,
    pub ping: Option<i32>,
    pub info: Vec<u8>,
}

#[derive(Clone, Default)]
pub struct Ping {
    pub adr: Vec<u8>,
    pub start: i32,
    pub time: i32,
    pub info: Vec<u8>,
}

/// glconfig_t (tr_types.h)
#[repr(C)]
pub struct GlConfig {
    pub renderer_string: [u8; 1024],
    pub vendor_string: [u8; 1024],
    pub version_string: [u8; 1024],
    pub extensions_string: [u8; 8192],
    pub max_texture_size: i32,
    pub max_active_textures: i32,
    pub color_bits: i32,
    pub depth_bits: i32,
    pub stencil_bits: i32,
    pub driver_type: i32,
    pub hardware_type: i32,
    pub device_supports_gamma: i32,
    pub texture_compression: i32,
    pub texture_env_add_available: i32,
    pub vid_width: i32,
    pub vid_height: i32,
    pub window_aspect: f32,
    pub display_frequency: i32,
    pub is_fullscreen: i32,
    pub stereo_enabled: i32,
    pub smp_active: i32,
}

/// uiClientState_t (ui_public.h)
#[repr(C)]
pub struct ClientState {
    pub conn_state: i32,
    pub connect_packet_count: i32,
    pub client_num: i32,
    pub servername: [u8; 1024],
    pub update_info_string: [u8; 1024],
    pub message_string: [u8; 1024],
}

/// vmCvar_t (q_shared.h)
#[repr(C)]
pub struct VmCvar {
    pub handle: i32,
    pub modification_count: i32,
    pub value: f32,
    pub integer: i32,
    pub string: [u8; 256],
}

/// What a case sets up in the engine before the module starts.
#[derive(Clone)]
pub struct Setup {
    pub vid: (i32, i32),
    pub glconfig_driver: i32,
    pub cdkey: Vec<u8>,
    pub clipboard: Option<Vec<u8>>,
    pub memory_remaining: i32,
    pub local: Vec<FakeServer>,
    pub global: Vec<FakeServer>,
    pub mplayer: Vec<FakeServer>,
    /// the global master answers (else the count stays -1)
    pub master_answers: bool,
    pub cvars: Vec<(String, String, i32)>,
    pub binds: Vec<(i32, String)>,
}

pub struct Host {
    pub part: Native,
    pub setup: Setup,
    pub cvars: Vec<Cvar>,
    pub cvar_index: HashMap<Vec<u8>, usize>,
    pub modified_flags: i32,
    pub configstrings: Vec<Option<Vec<u8>>>,
    pub argv: Vec<Vec<u8>>,
    pub fs_handles: Vec<c_int>,
    pub cbuf: Vec<u8>,
    pub millis: i32,
    pub realtime: i32,
    pub rand_state: Box<[u8; 256]>,
    pub events: Vec<Ev>,
    pub console: Vec<u8>,
    pub depth: i32,
    /// registered handles, by kind and lower-case name
    pub handles: HashMap<(u8, Vec<u8>), i32>,
    pub handle_count: [i32; 4],
    pub bindings: Vec<Option<Vec<u8>>>,
    pub keydown: Vec<bool>,
    pub overstrike: bool,
    pub catcher: i32,
    pub cdkey: [u8; 34],
    pub conn_state: i32,
    pub connect_packet_count: i32,
    pub client_num: i32,
    pub servername: Vec<u8>,
    pub update_info: Vec<u8>,
    pub server_message: Vec<u8>,
    pub pings: Vec<Ping>,
    /// (count, when the list arrives) per source; count -1 while waiting
    pub num_servers: [i32; 4],
    pub list_due: [Option<i32>; 4],
    /// a restart of the module was asked for (vid_restart ...)
    pub restart: bool,
    pub objs: Option<*const Objects>,
    pub counts: HashMap<String, u64>,
    /// a second module's engine state (lockstep_mp.rs's host_mp.rs)
    pub ext: Option<Box<dyn std::any::Any>>,
}

/// A second module's syscalls (missionpack's ui: host_mp.rs): called first
/// for every syscall, with the index of its record in `events`; Some(ret)
/// when it handled the call (it fills the record), None for the q3_ui path.
pub type SyscallExt = unsafe fn(h: &mut Host, num: i32, args: *mut isize, idx: usize) -> Option<isize>;
pub static mut SYSCALL_EXT: Option<SyscallExt> = None;

/// A second module's engine commands (host_mp.rs): called for every
/// command the module runs (EXEC_NOW) or the command buffer runs, after it
/// is noted; true when it handled the command.
pub type CommandExt = unsafe fn(h: &mut Host, argv: &[Vec<u8>], now: bool) -> bool;
pub static mut COMMAND_EXT: Option<CommandExt> = None;

pub static mut CURRENT: *mut Host = null_mut();

/// The home and base paths, for the mod list.
pub static MOD_ROOTS: [&std::sync::OnceLock<std::path::PathBuf>; 2] = [&HOME_PATH, &BASE_PATH];
pub static HOME_PATH: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
pub static BASE_PATH: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

impl Host {
    pub fn new(part: Native, setup: Setup) -> Box<Host> {
        let mut h = Box::new(Host {
            part,
            setup: setup.clone(),
            cvars: Vec::new(),
            cvar_index: HashMap::new(),
            modified_flags: 0,
            configstrings: vec![None; MAX_CONFIGSTRINGS],
            argv: Vec::new(),
            fs_handles: Vec::new(),
            cbuf: Vec::new(),
            millis: 0,
            realtime: 0,
            rand_state: Box::new([0; 256]),
            events: Vec::new(),
            console: Vec::new(),
            depth: 0,
            handles: HashMap::new(),
            handle_count: [0; 4],
            bindings: vec![None; 256],
            keydown: vec![false; 1024],
            overstrike: false,
            catcher: 0,
            cdkey: [0; 34],
            conn_state: CA_DISCONNECTED,
            connect_packet_count: 0,
            client_num: 0,
            servername: Vec::new(),
            update_info: Vec::new(),
            server_message: Vec::new(),
            pings: vec![Ping::default(); MAX_PINGREQUESTS],
            num_servers: [0; 4],
            list_due: [None; 4],
            restart: false,
            objs: None,
            counts: HashMap::new(),
            ext: None,
        });
        unsafe {
            initstate(1, h.rand_state.as_mut_ptr() as *mut c_char, 256);
            rand_idle();
            for (n, v, f) in &setup.cvars {
                h.cvar_get(n.as_bytes(), v.as_bytes(), *f);
            }
        }
        for (k, b) in &setup.binds {
            h.bindings[*k as usize] = Some(b.as_bytes().to_vec());
        }
        let n = setup.cdkey.len().min(32);
        h.cdkey[..n].copy_from_slice(&setup.cdkey[..n]);
        h
    }

    pub fn label(&self) -> String {
        self.part.label.clone()
    }

    pub fn note(&mut self, s: String) {
        self.events.push(Ev::Engine(s));
    }

    pub fn count(&mut self, what: &str) {
        *self.counts.entry(what.to_string()).or_insert(0) += 1;
    }

    // ---------------------------------------------------------------- cvars

    fn validate(s: &[u8]) -> bool {
        !s.iter().any(|&c| c == b'\\' || c == b'"' || c == b';')
    }

    pub fn find_var(&self, name: &[u8]) -> Option<usize> {
        self.cvar_index.get(&lower(name)).copied()
    }

    /// Cvar_Get
    pub unsafe fn cvar_get(&mut self, name: &[u8], value: &[u8], flags: i32) -> usize {
        let name: &[u8] = if Self::validate(name) { name } else { b"BADNAME" };
        if let Some(i) = self.find_var(name) {
            let v = &mut self.cvars[i];
            if (v.flags & CVAR_USER_CREATED) != 0 && (flags & CVAR_USER_CREATED) == 0 && !value.is_empty() {
                v.flags &= !CVAR_USER_CREATED;
                v.reset = value.to_vec();
                self.modified_flags |= flags;
            }
            let v = &mut self.cvars[i];
            v.flags |= flags;
            if v.reset.is_empty() {
                v.reset = value.to_vec();
            }
            if let Some(l) = v.latched.take() {
                let n = v.name.clone();
                self.cvar_set2(&n, Some(&l), true);
            }
            return i;
        }
        let i = self.cvars.len();
        self.cvars.push(Cvar {
            name: name.to_vec(),
            string: value.to_vec(),
            reset: value.to_vec(),
            latched: None,
            flags,
            modified: true,
            modification_count: 1,
            value: c_atof(value),
            integer: c_atoi(value),
        });
        self.cvar_index.insert(lower(name), i);
        i
    }

    /// Cvar_Set2
    pub unsafe fn cvar_set2(&mut self, name: &[u8], value: Option<&[u8]>, force: bool) -> Option<usize> {
        let name: &[u8] = if Self::validate(name) { name } else { b"BADNAME" };
        let Some(i) = self.find_var(name) else {
            let value = value?;
            return Some(self.cvar_get(name, value, if force { 0 } else { CVAR_USER_CREATED }));
        };
        let value: Vec<u8> = value.map(|v| v.to_vec()).unwrap_or_else(|| self.cvars[i].reset.clone());
        if value == self.cvars[i].string {
            return Some(i);
        }
        self.modified_flags |= self.cvars[i].flags;
        let v = &mut self.cvars[i];
        if !force {
            if v.flags & CVAR_ROM != 0 {
                let m = [&v.name[..], b" is read only.\n"].concat();
                self.console.extend_from_slice(&m);
                return Some(i);
            }
            if v.flags & CVAR_INIT != 0 {
                let m = [&v.name[..], b" is write protected.\n"].concat();
                self.console.extend_from_slice(&m);
                return Some(i);
            }
            if v.flags & CVAR_LATCH != 0 {
                if let Some(l) = &v.latched {
                    if *l == value {
                        return Some(i);
                    }
                } else if value == v.string {
                    return Some(i);
                }
                v.latched = Some(value);
                v.modified = true;
                v.modification_count = v.modification_count.wrapping_add(1);
                return Some(i);
            }
            if v.flags & CVAR_CHEAT != 0 {
                return Some(i);
            }
        } else {
            v.latched = None;
        }
        if value == v.string {
            return Some(i);
        }
        v.modified = true;
        v.modification_count = v.modification_count.wrapping_add(1);
        v.value = c_atof(&value);
        v.integer = c_atoi(&value);
        v.string = value;
        Some(i)
    }

    pub fn cvar_string(&self, name: &[u8]) -> Vec<u8> {
        self.find_var(name).map(|i| self.cvars[i].string.clone()).unwrap_or_default()
    }

    pub fn cvar_int(&self, name: &[u8]) -> i32 {
        self.find_var(name).map(|i| self.cvars[i].integer).unwrap_or(0)
    }

    unsafe fn cvar_update(&mut self, vc: *mut VmCvar) {
        let h = (*vc).handle;
        if (h as u32 as usize) >= self.cvars.len() {
            self.error("Cvar_Update: handle out of range".into());
        }
        let cv = &self.cvars[h as usize];
        if cv.modification_count == (*vc).modification_count {
            return;
        }
        (*vc).modification_count = cv.modification_count;
        if cv.string.len() + 1 > 256 {
            let m = format!(
                "Cvar_Update: src {} length {} exceeds MAX_CVAR_VALUE_STRING",
                String::from_utf8_lossy(&cv.string),
                cv.string.len()
            );
            self.error(m);
        }
        let s = cv.string.clone();
        let (value, integer) = (cv.value, cv.integer);
        self.strncpyz((*vc).string.as_mut_ptr(), &s, 256);
        (*vc).value = value;
        (*vc).integer = integer;
    }

    /// Cvar_SetValue's formatting: "%i" for an integral value, else "%f"
    unsafe fn format_value(value: f32) -> Vec<u8> {
        let mut buf = [0u8; 64];
        if value == (value as i32) as f32 {
            snprintf(buf.as_mut_ptr() as *mut c_char, 64, c"%i".as_ptr(), value as i32);
        } else {
            snprintf(buf.as_mut_ptr() as *mut c_char, 64, c"%f".as_ptr(), value as f64);
        }
        read_cstr(buf.as_ptr())
    }

    // ------------------------------------------------------ module memory

    pub fn m(&self, a: isize) -> *mut u8 {
        a as *mut u8
    }

    pub unsafe fn str_arg(&self, a: isize) -> A {
        if a == 0 {
            return A::Null;
        }
        A::S(read_cstr(self.m(a)))
    }

    pub unsafe fn floats(&self, a: isize, n: usize) -> A {
        if a == 0 {
            return A::Null;
        }
        let p = a as *const u32;
        A::Fs((0..n).map(|i| *p.add(i)).collect())
    }

    pub fn ptr_arg(&self, a: isize) -> A {
        if a == 0 {
            return A::Null;
        }
        if let Some(o) = self.objs {
            if let Some((k, off)) = unsafe { (*o).at(a as usize) } {
                return A::Ptr(if off == 0 { k.to_string() } else { format!("{k}+{off}") });
            }
        }
        A::Ptr("(not in a data object)".to_string())
    }

    pub unsafe fn bytes(&self, a: isize, n: usize, what: &'static str) -> A {
        if a == 0 {
            return A::Null;
        }
        A::Bytes(what, std::slice::from_raw_parts(self.m(a), n).to_vec())
    }

    /// Q_strncpyz into module memory
    pub unsafe fn strncpyz(&mut self, dest: *mut u8, src: &[u8], size: i32) {
        if dest.is_null() {
            self.error("Q_strncpyz: NULL dest".to_string());
        }
        if size < 1 {
            self.error("Q_strncpyz: destsize < 1".to_string());
        }
        let n = (size - 1) as usize;
        for i in 0..n {
            *dest.add(i) = if i < src.len() { src[i] } else { 0 };
        }
        *dest.add(n) = 0;
    }

    // --------------------------------------------------------- errors

    /// Com_Error(ERR_DROP): the call in progress is abandoned as by the
    /// engine's longjmp.
    pub unsafe fn error(&mut self, msg: String) -> ! {
        self.events.push(Ev::Engine(format!("Com_Error: {msg}")));
        q3ref_ui::q3ru_abort()
    }

    // ---------------------------------------------------------- calls

    /// VM_Call: one call into vmMain, recorded.
    pub unsafe fn vm_call(&mut self, cmd: i32, args: &[i32]) -> CallEnd {
        let mut a = [0 as c_int; 13];
        a[0] = cmd;
        for (i, x) in args.iter().enumerate() {
            a[i + 1] = *x;
        }
        self.events.push(Ev::Call(cmd, args.to_vec()));
        let r = self.framed(|h| h.part.call(&a));
        match r {
            CallEnd::Returned(v) => self.events.push(Ev::Ret(v as i64)),
            CallEnd::Aborted => self.events.push(Ev::Aborted),
        }
        r
    }

    /// Calls the module's exported `void name(void)` directly, as vmMain is
    /// called: for the menus nothing in the module opens (q3_ui's
    /// ui_loadconfig, ui_saveconfig, ui_options, ui_spreset).
    pub unsafe fn direct_call(&mut self, name: &str) {
        let Some(f) = self.part.export(name) else {
            self.note(format!("{name}: not exported"));
            return;
        };
        self.note(format!("call {name}()"));
        let r = self.framed(|h| h.part.call_fn(f, &[0; 13]));
        match r {
            CallEnd::Returned(_) => self.events.push(Ev::Ret(0)),
            CallEnd::Aborted => self.events.push(Ev::Aborted),
        }
    }

    unsafe fn framed(&mut self, f: impl FnOnce(&mut Host) -> CallEnd) -> CallEnd {
        let top = self.depth == 0;
        if top {
            CURRENT = self as *mut Host;
            setstate(self.rand_state.as_mut_ptr() as *mut c_char);
        }
        self.depth += 1;
        let r = f(self);
        self.depth -= 1;
        if top {
            rand_idle();
        }
        r
    }

    pub fn fs_handle(&self, local: i32) -> c_int {
        if local > 0 && (local as usize) <= self.fs_handles.len() {
            self.fs_handles[local as usize - 1]
        } else {
            0
        }
    }

    /// A file exists in the paks (or the home directory).
    pub unsafe fn file_exists(name: &[u8]) -> bool {
        let p = cstr(name);
        let mut h: c_int = 0;
        let len = qcommon::files::FS_FOpenFileRead(p.as_ptr() as *const c_char, &mut h, 0);
        if h != 0 {
            qcommon::files::FS_FCloseFile(h);
        }
        len > 0 && h != 0
    }

    /// A handle for a name: numbered by first registration per kind, 0 when
    /// `exists` says the renderer would not find it.
    pub unsafe fn register(&mut self, kind: u8, name: &[u8], exists: impl Fn(&[u8]) -> bool) -> i32 {
        let key = (kind, lower(name));
        if let Some(&h) = self.handles.get(&key) {
            return h;
        }
        let h = if exists(name) {
            self.handle_count[kind as usize] += 1;
            self.handle_count[kind as usize]
        } else {
            0
        };
        self.handles.insert(key, h);
        h
    }

    // ------------------------------------------------------- syscalls

    pub unsafe fn syscall(&mut self, args: *mut isize) -> isize {
        let a = |i: usize| *args.add(i);
        let ai = |i: usize| *args.add(i) as i32;
        let af = |i: usize| *args.add(i) as u32;
        let num = a(0) as i32;
        self.count(&syscall_name(num));
        let idx = self.events.len();
        self.events.push(Ev::Sys(Rec { num, args: Vec::new(), out: Vec::new(), ret: 0 }));
        if let Some(f) = SYSCALL_EXT {
            if let Some(r) = f(self, num, args, idx) {
                return r;
            }
        }
        let mut rargs: Vec<A> = Vec::new();
        let mut out: Vec<A> = Vec::new();
        let mut ret: isize = 0;
        // the arguments are in the record before anything that can abandon
        // the call
        macro_rules! args_now {
            () => {
                if let Ev::Sys(r) = &mut self.events[idx] {
                    r.args = rargs.clone();
                }
            };
        }
        match num {
            0 => {
                // UI_ERROR
                rargs.push(self.str_arg(a(1)));
                args_now!();
                let m = read_cstr(self.m(a(1)));
                self.error(String::from_utf8_lossy(&m).to_string());
            }
            1 => {
                // UI_PRINT
                rargs.push(self.str_arg(a(1)));
                let m = read_cstr(self.m(a(1)));
                self.console.extend_from_slice(&m);
            }
            2 => {
                self.millis += 1;
                ret = (self.realtime + self.millis) as isize;
            }
            3 => {
                // UI_CVAR_SET (Cvar_Set: forced)
                rargs.push(self.str_arg(a(1)));
                rargs.push(self.str_arg(a(2)));
                let n = read_cstr(self.m(a(1)));
                let v = if a(2) == 0 { None } else { Some(read_cstr(self.m(a(2)))) };
                self.cvar_set2(&n, v.as_deref(), true);
            }
            4 => {
                rargs.push(self.str_arg(a(1)));
                let n = read_cstr(self.m(a(1)));
                let v = self.find_var(&n).map(|i| self.cvars[i].value).unwrap_or(0.0);
                ret = v.to_bits() as i32 as isize;
            }
            5 => {
                rargs.push(self.str_arg(a(1)));
                rargs.push(A::I(ai(3)));
                args_now!();
                let n = read_cstr(self.m(a(1)));
                let s = self.cvar_string(&n);
                self.strncpyz(self.m(a(2)), &s, ai(3));
                out.push(self.str_arg(a(2)));
            }
            6 => {
                // UI_CVAR_SETVALUE
                rargs.push(self.str_arg(a(1)));
                rargs.push(A::F(af(2)));
                let n = read_cstr(self.m(a(1)));
                let v = Self::format_value(f32::from_bits(af(2)));
                self.cvar_set2(&n, Some(&v), true);
            }
            7 => {
                rargs.push(self.str_arg(a(1)));
                let n = read_cstr(self.m(a(1)));
                self.cvar_set2(&n, None, false);
            }
            8 => {
                rargs.push(self.str_arg(a(1)));
                rargs.push(self.str_arg(a(2)));
                rargs.push(A::I(ai(3)));
                let n = read_cstr(self.m(a(1)));
                let v = read_cstr(self.m(a(2)));
                self.cvar_get(&n, &v, ai(3));
            }
            9 => {
                rargs.push(A::I(ai(1)));
                rargs.push(A::I(ai(3)));
                args_now!();
                self.strncpyz(self.m(a(2)), b"", ai(3));
                out.push(self.str_arg(a(2)));
            }
            10 => ret = self.argv.len() as isize,
            11 => {
                // UI_ARGV (Cmd_ArgvBuffer)
                rargs.push(A::I(ai(1)));
                rargs.push(A::I(ai(3)));
                args_now!();
                let n = ai(1);
                let s = if (n as u32 as usize) < self.argv.len() { self.argv[n as usize].clone() } else { Vec::new() };
                self.strncpyz(self.m(a(2)), &s, ai(3));
                out.push(self.str_arg(a(2)));
            }
            12 => {
                // UI_CMD_EXECUTETEXT
                rargs.push(A::I(ai(1)));
                rargs.push(self.str_arg(a(2)));
                args_now!();
                let t = read_cstr(self.m(a(2)));
                match ai(1) {
                    0 => self.execute_now(&t),
                    1 => {
                        let mut v = t.clone();
                        v.push(b'\n');
                        v.extend_from_slice(&self.cbuf);
                        self.cbuf = v;
                    }
                    2 => self.cbuf.extend_from_slice(&t),
                    _ => self.error("Cbuf_ExecuteText: bad exec_when".into()),
                }
            }
            13 => {
                // UI_FS_FOPENFILE
                rargs.push(self.str_arg(a(1)));
                rargs.push(if a(2) == 0 { A::Null } else { A::I(1) });
                rargs.push(A::I(ai(3)));
                args_now!();
                let mut h: c_int = 0;
                let path = cstr(&read_cstr(self.m(a(1))));
                let fp = if a(2) == 0 { null_mut() } else { &mut h as *mut c_int };
                let r = qcommon::files::FS_FOpenFileByMode(path.as_ptr() as *const c_char, fp, ai(3) as qcommon::sys::fsMode_t);
                if a(2) != 0 {
                    let local = if h != 0 {
                        self.fs_handles.push(h);
                        self.fs_handles.len() as i32
                    } else {
                        0
                    };
                    *(self.m(a(2)) as *mut c_int) = local;
                    out.push(A::I(local));
                }
                ret = r as isize;
            }
            14 => {
                rargs.push(A::I(ai(2)));
                rargs.push(A::I(ai(3)));
                args_now!();
                let h = self.fs_handle(ai(3));
                qcommon::files::FS_Read2(self.m(a(1)) as *mut c_void, ai(2), h);
                out.push(self.bytes(a(1), ai(2).max(0) as usize, "read"));
            }
            15 => {
                rargs.push(self.bytes(a(1), ai(2).max(0) as usize, "write"));
                rargs.push(A::I(ai(3)));
                args_now!();
                let h = self.fs_handle(ai(3));
                qcommon::files::FS_Write(self.m(a(1)) as *const c_void, ai(2), h);
            }
            16 => {
                rargs.push(A::I(ai(1)));
                args_now!();
                let h = self.fs_handle(ai(1));
                qcommon::files::FS_FCloseFile(h);
                let l = ai(1);
                if l > 0 && (l as usize) <= self.fs_handles.len() {
                    self.fs_handles[l as usize - 1] = 0;
                }
            }
            17 => {
                // UI_FS_GETFILELIST
                rargs.push(self.str_arg(a(1)));
                rargs.push(self.str_arg(a(2)));
                rargs.push(A::I(ai(4)));
                args_now!();
                let r = if read_cstr(self.m(a(1))).eq_ignore_ascii_case(b"$modlist") {
                    self.mod_list(self.m(a(3)), ai(4))
                } else {
                    qcommon::files::FS_GetFileList(
                        self.m(a(1)) as *const c_char,
                        self.m(a(2)) as *const c_char,
                        self.m(a(3)) as *mut c_char,
                        ai(4),
                    )
                };
                // the names written: r strings
                let mut len = 0usize;
                let p = self.m(a(3));
                for _ in 0..r.max(0) {
                    len += read_cstr(p.add(len)).len() + 1;
                }
                out.push(self.bytes(a(3), len, "list"));
                ret = r as isize;
            }
            18 | 19 | 20 => {
                // UI_R_REGISTERMODEL, SKIN, SHADERNOMIP
                rargs.push(self.str_arg(a(1)));
                let n = read_cstr(self.m(a(1)));
                ret = match num {
                    18 => self.register(0, &n, |n| Self::file_exists(n)),
                    19 => self.register(1, &n, |n| Self::file_exists(n)),
                    _ => self.register(2, &n, |n| shader_exists(n)),
                } as isize;
            }
            21 | 28 | 39 | 62 => {
                // CLEARSCENE, UPDATESCREEN, KEY_CLEARSTATES, S_STOPBACKGROUNDTRACK
                if num == 39 {
                    for k in self.keydown.iter_mut() {
                        *k = false;
                    }
                }
            }
            22 => rargs.push(self.bytes(a(1), 140, "refEntity_t")),
            23 => {
                rargs.push(A::I(ai(1)));
                rargs.push(A::I(ai(2)));
                rargs.push(self.bytes(a(3), 24 * ai(2).max(0) as usize, "polyVert_t"));
            }
            24 => {
                rargs.push(self.floats(a(1), 3));
                for i in 2..6 {
                    rargs.push(A::F(af(i)));
                }
            }
            25 => rargs.push(self.bytes(a(1), 368, "refdef_t")),
            26 => rargs.push(self.floats(a(1), 4)),
            27 => {
                for i in 1..9 {
                    rargs.push(A::F(af(i)));
                }
                rargs.push(A::I(ai(9)));
            }
            29 => {
                // UI_CM_LERPTAG: a made-up orientation
                rargs.push(A::I(ai(2)));
                rargs.push(A::I(ai(3)));
                rargs.push(A::I(ai(4)));
                rargs.push(A::F(af(5)));
                rargs.push(self.str_arg(a(6)));
                let tag = read_cstr(self.m(a(6)));
                let h = tag.iter().fold(ai(2) as u32, |h, &c| h.wrapping_mul(31).wrapping_add(c as u32));
                let o = self.m(a(1)) as *mut f32;
                let frac = f32::from_bits(af(5));
                let v = [
                    (h % 17) as f32 + frac,
                    ((h >> 5) % 13) as f32 - 6.0 + ai(3) as f32 * 0.125,
                    ((h >> 9) % 11) as f32 + ai(4) as f32 * 0.25,
                    1.0,
                    0.0,
                    0.0,
                    0.0,
                    1.0,
                    0.0,
                    0.0,
                    0.0,
                    1.0,
                ];
                for (i, x) in v.iter().enumerate() {
                    *o.add(i) = *x;
                }
                out.push(self.bytes(a(1), 48, "orientation_t"));
            }
            31 => {
                rargs.push(self.str_arg(a(1)));
                rargs.push(A::I(ai(2)));
                let n = read_cstr(self.m(a(1)));
                ret = self.register(3, &n, |_| true) as isize;
            }
            32 => {
                rargs.push(A::I(ai(1)));
                rargs.push(A::I(ai(2)));
            }
            33 => {
                rargs.push(A::I(ai(1)));
                rargs.push(A::I(ai(3)));
                args_now!();
                let s = keynum_to_string(ai(1));
                self.strncpyz(self.m(a(2)), &s, ai(3));
                out.push(self.str_arg(a(2)));
            }
            34 => {
                rargs.push(A::I(ai(1)));
                rargs.push(A::I(ai(3)));
                args_now!();
                let k = ai(1);
                let s = if (0..256).contains(&k) { self.bindings[k as usize].clone() } else { None };
                match s {
                    Some(s) => self.strncpyz(self.m(a(2)), &s, ai(3)),
                    None => *self.m(a(2)) = 0,
                }
                out.push(self.str_arg(a(2)));
            }
            35 => {
                rargs.push(A::I(ai(1)));
                rargs.push(self.str_arg(a(2)));
                let k = ai(1);
                if k != -1 {
                    if !(0..256).contains(&k) {
                        self.note(format!("Key_SetBinding: key {k} out of range"));
                    } else {
                        self.bindings[k as usize] = Some(read_cstr(self.m(a(2))));
                    }
                }
            }
            36 => {
                rargs.push(A::I(ai(1)));
                let k = ai(1);
                ret = if (0..1024).contains(&k) { self.keydown[k as usize] as isize } else { 0 };
            }
            37 => ret = self.overstrike as isize,
            38 => {
                rargs.push(A::I(ai(1)));
                self.overstrike = ai(1) != 0;
            }
            40 => ret = self.catcher as isize,
            41 => {
                rargs.push(A::I(ai(1)));
                self.catcher = ai(1);
            }
            42 => {
                rargs.push(A::I(ai(2)));
                args_now!();
                match self.setup.clipboard.clone() {
                    Some(s) => self.strncpyz(self.m(a(1)), &s, ai(2)),
                    None => *self.m(a(1)) = 0,
                }
                out.push(self.str_arg(a(1)));
            }
            43 => {
                let g = self.m(a(1)) as *mut GlConfig;
                std::ptr::write_bytes(g as *mut u8, 0, std::mem::size_of::<GlConfig>());
                let put = |d: &mut [u8], s: &[u8]| d[..s.len()].copy_from_slice(s);
                put(&mut (*g).renderer_string, b"llvmpipe (LLVM 21.1.0, 256 bits)");
                put(&mut (*g).vendor_string, b"Mesa");
                put(&mut (*g).version_string, b"4.5 (Compatibility Profile) Mesa 25.2.0");
                put(&mut (*g).extensions_string, b"GL_ARB_multitexture GL_EXT_texture_env_add GL_ARB_texture_compression");
                (*g).max_texture_size = 2048;
                (*g).max_active_textures = 4;
                (*g).color_bits = 32;
                (*g).depth_bits = 24;
                (*g).stencil_bits = 8;
                (*g).driver_type = self.setup.glconfig_driver;
                (*g).hardware_type = 0;
                (*g).device_supports_gamma = 1;
                (*g).texture_env_add_available = 1;
                (*g).vid_width = self.setup.vid.0;
                (*g).vid_height = self.setup.vid.1;
                (*g).window_aspect = self.setup.vid.0 as f32 / self.setup.vid.1 as f32;
                (*g).display_frequency = 60;
                (*g).is_fullscreen = 0;
                out.push(self.bytes(a(1), std::mem::size_of::<GlConfig>(), "glconfig_t"));
            }
            44 => {
                let c = self.m(a(1)) as *mut ClientState;
                (*c).connect_packet_count = self.connect_packet_count;
                (*c).conn_state = self.conn_state;
                let (s, u, m) = (self.servername.clone(), self.update_info.clone(), self.server_message.clone());
                self.strncpyz((*c).servername.as_mut_ptr(), &s, 1024);
                self.strncpyz((*c).update_info_string.as_mut_ptr(), &u, 1024);
                self.strncpyz((*c).message_string.as_mut_ptr(), &m, 1024);
                (*c).client_num = self.client_num;
                out.push(self.bytes(a(1), std::mem::size_of::<ClientState>(), "uiClientState_t"));
            }
            45 => {
                // UI_GETCONFIGSTRING
                rargs.push(A::I(ai(1)));
                rargs.push(A::I(ai(3)));
                args_now!();
                let i = ai(1);
                if i < 0 || i as usize >= MAX_CONFIGSTRINGS {
                    ret = 0;
                } else {
                    match self.configstrings[i as usize].clone() {
                        None => {
                            if ai(3) != 0 {
                                *self.m(a(2)) = 0;
                            }
                            ret = 0;
                        }
                        Some(s) => {
                            self.strncpyz(self.m(a(2)), &s, ai(3));
                            ret = 1;
                        }
                    }
                    out.push(self.str_arg(a(2)));
                }
            }
            46 => ret = self.pings.iter().filter(|p| !p.adr.is_empty()).count() as isize,
            47 => {
                rargs.push(A::I(ai(1)));
                let n = ai(1);
                if (0..MAX_PINGREQUESTS as i32).contains(&n) {
                    self.pings[n as usize].adr.clear();
                }
            }
            48 => {
                // UI_LAN_GETPING (CL_GetPing)
                rargs.push(A::I(ai(1)));
                rargs.push(A::I(ai(3)));
                args_now!();
                let n = ai(1);
                if !(0..MAX_PINGREQUESTS as i32).contains(&n) {
                    self.error(format!("CL_GetPing: index {n} out of range"));
                }
                self.ping_replies();
                let p = self.pings[n as usize].clone();
                let time;
                if p.adr.is_empty() {
                    *self.m(a(2)) = 0;
                    time = 0;
                } else {
                    self.strncpyz(self.m(a(2)), &p.adr, ai(3));
                    let mut t = p.time;
                    if t == 0 {
                        t = self.realtime - p.start;
                        let max = self.cvar_int(b"cl_maxPing").max(100);
                        if t < max {
                            t = 0;
                        }
                    }
                    time = t;
                }
                *(self.m(a(4)) as *mut i32) = time;
                out.push(self.str_arg(a(2)));
                out.push(A::I(time));
            }
            49 => {
                rargs.push(A::I(ai(1)));
                rargs.push(A::I(ai(3)));
                args_now!();
                let n = ai(1);
                if !(0..MAX_PINGREQUESTS as i32).contains(&n) {
                    self.error(format!("CL_GetPingInfo: index {n} out of range"));
                }
                let p = self.pings[n as usize].clone();
                if p.adr.is_empty() {
                    if ai(3) != 0 {
                        *self.m(a(2)) = 0;
                    }
                } else {
                    self.strncpyz(self.m(a(2)), &p.info, ai(3));
                }
                out.push(self.str_arg(a(2)));
            }
            50 => {
                // UI_CVAR_REGISTER
                rargs.push(self.ptr_arg(a(1)));
                rargs.push(self.str_arg(a(2)));
                rargs.push(self.str_arg(a(3)));
                rargs.push(A::I(ai(4)));
                args_now!();
                let n = read_cstr(self.m(a(2)));
                let v = read_cstr(self.m(a(3)));
                let i = self.cvar_get(&n, &v, ai(4));
                if a(1) != 0 {
                    let vc = self.m(a(1)) as *mut VmCvar;
                    (*vc).handle = i as i32;
                    (*vc).modification_count = -1;
                    self.cvar_update(vc);
                    out.push(self.bytes(a(1), std::mem::size_of::<VmCvar>(), "vmCvar_t"));
                }
            }
            51 => {
                rargs.push(self.ptr_arg(a(1)));
                args_now!();
                self.cvar_update(self.m(a(1)) as *mut VmCvar);
                out.push(self.bytes(a(1), std::mem::size_of::<VmCvar>(), "vmCvar_t"));
            }
            52 => ret = self.setup.memory_remaining as isize,
            53 => {
                // UI_GET_CDKEY (CLUI_GetCDKey; fs_game is empty)
                rargs.push(A::I(ai(2)));
                let p = self.m(a(1));
                std::ptr::copy_nonoverlapping(self.cdkey.as_ptr(), p, 16);
                *p.add(16) = 0;
                out.push(self.bytes(a(1), 17, "cdkey"));
            }
            54 => {
                rargs.push(self.bytes(a(1), 16, "cdkey"));
                let p = self.m(a(1));
                std::ptr::copy_nonoverlapping(p, self.cdkey.as_mut_ptr(), 16);
            }
            55 => {
                rargs.push(self.str_arg(a(1)));
                rargs.push(A::I(ai(2)));
            }
            56 => {
                rargs.push(A::I(ai(1)));
                for k in 0..3 {
                    *(self.m(a(2)) as *mut f32).add(k) = -16.0;
                    *(self.m(a(3)) as *mut f32).add(k) = 16.0;
                }
            }
            57..=61 => {
                // the botlib's script parser: not for q3_ui
                ret = 0;
            }
            63 => {
                rargs.push(self.str_arg(a(1)));
                rargs.push(self.str_arg(a(2)));
            }
            64 => {
                ret = 0;
            }
            65 => {
                // UI_LAN_GETSERVERCOUNT
                rargs.push(A::I(ai(1)));
                self.server_lists();
                let s = ai(1);
                ret = if (0..4).contains(&s) { self.num_servers[s as usize] } else { 0 } as isize;
            }
            66 | 67 => {
                // UI_LAN_GETSERVERADDRESSSTRING, UI_LAN_GETSERVERINFO
                rargs.push(A::I(ai(1)));
                rargs.push(A::I(ai(2)));
                rargs.push(A::I(ai(4)));
                args_now!();
                let (s, n) = (ai(1), ai(2));
                let list = self.list(s);
                let v = if n >= 0 && (n as usize) < list.len() {
                    if num == 66 {
                        list[n as usize].adr.clone()
                    } else {
                        list[n as usize].info.clone()
                    }
                } else {
                    Vec::new()
                };
                self.strncpyz(self.m(a(3)), &v, ai(4));
                out.push(self.str_arg(a(3)));
            }
            68..=74 | 76..=80 | 82..=85 | 87 => {
                // the calls q3_ui does not make: their arguments recorded
                // (i: an int, s: a string), answered 0
                let kinds: &[u8] = match num {
                    68 => b"iii",
                    69 | 70 | 76 | 77 | 78 | 87 => b"i",
                    71 | 72 => b"",
                    73 => b"iss",
                    74 => b"is",
                    79 | 85 => b"iiiii",
                    80 => b"sss",
                    82 => b"s",
                    _ => b"ii",
                };
                for (i, k) in kinds.iter().enumerate() {
                    rargs.push(if *k == b's' { self.str_arg(a(i + 1)) } else { A::I(ai(i + 1)) });
                }
            }
            75 => {
                rargs.push(self.str_arg(a(1)));
                ret = 0;
            }
            81 => {
                // UI_VERIFY_CDKEY (CL_CDKeyValidate)
                rargs.push(self.str_arg(a(1)));
                rargs.push(self.str_arg(a(2)));
                let k = read_cstr(self.m(a(1)));
                let c = if a(2) == 0 { None } else { Some(read_cstr(self.m(a(2)))) };
                ret = cdkey_validate(&k, c.as_deref()) as isize;
            }
            86 => {
                rargs.push(A::I(ai(1)));
                rargs.push(A::I(ai(2)));
                rargs.push(A::I(ai(3)));
                let h = self.fs_handle(ai(1));
                ret = qcommon::files::FS_Seek(h, ai(2) as std::ffi::c_long, ai(3)) as isize;
            }
            _ => {
                args_now!();
                self.error(format!("Bad UI system trap: {num}"));
            }
        }
        if let Ev::Sys(r) = &mut self.events[idx] {
            r.args = rargs;
            r.out = out;
            r.ret = ret as i64;
        }
        ret
    }

    /// FS_GetModList (qcommon's, through the test shims, frees the system
    /// file lists with the wrong allocator): "dir\0description\0" for each
    /// directory of the home and base paths, other than baseq3, that holds a
    /// .pk3, the description from its description.txt, else the name.
    unsafe fn mod_list(&mut self, buf: *mut u8, size: i32) -> i32 {
        let mut names: Vec<String> = Vec::new();
        for root in [MOD_ROOTS[0], MOD_ROOTS[1]] {
            let Some(root) = root.get() else { continue };
            let Ok(rd) = std::fs::read_dir(root) else { continue };
            let mut v: Vec<String> = rd.filter_map(|e| e.ok()).filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().to_string()).collect();
            v.sort();
            for n in v {
                if n.eq_ignore_ascii_case("baseq3") || names.iter().any(|x| x.eq_ignore_ascii_case(&n)) {
                    continue;
                }
                let has_pk3 = std::fs::read_dir(root.join(&n))
                    .map(|d| d.filter_map(|e| e.ok()).any(|e| e.file_name().to_string_lossy().to_lowercase().ends_with(".pk3")))
                    .unwrap_or(false);
                if has_pk3 {
                    names.push(n);
                }
            }
        }
        let mut out: Vec<u8> = Vec::new();
        let mut count = 0;
        for n in names {
            let mut desc = n.clone().into_bytes();
            for root in [MOD_ROOTS[0], MOD_ROOTS[1]] {
                if let Some(Ok(d)) = root.get().map(|r| std::fs::read(r.join(&n).join("description.txt"))) {
                    desc = d.split(|&c| c == b'\n').next().unwrap_or(&[]).to_vec();
                    break;
                }
            }
            let entry = [n.as_bytes(), b"\0", &desc[..], b"\0"].concat();
            if out.len() + entry.len() + 1 > size as usize {
                break;
            }
            out.extend_from_slice(&entry);
            count += 1;
        }
        std::ptr::copy_nonoverlapping(out.as_ptr(), buf, out.len());
        *buf.add(out.len()) = 0;
        count
    }

    fn list(&self, source: i32) -> Vec<FakeServer> {
        match source {
            0 => self.setup.local.clone(),
            1 => self.setup.mplayer.clone(),
            2 => self.setup.global.clone(),
            _ => Vec::new(),
        }
    }

    /// The lists the masters and the LAN broadcast send, once due.
    fn server_lists(&mut self) {
        for s in 0..3 {
            if let Some(t) = self.list_due[s] {
                if self.realtime >= t {
                    let n = self.list(s as i32).len() as i32;
                    self.num_servers[s] = if s == 2 && !self.setup.master_answers { -1 } else { n };
                    self.list_due[s] = None;
                }
            }
        }
    }

    /// The replies to pings, once due.
    fn ping_replies(&mut self) {
        let all: Vec<FakeServer> = [self.setup.local.clone(), self.setup.global.clone(), self.setup.mplayer.clone()].concat();
        for p in self.pings.iter_mut() {
            if p.adr.is_empty() || p.time != 0 {
                continue;
            }
            if let Some(s) = all.iter().find(|s| s.adr == p.adr || s.adr == [&p.adr[..], b":27960"].concat()) {
                if let Some(ping) = s.ping {
                    if self.realtime - p.start >= ping {
                        p.time = ping.max(1);
                        p.info = s.info.clone();
                    }
                }
            }
        }
    }

    /// EXEC_NOW: the commands the ui runs at once (ping, s_enable_a3d ...)
    unsafe fn execute_now(&mut self, text: &[u8]) {
        let argv = tokenize(text);
        if argv.is_empty() {
            return;
        }
        let cmd = lower(&argv[0]);
        self.note(format!("execute now \"{}\"", show_bytes(text)));
        if let Some(f) = COMMAND_EXT {
            if f(self, &argv, true) {
                return;
            }
        }
        match &cmd[..] {
            b"ping" => {
                if argv.len() != 2 {
                    self.console.extend_from_slice(b"usage: ping [server]\n");
                    return;
                }
                // NET_StringToAdr: our made-up addresses are dotted quads
                let adr = &argv[1];
                let ok = adr.iter().all(|c| c.is_ascii_digit() || *c == b'.' || *c == b':') && adr.contains(&b'.');
                if !ok {
                    return;
                }
                let norm = if adr.contains(&b':') { adr.clone() } else { [&adr[..], b":27960"].concat() };
                // CL_GetFreePing: a free slot, else the oldest
                let mut slot = self.pings.iter().position(|p| p.adr.is_empty());
                if slot.is_none() {
                    let mut best = 0;
                    let mut oldest = i32::MAX;
                    for (i, p) in self.pings.iter().enumerate() {
                        if p.start < oldest {
                            oldest = p.start;
                            best = i;
                        }
                    }
                    slot = Some(best);
                }
                let s = slot.unwrap();
                self.pings[s] = Ping { adr: norm, start: self.realtime, time: 0, info: Vec::new() };
            }
            _ => {}
        }
    }

    /// Cbuf_Execute: the commands the ui appended, as the client runs them
    /// at the start of the next frame. Returns whether the module must be
    /// restarted (vid_restart, snd_restart).
    pub unsafe fn cbuf_execute(&mut self) {
        let mut guard = 0;
        while !self.cbuf.is_empty() {
            guard += 1;
            if guard > 1000 {
                self.note("Cbuf_Execute: too many commands".into());
                self.cbuf.clear();
                break;
            }
            let text = self.cbuf.clone();
            let mut quotes = 0;
            let mut i = 0;
            while i < text.len() {
                if text[i] == b'"' {
                    quotes += 1;
                }
                if quotes & 1 == 0 && text[i] == b';' {
                    break;
                }
                if text[i] == b'\n' || text[i] == b'\r' {
                    break;
                }
                i += 1;
            }
            let line = text[..i.min(1023)].to_vec();
            self.cbuf = if i == text.len() { Vec::new() } else { text[i + 1..].to_vec() };
            self.execute_string(&line);
        }
    }

    /// Cmd_ExecuteString, for the commands the ui sends.
    pub unsafe fn execute_string(&mut self, text: &[u8]) {
        let argv = tokenize(text);
        if argv.is_empty() {
            return;
        }
        let cmd = lower(&argv[0]);
        self.note(format!("execute \"{}\"", show_bytes(text)));
        if let Some(f) = COMMAND_EXT {
            if f(self, &argv, false) {
                return;
            }
        }
        match &cmd[..] {
            b"set" | b"seta" | b"sets" | b"setu" => {
                if argv.len() >= 3 {
                    let v: Vec<u8> = argv[2..].join(&b' ');
                    if let Some(i) = self.cvar_set2(&argv[1], Some(&v), false) {
                        match &cmd[..] {
                            b"seta" => self.cvars[i].flags |= CVAR_ARCHIVE,
                            b"sets" => self.cvars[i].flags |= CVAR_SERVERINFO,
                            b"setu" => self.cvars[i].flags |= CVAR_USERINFO,
                            _ => {}
                        }
                    }
                }
            }
            b"reset" => {
                if argv.len() == 2 {
                    self.cvar_set2(&argv[1], None, false);
                }
            }
            b"vstr" => {
                if argv.len() == 2 {
                    let mut v = self.cvar_string(&argv[1]);
                    v.push(b'\n');
                    v.extend_from_slice(&self.cbuf);
                    self.cbuf = v;
                }
            }
            b"localservers" => {
                self.num_servers[0] = 0;
                self.list_due[0] = Some(self.realtime + 30);
            }
            b"globalservers" => {
                let s = if argv.len() > 1 && c_atoi(&argv[1]) == 0 { 2 } else { 1 };
                self.num_servers[s] = -1;
                self.list_due[s] = Some(self.realtime + 120);
            }
            b"ping" => self.execute_now(text),
            b"vid_restart" | b"snd_restart" => self.restart = true,
            b"disconnect" => {
                self.conn_state = CA_DISCONNECTED;
                self.configstrings = vec![None; MAX_CONFIGSTRINGS];
            }
            b"connect" | b"map" | b"spmap" | b"devmap" | b"spdevmap" => {
                self.conn_state = CA_CONNECTING;
                self.servername = argv.get(1).cloned().unwrap_or_default();
            }
            _ => {
                if let Some(i) = self.find_var(&argv[0]) {
                    // Cvar_Command
                    if argv.len() > 1 {
                        let n = self.cvars[i].name.clone();
                        self.cvar_set2(&n, Some(&argv[1]), false);
                    }
                }
                // anything else is the engine's or the server's: recorded only
            }
        }
    }
}

/// A shader the renderer would find: an image file of that name (with
/// .tga or .jpg), or a shader of the scripts.
pub unsafe fn shader_exists(name: &[u8]) -> bool {
    let base: Vec<u8> = match name.iter().rposition(|&c| c == b'.') {
        Some(p) if !name[p..].contains(&b'/') => name[..p].to_vec(),
        _ => name.to_vec(),
    };
    if Host::file_exists(&[&base[..], b".tga"].concat()) || Host::file_exists(&[&base[..], b".jpg"].concat()) {
        return true;
    }
    shader_names().contains(&lower(&base))
}

/// The names of the shaders in scripts/*.shader (lower case).
fn shader_names() -> &'static std::collections::HashSet<Vec<u8>> {
    static S: std::sync::OnceLock<std::collections::HashSet<Vec<u8>>> = std::sync::OnceLock::new();
    S.get_or_init(|| unsafe {
        let mut set = std::collections::HashSet::new();
        let mut list = vec![0u8; 65536];
        let n = qcommon::files::FS_GetFileList(
            c"scripts".as_ptr(),
            c".shader".as_ptr(),
            list.as_mut_ptr() as *mut c_char,
            list.len() as c_int,
        );
        let mut off = 0;
        for _ in 0..n {
            let f = read_cstr(list.as_ptr().add(off));
            off += f.len() + 1;
            let path = cstr(&[b"scripts/", &f[..]].concat());
            let mut buf: *mut c_void = null_mut();
            let len = qcommon::files::FS_ReadFile(path.as_ptr() as *const c_char, &mut buf);
            if len <= 0 {
                continue;
            }
            let text = std::slice::from_raw_parts(buf as *const u8, len as usize).to_vec();
            qcommon::files::FS_FreeFile(buf);
            // top-level names: the token before each depth-0 '{'
            let mut depth = 0;
            let mut last: Vec<u8> = Vec::new();
            let mut i = 0;
            while i < text.len() {
                let c = text[i];
                if c == b'/' && i + 1 < text.len() && text[i + 1] == b'/' {
                    while i < text.len() && text[i] != b'\n' {
                        i += 1;
                    }
                    continue;
                }
                if c == b'{' {
                    if depth == 0 && !last.is_empty() {
                        set.insert(lower(&last));
                    }
                    depth += 1;
                    i += 1;
                    continue;
                }
                if c == b'}' {
                    depth -= 1;
                    i += 1;
                    continue;
                }
                if c.is_ascii_whitespace() {
                    i += 1;
                    continue;
                }
                let st = i;
                while i < text.len() && !text[i].is_ascii_whitespace() && text[i] != b'{' && text[i] != b'}' {
                    i += 1;
                }
                if depth == 0 {
                    last = text[st..i].to_vec();
                }
            }
        }
        set
    })
}

/// CL_CDKeyValidate
pub fn cdkey_validate(key: &[u8], checksum: Option<&[u8]>) -> bool {
    if key.len() != 16 {
        return false;
    }
    if let Some(c) = checksum {
        if c.len() != 2 {
            return false;
        }
    }
    let mut sum: u8 = 0;
    for &k in key {
        let mut ch = k as i8;
        if (b'a' as i8..=b'z' as i8).contains(&ch) {
            ch -= 32;
        }
        match ch as u8 {
            b'2' | b'3' | b'7' | b'A' | b'B' | b'C' | b'D' | b'G' | b'H' | b'J' | b'L' | b'P' | b'R' | b'S' | b'T' | b'W' => {
                sum = sum.wrapping_add(ch as u8);
            }
            _ => return false,
        }
    }
    let chs = format!("{sum:02x}");
    match checksum {
        Some(c) => chs.as_bytes().eq_ignore_ascii_case(c),
        None => true,
    }
}

/// q3ru_syscall's handler: the current host.
pub unsafe extern "C" fn handler(args: *mut isize) -> isize {
    (*CURRENT).syscall(args)
}
