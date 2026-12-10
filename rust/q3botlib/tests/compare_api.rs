//! The whole botlib through its interface (GetBotLibAPI), port against the
//! C (q3ref-botlib), on every map of pak0.pk3: setup with the shipped bot
//! files, loading the map's .aas, the AAS queries (areas, traces through
//! areas, travel times, route prediction, alternative routes, client
//! movement prediction), and the AI on top (characters, chat, item and
//! weapon weights, goal choice, BotMoveToGoal and the view target, the
//! elementary actions), with the same pseudo-random inputs, the same libc
//! rand() seed and the same import table; every print, allocation and file
//! access is compared too. Skipped without pak0 ($Q3H_PAKS or the Steam
//! install). BOT_MAPS=q3dm1,q3dm2 limits the maps, BOT_QUERIES the number
//! of queries of each kind (default 200).
//!
//! The world is the import table's: empty in `maps` and `recompute`
//! (traces never hit, point contents 0), with the map's entity string from
//! its .bsp; the map's collision map (qcommon's cm) in `world`.

mod common;

use std::ffi::{c_char, c_int, c_void, CString};

use common::*;
use q3botlib::be_interface::BotLib;
use q3botlib::c_abi::{CBotLib, CImport};
use q3botlib::types::*;
use q3ref_botlib as cref;

/// `e->path(args)` of the C's export table, as the `BotLib` method
macro_rules! call {
    ($e:expr, $sub:ident . $f:ident ( $($a:expr),* )) => {
        $e.$f($($a),*)
    };
    ($e:expr, $f:ident ( $($a:expr),* )) => {
        $e.$f($($a),*)
    };
}

const CONTENTS_LAVA: c_int = 8;
const CONTENTS_SLIME: c_int = 16;

extern "C" {
    static mut ref_aasworld: aas_t;
    static mut ref_itemconfig: *mut itemconfig_t;
    fn srand(seed: u32);
}

/// libc's clock(), which both libraries' Sys_MilliSeconds read, stopped:
/// the reachability calculation's time limit per frame never triggers, so
/// both do the same work per frame.
#[no_mangle]
pub extern "C" fn clock() -> std::ffi::c_long {
    0
}

/// xorshift, for the queries
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as u32
    }
    fn below(&mut self, n: i32) -> i32 {
        if n <= 0 {
            0
        } else {
            (self.next() % n as u32) as i32
        }
    }
    fn f(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * (self.next() % 10001) as f32 / 10000.0
    }
}

static mut ENTITIES: Vec<u8> = Vec::new();

/// The map's items as the game's entities: the BSP entities whose
/// classname the item config (the port's or the C's, as loaded) knows, at
/// their origin, with its model index.
unsafe fn item_entities(port: bool) -> Vec<([f32; 3], c_int)> {
    let ic = if port { q3botlib::be_ai_goal::itemconfig } else { ref_itemconfig };
    if ic.is_null() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&*std::ptr::addr_of!(ENTITIES)).into_owned();
    let mut out = Vec::new();
    for block in text.split('{').skip(1) {
        let block = block.split('}').next().unwrap_or("");
        let q: Vec<&str> = block.split('"').collect();
        let mut classname = "";
        let mut origin = None;
        for kv in q.chunks(4) {
            if kv.len() < 4 {
                break;
            }
            match kv[1] {
                "classname" => classname = kv[3],
                "origin" => {
                    let v: Vec<f32> = kv[3].split_whitespace().filter_map(|x| x.parse().ok()).collect();
                    if v.len() == 3 {
                        origin = Some([v[0], v[1], v[2]]);
                    }
                }
                _ => {}
            }
        }
        let Some(origin) = origin else { continue };
        for i in 0..(*ic).numiteminfo as usize {
            let ii = &*(*ic).iteminfo.add(i);
            if carray(&ii.classname) == classname {
                out.push((origin, ii.modelindex));
                break;
            }
        }
    }
    out
}

/// Item weights for every item, 50 and no balance range, so that they tie.
const TIE_WEIGHTS: &str = "\
weight \"item_armor_shard\" { return 50; }
weight \"item_armor_combat\" { return 50; }
weight \"item_armor_body\" { return 50; }
weight \"item_health_small\" { return 50; }
weight \"item_health\" { return 50; }
weight \"item_health_large\" { return 50; }
weight \"item_health_mega\" { return 50; }
weight \"weapon_shotgun\" { return 50; }
weight \"weapon_machinegun\" { return 50; }
weight \"weapon_grenadelauncher\" { return 50; }
weight \"weapon_rocketlauncher\" { return 50; }
weight \"weapon_lightning\" { return 50; }
weight \"weapon_railgun\" { return 50; }
weight \"weapon_plasmagun\" { return 50; }
weight \"weapon_bfg\" { return 50; }
weight \"ammo_shells\" { return 50; }
weight \"ammo_bullets\" { return 50; }
weight \"ammo_grenades\" { return 50; }
weight \"ammo_cells\" { return 50; }
weight \"ammo_lightning\" { return 50; }
weight \"ammo_rockets\" { return 50; }
weight \"ammo_slugs\" { return 50; }
weight \"ammo_bfg\" { return 50; }
weight \"holdable_teleporter\" { return 50; }
weight \"holdable_medkit\" { return 50; }
weight \"item_quad\" { return 50; }
weight \"item_enviro\" { return 50; }
weight \"item_haste\" { return 50; }
weight \"item_invisibility\" { return 50; }
weight \"item_regen\" { return 50; }
weight \"item_flight\" { return 50; }
";

/// Appends to ENTITIES a twin of the map's first item entity, 4 units
/// along x: two items of one kind in one goal area.
unsafe fn twin_first_item() {
    let ents = &mut *std::ptr::addr_of_mut!(ENTITIES);
    let text = String::from_utf8_lossy(&ents[..ents.len().saturating_sub(1)]).into_owned();
    for block in text.split('{').skip(1) {
        let block = block.split('}').next().unwrap_or("");
        let q: Vec<&str> = block.split('"').collect();
        let (mut classname, mut origin) = ("", "");
        for kv in q.chunks(4).filter(|kv| kv.len() == 4) {
            match kv[1] {
                "classname" => classname = kv[3],
                "origin" => origin = kv[3],
                _ => {}
            }
        }
        if !(classname.starts_with("item_") || classname.starts_with("ammo_") || classname.starts_with("weapon_")) {
            continue;
        }
        let v: Vec<f32> = origin.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if v.len() != 3 {
            continue;
        }
        let twin = format!(
            "{{\n\"classname\" \"{classname}\"\n\"origin\" \"{} {} {}\"\n}}\n",
            v[0] + 4.0,
            v[1],
            v[2]
        );
        ents.pop();
        ents.extend_from_slice(twin.as_bytes());
        ents.push(0);
        return;
    }
}

/// Links the items as entities 100... for this frame (the frame start
/// invalidates every entity), and lets the goal AI match them to its level
/// items, as the game does every frame.
unsafe fn update_items(e: &dyn BotLib, items: &[([f32; 3], c_int)]) {
    for (i, (o, m)) in items.iter().enumerate() {
        let mut st: bot_entitystate_t = std::mem::zeroed();
        st.type_ = 2; // ET_ITEM
        st.origin = *o;
        st.old_origin = *o;
        st.mins = [-15.0, -15.0, -15.0];
        st.maxs = [15.0, 15.0, 15.0];
        st.groundent = 1022; // ENTITYNUM_WORLD
        st.modelindex = *m;
        call!(e, BotLibUpdateEntity(100 + i as c_int, &mut st));
    }
    call!(e, ai.BotUpdateEntityItems());
}

/// Whether the import table's world is the map's collision map (see
/// `world`) rather than empty.
static mut WORLD: bool = false;

/// The world of the engine's sv_bot.c, without entities, on qcommon's
/// collision map (rust/qcommon/src/cm) with the map's .bsp loaded by
/// CM_LoadMap through qcommon's file system, as qcommon's compare_cm sets
/// them up: Trace as SV_Trace (CM_BoxTrace, the world entity when it hits)
/// copied into a bsp_trace_t as BotImport_Trace does, PointContents as
/// SV_PointContents, inPVS as SV_inPVS, BSPModelMinsMaxsOrigin as
/// BotImport_BSPModelMinsMaxsOrigin. Both libraries get the same functions.
mod world {
    use std::ffi::{c_int, CString};
    use std::path::PathBuf;

    use q3botlib::types::bsp_trace_t;
    use qcommon::cm::{load, test as cmtest, trace as cmtrace};

    const ENTITYNUM_NONE: c_int = 1023;
    const ENTITYNUM_WORLD: c_int = 1022;

    static FS: std::sync::Once = std::sync::Once::new();

    fn root() -> PathBuf {
        std::env::temp_dir().join(format!("q3botworld-{}", std::process::id()))
    }

    unsafe fn set(name: &str, value: &str) {
        let (n, v) = (CString::new(name).unwrap(), CString::new(value).unwrap());
        qcommon::cvar::Cvar_Set(n.as_ptr(), v.as_ptr());
    }

    /// qcommon's cvars, commands and file system, once, on a tree with a
    /// link to pak0.pk3.
    unsafe fn fs_up(pak: &std::path::Path) {
        FS.call_once(|| {
            qcommon::cvar::reset_for_tests();
            qcommon::cmd::reset_for_tests();
            qcommon::cmd::Cbuf_Init();
            q3ref::ref_shim_set_running(0, 0);
            qcommon::cmd::Cmd_Init();
            qcommon::cvar::Cvar_Init();
            qcommon::files::reset_for_tests();
            let r = root();
            let _ = std::fs::remove_dir_all(&r);
            std::fs::create_dir_all(r.join("baseq3")).unwrap();
            std::os::unix::fs::symlink(pak, r.join("baseq3/pak0.pk3")).unwrap();
            std::fs::write(r.join("baseq3/default.cfg"), b"// default\n").unwrap();
            set("fs_basepath", &r.display().to_string());
            set("fs_homepath", &r.display().to_string());
            q3ref::ref_shim_set_fully_initialized(0);
            qcommon::files::FS_InitFilesystem();
        });
    }

    /// Loads maps/<map>.bsp into the collision map, from a clear hunk.
    pub unsafe fn load_map(pak: &std::path::Path, map: &str) {
        fs_up(pak);
        load::CM_ClearMap();
        q3ref::ref_shim_hunk_clear();
        let name = CString::new(format!("maps/{map}.bsp")).unwrap();
        let mut checksum: c_int = 0;
        load::CM_LoadMap(name.as_ptr(), 0, &mut checksum);
        let mut buf = vec![0 as std::ffi::c_char; 1 << 16];
        q3ref::ref_shim_take_output(buf.as_mut_ptr(), buf.len() as c_int);
    }

    pub unsafe extern "C" fn trace(
        bt: *mut bsp_trace_t,
        start: *mut f32,
        mins: *mut f32,
        maxs: *mut f32,
        end: *mut f32,
        _passent: c_int,
        contentmask: c_int,
    ) {
        let mut zero = [0f32; 3];
        let mins = if mins.is_null() { zero.as_mut_ptr() } else { mins };
        let mut zero2 = [0f32; 3];
        let maxs = if maxs.is_null() { zero2.as_mut_ptr() } else { maxs };
        let mut t: qcommon::sys::trace_t = std::mem::zeroed();
        cmtrace::CM_BoxTrace(&mut t, start, end, mins, maxs, 0, contentmask, 0);
        t.entityNum = if t.fraction != 1.0 { ENTITYNUM_WORLD } else { ENTITYNUM_NONE };
        *bt = std::mem::zeroed();
        (*bt).allsolid = t.allsolid as _;
        (*bt).startsolid = t.startsolid as _;
        (*bt).fraction = t.fraction;
        (*bt).endpos = t.endpos;
        (*bt).plane.dist = t.plane.dist;
        (*bt).plane.normal = t.plane.normal;
        (*bt).plane.signbits = t.plane.signbits;
        (*bt).plane.type_ = t.plane.type_;
        (*bt).surface.value = t.surfaceFlags;
        (*bt).ent = t.entityNum;
    }

    pub unsafe extern "C" fn point_contents(p: *mut f32) -> c_int {
        cmtest::CM_PointContents(p, 0)
    }

    pub unsafe extern "C" fn in_pvs(p1: *mut f32, p2: *mut f32) -> c_int {
        let leaf = cmtest::CM_PointLeafnum(p1);
        let cluster = load::CM_LeafCluster(leaf);
        let area1 = load::CM_LeafArea(leaf);
        let mask = cmtest::CM_ClusterPVS(cluster);
        let leaf = cmtest::CM_PointLeafnum(p2);
        let cluster = load::CM_LeafCluster(leaf);
        let area2 = load::CM_LeafArea(leaf);
        if !mask.is_null() && *mask.offset((cluster >> 3) as isize) & (1 << (cluster & 7)) == 0 {
            return 0;
        }
        if cmtest::CM_AreasConnected(area1, area2) == 0 {
            return 0;
        }
        1
    }

    pub unsafe extern "C" fn model_mins_maxs_origin(
        modelnum: c_int,
        angles: *mut f32,
        outmins: *mut f32,
        outmaxs: *mut f32,
        origin: *mut f32,
    ) {
        let h = load::CM_InlineModel(modelnum);
        let mut mins = [0f32; 3];
        let mut maxs = [0f32; 3];
        load::CM_ModelBounds(h, mins.as_mut_ptr(), maxs.as_mut_ptr());
        //if the model is rotated
        if *angles != 0.0 || *angles.add(1) != 0.0 || *angles.add(2) != 0.0 {
            // expand for rotation
            let max = q3shared::q_math::RadiusFromBounds(mins.as_ptr(), maxs.as_ptr());
            for i in 0..3 {
                mins[i] = -max;
                maxs[i] = max;
            }
        }
        if !outmins.is_null() {
            std::ptr::copy_nonoverlapping(mins.as_ptr(), outmins, 3);
        }
        if !outmaxs.is_null() {
            std::ptr::copy_nonoverlapping(maxs.as_ptr(), outmaxs, 3);
        }
        if !origin.is_null() {
            std::ptr::write_bytes(origin, 0, 3);
        }
    }
}

unsafe extern "C" fn entity_data() -> *mut c_char {
    (*std::ptr::addr_of_mut!(ENTITIES)).as_mut_ptr() as *mut c_char
}

/// The entity lump (lump 0) of a Quake III .bsp.
fn bsp_entities(bsp: &[u8]) -> Vec<u8> {
    let r = |o: usize| u32::from_le_bytes([bsp[o], bsp[o + 1], bsp[o + 2], bsp[o + 3]]) as usize;
    let (ofs, len) = (r(8), r(12));
    let mut e = bsp[ofs..ofs + len].to_vec();
    while e.last() == Some(&0) {
        e.pop();
    }
    e.push(0);
    e
}

/// One side's botlib, both behind the Rust interface: the port's with the
/// test imports through the C-table adapter, the C's export table through
/// the other.
unsafe fn export(port: bool) -> &'static dyn BotLib {
    let mut imp: botlib_import_t = std::mem::zeroed();
    cref::bt_default_import(&mut imp as *mut _ as *mut c_void);
    imp.BSPEntityData = Some(entity_data);
    if WORLD {
        imp.Trace = Some(world::trace);
        imp.PointContents = Some(world::point_contents);
        imp.inPVS = Some(world::in_pvs);
        imp.BSPModelMinsMaxsOrigin = Some(world::model_mins_maxs_origin);
    }
    if port {
        let imp: &'static CImport = Box::leak(Box::new(CImport(imp)));
        q3botlib::be_interface::GetBotLibAPI(BOTLIB_API_VERSION, imp).expect("GetBotLibAPI")
    } else {
        let e = cref::ref_GetBotLibAPI(BOTLIB_API_VERSION, &mut imp as *mut _ as *mut c_void) as *mut botlib_export_t;
        assert!(!e.is_null());
        Box::leak(Box::new(CBotLib(e)))
    }
}

unsafe fn aasworld(port: bool) -> *mut aas_t {
    if port {
        std::ptr::addr_of_mut!(q3botlib::be_aas_main::aasworld)
    } else {
        std::ptr::addr_of_mut!(ref_aasworld)
    }
}

fn v3(v: &[f32]) -> String {
    format!("({:08x} {:08x} {:08x})", v[0].to_bits(), v[1].to_bits(), v[2].to_bits())
}

fn bytes<T>(t: &T) -> String {
    let b = unsafe { std::slice::from_raw_parts(t as *const T as *const u8, std::mem::size_of::<T>()) };
    let mut s = String::with_capacity(b.len() * 2);
    for x in b {
        s.push_str(&format!("{x:02x}"));
    }
    s
}

fn crc32(d: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in d {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xedb8_8320 } else { c >> 1 };
        }
    }
    !c
}

fn queries() -> i32 {
    std::env::var("BOT_QUERIES").ok().and_then(|s| s.parse().ok()).unwrap_or(200)
}

/// Builds the event log of one library's run on one map.
struct Run {
    ev: Vec<String>,
}
impl Run {
    fn push(&mut self, s: String) {
        let out = unsafe { take_output() };
        self.ev.push(format!("{s} | {out}"));
    }
}


/// The BSP checksum an .aas file was made for (its header after the
/// version is scrambled by AAS_DData in version 5), which the server sets
/// as sv_mapChecksum.
fn aas_checksum(aas: &[u8]) -> i32 {
    let version = i32::from_le_bytes([aas[4], aas[5], aas[6], aas[7]]);
    let mut b = [aas[8], aas[9], aas[10], aas[11]];
    if version == 5 {
        for (i, x) in b.iter_mut().enumerate() {
            *x ^= (i as u8).wrapping_mul(119);
        }
    }
    i32::from_le_bytes(b)
}

unsafe fn run_map(port: bool, map: &str, checksum: i32, seed: u64, recompute: bool) -> Vec<String> {
    let mut r = Run { ev: Vec::new() };
    let e = export(port);
    let set = |n: &str, v: &str| {
        let (n, v) = (cstr(n), cstr(v));
        call!(e, BotLibVarSet(n.as_ptr() as _, v.as_ptr() as _));
    };
    set("bot_developer", "0");
    set("maxclients", "16");
    let force = if recompute { "1" } else { "0" };
    set("forceclustering", force);
    set("forcereachability", force);
    set("forcewrite", force);
    set("nochat", "0");
    set("sv_mapChecksum", &checksum.to_string());
    r.push("vars".into());
    srand(1);
    let ret = call!(e, BotLibSetup());
    r.push(format!("setup {ret}"));
    let cmap = cstr(map);
    let ret = call!(e, BotLibLoadMap(cmap.as_ptr()));
    r.push(format!("loadmap {ret}"));
    for i in 0..if recompute { 5000 } else { 4 } {
        let ret = call!(e, BotLibStartFrame(i as f32 * 0.1));
        let init = call!(e, aas.AAS_Initialized());
        r.push(format!("frame {ret} init {init}"));
        if recompute && init != 0 {
            break;
        }
    }
    if recompute {
        // the .aas written, and the routing cache saved
        let mut len = 0;
        let name = cstr(&format!("maps/{map}.aas"));
        let d = cref::bt_vfs_get(name.as_ptr(), &mut len);
        let data = if d.is_null() { &[][..] } else { std::slice::from_raw_parts(d as *const u8, len as usize) };
        r.push(format!("written aas {len} crc {:08x}", crc32(data)));
        set("saveroutingcache", "1");
        call!(e, BotLibStartFrame(600.0));
        let name = cstr(&format!("maps/{map}.rcd"));
        let d = cref::bt_vfs_get(name.as_ptr(), &mut len);
        let data = if d.is_null() { &[][..] } else { std::slice::from_raw_parts(d as *const u8, len as usize) };
        r.push(format!("written rcd {len} crc {:08x}", crc32(data)));
        // (the C misreads route caches, see be_aas_route.rs: not read back)
        cref::bt_vfs_remove(name.as_ptr());
    }
    let w = aasworld(port);
    let numareas = (*w).numareas;
    // the loaded world's counts (state only; the area count shows in the
    // AAS_AreaInfo events below)
    if state() {
        r.push(format!(
            "aas: areas {} faces {} reach {} clusters {} portals {}",
            numareas,
            (*w).numfaces,
            (*w).reachabilitysize,
            (*w).numclusters,
            (*w).numportals
        ));
    }
    if numareas <= 1 {
        return r.ev;
    }
    unclustered_goal(&mut r, port, e);
    let mut rng = Rng(seed);
    let n = queries();
    let mut centers: Vec<[f32; 3]> = Vec::new();
    let mut accepted = 0;
    for a in 1..numareas {
        let mut info: aas_areainfo_t = std::mem::zeroed();
        let ok = call!(e, aas.AAS_AreaInfo(a, &mut info));
        accepted += ok;
        centers.push(info.center);
        if a % 37 == 1 {
            r.push(format!("areainfo {a} {ok} {}", bytes(&info)));
        }
    }
    // the number of areas the interface answers for (one past the last
    // is refused, with a print)
    let mut info: aas_areainfo_t = std::mem::zeroed();
    accepted += call!(e, aas.AAS_AreaInfo(numareas, &mut info));
    r.push(format!("areas answered {accepted}"));
    let area = |rng: &mut Rng| 1 + rng.below(numareas - 1);
    let tfl = |rng: &mut Rng| match rng.below(4) {
        0 => TFL_DEFAULT,
        1 => TFL_DEFAULT | TFL_ROCKETJUMP,
        2 => TFL_WALK | TFL_AIR,
        _ => TFL_DEFAULT & !TFL_JUMPPAD,
    };
    for _ in 0..n {
        let (a, b) = (area(&mut rng), area(&mut rng));
        let mut pa = centers[(a - 1) as usize];
        let mut pb = centers[(b - 1) as usize];
        let jitter = [rng.f(-64.0, 64.0), rng.f(-64.0, 64.0), rng.f(-64.0, 64.0)];
        let mut pj = [pa[0] + jitter[0], pa[1] + jitter[1], pa[2] + jitter[2]];
        let tf = tfl(&mut rng);
        let pan = call!(e, aas.AAS_PointAreaNum(pj.as_mut_ptr()));
        // in a cluster portal area the C indexes before its portal array
        // (see be_aas_sample.rs): not compared there
        let portal = pan > 0 && (*(*w).areasettings.add(pan as usize)).cluster < 0;
        let pri = if portal { 0 } else { call!(e, aas.AAS_PointReachabilityAreaIndex(pj.as_mut_ptr())) };
        let mut areas = [0 as c_int; 32];
        let mut points = [[0f32; 3]; 32];
        let nt = call!(e, aas.AAS_TraceAreas(pa.as_mut_ptr(), pb.as_mut_ptr(), areas.as_mut_ptr(), points.as_mut_ptr(), 32));
        let tt = call!(e, aas.AAS_AreaTravelTimeToGoalArea(a, pa.as_mut_ptr(), b, tf));
        let mut mins = [pj[0] - 40.0, pj[1] - 40.0, pj[2] - 40.0];
        let mut maxs = [pj[0] + 40.0, pj[1] + 40.0, pj[2] + 40.0];
        let mut bareas = [0 as c_int; 16];
        let nb = call!(e, aas.AAS_BBoxAreas(mins.as_mut_ptr(), maxs.as_mut_ptr(), bareas.as_mut_ptr(), 16));
        r.push(format!(
            "q {a} {b} {} pan {pan} pri {pri} trace {nt} {:?} {} tt {tt} bbox {nb} {:?}",
            v3(&pj),
            &areas[..nt.clamp(0, 32) as usize],
            points[..nt.clamp(0, 32) as usize].iter().map(|p| v3(p)).collect::<String>(),
            &bareas[..nb.clamp(0, 16) as usize]
        ));
        let mut route: aas_predictroute_t = std::mem::zeroed();
        let ok = call!(
            e,
            aas.AAS_PredictRoute(&mut route, a, pa.as_mut_ptr(), b, tf, 100 + rng.below(400), 2000 + rng.below(4000), RSE_NOROUTE | RSE_USETRAVELTYPE | RSE_ENTERCONTENTS, CONTENTS_LAVA | CONTENTS_SLIME, TFL_JUMPPAD, 0)
        );
        r.push(format!("route {ok} {}", bytes(&route)));
        if rng.below(4) == 0 {
            let mut alt: [aas_altroutegoal_t; 8] = std::mem::zeroed();
            let na = call!(e, aas.AAS_AlternativeRouteGoals(pa.as_mut_ptr(), a, pb.as_mut_ptr(), b, tf, alt.as_mut_ptr(), 8, ALTROUTEGOAL_ALL));
            r.push(format!("alt {na} {}", bytes(&alt)));
        }
        let mut mv: aas_clientmove_t = std::mem::zeroed();
        let mut vel = [rng.f(-300.0, 300.0), rng.f(-300.0, 300.0), rng.f(-100.0, 300.0)];
        let mut cmd = [rng.f(-400.0, 400.0), rng.f(-400.0, 400.0), [0.0, 0.0, 200.0][rng.below(3) as usize]];
        let ok = call!(
            e,
            aas.AAS_PredictClientMovement(&mut mv, -1, pj.as_mut_ptr(), PRESENCE_NORMAL, rng.below(2), vel.as_mut_ptr(), cmd.as_mut_ptr(), 2 + rng.below(4), 10 + rng.below(30), 0.1, SE_HITGROUND | SE_ENTERWATER | SE_GAP | SE_TOUCHJUMPPAD | SE_ENTERAREA, b, 0)
        );
        r.push(format!("move {ok} {}", bytes(&mv)));
        let _ = &mut pb;
    }
    // the AI
    let ws = call!(e, ai.BotAllocWeaponState());
    let gs = call!(e, ai.BotAllocGoalState(1));
    let ms = call!(e, ai.BotAllocMoveState());
    let cs = call!(e, ai.BotAllocChatState());
    r.push(format!("alloc {ws} {gs} {ms} {cs}"));
    for (i, bot) in ["sarge", "anarki", "xaero", "major"].iter().enumerate() {
        let f = cstr(&format!("bots/{bot}_c.c"));
        let ch = call!(e, ai.BotLoadCharacter(f.as_ptr() as _, 1.0 + i as f32));
        let mut s = format!("char {bot} {ch}");
        if ch != 0 {
            for c in 0..48 {
                let mut buf = [0 as c_char; 128];
                call!(e, ai.Characteristic_String(ch, c, buf.as_mut_ptr(), 128));
                s += &format!(
                    " [{c}: {:08x} {} {}]",
                    call!(e, ai.Characteristic_BFloat(ch, c, 0.0, 1.0)).to_bits(),
                    call!(e, ai.Characteristic_BInteger(ch, c, 0, 10)),
                    carray(&buf)
                );
            }
        }
        r.push(s);
        if i == 0 {
            let wf = cstr(&format!("bots/{bot}_w.c"));
            let itf = cstr(&format!("bots/{bot}_i.c"));
            let tf = cstr(&format!("bots/{bot}_t.c"));
            let wr = call!(e, ai.BotLoadWeaponWeights(ws, wf.as_ptr() as _));
            let ir = call!(e, ai.BotLoadItemWeights(gs, itf.as_ptr() as _));
            let cr = call!(e, ai.BotLoadChatFile(cs, tf.as_ptr() as _, c"sarge".as_ptr() as _));
            r.push(format!("weights {wr} {ir} chat {cr}"));
        }
    }
    let mut inv = [0 as c_int; 256];
    for q in 0..n / 4 {
        // the first inventory empty: every weapon weighs 0, a tie
        for x in inv.iter_mut().take(64) {
            *x = if q == 0 { 0 } else { rng.below(4) * rng.below(50) };
        }
        let w = call!(e, ai.BotChooseBestFightWeapon(ws, inv.as_mut_ptr()));
        let mut wi: weaponinfo_t = std::mem::zeroed();
        call!(e, ai.BotGetWeaponInfo(ws, w, &mut wi));
        r.push(format!("weapon {w} {}", bytes(&wi)));
    }
    // goals and moving to them
    let items = if WORLD { item_entities(port) } else { Vec::new() };
    r.push(format!("item entities {}", items.len()));
    let mut init: bot_initmove_t = std::mem::zeroed();
    for k in 0..n / 4 {
        let a = area(&mut rng);
        let mut org = centers[(a - 1) as usize];
        org[2] += 24.0;
        let time = 10.0 + k as f32 * 0.1;
        call!(e, BotLibStartFrame(time));
        if WORLD {
            update_items(e, &items);
        }
        let ltg = call!(e, ai.BotChooseLTGItem(gs, org.as_mut_ptr(), inv.as_mut_ptr(), TFL_DEFAULT));
        let mut goal: bot_goal_t = std::mem::zeroed();
        let top = call!(e, ai.BotGetTopGoal(gs, &mut goal));
        let nbg = call!(e, ai.BotChooseNBGItem(gs, org.as_mut_ptr(), inv.as_mut_ptr(), TFL_DEFAULT, &mut goal, 400.0));
        r.push(format!("goal {ltg} {top} {nbg} {}", bytes(&goal)));
        if top == 0 {
            // a goal of our own: another area's center
            let b = area(&mut rng);
            goal.areanum = b;
            goal.origin = centers[(b - 1) as usize];
            goal.mins = [-8.0, -8.0, -8.0];
            goal.maxs = [8.0, 8.0, 8.0];
        }
        // BotTouchingGoal along a vertical line through the goal: the
        // player's box against the goal's
        let touch: String = (-64..=64)
            .map(|dz| {
                let mut p = [goal.origin[0], goal.origin[1], goal.origin[2] + dz as f32];
                if call!(e, ai.BotTouchingGoal(p.as_mut_ptr(), &mut goal)) != 0 { '1' } else { '0' }
            })
            .collect();
        r.push(format!("touching {touch}"));
        init.origin = org;
        init.velocity = [rng.f(-100.0, 100.0), rng.f(-100.0, 100.0), 0.0];
        init.viewoffset = [0.0, 0.0, 26.0];
        init.entitynum = 1;
        init.client = 1;
        init.thinktime = 0.1;
        init.presencetype = PRESENCE_NORMAL;
        init.viewangles = [0.0, rng.f(-180.0, 180.0), 0.0];
        init.or_moveflags = [0, MFL_ONGROUND, MFL_SWIMMING, MFL_ONGROUND | MFL_WALK][rng.below(4) as usize];
        call!(e, ai.BotInitMoveState(ms, &mut init));
        // eight think frames, the bot moved where its input sends it
        // (no physics: enough to walk it into gaps, ledges and ladders)
        for _step in 0..8 {
            let mut res: bot_moveresult_t = std::mem::zeroed();
            call!(e, ai.BotMoveToGoal(&mut res, ms, &mut goal, TFL_DEFAULT));
            let mut target = [0f32; 3];
            let vt = call!(e, ai.BotMovementViewTarget(ms, &mut goal, TFL_DEFAULT, 300.0, target.as_mut_ptr()));
            let mut pred = [0f32; 3];
            let pv = call!(e, ai.BotPredictVisiblePosition(org.as_mut_ptr(), a, &mut goal, TFL_DEFAULT, pred.as_mut_ptr()));
            let mut input: bot_input_t = std::mem::zeroed();
            call!(e, ea.EA_GetInput(1, 0.1, &mut input));
            call!(e, ea.EA_ResetInput(1));
            r.push(format!("move {} vt {vt} {} pv {pv} {} input {}", bytes(&res), v3(&target), v3(&pred), bytes(&input)));
            for j in 0..3 {
                init.origin[j] += input.dir[j] * input.speed * 0.1;
            }
            init.velocity = [input.dir[0] * input.speed, input.dir[1] * input.speed, 0.0];
            init.or_moveflags = MFL_ONGROUND | (init.or_moveflags & MFL_WALK);
            call!(e, ai.BotInitMoveState(ms, &mut init));
        }
        if rng.below(3) == 0 {
            call!(e, ai.BotAddAvoidSpot(ms, org.as_mut_ptr(), 100.0, AVOID_ALWAYS));
        }
        if rng.below(5) == 0 {
            call!(e, ai.BotResetAvoidReach(ms));
            call!(e, ai.BotResetMoveState(ms));
            call!(e, ai.BotResetGoalState(gs));
        }
        r.push("after".into());
    }
    // made-up item weights (TIE_WEIGHTS), all equal and without a balance
    // range: from each item's origin the items of its goal area tie (the
    // world test adds a twin of one item), and the first in the level's
    // list must win
    if !items.is_empty() {
        let tie = cstr("bots/tie_i.c");
        let gs2 = call!(e, ai.BotAllocGoalState(2));
        let ir = call!(e, ai.BotLoadItemWeights(gs2, tie.as_ptr() as _));
        r.push(format!("tie weights {ir}"));
        for (o, _) in items.iter() {
            call!(e, ai.BotResetGoalState(gs2));
            let mut org = *o;
            org[2] += 8.0;
            let mut inv0 = [0 as c_int; 256];
            let ltg = call!(e, ai.BotChooseLTGItem(gs2, org.as_mut_ptr(), inv0.as_mut_ptr(), TFL_DEFAULT));
            let mut g: bot_goal_t = std::mem::zeroed();
            let top = call!(e, ai.BotGetTopGoal(gs2, &mut g));
            r.push(format!("tie {ltg} {top} {}", bytes(&g)));
        }
        call!(e, ai.BotFreeGoalState(gs2));
    }
    // chat
    for ty in ["game_enter", "game_exit", "level_start", "hit_talking", "death_rail", "kill_insult", "random_misc", "nosuchtype"] {
        let t = cstr(ty);
        let num = call!(e, ai.BotNumInitialChats(cs, t.as_ptr() as _));
        for _ in 0..3 {
            srand(rng.next());
            let v = [cstr("Grunt"), cstr("q3dm1"), cstr("rail"), cstr(""), cstr("Doom"), cstr("x"), cstr("y"), cstr("z")];
            call!(e, ai.BotInitialChat(cs, t.as_ptr() as _, 0, v[0].as_ptr() as _, v[1].as_ptr() as _, v[2].as_ptr() as _, v[3].as_ptr() as _, v[4].as_ptr() as _, v[5].as_ptr() as _, v[6].as_ptr() as _, v[7].as_ptr() as _));
            let mut buf = [0 as c_char; 256];
            let len = call!(e, ai.BotChatLength(cs));
            call!(e, ai.BotGetChatMessage(cs, buf.as_mut_ptr(), 256));
            r.push(format!("chat {ty} {num} {len} {:?}", carray(&buf)));
        }
    }
    // (BotFindMatch strips trailing newlines, all of them in "\n\n")
    for msg in ["hello there sarge", "you suck", "where is the rail gun", "i am going to kill you xaero", "gg", "what time is it", "lol", "Grunt: nice shot", "\n", "\n\n", "gg\n"] {
        srand(rng.next());
        let m = cstr(msg);
        let v: Vec<CString> = (0..8).map(|i| cstr(&format!("v{i}"))).collect();
        let ok = call!(e, ai.BotReplyChat(cs, m.as_ptr() as _, 0xffff, 0xffff, v[0].as_ptr() as _, v[1].as_ptr() as _, v[2].as_ptr() as _, v[3].as_ptr() as _, v[4].as_ptr() as _, v[5].as_ptr() as _, v[6].as_ptr() as _, v[7].as_ptr() as _));
        let mut buf = [0 as c_char; 256];
        call!(e, ai.BotGetChatMessage(cs, buf.as_mut_ptr(), 256));
        let mut mt: bot_match_t = std::mem::zeroed();
        let mut m2 = cstr(msg).into_bytes_with_nul();
        let fm = call!(e, ai.BotFindMatch(m2.as_mut_ptr() as _, &mut mt, 0xffff_ffff));
        r.push(format!("reply {msg:?} {ok} {:?} match {fm} {}", carray(&buf), bytes(&mt)));
        call!(e, ai.BotQueueConsoleMessage(cs, 1, m.as_ptr() as _));
    }
    let mut cm: bot_consolemessage_t = std::mem::zeroed();
    while call!(e, ai.BotNextConsoleMessage(cs, &mut cm)) != 0 {
        r.push(format!("console {} {} {:?}", cm.handle, cm.type_, carray(&cm.message)));
        call!(e, ai.BotRemoveConsoleMessage(cs, cm.handle));
    }
    call!(e, ai.BotFreeChatState(cs));
    call!(e, ai.BotFreeMoveState(ms));
    call!(e, ai.BotFreeGoalState(gs));
    call!(e, ai.BotFreeWeaponState(ws));
    let ret = call!(e, BotLibShutdown());
    r.push(format!("shutdown {ret}"));
    r.ev
}

#[test]
fn maps() {
    let _g = lock();
    unsafe {
        if load_botfiles().is_none() {
            q3testkit::paks::missing("pak0.pk3 (the maps)");
            return;
        }
        let only: Option<Vec<String>> = std::env::var("BOT_MAPS").ok().map(|s| s.split(',').map(String::from).collect());
        let files = pak_files(|n| n.starts_with("maps/") && (n.ends_with(".aas") || n.ends_with(".bsp"))).unwrap();
        let mut done = 0;
        for (name, aas) in files.iter().filter(|(n, _)| n.ends_with(".aas")) {
            let map = name.trim_start_matches("maps/").trim_end_matches(".aas").to_string();
            if only.as_ref().is_some_and(|o| !o.contains(&map)) {
                continue;
            }
            vfs_add(name, aas);
            let bsp = files.iter().find(|(n, _)| *n == format!("maps/{map}.bsp"));
            ENTITIES = bsp.map(|(_, b)| bsp_entities(b)).unwrap_or_else(|| vec![0]);
            let live = cref::bt_live_blocks();
            let sum = aas_checksum(aas);
            let p = run_map(true, &map, sum, 0x9e37_79b9_7f4a_7c15 ^ done, false);
            let live_p = cref::bt_live_blocks() - live;
            cref::bt_hunk_clear();
            let c = run_map(false, &map, sum, 0x9e37_79b9_7f4a_7c15 ^ done, false);
            let live_c = cref::bt_live_blocks() - live - live_p;
            cref::bt_hunk_clear();
            if std::env::var_os("BT_TRACE").is_some() {
                p.iter().for_each(|e| eprintln!("{}", &e[..e.len().min(3000)]));
            }
            same(&map, &p, &c);
            if state() {
                assert_eq!(live_p, live_c, "{map}: blocks left allocated");
            }
            eprintln!("{map}: {} events, {live_p} blocks left", p.len());
            done += 1;
        }
        assert!(done > 0);
    }
}

/// The maps of BOT_WORLD (default q3dm1,q3dm6,q3dm13,q3tourney2) as in
/// `maps`, on their collision maps: traces hit the walls, items are
/// dropped to the floor and kept, bots stand and get blocked.
#[test]
fn world() {
    let _g = lock();
    unsafe {
        let Some(pak) = pak0() else {
            q3testkit::paks::missing("pak0.pk3 (the maps)");
            return;
        };
        load_botfiles();
        let maps = std::env::var("BOT_WORLD").unwrap_or_else(|_| "q3dm1,q3dm6,q3dm13,q3tourney2".into());
        let files = pak_files(|n| n.starts_with("maps/") && (n.ends_with(".aas") || n.ends_with(".bsp"))).unwrap();
        for (k, map) in maps.split(',').filter(|m| !m.is_empty()).enumerate() {
            let name = format!("maps/{map}.aas");
            let Some((_, aas)) = files.iter().find(|(n, _)| *n == name) else { continue };
            let bsp = files.iter().find(|(n, _)| *n == format!("maps/{map}.bsp"));
            ENTITIES = bsp.map(|(_, b)| bsp_entities(b)).unwrap_or_else(|| vec![0]);
            twin_first_item();
            vfs_add("botfiles/bots/tie_i.c", TIE_WEIGHTS.as_bytes());
            world::load_map(&pak, map);
            WORLD = true;
            vfs_add(&name, aas);
            let sum = aas_checksum(aas);
            let live = cref::bt_live_blocks();
            let p = run_map(true, map, sum, 0x5eed ^ k as u64, false);
            let live_p = cref::bt_live_blocks() - live;
            cref::bt_hunk_clear();
            let c = run_map(false, map, sum, 0x5eed ^ k as u64, false);
            let live_c = cref::bt_live_blocks() - live - live_p;
            cref::bt_hunk_clear();
            WORLD = false;
            if std::env::var_os("BT_TRACE").is_some() {
                p.iter().for_each(|e| eprintln!("{}", &e[..e.len().min(3000)]));
            }
            same(map, &p, &c);
            if state() {
                assert_eq!(live_p, live_c, "{map}: blocks left allocated");
            }
            eprintln!("{map} in its world: {} events", p.len());
        }
    }
}

/// Reachability and clustering calculated again (as for a map without
/// them), the .aas written and the routing cache saved, on the maps of
/// BOT_RECOMPUTE (default q3dm0,q3tourney2,q3ctf1: q3ctf1 makes many
/// cluster portals, q3dm0 one).
#[test]
fn recompute() {
    let _g = lock();
    unsafe {
        if load_botfiles().is_none() {
            q3testkit::paks::missing("pak0.pk3 (the maps)");
            return;
        }
        let maps = std::env::var("BOT_RECOMPUTE").unwrap_or_else(|_| "q3dm0,q3tourney2,q3ctf1".into());
        let files = pak_files(|n| n.starts_with("maps/") && (n.ends_with(".aas") || n.ends_with(".bsp"))).unwrap();
        for map in maps.split(',').filter(|m| !m.is_empty()) {
            let name = format!("maps/{map}.aas");
            let Some((_, aas)) = files.iter().find(|(n, _)| *n == name) else { continue };
            let bsp = files.iter().find(|(n, _)| *n == format!("maps/{map}.bsp"));
            ENTITIES = bsp.map(|(_, b)| bsp_entities(b)).unwrap_or_else(|| vec![0]);
            let sum = aas_checksum(aas);
            let live = cref::bt_live_blocks();
            vfs_add(&name, aas);
            let p = run_map(true, map, sum, 7, true);
            let live_p = cref::bt_live_blocks() - live;
            cref::bt_hunk_clear();
            vfs_add(&name, aas);
            let c = run_map(false, map, sum, 7, true);
            let live_c = cref::bt_live_blocks() - live - live_p;
            cref::bt_hunk_clear();
            vfs_add(&name, aas);
            if std::env::var_os("BT_TRACE").is_some() {
                p.iter().for_each(|e| eprintln!("{}", &e[..e.len().min(3000)]));
            }
            same(map, &p, &c);
            if state() {
                assert_eq!(live_p, live_c, "{map}: blocks left allocated");
            }
            eprintln!("{map} recomputed: {} events", p.len());
        }
    }
}

/// A route to an area in no cluster (cluster 0: no reachability, as
/// recomputed clustering leaves some). The C (and the port before it took
/// the same fix) built a routing cache for "cluster 0" and filed it under
/// cluster 0's first area, a slot that, cluster 0 having no areas, is
/// cluster 1's first: later routes in cluster 1 found that one-entry cache
/// and read their travel times past its end, from whatever memory followed
/// (compare_api's recompute differed between the libraries with the heap
/// layout). Now there is no route to such an area. Checked on both
/// libraries: the route is 0, and every cache filed under cluster 1 is
/// cluster 1's.
unsafe fn unclustered_goal(r: &mut Run, port: bool, e: &dyn BotLib) {
    let w = aasworld(port);
    let cluster = |a: c_int| (*(*w).areasettings.add(a as usize)).cluster;
    let unclustered: Vec<c_int> = (1..(*w).numareas).filter(|&a| cluster(a) == 0).collect();
    let from = (1..(*w).numareas).find(|&a| cluster(a) == 1);
    r.push(format!("unclustered {}", unclustered.len()));
    let (Some(&goal), Some(from)) = (unclustered.first(), from) else { return };
    let mut origin = (*(*w).areas.add(from as usize)).center;
    let t = call!(e, aas.AAS_AreaTravelTimeToGoalArea(from, origin.as_mut_ptr(), goal, TFL_DEFAULT));
    r.push(format!("unclustered goal {goal} from {from}: {t}"));
    assert_eq!(t, 0, "{}: a route to unclustered area {goal}", if port { "port" } else { "C" });
    if !state() {
        return;
    }
    let mut c = *(*(*w).clusterareacache.add(1));
    while !c.is_null() {
        assert_eq!((*c).cluster, 1, "{}: cluster {}'s cache filed under cluster 1", if port { "port" } else { "C" }, (*c).cluster);
        c = (*c).next;
    }
}

/// The first difference between the port's events and the C's.
fn same(what: &str, port: &[String], c: &[String]) {
    for (i, (p, r)) in port.iter().zip(c.iter()).enumerate() {
        if p != r {
            let a: Vec<char> = p.chars().collect();
            let b: Vec<char> = r.chars().collect();
            let k = a.iter().zip(b.iter()).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
            let from = k.saturating_sub(200);
            panic!(
                "{what}: event {i} differs at char {k}\n port: ...{}\n    C: ...{}",
                a[from..(k + 400).min(a.len())].iter().collect::<String>(),
                b[from..(k + 400).min(b.len())].iter().collect::<String>()
            );
        }
    }
    assert_eq!(port.len(), c.len(), "{what}: event count");
}
