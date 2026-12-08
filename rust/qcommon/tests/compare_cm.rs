//! cm/*.rs against the original cm_*.c (crate q3ref): the same maps must
//! load into the same clipMap_t (pointers compared as indexes), and the
//! same queries must return the same bits, print the same console output,
//! bump the same counters and leave the same state.
//!
//! The maps are small BSPs generated here (brushes with slanted cuts, patch
//! meshes, inline models, areas, visibility), and the 31 maps in Quake III
//! Arena's pak0.pk3 when it is installed (read where the harness finds it,
//! $Q3H_PAKS or the Steam default; nothing is copied).
//!
//! Both sides load through their own files.c: one game tree in the temp
//! directory, where generated maps are written, with a link to pak0.pk3.
//!
//! With CM_TRACE set to a file name, every case is written there before it
//! runs, so a crash (Com_Error aborts here) can be reproduced.
//! CM_CASES scales the number of cases (default 1).

#![allow(static_mut_refs)]
#![allow(
    clippy::needless_range_loop,
    clippy::manual_is_multiple_of,
    clippy::type_complexity,
    clippy::extend_with_drain,
    clippy::unnecessary_cast
)]

use std::ffi::{c_char, c_int, c_ulong, c_void, CString};
use std::mem::{size_of, zeroed};
use std::ptr::{addr_of, addr_of_mut, null_mut};

use proptest::prelude::*;
use proptest::test_runner::{Config, TestCaseError, TestRunner};
use q3ref::*;
use qcommon::cm::{load, patch, polylib, test as cmtest, trace};
use qcommon::sys::*;

mod common;

/// Both collision maps, both cvar tables, the shared hunk and the shims'
/// output buffer are global.
static STATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lock() -> std::sync::MutexGuard<'static, ()> {
    let g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    FS.call_once(|| unsafe { fs_up() });
    g
}

static FS: std::sync::Once = std::sync::Once::new();

/// The cvars, commands and both file systems, once, on a tree with a link
/// to pak0.pk3 when it is installed.
unsafe fn fs_up() {
    common::fs_reset();
    ref_cvar_reset();
    ref_cmd_reset();
    qcommon::cvar::reset_for_tests();
    qcommon::cmd::reset_for_tests();
    qcommon::cmd::Cbuf_Init();
    ref_shim_set_running(0, 0);
    ref_Cmd_Init();
    ref_Cvar_Init();
    qcommon::cmd::Cmd_Init();
    qcommon::cvar::Cvar_Init();
    let r = common::root("cm");
    let _ = std::fs::remove_dir_all(&r);
    if let Some(p) = pak0() {
        std::fs::create_dir_all(r.join("baseq3")).unwrap();
        std::os::unix::fs::symlink(p, r.join("baseq3/pak0.pk3")).unwrap();
    }
    common::fs_start_kept("cm", &[]);
    take_output();
}

/// Where generated maps are written for both sides to load.
const GENERATED: &str = "maps/generated.bsp";

fn scale_cases(n: u32) -> u32 {
    let k: f64 = std::env::var("CM_CASES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1.0);
    ((n as f64 * k) as u32).max(1)
}

fn trace_case(what: &str) {
    if let Ok(p) = std::env::var("CM_TRACE") {
        std::fs::write(p, what).unwrap();
    }
}

fn trace_more(what: &str) {
    if let Ok(p) = std::env::var("CM_TRACE") {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(p)
            .unwrap()
            .write_all(what.as_bytes())
            .unwrap();
    }
}

/// With CM_STATS set, how much the cases exercised: traces, traces that
/// hit, started solid, all solid, patch traces, nonzero contents, cases,
/// rejected maps.
static STATS: [std::sync::atomic::AtomicU64; 8] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 8];

fn stat(i: usize, n: u64) {
    STATS[i].fetch_add(n, std::sync::atomic::Ordering::Relaxed);
}

fn print_stats(every: u64) {
    let cases = STATS[6].load(std::sync::atomic::Ordering::Relaxed);
    if std::env::var("CM_STATS").is_ok() && cases % every == 0 {
        let v: Vec<u64> = STATS
            .iter()
            .map(|a| a.load(std::sync::atomic::Ordering::Relaxed))
            .collect();
        eprintln!(
            "stats: traces {} hit {} startsolid {} allsolid {} patch traces {} contents!=0 {} cases {} rejected {}",
            v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]
        );
    }
}

fn take_output() -> Vec<u8> {
    let mut buf = vec![0 as c_char; 1 << 20];
    let n = unsafe { ref_shim_take_output(buf.as_mut_ptr(), buf.len() as c_int) };
    buf[..n as usize].iter().map(|&c| c as u8).collect()
}

macro_rules! same {
    ($what:expr, $a:expr, $b:expr) => {{
        let (a, b) = (&$a, &$b);
        if a != b {
            return Err(TestCaseError::fail(format!(
                "{}: C {:?} != Rust {:?}",
                $what, a, b
            )));
        }
    }};
}

fn bytes_of<T>(t: &T) -> Vec<u8> {
    unsafe { std::slice::from_raw_parts(t as *const T as *const u8, size_of::<T>()).to_vec() }
}

unsafe fn raw(p: *const c_void, n: usize) -> Vec<u8> {
    if n == 0 || p.is_null() {
        return Vec::new();
    }
    std::slice::from_raw_parts(p as *const u8, n).to_vec()
}

// ---------------------------------------------------------------------------
// cvars, on both sides

fn set_cvar(name: &str, value: &str) {
    let n = CString::new(name).unwrap();
    let v = CString::new(value).unwrap();
    unsafe {
        ref_Cvar_Set2(n.as_ptr(), v.as_ptr(), 1);
        qcommon::cvar::Cvar_Set2(n.as_ptr(), v.as_ptr(), 1);
    }
    take_output();
}

// ---------------------------------------------------------------------------
// the state of each side, with pointers as indexes

struct Side {
    cm: *const clipMap_t,
    box_model: *const cmodel_t,
    box_planes: *const cplane_t,
    box_brush: *const cbrush_t,
}

fn c_side() -> Side {
    unsafe {
        Side {
            cm: ref_cm_state() as *const clipMap_t,
            box_model: ref_cm_box_model() as *const cmodel_t,
            box_planes: ref_box_planes as *const cplane_t,
            box_brush: ref_box_brush as *const cbrush_t,
        }
    }
}

fn r_side() -> Side {
    unsafe {
        Side {
            cm: addr_of!(load::cm),
            box_model: addr_of!(load::box_model),
            box_planes: load::box_planes,
            box_brush: load::box_brush,
        }
    }
}

unsafe fn index_of<T>(p: *const T, base: *const T) -> i64 {
    if p.is_null() {
        return i64::MIN;
    }
    (p as isize - base as isize) as i64 / size_of::<T>() as i64
}

/// The loaded map, section by section. `vis_len` is what the visibility
/// allocation holds.
unsafe fn snapshot(s: &Side, vis_len: usize) -> Vec<(&'static str, Vec<u8>)> {
    let cm = &*s.cm;
    let mut out: Vec<(&'static str, Vec<u8>)> = Vec::new();
    let counts = [
        cm.numShaders,
        cm.numBrushSides,
        cm.numPlanes,
        cm.numNodes,
        cm.numLeafs,
        cm.numLeafBrushes,
        cm.numLeafSurfaces,
        cm.numSubModels,
        cm.numBrushes,
        cm.numClusters,
        cm.clusterBytes,
        cm.vised as c_int,
        cm.numEntityChars,
        cm.numAreas,
        cm.numSurfaces,
        cm.floodvalid,
        cm.checkcount,
    ];
    out.push(("counts", bytes_of(&counts)));
    out.push(("name", bytes_of(&cm.name)));
    if cm.numNodes == 0 {
        return out;
    }
    out.push((
        "shaders",
        raw(
            cm.shaders as _,
            cm.numShaders as usize * size_of::<dshader_t>(),
        ),
    ));
    out.push((
        "planes",
        raw(
            cm.planes as _,
            (cm.numPlanes as usize + 12) * size_of::<cplane_t>(),
        ),
    ));
    let mut v = Vec::new();
    for i in 0..cm.numNodes as usize {
        let n = &*cm.nodes.add(i);
        v.extend(index_of(n.plane, cm.planes).to_le_bytes());
        v.extend(bytes_of(&n.children));
    }
    out.push(("nodes", v));
    out.push((
        "leafs",
        raw(
            cm.leafs as _,
            (cm.numLeafs as usize + 2) * size_of::<cLeaf_t>(),
        ),
    ));
    out.push((
        "leafbrushes",
        raw(cm.leafbrushes as _, (cm.numLeafBrushes as usize + 1) * 4),
    ));
    out.push((
        "leafsurfaces",
        raw(cm.leafsurfaces as _, cm.numLeafSurfaces as usize * 4),
    ));
    out.push((
        "cmodels",
        raw(
            cm.cmodels as _,
            cm.numSubModels as usize * size_of::<cmodel_t>(),
        ),
    ));
    let mut v = Vec::new();
    for i in 1..cm.numSubModels as usize {
        let l = &(*cm.cmodels.add(i)).leaf;
        for k in 0..l.numLeafBrushes {
            v.extend(
                (*cm.leafbrushes
                    .wrapping_offset((l.firstLeafBrush + k) as isize))
                .to_le_bytes(),
            );
        }
        for k in 0..l.numLeafSurfaces {
            v.extend(
                (*cm.leafsurfaces
                    .wrapping_offset((l.firstLeafSurface + k) as isize))
                .to_le_bytes(),
            );
        }
    }
    out.push(("submodel indexes", v));
    let mut v = Vec::new();
    for i in 0..cm.numBrushSides as usize + 6 {
        let b = &*cm.brushsides.add(i);
        v.extend(index_of(b.plane, cm.planes).to_le_bytes());
        v.extend(b.surfaceFlags.to_le_bytes());
        v.extend(b.shaderNum.to_le_bytes());
    }
    out.push(("brushsides", v));
    let mut v = Vec::new();
    for i in 0..cm.numBrushes as usize + 1 {
        let b = &*cm.brushes.add(i);
        v.extend(b.shaderNum.to_le_bytes());
        v.extend(b.contents.to_le_bytes());
        v.extend(bytes_of(&b.bounds));
        v.extend(b.numsides.to_le_bytes());
        v.extend(index_of(b.sides, cm.brushsides).to_le_bytes());
        v.extend(b.checkcount.to_le_bytes());
    }
    out.push(("brushes", v));
    out.push(("visibility", raw(cm.visibility as _, vis_len)));
    out.push((
        "entityString",
        raw(cm.entityString as _, cm.numEntityChars as usize),
    ));
    out.push((
        "areas",
        raw(cm.areas as _, cm.numAreas as usize * size_of::<cArea_t>()),
    ));
    out.push((
        "areaPortals",
        raw(
            cm.areaPortals as _,
            (cm.numAreas * cm.numAreas) as usize * 4,
        ),
    ));
    for i in 0..cm.numSurfaces as usize {
        let p = *cm.surfaces.add(i);
        let mut v = Vec::new();
        if !p.is_null() {
            v.extend(bytes_of(&[
                (*p).checkcount,
                (*p).surfaceFlags,
                (*p).contents,
            ]));
            let pc = &*(*p).pc;
            v.extend(bytes_of(&pc.bounds));
            v.extend(pc.numPlanes.to_le_bytes());
            v.extend(raw(
                pc.planes as _,
                pc.numPlanes as usize * size_of::<patchPlane_t>(),
            ));
            v.extend(pc.numFacets.to_le_bytes());
            v.extend(raw(
                pc.facets as _,
                pc.numFacets as usize * size_of::<facet_t>(),
            ));
        }
        out.push(("surface", v));
    }
    out.push(("box_model", bytes_of(&*s.box_model)));
    out.push((
        "box_planes",
        index_of(s.box_planes, cm.planes).to_le_bytes().to_vec(),
    ));
    out.push((
        "box_brush",
        index_of(s.box_brush, cm.brushes).to_le_bytes().to_vec(),
    ));
    out
}

fn compare_state(vis_len: usize) -> Result<(), TestCaseError> {
    let (a, b) = unsafe { (snapshot(&c_side(), vis_len), snapshot(&r_side(), vis_len)) };
    same!("sections", a.len(), b.len());
    for (i, ((name, x), (_, y))) in a.iter().zip(b.iter()).enumerate() {
        if x != y {
            let at = x
                .iter()
                .zip(y.iter())
                .position(|(p, q)| p != q)
                .unwrap_or(x.len().min(y.len()));
            return Err(TestCaseError::fail(format!(
                "state section {i} {name} differs at byte {at} (len {} / {}): C {:?} Rust {:?}",
                x.len(),
                y.len(),
                &x[at.saturating_sub(8)..(at + 24).min(x.len())],
                &y[at.saturating_sub(8)..(at + 24).min(y.len())]
            )));
        }
    }
    same!("counters", counters_c(), counters_r());
    Ok(())
}

fn counters_c() -> [c_int; 5] {
    unsafe {
        [
            ref_c_traces,
            ref_c_brush_traces,
            ref_c_patch_traces,
            ref_c_pointcontents,
            ref_c_totalPatchBlocks,
        ]
    }
}

fn counters_r() -> [c_int; 5] {
    unsafe {
        [
            load::c_traces,
            load::c_brush_traces,
            load::c_patch_traces,
            load::c_pointcontents,
            patch::c_totalPatchBlocks,
        ]
    }
}

/// What can change between cases, put back the same on both sides so each
/// case runs from the same state.
unsafe fn reset_between_cases() {
    for s in [c_side(), r_side()] {
        let cm = s.cm as *mut clipMap_t;
        if (*cm).numNodes == 0 {
            continue;
        }
        (*cm).checkcount = 0;
        for i in 0..(*cm).numBrushes as usize + 1 {
            (*(*cm).brushes.add(i)).checkcount = 0;
        }
        for i in 0..(*cm).numSurfaces as usize {
            let p = *(*cm).surfaces.add(i);
            if !p.is_null() {
                (*p).checkcount = 0;
            }
        }
        let n = ((*cm).numAreas * (*cm).numAreas) as usize;
        std::ptr::write_bytes((*cm).areaPortals, 0, n);
    }
    ref_CM_FloodAreaConnections();
    cmtest::CM_FloodAreaConnections();
    ref_CM_ClearLevelPatches();
    patch::CM_ClearLevelPatches();
    let (mins, maxs) = ([-8f32; 3], [8f32; 3]);
    ref_CM_TempBoxModel(mins.as_ptr(), maxs.as_ptr(), 0);
    load::CM_TempBoxModel(mins.as_ptr(), maxs.as_ptr(), 0);
    for (n, v) in [
        ("cm_noAreas", "0"),
        ("cm_noCurves", "0"),
        ("cm_playerCurveClip", "1"),
        ("r_debugSurfaceUpdate", "1"),
    ] {
        set_cvar(n, v);
    }
    take_output();
}

// ---------------------------------------------------------------------------
// loading

struct Loaded {
    name: String,
    vis_len: usize,
    bytes: Vec<u8>,
}

fn vis_alloc(bsp: &[u8]) -> usize {
    let len = i32::from_le_bytes(bsp[8 + 16 * 8 + 4..8 + 16 * 8 + 8].try_into().unwrap());
    if len != 0 {
        return len as usize;
    }
    // ( numClusters + 31 ) & ~31, numClusters from the leafs
    let ofs = i32::from_le_bytes(bsp[8 + 4 * 8..8 + 4 * 8 + 4].try_into().unwrap()) as usize;
    let l = i32::from_le_bytes(bsp[8 + 4 * 8 + 4..8 + 4 * 8 + 8].try_into().unwrap()) as usize;
    let mut clusters = 0;
    for i in 0..l / size_of::<dleaf_t>() {
        let c = i32::from_le_bytes(bsp[ofs + i * 48..ofs + i * 48 + 4].try_into().unwrap());
        if c >= clusters {
            clusters = c + 1;
        }
    }
    ((clusters + 31) & !31) as usize
}

/// Loads bsp into both sides from a clear hunk.
fn load_both(name: &str, bsp: Vec<u8>) -> Result<Loaded, TestCaseError> {
    let cname = CString::new(name).unwrap();
    unsafe {
        ref_CM_ClearMap();
        load::CM_ClearMap();
        ref_shim_hunk_clear();
        if name == GENERATED {
            common::put(&common::root("cm"), &format!("baseq3/{name}"), &bsp);
        }
        take_output();
        let mut a: c_int = 0x5555;
        let mut b: c_int = 0x5555;
        ref_CM_LoadMap(cname.as_ptr(), 0, &mut a);
        let oa = take_output();
        let ca = counters_c();
        load::CM_LoadMap(cname.as_ptr(), 0, &mut b);
        let ob = take_output();
        let unresolvable = String::from_utf8_lossy(&oa).contains("CM_GridPlane unresolvable");
        if unresolvable {
            // the C reads before its plane array (see cm/mod.rs)
            stat(7, 1);
            return Err(TestCaseError::reject("CM_GridPlane unresolvable"));
        }
        same!(
            "load output",
            String::from_utf8_lossy(&oa),
            String::from_utf8_lossy(&ob)
        );
        same!("checksum", a, b);
        let _ = ca;
        let vis_len = vis_alloc(&bsp);
        compare_state(vis_len)?;

        // a second load from the client is served from the cache
        ref_CM_LoadMap(cname.as_ptr(), 1, &mut a);
        let oa = take_output();
        load::CM_LoadMap(cname.as_ptr(), 1, &mut b);
        let ob = take_output();
        same!("cached load output", oa, ob);
        same!("cached checksum", a, b);

        // CM_Checksum and CM_LumpChecksum, over the file
        let mut copy = bsp.clone();
        ref_cmod_base = copy.as_mut_ptr();
        load::cmod_base = copy.as_mut_ptr();
        let mut h: dheader_t = std::ptr::read_unaligned(copy.as_ptr() as *const dheader_t);
        same!(
            "CM_Checksum",
            ref_CM_Checksum(addr_of_mut!(h) as *mut c_void),
            load::CM_Checksum(&mut h)
        );
        for l in 0..17 {
            same!(
                "CM_LumpChecksum",
                ref_CM_LumpChecksum(addr_of_mut!(h.lumps[l]) as *mut c_void),
                load::CM_LumpChecksum(&mut h.lumps[l])
            );
        }
        ref_cmod_base = null_mut();
        load::cmod_base = null_mut();

        same!("NumClusters", ref_CM_NumClusters(), load::CM_NumClusters());
        same!(
            "NumInlineModels",
            ref_CM_NumInlineModels(),
            load::CM_NumInlineModels()
        );
        let (ea, eb) = (ref_CM_EntityString(), load::CM_EntityString());
        same!(
            "EntityString",
            std::ffi::CStr::from_ptr(ea).to_bytes(),
            std::ffi::CStr::from_ptr(eb).to_bytes()
        );
        reset_between_cases();
        compare_state(vis_len)?;
        Ok(Loaded {
            name: name.to_string(),
            vis_len,
            bytes: bsp,
        })
    }
}

// ---------------------------------------------------------------------------
// queries

#[derive(Debug, Clone, Copy)]
enum Pos {
    /// a point of the world bounds (fractions, a little outside too)
    World([f32; 3]),
    /// a point in or near a brush's bounds
    Brush(u32, [f32; 3]),
    /// a point in or near a patch's bounds
    Patch(u32, [f32; 3]),
}

#[derive(Debug, Clone, Copy)]
enum Size {
    Point,
    Player,
    Box([f32; 3], [f32; 3]),
}

#[derive(Debug, Clone, Copy)]
enum Model {
    World,
    Inline(u32),
    Box,
    Capsule,
}

#[derive(Debug, Clone, Copy)]
enum End {
    Same,
    Delta([f32; 3]),
    To(Pos),
}

#[derive(Debug, Clone)]
enum Op {
    Trace {
        start: Pos,
        end: End,
        size: Size,
        nulls: bool,
        model: Model,
        mask: i32,
        capsule: bool,
        xf: Option<([f32; 3], [f32; 3])>,
    },
    Contents {
        p: Pos,
        model: Model,
        xf: Option<([f32; 3], [f32; 3])>,
    },
    Leafnum(Pos),
    BoxLeafnums {
        p: Pos,
        half: [f32; 3],
        listsize: i32,
    },
    BoxBrushes {
        p: Pos,
        half: [f32; 3],
        listsize: i32,
    },
    TempBox {
        mins: [f32; 3],
        maxs: [f32; 3],
        capsule: bool,
    },
    ModelBounds(Model),
    Inline(u32),
    Pvs(i32),
    Leaf(u32),
    Portal(u32, u32, bool),
    Connected(i32, i32),
    AreaBits(i32, u8),
    Cvar(u8, u8),
    Draw,
}

fn frac3() -> impl Strategy<Value = [f32; 3]> {
    prop::array::uniform3(
        prop_oneof![8 => -0.05f32..1.05, 1 => Just(0.5f32), 1 => Just(0.0f32), 1 => Just(1.0f32)],
    )
}

fn pos() -> impl Strategy<Value = Pos> {
    prop_oneof![
        3 => frac3().prop_map(Pos::World),
        4 => (any::<u32>(), frac3()).prop_map(|(i, f)| Pos::Brush(i, f)),
        3 => (any::<u32>(), frac3()).prop_map(|(i, f)| Pos::Patch(i, f)),
    ]
}

fn small3(r: f32) -> impl Strategy<Value = [f32; 3]> {
    prop::array::uniform3(
        prop_oneof![4 => -r..r, 1 => Just(0f32), 1 => (-8i32..8).prop_map(|i| i as f32 * 8.0)],
    )
}

fn size() -> impl Strategy<Value = Size> {
    prop_oneof![
        3 => Just(Size::Point),
        3 => Just(Size::Player),
        3 => (prop::array::uniform3(0f32..40.0), prop::array::uniform3(0f32..40.0))
            .prop_map(|(a, b)| Size::Box([-a[0], -a[1], -a[2]], b)),
        1 => (small3(40.0), small3(40.0)).prop_map(|(a, b)| Size::Box(a, b)),
    ]
}

fn model() -> impl Strategy<Value = Model> {
    prop_oneof![
        6 => Just(Model::World),
        3 => any::<u32>().prop_map(Model::Inline),
        2 => Just(Model::Box),
        2 => Just(Model::Capsule),
    ]
}

fn mask() -> impl Strategy<Value = i32> {
    prop_oneof![
        Just(-1),
        Just(1),
        Just(1 | 0x10000 | 0x2000000),
        Just(1 | 0x2000000 | 0x4000000),
        Just(8 | 16 | 32),
        any::<i32>(),
    ]
}

fn xform() -> impl Strategy<Value = Option<([f32; 3], [f32; 3])>> {
    prop_oneof![
        2 => Just(None),
        1 => small3(300.0).prop_map(|o| Some((o, [0.0; 3]))),
        2 => (small3(300.0), prop::array::uniform3(prop_oneof![2 => Just(0f32), 3 => -360f32..360.0, 1 => Just(90f32)]))
            .prop_map(|(o, a)| Some((o, a))),
    ]
}

fn op() -> impl Strategy<Value = Op> {
    let trace = (
        pos(),
        prop_oneof![
            1 => Just(End::Same),
            2 => small3(300.0).prop_map(End::Delta),
            2 => small3(48.0).prop_map(End::Delta),
            3 => pos().prop_map(End::To)
        ],
        size(),
        prop::bool::weighted(0.1),
        model(),
        mask(),
        prop::bool::weighted(0.3),
        xform(),
    )
        .prop_map(
            |(start, end, size, nulls, model, mask, capsule, xf)| Op::Trace {
                start,
                end,
                size,
                nulls,
                model,
                mask,
                capsule,
                xf,
            },
        );
    prop_oneof![
        30 => trace,
        6 => (pos(), model(), prop_oneof![3 => Just(None), 1 => xform()]).prop_map(|(p, model, xf)| Op::Contents { p, model, xf }),
        3 => pos().prop_map(Op::Leafnum),
        2 => (pos(), small3(200.0), 0i32..40).prop_map(|(p, half, listsize)| Op::BoxLeafnums { p, half, listsize }),
        2 => (pos(), small3(200.0), 0i32..40).prop_map(|(p, half, listsize)| Op::BoxBrushes { p, half, listsize }),
        2 => (small3(64.0), prop::array::uniform3(0f32..48.0), prop::bool::weighted(0.4)).prop_map(|(c, h, capsule)| {
            let mins = [c[0] - h[0], c[1] - h[1], c[2] - h[2]];
            let maxs = [c[0] + h[0], c[1] + h[1], c[2] + h[2]];
            Op::TempBox { mins, maxs, capsule }
        }),
        // inverted and flat boxes too
        1 => (small3(64.0), small3(64.0), prop::bool::weighted(0.4))
            .prop_map(|(mins, maxs, capsule)| Op::TempBox { mins, maxs, capsule }),
        1 => model().prop_map(Op::ModelBounds),
        1 => any::<u32>().prop_map(Op::Inline),
        1 => (-2i32..300).prop_map(Op::Pvs),
        1 => any::<u32>().prop_map(Op::Leaf),
        2 => (any::<u32>(), any::<u32>(), any::<bool>()).prop_map(|(a, b, o)| Op::Portal(a, b, o)),
        2 => (-2i32..64, -2i32..64).prop_map(|(a, b)| Op::Connected(a, b)),
        1 => (-1i32..64, any::<u8>()).prop_map(|(a, f)| Op::AreaBits(a, f)),
        2 => (0u8..5, 0u8..3).prop_map(|(w, v)| Op::Cvar(w, v)),
        1 => Just(Op::Draw),
    ]
}

/// What a map offers the queries: its bounds, brushes and patches, read
/// from the Rust side after the load (both sides are equal by then).
struct MapInfo {
    world: [[f32; 3]; 2],
    brushes: Vec<[[f32; 3]; 2]>,
    patches: Vec<[[f32; 3]; 2]>,
    /// each model's bounds and its brushes' bounds
    models: Vec<([[f32; 3]; 2], Vec<[[f32; 3]; 2]>)>,
    num_models: i32,
    num_areas: i32,
    num_leafs: i32,
}

unsafe fn map_info() -> MapInfo {
    let cm = &*addr_of!(load::cm);
    let w = &*cm.cmodels;
    let mut brushes = Vec::new();
    for i in 0..cm.numBrushes as usize {
        brushes.push((*cm.brushes.add(i)).bounds);
    }
    let mut patches = Vec::new();
    for i in 0..cm.numSurfaces as usize {
        let p = *cm.surfaces.add(i);
        if !p.is_null() {
            patches.push((*(*p).pc).bounds);
        }
    }
    // the generated maps' world model is a big fixed box: aim at what is in it
    let mut world = [w.mins, w.maxs];
    if w.mins[0] == -520.0 && !(brushes.is_empty() && patches.is_empty()) {
        world = [[f32::MAX; 3], [f32::MIN; 3]];
        for b in brushes.iter().chain(patches.iter()) {
            for k in 0..3 {
                world[0][k] = world[0][k].min(b[0][k] - 32.0);
                world[1][k] = world[1][k].max(b[1][k] + 32.0);
            }
        }
    }
    let mut models = Vec::new();
    for i in 0..cm.numSubModels as usize {
        let md = &*cm.cmodels.add(i);
        let mut v = Vec::new();
        if i > 0 {
            for k in 0..md.leaf.numLeafBrushes {
                let b = *cm
                    .leafbrushes
                    .wrapping_offset((md.leaf.firstLeafBrush + k) as isize);
                v.push((*cm.brushes.add(b as usize)).bounds);
            }
        }
        models.push(([md.mins, md.maxs], v));
    }
    // the world's own brushes: those no inline model holds
    let mut inline = vec![false; cm.numBrushes as usize];
    for i in 1..cm.numSubModels as usize {
        let md = &*cm.cmodels.add(i);
        for k in 0..md.leaf.numLeafBrushes {
            inline[*cm
                .leafbrushes
                .wrapping_offset((md.leaf.firstLeafBrush + k) as isize)
                as usize] = true;
        }
    }
    if let Some(w) = models.first_mut() {
        w.1 = (0..cm.numBrushes as usize)
            .filter(|&b| !inline[b])
            .map(|b| brushes[b])
            .collect();
    }
    MapInfo {
        models,
        world,
        brushes,
        patches,
        num_models: cm.numSubModels,
        num_areas: cm.numAreas,
        num_leafs: cm.numLeafs,
    }
}

fn lerp(b: &[[f32; 3]; 2], f: [f32; 3], pad: f32) -> [f32; 3] {
    let mut p = [0f32; 3];
    for i in 0..3 {
        // 0 and 1 are the bounds themselves, faces and flat patches
        let pad = if f[i] == 0.0 || f[i] == 1.0 { 0.0 } else { pad };
        let lo = b[0][i] - pad;
        let hi = b[1][i] + pad;
        p[i] = lo + (hi - lo) * f[i];
        // some on whole and half units, where axial planes are
        if f[i] < 0.3 && f[i] > 0.2 {
            p[i] = (p[i] * 2.0).round() / 2.0;
        }
    }
    p
}

fn at(m: &MapInfo, p: Pos) -> [f32; 3] {
    match p {
        Pos::World(f) => lerp(&m.world, f, 0.0),
        Pos::Brush(i, f) if !m.brushes.is_empty() => {
            lerp(&m.brushes[i as usize % m.brushes.len()], f, 4.0)
        }
        Pos::Patch(i, f) if !m.patches.is_empty() => {
            lerp(&m.patches[i as usize % m.patches.len()], f, 20.0)
        }
        Pos::Brush(_, f) | Pos::Patch(_, f) => lerp(&m.world, f, 0.0),
    }
}

/// A position aimed at what model h holds.
fn at_h(m: &MapInfo, p: Pos, h: c_int) -> [f32; 3] {
    // the temporary box as it is now (the same on both sides)
    let bx = unsafe { [load::box_model.mins, load::box_model.maxs] };
    match (p, h) {
        (Pos::World(f) | Pos::Brush(_, f), 254 | 255) if h >= m.num_models => lerp(&bx, f, 8.0),
        (Pos::World(f), h) if h > 0 => lerp(&m.models[h as usize].0, f, 16.0),
        (Pos::Brush(i, f), h) if !m.models[h as usize].1.is_empty() => {
            let b = &m.models[h as usize].1;
            lerp(&b[i as usize % b.len()], f, 4.0)
        }
        _ => at(m, p),
    }
}

fn handle(m: &MapInfo, model: Model) -> c_int {
    match model {
        Model::World => 0,
        Model::Inline(i) if m.num_models > 1 => 1 + (i % (m.num_models - 1) as u32) as c_int,
        Model::Inline(_) => 0,
        Model::Box => 255,
        // CM_ClipHandleToModel takes 254 only from a map with more models
        Model::Capsule if m.num_models > 254 => 254,
        Model::Capsule => 255,
    }
}

/// The result of one call on one side: its bytes and what it printed.
type Outcome = (Vec<u8>, Vec<u8>);

static mut DRAWN: Vec<u8> = Vec::new();

unsafe extern "C" fn record_poly(color: c_int, n: c_int, points: *mut f32) {
    let d = &mut *addr_of_mut!(DRAWN);
    d.extend(color.to_le_bytes());
    d.extend(n.to_le_bytes());
    d.extend(raw(points as *const c_void, n as usize * 12));
}

/// Runs op on one side (c true: the C) and returns its outcome.
unsafe fn run(m: &MapInfo, op: &Op, c: bool) -> Outcome {
    take_output();
    let mut r: Vec<u8> = Vec::new();
    match *op {
        Op::Trace {
            start,
            end,
            size,
            nulls,
            model,
            mask,
            capsule,
            xf,
        } => {
            let h = handle(m, model);
            // moved by the model's origin, so the aim holds
            let o = xf.map_or([0.0; 3], |x| x.0);
            let s = at_h(m, start, h);
            let s = [s[0] + o[0], s[1] + o[1], s[2] + o[2]];
            let e = match end {
                End::Same => s,
                End::Delta(d) => [s[0] + d[0], s[1] + d[1], s[2] + d[2]],
                End::To(p) => {
                    let e = at_h(m, p, h);
                    [e[0] + o[0], e[1] + o[1], e[2] + o[2]]
                }
            };
            let (mut mins, mut maxs) = match size {
                Size::Point => ([0f32; 3], [0f32; 3]),
                Size::Player => ([-15f32, -15.0, -24.0], [15f32, 15.0, 32.0]),
                Size::Box(a, b) => (a, b),
            };
            let (pmins, pmaxs) = if nulls {
                (null_mut(), null_mut())
            } else {
                (mins.as_mut_ptr(), maxs.as_mut_ptr())
            };
            let mut t = [0xa5u8; size_of::<trace_t>()];
            match xf {
                None => {
                    if c {
                        ref_CM_BoxTrace(
                            t.as_mut_ptr() as _,
                            s.as_ptr(),
                            e.as_ptr(),
                            pmins,
                            pmaxs,
                            h,
                            mask,
                            capsule as c_int,
                        );
                    } else {
                        trace::CM_BoxTrace(
                            t.as_mut_ptr() as *mut trace_t,
                            s.as_ptr(),
                            e.as_ptr(),
                            pmins,
                            pmaxs,
                            h,
                            mask,
                            capsule as c_int,
                        );
                    }
                }
                Some((o, a)) => {
                    if c {
                        ref_CM_TransformedBoxTrace(
                            t.as_mut_ptr() as _,
                            s.as_ptr(),
                            e.as_ptr(),
                            pmins,
                            pmaxs,
                            h,
                            mask,
                            o.as_ptr(),
                            a.as_ptr(),
                            capsule as c_int,
                        );
                    } else {
                        trace::CM_TransformedBoxTrace(
                            t.as_mut_ptr() as *mut trace_t,
                            s.as_ptr(),
                            e.as_ptr(),
                            pmins,
                            pmaxs,
                            h,
                            mask,
                            o.as_ptr(),
                            a.as_ptr(),
                            capsule as c_int,
                        );
                    }
                }
            }
            r.extend(t);
        }
        Op::Contents { p, model, xf } => {
            let h = handle(m, model);
            let o = xf.map_or([0.0; 3], |x| x.0);
            let p = at_h(m, p, h);
            let p = [p[0] + o[0], p[1] + o[1], p[2] + o[2]];
            let v = match xf {
                None if c => ref_CM_PointContents(p.as_ptr(), h),
                None => cmtest::CM_PointContents(p.as_ptr(), h),
                Some((o, a)) if c => {
                    ref_CM_TransformedPointContents(p.as_ptr(), h, o.as_ptr(), a.as_ptr())
                }
                Some((o, a)) => {
                    cmtest::CM_TransformedPointContents(p.as_ptr(), h, o.as_ptr(), a.as_ptr())
                }
            };
            r.extend(v.to_le_bytes());
        }
        Op::Leafnum(p) => {
            let p = at(m, p);
            let v = if c {
                ref_CM_PointLeafnum(p.as_ptr())
            } else {
                cmtest::CM_PointLeafnum(p.as_ptr())
            };
            r.extend(v.to_le_bytes());
        }
        Op::BoxLeafnums { p, half, listsize } => {
            let p = at(m, p);
            let mins = [
                p[0] - half[0].abs(),
                p[1] - half[1].abs(),
                p[2] - half[2].abs(),
            ];
            let maxs = [p[0] + half[0], p[1] + half[1], p[2] + half[2]];
            let mut list = [-7 as c_int; 64];
            let mut last: c_int = -9;
            let n = if c {
                ref_CM_BoxLeafnums(
                    mins.as_ptr(),
                    maxs.as_ptr(),
                    list.as_mut_ptr(),
                    listsize,
                    &mut last,
                )
            } else {
                cmtest::CM_BoxLeafnums(
                    mins.as_ptr(),
                    maxs.as_ptr(),
                    list.as_mut_ptr(),
                    listsize,
                    &mut last,
                )
            };
            r.extend(bytes_of(&(n, last, list)));
        }
        Op::BoxBrushes { p, half, listsize } => {
            let p = at(m, p);
            let mins = [
                p[0] - half[0].abs(),
                p[1] - half[1].abs(),
                p[2] - half[2].abs(),
            ];
            let maxs = [p[0] + half[0], p[1] + half[1], p[2] + half[2]];
            let mut list = [null_mut::<c_void>(); 64];
            let n = if c {
                ref_CM_BoxBrushes(mins.as_ptr(), maxs.as_ptr(), list.as_mut_ptr(), listsize)
            } else {
                cmtest::CM_BoxBrushes(
                    mins.as_ptr(),
                    maxs.as_ptr(),
                    list.as_mut_ptr() as *mut *mut cbrush_t,
                    listsize,
                )
            };
            let base = (*(if c { c_side() } else { r_side() }).cm).brushes;
            r.extend(n.to_le_bytes());
            for b in list.iter().take(n.max(0) as usize) {
                r.extend(index_of(*b as *const cbrush_t, base).to_le_bytes());
            }
        }
        Op::TempBox {
            mins,
            maxs,
            capsule,
        } => {
            let h = if c {
                ref_CM_TempBoxModel(mins.as_ptr(), maxs.as_ptr(), capsule as c_int)
            } else {
                load::CM_TempBoxModel(mins.as_ptr(), maxs.as_ptr(), capsule as c_int)
            };
            r.extend(h.to_le_bytes());
        }
        Op::ModelBounds(model) => {
            let h = handle(m, model);
            let mut b = [[0f32; 3]; 2];
            let (lo, hi) = b.split_at_mut(1);
            if c {
                ref_CM_ModelBounds(h, lo[0].as_mut_ptr(), hi[0].as_mut_ptr());
            } else {
                load::CM_ModelBounds(h, lo[0].as_mut_ptr(), hi[0].as_mut_ptr());
            }
            r.extend(bytes_of(&b));
        }
        Op::Inline(i) => {
            let i = (i % m.num_models as u32) as c_int;
            let v = if c {
                ref_CM_InlineModel(i)
            } else {
                load::CM_InlineModel(i)
            };
            r.extend(v.to_le_bytes());
        }
        Op::Pvs(cluster) => {
            let s = if c { c_side() } else { r_side() };
            let p = if c {
                ref_CM_ClusterPVS(cluster)
            } else {
                cmtest::CM_ClusterPVS(cluster)
            };
            let cm = &*s.cm;
            r.extend(index_of(p, cm.visibility).to_le_bytes());
            if cluster >= 0 && cluster < cm.numClusters && cm.vised != 0 {
                r.extend(raw(p as _, cm.clusterBytes.max(0) as usize));
            }
        }
        Op::Leaf(l) => {
            let l = (l % m.num_leafs as u32) as c_int;
            let v = if c {
                (ref_CM_LeafCluster(l), ref_CM_LeafArea(l))
            } else {
                (load::CM_LeafCluster(l), load::CM_LeafArea(l))
            };
            r.extend(bytes_of(&v));
        }
        Op::Portal(a, b, open) => {
            if m.num_areas > 0 {
                let a1 = (a % (m.num_areas as u32 + 1)) as c_int - 1;
                let a2 = (b % (m.num_areas as u32 + 1)) as c_int - 1;
                // closing a portal that is not open is an error
                let s = if c { c_side() } else { r_side() };
                let cm = &*s.cm;
                let ok = open
                    || a1 < 0
                    || a2 < 0
                    || (*cm.areaPortals.add((a2 * cm.numAreas + a1) as usize) > 0
                        && (a1 != a2 || *cm.areaPortals.add((a2 * cm.numAreas + a1) as usize) > 1));
                if ok {
                    if c {
                        ref_CM_AdjustAreaPortalState(a1, a2, open as c_int);
                    } else {
                        cmtest::CM_AdjustAreaPortalState(a1, a2, open as c_int);
                    }
                }
                r.push(ok as u8);
            }
        }
        Op::Connected(a, b) => {
            let a = a.min(m.num_areas - 1);
            let b = b.min(m.num_areas - 1);
            let v = if c {
                ref_CM_AreasConnected(a, b)
            } else {
                cmtest::CM_AreasConnected(a, b)
            };
            r.extend(v.to_le_bytes());
        }
        Op::AreaBits(a, fill) => {
            let a = a.min(m.num_areas - 1);
            let mut buf = [fill; 64];
            let v = if c {
                ref_CM_WriteAreaBits(buf.as_mut_ptr(), a)
            } else {
                cmtest::CM_WriteAreaBits(buf.as_mut_ptr(), a)
            };
            r.extend(v.to_le_bytes());
            r.extend(buf);
        }
        Op::Cvar(w, v) => {
            // set on both sides by the C run; nothing to compare
            if c {
                let name = [
                    "cm_noAreas",
                    "cm_noCurves",
                    "cm_playerCurveClip",
                    "r_debugSurfaceUpdate",
                    "r_debugSurface",
                ][w as usize];
                set_cvar(name, ["0", "1", "2"][v as usize]);
            }
        }
        Op::Draw => {
            (*addr_of_mut!(DRAWN)).clear();
            if c {
                ref_CM_DrawDebugSurface(Some(record_poly));
            } else {
                patch::CM_DrawDebugSurface(Some(record_poly));
            }
            r.extend((*addr_of_mut!(DRAWN)).drain(..));
        }
    }
    (r, take_output())
}

fn check_ops(m: &MapInfo, ops: &[Op], loaded: &Loaded) -> Result<(), TestCaseError> {
    trace_more(&format!(
        "map {} ({} bytes)\n{ops:#?}\n",
        loaded.name,
        loaded.bytes.len()
    ));
    stat(6, 1);
    unsafe {
        reset_between_cases();
        let patch0 = load::c_patch_traces;
        for (i, op) in ops.iter().enumerate() {
            let a = run(m, op, true);
            let b = run(m, op, false);
            match op {
                Op::Trace { .. } => {
                    let t = &b.0;
                    stat(0, 1);
                    stat(
                        1,
                        (f32::from_le_bytes(t[8..12].try_into().unwrap()) < 1.0) as u64,
                    );
                    stat(2, (t[4] != 0) as u64);
                    stat(3, (t[0] != 0) as u64);
                }
                Op::Contents { .. } => stat(5, (b.0 != [0; 4]) as u64),
                _ => {}
            }
            if a != b {
                return Err(TestCaseError::fail(format!(
                    "op {i} {op:?}: C {:?} / {:?} != Rust {:?} / {:?}",
                    a.0,
                    String::from_utf8_lossy(&a.1),
                    b.0,
                    String::from_utf8_lossy(&b.1)
                )));
            }
            same!(format!("counters after op {i}"), counters_c(), counters_r());
        }
        stat(4, load::c_patch_traces.wrapping_sub(patch0) as u64);
    }
    compare_state(loaded.vis_len)
}

// ---------------------------------------------------------------------------
// generated maps

#[derive(Debug, Clone)]
struct BrushSpec {
    min: [i16; 3],
    size: [u8; 3],
    /// eighths added to the bounds
    frac: [u8; 3],
    shader: u8,
    /// slanted planes cutting the box: a direction and where along the box
    cuts: Vec<([i8; 3], u8)>,
}

#[derive(Debug, Clone)]
struct PatchSpec {
    w: u8,
    h: u8,
    base: [i16; 3],
    du: [i8; 3],
    dv: [i8; 3],
    bumps: Vec<i8>,
    frac: bool,
    shader: u8,
}

#[derive(Debug, Clone)]
struct MapSpec {
    shaders: Vec<(i32, i32)>,
    world: Vec<BrushSpec>,
    models: Vec<(Vec<BrushSpec>, u8, u8)>,
    patches: Vec<PatchSpec>,
    planar: u8,
    /// 0: as many models as given; else 255 or 256 models in all
    many_models: u8,
    areas: u8,
    clusters: u8,
    vis: bool,
    depth: u8,
    seed: u64,
}

fn brush_spec() -> impl Strategy<Value = BrushSpec> {
    (
        prop::array::uniform3(-64i16..56),
        prop::array::uniform3(1u8..40),
        prop::array::uniform3(prop_oneof![3 => Just(0u8), 1 => 0u8..8]),
        any::<u8>(),
        prop::collection::vec((prop::array::uniform3(any::<i8>()), any::<u8>()), 0..4),
    )
        .prop_map(|(min, size, frac, shader, cuts)| BrushSpec {
            min,
            size,
            frac,
            shader,
            cuts,
        })
}

fn patch_spec() -> impl Strategy<Value = PatchSpec> {
    (
        prop_oneof![Just(3u8), Just(3u8), Just(5), Just(7)],
        prop_oneof![Just(3u8), Just(3u8), Just(5), Just(7)],
        prop::array::uniform3(-64i16..56),
        prop::array::uniform3(-12i8..12),
        prop::array::uniform3(-12i8..12),
        prop::collection::vec(-5i8..5, 49),
        any::<bool>(),
        any::<u8>(),
    )
        .prop_map(|(w, h, base, du, dv, bumps, frac, shader)| PatchSpec {
            w,
            h,
            base,
            du,
            dv,
            bumps,
            frac,
            shader,
        })
}

fn map_spec() -> impl Strategy<Value = MapSpec> {
    let contents = prop_oneof![
        4 => Just(1i32),
        1 => Just(0x10000),
        1 => Just(32),
        1 => Just(0x2000000),
        1 => Just(1 | 0x8000),
        1 => any::<i32>(),
    ];
    (
        prop::collection::vec((any::<i32>(), contents), 1..5),
        prop::collection::vec(brush_spec(), 0..14),
        prop::collection::vec(
            (
                prop::collection::vec(brush_spec(), 0..3),
                any::<u8>(),
                any::<u8>(),
            ),
            0..4,
        ),
        prop::collection::vec(patch_spec(), 0..4),
        0u8..4,
        prop_oneof![4 => Just(0u8), 2 => Just(255u8), 1 => Just(1u8)],
        (0u8..6, 0u8..12, any::<bool>(), 0u8..9, any::<u64>()),
    )
        .prop_map(
            |(
                shaders,
                world,
                models,
                patches,
                planar,
                many_models,
                (areas, clusters, vis, depth, seed),
            )| {
                MapSpec {
                    shaders,
                    world,
                    models,
                    patches,
                    planar,
                    many_models,
                    areas,
                    clusters,
                    vis,
                    depth,
                    seed,
                }
            },
        )
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.next() % n
        }
    }
}

#[derive(Default)]
struct Bsp {
    shaders: Vec<dshader_t>,
    planes: Vec<dplane_t>,
    nodes: Vec<dnode_t>,
    leafs: Vec<dleaf_t>,
    leafsurfaces: Vec<i32>,
    leafbrushes: Vec<i32>,
    models: Vec<dmodel_t>,
    brushes: Vec<dbrush_t>,
    brushsides: Vec<dbrushside_t>,
    verts: Vec<drawVert_t>,
    surfaces: Vec<dsurface_t>,
    vis: Vec<u8>,
    entities: Vec<u8>,
}

fn plane(b: &mut Bsp, normal: [f32; 3], dist: f32) -> i32 {
    b.planes.push(dplane_t { normal, dist });
    b.planes.len() as i32 - 1
}

/// Adds a brush; returns its bounds.
fn add_brush(b: &mut Bsp, s: &BrushSpec, nshaders: usize) -> [[f32; 3]; 2] {
    let mut mins = [0f32; 3];
    let mut maxs = [0f32; 3];
    for i in 0..3 {
        mins[i] = s.min[i] as f32 * 8.0 + s.frac[i] as f32 / 8.0;
        maxs[i] = mins[i] + s.size[i] as f32 * 8.0 - s.frac[i] as f32 / 16.0;
    }
    let shader = (s.shader as usize % nshaders) as i32;
    let first = b.brushsides.len() as i32;
    for i in 0..6 {
        let axis = i / 2;
        let mut n = [0f32; 3];
        let p = if i & 1 == 0 {
            n[axis] = -1.0;
            plane(b, n, -mins[axis])
        } else {
            n[axis] = 1.0;
            plane(b, n, maxs[axis])
        };
        b.brushsides.push(dbrushside_t {
            planeNum: p,
            shaderNum: shader,
        });
    }
    for &(d, f) in &s.cuts {
        let len = ((d[0] as f64).powi(2) + (d[1] as f64).powi(2) + (d[2] as f64).powi(2)).sqrt();
        if len == 0.0 {
            continue;
        }
        let n = [
            (d[0] as f64 / len) as f32,
            (d[1] as f64 / len) as f32,
            (d[2] as f64 / len) as f32,
        ];
        let t = 0.3 + 0.7 * f as f32 / 255.0;
        let mut p = [0f32; 3];
        for i in 0..3 {
            // a point between the box's center and its corner along n
            let c = (mins[i] + maxs[i]) * 0.5;
            let half = (maxs[i] - mins[i]) * 0.5;
            p[i] = c + half * t * n[i].signum();
        }
        let dist = n[0] * p[0] + n[1] * p[1] + n[2] * p[2];
        let pn = plane(b, n, dist);
        b.brushsides.push(dbrushside_t {
            planeNum: pn,
            shaderNum: (f as usize % nshaders) as i32,
        });
    }
    b.brushes.push(dbrush_t {
        firstSide: first,
        numSides: b.brushsides.len() as i32 - first,
        shaderNum: shader,
    });
    [mins, maxs]
}

/// Adds a patch surface; returns its bounds.
fn add_patch(b: &mut Bsp, s: &PatchSpec, nshaders: usize) -> [[f32; 3]; 2] {
    let first = b.verts.len() as i32;
    let mut bounds = [[f32::MAX; 3], [f32::MIN; 3]];
    for j in 0..s.h as usize {
        for i in 0..s.w as usize {
            let mut p = [0f32; 3];
            for k in 0..3 {
                p[k] = s.base[k] as f32 * 8.0
                    + i as f32 * s.du[k] as f32 * 4.0
                    + j as f32 * s.dv[k] as f32 * 4.0;
                if s.frac {
                    p[k] += 0.375 * (k as f32 + 1.0);
                }
            }
            p[2] += s.bumps[(j * 7 + i) % s.bumps.len()] as f32 * 8.0;
            for k in 0..3 {
                bounds[0][k] = bounds[0][k].min(p[k]);
                bounds[1][k] = bounds[1][k].max(p[k]);
            }
            let mut v: drawVert_t = unsafe { zeroed() };
            v.xyz = p;
            b.verts.push(v);
        }
    }
    let mut surf: dsurface_t = unsafe { zeroed() };
    surf.shaderNum = (s.shader as usize % nshaders) as i32;
    surf.surfaceType = 2; // MST_PATCH
    surf.firstVert = first;
    surf.numVerts = (s.w as i32) * (s.h as i32);
    surf.patchWidth = s.w as i32;
    surf.patchHeight = s.h as i32;
    b.surfaces.push(surf);
    bounds
}

fn on_side(bounds: &[[f32; 3]; 2], n: [f32; 3], dist: f32) -> (bool, bool) {
    let mut front = false;
    let mut back = false;
    for k in 0..8 {
        let c = [
            bounds[k & 1][0],
            bounds[(k >> 1) & 1][1],
            bounds[(k >> 2) & 1][2],
        ];
        let d = n[0] * c[0] + n[1] * c[1] + n[2] * c[2] - dist;
        if d > -2.0 {
            front = true;
        }
        if d < 2.0 {
            back = true;
        }
    }
    (front, back)
}

struct TreeCtx<'a> {
    rng: Rng,
    brush_bounds: &'a [[[f32; 3]; 2]],
    patch_bounds: &'a [(usize, [[f32; 3]; 2])],
    areas: i32,
    clusters: i32,
}

fn build_tree(
    b: &mut Bsp,
    t: &mut TreeCtx,
    brushes: Vec<usize>,
    patches: Vec<usize>,
    depth: u32,
) -> i32 {
    if depth == 0 || (brushes.len() + patches.len() <= 1 && t.rng.below(3) == 0) {
        let cluster = t.rng.below(t.clusters as u64 + 1) as i32 - 1;
        let area = if t.areas == 0 {
            -1
        } else {
            t.rng.below(t.areas as u64 + 1) as i32 - 1
        };
        let mut leaf = dleaf_t {
            cluster,
            area,
            ..Default::default()
        };
        leaf.firstLeafBrush = b.leafbrushes.len() as i32;
        leaf.numLeafBrushes = brushes.len() as i32;
        b.leafbrushes.extend(brushes.iter().map(|&x| x as i32));
        leaf.firstLeafSurface = b.leafsurfaces.len() as i32;
        leaf.numLeafSurfaces = patches.len() as i32;
        b.leafsurfaces
            .extend(patches.iter().map(|&p| t.patch_bounds[p].0 as i32));
        b.leafs.push(leaf);
        return -(b.leafs.len() as i32);
    }
    // a split plane: mostly a brush face, sometimes slanted or negative
    let (n, dist) = match t.rng.below(10) {
        0..=5 => {
            let axis = t.rng.below(3) as usize;
            let coord = if !brushes.is_empty() && t.rng.below(4) != 0 {
                let br = &t.brush_bounds[brushes[t.rng.below(brushes.len() as u64) as usize]];
                br[t.rng.below(2) as usize][axis]
            } else {
                t.rng.below(1024) as f32 - 512.0
            };
            let mut n = [0f32; 3];
            n[axis] = 1.0;
            (n, coord)
        }
        6 => {
            let axis = t.rng.below(3) as usize;
            let mut n = [0f32; 3];
            n[axis] = -1.0;
            (n, t.rng.below(1024) as f32 - 512.0)
        }
        _ => {
            let d = [
                t.rng.below(21) as f64 - 10.0,
                t.rng.below(21) as f64 - 10.0,
                t.rng.below(21) as f64 - 10.0,
            ];
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-9);
            let n = [
                (d[0] / len) as f32,
                (d[1] / len) as f32,
                (d[2] / len) as f32,
            ];
            (n, t.rng.below(800) as f32 - 400.0)
        }
    };
    let p = plane(b, n, dist);
    let mut fb = (Vec::new(), Vec::new());
    let mut fp = (Vec::new(), Vec::new());
    for &x in &brushes {
        let (f, bk) = on_side(&t.brush_bounds[x], n, dist);
        if f {
            fb.0.push(x);
        }
        if bk {
            fb.1.push(x);
        }
    }
    for &x in &patches {
        let (f, bk) = on_side(&t.patch_bounds[x].1, n, dist);
        if f {
            fp.0.push(x);
        }
        if bk {
            fp.1.push(x);
        }
    }
    let node = b.nodes.len();
    b.nodes.push(dnode_t {
        planeNum: p,
        ..Default::default()
    });
    let c0 = build_tree(b, t, fb.0, fp.0, depth - 1);
    let c1 = build_tree(b, t, fb.1, fp.1, depth - 1);
    b.nodes[node].children = [c0, c1];
    node as i32
}

fn push_lump<T>(out: &mut Vec<u8>, header: &mut [i32; 2 + 17 * 2], lump: usize, items: &[T]) {
    while out.len() % 4 != 0 {
        out.push(0);
    }
    header[2 + lump * 2] = out.len() as i32;
    header[2 + lump * 2 + 1] = std::mem::size_of_val(items) as i32;
    out.extend(unsafe {
        std::slice::from_raw_parts(items.as_ptr() as *const u8, std::mem::size_of_val(items))
    });
}

fn build_map(s: &MapSpec) -> Vec<u8> {
    let mut b = Bsp::default();
    for (i, &(surf, contents)) in s.shaders.iter().enumerate() {
        let mut sh: dshader_t = unsafe { zeroed() };
        for (k, c) in format!("textures/gen/{i}").bytes().enumerate() {
            sh.shader[k] = c as c_char;
        }
        sh.surfaceFlags = surf;
        sh.contentFlags = contents;
        b.shaders.push(sh);
    }
    let ns = s.shaders.len();
    let mut bb = Vec::new();
    for w in &s.world {
        bb.push(add_brush(&mut b, w, ns));
    }
    let mut pb = Vec::new();
    let mut rng = Rng(s.seed);
    for (i, p) in s.patches.iter().enumerate() {
        // some planar surfaces among the patches, which CM ignores
        if (i as u8) < s.planar {
            let mut surf: dsurface_t = unsafe { zeroed() };
            surf.surfaceType = [1, 3, 4][i % 3];
            surf.shaderNum = rng.below(ns as u64) as i32;
            b.surfaces.push(surf);
        }
        let bounds = add_patch(&mut b, p, ns);
        pb.push((b.surfaces.len() - 1, bounds));
    }
    let mut t = TreeCtx {
        rng: Rng(s.seed ^ 0x1234),
        brush_bounds: &bb,
        patch_bounds: &pb,
        areas: s.areas as i32,
        clusters: s.clusters as i32,
    };
    let all_b: Vec<usize> = (0..bb.len()).collect();
    let all_p: Vec<usize> = (0..pb.len()).collect();
    let root = build_tree(&mut b, &mut t, all_b, all_p, s.depth as u32 + 1);
    if root < 0 {
        // CM needs a node: one whose children are both that leaf
        let p = plane(&mut b, [0.0, 0.0, 1.0], 0.0);
        b.nodes.push(dnode_t {
            planeNum: p,
            children: [root, root],
            ..Default::default()
        });
    }

    // the world model, then the inline models with their own brushes
    let nworld = b.brushes.len() as i32;
    b.models.push(dmodel_t {
        mins: [-520.0; 3],
        maxs: [520.0; 3],
        firstSurface: 0,
        numSurfaces: b.surfaces.len() as i32,
        firstBrush: 0,
        numBrushes: nworld,
    });
    for (brushes, fs, ns_) in &s.models {
        let first = b.brushes.len() as i32;
        let mut bounds = [[0f32; 3], [0f32; 3]];
        for (k, br) in brushes.iter().enumerate() {
            let x = add_brush(&mut b, br, ns);
            if k == 0 {
                bounds = x;
            }
            for i in 0..3 {
                bounds[0][i] = bounds[0][i].min(x[0][i]);
                bounds[1][i] = bounds[1][i].max(x[1][i]);
            }
        }
        let nsurf = b.surfaces.len() as i32;
        let fs = if nsurf > 0 { *fs as i32 % nsurf } else { 0 };
        let n = if nsurf > 0 {
            *ns_ as i32 % (nsurf - fs + 1)
        } else {
            0
        };
        b.models.push(dmodel_t {
            mins: bounds[0],
            maxs: bounds[1],
            firstSurface: fs,
            numSurfaces: n,
            firstBrush: first,
            numBrushes: brushes.len() as i32,
        });
    }
    if s.many_models != 0 {
        let total = if s.seed & 1 == 0 { 255 } else { 256 };
        while b.models.len() < total {
            let k = b.models.len() as f32;
            b.models.push(dmodel_t {
                mins: [-k, -2.0 * k, -16.0],
                maxs: [k + 1.0, k, 40.0 + k / 4.0],
                ..Default::default()
            });
        }
    }

    // visibility for the clusters the leafs use
    let numclusters = b
        .leafs
        .iter()
        .map(|l| l.cluster + 1)
        .max()
        .unwrap_or(0)
        .max(0);
    if s.vis {
        let bytes = (numclusters + 7) / 8;
        b.vis.extend(numclusters.to_le_bytes());
        b.vis.extend(bytes.to_le_bytes());
        for _ in 0..numclusters * bytes {
            b.vis.push(rng.next() as u8);
        }
    }
    b.entities = b"{\n\"classname\" \"worldspawn\"\n}\n\0".to_vec();

    let mut out = vec![0u8; 8 + 17 * 8];
    let mut header = [0i32; 2 + 17 * 2];
    header[0] = i32::from_le_bytes(*b"IBSP");
    header[1] = 46;
    push_lump(&mut out, &mut header, 0, &b.entities);
    push_lump(&mut out, &mut header, 1, &b.shaders);
    push_lump(&mut out, &mut header, 2, &b.planes);
    push_lump(&mut out, &mut header, 3, &b.nodes);
    push_lump(&mut out, &mut header, 4, &b.leafs);
    push_lump(&mut out, &mut header, 5, &b.leafsurfaces);
    push_lump(&mut out, &mut header, 6, &b.leafbrushes);
    push_lump(&mut out, &mut header, 7, &b.models);
    push_lump(&mut out, &mut header, 8, &b.brushes);
    push_lump(&mut out, &mut header, 9, &b.brushsides);
    push_lump(&mut out, &mut header, 10, &b.verts);
    push_lump::<u8>(&mut out, &mut header, 11, &[]);
    push_lump::<u8>(&mut out, &mut header, 12, &[]);
    push_lump(&mut out, &mut header, 13, &b.surfaces);
    push_lump::<u8>(&mut out, &mut header, 14, &[]);
    push_lump::<u8>(&mut out, &mut header, 15, &[]);
    push_lump(&mut out, &mut header, 16, &b.vis);
    for (i, h) in header.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&h.to_le_bytes());
    }
    out
}

fn check_generated(spec: &MapSpec, ops: &[Op]) -> Result<(), TestCaseError> {
    trace_case(&format!("{spec:#?}\n{ops:#?}\n"));
    let bsp = build_map(spec);
    let loaded = load_both(GENERATED, bsp)?;
    let m = unsafe { map_info() };
    let r = check_ops(&m, ops, &loaded);
    print_stats(100);
    r
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: scale_cases(400),
        max_global_rejects: 100_000,
        ..ProptestConfig::default()
    })]

    #[test]
    fn generated_maps(spec in map_spec(), ops in prop::collection::vec(op(), 1..60)) {
        let _g = lock();
        check_generated(&spec, &ops)?;
    }
}

// ---------------------------------------------------------------------------
// the shipped maps

fn pak0() -> Option<std::path::PathBuf> {
    let paks = std::env::var("Q3H_PAKS").unwrap_or_else(|_| {
        let steam = std::env::var("Q3H_STEAM").unwrap_or_else(|_| {
            format!(
                "{}/snap/steam/common/.local/share/Steam/steamapps/common",
                std::env::var("HOME").unwrap_or_default()
            )
        });
        format!("{steam}/Quake 3 Arena/baseq3")
    });
    let p = std::path::Path::new(&paks).join("pak0.pk3");
    p.exists().then_some(p)
}

/// The maps in pak0.pk3, read with the unzip port.
fn read_maps(pak: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    use qcommon::unzip::*;
    let mut maps = Vec::new();
    let path = CString::new(pak.to_str().unwrap()).unwrap();
    unsafe {
        let z = unzOpen(path.as_ptr());
        assert!(!z.is_null(), "cannot open {}", pak.display());
        let mut r = unzGoToFirstFile(z);
        while r == UNZ_OK {
            let mut info: unz_file_info = zeroed();
            let mut name = [0 as c_char; 256];
            unzGetCurrentFileInfo(
                z,
                &mut info,
                name.as_mut_ptr(),
                256,
                null_mut(),
                0,
                null_mut(),
                0,
            );
            let n = std::ffi::CStr::from_ptr(name.as_ptr())
                .to_string_lossy()
                .into_owned();
            if n.starts_with("maps/") && n.ends_with(".bsp") {
                let mut data = vec![0u8; info.uncompressed_size as usize];
                assert_eq!(unzOpenCurrentFile(z), UNZ_OK);
                let got =
                    unzReadCurrentFile(z, data.as_mut_ptr() as *mut c_void, data.len() as u32);
                assert_eq!(got as usize, data.len(), "{n}");
                unzCloseCurrentFile(z);
                maps.push((n, data));
            }
            r = unzGoToNextFile(z);
        }
        unzClose(z);
    }
    let _: c_ulong = 0;
    maps
}

#[test]
fn shipped_maps() {
    let Some(pak) = pak0() else {
        eprintln!("pak0.pk3 not found (set Q3H_PAKS); skipping the shipped maps");
        return;
    };
    let _g = lock();
    let maps = read_maps(&pak);
    assert!(!maps.is_empty());
    let only = std::env::var("CM_MAP").ok();
    for (name, bytes) in maps {
        if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) {
            continue;
        }
        trace_case(&format!("loading {name}\n"));
        let loaded = match load_both(&name, bytes) {
            Ok(l) => l,
            Err(e) => panic!("{name}: {e}"),
        };
        let m = unsafe { map_info() };
        let mut runner = TestRunner::new(Config {
            cases: scale_cases(150),
            failure_persistence: None,
            ..Config::default()
        });
        let r = runner.run(&prop::collection::vec(op(), 1..80), |ops| {
            check_ops(&m, &ops, &loaded)
        });
        if let Err(e) = r {
            panic!("{name}: {e}");
        }
        eprintln!(
            "{name}: {} brushes, {} patches, {} models: ok",
            m.brushes.len(),
            m.patches.len(),
            m.num_models
        );
        print_stats(1);
    }
}

// ---------------------------------------------------------------------------
// patch collision generation, directly

fn grid() -> impl Strategy<Value = (i32, i32, Vec<[f32; 3]>)> {
    (1usize..6, 1usize..6).prop_flat_map(|(w, h)| {
        let (w, h) = (2 * w + 1, 2 * h + 1);
        (
            prop::collection::vec(
                prop::array::uniform3(prop_oneof![3 => (-64i32..64).prop_map(|i| i as f32 * 4.0), 1 => -300f32..300.0]),
                w * h,
            ),
            0u8..8,
        )
            .prop_map(move |(mut pts, shape)| {
                // beyond 3x3, a perturbed sheet: fully random points need more
                // than MAX_PATCH_PLANES, an error that aborts here
                if w * h > 9 {
                    for j in 0..h {
                        for i in 0..w {
                            let p = pts[j * w + i];
                            pts[j * w + i] = [
                                i as f32 * 32.0 + (p[0] / 32.0).trunc(),
                                j as f32 * 32.0 + (p[1] / 32.0).trunc(),
                                p[2] * 3.0 / (w + h) as f32,
                            ];
                        }
                    }
                }
                // flat, wrapped, degenerate rows and columns, as maps have
                match shape {
                    0 => {
                        for p in pts.iter_mut() {
                            p[2] = 0.0;
                        }
                    }
                    // wrapping a wide sheet folds it into more planes than fit
                    1 if w <= 5 => {
                        for j in 0..h {
                            pts[j * w + w - 1] = pts[j * w];
                        }
                    }
                    2 => {
                        for j in 0..h {
                            pts[j * w + 1] = pts[j * w];
                        }
                    }
                    3 => {
                        for i in 0..w {
                            pts[w + i] = pts[i];
                        }
                    }
                    4 => {
                        // a smooth bump
                        for j in 0..h {
                            for i in 0..w {
                                pts[j * w + i] = [i as f32 * 32.0, j as f32 * 32.0, pts[j * w + i][2] * 0.25];
                            }
                        }
                    }
                    _ => {}
                }
                (w as i32, h as i32, pts)
            })
    })
}

fn check_patch(w: i32, h: i32, pts: &[[f32; 3]]) -> Result<(), TestCaseError> {
    trace_case(&format!("patch {w}x{h} {pts:?}\n"));
    unsafe {
        ref_shim_hunk_clear();
        take_output();
        let mut a = pts.to_vec();
        let mut b = pts.to_vec();
        let pa =
            ref_CM_GeneratePatchCollide(w, h, a.as_mut_ptr() as *mut f32) as *const patchCollide_t;
        let oa = take_output();
        if String::from_utf8_lossy(&oa).contains("unresolvable") {
            return Err(TestCaseError::reject("CM_GridPlane unresolvable"));
        }
        let pb = patch::CM_GeneratePatchCollide(w, h, b.as_mut_ptr() as *mut [f32; 3]);
        let ob = take_output();
        same!(
            "output",
            String::from_utf8_lossy(&oa),
            String::from_utf8_lossy(&ob)
        );
        let (x, y) = (&*pa, &*pb);
        same!("bounds", bytes_of(&x.bounds), bytes_of(&y.bounds));
        same!("numPlanes", x.numPlanes, y.numPlanes);
        same!("numFacets", x.numFacets, y.numFacets);
        same!(
            "planes",
            raw(
                x.planes as _,
                x.numPlanes as usize * size_of::<patchPlane_t>()
            ),
            raw(
                y.planes as _,
                y.numPlanes as usize * size_of::<patchPlane_t>()
            )
        );
        for i in 0..x.numFacets as usize {
            same!(
                format!("facet {i}"),
                bytes_of(&*x.facets.add(i)),
                bytes_of(&*y.facets.add(i))
            );
        }
        same!(
            "c_totalPatchBlocks",
            ref_c_totalPatchBlocks,
            patch::c_totalPatchBlocks
        );
        same!(
            "winding counters",
            [
                ref_c_active_windings,
                ref_c_peak_windings,
                ref_c_winding_allocs,
                ref_c_winding_points
            ],
            [
                polylib::c_active_windings,
                polylib::c_peak_windings,
                polylib::c_winding_allocs,
                polylib::c_winding_points
            ]
        );
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: scale_cases(1500),
        max_global_rejects: 100_000,
        ..ProptestConfig::default()
    })]

    #[test]
    fn patch_collide((w, h, pts) in grid()) {
        let _g = lock();
        check_patch(w, h, &pts)?;
    }
}

// ---------------------------------------------------------------------------
// polylib and the small helpers

unsafe fn winding_bytes(w: *const winding_t) -> Vec<u8> {
    if w.is_null() {
        return vec![0xee];
    }
    raw(w as _, 4 + 12 * (*w).numpoints.max(0) as usize)
}

/// A convex polygon: n points on a circle in the plane, in order.
fn polygon() -> impl Strategy<Value = (Vec<[f32; 3]>, [f32; 3])> {
    (
        3usize..12,
        prop::array::uniform3(-500f32..500.0),
        prop::array::uniform3(-1f32..1.0),
        10f32..800.0,
        any::<u64>(),
        any::<bool>(),
    )
        .prop_map(|(n, c, d, r, seed, rev)| {
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-3);
            let nrm = [d[0] / len, d[1] / len, d[2] / len];
            // a basis in the plane
            let a = if nrm[0].abs() < 0.9 {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            };
            let u = {
                let x = [
                    nrm[1] * a[2] - nrm[2] * a[1],
                    nrm[2] * a[0] - nrm[0] * a[2],
                    nrm[0] * a[1] - nrm[1] * a[0],
                ];
                let l = (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt();
                [x[0] / l, x[1] / l, x[2] / l]
            };
            let v = [
                nrm[1] * u[2] - nrm[2] * u[1],
                nrm[2] * u[0] - nrm[0] * u[2],
                nrm[0] * u[1] - nrm[1] * u[0],
            ];
            let mut rng = Rng(seed);
            let mut pts = Vec::new();
            for k in 0..n {
                let ang = (k as f64 + 0.4 * (rng.below(1000) as f64 / 1000.0))
                    * std::f64::consts::TAU
                    / n as f64;
                let (s, co) = ang.sin_cos();
                let (s, co) = (s as f32 * r, co as f32 * r);
                pts.push([
                    c[0] + u[0] * co + v[0] * s,
                    c[1] + u[1] * co + v[1] * s,
                    c[2] + u[2] * co + v[2] * s,
                ]);
            }
            if rev {
                pts.reverse();
            }
            (pts, nrm)
        })
}

fn unit() -> impl Strategy<Value = [f32; 3]> {
    prop_oneof![
        3 => prop::array::uniform3(-1f32..1.0).prop_map(|d| {
            let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-3);
            [d[0] / l, d[1] / l, d[2] / l]
        }),
        1 => (0usize..3, any::<bool>()).prop_map(|(a, s)| {
            let mut n = [0f32; 3];
            n[a] = if s { 1.0 } else { -1.0 };
            n
        }),
    ]
}

unsafe fn make_winding(c: bool, pts: &[[f32; 3]]) -> *mut c_void {
    let w = if c {
        ref_AllocWinding(pts.len() as c_int)
    } else {
        polylib::AllocWinding(pts.len() as c_int) as *mut c_void
    };
    let wt = w as *mut winding_t;
    (*wt).numpoints = pts.len() as c_int;
    std::ptr::copy_nonoverlapping(pts.as_ptr(), polylib::wp(wt, 0), pts.len());
    w
}

fn check_polylib(
    pts: &[[f32; 3]],
    nrm: [f32; 3],
    cuts: &[([f32; 3], f32, f32)],
    hull_pts: &[[f32; 3]],
) -> Result<(), TestCaseError> {
    trace_case(&format!("polylib {pts:?} {nrm:?} {cuts:?} {hull_pts:?}\n"));
    unsafe {
        take_output();
        let mut res: [Vec<u8>; 2] = [Vec::new(), Vec::new()];
        for (side, c) in [true, false].into_iter().enumerate() {
            let out = &mut res[side];
            let w = make_winding(c, pts);
            let wt = w as *mut winding_t;
            // the shape's own measures
            let mut n = [0f32; 3];
            let mut d = 0f32;
            let mut mins = [0f32; 3];
            let mut maxs = [0f32; 3];
            let mut center = [0f32; 3];
            if c {
                ref_CheckWinding(w);
                ref_WindingPlane(w, n.as_mut_ptr(), &mut d);
                out.extend(ref_WindingArea(w).to_le_bytes());
                ref_WindingBounds(w, mins.as_mut_ptr(), maxs.as_mut_ptr());
                ref_WindingCenter(w, center.as_mut_ptr());
            } else {
                polylib::CheckWinding(wt);
                polylib::WindingPlane(wt, n.as_mut_ptr(), &mut d);
                out.extend(polylib::WindingArea(wt).to_le_bytes());
                polylib::WindingBounds(wt, mins.as_mut_ptr(), maxs.as_mut_ptr());
                polylib::WindingCenter(wt, center.as_mut_ptr());
            }
            out.extend(bytes_of(&(n, d, mins, maxs, center)));
            // reversed and copied
            let r = if c {
                ref_ReverseWinding(w)
            } else {
                polylib::ReverseWinding(wt) as *mut c_void
            };
            out.extend(winding_bytes(r as _));
            let cp = if c {
                ref_CopyWinding(r)
            } else {
                polylib::CopyWinding(r as _) as *mut c_void
            };
            out.extend(winding_bytes(cp as _));
            if c {
                ref_RemoveColinearPoints(cp);
            } else {
                polylib::RemoveColinearPoints(cp as _);
            }
            out.extend(winding_bytes(cp as _));
            // cut by planes, every way polylib has
            let mut cur = cp;
            for &(cn, frac, eps) in cuts {
                let mut cn = cn;
                let dist = cn[0] * center[0] + cn[1] * center[1] + cn[2] * center[2] + frac;
                let side = if c {
                    ref_WindingOnPlaneSide(w, cn.as_mut_ptr(), dist)
                } else {
                    polylib::WindingOnPlaneSide(wt, cn.as_mut_ptr(), dist)
                };
                out.extend(side.to_le_bytes());
                let mut f = null_mut();
                let mut b = null_mut();
                if c {
                    ref_ClipWindingEpsilon(w, cn.as_mut_ptr(), dist, eps, &mut f, &mut b);
                } else {
                    polylib::ClipWindingEpsilon(
                        wt,
                        cn.as_mut_ptr(),
                        dist,
                        eps,
                        &mut f as *mut _ as *mut *mut winding_t,
                        &mut b as *mut _ as *mut *mut winding_t,
                    );
                }
                out.extend(winding_bytes(f as _));
                out.extend(winding_bytes(b as _));
                for x in [f, b] {
                    if !x.is_null() {
                        if c {
                            ref_FreeWinding(x)
                        } else {
                            polylib::FreeWinding(x as _)
                        }
                    }
                }
                if !cur.is_null() {
                    if c {
                        ref_ChopWindingInPlace(&mut cur, cn.as_mut_ptr(), dist, eps);
                    } else {
                        polylib::ChopWindingInPlace(
                            &mut cur as *mut _ as *mut *mut winding_t,
                            cn.as_mut_ptr(),
                            dist,
                            eps,
                        );
                    }
                    out.extend(winding_bytes(cur as _));
                }
                let cw = if c {
                    ref_CopyWinding(w)
                } else {
                    polylib::CopyWinding(wt) as *mut c_void
                };
                let ch = if c {
                    ref_ChopWinding(cw, cn.as_mut_ptr(), dist)
                } else {
                    polylib::ChopWinding(cw as _, cn.as_mut_ptr(), dist) as *mut c_void
                };
                out.extend(winding_bytes(ch as _));
                if !ch.is_null() {
                    if c {
                        ref_FreeWinding(ch)
                    } else {
                        polylib::FreeWinding(ch as _)
                    }
                }
            }
            // a hull of the polygon and some points in its plane
            let mut hull = null_mut();
            let mut nn = nrm;
            for (k, hp) in [pts, hull_pts].into_iter().enumerate() {
                if hp.is_empty() {
                    continue;
                }
                let hw = make_winding(c, hp);
                if c {
                    ref_AddWindingToConvexHull(hw, &mut hull, nn.as_mut_ptr());
                    ref_FreeWinding(hw);
                } else {
                    polylib::AddWindingToConvexHull(
                        hw as _,
                        &mut hull as *mut _ as *mut *mut winding_t,
                        nn.as_mut_ptr(),
                    );
                    polylib::FreeWinding(hw as _);
                }
                out.extend(winding_bytes(hull as _));
                out.push(k as u8);
            }
            // a big base winding chopped down
            let mut bw = if c {
                ref_BaseWindingForPlane(nn.as_mut_ptr(), d)
            } else {
                polylib::BaseWindingForPlane(nn.as_mut_ptr(), d) as *mut c_void
            };
            out.extend(winding_bytes(bw as _));
            for &(cn, frac, _) in cuts {
                let mut cn = cn;
                if bw.is_null() {
                    break;
                }
                if c {
                    ref_ChopWindingInPlace(&mut bw, cn.as_mut_ptr(), frac * 10.0, 0.1);
                } else {
                    polylib::ChopWindingInPlace(
                        &mut bw as *mut _ as *mut *mut winding_t,
                        cn.as_mut_ptr(),
                        frac * 10.0,
                        0.1,
                    );
                }
                out.extend(winding_bytes(bw as _));
            }
            for x in [w, r, cur, hull, bw] {
                if !x.is_null() {
                    if c {
                        ref_FreeWinding(x)
                    } else {
                        polylib::FreeWinding(x as _)
                    }
                }
            }
            out.extend(take_output());
        }
        same!("polylib", res[0], res[1]);
        same!(
            "winding counters",
            [
                ref_c_active_windings,
                ref_c_peak_windings,
                ref_c_winding_allocs,
                ref_c_winding_points,
                ref_c_removed
            ],
            [
                polylib::c_active_windings,
                polylib::c_peak_windings,
                polylib::c_winding_allocs,
                polylib::c_winding_points,
                polylib::c_removed
            ]
        );
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(scale_cases(1500)))]

    #[test]
    fn polylib_windings(
        (pts, nrm) in polygon(),
        cuts in prop::collection::vec((unit(), -300f32..300.0, prop_oneof![Just(0.1f32), Just(0.0f32), 0f32..2.0]), 0..5),
        extra in prop::collection::vec(prop::array::uniform3(-900f32..900.0), 0..6),
        along in prop::collection::vec((any::<u32>(), 1f32..3.0, prop_oneof![Just(0f32), -0.2f32..0.2]), 0..4),
    ) {
        let _g = lock();
        // the extra hull points, projected into the polygon's plane
        let d0 = nrm[0] * pts[0][0] + nrm[1] * pts[0][1] + nrm[2] * pts[0][2];
        let hull_pts: Vec<[f32; 3]> = extra
            .iter()
            .map(|p| {
                let d = nrm[0] * p[0] + nrm[1] * p[1] + nrm[2] * p[2] - d0;
                [p[0] - nrm[0] * d, p[1] - nrm[1] * d, p[2] - nrm[2] * d]
            })
            .collect();
        // and points on (or within a hair of) an edge's line beyond its end,
        // where the hull's epsilons decide
        let mut hull_pts = hull_pts;
        for &(j, t, off) in &along {
            let a = pts[j as usize % pts.len()];
            let b = pts[(j as usize + 1) % pts.len()];
            let e = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let x = [nrm[1] * e[2] - nrm[2] * e[1], nrm[2] * e[0] - nrm[0] * e[2], nrm[0] * e[1] - nrm[1] * e[0]];
            let l = (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt().max(1e-6);
            let k = hull_pts.len().min(j as usize % 3);
            hull_pts.insert(k, [
                a[0] + e[0] * t + x[0] / l * off,
                a[1] + e[1] * t + x[1] / l * off,
                a[2] + e[2] * t + x[2] / l * off,
            ]);
        }
        check_polylib(&pts, nrm, &cuts, &hull_pts)?;
    }

    #[test]
    fn square_root_float(bits in any::<u32>()) {
        let f = f32::from_bits(bits);
        let a = unsafe { ref_SquareRootFloat(f) };
        let b = trace::SquareRootFloat(f);
        prop_assert_eq!(a.to_bits(), b.to_bits());
    }
}

// ---------------------------------------------------------------------------
// the capsule's sphere and cylinder, directly: the map tests reach them only
// through the capsule model (handle 254 with more than 254 submodels), so
// here they get their boundaries: end points one or two ulps either side of
// radius + SURFACE_CLIP_EPSILON, radii just below a power of two, starts on
// the surface.

fn ulps(x: f32, k: i32) -> f32 {
    if x == 0.0 {
        return x;
    }
    f32::from_bits((x.to_bits() as i32 + k) as u32)
}

#[derive(Debug, Clone)]
struct Capsule {
    origin: [f32; 3],
    radius: f32,
    halfheight: f32,
    start: [f32; 3],
    end: [f32; 3],
    fraction: f32,
    model_origin: [f32; 3],
}

fn capsule_case() -> impl Strategy<Value = Capsule> {
    (
        small3(64.0),
        prop_oneof![
            2 => 0.5f32..48.0,
            // an odd number of ulps below a power of two: radius + 0.125
            // crosses into the next binade and rounds in float
            2 => (1i32..7, 0i32..3).prop_map(|(e, k)| ulps((1 << e) as f32, -(2 * k + 1))),
            1 => (1i32..64).prop_map(|i| i as f32),
        ],
        0f32..64.0,
        (
            unit(),
            prop::array::uniform3(-1f32..1.0),
            0u8..4,
            -3i32..4,
            0f32..200.0,
        ),
        prop_oneof![2 => Just(1f32), 1 => 0f32..1.0],
        small3(100.0),
    )
        .prop_map(
            |(origin, radius, halfheight, (dir, other, kind, k, far), fraction, model_origin)| {
                // where the end is: on the sphere's (or cylinder's) epsilon
                // shell give or take k ulps, or anywhere near
                let shell = (radius as f64 + 0.125) as f32;
                let at = |d: [f32; 3], r: f32| {
                    [
                        origin[0] + d[0] * r,
                        origin[1] + d[1] * r,
                        origin[2] + d[2] * r,
                    ]
                };
                let (start, end) = match kind {
                    0 => (at(other, 3.0 * radius + far), at(dir, ulps(shell, k))),
                    1 => (at(dir, ulps(radius, k)), at(other, far)),
                    2 => {
                        // a vertical cylinder's shell: horizontal offset only
                        let h = [dir[0], dir[1], 0.0];
                        let l = (h[0] * h[0] + h[1] * h[1]).sqrt().max(1e-3);
                        let h = [h[0] / l, h[1] / l, other[2] * halfheight];
                        (
                            at(other, 2.0 * radius + far),
                            [
                                origin[0] + h[0] * ulps(shell, k),
                                origin[1] + h[1] * ulps(shell, k),
                                origin[2] + h[2],
                            ],
                        )
                    }
                    _ => (at(other, 2.0 * radius + far), at(dir, -2.0 * radius - far)),
                };
                Capsule {
                    origin,
                    radius,
                    halfheight,
                    start,
                    end,
                    fraction,
                    model_origin,
                }
            },
        )
}

fn check_capsule(c: &Capsule) -> Result<(), TestCaseError> {
    trace_case(&format!("capsule {c:?}\n"));
    let mut out: [Vec<u8>; 2] = [Vec::new(), Vec::new()];
    for (k, cside) in [true, false].into_iter().enumerate() {
        for cyl in [false, true] {
            unsafe {
                let mut tw: traceWork_t = zeroed();
                tw.trace.fraction = c.fraction;
                tw.modelOrigin = c.model_origin;
                let (mut o, mut s, mut e) = (c.origin, c.start, c.end);
                let p = addr_of_mut!(tw);
                match (cside, cyl) {
                    (true, false) => ref_CM_TraceThroughSphere(
                        p as _,
                        o.as_mut_ptr(),
                        c.radius,
                        s.as_mut_ptr(),
                        e.as_mut_ptr(),
                    ),
                    (false, false) => trace::CM_TraceThroughSphere(
                        p,
                        o.as_mut_ptr(),
                        c.radius,
                        s.as_mut_ptr(),
                        e.as_mut_ptr(),
                    ),
                    (true, true) => ref_CM_TraceThroughVerticalCylinder(
                        p as _,
                        o.as_mut_ptr(),
                        c.radius,
                        c.halfheight,
                        s.as_mut_ptr(),
                        e.as_mut_ptr(),
                    ),
                    (false, true) => trace::CM_TraceThroughVerticalCylinder(
                        p,
                        o.as_mut_ptr(),
                        c.radius,
                        c.halfheight,
                        s.as_mut_ptr(),
                        e.as_mut_ptr(),
                    ),
                }
                out[k].extend(bytes_of(&tw));
            }
        }
    }
    same!("sphere / cylinder traceWork", out[0], out[1]);
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(scale_cases(20000)))]

    #[test]
    fn capsule_sphere_cylinder(c in capsule_case()) {
        let _g = lock();
        check_capsule(&c)?;
    }
}

// ---------------------------------------------------------------------------
// one facet plane against a segment, with the start or end exactly on it,
// a clip epsilon away, or anywhere

fn plane_distance() -> impl Strategy<Value = f32> {
    prop_oneof![
        2 => Just(0f32),
        1 => Just(0.125f32),
        1 => Just(-0.125f32),
        1 => (-3i32..4).prop_map(|k| ulps(0.125, k)),
        3 => -64f32..64.0,
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(scale_cases(20000)))]

    #[test]
    fn check_facet_plane(
        n in unit(),
        dist in prop_oneof![Just(0f32), -500f32..500.0],
        d1 in plane_distance(),
        d2 in plane_distance(),
        along in small3(64.0),
        fracs in (prop_oneof![Just(-1f32), -1f32..1.0], prop_oneof![Just(1f32), 0f32..1.0]),
        hit0 in 0i32..2,
    ) {
        let _g = lock();
        trace_case(&format!("facet plane {n:?} {dist} {d1} {d2} {along:?} {fracs:?} {hit0}\n"));
        // start and end at d1 and d2 from the plane, apart along it
        let foot = [n[0] * dist, n[1] * dist, n[2] * dist];
        let s = [foot[0] + n[0] * d1, foot[1] + n[1] * d1, foot[2] + n[2] * d1];
        let e = [foot[0] + n[0] * d2 + along[0], foot[1] + n[1] * d2 + along[1], foot[2] + n[2] * d2 + along[2]];
        let mut res = Vec::new();
        for c in [true, false] {
            let mut plane = [n[0], n[1], n[2], dist];
            let (mut s, mut e) = (s, e);
            let (mut enter, mut leave, mut hit) = (fracs.0, fracs.1, hit0);
            let r = unsafe {
                if c {
                    ref_CM_CheckFacetPlane(plane.as_mut_ptr(), s.as_mut_ptr(), e.as_mut_ptr(), &mut enter, &mut leave, &mut hit)
                } else {
                    patch::CM_CheckFacetPlane(plane.as_mut_ptr(), s.as_mut_ptr(), e.as_mut_ptr(), &mut enter, &mut leave, &mut hit)
                }
            };
            res.push((r, enter.to_bits(), leave.to_bits(), hit));
        }
        prop_assert_eq!(res[0], res[1]);
    }
}
