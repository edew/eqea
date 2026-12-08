//! The C-against-Rust harness for the renderer tests: both renderers (the
//! port, q3renderer, and the oracle, q3ref-renderer's ref_*) get the same
//! test refimport_t and draw through the same recording qgl; each call is
//! made on side 0 (Rust) then side 1 (C), and the two logs (GL calls,
//! prints, cvar and file accesses) must be equal line for line.
//!
//! Use:
//! ```ignore
//! let _g = common::lock();
//! let Some(r) = common::Renderers::init(&[("r_picmip", "1")], |_| {}) else { return };
//! r.both("register", |re, _| unsafe { re.RegisterShader.unwrap()(c"white".as_ptr()); });
//! let h = r.both_ret("model", |re| unsafe { re.RegisterModel.unwrap()(c"models/...".as_ptr()) });
//! r.shutdown(true);
//! ```
//! Everything is global state (the renderers' and the support code's), so
//! every test holds `lock()`. Tests are skipped (return early) without the
//! pak files.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(dead_code, non_snake_case)]

use std::ffi::{c_char, c_int, c_void, CString};
use std::sync::{Mutex, MutexGuard};

pub use q3ref_renderer as oracle;
pub use q3ref_renderer::{SIDE_C, SIDE_RUST};
pub use q3renderer::types::*;

extern crate q3renderer;

extern "C" {
    // the port's (q3renderer's) symbols
    fn GetRefAPI(apiVersion: c_int, rimp: *mut refimport_t) -> *mut refexport_t;
    static mut glConfig: glconfig_t;
    static mut glState: glstate_t;
}

static LOCK: Mutex<()> = Mutex::new(());

/// Every test holds this: the renderers are global state.
pub fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// A file system a test installs in place of the plain paks (for example
/// the paks with extra files over them), set before [`Renderers::init`].
pub static mut FS_OVERRIDE: Option<(oracle::FsRead, oracle::FsList)> = None;

/// test_init and the pak file system (or [`FS_OVERRIDE`]); false without
/// the paks.
pub fn setup() -> bool {
    unsafe { oracle::test_init() };
    if std::env::var_os("TEST_RENDERER_ECHO").is_some() {
        unsafe { oracle::test_echo = 1 };
    }
    if !oracle::pak::install() {
        return false;
    }
    if let Some((read, list)) = unsafe { FS_OVERRIDE } {
        unsafe { oracle::test_set_fs(Some(read), Some(list)) };
    }
    true
}

pub fn cstr(s: &str) -> CString {
    CString::new(s).unwrap()
}

/// Sets a cvar on both sides.
pub fn cvar_set(name: &str, value: &str) {
    let (n, v) = (cstr(name), cstr(value));
    unsafe { oracle::test_cvar_set(n.as_ptr(), v.as_ptr()) };
}

/// Fails the test at the first line where the two logs differ, with
/// context from both.
pub fn compare_logs(what: &str, rust: &str, c: &str) {
    if rust == c {
        return;
    }
    // RENDERER_DUMP=dir: both whole logs to dir/rust.log and dir/c.log
    if let Some(d) = std::env::var_os("RENDERER_DUMP") {
        let d = std::path::PathBuf::from(d);
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::write(d.join("rust.log"), rust);
        let _ = std::fs::write(d.join("c.log"), c);
    }
    let a: Vec<&str> = rust.lines().collect();
    let b: Vec<&str> = c.lines().collect();
    let n = a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count();
    let ctx = |v: &[&str]| -> String {
        let lo = n.saturating_sub(6);
        let hi = (n + 6).min(v.len());
        (lo..hi)
            .map(|i| format!("{}{:7}: {}", if i == n { ">" } else { " " }, i + 1, v[i]))
            .collect::<Vec<_>>()
            .join("\n")
    };
    panic!(
        "{what}: the logs differ at line {} (Rust {} lines, C {} lines)\n--- Rust:\n{}\n--- C:\n{}",
        n + 1,
        a.len(),
        b.len(),
        ctx(&a),
        ctx(&b)
    );
}

/// Both renderers' export tables, set up by [`Renderers::init`].
pub struct Renderers {
    pub re: [*mut refexport_t; 2],
    /// log lines compared so far (for the test's summary)
    pub lines: std::cell::Cell<usize>,
}

impl Renderers {
    /// Both sides from scratch (logs, hunks, cvars, commands, GL state),
    /// `cvars` set on both, the GL configuration adjusted by `gl` (from
    /// test_gl_default), then GetRefAPI and BeginRegistration (R_Init) on
    /// each; the logs compared. None without the pak files.
    pub fn init(cvars: &[(&str, &str)], gl: impl FnOnce(&mut oracle::TestGlConfig)) -> Option<Renderers> {
        if !setup() {
            return None;
        }
        unsafe {
            oracle::test_side_reset(SIDE_RUST);
            oracle::test_side_reset(SIDE_C);
            oracle::test_gl_default();
            gl(&mut *std::ptr::addr_of_mut!(oracle::test_gl_cfg));
            // a new window: GLimp_Init runs again (glConfig.vidWidth == 0)
            std::ptr::write_bytes(std::ptr::addr_of_mut!(glConfig), 0, 1);
            std::ptr::write_bytes(std::ptr::addr_of_mut!(glState), 0, 1);
            std::ptr::write_bytes(
                std::ptr::addr_of_mut!(oracle::ref_glConfig) as *mut u8,
                0,
                std::mem::size_of::<glconfig_t>(),
            );
            std::ptr::write_bytes(
                std::ptr::addr_of_mut!(oracle::ref_glState) as *mut u8,
                0,
                std::mem::size_of::<glstate_t>(),
            );
            oracle::test_set_rust_gl(
                std::ptr::addr_of_mut!(glConfig) as *mut c_void,
                std::ptr::addr_of_mut!(glState) as *mut c_void,
            );
        }
        for (n, v) in cvars {
            cvar_set(n, v);
        }
        let imp = std::ptr::addr_of_mut!(oracle::test_import) as *mut refimport_t;
        let mut re = [std::ptr::null_mut(); 2];
        let r = Renderers { re, lines: std::cell::Cell::new(0) };
        r.each("GetRefAPI", |s| unsafe {
            re[s as usize] = if s == SIDE_RUST {
                GetRefAPI(REF_API_VERSION, imp)
            } else {
                oracle::ref_GetRefAPI(REF_API_VERSION, imp as *mut c_void) as *mut refexport_t
            };
        });
        assert!(!re[0].is_null() && !re[1].is_null(), "GetRefAPI returned NULL");
        let r = Renderers { re, lines: r.lines };
        let cfg = r.both_ret("BeginRegistration", |re| unsafe {
            let mut c: glconfig_t = std::mem::zeroed();
            re.BeginRegistration.unwrap()(&mut c);
            bytes(&c)
        });
        let _ = cfg;
        Some(r)
    }

    /// The export table of a side.
    pub fn api(&self, side: c_int) -> &refexport_t {
        unsafe { &*self.re[side as usize] }
    }

    /// Runs `f(side)` on side 0 then side 1, each inside test_guard, and
    /// compares the logs and whether each ended in an error. Returns
    /// whether they did (the same for both).
    pub fn each(&self, what: &str, mut f: impl FnMut(c_int)) -> bool {
        let mut err = [false; 2];
        let mut logs = [String::new(), String::new()];
        for s in [SIDE_RUST, SIDE_C] {
            unsafe {
                oracle::rec_side = s;
                oracle::test_log_clear(s);
            }
            err[s as usize] = oracle::guard(|| f(s));
            logs[s as usize] = oracle::take_log(s);
        }
        unsafe { oracle::rec_side = SIDE_RUST };
        // RENDERER_SHOW=text: print the logs of the steps whose name has it
        if std::env::var("RENDERER_SHOW").is_ok_and(|t| what.contains(&t)) {
            eprintln!("== {what} (error {})\n{}", err[0], logs[0]);
        }
        compare_logs(what, &logs[0], &logs[1]);
        self.lines.set(self.lines.get() + logs[0].lines().count());
        assert_eq!(err[0], err[1], "{what}: only one side ended in an error ({})", oracle::error_message());
        err[0]
    }

    /// `each` with the side's export table.
    pub fn both(&self, what: &str, mut f: impl FnMut(&refexport_t, c_int)) -> bool {
        let re = self.re;
        self.each(what, |s| f(unsafe { &*re[s as usize] }, s))
    }

    /// `both` for a call with a result, which must be the same on both
    /// sides; returns it.
    pub fn both_ret<T: PartialEq + std::fmt::Debug + Clone>(&self, what: &str, mut f: impl FnMut(&refexport_t) -> T) -> T {
        let mut out: [Option<T>; 2] = [None, None];
        let err = self.both(what, |re, s| out[s as usize] = Some(f(re)));
        if err {
            panic!("{what}: ended in an error on both sides: {}", oracle::error_message());
        }
        assert_eq!(out[0], out[1], "{what}: the results differ (Rust, C)");
        out[0].clone().unwrap()
    }

    /// Runs a console command the renderers registered (argv from `line`)
    /// on both sides.
    pub fn cmd(&self, line: &str) {
        let l = cstr(line);
        let mut r = [0; 2];
        self.each(line, |s| r[s as usize] = unsafe { oracle::test_cmd(l.as_ptr()) });
        assert_eq!(r[0], r[1], "{line}: the commands differ");
    }

    /// RE_Shutdown on both sides; a new map (destroyWindow false) also
    /// empties the hunks, as the engine's map change does.
    pub fn shutdown(&self, destroy_window: bool) {
        self.both("Shutdown", |re, _| unsafe { re.Shutdown.unwrap()(destroy_window as qboolean) });
        if !destroy_window {
            unsafe {
                oracle::test_hunk_clear(SIDE_RUST);
                oracle::test_hunk_clear(SIDE_C);
            }
        }
    }

    /// BeginRegistration again (after a shutdown(false), as a map change).
    pub fn begin_registration(&self) {
        self.both("BeginRegistration", |re, _| unsafe {
            let mut c: glconfig_t = std::mem::zeroed();
            re.BeginRegistration.unwrap()(&mut c);
        });
    }

    pub fn register_shader(&self, name: &str) -> qhandle_t {
        let n = cstr(name);
        self.both_ret(&format!("RegisterShader {name}"), |re| unsafe { re.RegisterShader.unwrap()(n.as_ptr()) })
    }

    pub fn register_shader_nomip(&self, name: &str) -> qhandle_t {
        let n = cstr(name);
        self.both_ret(&format!("RegisterShaderNoMip {name}"), |re| unsafe {
            re.RegisterShaderNoMip.unwrap()(n.as_ptr())
        })
    }

    pub fn register_model(&self, name: &str) -> qhandle_t {
        let n = cstr(name);
        self.both_ret(&format!("RegisterModel {name}"), |re| unsafe { re.RegisterModel.unwrap()(n.as_ptr()) })
    }

    pub fn register_skin(&self, name: &str) -> qhandle_t {
        let n = cstr(name);
        self.both_ret(&format!("RegisterSkin {name}"), |re| unsafe { re.RegisterSkin.unwrap()(n.as_ptr()) })
    }

    pub fn load_world(&self, name: &str) -> bool {
        let n = cstr(name);
        self.both(&format!("LoadWorld {name}"), |re, _| unsafe { re.LoadWorld.unwrap()(n.as_ptr()) })
    }

    /// One frame: BeginFrame, `scene` (ClearScene/Add*/RenderScene, 2D),
    /// EndFrame, on both sides.
    pub fn frame(&self, what: &str, mut scene: impl FnMut(&refexport_t)) -> bool {
        self.both(what, |re, _| unsafe {
            re.BeginFrame.unwrap()(STEREO_CENTER);
            scene(re);
            let (mut fe, mut be) = (0, 0);
            re.EndFrame.unwrap()(&mut fe, &mut be);
        })
    }
}

/// The bytes of a value (to compare structs as the C would with memcmp).
pub fn bytes<T>(v: &T) -> Vec<u8> {
    unsafe { std::slice::from_raw_parts(v as *const T as *const u8, std::mem::size_of::<T>()).to_vec() }
}

/// q_math.c's AnglesToAxis, through q3shared.
pub fn angles_to_axis(angles: [f32; 3]) -> [[f32; 3]; 3] {
    let mut axis = [[0f32; 3]; 3];
    unsafe { q3shared::q_math::AnglesToAxis(angles.as_ptr(), axis.as_mut_ptr()) };
    axis
}

/// A refdef as the cgame makes one: fov_x 90 (fov_y from the aspect),
/// the whole 640x480 screen.
pub fn refdef(origin: [f32; 3], angles: [f32; 3], time: c_int) -> refdef_t {
    let mut fd: refdef_t = unsafe { std::mem::zeroed() };
    fd.x = 0;
    fd.y = 0;
    fd.width = 640;
    fd.height = 480;
    fd.fov_x = 90.0;
    let x = fd.width as f64 / (fd.fov_x as f64 / 360.0 * std::f64::consts::PI).tan();
    fd.fov_y = ((fd.height as f64).atan2(x) * 360.0 / std::f64::consts::PI) as f32;
    fd.vieworg = origin;
    fd.viewaxis = angles_to_axis(angles);
    fd.time = time;
    fd
}

/// An entity of a type at a place, identity axis, white.
pub fn entity(re_type: refEntityType_t, origin: [f32; 3]) -> refEntity_t {
    let mut e: refEntity_t = unsafe { std::mem::zeroed() };
    e.reType = re_type;
    e.origin = origin;
    e.oldorigin = origin;
    e.lightingOrigin = origin;
    e.axis = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    e.shaderRGBA = [255, 255, 255, 255];
    e
}

/// The paks, if any.
pub fn paks() -> Option<&'static oracle::pak::Paks> {
    oracle::pak::paks()
}

/// A C string literal as `*const c_char`.
pub fn c(s: &std::ffi::CStr) -> *const c_char {
    s.as_ptr()
}
