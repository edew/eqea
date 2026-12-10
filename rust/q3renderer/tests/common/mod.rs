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
#![allow(dead_code, non_snake_case, static_mut_refs)]

use std::ffi::{c_char, c_int, c_void, CString};
use std::sync::{Mutex, MutexGuard};

pub use q3ref_renderer as oracle;

/// Both renderers' whole state compared, and the missionpack paks.
pub mod state;
pub use q3ref_renderer::{SIDE_C, SIDE_RUST};
pub use q3renderer::types::*;

extern crate q3renderer;

extern "C" {
    // the port's (q3renderer's) symbols
    fn GetRefAPI(apiVersion: c_int, rimp: *mut refimport_t) -> *mut refexport_t;
    static mut glConfig: glconfig_t;
    static mut glState: glstate_t;
    static mut backEnd: backEndState_t;
    static mut tess: shaderCommands_t;
    static mut tr: trGlobals_t;
}

static LOCK: Mutex<()> = Mutex::new(());

/// Every test holds this: the renderers are global state.
pub fn lock() -> MutexGuard<'static, ()> {
    let g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    q3vk::set_gl(&RECORDER);
    g
}

/// The port's GL in the tests: each call goes to support.c's recording qgl
/// through the Rust side's qgl* pointers (the C oracle calls the same
/// recorder through its ref_qgl* ones). The extension pointers are what
/// GLimp_Init set for test_gl_cfg.
struct Recorder;
static RECORDER: Recorder = Recorder;

macro_rules! recorder {
    ($( [$($u:tt)?] $name:ident ( $($a:ident : $t:ty),* ) $(-> $r:ty)? ; )*) => {
        mod qgl_ptrs {
            #![allow(non_upper_case_globals, unused_imports)]
            use std::ffi::c_void;
            extern "C" {
                $( #[link_name = concat!("qgl", stringify!($name))]
                   pub static mut $name: Option<unsafe extern "C" fn($($t),*) $(-> $r)?>; )*
                #[link_name = "qglActiveTextureARB"]
                pub static mut ActiveTextureARB: Option<unsafe extern "C" fn(u32)>;
                #[link_name = "qglClientActiveTextureARB"]
                pub static mut ClientActiveTextureARB: Option<unsafe extern "C" fn(u32)>;
                #[link_name = "qglMultiTexCoord2fARB"]
                pub static mut MultiTexCoord2fARB: Option<unsafe extern "C" fn(u32, f32, f32)>;
                #[link_name = "qglLockArraysEXT"]
                pub static mut LockArraysEXT: Option<unsafe extern "C" fn(i32, i32)>;
                #[link_name = "qglUnlockArraysEXT"]
                pub static mut UnlockArraysEXT: Option<unsafe extern "C" fn()>;
            }
        }
        impl q3vk::Gl for Recorder {
            $(
                $($u)? fn $name(&self, $($a: $t),*) $(-> $r)? {
                    #[allow(unused_unsafe)]
                    unsafe { qgl_ptrs::$name.unwrap()($($a),*) }
                }
            )*
            fn ActiveTextureARB(&self, texture: u32) {
                unsafe { qgl_ptrs::ActiveTextureARB.unwrap()(texture) }
            }
            fn ClientActiveTextureARB(&self, texture: u32) {
                unsafe { qgl_ptrs::ClientActiveTextureARB.unwrap()(texture) }
            }
            fn MultiTexCoord2fARB(&self, texture: u32, s: f32, t: f32) {
                unsafe { qgl_ptrs::MultiTexCoord2fARB.unwrap()(texture, s, t) }
            }
            fn LockArraysEXT(&self, first: i32, count: i32) {
                unsafe { qgl_ptrs::LockArraysEXT.unwrap()(first, count) }
            }
            fn UnlockArraysEXT(&self) {
                unsafe { qgl_ptrs::UnlockArraysEXT.unwrap()() }
            }
            fn multitexture(&self) -> bool {
                unsafe { qgl_ptrs::ActiveTextureARB.is_some() }
            }
            fn compiled_vertex_arrays(&self) -> bool {
                unsafe { qgl_ptrs::LockArraysEXT.is_some() }
            }
        }
    };
}
q3vk::gl_functions!(recorder);

/// test_init and the pak file system; false without the paks.
pub fn setup() -> bool {
    unsafe { oracle::test_init() };
    if std::env::var_os("TEST_RENDERER_ECHO").is_some() {
        unsafe { oracle::test_echo = 1 };
    }
    oracle::pak::install()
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
        let imp = std::ptr::addr_of_mut!(oracle::test_import_rust) as *mut refimport_t;
        let imp_c = std::ptr::addr_of_mut!(oracle::test_import) as *mut c_void;
        let mut re = [std::ptr::null_mut(); 2];
        let r = Renderers { re, lines: std::cell::Cell::new(0) };
        r.each("GetRefAPI", |s| unsafe {
            re[s as usize] = if s == SIDE_RUST {
                GetRefAPI(REF_API_VERSION, imp)
            } else {
                oracle::ref_GetRefAPI(REF_API_VERSION, imp_c) as *mut refexport_t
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
    /// With `Q3H_STATE=1` the back end's globals (backEnd, tess, glState)
    /// are compared after it ([`check_globals`]).
    pub fn frame(&self, what: &str, mut scene: impl FnMut(&refexport_t)) -> bool {
        let e = self.both(what, |re, _| unsafe {
            re.BeginFrame.unwrap()(STEREO_CENTER);
            scene(re);
            let (mut fe, mut be) = (0, 0);
            re.EndFrame.unwrap()(&mut fe, &mut be);
        });
        check_globals(what);
        e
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

// ---- scenes

/// A dynamic light.
#[derive(Clone, Copy, Debug)]
pub struct Dlight {
    pub origin: [f32; 3],
    pub intensity: f32,
    pub color: [f32; 3],
    pub additive: bool,
}

/// One 2D call.
#[derive(Clone, Copy, Debug)]
pub enum Draw2D {
    Color(Option<[f32; 4]>),
    Pic { x: f32, y: f32, w: f32, h: f32, s1: f32, t1: f32, s2: f32, t2: f32, shader: qhandle_t },
}

/// What one RenderScene gets, then 2D.
#[derive(Clone)]
pub struct Scene {
    pub refdef: refdef_t,
    pub entities: Vec<refEntity_t>,
    /// shader, vertexes (one poly each)
    pub polys: Vec<(qhandle_t, Vec<polyVert_t>)>,
    pub dlights: Vec<Dlight>,
    /// RenderScene at all (false: 2D only)
    pub render: bool,
    pub draw2d: Vec<Draw2D>,
}

impl Scene {
    pub fn new(refdef: refdef_t) -> Scene {
        Scene { refdef, entities: Vec::new(), polys: Vec::new(), dlights: Vec::new(), render: true, draw2d: Vec::new() }
    }

    /// ClearScene, the adds, RenderScene, the 2D (inside BeginFrame /
    /// EndFrame).
    pub unsafe fn submit(&self, re: &refexport_t) {
        if self.render {
            re.ClearScene.unwrap()();
            for e in &self.entities {
                re.AddRefEntityToScene.unwrap()(e);
            }
            for (sh, v) in &self.polys {
                re.AddPolyToScene.unwrap()(*sh, v.len() as c_int, v.as_ptr(), 1);
            }
            for l in &self.dlights {
                let f = if l.additive { re.AddAdditiveLightToScene.unwrap() } else { re.AddLightToScene.unwrap() };
                f(l.origin.as_ptr(), l.intensity, l.color[0], l.color[1], l.color[2]);
            }
            re.RenderScene.unwrap()(&self.refdef);
        }
        for d in &self.draw2d {
            match *d {
                Draw2D::Color(c) => re.SetColor.unwrap()(c.as_ref().map_or(std::ptr::null(), |c| c.as_ptr())),
                Draw2D::Pic { x, y, w, h, s1, t1, s2, t2, shader } => {
                    re.DrawStretchPic.unwrap()(x, y, w, h, s1, t1, s2, t2, shader)
                }
            }
        }
    }
}

/// A frame of `scene` on both sides.
pub fn frame(r: &Renderers, what: &str, scene: &Scene) -> bool {
    r.frame(what, |re| unsafe { scene.submit(re) })
}

/// A quad poly facing -x at `o` (size `s`), colours from `rgba`.
pub fn quad(shader: qhandle_t, o: [f32; 3], s: f32, rgba: [u8; 4]) -> (qhandle_t, Vec<polyVert_t>) {
    let c = |dy: f32, dz: f32, st: [f32; 2], k: u8| polyVert_t {
        xyz: [o[0], o[1] + dy, o[2] + dz],
        st,
        modulate: [rgba[0].wrapping_add(k), rgba[1], rgba[2].wrapping_sub(k), rgba[3]],
    };
    (shader, vec![c(-s, -s, [0.0, 1.0], 0), c(-s, s, [0.0, 0.0], 40), c(s, s, [1.0, 0.0], 80), c(s, -s, [1.0, 1.0], 120)])
}

// ---- globals

fn f(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

fn or_words(o: &orientationr_t) -> Vec<u32> {
    let mut w = f(&o.origin);
    for a in &o.axis {
        w.extend(f(a));
    }
    w.extend(f(&o.viewOrigin));
    w.extend(f(&o.modelMatrix));
    w
}

fn plane_words(p: &cplane_t) -> Vec<u32> {
    let mut w = f(&p.normal);
    w.push(p.dist.to_bits());
    w.push(p.type_ as u32);
    w.push(p.signbits as u32);
    w
}

fn vp_words(v: &viewParms_t) -> Vec<u32> {
    let mut w = or_words(&v.or);
    w.extend(or_words(&v.world));
    w.extend(f(&v.pvsOrigin));
    w.extend([v.isPortal, v.isMirror, v.frameSceneNum as u32, v.frameCount as u32]);
    w.extend(plane_words(&v.portalPlane));
    w.extend([v.viewportX as u32, v.viewportY as u32, v.viewportWidth as u32, v.viewportHeight as u32]);
    w.extend(f(&[v.fovX, v.fovY]));
    w.extend(f(&v.projectionMatrix));
    for p in &v.frustum {
        w.extend(plane_words(p));
    }
    w.extend(f(&v.visBounds[0]));
    w.extend(f(&v.visBounds[1]));
    w.push(v.zFar.to_bits());
    w
}

fn refdef_words(d: &trRefdef_t) -> Vec<u32> {
    let mut w = vec![d.x as u32, d.y as u32, d.width as u32, d.height as u32];
    w.extend(f(&[d.fov_x, d.fov_y]));
    w.extend(f(&d.vieworg));
    for a in &d.viewaxis {
        w.extend(f(a));
    }
    w.extend([d.time as u32, d.rdflags as u32]);
    w.extend(d.areamask.iter().map(|&b| b as u32));
    w.extend([d.areamaskModified, d.floatTime.to_bits()]);
    w.extend(d.text.iter().flatten().map(|&b| b as u8 as u32));
    w.extend([d.num_entities as u32, d.num_dlights as u32, d.numPolys as u32, d.numDrawSurfs as u32]);
    w
}

fn ent_words(e: &trRefEntity_t) -> Vec<u32> {
    let x = &e.e;
    let mut w = vec![x.reType, x.renderfx as u32, x.hModel as u32];
    w.extend(f(&x.lightingOrigin));
    w.push(x.shadowPlane.to_bits());
    for a in &x.axis {
        w.extend(f(a));
    }
    w.push(x.nonNormalizedAxes);
    w.extend(f(&x.origin));
    w.push(x.frame as u32);
    w.extend(f(&x.oldorigin));
    w.extend([x.oldframe as u32, x.backlerp.to_bits(), x.skinNum as u32, x.customSkin as u32, x.customShader as u32]);
    w.extend(x.shaderRGBA.iter().map(|&b| b as u32));
    w.extend(f(&x.shaderTexCoord));
    w.extend(f(&[x.shaderTime, x.radius, x.rotation, e.axisLength]));
    w.extend([e.needDlights, e.lightingCalculated]);
    w.extend(f(&e.lightDir));
    w.extend(f(&e.ambientLight));
    w.push(e.ambientLightInt as u32);
    w.extend(f(&e.directedLight));
    w
}

fn backend_words(b: &backEndState_t) -> Vec<(&'static str, Vec<u32>)> {
    let pc = &b.pc;
    vec![
        ("smpFrame", vec![b.smpFrame as u32]),
        ("refdef", refdef_words(&b.refdef)),
        ("viewParms", vp_words(&b.viewParms)),
        ("or", or_words(&b.or)),
        (
            "pc",
            vec![
                pc.c_surfaces as u32,
                pc.c_shaders as u32,
                pc.c_vertexes as u32,
                pc.c_indexes as u32,
                pc.c_totalIndexes as u32,
                pc.c_overDraw.to_bits(),
                pc.c_dlightVertexes as u32,
                pc.c_dlightIndexes as u32,
                pc.c_flareAdds as u32,
                pc.c_flareTests as u32,
                pc.c_flareRenders as u32,
                pc.msec as u32,
            ],
        ),
        ("isHyperspace", vec![b.isHyperspace]),
        ("skyRenderedThisView", vec![b.skyRenderedThisView]),
        ("projection2D", vec![b.projection2D]),
        ("color2D", b.color2D.iter().map(|&c| c as u32).collect()),
        ("vertexes2D", vec![b.vertexes2D]),
        ("entity2D", ent_words(&b.entity2D)),
    ]
}

fn tess_words(t: &shaderCommands_t) -> Vec<(&'static str, Vec<u32>)> {
    let nv = (t.numVertexes.clamp(0, SHADER_MAX_VERTEXES as c_int)) as usize;
    let ni = (t.numIndexes.clamp(0, SHADER_MAX_INDEXES as c_int)) as usize;
    let name = if t.shader.is_null() {
        Vec::new()
    } else {
        unsafe { std::ffi::CStr::from_ptr((*t.shader).name.as_ptr()) }.to_bytes().iter().map(|&b| b as u32).collect()
    };
    vec![
        ("counts", vec![t.numIndexes as u32, t.numVertexes as u32, t.numPasses as u32, t.fogNum as u32, t.dlightBits as u32]),
        ("shaderTime", vec![t.shaderTime.to_bits()]),
        ("shader", name),
        ("indexes", t.indexes[..ni].to_vec()),
        ("xyz", t.xyz[..nv].iter().flat_map(|v| f(v)).collect()),
        ("normal", t.normal[..nv].iter().flat_map(|v| f(&v[..3])).collect()),
        ("texCoords", t.texCoords[..nv].iter().flat_map(|v| f(&[v[0][0], v[0][1], v[1][0], v[1][1]])).collect()),
        ("vertexColors", t.vertexColors[..nv].iter().map(|c| u32::from_le_bytes(*c)).collect()),
        ("vertexDlightBits", t.vertexDlightBits[..nv].iter().map(|&b| b as u32).collect()),
        ("svars.colors", t.svars.colors[..nv].iter().map(|c| u32::from_le_bytes(*c)).collect()),
        ("svars.tc0", t.svars.texcoords[0][..nv].iter().flat_map(|v| f(v)).collect()),
        ("svars.tc1", t.svars.texcoords[1][..nv].iter().flat_map(|v| f(v)).collect()),
    ]
}

fn glstate_words(g: &glstate_t) -> Vec<u32> {
    vec![
        g.currenttextures[0] as u32,
        g.currenttextures[1] as u32,
        g.currenttmu as u32,
        g.finishCalled,
        g.texEnv[0] as u32,
        g.texEnv[1] as u32,
        g.faceCulling as u32,
        g.glStateBits as u32,
        (g.glStateBits >> 32) as u32,
    ]
}

fn cmp_words(what: &str, name: &str, a: &[u32], b: &[u32]) {
    if a != b {
        let i = a.iter().zip(b).take_while(|(x, y)| x == y).count();
        panic!(
            "{what}: {name} differs at word {i} (Rust {} words, C {}): Rust {:08x?} C {:08x?}",
            a.len(),
            b.len(),
            &a[i..(i + 8).min(a.len())],
            &b[i..(i + 8).min(b.len())]
        );
    }
}

/// With `Q3H_STATE=1` (q3testkit::state, a diagnosis mode): backEnd, tess
/// and glState of the two sides must be equal (the fields that are not
/// pointers). Off by default: the frames' GL logs are the check.
pub fn check_globals(what: &str) {
    if !q3testkit::state::enabled() {
        return;
    }
    unsafe {
        let rb = backend_words(&*std::ptr::addr_of!(backEnd));
        let cb = backend_words(&*(std::ptr::addr_of!(oracle::ref_backEnd) as *const backEndState_t));
        for ((n, a), (_, b)) in rb.iter().zip(&cb) {
            cmp_words(what, &format!("backEnd.{n}"), a, b);
        }
        let rt = tess_words(&*std::ptr::addr_of!(tess));
        let ct = tess_words(&*(std::ptr::addr_of!(oracle::ref_tess) as *const shaderCommands_t));
        for ((n, a), (_, b)) in rt.iter().zip(&ct) {
            cmp_words(what, &format!("tess.{n}"), a, b);
        }
        let rg = glstate_words(&*std::ptr::addr_of!(glState));
        let cg = glstate_words(&*(std::ptr::addr_of!(oracle::ref_glState) as *const glstate_t));
        cmp_words(what, "glState", &rg, &cg);
    }
}

// ---- the loaded world (read from the port's tr.world, the same as the C's)

/// The fog volumes' bounds (fogs[1..]).
pub fn fog_bounds() -> Vec<[[f32; 3]; 2]> {
    unsafe {
        let w = tr.world;
        if w.is_null() {
            return Vec::new();
        }
        (1..(*w).numfogs.max(1) as usize).map(|i| (*(*w).fogs.add(i)).bounds).collect()
    }
}

/// The world's surfaces whose shader name contains `pat`: (shader name,
/// a point on the surface, its plane normal) for planar faces.
pub fn faces_with_shader(pat: &str) -> Vec<(String, [f32; 3], [f32; 3])> {
    let mut v = Vec::new();
    unsafe {
        let w = tr.world;
        if w.is_null() {
            return v;
        }
        for i in 0..(*w).numsurfaces as usize {
            let s = (*w).surfaces.add(i);
            let sh = (*s).shader;
            let name = std::ffi::CStr::from_ptr((*sh).name.as_ptr()).to_string_lossy().into_owned();
            if !name.contains(pat) || *(*s).data != SF_FACE {
                continue;
            }
            let face = (*s).data as *mut srfSurfaceFace_t;
            let n = (*face).numPoints as usize;
            if n == 0 {
                continue;
            }
            let pts = (*face).points.as_ptr() as *const [f32; 8];
            let mut c = [0f32; 3];
            for k in 0..n {
                for j in 0..3 {
                    c[j] += (*pts.add(k))[j] / n as f32;
                }
            }
            v.push((name, c, (*face).plane.normal));
        }
    }
    v
}

/// Yaw and pitch (degrees) looking from `from` to `to`.
pub fn look_at(from: [f32; 3], to: [f32; 3]) -> [f32; 3] {
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let yaw = d[1].atan2(d[0]).to_degrees();
    let flat = (d[0] * d[0] + d[1] * d[1]).sqrt();
    let pitch = -(d[2].atan2(flat)).to_degrees();
    [pitch, yaw, 0.0]
}

/// A point `dist` in front of a view (angles) from `o`.
pub fn ahead(o: [f32; 3], angles: [f32; 3], dist: f32) -> [f32; 3] {
    let ax = angles_to_axis(angles);
    [o[0] + ax[0][0] * dist, o[1] + ax[0][1] * dist, o[2] + ax[0][2] * dist]
}

/// A model entity with a custom shader.
pub fn model(h: qhandle_t, o: [f32; 3], frame: c_int, oldframe: c_int, backlerp: f32) -> refEntity_t {
    let mut e = entity(RT_MODEL, o);
    e.hModel = h;
    e.frame = frame;
    e.oldframe = oldframe;
    e.backlerp = backlerp;
    e
}

// ---- outputs of loaded data (what the state comparison of a load stands
// for when Q3H_STATE is off)

/// What a loaded world shows through the refexport_t: its bounds
/// (ModelBounds of "*0"), then at 24 points of a fixed sequence inside
/// them LightForPoint (the light grid), inPVS to the previous point (the
/// vis), MarkFragments of a square projected down (planes, surfaces,
/// marksurfaces), and frames from 4 of the points (every visible surface,
/// its shader, fog and lightmap, in the GL log).
pub fn check_world(r: &Renderers, what: &str) {
    let star0 = r.register_model("*0");
    let (mins, maxs) = r.both_ret(&format!("{what}: ModelBounds *0"), |re| unsafe {
        let (mut a, mut b) = ([0f32; 3], [0f32; 3]);
        re.ModelBounds.unwrap()(star0, a.as_mut_ptr(), b.as_mut_ptr());
        (a.map(f32::to_bits), b.map(f32::to_bits))
    });
    let (mins, maxs) = (mins.map(f32::from_bits), maxs.map(f32::from_bits));
    let mut seed = 0x2545_f491u32;
    let mut unit = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed >> 8) as f32 / (1u32 << 24) as f32
    };
    let mut prev = [0f32; 3];
    for k in 0..24 {
        let p: [f32; 3] = std::array::from_fn(|i| mins[i] + (maxs[i] - mins[i]) * unit());
        r.both_ret(&format!("{what}: LightForPoint {k}"), |re| unsafe {
            let (mut amb, mut dir, mut ldir) = ([0f32; 3], [0f32; 3], [0f32; 3]);
            let mut q = p;
            let n = re.LightForPoint.unwrap()(q.as_mut_ptr(), amb.as_mut_ptr(), dir.as_mut_ptr(), ldir.as_mut_ptr());
            (n, amb.map(f32::to_bits), dir.map(f32::to_bits), ldir.map(f32::to_bits))
        });
        r.both_ret(&format!("{what}: inPVS {k}"), |re| unsafe { re.inPVS.unwrap()(p.as_ptr(), prev.as_ptr()) });
        prev = p;
        let pts = [[p[0] - 48.0, p[1] - 48.0, p[2]], [p[0] + 48.0, p[1] - 48.0, p[2]], [p[0] + 48.0, p[1] + 48.0, p[2]], [p[0] - 48.0, p[1] + 48.0, p[2]]];
        let proj = [0.0f32, 0.0, -(maxs[2] - mins[2]).max(64.0)];
        r.both_ret(&format!("{what}: MarkFragments {k}"), |re| unsafe {
            let mut pbuf = [[0f32; 3]; 384];
            let mut frags: [markFragment_t; 128] = std::mem::zeroed();
            let n = re.MarkFragments.unwrap()(4, pts.as_ptr(), proj.as_ptr(), 384, pbuf.as_mut_ptr() as *mut f32, 128, frags.as_mut_ptr());
            let fr = &frags[..(n.max(0) as usize).min(128)];
            let used = fr.iter().map(|f| (f.firstPoint + f.numPoints) as usize).max().unwrap_or(0);
            (n, fr.iter().map(|f| (f.firstPoint, f.numPoints)).collect::<Vec<_>>(), pbuf[..used.min(384)].iter().flatten().map(|f| f.to_bits()).collect::<Vec<_>>())
        });
        if k % 6 == 0 {
            let ang = [unit() * 60.0 - 30.0, unit() * 360.0, 0.0];
            r.frame(&format!("{what}: world frame {k}"), |re| unsafe {
                re.ClearScene.unwrap()();
                re.RenderScene.unwrap()(&refdef(p, ang, 1000 + k * 50));
            });
        }
    }
}

/// Each shader of `handles` drawn (a poly each, 225 to a frame, in a scene
/// without the world): its stages, sort, deforms and sky as GL calls.
pub fn draw_shaders(r: &Renderers, what: &str, handles: &[qhandle_t]) {
    for (b, chunk) in handles.chunks(225).enumerate() {
        let mut sc = Scene::new(refdef([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 1500 + b as c_int * 70));
        sc.refdef.rdflags = RDF_NOWORLDMODEL as c_int;
        for (i, &h) in chunk.iter().enumerate() {
            let (y, z) = ((i % 15) as f32 * 8.0 - 56.0, (i / 15) as f32 * 8.0 - 56.0);
            sc.polys.push(quad(h, [64.0, y, z], 3.5, [200, 150 + i as u8 % 100, 90, 255]));
        }
        frame(r, &format!("{what}: shaders {}..", b * 225), &sc);
    }
}
