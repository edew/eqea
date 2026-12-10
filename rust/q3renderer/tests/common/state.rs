//! The whole state of both renderers, and the missionpack paks (used by
//! the shader, image and bsp comparison tests):
//! - [`install_fs`]: the missionpack paks over baseq3's (the synthetic
//!   files of `pak::overlay_add` still come first);
//! - [`compare_state`]: the counts of live temp blocks, mallocs and open
//!   files (what the renderers hold through the refimport_t calls); with
//!   `Q3H_STATE=1` (q3testkit::state, a diagnosis mode) also everything
//!   both renderers keep: the hunks word for word (pointers into a side's
//!   hunk as offsets, pointers to the stage iterators by name), `tr`, the
//!   world (`*tr.world`). The outputs the state leads to are checked by
//!   the tests themselves (GL logs, results, `check_world`, `draw_shaders`).
//! - the C's exported functions the tests call directly, and the Rust's.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(dead_code, non_snake_case, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int, c_void, CStr};
use std::sync::Mutex;

use super::oracle;
use super::oracle::{SIDE_C, SIDE_RUST};
use q3renderer::types::*;

// shader_t's stage iterator is a Rust fn pointer (never called through the C's)
#[allow(improper_ctypes)]
extern "C" {
    pub fn ref_R_FindShader(name: *const c_char, lightmapIndex: c_int, mipRawImage: qboolean) -> *mut shader_t;
    pub fn ref_R_FindShaderByName(name: *const c_char) -> *mut shader_t;
    pub fn ref_RE_RegisterShaderLightMap(name: *const c_char, lightmapIndex: c_int) -> qhandle_t;
    pub fn ref_RE_RegisterShaderFromImage(
        name: *const c_char,
        lightmapIndex: c_int,
        image: *mut image_t,
        mipRawImage: qboolean,
    ) -> qhandle_t;
    pub fn ref_R_RemapShader(a: *const c_char, b: *const c_char, t: *const c_char);
    pub fn ref_R_LoadImage(name: *const c_char, pic: *mut *mut u8, w: *mut c_int, h: *mut c_int);
    pub fn ref_R_FindImageFile(name: *const c_char, mipmap: qboolean, allowPicmip: qboolean, wrap: c_int) -> *mut image_t;
    pub fn ref_R_CreateImage(
        name: *const c_char,
        pic: *const u8,
        w: c_int,
        h: c_int,
        mipmap: qboolean,
        allowPicmip: qboolean,
        wrap: c_int,
    ) -> *mut image_t;
    pub fn ref_R_SetColorMappings();
    pub fn ref_R_GammaCorrect(buffer: *mut u8, size: c_int);
    pub fn ref_R_LightScaleTexture(data: *mut u32, w: c_int, h: c_int, only_gamma: qboolean);
    pub fn ref_R_GetSkinByHandle(h: qhandle_t) -> *mut skin_t;
    pub fn ref_R_SumOfUsedImages() -> c_int;
    pub fn ref_GL_TextureMode(s: *const c_char);
    pub fn ref_SaveJPG(name: *mut c_char, quality: c_int, w: c_int, h: c_int, buffer: *mut u8);

    static mut ref_backEndData: [*mut backEndData_t; 2];

    fn ref_RB_StageIteratorGeneric();
    fn ref_RB_StageIteratorSky();
    fn ref_RB_StageIteratorVertexLitTexture();
    fn ref_RB_StageIteratorLightmappedMultitexture();
}

/// The Rust port's functions with the C's signatures: each takes the
/// renderer, as an entry point does.
#[allow(unused_imports)]
pub use port::*;
#[allow(unused_imports)]
pub use q3renderer::tr_image::{R_LoadImage, SaveJPG};

pub mod port {
    use q3renderer::tr_image as i;
    use q3renderer::tr_main::R;
    use q3renderer::tr_shader as s;
    use q3renderer::types::*;
    use std::ffi::{c_char, c_int, c_uint};

    macro_rules! port {
        ($($m:ident::$f:ident($($a:ident: $t:ty),*) $(-> $ret:ty)?;)*) => {
            $(pub unsafe fn $f($($a: $t),*) $(-> $ret)? { $m::$f(R.get(), $($a),*) })*
        };
    }
    port! {
        i::GL_TextureMode(string: *const c_char);
        i::R_CreateImage(name: *const c_char, pic: *const byte, w: c_int, h: c_int, mipmap: qboolean, allowPicmip: qboolean, wrap: c_int) -> *mut image_t;
        i::R_FindImageFile(name: *const c_char, mipmap: qboolean, allowPicmip: qboolean, wrap: c_int) -> *mut image_t;
        i::R_GammaCorrect(buffer: *mut byte, size: c_int);
        i::R_LightScaleTexture(data: *mut c_uint, w: c_int, h: c_int, only_gamma: qboolean);
        i::R_SetColorMappings();
        i::R_SumOfUsedImages() -> c_int;
        i::R_GetSkinByHandle(h: qhandle_t) -> *mut skin_t;
        s::RE_RegisterShaderFromImage(name: *const c_char, lightmapIndex: c_int, image: *mut image_t, mipRawImage: qboolean) -> qhandle_t;
        s::RE_RegisterShaderLightMap(name: *const c_char, lightmapIndex: c_int) -> qhandle_t;
        s::R_FindShader(name: *const c_char, lightmapIndex: c_int, mipRawImage: qboolean) -> *mut shader_t;
        s::R_FindShaderByName(name: *const c_char) -> *mut shader_t;
        s::R_RemapShader(a: *const c_char, b: *const c_char, t: *const c_char);
        s::R_GetShaderByHandle(h: qhandle_t) -> *mut shader_t;
    }
}

// ---------------------------------------------------------------- files

struct Fs {
    missionpack: Option<&'static oracle::pak::Paks>,
}

static FS: Mutex<Option<Fs>> = Mutex::new(None);

/// Team Arena's paks, found by q3testkit (which fails instead of returning
/// None under Q3H_REQUIRE_PAKS=1, so the missionpack tests cannot silently
/// skip there).
fn missionpack_paks() -> Option<&'static oracle::pak::Paks> {
    static MP: std::sync::OnceLock<Option<oracle::pak::Paks>> = std::sync::OnceLock::new();
    MP.get_or_init(|| {
        let d = q3testkit::paks::missionpack()?;
        Some(oracle::pak::Paks::open(&d).expect("reading Team Arena's paks"))
    })
    .as_ref()
}

/// The missionpack paks, if they are there.
pub fn missionpack() -> Option<&'static oracle::pak::Paks> {
    missionpack_paks()
}

fn read(name: &str) -> Option<Vec<u8>> {
    let g = FS.lock().unwrap();
    let fs = g.as_ref()?;
    // (Paks::read serves the overlay first)
    if let Some(v) = fs.missionpack.and_then(|p| p.read(name)) {
        return Some(v);
    }
    oracle::pak::paks()?.read(name)
}

unsafe extern "C" fn fs_read(name: *const c_char, data: *mut *mut c_void) -> c_int {
    let name = CStr::from_ptr(name).to_string_lossy();
    let Some(v) = read(&name) else { return -1 };
    if !data.is_null() {
        // zeros after the file, as pak.rs's fs_read has
        let b = q3shared::libc::calloc(v.len() + 1 + oracle::pak::FILE_PAD, 1) as *mut u8;
        std::ptr::copy_nonoverlapping(v.as_ptr(), b, v.len());
        *data = b as *mut c_void;
    }
    v.len() as c_int
}

unsafe extern "C" fn fs_list(dir: *const c_char, ext: *const c_char, count: *mut c_int) -> *mut c_char {
    *count = 0;
    let (dir, ext) = (CStr::from_ptr(dir).to_string_lossy(), CStr::from_ptr(ext).to_string_lossy());
    let mut l: Vec<String> = Vec::new();
    {
        let g = FS.lock().unwrap();
        let mp = g.as_ref().and_then(|f| f.missionpack);
        for p in mp.into_iter().chain(oracle::pak::paks()) {
            for n in p.list(&dir, &ext) {
                if l.len() < 4095 && !l.iter().any(|o| o.eq_ignore_ascii_case(&n)) {
                    l.push(n);
                }
            }
        }
    }
    if l.is_empty() {
        return std::ptr::null_mut();
    }
    let total: usize = l.iter().map(|s| s.len() + 1).sum();
    let b = q3shared::libc::malloc(total) as *mut u8;
    let mut o = 0;
    for s in &l {
        std::ptr::copy_nonoverlapping(s.as_ptr(), b.add(o), s.len());
        *b.add(o + s.len()) = 0;
        o += s.len() + 1;
    }
    *count = l.len() as c_int;
    b as *mut c_char
}

/// Serves FS_* from the overlay, then (with `missionpack`) the
/// missionpack paks, then baseq3's. Call after `Renderers::init`'s setup
/// (which installs the plain paks) and before anything reads files.
pub fn install_fs(missionpack: bool) {
    *FS.lock().unwrap() = Some(Fs {
        missionpack: if missionpack { missionpack_paks() } else { None },
    });
    unsafe { oracle::test_set_fs(Some(fs_read), Some(fs_list)) };
}

// ---------------------------------------------------------------- state

fn rust_tr() -> *mut trGlobals_t {
    unsafe { std::ptr::addr_of_mut!((*q3renderer::tr_main::R.as_ptr()).tr) }
}

fn c_tr() -> *mut trGlobals_t {
    unsafe { std::ptr::addr_of_mut!(oracle::ref_tr) as *mut trGlobals_t }
}

/// A side's `tr`.
pub fn tr(side: c_int) -> &'static mut trGlobals_t {
    unsafe { &mut *if side == SIDE_RUST { rust_tr() } else { c_tr() } }
}

#[derive(PartialEq, Debug, Clone, Copy)]
enum Ptr {
    Hunk(usize),
    Tr(usize),
    World(usize),
    Fn(usize),
    /// into the test binary's own data (tr_bsp.c's static skipData): by
    /// the int it points at
    Static(i32),
}

/// The test binary's mappings (its statics), from /proc/self/maps.
fn exe_ranges() -> &'static [(usize, usize)] {
    static R: std::sync::OnceLock<Vec<(usize, usize)>> = std::sync::OnceLock::new();
    R.get_or_init(|| {
        let exe = std::fs::read_link("/proc/self/exe").unwrap();
        let exe = exe.to_string_lossy().into_owned();
        std::fs::read_to_string("/proc/self/maps")
            .unwrap()
            .lines()
            .filter(|l| l.ends_with(&*exe) && l.split_whitespace().nth(1).is_some_and(|p| p.starts_with('r')))
            .filter_map(|l| {
                let (a, b) = l.split_whitespace().next()?.split_once('-')?;
                Some((usize::from_str_radix(a, 16).ok()?, usize::from_str_radix(b, 16).ok()?))
            })
            .collect()
    })
}

struct Side {
    hunk: usize,
    used: usize,
    tr: usize,
    world: usize,
    fns: [usize; 4],
}

impl Side {
    fn new(s: c_int) -> Side {
        unsafe {
            let t = tr(s);
            Side {
                hunk: oracle::test_hunk_base(s) as usize,
                used: oracle::test_hunk_used(s),
                tr: t as *mut _ as usize,
                world: t.world as usize,
                fns: if s == SIDE_RUST {
                    [
                        q3renderer::tr_shade::RB_StageIteratorGeneric as *const () as usize,
                        q3renderer::tr_sky::RB_StageIteratorSky as *const () as usize,
                        q3renderer::tr_shade::RB_StageIteratorVertexLitTexture as *const () as usize,
                        q3renderer::tr_shade::RB_StageIteratorLightmappedMultitexture as *const () as usize,
                    ]
                } else {
                    [
                        ref_RB_StageIteratorGeneric as *const () as usize,
                        ref_RB_StageIteratorSky as *const () as usize,
                        ref_RB_StageIteratorVertexLitTexture as *const () as usize,
                        ref_RB_StageIteratorLightmappedMultitexture as *const () as usize,
                    ]
                },
            }
        }
    }

    fn reloc(&self, v: usize) -> Option<Ptr> {
        if v == 0 {
            return None;
        }
        if v >= self.hunk && v <= self.hunk + self.used {
            return Some(Ptr::Hunk(v - self.hunk));
        }
        if v >= self.tr && v < self.tr + std::mem::size_of::<trGlobals_t>() {
            return Some(Ptr::Tr(v - self.tr));
        }
        if self.world != 0 && v >= self.world && v < self.world + std::mem::size_of::<world_t>() {
            return Some(Ptr::World(v - self.world));
        }
        if let Some(i) = self.fns.iter().position(|&f| f == v) {
            return Some(Ptr::Fn(i));
        }
        if v % 4 == 0 && exe_ranges().iter().any(|&(a, b)| v >= a && v + 4 <= b) {
            return Some(Ptr::Static(unsafe { *(v as *const i32) }));
        }
        None
    }
}

/// Named regions of the C side's hunk (images, shaders and their stages,
/// skins, models, the world's arrays), to say where a difference is.
fn regions(c: &Side, side: c_int) -> Vec<(usize, usize, String)> {
    let mut v = Vec::new();
    let t = tr(side);
    let mut add = |p: usize, n: usize, what: String| {
        if p >= c.hunk && p < c.hunk + c.used {
            v.push((p - c.hunk, n, what));
        }
    };
    unsafe {
        for i in 0..t.numImages as usize {
            let im = t.images[i];
            if im.is_null() {
                continue;
            }
            let n = CStr::from_ptr((*im).imgName.as_ptr()).to_string_lossy();
            add(im as usize, std::mem::size_of::<image_t>(), format!("image {i} {n}"));
        }
        for i in 0..t.numShaders as usize {
            let sh = t.shaders[i];
            if sh.is_null() {
                continue;
            }
            let n = CStr::from_ptr((*sh).name.as_ptr()).to_string_lossy();
            add(sh as usize, std::mem::size_of::<shader_t>(), format!("shader {i} {n} lm {}", (*sh).lightmapIndex));
            for (k, &st) in (*sh).stages.iter().enumerate() {
                if st.is_null() {
                    continue;
                }
                add(st as usize, std::mem::size_of::<shaderStage_t>(), format!("shader {i} {n} stage {k}"));
                for b in 0..2 {
                    let bu = &(*st).bundle[b];
                    if !bu.texMods.is_null() {
                        add(
                            bu.texMods as usize,
                            bu.numTexMods as usize * std::mem::size_of::<texModInfo_t>(),
                            format!("shader {i} {n} stage {k} bundle {b} texMods"),
                        );
                    }
                }
            }
        }
        for i in 0..t.numSkins as usize {
            let sk = t.skins[i];
            if sk.is_null() {
                continue;
            }
            let n = CStr::from_ptr((*sk).name.as_ptr()).to_string_lossy();
            add(sk as usize, std::mem::size_of::<skin_t>(), format!("skin {i} {n}"));
            for k in 0..(*sk).numSurfaces as usize {
                add((*sk).surfaces[k] as usize, std::mem::size_of::<skinSurface_t>(), format!("skin {i} {n} surface {k}"));
            }
        }
        for i in 0..t.numModels as usize {
            let m = t.models[i];
            if m.is_null() {
                continue;
            }
            let n = CStr::from_ptr((*m).name.as_ptr()).to_string_lossy();
            add(m as usize, std::mem::size_of::<model_t>(), format!("model {i} {n}"));
        }
        let w = t.world;
        if !w.is_null() {
            let w = &*w;
            let sz = std::mem::size_of::<dshader_t>();
            add(w.shaders as usize, w.numShaders as usize * sz, "world shaders".into());
            add(w.planes as usize, w.numplanes as usize * std::mem::size_of::<cplane_t>(), "world planes".into());
            add(w.nodes as usize, w.numnodes as usize * std::mem::size_of::<mnode_t>(), "world nodes".into());
            add(
                w.surfaces as usize,
                w.numsurfaces as usize * std::mem::size_of::<msurface_t>(),
                "world surfaces".into(),
            );
            add(w.marksurfaces as usize, w.nummarksurfaces as usize * 8, "world marksurfaces".into());
            add(w.fogs as usize, w.numfogs as usize * std::mem::size_of::<fog_t>(), "world fogs".into());
            for i in 0..w.numsurfaces as usize {
                let s = &*w.surfaces.add(i);
                if !s.data.is_null() {
                    add(s.data as usize, 1, format!("world surface {i} data (type {})", *s.data));
                }
            }
        }
    }
    v.sort();
    v
}

fn describe(regs: &[(usize, usize, String)], off: usize) -> String {
    // the last region starting at or before off
    let i = regs.partition_point(|r| r.0 <= off);
    if i == 0 {
        return format!("hunk +{off:#x}");
    }
    let (s, n, w) = &regs[i - 1];
    if off < s + n.max(&1) || *n == 1 {
        format!("hunk +{off:#x} = {w} +{:#x}", off - s)
    } else {
        format!("hunk +{off:#x} (after {w} +{:#x})", off - s)
    }
}

/// Compares two equal-sized memory blocks word by word, pointers
/// relocated; returns the offsets that differ (at most `max`).
fn diff_words(a: &[u8], b: &[u8], ra: &Side, rb: &Side, max: usize) -> Vec<(usize, u64, u64)> {
    let mut out = Vec::new();
    let n = a.len().min(b.len());
    // the 8 bytes at `p` are equal, or pointers to the same place
    let same = |p: usize| -> bool {
        if p + 8 > n {
            return a[p..n] == b[p..n];
        }
        let x = u64::from_ne_bytes(a[p..p + 8].try_into().unwrap());
        let y = u64::from_ne_bytes(b[p..p + 8].try_into().unwrap());
        if x == y {
            return true;
        }
        let (px, py) = (ra.reloc(x as usize), rb.reloc(y as usize));
        px.is_some() && px == py
    };
    let half = |p: usize| a[p..p + 4] == b[p..p + 4];
    let mut o = 0;
    while o + 8 <= n && out.len() < max {
        if !same(o) {
            // or two pointers on 4-byte boundaries (the render command
            // list packs its commands on 4 bytes)
            let lo = half(o) || (o >= 4 && same(o - 4));
            let hi = half(o + 4) || same(o + 4);
            if !(lo && hi) {
                let x = u64::from_ne_bytes(a[o..o + 8].try_into().unwrap());
                let y = u64::from_ne_bytes(b[o..o + 8].try_into().unwrap());
                out.push((o, x, y));
            }
        }
        o += 8;
    }
    if n % 8 != 0 && a[n - n % 8..n] != b[n - n % 8..n] && out.len() < max {
        out.push((n - n % 8, 0, 0));
    }
    out
}

/// The hunk offsets of the render command list's unused tail
/// (`cmds[used..]` of backEndData[0]), when both sides have it at the same
/// offset.
unsafe fn dead_commands(r: &Side, c: &Side) -> Option<(usize, usize)> {
    let at = |p: *mut backEndData_t, s: &Side| -> Option<(usize, usize)> {
        let p = p as usize;
        if p == 0 || p < s.hunk || p >= s.hunk + s.used {
            return None;
        }
        let cmds = p + std::mem::offset_of!(backEndData_t, commands) + std::mem::offset_of!(renderCommandList_t, cmds);
        let used = (*(p as *const backEndData_t)).commands.used.max(0) as usize;
        Some((cmds - s.hunk, used))
    };
    let (ro, ru) = at((*q3renderer::tr_main::R.as_ptr()).backEndData[0], r)?;
    let (co, cu) = at(ref_backEndData[0], c)?;
    if ro != co {
        return None;
    }
    let len = std::mem::size_of::<[byte; 262144]>();
    // from an 8-byte boundary, so the words around it are still compared
    Some(((ro + ru.max(cu) + 7) & !7, ro + len))
}

unsafe fn slice<'a>(p: usize, n: usize) -> &'a [u8] {
    if n == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(p as *const u8, n)
    }
}

/// The live temp blocks, mallocs and open files must be as many on both
/// sides; with `Q3H_STATE=1` everything both renderers keep must be equal
/// (see the module doc). Panics with the first differences, located.
pub fn compare_state(what: &str) {
    let report = if q3testkit::state::enabled() { state_differences() } else { leaks() };
    if !report.is_empty() {
        panic!("{what}: the renderers' state differs:\n  {}", report.join("\n  "));
    }
}

/// What [`compare_state`] finds, located (empty if the states are equal).
pub fn state_differences() -> Vec<String> {
    let (r, c) = (Side::new(SIDE_RUST), Side::new(SIDE_C));
    let mut report = leaks();
    states(&r, &c, &mut report);
    report
}

/// The live temp blocks, mallocs and open files that differ.
fn leaks() -> Vec<String> {
    let mut report = Vec::new();
    unsafe {
        for (n, a, b) in [
            ("temp blocks", oracle::test_temp_live[0], oracle::test_temp_live[1]),
            ("mallocs", oracle::test_malloc_live[0], oracle::test_malloc_live[1]),
            ("open files", oracle::test_files_live[0], oracle::test_files_live[1]),
        ] {
            if a != b {
                report.push(format!("{n} live: Rust {a}, C {b}"));
            }
        }
    }
    report
}

fn states(r: &Side, c: &Side, report: &mut Vec<String>) {
    if r.used != c.used {
        report.push(format!("hunk used: Rust {:#x}, C {:#x}", r.used, c.used));
    }
    let regs = regions(c, SIDE_C);
    let rregs = regions(r, SIDE_RUST);
    // where and how big (the names may hold pointers: RE_RegisterSkin's
    // write past its block lands on one)
    let at = |v: &Vec<(usize, usize, String)>, i: usize| v.get(i).map(|r| (r.0, r.1));
    if let Some(i) = (0..regs.len().max(rregs.len())).find(|&i| at(&regs, i) != at(&rregs, i)) {
        report.push(format!("the first region that differs: Rust {:x?}, C {:x?}", rregs.get(i), regs.get(i)));
    }
    unsafe {
        let n = r.used.min(c.used);
        // the render command list past its used bytes is dead: written
        // before it is read, and R_IssueRenderCommands empties it each
        // frame. What a frame left there (half a pointer under a shorter
        // command's padding) differs between the sides' address spaces.
        let (skip_from, skip_to) = dead_commands(r, c).unwrap_or((n, n));
        let (a, b) = (skip_from.min(n), skip_to.min(n));
        let mut diffs = diff_words(slice(r.hunk, a), slice(c.hunk, a), r, c, 12);
        diffs.extend(
            diff_words(slice(r.hunk + b, n - b), slice(c.hunk + b, n - b), r, c, 12).into_iter().map(|(o, x, y)| (o + b, x, y)),
        );
        for (o, x, y) in diffs.into_iter().take(12) {
            report.push(format!("{}: Rust {x:016x}, C {y:016x}", describe(&regs, o)));
        }
        let ts = std::mem::size_of::<trGlobals_t>();
        for (o, x, y) in diff_words(slice(r.tr, ts), slice(c.tr, ts), r, c, 12) {
            report.push(format!("tr +{o:#x}: Rust {x:016x}, C {y:016x}"));
        }
        if (r.world == 0) != (c.world == 0) {
            report.push("tr.world: set on one side only".into());
        } else if r.world != 0 {
            let ws = std::mem::size_of::<world_t>();
            for (o, x, y) in diff_words(slice(r.world, ws), slice(c.world, ws), r, c, 12) {
                report.push(format!("world +{o:#x}: Rust {x:016x}, C {y:016x}"));
            }
        }
    }
}

/// The names of the shaders the scripts (scripts/*.shader, as
/// R_ScanAndLoadShaderFiles finds them) define, in file order, each once
/// (case-insensitive).
pub fn script_shader_names(missionpack: bool) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    let mp = if missionpack { missionpack_paks() } else { None };
    for p in mp.into_iter().chain(oracle::pak::paks()) {
        for n in p.list("scripts", ".shader") {
            if !files.iter().any(|o| o.eq_ignore_ascii_case(&n)) {
                files.push(n);
            }
        }
    }
    let mut names: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for f in files {
        let path = format!("scripts/{f}");
        let data = mp.and_then(|p| p.read(&path)).or_else(|| oracle::pak::paks()?.read(&path)).unwrap_or_default();
        let text = String::from_utf8_lossy(&data);
        for n in top_level_names(&text) {
            if seen.insert(n.to_ascii_lowercase()) {
                names.push(n);
            }
        }
    }
    names
}

/// The names before each top-level `{ ... }` of a shader script.
fn top_level_names(text: &str) -> Vec<String> {
    let b = text.as_bytes();
    let mut i = 0;
    let mut depth = 0;
    let mut last: Option<String> = None;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
        if c == b'/' && b.get(i + 1) == Some(&b'/') {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if c == b'/' && b.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                i += 1;
            }
            i += 2;
            continue;
        }
        if c <= b' ' {
            i += 1;
            continue;
        }
        if c == b'{' {
            if depth == 0 {
                if let Some(n) = last.take() {
                    out.push(n);
                }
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
        let s = i;
        while i < b.len() && b[i] > b' ' && b[i] != b'{' && b[i] != b'}' {
            i += 1;
        }
        if depth == 0 {
            last = Some(String::from_utf8_lossy(&b[s..i]).into_owned());
        }
    }
    out
}
