//! The original C renderer front end (upstream/code/renderer with this
//! branch's patches, upstream-patches/renderer), every name it defines and
//! the qgl*/GLimp_* names it calls prefixed `ref_` (src/rename.h), for the
//! q3renderer comparison tests. Not linked into the game.
//!
//! Also the test side of the renderer's interfaces (src/support.c), shared
//! by the C and the Rust port in one test binary:
//! - a recording qgl: `qgl*` (the Rust side's) and `ref_qgl*` (the C's)
//!   point at recorders that log each call to the current side's log
//!   (`rec_side`: [`SIDE_RUST`] or [`SIDE_C`]), floats as hex bits and
//!   pointed-to data as hashes;
//! - `GLimp_*` / `ref_GLimp_*`, filling glConfig from [`test_gl_cfg`];
//! - `test_import`, the refimport_t both get; its file system is the pak
//!   files ([`pak`]);
//! - Com_Printf, Com_Error, Com_Memcpy, Com_Memset, CM_ClusterPVS,
//!   Sys_LowPhysicalMemory;
//! - and the JPEG library (jpeg-6, unprefixed).
//!
//! Struct pointers are `*mut c_void` here; q3renderer::types has the
//! layouts (checked against [`test_layout`]).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(non_snake_case, non_upper_case_globals, clippy::missing_safety_doc)]

// q_shared.c and q_math.c, which the C renderer calls
extern crate q3shared;

pub mod pak;

use std::ffi::{c_char, c_int, c_void};

pub const SIDE_RUST: c_int = 0;
pub const SIDE_C: c_int = 1;

/// support.c's test_glconfig_t: what GLimp_Init reports
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TestGlConfig {
    pub width: c_int,
    pub height: c_int,
    pub colorBits: c_int,
    pub depthBits: c_int,
    pub stencilBits: c_int,
    /// what glGetIntegerv(GL_MAX_TEXTURE_SIZE) answers
    pub maxTextureSize: c_int,
    pub maxActiveTextures: c_int,
    /// qglActiveTextureARB, qglClientActiveTextureARB, qglMultiTexCoord2fARB set
    pub multitexture: c_int,
    /// qglLockArraysEXT, qglUnlockArraysEXT set
    pub compiledVertexArrays: c_int,
    pub textureEnvAdd: c_int,
    pub deviceSupportsGamma: c_int,
    pub textureCompression: c_int,
    pub driverType: c_int,
    pub hardwareType: c_int,
    pub stereo: c_int,
    pub fullscreen: c_int,
    pub displayFrequency: c_int,
    pub windowAspect: f32,
    pub renderer: [c_char; 256],
    pub vendor: [c_char; 256],
    pub version: [c_char; 256],
    pub extensions: [c_char; 1024],
}

/// q_shared.h's cvar_t
#[repr(C)]
pub struct Cvar {
    pub name: *mut c_char,
    pub string: *mut c_char,
    pub resetString: *mut c_char,
    pub latchedString: *mut c_char,
    pub flags: c_int,
    pub modified: c_int,
    pub modificationCount: c_int,
    pub value: f32,
    pub integer: c_int,
    pub next: *mut Cvar,
    pub hashNext: *mut Cvar,
}

#[repr(C)]
pub struct Layout {
    pub name: *const c_char,
    pub value: usize,
}

pub type FsRead = unsafe extern "C" fn(name: *const c_char, data: *mut *mut c_void) -> c_int;
pub type FsList = unsafe extern "C" fn(dir: *const c_char, ext: *const c_char, count: *mut c_int) -> *mut c_char;

extern "C" {
    // ---- support.c
    /// whose call it is: SIDE_RUST or SIDE_C
    pub static mut rec_side: c_int;
    /// echo every log line to stderr
    pub static mut test_echo: c_int;
    /// what the next glGetError answers (then GL_NO_ERROR)
    pub static mut test_gl_error: c_int;
    /// when not negative, every depth glReadPixels reads
    pub static mut test_read_depth: f32;
    /// whether GLimp_SpawnRenderThread succeeds (the "thread" then runs
    /// the queued commands at the next GLimp_FrontEndSleep)
    pub static mut test_smp: c_int;
    /// whether FS_FileExists says every file exists
    pub static mut test_file_exists: c_int;
    /// the back end's flag (C side) that its thread is busy
    pub static mut ref_renderThreadActive: c_int;
    /// once, before anything else
    pub fn test_init();
    /// a side back to the start: log, hunk, cvars, commands, GL client
    /// state, counters
    pub fn test_side_reset(side: c_int);
    pub fn test_log(side: c_int, len: *mut usize) -> *const c_char;
    pub fn test_log_clear(side: c_int);
    /// a "# text" line in the current side's log
    pub fn test_log_note(s: *const c_char);
    pub fn test_hash(p: *const c_void, n: usize) -> u64;

    pub static mut test_gl_cfg: TestGlConfig;
    pub fn test_gl_default();
    /// the Rust port's glConfig and glState, for GLimp_Init/Shutdown
    pub fn test_set_rust_gl(config: *mut c_void, state: *mut c_void);

    /// runs fn(arg): 1 if it ended in ri.Error/Com_Error, else 0
    pub fn test_guard(f: unsafe extern "C" fn(*mut c_void), arg: *mut c_void) -> c_int;
    pub static mut test_error_msg: [c_char; 4096];
    pub static mut test_error_level: c_int;

    /// the refimport_t both renderers get
    pub static mut test_import: [u8; 0];
    pub fn test_hunk_clear(side: c_int);
    pub fn test_hunk_used(side: c_int) -> usize;
    /// where a side's hunk starts (null before its first Hunk_Alloc)
    pub fn test_hunk_base(side: c_int) -> *mut u8;
    pub static mut test_hunk_peak: [usize; 2];
    pub static mut test_temp_live: [c_int; 2];
    pub static mut test_malloc_live: [c_int; 2];
    pub static mut test_files_live: [c_int; 2];
    /// sets a cvar on both sides
    pub fn test_cvar_set(name: *const c_char, value: *const c_char);
    pub fn test_cvar(side: c_int, name: *const c_char) -> *mut Cvar;
    /// runs a registered command (argv from the line) on the current side
    /// inside test_guard: -1 if there is none, 1 if it ended in an error
    pub fn test_cmd(line: *const c_char) -> c_int;
    pub fn test_set_fs(read: Option<FsRead>, list: Option<FsList>);

    // ---- layout.c
    pub static test_layout: [Layout; 0];

    // ---- the C renderer (prefixed); the struct pointers are q3renderer's
    // types (refexport_t, refimport_t, glconfig_t, ...)
    pub fn ref_GetRefAPI(apiVersion: c_int, rimp: *mut c_void) -> *mut c_void;
    pub static mut ref_glConfig: [u8; 0];
    pub static mut ref_glState: [u8; 0];
    pub static mut ref_tr: [u8; 0];
    pub static mut ref_backEnd: [u8; 0];
    pub static mut ref_tess: [u8; 0];
    pub fn ref_R_NoiseGet4f(x: f32, y: f32, z: f32, t: f32) -> f32;
    pub fn ref_R_NoiseInit();
    pub fn ref_R_FogFactor(s: f32, t: f32) -> f32;
    pub fn ref_R_InitFogTable();
    pub fn ref_R_TransformModelToClip(
        src: *const f32,
        modelMatrix: *const f32,
        projectionMatrix: *const f32,
        eye: *mut f32,
        dst: *mut f32,
    );
    pub fn ref_R_TransformClipToWindow(clip: *const f32, view: *const c_void, normalized: *mut f32, window: *mut f32);
    pub fn ref_R_GetModeInfo(width: *mut c_int, height: *mut c_int, windowAspect: *mut f32, mode: c_int) -> c_int;
    pub fn ref_R_GammaCorrect(buffer: *mut u8, bufSize: c_int);
    pub fn ref_R_SubdividePatchToGrid(width: c_int, height: c_int, points: *mut c_void) -> *mut c_void;
    pub fn ref_R_FreeSurfaceGridMesh(grid: *mut c_void);
    pub fn ref_R_LightForPoint(point: *mut f32, ambient: *mut f32, directed: *mut f32, dir: *mut f32) -> c_int;
    pub fn ref_R_CullLocalBox(bounds: *mut [f32; 3]) -> c_int;
    pub fn ref_R_CullPointAndRadius(origin: *mut f32, radius: f32) -> c_int;
    pub fn ref_RB_CalcWaveColor(wf: *const c_void, dstColors: *mut u8);
}

/// The current side's log, as text.
pub fn take_log(side: c_int) -> String {
    unsafe {
        let mut n = 0usize;
        let p = test_log(side, &mut n);
        let v = std::slice::from_raw_parts(p as *const u8, n).to_vec();
        test_log_clear(side);
        String::from_utf8_lossy(&v).into_owned()
    }
}

/// The last error message (ri.Error / Com_Error).
pub fn error_message() -> String {
    unsafe { std::ffi::CStr::from_ptr(std::ptr::addr_of!(test_error_msg) as *const c_char) }
        .to_string_lossy()
        .into_owned()
}

/// Runs a closure inside test_guard: true if it ended in an error (the
/// longjmp skips the closure's frames, so it must own nothing that needs
/// dropping).
pub fn guard<F: FnMut()>(mut f: F) -> bool {
    unsafe extern "C" fn tramp<F: FnMut()>(arg: *mut c_void) {
        let f = &mut *(arg as *mut F);
        f();
    }
    unsafe { test_guard(tramp::<F>, &mut f as *mut F as *mut c_void) != 0 }
}

/// layout.c's table, as (name, value).
pub fn layout() -> Vec<(String, usize)> {
    let mut v = Vec::new();
    unsafe {
        let mut p = std::ptr::addr_of!(test_layout) as *const Layout;
        while !(*p).name.is_null() {
            v.push((std::ffi::CStr::from_ptr((*p).name).to_string_lossy().into_owned(), (*p).value));
            p = p.add(1);
        }
    }
    v
}
