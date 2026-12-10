//! The engine side of one cgame module: one `Host` per participant, each
//! with its own client state (cvars, commands, the gamestate and its
//! configstrings, the server commands and snapshots it has been given, the
//! usercmds, key catcher, file handles, the renderer's and the sound
//! system's registrations, rand() state ...), so that two modules fed the
//! same inputs can be run one after the other and compared. The code
//! follows code/client/cl_cgame.c (CL_CgameSystemCalls, CL_GetSnapshot,
//! CL_GetServerCommand, CL_ConfigstringModified ...), with the collision
//! map from qcommon::cm, files from qcommon::files and the precompiler
//! (PC_*) from q3botlib, and these approximations of the renderer and the
//! sound system (the same for both modules): handles are numbered in
//! registration order (a model, skin, sound or image that does not exist
//! gets 0, as the renderer gives); R_LerpTag and R_ModelBounds read the
//! md3 files; R_MarkFragments returns the projected polygon as one
//! fragment; R_LightForPoint is a fixed function of the point; everything
//! drawn, added to the scene or played is recorded, not rendered.
//!
//! Every syscall is recorded as a normalised `Rec` (see `A`), so two
//! modules' streams compare whatever their address spaces.

#![allow(dead_code, clippy::missing_safety_doc)]

use std::collections::{HashMap, HashSet};
use std::ffi::{c_char, c_int, c_void, CStr};
use std::ptr::null_mut;

use crate::demo;
use crate::native::{CallEnd, Native};
use crate::walk::base as g;
use qcommon::cm::load as cml;
use qcommon::cm::test as cmt;
use qcommon::cm::trace as cmtr;

extern "C" {
    fn atof(s: *const c_char) -> f64;
    fn atoi(s: *const c_char) -> c_int;
    fn lrintf(x: f32) -> i64;
    fn initstate(seed: u32, state: *mut c_char, n: usize) -> *mut c_char;
    fn setstate(state: *mut c_char) -> *mut c_char;
    fn COM_Parse(data: *mut *mut c_char) -> *mut c_char;
    fn ref_shim_take_output(buf: *mut c_char, size: c_int) -> c_int;
    fn q3rc_botlib_take(buf: *mut c_char, size: c_int) -> c_int;
}

pub const MAX_CONFIGSTRINGS: usize = 1024;
pub const MAX_GAMESTATE_CHARS: usize = 16000;
pub const MAX_RELIABLE_COMMANDS: i32 = 64;
pub const CMD_BACKUP: i32 = 64;
pub const PACKET_BACKUP: i32 = 32;
pub const MAX_ENTITIES_IN_SNAPSHOT: usize = 256;
pub const CS_SERVERINFO: usize = 0;
pub const CS_SYSTEMINFO: usize = 1;

pub const KEYCATCH_CGAME: i32 = 8;

// vmMain commands (cg_public.h)
pub const CG_INIT: i32 = 0;
pub const CG_SHUTDOWN: i32 = 1;
pub const CG_CONSOLE_COMMAND: i32 = 2;
pub const CG_DRAW_ACTIVE_FRAME: i32 = 3;
pub const CG_CROSSHAIR_PLAYER: i32 = 4;
pub const CG_LAST_ATTACKER: i32 = 5;
pub const CG_KEY_EVENT: i32 = 6;
pub const CG_MOUSE_EVENT: i32 = 7;
pub const CG_EVENT_HANDLING: i32 = 8;

pub fn cg_cmd_name(c: i32) -> &'static str {
    [
        "CG_INIT",
        "CG_SHUTDOWN",
        "CG_CONSOLE_COMMAND",
        "CG_DRAW_ACTIVE_FRAME",
        "CG_CROSSHAIR_PLAYER",
        "CG_LAST_ATTACKER",
        "CG_KEY_EVENT",
        "CG_MOUSE_EVENT",
        "CG_EVENT_HANDLING",
    ]
    .get(c as usize)
    .copied()
    .unwrap_or("?")
}

const SYSCALLS: &[&str] = &[
    "CG_PRINT", "CG_ERROR", "CG_MILLISECONDS", "CG_CVAR_REGISTER", "CG_CVAR_UPDATE", "CG_CVAR_SET",
    "CG_CVAR_VARIABLESTRINGBUFFER", "CG_ARGC", "CG_ARGV", "CG_ARGS", "CG_FS_FOPENFILE", "CG_FS_READ",
    "CG_FS_WRITE", "CG_FS_FCLOSEFILE", "CG_SENDCONSOLECOMMAND", "CG_ADDCOMMAND", "CG_SENDCLIENTCOMMAND",
    "CG_UPDATESCREEN", "CG_CM_LOADMAP", "CG_CM_NUMINLINEMODELS", "CG_CM_INLINEMODEL", "CG_CM_LOADMODEL",
    "CG_CM_TEMPBOXMODEL", "CG_CM_POINTCONTENTS", "CG_CM_TRANSFORMEDPOINTCONTENTS", "CG_CM_BOXTRACE",
    "CG_CM_TRANSFORMEDBOXTRACE", "CG_CM_MARKFRAGMENTS", "CG_S_STARTSOUND", "CG_S_STARTLOCALSOUND",
    "CG_S_CLEARLOOPINGSOUNDS", "CG_S_ADDLOOPINGSOUND", "CG_S_UPDATEENTITYPOSITION", "CG_S_RESPATIALIZE",
    "CG_S_REGISTERSOUND", "CG_S_STARTBACKGROUNDTRACK", "CG_R_LOADWORLDMAP", "CG_R_REGISTERMODEL",
    "CG_R_REGISTERSKIN", "CG_R_REGISTERSHADER", "CG_R_CLEARSCENE", "CG_R_ADDREFENTITYTOSCENE",
    "CG_R_ADDPOLYTOSCENE", "CG_R_ADDLIGHTTOSCENE", "CG_R_RENDERSCENE", "CG_R_SETCOLOR", "CG_R_DRAWSTRETCHPIC",
    "CG_R_MODELBOUNDS", "CG_R_LERPTAG", "CG_GETGLCONFIG", "CG_GETGAMESTATE", "CG_GETCURRENTSNAPSHOTNUMBER",
    "CG_GETSNAPSHOT", "CG_GETSERVERCOMMAND", "CG_GETCURRENTCMDNUMBER", "CG_GETUSERCMD", "CG_SETUSERCMDVALUE",
    "CG_R_REGISTERSHADERNOMIP", "CG_MEMORY_REMAINING", "CG_R_REGISTERFONT", "CG_KEY_ISDOWN",
    "CG_KEY_GETCATCHER", "CG_KEY_SETCATCHER", "CG_KEY_GETKEY", "CG_PC_ADD_GLOBAL_DEFINE", "CG_PC_LOAD_SOURCE",
    "CG_PC_FREE_SOURCE", "CG_PC_READ_TOKEN", "CG_PC_SOURCE_FILE_AND_LINE", "CG_S_STOPBACKGROUNDTRACK",
    "CG_REAL_TIME", "CG_SNAPVECTOR", "CG_REMOVECOMMAND", "CG_R_LIGHTFORPOINT", "CG_CIN_PLAYCINEMATIC",
    "CG_CIN_STOPCINEMATIC", "CG_CIN_RUNCINEMATIC", "CG_CIN_DRAWCINEMATIC", "CG_CIN_SETEXTENTS",
    "CG_R_REMAP_SHADER", "CG_S_ADDREALLOOPINGSOUND", "CG_S_STOPLOOPINGSOUND", "CG_CM_TEMPCAPSULEMODEL",
    "CG_CM_CAPSULETRACE", "CG_CM_TRANSFORMEDCAPSULETRACE", "CG_R_ADDADDITIVELIGHTTOSCENE",
    "CG_GET_ENTITY_TOKEN", "CG_R_ADDPOLYSTOSCENE", "CG_R_INPVS", "CG_FS_SEEK",
];

pub fn syscall_name(n: i32) -> String {
    if n >= 0 && (n as usize) < SYSCALLS.len() {
        return SYSCALLS[n as usize].to_string();
    }
    match n {
        109 => "CG_TESTPRINTINT".into(),
        110 => "CG_TESTPRINTFLOAT".into(),
        _ => format!("syscall {n}"),
    }
}

/// Points libc's random() at a state buffer of the test's own between
/// calls into a module (as q3ref-game's host does).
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

/// A normalised syscall argument.
#[derive(Clone, PartialEq, Debug)]
pub enum A {
    I(i32),
    /// float bits
    F(u32),
    S(Vec<u8>),
    Null,
    /// a pointer into the module's data, by the object ("cg+1234"), or "?"
    /// for one elsewhere (the stack)
    Ptr(String),
    V3([u32; 3]),
    /// floats by their bits
    Fs(Vec<u32>),
    /// the bytes of a struct with no pointers (refEntity_t, refdef_t ...)
    Bytes(&'static str, Vec<u8>),
}

impl A {
    pub fn show(&self) -> String {
        match self {
            A::I(x) => format!("{x}"),
            A::F(b) => format!("{}f({b:#x})", f32::from_bits(*b)),
            A::S(s) => format!("\"{}\"", crate::walk::show_bytes(s)),
            A::Null => "NULL".into(),
            A::Ptr(s) => format!("&{s}"),
            A::V3(v) => format!("({} {} {})", f32::from_bits(v[0]), f32::from_bits(v[1]), f32::from_bits(v[2])),
            A::Fs(v) => format!("{:?}", v.iter().map(|b| f32::from_bits(*b)).collect::<Vec<_>>()),
            A::Bytes(t, b) => format!("{t}[{} bytes]", b.len()),
        }
    }
}

/// One syscall as the engine sees it.
#[derive(Clone, PartialEq, Debug)]
pub struct Rec {
    pub num: i32,
    pub args: Vec<A>,
    pub ret: i64,
}

/// What happens across the module interface, in order.
#[derive(Clone, PartialEq, Debug)]
pub enum Ev {
    /// vmMain(cmd, args...) entered
    Call(i32, Vec<i32>),
    Sys(Rec),
    Ret(i64),
    /// vmMain abandoned (CG_ERROR, an engine error, a crash)
    Aborted,
    /// something the engine did
    Engine(String),
}

pub struct Cvar {
    pub name: Vec<u8>,
    pub string: Vec<u8>,
    pub flags: i32,
    pub modification_count: i32,
    pub value: f32,
    pub integer: i32,
}

fn cstr(b: &[u8]) -> Vec<u8> {
    let mut v = b.to_vec();
    v.push(0);
    v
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

/// What the engine printed during the current module call, put aside while
/// the host does work of its own that prints (see `quiet`).
static mut STASH: Vec<u8> = Vec::new();

pub fn drain_shim_output() -> Vec<u8> {
    let mut buf = vec![0u8; 1 << 16];
    let n = unsafe { ref_shim_take_output(buf.as_mut_ptr() as *mut c_char, buf.len() as c_int) };
    buf.truncate(n.max(0) as usize);
    unsafe {
        let mut out = std::mem::take(&mut STASH);
        out.extend(buf);
        out
    }
}

/// Runs host work whose engine output belongs to neither module (the
/// world's caches: only the first host to ask causes it), keeping what the
/// module printed before.
pub unsafe fn quiet<T>(f: impl FnOnce() -> T) -> T {
    let keep = drain_shim_output();
    let r = f();
    drain_shim_output();
    STASH = keep;
    r
}

pub fn drain_botlib_output() -> Vec<u8> {
    let mut buf = vec![0u8; 1 << 16];
    let n = unsafe { q3rc_botlib_take(buf.as_mut_ptr() as *mut c_char, buf.len() as c_int) };
    buf.truncate(n.max(0) as usize);
    buf
}

// ------------------------------------------------------------- the world

/// An md3 model's frame bounds and tags, for R_ModelBounds and R_LerpTag.
pub struct Md3 {
    /// (mins, maxs) per frame
    pub bounds: Vec<([f32; 3], [f32; 3])>,
    pub tag_names: Vec<Vec<u8>>,
    /// per frame, per tag: origin, axis
    pub tags: Vec<Vec<([f32; 3], [[f32; 3]; 3])>>,
}

fn md3_parse(b: &[u8]) -> Option<Md3> {
    let i32_at = |o: usize| -> Option<i32> { b.get(o..o + 4).map(|x| i32::from_le_bytes(x.try_into().unwrap())) };
    let f32_at = |o: usize| -> Option<f32> { i32_at(o).map(|x| f32::from_bits(x as u32)) };
    if b.get(0..4)? != b"IDP3" {
        return None;
    }
    let num_frames = i32_at(76)? as usize;
    let num_tags = i32_at(80)? as usize;
    let ofs_frames = i32_at(92)? as usize;
    let ofs_tags = i32_at(96)? as usize;
    let mut bounds = Vec::new();
    for f in 0..num_frames {
        let o = ofs_frames + f * 56;
        let v = |k: usize| f32_at(o + k * 4);
        bounds.push(([v(0)?, v(1)?, v(2)?], [v(3)?, v(4)?, v(5)?]));
    }
    let mut tags = Vec::new();
    let mut tag_names = Vec::new();
    for f in 0..num_frames {
        let mut fr = Vec::new();
        for t in 0..num_tags {
            let o = ofs_tags + (f * num_tags + t) * 112;
            if f == 0 {
                let n = b.get(o..o + 64)?;
                let end = n.iter().position(|&c| c == 0).unwrap_or(64);
                tag_names.push(n[..end].to_vec());
            }
            let v = |k: usize| f32_at(o + 64 + k * 4);
            fr.push((
                [v(0)?, v(1)?, v(2)?],
                [[v(3)?, v(4)?, v(5)?], [v(6)?, v(7)?, v(8)?], [v(9)?, v(10)?, v(11)?]],
            ));
        }
        tags.push(fr);
    }
    Some(Md3 { bounds, tag_names, tags })
}

/// What every host shares: the files (qcommon's FS, set up by the driver),
/// the collision map (qcommon's cm, loaded by the driver), the shader
/// names the scripts define, parsed md3 files.
pub struct World {
    pub shader_names: HashSet<Vec<u8>>,
    pub md3: HashMap<Vec<u8>, Option<std::rc::Rc<Md3>>>,
    pub file_len: HashMap<Vec<u8>, i32>,
    pub entity_string: Vec<u8>,
    pub num_inline: i32,
    pub mapname: Vec<u8>,
}

impl World {
    pub unsafe fn new(mapname: &[u8]) -> World {
        let mut w = World {
            shader_names: HashSet::new(),
            md3: HashMap::new(),
            file_len: HashMap::new(),
            entity_string: read_cstr(cml::CM_EntityString() as *const u8),
            num_inline: cml::CM_NumInlineModels(),
            mapname: mapname.to_vec(),
        };
        // the shader scripts: every name at brace depth 0
        let mut buf = vec![0u8; 1 << 16];
        let n = qcommon::files::FS_GetFileList(
            c"scripts".as_ptr(),
            c".shader".as_ptr(),
            buf.as_mut_ptr() as *mut c_char,
            buf.len() as c_int,
        );
        let mut p = 0usize;
        for _ in 0..n {
            let end = p + buf[p..].iter().position(|&c| c == 0).unwrap();
            let name = [b"scripts/".as_slice(), &buf[p..end]].concat();
            p = end + 1;
            if let Some(text) = w.read_file(&name) {
                w.scan_shaders(&text);
            }
        }
        drain_shim_output();
        w
    }

    fn scan_shaders(&mut self, text: &[u8]) {
        let mut i = 0;
        let mut depth = 0;
        while i < text.len() {
            let c = text[i];
            if c == b'/' && text.get(i + 1) == Some(&b'/') {
                while i < text.len() && text[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if c == b'/' && text.get(i + 1) == Some(&b'*') {
                i += 2;
                while i + 1 < text.len() && !(text[i] == b'*' && text[i + 1] == b'/') {
                    i += 1;
                }
                i += 2;
                continue;
            }
            if c.is_ascii_whitespace() {
                i += 1;
                continue;
            }
            if c == b'{' {
                depth += 1;
                i += 1;
                continue;
            }
            if c == b'}' {
                depth -= 1;
                i += 1;
                continue;
            }
            let s = i;
            while i < text.len() && !text[i].is_ascii_whitespace() && text[i] != b'{' && text[i] != b'}' {
                i += 1;
            }
            if depth == 0 {
                self.shader_names.insert(lower(&text[s..i]));
            }
        }
    }

    pub unsafe fn read_file(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        if name.is_empty() {
            return None;
        }
        let n = cstr(name);
        let mut buf: *mut c_void = null_mut();
        let len = qcommon::files::FS_ReadFile(n.as_ptr() as *const c_char, &mut buf);
        if len < 0 || buf.is_null() {
            return None;
        }
        let v = std::slice::from_raw_parts(buf as *const u8, len as usize).to_vec();
        qcommon::files::FS_FreeFile(buf);
        Some(v)
    }

    pub unsafe fn file_exists(&mut self, name: &[u8]) -> bool {
        if name.is_empty() {
            return false;
        }
        if let Some(&l) = self.file_len.get(name) {
            return l >= 0;
        }
        let n = cstr(name);
        // cached for both hosts: what FS prints is not either module's
        let len = quiet(|| qcommon::files::FS_ReadFile(n.as_ptr() as *const c_char, null_mut()));
        self.file_len.insert(name.to_vec(), len);
        len >= 0
    }

    pub unsafe fn md3(&mut self, name: &[u8]) -> Option<std::rc::Rc<Md3>> {
        if let Some(m) = self.md3.get(name) {
            return m.clone();
        }
        let m = quiet(|| self.read_file(name)).and_then(|b| md3_parse(&b)).map(std::rc::Rc::new);
        self.md3.insert(name.to_vec(), m.clone());
        m
    }

    fn strip_ext(name: &[u8]) -> Vec<u8> {
        match name.iter().rposition(|&c| c == b'.') {
            Some(i) if !name[i..].contains(&b'/') => name[..i].to_vec(),
            _ => name.to_vec(),
        }
    }

    /// Whether R_FindShader would find a shader or an image for the name.
    pub unsafe fn shader_exists(&mut self, name: &[u8]) -> bool {
        let base = Self::strip_ext(name);
        if self.shader_names.contains(&lower(&base)) {
            return true;
        }
        if self.file_exists(name) {
            return true;
        }
        for ext in [b".tga".as_slice(), b".jpg".as_slice()] {
            if self.file_exists(&[base.as_slice(), ext].concat()) {
                return true;
            }
        }
        false
    }
}

/// Names registered with the renderer or the sound system: handle -> name
/// (index), 0 for one that does not exist.
#[derive(Default)]
pub struct Reg {
    pub names: Vec<Vec<u8>>,
    pub ok: Vec<bool>,
    pub map: HashMap<Vec<u8>, usize>,
}

impl Reg {
    /// The handle (1-based) of a name, registering it (exists says whether
    /// it loads); 0 when it does not.
    fn get(&mut self, key: Vec<u8>, name: &[u8], exists: impl FnOnce() -> bool) -> i32 {
        if let Some(&i) = self.map.get(&key) {
            return if self.ok[i] { i as i32 + 1 } else { 0 };
        }
        let ok = exists();
        self.names.push(name.to_vec());
        self.ok.push(ok);
        self.map.insert(key, self.names.len() - 1);
        if ok {
            self.names.len() as i32
        } else {
            0
        }
    }
    fn name(&self, h: i32) -> Option<&[u8]> {
        if h < 1 {
            return None;
        }
        self.names.get(h as usize - 1).map(|v| v.as_slice())
    }
}

/// What counts the run shows, per case.
#[derive(Default, Clone, Debug)]
pub struct Counts {
    pub module_calls: u64,
    pub syscalls: u64,
    pub refents: u64,
    pub polys: u64,
    pub pics: u64,
    pub sounds: u64,
    pub traces: u64,
    pub server_cmds: u64,
    pub snapshots: u64,
}

pub static mut CURRENT: *mut Host = null_mut();

/// One client and its cgame module.
pub struct Host {
    pub part: Native,
    pub mp: bool,
    pub cvars: Vec<Cvar>,
    pub cvar_index: HashMap<Vec<u8>, usize>,
    /// the commands the module added (CG_ADDCOMMAND), in order
    pub commands: Vec<Vec<u8>>,
    pub argv: Vec<Vec<u8>>,
    pub args_text: Vec<u8>,
    /// the configstrings of the current gamestate
    pub cs: Vec<Vec<u8>>,
    pub server_commands: HashMap<i32, Vec<u8>>,
    pub command_seq: i32,
    pub last_executed: i32,
    pub big_cs: Vec<u8>,
    /// snapshots by message number, and cl.snap's
    pub snaps: HashMap<i32, demo::Snap>,
    pub snap_num: i32,
    pub snap_time: i32,
    pub ping: i32,
    pub cmds: Vec<g::usercmd_s>,
    pub cmd_number: i32,
    pub user_cmd_value: i32,
    pub sensitivity: f32,
    pub catcher: i32,
    pub keys_down: HashSet<i32>,
    pub fs_handles: Vec<c_int>,
    pub pc_handles: Vec<c_int>,
    pub models: Reg,
    pub skins: Reg,
    pub shaders: Reg,
    pub sounds: Reg,
    pub fonts: HashMap<Vec<u8>, Vec<u8>>,
    pub entity_pos: usize,
    pub entity_buf: Vec<u8>,
    pub cin: i32,
    pub millis: i32,
    pub rand_state: Box<[u8; 256]>,
    pub events: Vec<Ev>,
    pub console: Vec<u8>,
    /// the client state the driver keeps for both: what UPDATESCREEN draws
    pub server_time: i32,
    pub demoplaying: bool,
    pub loading: bool,
    pub depth: i32,
    pub counts: Counts,
    /// why the module stopped (an error or a crash), if it did
    pub ended: Option<String>,
    pub world: *mut World,
    pub glconfig: g::glconfig_t,
}

impl Host {
    pub fn new(part: Native, mp: bool, world: *mut World) -> Box<Host> {
        let mut glconfig: g::glconfig_t = unsafe { std::mem::zeroed() };
        glconfig.vidWidth = 1024;
        glconfig.vidHeight = 768;
        glconfig.windowAspect = 1024.0 / 768.0;
        glconfig.colorBits = 32;
        glconfig.depthBits = 24;
        glconfig.stencilBits = 8;
        glconfig.maxTextureSize = 2048;
        glconfig.maxActiveTextures = 4;
        glconfig.textureCompression = 0;
        glconfig.displayFrequency = 60;
        for (dst, src) in [
            (&mut glconfig.renderer_string[..], b"lockstep".as_slice()),
            (&mut glconfig.vendor_string[..], b"q3ref-cgame".as_slice()),
            (&mut glconfig.version_string[..], b"1.0".as_slice()),
        ] {
            for (i, &c) in src.iter().enumerate() {
                dst[i] = c as c_char;
            }
        }
        let mut h = Box::new(Host {
            part,
            mp,
            cvars: Vec::new(),
            cvar_index: HashMap::new(),
            commands: Vec::new(),
            argv: Vec::new(),
            args_text: Vec::new(),
            cs: vec![Vec::new(); MAX_CONFIGSTRINGS],
            server_commands: HashMap::new(),
            command_seq: 0,
            last_executed: 0,
            big_cs: Vec::new(),
            snaps: HashMap::new(),
            snap_num: 0,
            snap_time: 0,
            ping: 0,
            cmds: vec![unsafe { std::mem::zeroed() }; CMD_BACKUP as usize],
            cmd_number: 0,
            user_cmd_value: 0,
            sensitivity: 1.0,
            catcher: 0,
            keys_down: HashSet::new(),
            fs_handles: Vec::new(),
            pc_handles: Vec::new(),
            models: Reg::default(),
            skins: Reg::default(),
            shaders: Reg::default(),
            sounds: Reg::default(),
            fonts: HashMap::new(),
            entity_pos: 0,
            entity_buf: Vec::new(),
            cin: 0,
            millis: 0,
            rand_state: Box::new([0; 256]),
            events: Vec::new(),
            console: Vec::new(),
            server_time: 0,
            demoplaying: true,
            loading: false,
            depth: 0,
            counts: Counts::default(),
            ended: None,
            world,
            glconfig,
        });
        unsafe {
            initstate(1, h.rand_state.as_mut_ptr() as *mut c_char, 256);
            rand_idle();
        }
        h.entity_buf = cstr(&h.w().entity_string);
        h
    }

    fn w(&self) -> &mut World {
        unsafe { &mut *self.world }
    }

    pub fn label(&self) -> String {
        self.part.label.clone()
    }

    // ---------------------------------------------------------------- cvars

    pub fn find_var(&self, name: &[u8]) -> Option<usize> {
        self.cvar_index.get(&lower(name)).copied()
    }

    unsafe fn set_values(c: &mut Cvar) {
        let s = cstr(&c.string);
        c.value = atof(s.as_ptr() as *const c_char) as f32;
        c.integer = atoi(s.as_ptr() as *const c_char);
    }

    /// Cvar_Get
    pub unsafe fn cvar_get(&mut self, name: &[u8], value: &[u8], flags: i32) -> usize {
        if let Some(i) = self.find_var(name) {
            self.cvars[i].flags |= flags;
            return i;
        }
        let mut c = Cvar { name: name.to_vec(), string: value.to_vec(), flags, modification_count: 1, value: 0.0, integer: 0 };
        Self::set_values(&mut c);
        self.cvars.push(c);
        self.cvar_index.insert(lower(name), self.cvars.len() - 1);
        self.cvars.len() - 1
    }

    /// Cvar_Set (no flags checks: the cgame sets only its own and user cvars)
    pub unsafe fn cvar_set(&mut self, name: &[u8], value: &[u8]) {
        let i = match self.find_var(name) {
            Some(i) => i,
            None => {
                self.cvar_get(name, value, 0);
                return;
            }
        };
        let c = &mut self.cvars[i];
        if c.string == value {
            return;
        }
        c.string = value.to_vec();
        c.modification_count += 1;
        Self::set_values(c);
    }

    pub fn cvar_string(&self, name: &[u8]) -> Vec<u8> {
        self.find_var(name).map(|i| self.cvars[i].string.clone()).unwrap_or_default()
    }

    unsafe fn cvar_update(&mut self, vc: *mut g::vmCvar_t) {
        let h = (*vc).handle;
        if h < 0 || h as usize >= self.cvars.len() {
            self.error(format!("Cvar_Update: handle out of range: {h}"));
        }
        let c = &self.cvars[h as usize];
        if c.modification_count == (*vc).modificationCount {
            return;
        }
        (*vc).modificationCount = c.modification_count;
        if c.string.len() + 1 > 256 {
            let msg = format!(
                "Cvar_Update: src {} length {} exceeds MAX_CVAR_VALUE_STRING",
                String::from_utf8_lossy(&c.string),
                c.string.len()
            );
            self.error(msg);
        }
        let s = c.string.clone();
        for (i, &b) in s.iter().enumerate() {
            (*vc).string[i] = b as c_char;
        }
        (*vc).string[s.len()] = 0;
        (*vc).value = c.value;
        (*vc).integer = c.integer;
    }

    // ------------------------------------------------------------ helpers

    unsafe fn strncpyz(dest: *mut u8, src: &[u8], size: i32) {
        if size < 1 {
            return;
        }
        let n = src.len().min(size as usize - 1);
        std::ptr::copy_nonoverlapping(src.as_ptr(), dest, n);
        *dest.add(n) = 0;
    }

    /// A pointer argument: null or not (the Rust module's state is one
    /// object, CgState, where the C has a global per variable, so the
    /// object a pointer points into does not compare)
    fn obj(&self, a: isize) -> A {
        if a == 0 {
            return A::Null;
        }
        A::Ptr("ptr".into())
    }

    unsafe fn v3(&self, a: isize) -> A {
        if a == 0 {
            return A::Null;
        }
        let p = a as *const u32;
        A::V3([*p, *p.add(1), *p.add(2)])
    }

    unsafe fn floats(&self, a: isize, n: usize) -> A {
        if a == 0 {
            return A::Null;
        }
        A::Fs(std::slice::from_raw_parts(a as *const u32, n).to_vec())
    }

    unsafe fn bytes(&self, a: isize, n: usize, what: &'static str) -> A {
        if a == 0 {
            return A::Null;
        }
        A::Bytes(what, std::slice::from_raw_parts(a as *const u8, n).to_vec())
    }

    /// A Com_Error in the engine (ERR_DROP): the call is abandoned.
    pub unsafe fn error(&mut self, msg: String) -> ! {
        self.events.push(Ev::Engine(format!("Com_Error: {msg}")));
        if self.ended.is_none() {
            self.ended = Some(msg);
        }
        q3ref_cgame::q3rc_abort();
    }

    unsafe fn enter(&mut self) {
        setstate(self.rand_state.as_mut_ptr() as *mut c_char);
    }

    unsafe fn leave(&mut self) {
        rand_idle();
    }

    /// vmMain(cmd, args): records the call, its syscalls and its end.
    pub unsafe fn vm_call(&mut self, cmd: i32, args: &[i32]) -> CallEnd {
        let mut a = [0 as c_int; 13];
        a[0] = cmd;
        for (i, &x) in args.iter().enumerate() {
            a[i + 1] = x;
        }
        self.events.push(Ev::Call(cmd, args.to_vec()));
        self.counts.module_calls += 1;
        let prev = CURRENT;
        CURRENT = self as *mut Host;
        if self.depth == 0 {
            self.enter();
        }
        self.depth += 1;
        let end = self.part.call(&a);
        self.depth -= 1;
        if self.depth == 0 {
            self.leave();
        }
        CURRENT = prev;
        match end {
            CallEnd::Returned(r) => self.events.push(Ev::Ret(r as i64)),
            CallEnd::Aborted => self.events.push(Ev::Aborted),
        }
        let out = drain_shim_output();
        if !out.is_empty() {
            self.events.push(Ev::Engine(format!("engine printed: {}", String::from_utf8_lossy(&out))));
        }
        end
    }

    // ------------------------------------------------------------ syscalls

    pub unsafe fn syscall(&mut self, args: *mut isize) -> isize {
        let a = |i: usize| *args.add(i);
        let ai = |i: usize| *args.add(i) as i32;
        let af = |i: usize| (*args.add(i) as u32, f32::from_bits(*args.add(i) as u32));
        let num = ai(0);
        let mut r: Vec<A> = Vec::new();
        let mut ret: isize = 0;
        self.counts.syscalls += 1;
        // the record goes in before the call is answered, so that nested
        // calls (UPDATESCREEN) and errors come after it
        let at = self.events.len();
        self.events.push(Ev::Sys(Rec { num, args: Vec::new(), ret: 0 }));
        match num {
            0 => {
                // CG_PRINT
                let s = read_cstr(a(1) as *const u8);
                self.console.extend_from_slice(&s);
                r.push(A::S(s));
            }
            1 => {
                // CG_ERROR
                let s = read_cstr(a(1) as *const u8);
                r.push(A::S(s.clone()));
                self.set_rec(at, r, 0);
                self.error(String::from_utf8_lossy(&s).into_owned());
            }
            2 => {
                self.millis += 1;
                ret = self.millis as isize;
            }
            3 => {
                // CG_CVAR_REGISTER
                let vc = a(1) as *mut g::vmCvar_t;
                let name = read_cstr(a(2) as *const u8);
                let def = read_cstr(a(3) as *const u8);
                r.extend([self.obj(a(1)), A::S(name.clone()), A::S(def.clone()), A::I(ai(4))]);
                let i = self.cvar_get(&name, &def, ai(4));
                if !vc.is_null() {
                    (*vc).handle = i as c_int;
                    (*vc).modificationCount = -1;
                    self.cvar_update(vc);
                }
            }
            4 => {
                r.push(self.obj(a(1)));
                self.cvar_update(a(1) as *mut g::vmCvar_t);
            }
            5 => {
                let n = read_cstr(a(1) as *const u8);
                let v = read_cstr(a(2) as *const u8);
                r.extend([A::S(n.clone()), A::S(v.clone())]);
                self.cvar_set(&n, &v);
            }
            6 => {
                let n = read_cstr(a(1) as *const u8);
                r.extend([A::S(n.clone()), self.obj(a(2)), A::I(ai(3))]);
                let v = self.cvar_string(&n);
                Self::strncpyz(a(2) as *mut u8, &v, ai(3));
            }
            7 => ret = self.argv.len() as isize,
            8 => {
                r.extend([A::I(ai(1)), self.obj(a(2)), A::I(ai(3))]);
                let v = self.argv.get(ai(1) as usize).cloned().unwrap_or_default();
                Self::strncpyz(a(2) as *mut u8, &v, ai(3));
            }
            9 => {
                r.extend([self.obj(a(1)), A::I(ai(2))]);
                let v = self.args_from(1);
                Self::strncpyz(a(1) as *mut u8, &v, ai(2));
            }
            10 => {
                // CG_FS_FOPENFILE
                let path = read_cstr(a(1) as *const u8);
                r.extend([A::S(path.clone()), if a(2) == 0 { A::Null } else { A::Ptr("".into()) }, A::I(ai(3))]);
                let mut h: c_int = 0;
                let p = cstr(&path);
                let fp: *mut c_int = if a(2) == 0 { null_mut() } else { &mut h };
                let l = qcommon::files::FS_FOpenFileByMode(p.as_ptr() as *const c_char, fp, ai(3) as qcommon::sys::fsMode_t);
                if a(2) != 0 {
                    let local = if h != 0 {
                        self.fs_handles.push(h);
                        self.fs_handles.len() as c_int
                    } else {
                        0
                    };
                    *(a(2) as *mut c_int) = local;
                }
                ret = l as isize;
            }
            11 => {
                r.extend([A::I(ai(2)), A::I(ai(3))]);
                let h = self.fs_handle(ai(3));
                qcommon::files::FS_Read2(a(1) as *mut c_void, ai(2), h);
            }
            12 => {
                r.extend([self.bytes(a(1), ai(2).max(0) as usize, "data"), A::I(ai(3))]);
                let h = self.fs_handle(ai(3));
                qcommon::files::FS_Write(a(1) as *const c_void, ai(2), h);
            }
            13 => {
                r.push(A::I(ai(1)));
                let h = self.fs_handle(ai(1));
                qcommon::files::FS_FCloseFile(h);
            }
            89 => {
                r.extend([A::I(ai(1)), A::I(ai(2)), A::I(ai(3))]);
                let h = self.fs_handle(ai(1));
                ret = qcommon::files::FS_Seek(h, ai(2) as std::ffi::c_long, ai(3)) as isize;
            }
            14 | 16 | 15 | 72 => {
                // SENDCONSOLECOMMAND, SENDCLIENTCOMMAND, ADDCOMMAND, REMOVECOMMAND
                let s = read_cstr(a(1) as *const u8);
                r.push(A::S(s.clone()));
                if num == 15 && !self.commands.contains(&s) {
                    self.commands.push(s);
                } else if num == 72 {
                    self.commands.retain(|c| c != &s);
                }
            }
            17 => {
                // CG_UPDATESCREEN: SCR_UpdateScreen draws the loading screen
                // through the cgame (CL_CGameRendering) while it loads
                if self.loading && self.depth == 1 {
                    self.set_rec(at, r, 0);
                    let t = self.server_time;
                    self.vm_call(CG_DRAW_ACTIVE_FRAME, &[t, 0, self.demoplaying as i32]);
                    return 0;
                }
            }
            18 => {
                let n = read_cstr(a(1) as *const u8);
                r.push(A::S(n.clone()));
                let want = [b"maps/".as_slice(), &self.w().mapname, b".bsp"].concat();
                if lower(&n) != lower(&want) {
                    self.events.push(Ev::Engine(format!(
                        "CM_LoadMap of {} (the case's map is {})",
                        String::from_utf8_lossy(&n),
                        String::from_utf8_lossy(&want)
                    )));
                }
            }
            19 => ret = cml::CM_NumInlineModels() as isize,
            20 => {
                r.push(A::I(ai(1)));
                if ai(1) < 0 || ai(1) >= cml::CM_NumInlineModels() {
                    self.set_rec(at, r, 0);
                    self.error(format!("CM_InlineModel: bad number {}", ai(1)));
                }
                ret = cml::CM_InlineModel(ai(1)) as isize;
            }
            22 | 82 => {
                r.extend([self.v3(a(1)), self.v3(a(2))]);
                ret = cml::CM_TempBoxModel(a(1) as *const f32, a(2) as *const f32, (num == 82) as c_int) as isize;
            }
            23 => {
                r.extend([self.v3(a(1)), A::I(ai(2))]);
                ret = cmt::CM_PointContents(a(1) as *const f32, ai(2)) as isize;
            }
            24 => {
                r.extend([self.v3(a(1)), A::I(ai(2)), self.v3(a(3)), self.v3(a(4))]);
                ret = cmt::CM_TransformedPointContents(a(1) as *const f32, ai(2), a(3) as *const f32, a(4) as *const f32)
                    as isize;
            }
            25 | 83 => {
                r.extend([self.v3(a(2)), self.v3(a(3)), self.v3(a(4)), self.v3(a(5)), A::I(ai(6)), A::I(ai(7))]);
                self.counts.traces += 1;
                let mut t: qcommon::sys::trace_t = std::mem::zeroed();
                cmtr::CM_BoxTrace(
                    &mut t,
                    a(2) as *const f32,
                    a(3) as *const f32,
                    a(4) as *mut f32,
                    a(5) as *mut f32,
                    ai(6),
                    ai(7),
                    (num == 83) as c_int,
                );
                *(a(1) as *mut qcommon::sys::trace_t) = t;
            }
            26 | 84 => {
                r.extend([
                    self.v3(a(2)),
                    self.v3(a(3)),
                    self.v3(a(4)),
                    self.v3(a(5)),
                    A::I(ai(6)),
                    A::I(ai(7)),
                    self.v3(a(8)),
                    self.v3(a(9)),
                ]);
                self.counts.traces += 1;
                let mut t: qcommon::sys::trace_t = std::mem::zeroed();
                cmtr::CM_TransformedBoxTrace(
                    &mut t,
                    a(2) as *const f32,
                    a(3) as *const f32,
                    a(4) as *mut f32,
                    a(5) as *mut f32,
                    ai(6),
                    ai(7),
                    a(8) as *const f32,
                    a(9) as *const f32,
                    (num == 84) as c_int,
                );
                *(a(1) as *mut qcommon::sys::trace_t) = t;
            }
            27 => {
                // CG_CM_MARKFRAGMENTS (the renderer's R_MarkFragments): here
                // the projected polygon itself, as one fragment
                let np = ai(1).max(0) as usize;
                r.extend([A::I(ai(1)), self.floats(a(2), np * 3), self.v3(a(3)), A::I(ai(4)), A::I(ai(6))]);
                let max_points = ai(4).max(0) as usize;
                let n = np.min(max_points);
                if n >= 3 && ai(6) > 0 {
                    std::ptr::copy_nonoverlapping(a(2) as *const f32, a(5) as *mut f32, n * 3);
                    let frag = a(7) as *mut g::markFragment_t;
                    (*frag).firstPoint = 0;
                    (*frag).numPoints = n as c_int;
                    ret = 1;
                }
            }
            28 => {
                r.extend([self.v3(a(1)), A::I(ai(2)), A::I(ai(3)), A::I(ai(4))]);
                self.counts.sounds += 1;
            }
            29 => r.extend([A::I(ai(1)), A::I(ai(2))]),
            30 | 81 => r.push(A::I(ai(1))),
            31 | 80 => r.extend([A::I(ai(1)), self.v3(a(2)), self.v3(a(3)), A::I(ai(4))]),
            32 => r.extend([A::I(ai(1)), self.v3(a(2))]),
            33 => r.extend([A::I(ai(1)), self.v3(a(2)), self.floats(a(3), 9), A::I(ai(4))]),
            34 => {
                let n = read_cstr(a(1) as *const u8);
                r.extend([A::S(n.clone()), A::I(ai(2))]);
                if n.is_empty() {
                    self.events[at] = Ev::Sys(Rec { num, args: r, ret: 0 });
                    self.error("S_FindName: empty name".into());
                }
                let w = self.world;
                ret = self.sounds.get(lower(&n), &n, || n.len() < 64 && (*w).file_exists(&n)) as isize;
            }
            35 => r.extend([A::S(read_cstr(a(1) as *const u8)), A::S(read_cstr(a(2) as *const u8))]),
            36 => {
                // CG_R_LOADWORLDMAP: the brush models are models "*0".."*n-1"
                let n = read_cstr(a(1) as *const u8);
                r.push(A::S(n));
                for i in 0..self.w().num_inline {
                    let name = format!("*{i}").into_bytes();
                    self.models.get(name.clone(), &name, || true);
                }
            }
            37 => {
                let n = read_cstr(a(1) as *const u8);
                r.push(A::S(n.clone()));
                ret = if n.is_empty() || n.len() >= 64 {
                    0
                } else {
                    let w = self.world;
                    self.models.get(lower(&n), &n, || (*w).file_exists(&n)) as isize
                };
            }
            38 => {
                let n = read_cstr(a(1) as *const u8);
                r.push(A::S(n.clone()));
                ret = if n.is_empty() || n.len() >= 64 {
                    0
                } else {
                    let w = self.world;
                    let skin = n.ends_with(b".skin");
                    self.skins.get(lower(&n), &n, || !skin || (*w).file_exists(&n)) as isize
                };
            }
            39 | 57 => {
                let n = read_cstr(a(1) as *const u8);
                r.push(A::S(n.clone()));
                ret = self.register_shader(&n) as isize;
            }
            40 => {}
            41 => {
                r.push(self.bytes(a(1), std::mem::size_of::<g::refEntity_t>(), "refEntity_t"));
                self.counts.refents += 1;
            }
            42 => {
                r.extend([
                    A::I(ai(1)),
                    A::I(ai(2)),
                    self.bytes(a(3), ai(2).max(0) as usize * std::mem::size_of::<g::polyVert_t>(), "polyVert_t"),
                ]);
                self.counts.polys += 1;
            }
            87 => {
                let n = ai(2).max(0) as usize * ai(4).max(0) as usize;
                r.extend([
                    A::I(ai(1)),
                    A::I(ai(2)),
                    self.bytes(a(3), n * std::mem::size_of::<g::polyVert_t>(), "polyVert_t"),
                    A::I(ai(4)),
                ]);
                self.counts.polys += 1;
            }
            43 | 85 => r.extend([self.v3(a(1)), A::F(af(2).0), A::F(af(3).0), A::F(af(4).0), A::F(af(5).0)]),
            44 => r.push(self.bytes(a(1), std::mem::size_of::<g::refdef_t>(), "refdef_t")),
            45 => r.push(self.floats(a(1), 4)),
            46 => {
                for i in 1..=8 {
                    r.push(A::F(af(i).0));
                }
                r.push(A::I(ai(9)));
                self.counts.pics += 1;
            }
            47 => {
                r.push(A::I(ai(1)));
                let (mins, maxs) = self.model_bounds(ai(1));
                for i in 0..3 {
                    *(a(2) as *mut f32).add(i) = mins[i];
                    *(a(3) as *mut f32).add(i) = maxs[i];
                }
            }
            48 => {
                let tag = read_cstr(a(6) as *const u8);
                r.extend([A::I(ai(2)), A::I(ai(3)), A::I(ai(4)), A::F(af(5).0), A::S(tag.clone())]);
                let (ok, o) = self.lerp_tag(ai(2), ai(3), ai(4), af(5).1, &tag);
                *(a(1) as *mut g::orientation_t) = o;
                ret = ok as isize;
            }
            49 => *(a(1) as *mut g::glconfig_t) = self.glconfig,
            50 => self.write_gamestate(a(1) as *mut g::gameState_t),
            51 => {
                *(a(1) as *mut c_int) = self.snap_num;
                *(a(2) as *mut c_int) = self.snap_time;
            }
            52 => {
                r.push(A::I(ai(1)));
                ret = self.get_snapshot(ai(1), a(2) as *mut g::snapshot_t) as isize;
            }
            53 => {
                r.push(A::I(ai(1)));
                self.set_rec(at, r.clone(), 0);
                ret = self.get_server_command(ai(1)) as isize;
            }
            54 => ret = self.cmd_number as isize,
            55 => {
                r.push(A::I(ai(1)));
                let n = ai(1);
                if n > self.cmd_number {
                    self.set_rec(at, r, 0);
                    self.error(format!("CL_GetUserCmd: {} >= {}", n, self.cmd_number));
                }
                if n <= self.cmd_number - CMD_BACKUP {
                    ret = 0;
                } else {
                    *(a(2) as *mut g::usercmd_s) = self.cmds[(n & (CMD_BACKUP - 1)) as usize];
                    ret = 1;
                }
            }
            56 => {
                r.extend([A::I(ai(1)), A::F(af(2).0)]);
                self.user_cmd_value = ai(1);
                self.sensitivity = af(2).1;
            }
            58 => ret = 8 << 20,
            59 => {
                // CG_R_REGISTERFONT, then (no return in cl_cgame.c) CLEARSCENE
                let n = read_cstr(a(1) as *const u8);
                r.extend([A::S(n.clone()), A::I(ai(2))]);
                self.register_font(ai(2), a(3) as *mut g::fontInfo_t);
            }
            60 => {
                r.push(A::I(ai(1)));
                ret = self.keys_down.contains(&ai(1)) as isize;
            }
            61 => ret = self.catcher as isize,
            62 => {
                r.push(A::I(ai(1)));
                self.catcher = ai(1);
            }
            63 => {
                let b = read_cstr(a(1) as *const u8);
                r.push(A::S(b.clone()));
                ret = match b.as_slice() {
                    b"+attack" => 178,
                    b"+forward" => 119,
                    b"+back" => 115,
                    b"+moveleft" => 97,
                    b"+moveright" => 100,
                    b"+moveup" => 32,
                    b"weapnext" => 184,
                    b"+scores" => 9,
                    _ => -1,
                };
            }
            64 => {
                let s = read_cstr(a(1) as *const u8);
                r.push(A::S(s.clone()));
                let c = cstr(&s);
                ret = q3botlib::l_precomp::PC_AddGlobalDefine(c.as_ptr() as *mut c_char) as isize;
                self.botlib_output();
            }
            65 => {
                let s = read_cstr(a(1) as *const u8);
                r.push(A::S(s.clone()));
                let c = cstr(&s);
                let h = q3botlib::l_precomp::PC_LoadSourceHandle(c.as_ptr() as *const i8);
                self.botlib_output();
                ret = if h == 0 {
                    0
                } else {
                    let slot = match self.pc_handles.iter().position(|&x| x == 0) {
                        Some(i) => {
                            self.pc_handles[i] = h;
                            i
                        }
                        None => {
                            self.pc_handles.push(h);
                            self.pc_handles.len() - 1
                        }
                    };
                    slot as isize + 1
                };
            }
            66 => {
                r.push(A::I(ai(1)));
                let h = self.pc_handle(ai(1));
                ret = q3botlib::l_precomp::PC_FreeSourceHandle(h) as isize;
                if h != 0 {
                    self.pc_handles[ai(1) as usize - 1] = 0;
                }
            }
            67 => {
                r.push(A::I(ai(1)));
                let h = self.pc_handle(ai(1));
                ret = q3botlib::l_precomp::PC_ReadTokenHandle(h, a(2) as *mut _) as isize;
                self.botlib_output();
            }
            68 => {
                r.push(A::I(ai(1)));
                let h = self.pc_handle(ai(1));
                ret = q3botlib::l_precomp::PC_SourceFileAndLine(h, a(2) as *mut c_char, a(3) as *mut c_int) as isize;
            }
            69 => {}
            70 => {
                let q = a(1) as *mut g::qtime_s;
                if !q.is_null() {
                    (*q).tm_sec = 12;
                    (*q).tm_min = 34;
                    (*q).tm_hour = 5;
                    (*q).tm_mday = 8;
                    (*q).tm_mon = 11;
                    (*q).tm_year = 126;
                    (*q).tm_wday = 2;
                    (*q).tm_yday = 341;
                    (*q).tm_isdst = 0;
                }
                ret = 1796707200;
            }
            71 => {
                r.push(self.v3(a(1)));
                let v = a(1) as *mut f32;
                for i in 0..3 {
                    *v.add(i) = lrintf(*v.add(i)) as f32;
                }
            }
            73 => {
                // CG_R_LIGHTFORPOINT: a fixed function of the point
                r.push(self.v3(a(1)));
                let p = std::slice::from_raw_parts(a(1) as *const f32, 3);
                let h = ((p[0] as i32).wrapping_mul(31) ^ (p[1] as i32).wrapping_mul(17) ^ (p[2] as i32)) & 63;
                for i in 0..3 {
                    *(a(2) as *mut f32).add(i) = 32.0 + h as f32 + i as f32 * 8.0;
                    *(a(3) as *mut f32).add(i) = 96.0 + h as f32 * 2.0 - i as f32 * 4.0;
                }
                let d = [0.57735026f32, 0.57735026, 0.57735026];
                for i in 0..3 {
                    *(a(4) as *mut f32).add(i) = d[i];
                }
                ret = 1;
            }
            74 => {
                let n = read_cstr(a(1) as *const u8);
                r.extend([A::S(n), A::I(ai(2)), A::I(ai(3)), A::I(ai(4)), A::I(ai(5)), A::I(ai(6))]);
                ret = self.cin as isize;
                self.cin += 1;
            }
            75 | 76 => {
                r.push(A::I(ai(1)));
                ret = 2; // FMV_EOF
            }
            77 => r.push(A::I(ai(1))),
            78 => r.extend([A::I(ai(1)), A::I(ai(2)), A::I(ai(3)), A::I(ai(4)), A::I(ai(5))]),
            79 => r.extend([
                A::S(read_cstr(a(1) as *const u8)),
                A::S(read_cstr(a(2) as *const u8)),
                A::S(read_cstr(a(3) as *const u8)),
            ]),
            86 => {
                // CG_GET_ENTITY_TOKEN (R_GetEntityToken)
                r.push(A::I(ai(2)));
                let mut p = self.entity_buf.as_mut_ptr().add(self.entity_pos) as *mut c_char;
                let s = read_cstr(COM_Parse(&mut p) as *const u8);
                Self::strncpyz(a(1) as *mut u8, &s, ai(2));
                if p.is_null() || s.is_empty() {
                    self.entity_pos = 0;
                    ret = 0;
                } else {
                    self.entity_pos = p as usize - self.entity_buf.as_ptr() as usize;
                    ret = 1;
                }
            }
            88 => {
                r.extend([self.v3(a(1)), self.v3(a(2))]);
                ret = self.in_pvs(a(1) as *const f32, a(2) as *const f32) as isize;
            }
            109 => r.extend([A::S(read_cstr(a(1) as *const u8)), A::I(ai(2))]),
            110 => r.extend([A::S(read_cstr(a(1) as *const u8)), A::F(af(2).0)]),
            _ => {
                self.set_rec(at, r, 0);
                self.error(format!("Bad cgame system trap: {num}"));
            }
        }
        self.set_rec(at, r, ret as i64);
        ret
    }

    fn set_rec(&mut self, at: usize, args: Vec<A>, ret: i64) {
        if let Ev::Sys(rec) = &mut self.events[at] {
            rec.args = args;
            rec.ret = ret;
        }
    }

    fn botlib_output(&mut self) {
        let o = drain_botlib_output();
        if !o.is_empty() {
            self.events.push(Ev::Engine(format!("botlib printed: {}", String::from_utf8_lossy(&o))));
        }
    }

    fn pc_handle(&self, local: i32) -> c_int {
        if local < 1 {
            return 0;
        }
        self.pc_handles.get(local as usize - 1).copied().unwrap_or(0)
    }

    fn fs_handle(&self, local: i32) -> c_int {
        if local < 1 {
            return 0;
        }
        self.fs_handles.get(local as usize - 1).copied().unwrap_or(0)
    }

    /// Cmd_ArgsFrom
    fn args_from(&self, n: usize) -> Vec<u8> {
        let mut out = Vec::new();
        for (i, a) in self.argv.iter().enumerate().skip(n) {
            out.extend_from_slice(a);
            if i + 1 < self.argv.len() {
                out.push(b' ');
            }
        }
        out
    }

    unsafe fn register_shader(&mut self, n: &[u8]) -> i32 {
        if n.len() >= 64 || n.is_empty() {
            return 0;
        }
        let w = self.world;
        let key = lower(&World::strip_ext(n));
        self.shaders.get(key, n, || (*w).shader_exists(n))
    }

    unsafe fn register_font(&mut self, point_size: i32, font: *mut g::fontInfo_t) {
        let size = if point_size <= 0 { 12 } else { point_size };
        let name = format!("fonts/fontImage_{size}.dat").into_bytes();
        if let Some(f) = self.fonts.get(&lower(&name)) {
            std::ptr::copy_nonoverlapping(f.as_ptr(), font as *mut u8, f.len());
            return;
        }
        let sz = std::mem::size_of::<g::fontInfo_t>();
        let data = match self.w().read_file(&name) {
            Some(d) if d.len() == sz => d,
            _ => {
                self.events.push(Ev::Engine("RE_RegisterFont: FreeType code not available".into()));
                return;
            }
        };
        std::ptr::copy_nonoverlapping(data.as_ptr(), font as *mut u8, sz);
        let f = &mut *font;
        f.name = [0; 64];
        for (i, &c) in name.iter().enumerate().take(63) {
            f.name[i] = c as c_char;
        }
        for i in 0..255 {
            let sn = read_cstr(f.glyphs[i].shaderName.as_ptr() as *const u8);
            f.glyphs[i].glyph = self.register_shader(&sn);
        }
        let copy = std::slice::from_raw_parts(font as *const u8, sz).to_vec();
        self.fonts.insert(lower(&name), copy);
    }

    unsafe fn model_bounds(&mut self, h: i32) -> ([f32; 3], [f32; 3]) {
        let Some(name) = self.models.name(h).map(|n| n.to_vec()) else { return ([0.0; 3], [0.0; 3]) };
        if name.first() == Some(&b'*') {
            let mut mins = [0f32; 3];
            let mut maxs = [0f32; 3];
            let n = std::str::from_utf8(&name[1..]).ok().and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
            if n >= 0 && n < cml::CM_NumInlineModels() {
                cml::CM_ModelBounds(cml::CM_InlineModel(n), mins.as_mut_ptr(), maxs.as_mut_ptr());
            }
            return (mins, maxs);
        }
        match self.w().md3(&name) {
            Some(m) if !m.bounds.is_empty() => m.bounds[0],
            _ => ([0.0; 3], [0.0; 3]),
        }
    }

    unsafe fn lerp_tag(&mut self, h: i32, start: i32, end: i32, frac: f32, tag: &[u8]) -> (bool, g::orientation_t) {
        let mut o: g::orientation_t = std::mem::zeroed();
        o.axis[0][0] = 1.0;
        o.axis[1][1] = 1.0;
        o.axis[2][2] = 1.0;
        let Some(name) = self.models.name(h).map(|n| n.to_vec()) else { return (false, o) };
        let Some(m) = self.w().md3(&name) else { return (false, o) };
        let Some(ti) = m.tag_names.iter().position(|t| t == tag) else { return (false, o) };
        let nf = m.tags.len() as i32;
        if nf == 0 {
            return (false, o);
        }
        let fr = |f: i32| if f >= nf { nf - 1 } else if f < 0 { 0 } else { f };
        let (s, e) = (&m.tags[fr(start) as usize][ti], &m.tags[fr(end) as usize][ti]);
        let front = frac;
        let back = 1.0f32 - frac;
        for i in 0..3 {
            o.origin[i] = s.0[i] * back + e.0[i] * front;
            for j in 0..3 {
                o.axis[i][j] = s.1[i][j] * back + e.1[i][j] * front;
            }
            let l = (o.axis[i][0] * o.axis[i][0] + o.axis[i][1] * o.axis[i][1] + o.axis[i][2] * o.axis[i][2]).sqrt();
            if l != 0.0 {
                for j in 0..3 {
                    o.axis[i][j] /= l;
                }
            }
        }
        (true, o)
    }

    unsafe fn in_pvs(&self, p1: *const f32, p2: *const f32) -> bool {
        let c1 = cml::CM_LeafCluster(cmt::CM_PointLeafnum(p1));
        let vis = cmt::CM_ClusterPVS(c1);
        let c2 = cml::CM_LeafCluster(cmt::CM_PointLeafnum(p2));
        if vis.is_null() || c2 < 0 {
            return true;
        }
        *vis.add((c2 >> 3) as usize) & (1 << (c2 & 7)) != 0
    }

    // ------------------------------------------------------- client state

    /// The gameState_t of the configstrings (as CL_ParseGamestate and
    /// CL_ConfigstringModified build it).
    unsafe fn write_gamestate(&mut self, gs: *mut g::gameState_t) {
        std::ptr::write_bytes(gs as *mut u8, 0, std::mem::size_of::<g::gameState_t>());
        let mut count = 1usize;
        for i in 0..MAX_CONFIGSTRINGS {
            let s = &self.cs[i];
            if s.is_empty() {
                continue;
            }
            if s.len() + 1 + count > MAX_GAMESTATE_CHARS {
                self.error("MAX_GAMESTATE_CHARS exceeded".into());
            }
            (*gs).stringOffsets[i] = count as c_int;
            for (k, &c) in s.iter().enumerate() {
                (*gs).stringData[count + k] = c as c_char;
            }
            count += s.len() + 1;
        }
        (*gs).dataCount = count as c_int;
    }

    unsafe fn get_snapshot(&mut self, n: i32, out: *mut g::snapshot_t) -> bool {
        if n > self.snap_num {
            self.error("CL_GetSnapshot: snapshotNumber > cl.snapshot.messageNum".into());
        }
        if self.snap_num - n >= PACKET_BACKUP {
            return false;
        }
        let Some(s) = self.snaps.get(&n) else { return false };
        let o = &mut *out;
        o.snapFlags = s.snap_flags;
        o.serverCommandSequence = s.command_seq;
        o.ping = self.ping;
        o.serverTime = s.server_time;
        for i in 0..32 {
            o.areamask[i] = s.areamask[i];
        }
        o.ps = s.ps;
        let count = s.ents.len().min(MAX_ENTITIES_IN_SNAPSHOT);
        o.numEntities = count as c_int;
        for i in 0..count {
            o.entities[i] = s.ents[i];
        }
        self.counts.snapshots += 1;
        true
    }

    /// CL_GetServerCommand
    unsafe fn get_server_command(&mut self, n: i32) -> bool {
        if n <= self.command_seq - MAX_RELIABLE_COMMANDS {
            if self.demoplaying {
                return false;
            }
            self.error("CL_GetServerCommand: a reliable command was cycled out".into());
        }
        if n > self.command_seq {
            self.error("CL_GetServerCommand: requested a command not received".into());
        }
        self.counts.server_cmds += 1;
        let mut s = self.server_commands.get(&n).cloned().unwrap_or_default();
        self.last_executed = n;
        loop {
            self.argv = tokenize(&s);
            let cmd = self.argv.first().cloned().unwrap_or_default();
            match cmd.as_slice() {
                b"disconnect" => {
                    let msg = if self.argv.len() >= 2 {
                        format!("Server Disconnected - {}", String::from_utf8_lossy(&self.argv[1]))
                    } else {
                        "Server disconnected\n".into()
                    };
                    self.error(msg);
                }
                b"bcs0" => {
                    let a1 = self.argv.get(1).cloned().unwrap_or_default();
                    let a2 = self.argv.get(2).cloned().unwrap_or_default();
                    self.big_cs = [b"cs ".as_slice(), &a1, b" \"", &a2].concat();
                    self.big_cs.truncate(8191);
                    return false;
                }
                b"bcs1" | b"bcs2" => {
                    let a2 = self.argv.get(2).cloned().unwrap_or_default();
                    let extra = if cmd == b"bcs2" { 1 } else { 0 };
                    if self.big_cs.len() + a2.len() + extra >= 8192 {
                        self.error("bcs exceeded BIG_INFO_STRING".into());
                    }
                    self.big_cs.extend_from_slice(&a2);
                    if cmd == b"bcs1" {
                        return false;
                    }
                    self.big_cs.push(b'"');
                    s = self.big_cs.clone();
                    continue;
                }
                b"cs" => {
                    self.configstring_modified(&s);
                    self.argv = tokenize(&s);
                    return true;
                }
                b"map_restart" => {
                    for c in self.cmds.iter_mut() {
                        *c = std::mem::zeroed();
                    }
                    return true;
                }
                b"clientLevelShot" => return false,
                _ => return true,
            }
        }
    }

    /// CL_ConfigstringModified, on the tokens of "cs <num> <string>"
    unsafe fn configstring_modified(&mut self, text: &[u8]) {
        let argv = tokenize(text);
        let a1 = cstr(argv.get(1).map(|v| v.as_slice()).unwrap_or(b""));
        let index = atoi(a1.as_ptr() as *const c_char);
        if index < 0 || index as usize >= MAX_CONFIGSTRINGS {
            self.error("configstring > MAX_CONFIGSTRINGS".into());
        }
        let mut s = Vec::new();
        for (i, a) in argv.iter().enumerate().skip(2) {
            s.extend_from_slice(a);
            if i + 1 < argv.len() {
                s.push(b' ');
            }
        }
        if self.cs[index as usize] == s {
            return;
        }
        let total: usize = 1 + self.cs.iter().enumerate().map(|(i, c)| if i == index as usize { s.len() } else { c.len() } + 1).sum::<usize>();
        if total > MAX_GAMESTATE_CHARS + MAX_CONFIGSTRINGS {
            self.error("MAX_GAMESTATE_CHARS exceeded".into());
        }
        self.cs[index as usize] = s;
    }

    // ----------------------------------------------------- driver actions

    /// A fresh load of the module (VM_Create) and CG_INIT, as CL_InitCGame.
    pub unsafe fn init(&mut self, cs: &[Vec<u8>], message_seq: i32, client_num: i32) -> CallEnd {
        self.part.fresh();
        self.cs = cs.to_vec();
        self.commands.clear();
        self.catcher &= !KEYCATCH_CGAME;
        self.loading = true;
        let lc = self.last_executed;
        let r = self.vm_call(CG_INIT, &[message_seq, lc, client_num]);
        self.loading = false;
        r
    }

    pub unsafe fn shutdown(&mut self) -> CallEnd {
        self.catcher &= !KEYCATCH_CGAME;
        self.vm_call(CG_SHUTDOWN, &[])
    }

    pub fn add_server_command(&mut self, seq: i32, text: &[u8]) {
        self.server_commands.insert(seq, text.to_vec());
        self.server_commands.retain(|&k, _| seq - k < MAX_RELIABLE_COMMANDS);
        self.command_seq = seq;
    }

    pub fn add_snapshot(&mut self, s: demo::Snap, ping: i32) {
        let n = s.message_num;
        self.snap_num = n;
        self.snap_time = s.server_time;
        self.ping = ping;
        self.snaps.insert(n, s);
        self.snaps.retain(|&k, _| n - k < PACKET_BACKUP);
    }

    pub fn add_usercmd(&mut self, mut c: g::usercmd_s) {
        self.cmd_number += 1;
        c.weapon = self.user_cmd_value as u8;
        self.cmds[(self.cmd_number & (CMD_BACKUP - 1)) as usize] = c;
    }

    pub unsafe fn draw_frame(&mut self, server_time: i32, stereo: i32, demoplaying: bool) -> CallEnd {
        self.server_time = server_time;
        self.demoplaying = demoplaying;
        self.vm_call(CG_DRAW_ACTIVE_FRAME, &[server_time, stereo, demoplaying as i32])
    }

    pub unsafe fn console_command(&mut self, text: &[u8]) -> CallEnd {
        self.argv = tokenize(text);
        self.vm_call(CG_CONSOLE_COMMAND, &[])
    }
}

/// The syscall entry point the modules' dllEntry gets, through q3rc_syscall.
pub unsafe extern "C" fn handler(args: *mut isize) -> isize {
    let h = CURRENT;
    assert!(!h.is_null(), "a syscall outside a module call");
    (*h).syscall(args)
}

/// A crash inside a module call: abandon the call (recorded as the end of
/// the module), or let the process die if no call is running.
pub unsafe extern "C" fn crash_handler(sig: c_int, pc: usize) -> c_int {
    let h = CURRENT;
    if h.is_null() || (*h).depth == 0 {
        return 0;
    }
    let f = (*h).part.func_containing(pc).unwrap_or("?").to_string();
    let msg = format!("signal {sig} in {f}");
    (*h).events.push(Ev::Engine(format!("crash: {msg}")));
    if (*h).ended.is_none() {
        (*h).ended = Some(msg);
    }
    1
}
