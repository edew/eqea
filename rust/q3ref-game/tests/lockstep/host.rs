//! The engine side of one game module: one `Host` per participant, each
//! with its own server state (cvars, configstrings, clients, the game data
//! the module located, the linked entities, the command buffer...), so that
//! two modules fed the same inputs can be run one after the other and
//! compared. The code follows code/server (sv_game.c's SV_GameSystemCalls,
//! sv_world.c, sv_init.c, sv_client.c, sv_main.c, sv_ccmds.c) and
//! code/qcommon (cvar.c, cmd.c), with the collision map from qcommon::cm,
//! files from qcommon::files, and these approximations (see lockstep.rs):
//! no network, snapshots or reliable command queues (server commands are
//! recorded), entities linked in sv_world.c's sector tree as the engine
//! does, botlib calls recorded and answered 0.
//!
//! Every syscall is recorded as a normalised `Rec` (see `A`), so two
//! modules' streams compare whatever their address spaces.

#![allow(dead_code, clippy::missing_safety_doc)]

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::ptr::null_mut;

use crate::walk::base as g;
use qcommon::cm::load as cml;
use qcommon::cm::test as cmt;
use qcommon::cm::trace as cmtr;

use crate::native::CallEnd;

extern "C" {
    fn atof(s: *const c_char) -> f64;
    fn atoi(s: *const c_char) -> c_int;
    fn lrintf(x: f32) -> i64;
    fn initstate(seed: u32, state: *mut c_char, n: usize) -> *mut c_char;
    fn setstate(state: *mut c_char) -> *mut c_char;
    fn random() -> std::ffi::c_long;
    // q_shared.c and q_math.c: q3shared's, by their C names
    fn Info_SetValueForKey(s: *mut c_char, key: *const c_char, value: *const c_char);
    fn Info_ValueForKey(s: *const c_char, key: *const c_char) -> *mut c_char;
    fn Q_CleanStr(s: *mut c_char) -> *mut c_char;
    fn Q_stricmp(a: *const c_char, b: *const c_char) -> c_int;
    fn COM_Parse(data: *mut *mut c_char) -> *mut c_char;
    fn RadiusFromBounds(mins: *const f32, maxs: *const f32) -> f32;
    fn ref_shim_take_output(buf: *mut c_char, size: c_int) -> c_int;
}

pub const MAX_GENTITIES: usize = 1024;
pub const ENTITYNUM_NONE: i32 = 1023;
pub const ENTITYNUM_WORLD: i32 = 1022;
pub const MAX_CONFIGSTRINGS: usize = 1024;
pub const MAX_CLIENTS: usize = 64;
pub const MAX_INFO_STRING: usize = 1024;
pub const BIG_INFO_STRING: usize = 8192;
pub const MAX_STRING_CHARS: usize = 1024;
pub const MAX_RELIABLE_COMMANDS: usize = 64;
pub const MAX_SNAPSHOT_ENTITIES: usize = 1024;
pub const MAX_MSGLEN: usize = 16384;
pub const SVF_NOCLIENT: i32 = 0x1;
pub const SVF_BOT: i32 = 0x8;
pub const SVF_BROADCAST: i32 = 0x20;
pub const SVF_PORTAL: i32 = 0x40;
pub const SVF_SINGLECLIENT: i32 = 0x100;
pub const SVF_NOSERVERINFO: i32 = 0x200;
pub const SVF_NOTSINGLECLIENT: i32 = 0x800;
pub const SVF_CLIENTMASK: i32 = 0x2;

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

// vmMain commands (g_public.h)
pub const GAME_INIT: i32 = 0;
pub const GAME_SHUTDOWN: i32 = 1;
pub const GAME_CLIENT_CONNECT: i32 = 2;
pub const GAME_CLIENT_BEGIN: i32 = 3;
pub const GAME_CLIENT_USERINFO_CHANGED: i32 = 4;
pub const GAME_CLIENT_DISCONNECT: i32 = 5;
pub const GAME_CLIENT_COMMAND: i32 = 6;
pub const GAME_CLIENT_THINK: i32 = 7;
pub const GAME_RUN_FRAME: i32 = 8;
pub const GAME_CONSOLE_COMMAND: i32 = 9;
pub const BOTAI_START_FRAME: i32 = 10;

pub fn game_cmd_name(c: i32) -> &'static str {
    match c {
        0 => "GAME_INIT",
        1 => "GAME_SHUTDOWN",
        2 => "GAME_CLIENT_CONNECT",
        3 => "GAME_CLIENT_BEGIN",
        4 => "GAME_CLIENT_USERINFO_CHANGED",
        5 => "GAME_CLIENT_DISCONNECT",
        6 => "GAME_CLIENT_COMMAND",
        7 => "GAME_CLIENT_THINK",
        8 => "GAME_RUN_FRAME",
        9 => "GAME_CONSOLE_COMMAND",
        10 => "BOTAI_START_FRAME",
        _ => "?",
    }
}

pub fn syscall_name(n: i32) -> String {
    let names = [
        "G_PRINT", "G_ERROR", "G_MILLISECONDS", "G_CVAR_REGISTER", "G_CVAR_UPDATE", "G_CVAR_SET",
        "G_CVAR_VARIABLE_INTEGER_VALUE", "G_CVAR_VARIABLE_STRING_BUFFER", "G_ARGC", "G_ARGV", "G_FS_FOPEN_FILE",
        "G_FS_READ", "G_FS_WRITE", "G_FS_FCLOSE_FILE", "G_SEND_CONSOLE_COMMAND", "G_LOCATE_GAME_DATA",
        "G_DROP_CLIENT", "G_SEND_SERVER_COMMAND", "G_SET_CONFIGSTRING", "G_GET_CONFIGSTRING", "G_GET_USERINFO",
        "G_SET_USERINFO", "G_GET_SERVERINFO", "G_SET_BRUSH_MODEL", "G_TRACE", "G_POINT_CONTENTS", "G_IN_PVS",
        "G_IN_PVS_IGNORE_PORTALS", "G_ADJUST_AREA_PORTAL_STATE", "G_AREAS_CONNECTED", "G_LINKENTITY",
        "G_UNLINKENTITY", "G_ENTITIES_IN_BOX", "G_ENTITY_CONTACT", "G_BOT_ALLOCATE_CLIENT", "G_BOT_FREE_CLIENT",
        "G_GET_USERCMD", "G_GET_ENTITY_TOKEN", "G_FS_GETFILELIST", "G_DEBUG_POLYGON_CREATE",
        "G_DEBUG_POLYGON_DELETE", "G_REAL_TIME", "G_SNAPVECTOR", "G_TRACECAPSULE", "G_ENTITY_CONTACTCAPSULE",
        "G_FS_SEEK",
    ];
    let traps = [
        "TRAP_MEMSET", "TRAP_MEMCPY", "TRAP_STRNCPY", "TRAP_SIN", "TRAP_COS", "TRAP_ATAN2", "TRAP_SQRT",
        "TRAP_MATRIXMULTIPLY", "TRAP_ANGLEVECTORS", "TRAP_PERPENDICULARVECTOR", "TRAP_FLOOR", "TRAP_CEIL",
        "TRAP_TESTPRINTINT", "TRAP_TESTPRINTFLOAT",
    ];
    if n >= 0 && (n as usize) < names.len() {
        names[n as usize].to_string()
    } else if (100..100 + traps.len() as i32).contains(&n) {
        traps[(n - 100) as usize].to_string()
    } else if n >= 200 {
        match botlib_calls().get(&n) {
            Some((name, _)) => name.clone(),
            None => format!("BOTLIB_{n}"),
        }
    } else {
        format!("syscall {n}")
    }
}

/// Points libc's random() at a state buffer of the test's own between
/// calls into a module: initstate / setstate write the old state's
/// position into the old buffer, so libc must never be left pointing into
/// a host that may be freed.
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

/// The botlib imports: number -> (name, for each argument whether it is a
/// pointer), from id's g_public.h (the enum) and g_syscalls.c (the
/// trap_* wrappers and their parameter types). Only the arguments a call
/// passes are recorded: the rest of the syscall's array is whatever the
/// caller's registers held.
pub fn botlib_calls() -> &'static HashMap<i32, (String, Vec<bool>)> {
    static T: std::sync::OnceLock<HashMap<i32, (String, Vec<bool>)>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let public = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../upstream/code/game/g_public.h"));
        let calls = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../upstream/code/game/g_syscalls.c"));
        let mut num = HashMap::new();
        let mut n = -1;
        let mut on = false;
        for l in public.lines() {
            let l = l.split("//").next().unwrap().trim();
            if l.starts_with("BOTLIB_SETUP") {
                on = true;
            }
            if !on {
                continue;
            }
            if l.starts_with('}') {
                break;
            }
            let e = l.trim_end_matches(',');
            if e.is_empty() {
                continue;
            }
            let mut it = e.split('=');
            let name = it.next().unwrap().trim().to_string();
            n = match it.next() {
                Some(v) => v.trim().parse().unwrap(),
                None => n + 1,
            };
            num.insert(name, n);
        }
        let mut out = HashMap::new();
        let mut params: Vec<(String, bool)> = Vec::new();
        for l in calls.lines() {
            if !l.starts_with(' ') && !l.starts_with('\t') && l.contains('(') && l.trim_end().ends_with('{') {
                // a wrapper's signature
                let inner = &l[l.find('(').unwrap() + 1..l.rfind(')').unwrap()];
                params = inner
                    .split(',')
                    .map(|p| {
                        let p = p.trim();
                        let name = p.rsplit(|c: char| !(c.is_alphanumeric() || c == '_')).find(|s| !s.is_empty()).unwrap_or("");
                        (name.to_string(), p.contains('*') || p.contains("vec3_t") || p.contains('['))
                    })
                    .collect();
            }
            if let Some(at) = l.find("syscall( BOTLIB_") {
                let s = &l[at + "syscall(".len()..];
                // the top-level arguments
                let mut depth = 0;
                let mut args = vec![String::new()];
                for ch in s.chars() {
                    match ch {
                        '(' => depth += 1,
                        ')' if depth == 0 => break,
                        ')' => depth -= 1,
                        ',' if depth == 0 => {
                            args.push(String::new());
                            continue;
                        }
                        _ => {}
                    }
                    args.last_mut().unwrap().push(ch);
                }
                let name = args[0].trim().to_string();
                let ptrs = args[1..]
                    .iter()
                    .map(|a| {
                        let a = a.trim();
                        params.iter().any(|(p, ptr)| *ptr && p == a)
                    })
                    .collect();
                if let Some(&n) = num.get(&name) {
                    out.insert(n, (name, ptrs));
                }
            }
        }
        out
    })
}

/// A normalised syscall argument or output.
#[derive(Clone, PartialEq, Debug)]
pub enum A {
    I(i32),
    /// float bits
    F(u32),
    S(Vec<u8>),
    Null,
    /// a pointer into the module's g_entities, as an entity number
    Ent(i32),
    /// a pointer elsewhere, by the data object it points into
    Ptr(String),
    V3([u32; 3]),
    /// raw bytes of a struct with no pointers (sharedEntity_t, trace_t,
    /// usercmd_t, vmCvar_t, qtime_t, a file's bytes ...)
    Bytes(&'static str, Vec<u8>),
    List(Vec<i32>),
    /// a struct a call wrote, with the bytes it changed: the bytes neither
    /// side's call changed are the module's own (an out-struct the module
    /// did not initialise, a field the botlib does not set)
    Out(&'static str, Written),
}

/// Bytes and which of them a call changed. Equal when the bytes either
/// side changed are equal.
#[derive(Clone, Debug)]
pub struct Written(pub Vec<u8>, pub Vec<bool>);

impl PartialEq for Written {
    fn eq(&self, o: &Written) -> bool {
        self.0.len() == o.0.len() && (0..self.0.len()).all(|j| (!self.1[j] && !o.1[j]) || self.0[j] == o.0[j])
    }
}

impl Written {
    /// Both sides' bytes, the ones neither changed zeroed.
    pub fn masked(a: &Written, b: &Written) -> (Vec<u8>, Vec<u8>) {
        let keep = |j: usize| a.1.get(j).copied().unwrap_or(true) || b.1.get(j).copied().unwrap_or(true);
        let m = |w: &Written| w.0.iter().enumerate().map(|(j, &x)| if keep(j) { x } else { 0 }).collect::<Vec<u8>>();
        (m(a), m(b))
    }
}

impl A {
    pub fn show(&self) -> String {
        match self {
            A::I(x) => format!("{x}"),
            A::F(b) => format!("{}f({b:#x})", f32::from_bits(*b)),
            A::S(s) => format!("\"{}\"", crate::walk::show_bytes(s)),
            A::Null => "NULL".into(),
            A::Ent(i) => format!("&g_entities[{i}]"),
            A::Ptr(s) => format!("&{s}"),
            A::V3(v) => format!(
                "({} {} {})",
                f32::from_bits(v[0]),
                f32::from_bits(v[1]),
                f32::from_bits(v[2])
            ),
            A::Bytes(t, b) => format!("{t}[{} bytes]", b.len()),
            A::Out(t, w) => format!("{t}[{} bytes, {} written]", w.0.len(), w.1.iter().filter(|&&x| x).count()),
            A::List(l) => format!("{l:?}"),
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

/// What happens across the module interface, in order.
#[derive(Clone, PartialEq, Debug)]
pub enum Ev {
    /// vmMain(cmd, args...) entered
    Call(i32, Vec<i32>),
    Sys(Rec),
    /// vmMain returned (an int, or GAME_CLIENT_CONNECT's string or NULL)
    Ret(A),
    /// vmMain abandoned by q3rg_abort (G_ERROR, an engine error)
    Aborted,
    /// something the engine did (an error, a drop, a restart ...)
    Engine(String),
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

fn cstr(b: &[u8]) -> Vec<u8> {
    let mut v = b.to_vec();
    v.push(0);
    v
}

unsafe fn c_atof(b: &[u8]) -> f32 {
    let s = cstr(b);
    atof(s.as_ptr() as *const c_char) as f32
}

unsafe fn c_atoi(b: &[u8]) -> i32 {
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

/// cmd.c's Cmd_TokenizeString, through qcommon's (the same code), copied
/// out of qcommon's globals.
pub unsafe fn tokenize(text: &[u8]) -> Vec<Vec<u8>> {
    let t = cstr(text);
    qcommon::cmd::Cmd_TokenizeString(t.as_ptr() as *const c_char);
    (0..qcommon::cmd::Cmd_Argc()).map(|i| read_cstr(qcommon::cmd::Cmd_Argv(i) as *const u8)).collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum CState {
    Free = 0,
    Zombie = 1,
    Connected = 2,
    Primed = 3,
    Active = 4,
}

#[derive(Clone)]
pub struct Client {
    pub state: CState,
    pub userinfo: Vec<u8>,
    pub name: Vec<u8>,
    pub last_usercmd: g::usercmd_t,
    pub gentity: bool,
    pub ip: Vec<u8>,
    pub zombie_since: i32,
    pub ping: i32,
    /// netchan.remoteAddress.type == NA_BOT (until the slot is taken by a
    /// new connection, as in the engine)
    pub bot: bool,
    pub server_cmds: u32,
    /// the reliable command queue (SV_AddServerCommand): only bots read
    /// theirs (SV_BotGetConsoleMessage); a scripted client acknowledges
    /// everything it is sent while connected
    pub rel_seq: i32,
    pub rel_ack: i32,
    pub rel_cmds: Vec<Vec<u8>>,
    /// the entity numbers of the last snapshot built for a bot
    pub snap: Vec<i32>,
}

impl Default for Client {
    fn default() -> Self {
        Client {
            state: CState::Free,
            userinfo: Vec::new(),
            name: Vec::new(),
            last_usercmd: unsafe { std::mem::zeroed() },
            gentity: false,
            ip: Vec::new(),
            zombie_since: 0,
            ping: 999,
            bot: false,
            server_cmds: 0,
            rel_seq: 0,
            rel_ack: 0,
            rel_cmds: vec![Vec::new(); MAX_RELIABLE_COMMANDS],
            snap: Vec::new(),
        }
    }
}

#[derive(Clone, Copy)]
pub struct SvEnt {
    pub sector: i32,
    pub num_clusters: i32,
    pub clusternums: [i32; 16],
    pub last_cluster: i32,
    pub areanum: i32,
    pub areanum2: i32,
    pub snapshot_counter: i32,
}

impl Default for SvEnt {
    fn default() -> Self {
        SvEnt { sector: -1, num_clusters: 0, clusternums: [0; 16], last_cluster: 0, areanum: 0, areanum2: 0, snapshot_counter: 0 }
    }
}

#[derive(Clone)]
pub struct Sector {
    pub axis: i32,
    pub dist: f32,
    pub children: [usize; 2],
    /// entity numbers, newest first (the engine's linked list)
    pub ents: Vec<i32>,
}

/// One participant: a module and how to reach its memory.
pub trait Participant {
    fn label(&self) -> &str;
    /// a fresh load (VM_Create) and dllEntry
    fn fresh(&mut self);
    fn call(&mut self, args: &[c_int; 13]) -> CallEnd;
    /// a pointer the module passed -> a pointer here
    fn mem(&self, a: isize) -> *mut u8;
    /// the data object a pointer points into, "name+off", if known
    fn name_of(&self, a: isize) -> Option<String>;
    fn native(&self) -> Option<&crate::native::Native> {
        None
    }
    /// the ABI pointer size (8 native, 4 QVM)
    fn ptr_size(&self) -> usize {
        8
    }
}

impl Participant for crate::native::Native {
    fn label(&self) -> &str {
        &self.label
    }
    fn fresh(&mut self) {
        crate::native::Native::fresh(self)
    }
    fn call(&mut self, args: &[c_int; 13]) -> CallEnd {
        crate::native::Native::call(self, args)
    }
    fn mem(&self, a: isize) -> *mut u8 {
        a as *mut u8
    }
    fn name_of(&self, a: isize) -> Option<String> {
        self.data_name(a as usize)
    }
    fn native(&self) -> Option<&crate::native::Native> {
        Some(self)
    }
}

pub static mut CURRENT: *mut Host = null_mut();

/// When the lockstep compares the modules' internal state (LOCKSTEP_STATE):
/// every gentity_t, gclient_t, level_locals_t and bot_state_t field after
/// every engine action (`op`) or every frame (`frame`), with the module
/// globals the syscall pointers point into named; or never (`none`, the
/// default unless Q3H_STATE=1 asks for `op`): then the modules are compared
/// only on what the engine sees of them (the calls, the syscalls, and
/// sharedEntity_t / playerState_t, which the engine reads in place), so a
/// refactor of the Rust module's data does not break the comparison.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StateMode {
    None,
    Op,
    Frame,
}

pub fn state_mode() -> StateMode {
    static MODE: std::sync::OnceLock<StateMode> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("LOCKSTEP_STATE").as_deref() {
        Ok("op") => StateMode::Op,
        Ok("frame") => StateMode::Frame,
        Ok("none") => StateMode::None,
        Err(_) if q3testkit::state::enabled() => StateMode::Op,
        Err(_) => StateMode::None,
        Ok(v) => panic!("LOCKSTEP_STATE must be op, frame or none, not {v:?}"),
    })
}

/// What counts the run shows, per case.
#[derive(Default, Clone, Debug)]
pub struct Counts {
    pub module_calls: u64,
    pub syscalls: u64,
    pub botlib: u64,
    pub server_cmds: u64,
    pub console_cmds: u64,
    pub traces: u64,
    pub drops: u64,
    pub restarts: u64,
    /// the bots' own chat (say, say_team, tell and the voice commands)
    pub bot_chats: u64,
}

pub struct Host {
    pub part: Box<dyn Participant>,
    pub mp: bool,
    pub cvars: Vec<Cvar>,
    /// newest first, as cvar_vars
    pub cvar_list: Vec<usize>,
    pub cvar_index: HashMap<Vec<u8>, usize>,
    pub modified_flags: i32,
    pub configstrings: Vec<Vec<u8>>,
    pub clients: Vec<Client>,
    pub argv: Vec<Vec<u8>>,
    pub gentities: isize,
    pub num_entities: i32,
    pub gentity_size: i32,
    pub game_clients: isize,
    pub game_client_size: i32,
    pub sv_ents: Vec<SvEnt>,
    pub sectors: Vec<Sector>,
    pub portals: Vec<c_int>,
    pub fs_handles: Vec<c_int>,
    pub entity_parse: *mut c_char,
    pub cbuf: Vec<u8>,
    pub millis: i32,
    pub rand_state: Box<[u8; 256]>,
    pub events: Vec<Ev>,
    pub console: Vec<u8>,
    pub svs_time: i32,
    pub restart_time: i32,
    pub server_id: i32,
    pub frame_time: i32,
    pub loading: bool,
    pub restarting: bool,
    pub running: bool,
    /// why the server stopped (an error), if it did
    pub ended: Option<String>,
    pub depth: i32,
    pub counts: Counts,
    pub mapname: Vec<u8>,
    pub random_seed: i32,
    /// CM_LoadMap's checksum of the map (sv_mapChecksum)
    pub map_checksum: i32,
    /// this host's copy of the botlib (sv_bot.c's botlib_export)
    pub botlib_export: *mut bl::botlib_export_s,
    pub botlib_import: Box<bl::botlib_import_s>,
    pub botlib_handle: *mut c_void,
    /// the botlib's zone memory (BotImport_GetMemory)
    pub zone: std::collections::HashSet<usize>,
    /// cmd.c's cmd_wait
    pub cmd_wait: i32,
    /// sv_bot.c's bot_enable, latched at SV_InitGameProgs
    pub bot_enable: bool,
    /// sv_bot.c's debugpolygons (bot_maxdebugpolys of them): in use or not
    pub debug_polys: Vec<bool>,
    /// the botlib's zone and hunk memory (BotImport_GetMemory, _HunkAlloc)
    pub hunk: Vec<*mut c_void>,
    /// Hunk_SetMark done (the end of SV_SpawnServer): a botlib hunk
    /// allocation then is an error
    pub hunk_mark: bool,
    pub snapshot_counter: i32,
}

impl Host {
    pub fn new(part: Box<dyn Participant>, mp: bool) -> Box<Host> {
        let mut h = Box::new(Host {
            part,
            mp,
            cvars: Vec::new(),
            cvar_list: Vec::new(),
            cvar_index: HashMap::new(),
            modified_flags: 0,
            configstrings: vec![Vec::new(); MAX_CONFIGSTRINGS],
            clients: vec![Client::default(); MAX_CLIENTS],
            argv: Vec::new(),
            gentities: 0,
            num_entities: 0,
            gentity_size: 0,
            game_clients: 0,
            game_client_size: 0,
            sv_ents: vec![SvEnt::default(); MAX_GENTITIES],
            sectors: Vec::new(),
            portals: Vec::new(),
            fs_handles: Vec::new(),
            entity_parse: null_mut(),
            cbuf: Vec::new(),
            millis: 0,
            rand_state: Box::new([0; 256]),
            events: Vec::new(),
            console: Vec::new(),
            svs_time: 0,
            restart_time: 0,
            server_id: 0,
            frame_time: 0,
            loading: false,
            restarting: false,
            running: false,
            ended: None,
            depth: 0,
            counts: Counts::default(),
            mapname: Vec::new(),
            random_seed: 0,
            map_checksum: 0,
            botlib_export: null_mut(),
            botlib_import: Box::new(unsafe { std::mem::zeroed() }),
            botlib_handle: null_mut(),
            zone: std::collections::HashSet::new(),
            cmd_wait: 0,
            bot_enable: false,
            debug_polys: Vec::new(),
            hunk: Vec::new(),
            hunk_mark: false,
            snapshot_counter: 0,
        });
        unsafe {
            initstate(1, h.rand_state.as_mut_ptr() as *mut c_char, 256);
            rand_idle();
        }
        h
    }

    pub fn label(&self) -> String {
        self.part.label().to_string()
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
        self.cvar_list.insert(0, i);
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
        let cheats = self.find_var(b"sv_cheats").map(|k| self.cvars[k].integer).unwrap_or(0);
        let v = &mut self.cvars[i];
        if !force {
            if v.flags & CVAR_ROM != 0 {
                self.console.extend_from_slice(&[&v.name[..], b" is read only.\n"].concat());
                return Some(i);
            }
            if v.flags & CVAR_INIT != 0 {
                self.console.extend_from_slice(&[&v.name[..], b" is write protected.\n"].concat());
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
            if (v.flags & CVAR_CHEAT) != 0 && cheats == 0 {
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

    pub unsafe fn cvar_set(&mut self, name: &str, value: &str) {
        self.cvar_set2(name.as_bytes(), Some(value.as_bytes()), true);
    }

    pub fn cvar_string(&self, name: &[u8]) -> Vec<u8> {
        self.find_var(name).map(|i| self.cvars[i].string.clone()).unwrap_or_default()
    }

    pub fn cvar_int(&self, name: &[u8]) -> i32 {
        self.find_var(name).map(|i| self.cvars[i].integer).unwrap_or(0)
    }

    pub fn cvar_value(&self, name: &[u8]) -> f32 {
        self.find_var(name).map(|i| self.cvars[i].value).unwrap_or(0.0)
    }

    /// Cvar_InfoString / Cvar_InfoString_Big
    pub unsafe fn info_string(&self, bit: i32, big: bool) -> Vec<u8> {
        let mut info = vec![0u8; if big { BIG_INFO_STRING } else { MAX_INFO_STRING }];
        for &i in &self.cvar_list {
            let v = &self.cvars[i];
            if v.flags & bit != 0 {
                let k = cstr(&v.name);
                let s = cstr(&v.string);
                if big {
                    q3shared::q_shared::Info_SetValueForKey_Big(info.as_mut_ptr() as *mut c_char, k.as_ptr() as _, s.as_ptr() as _);
                } else {
                    Info_SetValueForKey(info.as_mut_ptr() as *mut c_char, k.as_ptr() as _, s.as_ptr() as _);
                }
            }
        }
        read_cstr(info.as_ptr())
    }

    pub fn maxclients(&self) -> usize {
        (self.cvar_int(b"sv_maxclients").clamp(1, MAX_CLIENTS as i32)) as usize
    }

    // ------------------------------------------------------ module memory

    fn m(&self, a: isize) -> *mut u8 {
        if a == 0 {
            return null_mut();
        }
        self.part.mem(a)
    }

    unsafe fn str_arg(&self, a: isize) -> A {
        if a == 0 {
            return A::Null;
        }
        A::S(read_cstr(self.m(a)))
    }

    unsafe fn v3_arg(&self, a: isize) -> A {
        if a == 0 {
            return A::Null;
        }
        let p = self.m(a) as *const u32;
        A::V3([*p, *p.add(1), *p.add(2)])
    }

    /// a pointer into g_entities as an entity number, else by name
    fn ent_arg(&self, a: isize) -> A {
        if a == 0 {
            return A::Null;
        }
        if self.gentity_size > 0 {
            let d = a.wrapping_sub(self.gentities);
            if d >= 0 && d % self.gentity_size as isize == 0 && d / (self.gentity_size as isize) < MAX_GENTITIES as isize {
                return A::Ent((d / self.gentity_size as isize) as i32);
            }
        }
        self.ptr_arg(a)
    }

    fn ptr_arg(&self, a: isize) -> A {
        if a == 0 {
            return A::Null;
        }
        if state_mode() == StateMode::None {
            // which global of the module a pointer names is its internal
            // layout (a static moved into a struct renames it): without the
            // state comparison only null or not is compared, and what the
            // call reads or writes there by content
            return A::Ptr(String::new());
        }
        A::Ptr(self.part.name_of(a).unwrap_or_else(|| "(not in a data object)".to_string()))
    }

    /// The bytes at a, before a call that writes them (for written()).
    unsafe fn snap(&self, a: isize, n: usize) -> Vec<u8> {
        if a == 0 {
            return Vec::new();
        }
        std::slice::from_raw_parts(self.m(a), n).to_vec()
    }

    /// A struct a call wrote: its bytes (as bytes() has them) and which of
    /// them the call changed.
    unsafe fn written(&self, a: isize, n: usize, what: &'static str, before: &[u8]) -> A {
        let A::Bytes(_, v) = self.bytes(a, n, what) else {
            return A::Null;
        };
        let raw = std::slice::from_raw_parts(self.m(a), n);
        let changed = (0..n).map(|j| before.get(j) != Some(&raw[j])).collect();
        A::Out(what, Written(v, changed))
    }

    unsafe fn bytes(&self, a: isize, n: usize, what: &'static str) -> A {
        if a == 0 {
            return A::Null;
        }
        let mut v = std::slice::from_raw_parts(self.m(a), n).to_vec();
        if what == "bot_consolemessage_s" && n == std::mem::size_of::<g::bot_consolemessage_s>() {
            // its prev and next: the botlib's own heap pointers (each host
            // has its own botlib), which BotNextConsoleMessage copies out
            let o = std::mem::offset_of!(g::bot_consolemessage_s, prev);
            v[o..o + 16].fill(0);
        }
        if what == "bot_match_s" && n == std::mem::size_of::<g::bot_match_s>() {
            // a variable's padding, and its length when it is unset
            // (offset -1: BotMatchVariable reads no length), are the
            // module's leftovers
            let o = std::mem::offset_of!(g::bot_match_s, variables);
            for i in 0..8 {
                let p = o + i * 8;
                v[p + 1..p + 4].fill(0);
                if v[p] == 0xff {
                    v[p + 4..p + 8].fill(0);
                }
            }
        }
        A::Bytes(what, v)
    }

    /// The engine's SV_GentityNum: a pointer here to entity n.
    pub fn gentity(&self, n: i32) -> *mut g::sharedEntity_t {
        self.m(self.gentities + n as isize * self.gentity_size as isize) as *mut g::sharedEntity_t
    }

    pub fn game_client(&self, n: i32) -> *mut g::playerState_s {
        self.m(self.game_clients + n as isize * self.game_client_size as isize) as *mut g::playerState_s
    }

    unsafe fn shared_bytes(&self, ent: *const g::sharedEntity_t) -> A {
        A::Bytes("sharedEntity_t", std::slice::from_raw_parts(ent as *const u8, std::mem::size_of::<g::sharedEntity_t>()).to_vec())
    }

    /// Q_strncpyz into module memory
    unsafe fn strncpyz(&mut self, dest: *mut u8, src: &[u8], size: i32) {
        if size < 1 {
            self.error("Q_strncpyz: destsize < 1".to_string());
        }
        let n = (size - 1) as usize;
        // strncpy: copy up to the NUL, pad with zeroes
        for i in 0..n {
            *dest.add(i) = if i < src.len() { src[i] } else { 0 };
        }
        *dest.add(n) = 0;
    }

    // --------------------------------------------------------- errors

    /// Com_Error: the server stops; the module call in progress is
    /// abandoned as by the engine's longjmp.
    pub unsafe fn error(&mut self, msg: String) -> ! {
        self.events.push(Ev::Engine(format!("Com_Error: {msg}")));
        if self.ended.is_none() {
            self.ended = Some(msg);
        }
        q3ref_game::q3rg_abort()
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
        self.counts.module_calls += 1;
        let top = self.depth == 0;
        if top {
            self.enter();
        }
        self.depth += 1;
        let r = self.part.call(&a);
        self.depth -= 1;
        if top {
            self.leave();
        }
        match r {
            CallEnd::Returned(v) => {
                let ret = if cmd == GAME_CLIENT_CONNECT {
                    if v == 0 {
                        A::Null
                    } else {
                        A::S(read_cstr(self.part.mem(v)))
                    }
                } else {
                    A::I(v as i32)
                };
                self.events.push(Ev::Ret(ret));
            }
            CallEnd::Aborted => self.events.push(Ev::Aborted),
        }
        r
    }

    /// Makes this host current: its rand() state, its area portals.
    unsafe fn enter(&mut self) {
        CURRENT = self as *mut Host;
        setstate(self.rand_state.as_mut_ptr() as *mut c_char);
        let n = cml::cm.numAreas as usize;
        if n > 0 {
            if self.portals.len() != n * n {
                self.portals = vec![0; n * n];
            }
            let cmp = std::slice::from_raw_parts_mut(cml::cm.areaPortals, n * n);
            if cmp != &self.portals[..] {
                cmp.copy_from_slice(&self.portals);
                cmt::CM_FloodAreaConnections();
            }
        }
    }

    unsafe fn leave(&mut self) {
        rand_idle();
        let n = cml::cm.numAreas as usize;
        if n > 0 {
            let cmp = std::slice::from_raw_parts(cml::cm.areaPortals, n * n);
            self.portals.copy_from_slice(cmp);
        }
    }

    // ------------------------------------------------------- syscalls

    pub unsafe fn syscall(&mut self, args: *mut isize) -> isize {
        let a = |i: usize| *args.add(i);
        let ai = |i: usize| *args.add(i) as i32;
        let num = a(0) as i32;
        self.counts.syscalls += 1;
        let idx = self.events.len();
        self.events.push(Ev::Sys(Rec { num, args: Vec::new(), out: Vec::new(), ret: 0 }));
        let mut rargs: Vec<A> = Vec::new();
        let mut out: Vec<A> = Vec::new();
        let ret: isize;
        macro_rules! args_now {
            () => {
                if let Ev::Sys(r) = &mut self.events[idx] {
                    r.args = std::mem::take(&mut rargs);
                }
            };
        }
        match num {
            0 => {
                // G_PRINT
                let mut s = self.str_arg(a(1));
                if let A::S(b) = &mut s {
                    self.console.extend_from_slice(b);
                    // G_InitGame prints __DATE__: the day each module was built
                    if b.starts_with(b"gamedate: ") {
                        *b = b"gamedate: (the build's date)\n".to_vec();
                    }
                }
                rargs.push(s);
                ret = 0;
            }
            1 => {
                // G_ERROR
                rargs.push(self.str_arg(a(1)));
                args_now!();
                let msg = match self.str_arg(a(1)) {
                    A::S(b) => String::from_utf8_lossy(&b).to_string(),
                    _ => String::new(),
                };
                self.error(format!("G_ERROR: {msg}"));
            }
            2 => {
                self.millis = self.millis.wrapping_add(1);
                ret = (self.svs_time.wrapping_add(self.millis)) as isize;
            }
            3 => {
                // G_CVAR_REGISTER
                rargs.push(self.ptr_arg(a(1)));
                rargs.push(self.str_arg(a(2)));
                rargs.push(self.str_arg(a(3)));
                rargs.push(A::I(ai(4)));
                if matches!(&rargs[1], A::S(n) if n == b"gamedate") {
                    // __DATE__: the day the module was built
                    rargs[2] = A::S(b"(the build's date)".to_vec());
                }
                args_now!();
                if a(2) == 0 || a(3) == 0 {
                    self.error("Cvar_Get: NULL parameter".into());
                }
                let name = read_cstr(self.m(a(2)));
                let def = read_cstr(self.m(a(3)));
                let i = self.cvar_get(&name, &def, ai(4));
                if a(1) != 0 {
                    let vc = self.m(a(1)) as *mut g::vmCvar_t;
                    (*vc).handle = i as i32;
                    (*vc).modificationCount = -1;
                    self.cvar_update(vc);
                    out.push(self.bytes(a(1), std::mem::size_of::<g::vmCvar_t>(), "vmCvar_t"));
                }
                ret = 0;
            }
            4 => {
                // G_CVAR_UPDATE
                let vc = self.m(a(1)) as *mut g::vmCvar_t;
                rargs.push(self.ptr_arg(a(1)));
                if !vc.is_null() {
                    let h = (*vc).handle;
                    rargs.push(A::I(h));
                    rargs.push(A::I((*vc).modificationCount));
                    if h >= 0 && (h as usize) < self.cvars.len() {
                        rargs.push(A::S(self.cvars[h as usize].name.clone()));
                    }
                }
                args_now!();
                self.cvar_update(vc);
                out.push(self.bytes(a(1), std::mem::size_of::<g::vmCvar_t>(), "vmCvar_t"));
                ret = 0;
            }
            5 => {
                // G_CVAR_SET
                rargs.push(self.str_arg(a(1)));
                rargs.push(self.str_arg(a(2)));
                args_now!();
                let name = read_cstr(self.m(a(1)));
                let v = if a(2) == 0 { None } else { Some(read_cstr(self.m(a(2)))) };
                self.cvar_set2(&name, v.as_deref(), true);
                ret = 0;
            }
            6 => {
                rargs.push(self.str_arg(a(1)));
                ret = self.cvar_int(&read_cstr(self.m(a(1)))) as isize;
            }
            7 => {
                // G_CVAR_VARIABLE_STRING_BUFFER
                rargs.push(self.str_arg(a(1)));
                rargs.push(A::I(ai(3)));
                args_now!();
                let name = read_cstr(self.m(a(1)));
                match self.find_var(&name) {
                    None => *self.m(a(2)) = 0,
                    Some(i) => {
                        let s = self.cvars[i].string.clone();
                        self.strncpyz(self.m(a(2)), &s, ai(3));
                    }
                }
                out.push(self.str_arg(a(2)));
                ret = 0;
            }
            8 => ret = self.argv.len() as isize,
            9 => {
                // G_ARGV
                rargs.push(A::I(ai(1)));
                rargs.push(A::I(ai(3)));
                args_now!();
                let n = ai(1);
                let s = if (n as u32 as usize) < self.argv.len() { self.argv[n as usize].clone() } else { Vec::new() };
                self.strncpyz(self.m(a(2)), &s, ai(3));
                out.push(self.str_arg(a(2)));
                ret = 0;
            }
            10 => {
                // G_FS_FOPEN_FILE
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
            11 => {
                // G_FS_READ
                rargs.push(A::I(ai(2)));
                rargs.push(A::I(ai(3)));
                args_now!();
                let h = self.fs_handle(ai(3));
                qcommon::files::FS_Read2(self.m(a(1)) as *mut c_void, ai(2), h);
                out.push(self.bytes(a(1), ai(2).max(0) as usize, "read"));
                ret = 0;
            }
            12 => {
                rargs.push(self.bytes(a(1), ai(2).max(0) as usize, "write"));
                rargs.push(A::I(ai(3)));
                args_now!();
                let h = self.fs_handle(ai(3));
                qcommon::files::FS_Write(self.m(a(1)) as *const c_void, ai(2), h);
                ret = 0;
            }
            13 => {
                rargs.push(A::I(ai(1)));
                args_now!();
                let h = self.fs_handle(ai(1));
                qcommon::files::FS_FCloseFile(h);
                let l = ai(1);
                if l > 0 && (l as usize) <= self.fs_handles.len() {
                    self.fs_handles[l as usize - 1] = 0;
                }
                ret = 0;
            }
            14 => {
                // G_SEND_CONSOLE_COMMAND
                rargs.push(A::I(ai(1)));
                rargs.push(self.str_arg(a(2)));
                args_now!();
                let text = read_cstr(self.m(a(2)));
                self.counts.console_cmds += 1;
                match ai(1) {
                    0 => self.execute_string(&text),
                    1 => {
                        let mut t = text.clone();
                        t.push(b'\n');
                        t.extend_from_slice(&self.cbuf);
                        self.cbuf = t;
                    }
                    2 => self.cbuf.extend_from_slice(&text),
                    w => self.error(format!("Cbuf_ExecuteText: bad exec_when {w}")),
                }
                ret = 0;
            }
            15 => {
                // G_LOCATE_GAME_DATA
                rargs.push(self.ptr_arg(a(1)));
                rargs.push(A::I(ai(2)));
                rargs.push(A::I(ai(3)));
                rargs.push(self.ptr_arg(a(4)));
                rargs.push(A::I(ai(5)));
                self.gentities = a(1);
                self.num_entities = ai(2);
                self.gentity_size = ai(3);
                self.game_clients = a(4);
                self.game_client_size = ai(5);
                ret = 0;
            }
            16 => {
                // G_DROP_CLIENT
                rargs.push(A::I(ai(1)));
                rargs.push(self.str_arg(a(2)));
                args_now!();
                let n = ai(1);
                if n >= 0 && (n as usize) < self.maxclients() {
                    let reason = read_cstr(self.m(a(2)));
                    self.drop_client(n as usize, &reason);
                }
                ret = 0;
            }
            17 => {
                // G_SEND_SERVER_COMMAND: SV_GameSendServerCommand
                rargs.push(A::I(ai(1)));
                rargs.push(self.str_arg(a(2)));
                args_now!();
                let n = ai(1);
                self.counts.server_cmds += 1;
                let text = read_cstr(self.m(a(2)));
                if n == -1 {
                    for c in self.clients.iter_mut() {
                        if c.state >= CState::Connected {
                            c.server_cmds += 1;
                        }
                    }
                    self.send_server_command(None, &text);
                } else if n >= 0 && (n as usize) < self.maxclients() {
                    self.clients[n as usize].server_cmds += 1;
                    self.send_server_command(Some(n as usize), &text);
                }
                ret = 0;
            }
            18 => {
                rargs.push(A::I(ai(1)));
                rargs.push(self.str_arg(a(2)));
                args_now!();
                let v = if a(2) == 0 { Vec::new() } else { read_cstr(self.m(a(2))) };
                self.set_configstring(ai(1), &v);
                ret = 0;
            }
            19 => {
                // G_GET_CONFIGSTRING
                rargs.push(A::I(ai(1)));
                rargs.push(A::I(ai(3)));
                args_now!();
                if ai(3) < 1 {
                    self.error(format!("SV_GetConfigstring: bufferSize == {}", ai(3)));
                }
                let i = ai(1);
                if i < 0 || i >= MAX_CONFIGSTRINGS as i32 {
                    self.error(format!("SV_GetConfigstring: bad index {i}\n"));
                }
                let s = self.configstrings[i as usize].clone();
                self.strncpyz(self.m(a(2)), &s, ai(3));
                out.push(self.str_arg(a(2)));
                ret = 0;
            }
            20 => {
                // G_GET_USERINFO
                rargs.push(A::I(ai(1)));
                rargs.push(A::I(ai(3)));
                args_now!();
                if ai(3) < 1 {
                    self.error(format!("SV_GetUserinfo: bufferSize == {}", ai(3)));
                }
                let i = ai(1);
                if i < 0 || i as usize >= self.maxclients() {
                    self.error(format!("SV_GetUserinfo: bad index {i}\n"));
                }
                let s = self.clients[i as usize].userinfo.clone();
                self.strncpyz(self.m(a(2)), &s, ai(3));
                out.push(self.str_arg(a(2)));
                ret = 0;
            }
            21 => {
                // G_SET_USERINFO
                rargs.push(A::I(ai(1)));
                rargs.push(self.str_arg(a(2)));
                args_now!();
                let i = ai(1);
                if i < 0 || i as usize >= self.maxclients() {
                    self.error(format!("SV_SetUserinfo: bad index {i}\n"));
                }
                let v = if a(2) == 0 { Vec::new() } else { read_cstr(self.m(a(2))) };
                self.set_userinfo(i as usize, &v);
                ret = 0;
            }
            22 => {
                rargs.push(A::I(ai(2)));
                args_now!();
                if ai(2) < 1 {
                    self.error(format!("SV_GetServerinfo: bufferSize == {}", ai(2)));
                }
                let s = self.info_string(CVAR_SERVERINFO, false);
                self.strncpyz(self.m(a(1)), &s, ai(2));
                out.push(self.str_arg(a(1)));
                ret = 0;
            }
            23 => {
                // G_SET_BRUSH_MODEL
                rargs.push(self.ent_arg(a(1)));
                rargs.push(self.str_arg(a(2)));
                args_now!();
                let ent = self.m(a(1)) as *mut g::sharedEntity_t;
                if a(2) == 0 {
                    self.error("SV_SetBrushModel: NULL".into());
                }
                let name = read_cstr(self.m(a(2)));
                if name.first() != Some(&b'*') {
                    self.error(format!("SV_SetBrushModel: {} isn't a brush model", String::from_utf8_lossy(&name)));
                }
                (*ent).s.modelindex = c_atoi(&name[1..]);
                let n = (*ent).s.modelindex;
                if n < 0 || n >= cml::cm.numSubModels {
                    self.error(format!("CM_InlineModel: bad number {n}"));
                }
                let h = cml::CM_InlineModel(n);
                let mut mins = [0f32; 3];
                let mut maxs = [0f32; 3];
                cml::CM_ModelBounds(h, mins.as_mut_ptr(), maxs.as_mut_ptr());
                (*ent).r.mins = mins;
                (*ent).r.maxs = maxs;
                (*ent).r.bmodel = 1;
                (*ent).r.contents = -1;
                self.link_entity(ent);
                out.push(self.shared_bytes(ent));
                ret = 0;
            }
            24 | 43 => {
                // G_TRACE, G_TRACECAPSULE
                for i in 2..=5 {
                    rargs.push(self.v3_arg(a(i)));
                }
                rargs.push(A::I(ai(6)));
                rargs.push(A::I(ai(7)));
                args_now!();
                self.counts.traces += 1;
                let res = self.m(a(1)) as *mut g::trace_t;
                let t = self.sv_trace(
                    self.m(a(2)) as *const f32,
                    self.m(a(3)) as *const f32,
                    self.m(a(4)) as *const f32,
                    self.m(a(5)) as *const f32,
                    ai(6),
                    ai(7),
                    (num == 43) as i32,
                );
                *res = t;
                out.push(self.bytes(a(1), std::mem::size_of::<g::trace_t>(), "trace_t"));
                ret = 0;
            }
            25 => {
                rargs.push(self.v3_arg(a(1)));
                rargs.push(A::I(ai(2)));
                ret = self.sv_point_contents(self.m(a(1)) as *const f32, ai(2)) as isize;
            }
            26 | 27 => {
                rargs.push(self.v3_arg(a(1)));
                rargs.push(self.v3_arg(a(2)));
                ret = self.in_pvs(self.m(a(1)) as *const f32, self.m(a(2)) as *const f32, num == 26) as isize;
            }
            28 => {
                // G_ADJUST_AREA_PORTAL_STATE
                rargs.push(self.ent_arg(a(1)));
                rargs.push(A::I(ai(2)));
                args_now!();
                let ent = self.m(a(1)) as *mut g::sharedEntity_t;
                let sv = self.sv_entity(ent);
                let e = self.sv_ents[sv];
                if e.areanum2 != -1 {
                    if e.areanum >= cml::cm.numAreas || e.areanum2 >= cml::cm.numAreas {
                        self.error("CM_ChangeAreaPortalState: bad area number".into());
                    }
                    let n = cml::cm.numAreas as usize;
                    if e.areanum >= 0 && e.areanum2 >= 0 && ai(2) == 0 {
                        let k = *cml::cm.areaPortals.add(e.areanum2 as usize * n + e.areanum as usize);
                        if k - 1 < 0 {
                            self.error("CM_AdjustAreaPortalState: negative reference count".into());
                        }
                    }
                    cmt::CM_AdjustAreaPortalState(e.areanum, e.areanum2, ai(2));
                }
                ret = 0;
            }
            29 => {
                rargs.push(A::I(ai(1)));
                rargs.push(A::I(ai(2)));
                let (a1, a2) = (ai(1), ai(2));
                if a1 >= cml::cm.numAreas || a2 >= cml::cm.numAreas {
                    args_now!();
                    self.error("area >= cm.numAreas".into());
                }
                ret = cmt::CM_AreasConnected(a1, a2) as isize;
            }
            30 => {
                // G_LINKENTITY
                let ent = self.m(a(1)) as *mut g::sharedEntity_t;
                rargs.push(self.ent_arg(a(1)));
                rargs.push(self.shared_bytes(ent));
                args_now!();
                self.link_entity(ent);
                out.push(self.shared_bytes(ent));
                ret = 0;
            }
            31 => {
                let ent = self.m(a(1)) as *mut g::sharedEntity_t;
                rargs.push(self.ent_arg(a(1)));
                rargs.push(A::I((*ent).s.number));
                args_now!();
                self.unlink_entity(ent);
                ret = 0;
            }
            32 => {
                // G_ENTITIES_IN_BOX
                rargs.push(self.v3_arg(a(1)));
                rargs.push(self.v3_arg(a(2)));
                rargs.push(A::I(ai(4)));
                let list = self.area_entities(self.m(a(1)) as *const f32, self.m(a(2)) as *const f32, ai(4));
                let p = self.m(a(3)) as *mut c_int;
                for (i, &e) in list.iter().enumerate() {
                    *p.add(i) = e;
                }
                out.push(A::List(list.clone()));
                ret = list.len() as isize;
            }
            33 | 44 => {
                rargs.push(self.v3_arg(a(1)));
                rargs.push(self.v3_arg(a(2)));
                rargs.push(self.ent_arg(a(3)));
                let ent = self.m(a(3)) as *const g::sharedEntity_t;
                ret = self.entity_contact(self.m(a(1)) as *const f32, self.m(a(2)) as *const f32, ent, (num == 44) as i32)
                    as isize;
            }
            34 => {
                // G_BOT_ALLOCATE_CLIENT
                ret = self.bot_allocate_client() as isize;
            }
            35 => {
                // G_BOT_FREE_CLIENT
                rargs.push(A::I(ai(1)));
                args_now!();
                self.bot_free_client(ai(1));
                ret = 0;
            }
            36 => {
                // G_GET_USERCMD
                rargs.push(A::I(ai(1)));
                args_now!();
                let n = ai(1);
                if n < 0 || n as usize >= self.maxclients() {
                    self.error(format!("SV_GetUsercmd: bad clientNum:{n}"));
                }
                *(self.m(a(2)) as *mut g::usercmd_t) = self.clients[n as usize].last_usercmd;
                out.push(self.bytes(a(2), std::mem::size_of::<g::usercmd_t>(), "usercmd_t"));
                ret = 0;
            }
            37 => {
                // G_GET_ENTITY_TOKEN
                rargs.push(A::I(ai(2)));
                args_now!();
                let s = read_cstr(COM_Parse(&mut self.entity_parse) as *const u8);
                self.strncpyz(self.m(a(1)), &s, ai(2));
                out.push(self.str_arg(a(1)));
                ret = if self.entity_parse.is_null() && s.is_empty() { 0 } else { 1 };
            }
            38 => {
                // G_FS_GETFILELIST
                rargs.push(self.str_arg(a(1)));
                rargs.push(self.str_arg(a(2)));
                rargs.push(A::I(ai(4)));
                args_now!();
                let r = qcommon::files::FS_GetFileList(
                    self.m(a(1)) as *const c_char,
                    self.m(a(2)) as *const c_char,
                    self.m(a(3)) as *mut c_char,
                    ai(4),
                );
                // what it wrote: r names, each with its NUL (the rest of
                // the buffer is the module's own, often uninitialised)
                let mut len = 0usize;
                let p = self.m(a(3));
                for _ in 0..r.max(0) {
                    while *p.add(len) != 0 {
                        len += 1;
                    }
                    len += 1;
                }
                out.push(self.bytes(a(3), len.min(ai(4).max(0) as usize), "file list"));
                ret = r as isize;
            }
            39 => {
                // G_DEBUG_POLYGON_CREATE: BotImport_DebugPolygonCreate
                rargs.push(A::I(ai(1)));
                rargs.push(A::I(ai(2)));
                ret = self.debug_polygon_create() as isize;
            }
            40 => {
                // G_DEBUG_POLYGON_DELETE
                rargs.push(A::I(ai(1)));
                self.debug_polygon_delete(ai(1));
                ret = 0;
            }
            41 => {
                // G_REAL_TIME: a fixed date, 2005-08-20 12:00:00
                if a(1) != 0 {
                    let q = self.m(a(1)) as *mut g::qtime_s;
                    (*q).tm_sec = 0;
                    (*q).tm_min = 0;
                    (*q).tm_hour = 12;
                    (*q).tm_mday = 20;
                    (*q).tm_mon = 7;
                    (*q).tm_year = 105;
                    (*q).tm_wday = 6;
                    (*q).tm_yday = 231;
                    (*q).tm_isdst = 0;
                }
                ret = 1124539200;
            }
            42 => {
                // G_SNAPVECTOR: Sys_SnapVector (unix_shared.c): lrintf
                rargs.push(self.v3_arg(a(1)));
                let v = self.m(a(1)) as *mut f32;
                for i in 0..3 {
                    *v.add(i) = lrintf(*v.add(i)) as f32;
                }
                out.push(self.v3_arg(a(1)));
                ret = 0;
            }
            45 => {
                rargs.push(A::I(ai(1)));
                rargs.push(A::I(ai(2)));
                rargs.push(A::I(ai(3)));
                args_now!();
                let h = self.fs_handle(ai(1));
                ret = qcommon::files::FS_Seek(h, ai(2) as std::ffi::c_long, ai(3)) as isize;
            }
            100..=113 => {
                ret = self.vm_trap(num, args, &mut rargs, &mut out);
            }
            200 => {
                // BOTLIB_SETUP: SV_BotLibSetup
                self.counts.botlib += 1;
                ret = if !self.bot_enable {
                    0
                } else if self.botlib_export.is_null() {
                    self.note("Error: SV_BotLibSetup without SV_BotInitBotLib".into());
                    -1
                } else {
                    ((*self.botlib_export).BotLibSetup.unwrap())() as isize
                };
            }
            201 => {
                // BOTLIB_SHUTDOWN: SV_BotLibShutdown
                self.counts.botlib += 1;
                ret = if self.botlib_export.is_null() { -1 } else { ((*self.botlib_export).BotLibShutdown.unwrap())() as isize };
            }
            209 => {
                // BOTLIB_GET_SNAPSHOT_ENTITY
                rargs.push(A::I(ai(1)));
                rargs.push(A::I(ai(2)));
                self.counts.botlib += 1;
                ret = self.bot_get_snapshot_entity(ai(1), ai(2)) as isize;
            }
            210 => {
                // BOTLIB_GET_CONSOLE_MESSAGE
                rargs.push(A::I(ai(1)));
                rargs.push(A::I(ai(3)));
                args_now!();
                self.counts.botlib += 1;
                ret = self.bot_get_console_message(ai(1), self.m(a(2)), ai(3)) as isize;
                if ret != 0 {
                    out.push(self.str_arg(a(2)));
                }
            }
            211 => {
                // BOTLIB_USER_COMMAND: SV_ClientThink
                rargs.push(A::I(ai(1)));
                rargs.push(self.bytes(a(2), std::mem::size_of::<g::usercmd_t>(), "usercmd_t"));
                args_now!();
                self.counts.botlib += 1;
                let i = ai(1);
                if i < 0 || i as usize >= MAX_CLIENTS {
                    self.error(format!("SV_ClientThink: bad client {i}"));
                }
                self.clients[i as usize].last_usercmd = *(self.m(a(2)) as *const g::usercmd_t);
                if self.clients[i as usize].state == CState::Active {
                    self.vm_call(GAME_CLIENT_THINK, &[i]);
                }
                ret = 0;
            }
            n if n >= 200 => {
                self.counts.botlib += 1;
                match self.botlib_export_call(n, args, idx, &mut rargs, &mut out) {
                    Some(r) => ret = r,
                    None => {
                        args_now!();
                        self.error(format!("Bad game system trap: {n}"));
                    }
                }
            }
            n => {
                args_now!();
                self.error(format!("Bad game system trap: {n}"));
            }
        }
        if let Ev::Sys(r) = &mut self.events[idx] {
            if !rargs.is_empty() {
                r.args = rargs;
            }
            r.out = out;
            r.ret = ret as i64;
        }
        ret
    }

    /// The QVM's math and memory traps (TRAP_MEMSET ...); see qvm.rs.
    pub unsafe fn vm_trap(&mut self, num: i32, args: *mut isize, rargs: &mut Vec<A>, out: &mut Vec<A>) -> isize {
        crate::qvm::trap(self, num, args, rargs, out)
    }

    fn fs_handle(&self, local: i32) -> c_int {
        if local > 0 && (local as usize) <= self.fs_handles.len() {
            self.fs_handles[local as usize - 1]
        } else {
            0
        }
    }

    unsafe fn cvar_update(&mut self, vc: *mut g::vmCvar_t) {
        let h = (*vc).handle;
        if (h as u32 as usize) >= self.cvars.len() {
            self.error("Cvar_Update: handle out of range".into());
        }
        let cv = &self.cvars[h as usize];
        if cv.modification_count == (*vc).modificationCount {
            return;
        }
        (*vc).modificationCount = cv.modification_count;
        if cv.string.len() + 1 > 256 {
            let m = format!("Cvar_Update: src {} length {} exceeds MAX_CVAR_VALUE_STRING", String::from_utf8_lossy(&cv.string), cv.string.len());
            self.error(m);
        }
        let s = cv.string.clone();
        let (value, integer) = (cv.value, cv.integer);
        self.strncpyz((*vc).string.as_mut_ptr() as *mut u8, &s, 256);
        (*vc).value = value;
        (*vc).integer = integer;
    }

    /// SV_SetConfigstring
    pub unsafe fn set_configstring(&mut self, index: i32, val: &[u8]) {
        if index < 0 || index >= MAX_CONFIGSTRINGS as i32 {
            self.error(format!("SV_SetConfigstring: bad index {index}\n"));
        }
        // don't bother broadcasting an update if no change
        if self.configstrings[index as usize] == val {
            return;
        }
        self.configstrings[index as usize] = val.to_vec();
        // send it to all the clients if we aren't
        // spawning a new server
        if !self.loading || self.restarting {
            let max_chunk = MAX_STRING_CHARS - 24;
            for i in 0..self.maxclients() {
                if self.clients[i].state < CState::Primed {
                    continue;
                }
                // do not always send server info to all clients
                if index == 0 && self.clients[i].gentity && self.gentity_size != 0 && (*self.gentity(i as i32)).r.svFlags & SVF_NOSERVERINFO != 0 {
                    continue;
                }
                if val.len() >= max_chunk {
                    let mut sent = 0usize;
                    let mut remaining = val.len() as isize;
                    while remaining > 0 {
                        let cmd = if sent == 0 {
                            "bcs0"
                        } else if remaining < max_chunk as isize {
                            "bcs2"
                        } else {
                            "bcs1"
                        };
                        let end = (sent + max_chunk - 1).min(val.len());
                        let mut m = format!("{cmd} {index} \"").into_bytes();
                        m.extend_from_slice(&val[sent..end]);
                        m.extend_from_slice(b"\"\n");
                        self.send_server_command(Some(i), &m);
                        sent += max_chunk - 1;
                        remaining -= max_chunk as isize - 1;
                    }
                } else {
                    // standard cs, just send it
                    let mut m = format!("cs {index} \"").into_bytes();
                    m.extend_from_slice(val);
                    m.extend_from_slice(b"\"\n");
                    self.send_server_command(Some(i), &m);
                }
            }
        }
    }

    /// SV_SetUserinfo
    pub unsafe fn set_userinfo(&mut self, i: usize, v: &[u8]) {
        let mut v = v.to_vec();
        v.truncate(MAX_INFO_STRING - 1);
        self.clients[i].name = info_value(&v, b"name");
        self.clients[i].name.truncate(31);
        self.clients[i].userinfo = v;
    }

    // ------------------------------------------------------------ world

    /// SV_SvEntityForGentity: by s.number, as the engine does
    unsafe fn sv_entity(&mut self, ent: *const g::sharedEntity_t) -> usize {
        if ent.is_null() || (*ent).s.number < 0 || (*ent).s.number >= MAX_GENTITIES as i32 {
            self.error("SV_SvEntityForGentity: bad gEnt".into());
        }
        (*ent).s.number as usize
    }

    /// SV_ClearWorld
    pub unsafe fn clear_world(&mut self) {
        self.sectors.clear();
        for e in self.sv_ents.iter_mut() {
            *e = SvEnt::default();
        }
        let h = cml::CM_InlineModel(0);
        let mut mins = [0f32; 3];
        let mut maxs = [0f32; 3];
        cml::CM_ModelBounds(h, mins.as_mut_ptr(), maxs.as_mut_ptr());
        self.create_sector(0, mins, maxs);
    }

    fn create_sector(&mut self, depth: i32, mins: [f32; 3], maxs: [f32; 3]) -> usize {
        let i = self.sectors.len();
        self.sectors.push(Sector { axis: -1, dist: 0.0, children: [0, 0], ents: Vec::new() });
        if depth == 4 {
            return i;
        }
        let size = [maxs[0] - mins[0], maxs[1] - mins[1], maxs[2] - mins[2]];
        let axis = if size[0] > size[1] { 0 } else { 1 };
        let dist = (0.5 * (maxs[axis] as f64 + mins[axis] as f64)) as f32;
        self.sectors[i].axis = axis as i32;
        self.sectors[i].dist = dist;
        let (mut mins1, mut maxs1, mut mins2, maxs2) = (mins, maxs, mins, maxs);
        maxs1[axis] = dist;
        mins2[axis] = dist;
        let _ = &mut mins1;
        let c0 = self.create_sector(depth + 1, mins2, maxs2);
        let c1 = self.create_sector(depth + 1, mins1, maxs1);
        self.sectors[i].children = [c0, c1];
        i
    }

    /// SV_UnlinkEntity
    pub unsafe fn unlink_entity(&mut self, ent: *mut g::sharedEntity_t) {
        let e = self.sv_entity(ent);
        (*ent).r.linked = 0;
        let ws = self.sv_ents[e].sector;
        if ws < 0 {
            return;
        }
        self.sv_ents[e].sector = -1;
        let list = &mut self.sectors[ws as usize].ents;
        if let Some(k) = list.iter().position(|&x| x == e as i32) {
            list.remove(k);
        } else {
            self.console.extend_from_slice(b"WARNING: SV_UnlinkEntity: not found in worldSector\n");
        }
    }

    /// SV_LinkEntity
    pub unsafe fn link_entity(&mut self, g_ent: *mut g::sharedEntity_t) {
        let e = self.sv_entity(g_ent);
        if self.sv_ents[e].sector >= 0 {
            self.unlink_entity(g_ent);
        }
        let ge = &mut *g_ent;
        const CONTENTS_SOLID: i32 = 1;
        const CONTENTS_BODY: i32 = 0x2000000;
        if ge.r.bmodel != 0 {
            ge.s.solid = 0xffffff;
        } else if ge.r.contents & (CONTENTS_SOLID | CONTENTS_BODY) != 0 {
            let mut i = q3ref_ftoi(ge.r.maxs[0]);
            i = i.clamp(1, 255);
            let mut j = q3ref_ftoi(-ge.r.mins[2]);
            j = j.clamp(1, 255);
            let mut k = q3ref_ftoi(ge.r.maxs[2] + 32.0);
            k = k.clamp(1, 255);
            ge.s.solid = (k << 16) | (j << 8) | i;
        } else {
            ge.s.solid = 0;
        }
        let origin = ge.r.currentOrigin;
        let angles = ge.r.currentAngles;
        if ge.r.bmodel != 0 && (angles[0] != 0.0 || angles[1] != 0.0 || angles[2] != 0.0) {
            let max = RadiusFromBounds(ge.r.mins.as_ptr(), ge.r.maxs.as_ptr());
            for i in 0..3 {
                ge.r.absmin[i] = origin[i] - max;
                ge.r.absmax[i] = origin[i] + max;
            }
        } else {
            for i in 0..3 {
                ge.r.absmin[i] = origin[i] + ge.r.mins[i];
                ge.r.absmax[i] = origin[i] + ge.r.maxs[i];
            }
        }
        for i in 0..3 {
            ge.r.absmin[i] -= 1.0;
            ge.r.absmax[i] += 1.0;
        }
        let sv = &mut self.sv_ents[e];
        sv.num_clusters = 0;
        sv.last_cluster = 0;
        sv.areanum = -1;
        sv.areanum2 = -1;
        let mut leafs = [0 as c_int; 128];
        let mut last_leaf: c_int = 0;
        let num_leafs = cmt::CM_BoxLeafnums(ge.r.absmin.as_ptr(), ge.r.absmax.as_ptr(), leafs.as_mut_ptr(), 128, &mut last_leaf);
        if num_leafs == 0 {
            return;
        }
        for &leaf in leafs.iter().take(num_leafs as usize) {
            let area = cml::CM_LeafArea(leaf);
            if area != -1 {
                if sv.areanum != -1 && sv.areanum != area {
                    sv.areanum2 = area;
                } else {
                    sv.areanum = area;
                }
            }
        }
        sv.num_clusters = 0;
        let mut i = 0;
        while i < num_leafs as usize {
            let cluster = cml::CM_LeafCluster(leafs[i]);
            if cluster != -1 {
                sv.clusternums[sv.num_clusters as usize] = cluster;
                sv.num_clusters += 1;
                if sv.num_clusters == 16 {
                    break;
                }
            }
            i += 1;
        }
        if i != num_leafs as usize {
            sv.last_cluster = cml::CM_LeafCluster(last_leaf);
        }
        ge.r.linkcount = ge.r.linkcount.wrapping_add(1);
        let mut node = 0usize;
        loop {
            let s = &self.sectors[node];
            if s.axis == -1 {
                break;
            }
            let ax = s.axis as usize;
            if ge.r.absmin[ax] > s.dist {
                node = s.children[0];
            } else if ge.r.absmax[ax] < s.dist {
                node = s.children[1];
            } else {
                break;
            }
        }
        self.sv_ents[e].sector = node as i32;
        self.sectors[node].ents.insert(0, e as i32);
        ge.r.linked = 1;
    }

    /// SV_AreaEntities
    pub unsafe fn area_entities(&mut self, mins: *const f32, maxs: *const f32, maxcount: i32) -> Vec<i32> {
        let mins = *(mins as *const [f32; 3]);
        let maxs = *(maxs as *const [f32; 3]);
        let mut list = Vec::new();
        self.area_entities_r(0, &mins, &maxs, &mut list, maxcount);
        list
    }

    unsafe fn area_entities_r(&mut self, node: usize, mins: &[f32; 3], maxs: &[f32; 3], list: &mut Vec<i32>, maxcount: i32) {
        let ents = self.sectors[node].ents.clone();
        for e in ents {
            let gc = &*self.gentity(e);
            if gc.r.absmin[0] > maxs[0]
                || gc.r.absmin[1] > maxs[1]
                || gc.r.absmin[2] > maxs[2]
                || gc.r.absmax[0] < mins[0]
                || gc.r.absmax[1] < mins[1]
                || gc.r.absmax[2] < mins[2]
            {
                continue;
            }
            if list.len() as i32 == maxcount {
                self.console.extend_from_slice(b"SV_AreaEntities: MAXCOUNT\n");
                return;
            }
            list.push(e);
        }
        let s = self.sectors[node].clone();
        if s.axis == -1 {
            return;
        }
        let ax = s.axis as usize;
        if maxs[ax] > s.dist {
            self.area_entities_r(s.children[0], mins, maxs, list, maxcount);
        }
        if mins[ax] < s.dist {
            self.area_entities_r(s.children[1], mins, maxs, list, maxcount);
        }
    }

    /// SV_ClipHandleForEntity
    unsafe fn clip_handle(&self, ent: *const g::sharedEntity_t) -> c_int {
        let e = &*ent;
        if e.r.bmodel != 0 {
            return cml::CM_InlineModel(e.s.modelindex);
        }
        const SVF_CAPSULE: i32 = 0x400;
        cml::CM_TempBoxModel(e.r.mins.as_ptr(), e.r.maxs.as_ptr(), (e.r.svFlags & SVF_CAPSULE != 0) as c_int)
    }

    /// SV_EntityContact
    unsafe fn entity_contact(&mut self, mins: *const f32, maxs: *const f32, ent: *const g::sharedEntity_t, capsule: i32) -> i32 {
        let origin = (*ent).r.currentOrigin;
        let angles = (*ent).r.currentAngles;
        let ch = self.clip_handle(ent);
        let zero = [0f32; 3];
        let mut t: qcommon::sys::trace_t = std::mem::zeroed();
        cmtr::CM_TransformedBoxTrace(
            &mut t,
            zero.as_ptr(),
            zero.as_ptr(),
            mins as *mut f32,
            maxs as *mut f32,
            ch,
            -1,
            origin.as_ptr(),
            angles.as_ptr(),
            capsule,
        );
        t.startsolid as i32
    }

    /// SV_Trace
    pub unsafe fn sv_trace(
        &mut self,
        start: *const f32,
        mins: *const f32,
        maxs: *const f32,
        end: *const f32,
        pass: i32,
        contentmask: i32,
        capsule: i32,
    ) -> g::trace_t {
        let zero = [0f32; 3];
        let mins = if mins.is_null() { zero } else { *(mins as *const [f32; 3]) };
        let maxs = if maxs.is_null() { zero } else { *(maxs as *const [f32; 3]) };
        let start = *(start as *const [f32; 3]);
        let end = *(end as *const [f32; 3]);
        let mut mins_m = mins;
        let mut maxs_m = maxs;
        let mut clip: qcommon::sys::trace_t = std::mem::zeroed();
        cmtr::CM_BoxTrace(&mut clip, start.as_ptr(), end.as_ptr(), mins_m.as_mut_ptr(), maxs_m.as_mut_ptr(), 0, contentmask, capsule);
        clip.entityNum = if clip.fraction != 1.0 { ENTITYNUM_WORLD } else { ENTITYNUM_NONE };
        if clip.fraction == 0.0 {
            return std::mem::transmute::<qcommon::sys::trace_t, g::trace_t>(clip);
        }
        let mut boxmins = [0f32; 3];
        let mut boxmaxs = [0f32; 3];
        for i in 0..3 {
            if end[i] > start[i] {
                boxmins[i] = start[i] + mins[i] - 1.0;
                boxmaxs[i] = end[i] + maxs[i] + 1.0;
            } else {
                boxmins[i] = end[i] + mins[i] - 1.0;
                boxmaxs[i] = start[i] + maxs[i] + 1.0;
            }
        }
        // SV_ClipMoveToEntities
        let list = self.area_entities(boxmins.as_ptr(), boxmaxs.as_ptr(), MAX_GENTITIES as i32);
        let pass_owner = if pass != ENTITYNUM_NONE {
            let o = (*self.gentity(pass)).r.ownerNum;
            if o == ENTITYNUM_NONE {
                -1
            } else {
                o
            }
        } else {
            -1
        };
        for &t in &list {
            if clip.allsolid != 0 {
                break;
            }
            let touch = self.gentity(t);
            if pass != ENTITYNUM_NONE {
                if t == pass {
                    continue;
                }
                if (*touch).r.ownerNum == pass {
                    continue;
                }
                if (*touch).r.ownerNum == pass_owner {
                    continue;
                }
            }
            if contentmask & (*touch).r.contents == 0 {
                continue;
            }
            let ch = self.clip_handle(touch);
            let origin = (*touch).r.currentOrigin;
            let angles = if (*touch).r.bmodel == 0 { zero } else { (*touch).r.currentAngles };
            let mut tr: qcommon::sys::trace_t = std::mem::zeroed();
            cmtr::CM_TransformedBoxTrace(
                &mut tr,
                start.as_ptr(),
                end.as_ptr(),
                mins_m.as_mut_ptr(),
                maxs_m.as_mut_ptr(),
                ch,
                contentmask,
                origin.as_ptr(),
                angles.as_ptr(),
                capsule,
            );
            if tr.allsolid != 0 {
                clip.allsolid = 1;
                tr.entityNum = (*touch).s.number;
            } else if tr.startsolid != 0 {
                clip.startsolid = 1;
                tr.entityNum = (*touch).s.number;
            }
            if tr.fraction < clip.fraction {
                let old = clip.startsolid;
                tr.entityNum = (*touch).s.number;
                clip = tr;
                clip.startsolid |= old;
            }
        }
        std::mem::transmute::<qcommon::sys::trace_t, g::trace_t>(clip)
    }

    /// SV_PointContents
    unsafe fn sv_point_contents(&mut self, p: *const f32, pass: i32) -> i32 {
        let mut contents = cmt::CM_PointContents(p, 0);
        let list = self.area_entities(p, p, MAX_GENTITIES as i32);
        for &t in &list {
            if t == pass {
                continue;
            }
            let hit = self.gentity(t);
            let ch = self.clip_handle(hit);
            // the engine passes s.angles whatever the bmodel test chose
            let c2 = cmt::CM_TransformedPointContents(p, ch, (*hit).s.origin.as_ptr(), (*hit).s.angles.as_ptr());
            contents |= c2;
        }
        contents
    }

    /// SV_inPVS / SV_inPVSIgnorePortals
    unsafe fn in_pvs(&self, p1: *const f32, p2: *const f32, portals: bool) -> bool {
        let leafnum = cmt::CM_PointLeafnum(p1);
        let cluster = cml::CM_LeafCluster(leafnum);
        let area1 = cml::CM_LeafArea(leafnum);
        let mask = cmt::CM_ClusterPVS(cluster);
        let leafnum = cmt::CM_PointLeafnum(p2);
        let cluster = cml::CM_LeafCluster(leafnum);
        let area2 = cml::CM_LeafArea(leafnum);
        if !mask.is_null() && (*mask.offset((cluster >> 3) as isize) & (1 << (cluster & 7))) == 0 {
            return false;
        }
        if portals && cmt::CM_AreasConnected(area1, area2) == 0 {
            return false;
        }
        true
    }

    // --------------------------------------------------- engine actions

    pub fn note(&mut self, s: String) {
        self.events.push(Ev::Engine(s));
    }

    /// SV_DropClient
    pub unsafe fn drop_client(&mut self, i: usize, reason: &[u8]) {
        if self.clients[i].state == CState::Zombie {
            return;
        }
        self.counts.drops += 1;
        self.note(format!("drop client {i}: {}", String::from_utf8_lossy(reason)));
        // tell everyone why they got dropped
        let mut m = b"print \"".to_vec();
        m.extend_from_slice(&self.clients[i].name);
        m.extend_from_slice(b"^7 ");
        m.extend_from_slice(reason);
        m.extend_from_slice(b"\n\"");
        self.send_server_command(None, &m);
        self.clients[i].state = CState::Zombie;
        self.clients[i].zombie_since = self.svs_time;
        // call the prog function for removing a client
        // this will remove the body, among other things
        self.vm_call(GAME_CLIENT_DISCONNECT, &[i as i32]);
        if self.ended.is_some() {
            return;
        }
        // add the disconnect command
        let mut m = b"disconnect \"".to_vec();
        m.extend_from_slice(reason);
        m.push(b'"');
        self.send_server_command(Some(i), &m);
        if self.clients[i].bot {
            self.bot_free_client(i as i32);
        }
        // nuke user info
        self.set_userinfo(i, b"");
    }

    /// SV_GetPlayerByName
    pub unsafe fn player_by_name(&self, s: &[u8]) -> Option<usize> {
        let sc = cstr(s);
        for i in 0..self.maxclients() {
            let c = &self.clients[i];
            if c.state == CState::Free {
                continue;
            }
            let n = cstr(&c.name);
            if Q_stricmp(n.as_ptr() as _, sc.as_ptr() as _) == 0 {
                return Some(i);
            }
            let mut clean = n.clone();
            Q_CleanStr(clean.as_mut_ptr() as *mut c_char);
            if Q_stricmp(clean.as_ptr() as _, sc.as_ptr() as _) == 0 {
                return Some(i);
            }
        }
        None
    }

    /// Cbuf_Execute: the buffered commands, split at ; and newlines
    /// outside quotes, as cmd.c does.
    pub unsafe fn cbuf_execute(&mut self) {
        let mut guard = 0;
        while !self.cbuf.is_empty() && self.ended.is_none() {
            guard += 1;
            if guard > 1000 {
                self.note("Cbuf_Execute: too many commands".into());
                self.cbuf.clear();
                break;
            }
            if self.cmd_wait > 0 {
                // skip out while text still remains in buffer, leaving it
                // for next frame
                self.cmd_wait -= 1;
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

    /// Cmd_ExecuteString, with the engine commands the game sends.
    pub unsafe fn execute_string(&mut self, text: &[u8]) {
        let argv = tokenize(text);
        if argv.is_empty() {
            return;
        }
        let cmd = lower(&argv[0]);
        self.note(format!("execute \"{}\"", String::from_utf8_lossy(text)));
        match &cmd[..] {
            b"map_restart" => {
                self.argv = argv;
                self.map_restart_cmd();
            }
            b"vstr" => {
                if argv.len() == 2 {
                    let mut v = self.cvar_string(&argv[1]);
                    v.push(b'\n');
                    v.extend_from_slice(&self.cbuf);
                    self.cbuf = v;
                }
            }
            b"kick" => {
                // SV_Kick_f
                if argv.len() == 2 {
                    match self.player_by_name(&argv[1]) {
                        Some(c) => self.drop_client(c, b"was kicked"),
                        None => {
                            let all = lower(&argv[1]) == b"all";
                            if all || lower(&argv[1]) == b"allbots" {
                                for c in 0..self.maxclients() {
                                    if self.clients[c].state == CState::Free {
                                        continue;
                                    }
                                    if !all && !self.clients[c].bot {
                                        continue;
                                    }
                                    self.drop_client(c, b"was kicked");
                                }
                            }
                        }
                    }
                }
            }
            b"say" => {
                // SV_ConSay_f (a dedicated server's)
                if argv.len() >= 2 {
                    let mut m = b"chat \"console: ".to_vec();
                    m.extend_from_slice(&argv[1..].join(&b' '));
                    m.extend_from_slice(b"\n\"");
                    self.send_server_command(None, &m);
                }
            }
            b"wait" => {
                // Cmd_Wait_f
                self.cmd_wait = if argv.len() == 2 { c_atoi(&argv[1]) } else { 1 };
            }
            b"clientkick" => {
                if argv.len() == 2 {
                    let n = c_atoi(&argv[1]);
                    if n >= 0 && (n as usize) < self.maxclients() && self.clients[n as usize].state != CState::Free {
                        self.drop_client(n as usize, b"was kicked");
                    }
                }
            }
            b"set" | b"seta" | b"sets" | b"setu" => {
                if argv.len() >= 3 {
                    let v: Vec<u8> = argv[2..].join(&b' ');
                    let i = self.cvar_set2(&argv[1], Some(&v), false);
                    if let Some(i) = i {
                        match &cmd[..] {
                            b"seta" => self.cvars[i].flags |= CVAR_ARCHIVE,
                            b"sets" => self.cvars[i].flags |= CVAR_SERVERINFO,
                            b"setu" => self.cvars[i].flags |= CVAR_USERINFO,
                            _ => {}
                        }
                    }
                }
            }
            b"map" | b"devmap" | b"spmap" | b"spdevmap" | b"exec" | b"echo" => {
                // not done here: changing the map, files
                self.note(format!("not executed: {}", String::from_utf8_lossy(text)));
            }
            _ => {
                if let Some(i) = self.find_var(&argv[0]) {
                    // Cvar_Command
                    if argv.len() > 1 {
                        let n = self.cvars[i].name.clone();
                        self.cvar_set2(&n, Some(&argv[1]), false);
                    }
                    return;
                }
                // not an engine command: the game's (SV_GameCommand)
                if !self.loading {
                    self.argv = argv;
                    self.vm_call(GAME_CONSOLE_COMMAND, &[]);
                }
            }
        }
    }

    /// SV_MapRestart_f
    pub unsafe fn map_restart_cmd(&mut self) {
        if self.frame_time == self.server_id {
            return;
        }
        if !self.running {
            return;
        }
        if self.restart_time != 0 {
            return;
        }
        let delay = if self.argv.len() > 1 { c_atoi(&self.argv[1]) } else { 5 };
        if delay != 0 && self.cvar_value(b"g_doWarmup") == 0.0 {
            self.restart_time = self.svs_time.wrapping_add(delay.wrapping_mul(1000));
            let s = format!("{}", self.restart_time);
            self.set_configstring(5, s.as_bytes());
            return;
        }
        let gt = self.find_var(b"g_gametype").map(|i| self.cvars[i].modified).unwrap_or(false);
        let mc = self.find_var(b"sv_maxclients").map(|i| self.cvars[i].modified).unwrap_or(false);
        if gt || mc {
            self.note("variable change -- restarting".into());
            let m = self.mapname.clone();
            self.spawn_server(&m);
            return;
        }
        self.counts.restarts += 1;
        self.note("map_restart".into());
        self.server_id = self.frame_time;
        let s = format!("{}", self.server_id);
        self.cvar_set("sv_serverid", &s);
        self.loading = true;
        self.restarting = true;
        // SV_RestartGameProgs
        self.vm_call(GAME_SHUTDOWN, &[1]);
        if self.ended.is_some() {
            return;
        }
        self.part.fresh();
        self.init_game_vm(1);
        for _ in 0..3 {
            if self.ended.is_some() {
                return;
            }
            self.vm_call(GAME_RUN_FRAME, &[self.svs_time]);
            self.svs_time += 100;
        }
        self.loading = false;
        self.restarting = false;
        for i in 0..self.maxclients() {
            if self.ended.is_some() {
                return;
            }
            if self.clients[i].state < CState::Connected {
                continue;
            }
            let bot = self.clients[i].bot as i32;
            // add the map_restart command
            self.add_server_command(i, b"map_restart\n");
            if self.clients[i].state < CState::Connected {
                continue;
            }
            let r = self.vm_call(GAME_CLIENT_CONNECT, &[i as i32, 0, bot]);
            if let Some(Ev::Ret(A::S(denied))) = self.events.last().cloned() {
                self.drop_client(i, &denied);
                continue;
            }
            if r == CallEnd::Aborted {
                return;
            }
            let cmd = self.clients[i].last_usercmd;
            self.enter_world(i, cmd);
        }
        if self.ended.is_none() {
            self.vm_call(GAME_RUN_FRAME, &[self.svs_time]);
            self.svs_time += 100;
        }
    }

    /// SV_InitGameVM
    unsafe fn init_game_vm(&mut self, restart: i32) {
        self.entity_parse = cml::CM_EntityString();
        for c in self.clients.iter_mut() {
            c.gentity = false;
        }
        self.vm_call(GAME_INIT, &[self.svs_time, self.random_seed, restart]);
    }

    /// SV_SpawnServer, on the map already loaded in cm (the driver loads
    /// it once for all hosts).
    /// After a Com_Error (ERR_DROP): SV_Shutdown (GAME_SHUTDOWN, every
    /// client gone), then the map started again as an admin would ("map").
    pub unsafe fn restart_after_drop(&mut self) {
        let msg = self.ended.take().unwrap_or_default();
        self.note(format!("server crashed: {msg}"));
        self.cbuf.clear();
        if self.running {
            self.running = false;
            self.vm_call(GAME_SHUTDOWN, &[0]);
        }
        for c in self.clients.iter_mut() {
            c.state = CState::Free;
            c.gentity = false;
        }
        if self.ended.is_some() {
            return;
        }
        let map = self.mapname.clone();
        self.spawn_server(&map);
    }

    pub unsafe fn spawn_server(&mut self, map: &[u8]) {
        if self.running {
            self.vm_call(GAME_SHUTDOWN, &[0]);
        }
        self.note(format!("spawn server {}", String::from_utf8_lossy(map)));
        // Hunk_Clear: the botlib's hunk memory goes
        self.hunk_clear();
        let s = format!("{}", self.map_checksum);
        self.cvar_set("sv_mapChecksum", &s);
        self.cvar_set("nextmap", "map_restart 0");
        for c in self.configstrings.iter_mut() {
            c.clear();
        }
        self.gentities = 0;
        self.num_entities = 0;
        self.gentity_size = 0;
        self.game_clients = 0;
        self.game_client_size = 0;
        self.mapname = map.to_vec();
        self.cvar_set("mapname", &String::from_utf8_lossy(map));
        self.server_id = self.frame_time;
        let s = format!("{}", self.server_id);
        self.cvar_set("sv_serverid", &s);
        self.clear_world();
        // area portals all closed again (CM_LoadMap clears them)
        let n = cml::cm.numAreas as usize;
        self.portals = vec![0; n * n];
        self.restart_time = 0;
        self.loading = true;
        self.running = true;
        self.part.fresh();
        // SV_InitGameProgs: bot_enable is latched here
        self.bot_enable = self.cvar_int(b"bot_enable") != 0;
        self.init_game_vm(0);
        // (and SV_BoundMaxClients clears sv_maxclients->modified: else
        // every map_restart would start the map again the slow way)
        for n in [&b"g_gametype"[..], &b"sv_maxclients"[..]] {
            if let Some(i) = self.find_var(n) {
                self.cvars[i].modified = false;
            }
        }
        for _ in 0..3 {
            if self.ended.is_some() {
                return;
            }
            self.vm_call(GAME_RUN_FRAME, &[self.svs_time]);
            self.bot_frame(self.svs_time);
            self.svs_time += 100;
        }
        for i in 0..self.maxclients() {
            if self.ended.is_some() {
                return;
            }
            if self.clients[i].state >= CState::Connected {
                let bot = self.clients[i].bot;
                self.vm_call(GAME_CLIENT_CONNECT, &[i as i32, 0, bot as i32]);
                if let Some(Ev::Ret(A::S(denied))) = self.events.last().cloned() {
                    self.drop_client(i, &denied);
                } else if !bot {
                    self.clients[i].state = CState::Connected;
                } else {
                    self.clients[i].state = CState::Active;
                    (*self.gentity(i as i32)).s.number = i as i32;
                    self.clients[i].gentity = true;
                    self.vm_call(GAME_CLIENT_BEGIN, &[i as i32]);
                }
            }
        }
        if self.ended.is_some() {
            return;
        }
        self.vm_call(GAME_RUN_FRAME, &[self.svs_time]);
        self.bot_frame(self.svs_time);
        self.svs_time += 100;
        let sys = self.info_string(CVAR_SYSTEMINFO, true);
        self.modified_flags &= !CVAR_SYSTEMINFO;
        self.set_configstring(1, &sys);
        let si = self.info_string(CVAR_SERVERINFO, false);
        self.set_configstring(0, &si);
        self.modified_flags &= !CVAR_SERVERINFO;
        self.loading = false;
        // Hunk_SetMark
        self.hunk_mark = true;
    }

    /// SV_DirectConnect, from the point a slot is chosen. Returns the
    /// game's refusal, if any.
    pub unsafe fn connect(&mut self, i: usize, userinfo: &[u8], ip: &[u8]) -> Option<Vec<u8>> {
        let mut ui = vec![0u8; MAX_INFO_STRING];
        ui[..userinfo.len().min(MAX_INFO_STRING - 1)].copy_from_slice(&userinfo[..userinfo.len().min(MAX_INFO_STRING - 1)]);
        let k = cstr(b"ip");
        let v = cstr(ip);
        Info_SetValueForKey(ui.as_mut_ptr() as *mut c_char, k.as_ptr() as _, v.as_ptr() as _);
        let ui = read_cstr(ui.as_ptr());
        self.clients[i] = Client::default();
        self.clients[i].gentity = true;
        self.clients[i].ip = ip.to_vec();
        self.clients[i].userinfo = ui;
        self.note(format!("connect client {i}"));
        self.vm_call(GAME_CLIENT_CONNECT, &[i as i32, 1, 0]);
        if let Some(Ev::Ret(A::S(denied))) = self.events.last().cloned() {
            return Some(denied);
        }
        if self.ended.is_some() {
            return None;
        }
        self.userinfo_changed(i);
        self.clients[i].state = CState::Connected;
        None
    }

    /// SV_UserinfoChanged (the parts that change the userinfo)
    unsafe fn userinfo_changed(&mut self, i: usize) {
        let mut ui = vec![0u8; MAX_INFO_STRING];
        let cur = self.clients[i].userinfo.clone();
        ui[..cur.len()].copy_from_slice(&cur);
        self.clients[i].name = info_value(&cur, b"name");
        self.clients[i].name.truncate(31);
        let h = info_value(&cur, b"handicap");
        if !h.is_empty() {
            let n = c_atoi(&h);
            if n <= 0 || n > 100 || h.len() > 4 {
                let k = cstr(b"handicap");
                let v = cstr(b"100");
                Info_SetValueForKey(ui.as_mut_ptr() as *mut c_char, k.as_ptr() as _, v.as_ptr() as _);
            }
        }
        if info_value(&read_cstr(ui.as_ptr()), b"ip").is_empty() {
            let k = cstr(b"ip");
            let v = cstr(&self.clients[i].ip);
            Info_SetValueForKey(ui.as_mut_ptr() as *mut c_char, k.as_ptr() as _, v.as_ptr() as _);
        }
        self.clients[i].userinfo = read_cstr(ui.as_ptr());
    }

    /// SV_ClientEnterWorld
    pub unsafe fn enter_world(&mut self, i: usize, cmd: g::usercmd_t) {
        self.clients[i].state = CState::Active;
        (*self.gentity(i as i32)).s.number = i as i32;
        self.clients[i].gentity = true;
        self.clients[i].last_usercmd = cmd;
        self.vm_call(GAME_CLIENT_BEGIN, &[i as i32]);
    }

    /// A packet of usercmds from client i (SV_UserMove): the first packet
    /// after the gamestate puts the client in the world.
    pub unsafe fn user_move(&mut self, i: usize, cmds: &[g::usercmd_t]) {
        match self.clients[i].state {
            CState::Connected => {
                // SV_SendClientGameState: the packet's commands are dropped
                self.clients[i].state = CState::Primed;
                return;
            }
            CState::Primed => {
                if cmds.is_empty() {
                    return;
                }
                self.enter_world(i, cmds[0]);
            }
            CState::Active => {}
            _ => return,
        }
        for k in 0..cmds.len() {
            if self.ended.is_some() {
                return;
            }
            if cmds[k].serverTime > cmds[cmds.len() - 1].serverTime {
                continue;
            }
            if cmds[k].serverTime <= self.clients[i].last_usercmd.serverTime {
                continue;
            }
            // SV_ClientThink
            self.clients[i].last_usercmd = cmds[k];
            if self.clients[i].state != CState::Active {
                return;
            }
            self.vm_call(GAME_CLIENT_THINK, &[i as i32]);
        }
    }

    /// SV_ExecuteClientCommand
    pub unsafe fn client_command(&mut self, i: usize, text: &[u8]) {
        self.argv = tokenize(text);
        let a0 = self.argv.first().cloned().unwrap_or_default();
        match &a0[..] {
            b"userinfo" => {
                let mut v = self.argv.get(1).cloned().unwrap_or_default();
                v.truncate(MAX_INFO_STRING - 1);
                self.clients[i].userinfo = v;
                self.userinfo_changed(i);
                self.vm_call(GAME_CLIENT_USERINFO_CHANGED, &[i as i32]);
            }
            b"disconnect" => self.drop_client(i, b"disconnected"),
            _ => {
                if !self.loading {
                    self.vm_call(GAME_CLIENT_COMMAND, &[i as i32]);
                }
            }
        }
    }

    /// A console command typed at the server.
    pub unsafe fn console_command(&mut self, text: &[u8]) {
        self.execute_string(text);
    }

    /// One server frame (Com_Frame's Cbuf_Execute, then SV_Frame).
    pub unsafe fn frame(&mut self, msec: i32) {
        self.frame_time += 1;
        self.cbuf_execute();
        if self.ended.is_some() {
            return;
        }
        if self.restart_time != 0 && self.svs_time >= self.restart_time {
            self.restart_time = 0;
            self.cbuf.extend_from_slice(b"map_restart 0\n");
            return;
        }
        if self.modified_flags & CVAR_SERVERINFO != 0 {
            let si = self.info_string(CVAR_SERVERINFO, false);
            self.set_configstring(0, &si);
            self.modified_flags &= !CVAR_SERVERINFO;
        }
        if self.modified_flags & CVAR_SYSTEMINFO != 0 {
            let si = self.info_string(CVAR_SYSTEMINFO, true);
            self.set_configstring(1, &si);
            self.modified_flags &= !CVAR_SYSTEMINFO;
        }
        // SV_CalcPings
        for i in 0..self.maxclients() {
            if self.clients[i].state != CState::Active || !self.clients[i].gentity {
                self.clients[i].ping = 999;
                continue;
            }
            if self.is_bot_entity(i) {
                self.clients[i].ping = 0;
                continue;
            }
            let p = 30 + 7 * i as i32;
            self.clients[i].ping = p;
            (*self.game_client(i as i32)).ping = p;
        }
        self.bot_frame(self.svs_time);
        if self.ended.is_some() {
            return;
        }
        self.svs_time = self.svs_time.wrapping_add(msec);
        self.vm_call(GAME_RUN_FRAME, &[self.svs_time]);
        // SV_CheckTimeouts: zombies are freed after sv_zombietime (2 s)
        for c in self.clients.iter_mut() {
            if c.state == CState::Zombie && self.svs_time - c.zombie_since > 2000 {
                c.state = CState::Free;
            }
        }
        // SV_SendClientMessages: the bots' snapshots
        if self.ended.is_none() {
            self.bot_snapshots();
        }
    }

    pub unsafe fn shutdown(&mut self) {
        if self.running {
            self.vm_call(GAME_SHUTDOWN, &[0]);
            self.running = false;
        }
    }
}

/// (int)f for the s.solid encoding (x86 cvttss2si)
pub fn q3ref_ftoi(f: f32) -> i32 {
    if f.is_nan() || f >= 2147483648.0 || f < -2147483648.0 {
        i32::MIN
    } else {
        f as i32
    }
}

pub unsafe fn info_value(s: &[u8], key: &[u8]) -> Vec<u8> {
    let s = cstr(s);
    let k = cstr(key);
    read_cstr(Info_ValueForKey(s.as_ptr() as _, k.as_ptr() as _) as *const u8)
}

/// The syscall handler every participant's module calls.
pub unsafe extern "C" fn handler(args: *mut isize) -> isize {
    (*CURRENT).syscall(args)
}

/// src/crash.c's callback: a crash inside a module call abandons the call
/// as a Com_Error would (recorded with the module's function it happened
/// in, so both modules must crash at the same place); anywhere else the
/// process dies.
pub unsafe extern "C" fn crash_handler(sig: c_int, pc: usize) -> c_int {
    if CURRENT.is_null() || (*CURRENT).depth == 0 {
        return 0;
    }
    let h = &mut *CURRENT;
    let name = match sig {
        11 => "SIGSEGV",
        7 => "SIGBUS",
        8 => "SIGFPE",
        4 => "SIGILL",
        _ => "signal",
    };
    let at = h.part.native().and_then(|n| n.func_containing(pc)).unwrap_or("?").to_string();
    let msg = format!("module crashed: {name} in {at}");
    h.events.push(Ev::Engine(format!("Com_Error: {msg}")));
    if h.ended.is_none() {
        h.ended = Some(msg);
    }
    1
}

extern "C" {
    pub fn q3rg_catch_crashes(cb: unsafe extern "C" fn(c_int, usize) -> c_int);
}

/// Drains the shims' console buffer (the cm's and files' prints).
pub fn drain_shim_output() -> Vec<u8> {
    let mut buf = vec![0u8; 1 << 16];
    let n = unsafe { ref_shim_take_output(buf.as_mut_ptr() as *mut c_char, buf.len() as c_int) };
    buf.truncate(n.max(0) as usize);
    buf
}

include!("bots.rs");

impl Host {
    /// Records a syscall's arguments now (before a call that may call
    /// into the module again, or longjmp out).
    unsafe fn set_sys_args(&mut self, idx: usize, rargs: &mut Vec<A>) {
        if let Ev::Sys(r) = &mut self.events[idx] {
            r.args = std::mem::take(rargs);
        }
    }
}

include!("botlib.rs");
