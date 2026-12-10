//! The port (q3sv) against the C server (q3ref-server), on the same input,
//! one side after the other (tests/common): what they print and send (the
//! output buffer: prints, packets, the fake game's and botlib's logs) and
//! the game's entities and clients; with `Q3H_STATE=1` (q3testkit::state)
//! also their own state with the pointers made comparable.
//!
//! - layout: the shared structs.
//! - world: sv_world on generated maps (proptest) and the shipped ones.
//! - netchan: sv_net_chan's encoding, queueing and processing.
//! - scenario: a server spawned on a generated or a shipped map with the
//!   fake game, driven by generated steps: frames, connectionless packets,
//!   clients' netchan messages (commands, moves, downloads), operator
//!   commands, game system calls, bots. This is where sv_init, sv_main,
//!   sv_client, sv_snapshot, sv_game, sv_ccmds and sv_bot are compared.
//! - bot_imports: the botlib import table both servers hand out.
//! - small: the pure helpers.
#![allow(non_snake_case, non_upper_case_globals, static_mut_refs, clippy::missing_safety_doc)]

mod common;

use std::ffi::{c_char, c_int, c_void};
use std::mem::{offset_of, size_of, zeroed};
use std::ptr::null_mut;

use common::bspgen::*;
use common::*;
use proptest::prelude::*;
use q3botlib::be_interface::BotImport;
use q3botlib::c_abi::CImport;
use proptest::test_runner::{Config, TestRunner};

use qcommon::msg::*;

extern "C" {
    static mut sup_resolve: c_int;
}

// ---------------------------------------------------------------- layout

macro_rules! lay1 {
    ($t:ident) => {
        (stringify!($t).to_string(), size_of::<$t>())
    };
    ($t:ident . $f:ident) => {
        (format!("{}.{}", stringify!($t), stringify!($f)), offset_of!($t, $f))
    };
}
macro_rules! lay {
    ($($t:ident $(. $f:ident)?),* $(,)?) => { vec![$( lay1!($t $(. $f)?) ),*] };
}

#[test]
fn layout() {
    let _g = setup();
    let port: Vec<(String, usize)> = lay![
        svEntity_t, svEntity_t.worldSector, svEntity_t.nextEntityInWorldSector, svEntity_t.baseline,
        svEntity_t.numClusters, svEntity_t.clusternums, svEntity_t.lastCluster, svEntity_t.areanum, svEntity_t.areanum2,
        svEntity_t.snapshotCounter, server_t, server_t.state, server_t.restarting, server_t.serverId,
        server_t.restartedServerId, server_t.checksumFeed, server_t.checksumFeedServerId, server_t.snapshotCounter,
        server_t.timeResidual, server_t.nextFrameTime, server_t.models, server_t.configstrings, server_t.svEntities,
        server_t.entityParsePoint, server_t.gentities, server_t.gentitySize, server_t.num_entities,
        server_t.gameClients, server_t.gameClientSize, server_t.restartTime, clientSnapshot_t,
        clientSnapshot_t.areabytes, clientSnapshot_t.areabits, clientSnapshot_t.ps, clientSnapshot_t.num_entities,
        clientSnapshot_t.first_entity, clientSnapshot_t.messageSent, clientSnapshot_t.messageAcked,
        clientSnapshot_t.messageSize, netchan_buffer_t, netchan_buffer_t.msg, netchan_buffer_t.msgBuffer,
        netchan_buffer_t.next, client_t, client_t.state, client_t.userinfo, client_t.reliableCommands,
        client_t.reliableSequence, client_t.reliableAcknowledge, client_t.reliableSent, client_t.messageAcknowledge,
        client_t.gamestateMessageNum, client_t.challenge, client_t.lastUsercmd, client_t.lastMessageNum,
        client_t.lastClientCommand, client_t.lastClientCommandString, client_t.gentity, client_t.name,
        client_t.downloadName, client_t.download, client_t.downloadSize, client_t.downloadCount,
        client_t.downloadClientBlock, client_t.downloadCurrentBlock, client_t.downloadXmitBlock,
        client_t.downloadBlocks, client_t.downloadBlockSize, client_t.downloadEOF, client_t.downloadSendTime,
        client_t.deltaMessage, client_t.nextReliableTime, client_t.lastPacketTime, client_t.lastConnectTime,
        client_t.nextSnapshotTime, client_t.rateDelayed, client_t.timeoutCount, client_t.frames, client_t.ping,
        client_t.rate, client_t.snapshotMsec, client_t.pureAuthentic, client_t.gotCP, client_t.netchan,
        client_t.netchan_start_queue, client_t.netchan_end_queue, challenge_t, challenge_t.adr,
        challenge_t.challenge, challenge_t.time, challenge_t.pingTime, challenge_t.firstTime, challenge_t.connected,
        serverStatic_t, serverStatic_t.initialized, serverStatic_t.time, serverStatic_t.snapFlagServerBit,
        serverStatic_t.clients, serverStatic_t.numSnapshotEntities, serverStatic_t.nextSnapshotEntities,
        serverStatic_t.snapshotEntities, serverStatic_t.nextHeartbeatTime, serverStatic_t.challenges,
        serverStatic_t.redirectAddress, serverStatic_t.authorizeAddress, entityShared_t, entityShared_t.s,
        entityShared_t.linked, entityShared_t.linkcount, entityShared_t.svFlags, entityShared_t.singleClient,
        entityShared_t.bmodel, entityShared_t.mins, entityShared_t.maxs, entityShared_t.contents,
        entityShared_t.absmin, entityShared_t.absmax, entityShared_t.currentOrigin, entityShared_t.currentAngles,
        entityShared_t.ownerNum, sharedEntity_t, sharedEntity_t.s, sharedEntity_t.r, bsp_trace_t,
        bsp_trace_t.allsolid, bsp_trace_t.startsolid, bsp_trace_t.fraction, bsp_trace_t.endpos, bsp_trace_t.plane,
        bsp_trace_t.exp_dist, bsp_trace_t.sidenum, bsp_trace_t.surface, bsp_trace_t.contents, bsp_trace_t.ent,
        botlib_import_t, botlib_import_t.Print, botlib_import_t.Trace, botlib_import_t.EntityTrace,
        botlib_import_t.PointContents, botlib_import_t.inPVS, botlib_import_t.BSPEntityData,
        botlib_import_t.BSPModelMinsMaxsOrigin, botlib_import_t.BotClientCommand, botlib_import_t.GetMemory,
        botlib_import_t.FreeMemory, botlib_import_t.AvailableMemory, botlib_import_t.HunkAlloc,
        botlib_import_t.FS_FOpenFile, botlib_import_t.FS_Read, botlib_import_t.FS_Write,
        botlib_import_t.FS_FCloseFile, botlib_import_t.FS_Seek, botlib_import_t.DebugLineCreate,
        botlib_import_t.DebugLineDelete, botlib_import_t.DebugLineShow, botlib_import_t.DebugPolygonCreate,
        botlib_import_t.DebugPolygonDelete, botlib_export_t, botlib_export_t.aas, botlib_export_t.ea,
        botlib_export_t.ai, botlib_export_t.BotLibSetup, botlib_export_t.BotLibShutdown,
        botlib_export_t.BotLibVarSet, botlib_export_t.BotLibVarGet, botlib_export_t.PC_AddGlobalDefine,
        botlib_export_t.PC_LoadSourceHandle, botlib_export_t.PC_FreeSourceHandle,
        botlib_export_t.PC_ReadTokenHandle, botlib_export_t.PC_SourceFileAndLine,
        botlib_export_t.BotLibStartFrame, botlib_export_t.BotLibLoadMap, botlib_export_t.BotLibUpdateEntity,
        botlib_export_t.Test, aas_export_t, ea_export_t, ai_export_t,
    ];
    let mut c = std::collections::HashMap::new();
    unsafe {
        let mut p = sup_layout.as_ptr();
        while !(*p).name.is_null() {
            c.insert(cstr((*p).name), (*p).value);
            p = p.add(1);
        }
    }
    assert_eq!(c.len(), port.len(), "entries");
    for (n, v) in &port {
        assert_eq!(c.get(n), Some(v), "{n}");
    }
    use q3sv::sv_world::worldSector_t;
    let w = unsafe { ref_w_worldSector_layout };
    assert_eq!(
        w,
        [
            size_of::<worldSector_t>(),
            offset_of!(worldSector_t, axis),
            offset_of!(worldSector_t, dist),
            offset_of!(worldSector_t, children),
            offset_of!(worldSector_t, entities)
        ]
    );
    eprintln!("layout: {} entries", port.len() + 5);
}

// ---------------------------------------------------------------- helpers

/// A test's case count, scaled by Q3SV_CASES (a percentage; the planted-bug
/// runs use fewer).
fn cases(n: u32) -> u32 {
    let pct: u32 = std::env::var("Q3SV_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(100);
    (n * pct / 100).max(1)
}

/// A runner of `n` cases (scaled by Q3SV_CASES), seeded so a failure can
/// be rerun: a test's runners take its base seed + 0, + 1, ... in order,
/// and Q3SV_SEED sets the base. Two runs failed once and never again on
/// unseeded runners (a scenario_shipped byte; a compare_server failure on
/// 2026-12-09), so a failure now prints its base seed and saves its case.
fn prop_runner(n: u32) -> TestRunner {
    let seed = SEED.with(|s| {
        let (base, k) = s.get().unwrap_or((base_seed(), 0));
        s.set(Some((base, k + 1)));
        base.wrapping_add(k)
    });
    fixed_runner(n, seed)
}

fn fixed_runner(n: u32, seed: u64) -> TestRunner {
    TestRunner::new(Config {
        cases: cases(n),
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(seed),
        ..Config::default()
    })
}

thread_local!(static SEED: std::cell::Cell<Option<(u64, u64)>> = const { std::cell::Cell::new(None) });

/// Q3SV_SEED, else a fresh one.
fn base_seed() -> u64 {
    if let Some(v) = std::env::var("Q3SV_SEED").ok().and_then(|v| v.parse().ok()) {
        return v;
    }
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    (t.as_nanos() as u64) ^ ((std::process::id() as u64) << 32)
}

/// A runner's failure: its seed and the minimal failing case (with the
/// difference the panic named) go to stderr and to
/// build/harness-out/q3sv-compare/TEST-SEED.txt, then the test fails.
fn failed<T: std::fmt::Debug>(e: proptest::test_runner::TestError<T>) -> ! {
    let Some(seed) = SEED.with(|s| s.get()).map(|(base, _)| base) else {
        panic!("{e}"); // a fixed-seed runner (world_shipped): reruns as it is
    };
    let test = std::thread::current().name().unwrap_or("compare_server").to_string();
    let text = format!(
        "{test}: failed with base seed {seed}\nrerun: Q3SV_SEED={seed} cargo test --release -p q3sv --test compare_server -- --exact {test}\n\n{e}\n"
    );
    eprintln!("{text}");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../build/harness-out/q3sv-compare");
    if std::fs::create_dir_all(&dir).is_ok() {
        let f = dir.join(format!("{test}-{seed}.txt"));
        if std::fs::write(&f, &text).is_ok() {
            eprintln!("saved to {}", f.display());
        }
    }
    panic!("{test}: failed with seed {seed}");
}

/// Calls `ref_$f` on the C side, `$p` on the port's.
macro_rules! side {
    ($c:expr, $r:ident, $p:path, ($($a:expr),* $(,)?)) => {
        if $c { $r($($a),*) } else { $p($($a),*) }
    };
}

/// Loads a map into qcommon's collision model (both sides use it), from
/// a clear hunk. None when the loader refuses it.
fn load_map(name: &str, bsp: Option<&[u8]>) -> Option<()> {
    if let Some(b) = bsp {
        put(name, b);
    }
    let n = cs(name);
    let ok = !guarded(|| unsafe {
        qcommon::cm::load::CM_ClearMap();
        Hunk_ClearForTests();
        let mut ck = 0;
        qcommon::cm::load::CM_LoadMap(n.as_ptr(), 0, &mut ck);
    });
    take_output();
    ok.then_some(())
}

fn num_submodels() -> i32 {
    unsafe { qcommon::cm::load::cm.numSubModels }
}

/// The world model's bounds.
fn world_bounds() -> ([f32; 3], [f32; 3]) {
    let mut mins = [0f32; 3];
    let mut maxs = [0f32; 3];
    unsafe {
        let h = qcommon::cm::load::CM_InlineModel(0);
        qcommon::cm::load::CM_ModelBounds(h, mins.as_mut_ptr(), maxs.as_mut_ptr());
    }
    (mins, maxs)
}

/// A point in the box from a fraction in 0..=255.
fn in_box(b: &([f32; 3], [f32; 3]), f: [u8; 3]) -> [f32; 3] {
    let mut p = [0f32; 3];
    for i in 0..3 {
        p[i] = (b.0[i] + (b.1[i] - b.0[i]) * (f[i] as f32 / 255.0)).round();
    }
    p
}

// ---------------------------------------------------------------- world

#[derive(Debug, Clone)]
struct EntSpec {
    pos: [u8; 3],
    mins: [i8; 3],
    maxs: [u8; 3],
    contents: i32,
    bmodel: u8,
    svflags: i32,
    angles: bool,
    owner: i8,
}

fn ent_spec() -> impl Strategy<Value = EntSpec> {
    (
        any::<[u8; 3]>(),
        any::<[i8; 3]>(),
        any::<[u8; 3]>(),
        prop_oneof![Just(1), Just(CONTENTS_BODY), Just(CONTENTS_TRIGGER), Just(0), Just(1 | CONTENTS_BODY)],
        prop_oneof![3 => Just(0u8), 1 => 1u8..8],
        prop_oneof![3 => Just(0), 1 => Just(SVF_CAPSULE)],
        any::<bool>(),
        -1i8..6,
    )
        .prop_map(|(pos, mins, maxs, contents, bmodel, svflags, angles, owner)| EntSpec {
            pos,
            mins: mins.map(|m| m / 4),
            maxs: maxs.map(|m| m / 6),
            contents,
            bmodel,
            svflags,
            angles,
            owner,
        })
}

#[derive(Debug, Clone)]
enum WorldOp {
    Link(u8),
    Unlink(u8),
    Area([u8; 3], [u8; 3], u8),
    Trace([u8; 3], [u8; 3], [i8; 3], [u8; 3], i8, i32, bool),
    Contents([u8; 3], i8),
    Move(u8, [u8; 3]),
}

fn world_op(n: usize) -> impl Strategy<Value = WorldOp> {
    let n = n as u8;
    prop_oneof![
        4 => (0..n).prop_map(WorldOp::Link),
        1 => (0..n).prop_map(WorldOp::Unlink),
        2 => (any::<[u8; 3]>(), any::<[u8; 3]>(), prop_oneof![Just(64u8), 0u8..4]).prop_map(|(a, b, m)| WorldOp::Area(a, b, m)),
        3 => (
            any::<[u8; 3]>(),
            any::<[u8; 3]>(),
            any::<[i8; 3]>(),
            any::<[u8; 3]>(),
            -1i8..(n as i8),
            prop_oneof![Just(-1), Just(1), Just(CONTENTS_BODY), Just(1 | CONTENTS_BODY | CONTENTS_TRIGGER)],
            any::<bool>()
        )
            .prop_map(|(a, b, mi, ma, p, m, c)| WorldOp::Trace(a, b, mi.map(|x| x / 8), ma.map(|x| x / 10), p, m, c)),
        2 => (any::<[u8; 3]>(), -1i8..(n as i8)).prop_map(|(a, p)| WorldOp::Contents(a, p)),
        1 => ((0..n), any::<[u8; 3]>()).prop_map(|(e, p)| WorldOp::Move(e, p)),
    ]
}

/// Puts the entities in the game's array (number, bounds, contents...).
unsafe fn place_ents(ents: &[EntSpec], b: &([f32; 3], [f32; 3]), nsub: i32) {
    std::ptr::write_bytes(gents_ptr(), 0, gents_len());
    for (i, e) in ents.iter().enumerate() {
        let g = &mut *gent(i);
        g.s.number = i as c_int;
        g.r.currentOrigin = in_box(b, e.pos);
        g.r.contents = e.contents;
        g.r.svFlags = e.svflags;
        g.r.ownerNum = if e.owner < 0 { ENTITYNUM_NONE as c_int } else { e.owner as c_int };
        if e.bmodel != 0 && nsub > 1 {
            g.r.bmodel = 1;
            g.s.modelindex = 1 + (e.bmodel as c_int - 1) % (nsub - 1);
            let mut mins = [0f32; 3];
            let mut maxs = [0f32; 3];
            let h = qcommon::cm::load::CM_InlineModel(g.s.modelindex);
            qcommon::cm::load::CM_ModelBounds(h, mins.as_mut_ptr(), maxs.as_mut_ptr());
            g.r.mins = mins;
            g.r.maxs = maxs;
        } else {
            g.r.mins = e.mins.map(|m| m as f32);
            g.r.maxs = e.maxs.map(|m| m as f32);
        }
        if e.angles {
            g.r.currentAngles = [0.0, 45.0 + i as f32, 0.0];
        }
    }
}

unsafe fn world_run(c: bool, rec: &mut Rec, n: usize, ops: &[WorldOp], b: &([f32; 3], [f32; 3])) {
    let sv = sv_of(c);
    std::ptr::write_bytes(std::ptr::addr_of_mut!((*sv).svEntities) as *mut u8, 0, size_of::<[svEntity_t; 1024]>());
    side!(c, ref_SV_LocateGameData, q3sv::sv_game::SV_LocateGameData, (
        gent(0),
        n as c_int,
        sup_gent_size,
        gclient(0),
        sup_client_size
    ));
    rec.step("clear world", || unsafe { side!(c, ref_SV_ClearWorld, q3sv::sv_world::SV_ClearWorld, ()) });
    rec.state("sectors", || dump_sectors(c));
    for (k, op) in ops.iter().enumerate() {
        let label = format!("op {k} {op:?}");
        match op {
            WorldOp::Link(e) => {
                rec.step(&label, || unsafe { side!(c, ref_SV_LinkEntity, q3sv::sv_world::SV_LinkEntity, (gent(*e as usize))) });
            }
            WorldOp::Unlink(e) => {
                rec.step(&label, || unsafe {
                    side!(c, ref_SV_UnlinkEntity, q3sv::sv_world::SV_UnlinkEntity, (gent(*e as usize)))
                });
            }
            WorldOp::Move(e, p) => {
                (*gent(*e as usize)).r.currentOrigin = in_box(b, *p);
                rec.step(&label, || unsafe { side!(c, ref_SV_LinkEntity, q3sv::sv_world::SV_LinkEntity, (gent(*e as usize))) });
            }
            WorldOp::Area(a, bb, max) => {
                let p = in_box(b, *a);
                let q = in_box(b, *bb);
                let mins = [p[0].min(q[0]), p[1].min(q[1]), p[2].min(q[2])];
                let maxs = [p[0].max(q[0]), p[1].max(q[1]), p[2].max(q[2])];
                let mut list = [-7 as c_int; 70];
                let mut got = 0;
                rec.step(&label, || unsafe {
                    got = side!(c, ref_SV_AreaEntities, q3sv::sv_world::SV_AreaEntities, (
                        mins.as_ptr(),
                        maxs.as_ptr(),
                        list.as_mut_ptr(),
                        *max as c_int
                    ));
                });
                rec.push(format!("{label} result"), format!("{got} {:?}", &list[..]));
            }
            WorldOp::Trace(a, bb, mi, ma, pass, mask, capsule) => {
                let start = in_box(b, *a);
                let end = in_box(b, *bb);
                let mut mins = mi.map(|x| x as f32);
                let mut maxs = ma.map(|x| x as f32);
                let mut tr: trace_t = zeroed();
                rec.step(&label, || unsafe {
                    side!(c, ref_SV_Trace, q3sv::sv_world::SV_Trace, (
                        &mut tr,
                        start.as_ptr(),
                        mins.as_mut_ptr(),
                        maxs.as_mut_ptr(),
                        end.as_ptr(),
                        *pass as c_int,
                        *mask,
                        *capsule as c_int
                    ))
                });
                rec.push(format!("{label} result"), hex(bytes_of(&tr)));
            }
            WorldOp::Contents(a, pass) => {
                let p = in_box(b, *a);
                let mut r = 0;
                rec.step(&label, || unsafe {
                    r = side!(c, ref_SV_PointContents, q3sv::sv_world::SV_PointContents, (p.as_ptr(), *pass as c_int))
                });
                rec.push(format!("{label} result"), format!("{r}"));
            }
        }
        // a Com_Error ends the case: Com_Error makes the fourth error in
        // 100 ms (the test clock stands still) an ERR_FATAL
        if rec.items.iter().rev().take(2).any(|(l, t)| *l == label && t.ends_with("<<Com_Error>>")) {
            break;
        }
    }
    rec.state("sectors", || dump_sectors(c));
    for i in 0..n {
        rec.state(format!("svEntity {i}"), || dump_sventity(c, i));
    }
    // what is linked where, as the game sees it: every entity in the
    // world's box (with the game entities' r.linked/absmin/absmax compared
    // after the case)
    let mut list = [-7 as c_int; 1024];
    let mut got = 0;
    rec.step("all entities", || unsafe {
        got = side!(c, ref_SV_AreaEntities, q3sv::sv_world::SV_AreaEntities, (b.0.as_ptr(), b.1.as_ptr(), list.as_mut_ptr(), 1024))
    });
    rec.push("all entities result", format!("{got} {:?}", &list[..got.clamp(0, 1024) as usize]));
    rec.step("sectorlist", || unsafe { side!(c, ref_SV_SectorList_f, q3sv::sv_world::SV_SectorList_f, ()) });
    // the pointers into this side's sectors and entities must not outlive it
    std::ptr::write_bytes(std::ptr::addr_of_mut!((*sv).svEntities) as *mut u8, 0, size_of::<[svEntity_t; 1024]>());
}

fn world_case(ents: &[EntSpec], ops: &[WorldOp]) {
    let b = world_bounds();
    let nsub = num_submodels();
    unsafe { place_ents(ents, &b, nsub) };
    both("world", |c, rec| unsafe { world_run(c, rec, ents.len(), ops, &b) });
}

#[test]
fn world_generated() {
    let _g = setup();
    let mut runner = prop_runner(160);
    let strat = (map_spec(), prop::collection::vec(ent_spec(), 1..20))
        .prop_flat_map(|(m, e)| {
            let n = e.len();
            (Just(m), Just(e), prop::collection::vec(world_op(n), 1..40))
        });
    let loaded = std::cell::Cell::new(0);
    runner
        .run(&strat, |(m, ents, ops)| {
            if load_map("maps/svworld.bsp", Some(&build_map(&m))).is_none() {
                return Ok(());
            }
            loaded.set(loaded.get() + 1);
            world_case(&ents, &ops);
            Ok(())
        })
        .unwrap_or_else(|e| failed(e));
    eprintln!("world_generated: {} maps loaded", loaded.get());
}

#[test]
fn world_shipped() {
    let _g = setup();
    if unsafe { !HAVE_PAK0 } {
        q3testkit::paks::missing("pak0.pk3 (the shipped maps)");
        return;
    }
    for (k, map) in ["maps/q3dm1.bsp", "maps/q3dm17.bsp", "maps/q3tourney2.bsp", "maps/q3ctf1.bsp"].iter().enumerate() {
        assert!(load_map(map, None).is_some(), "{map}");
        let mut runner = fixed_runner(6, k as u64 + 1);
        let strat = prop::collection::vec(ent_spec(), 4..40).prop_flat_map(|e| {
            let n = e.len();
            (Just(e), prop::collection::vec(world_op(n), 20..80))
        });
        runner
            .run(&strat, |(ents, ops)| {
                world_case(&ents, &ops);
                Ok(())
            })
            .unwrap_or_else(|e| failed(e));
    }
}

// ---------------------------------------------------------------- netchan

#[derive(Debug, Clone)]
enum NetOp {
    Transmit(Vec<u8>),
    Next,
    Process { seq: i32, frag: Option<(u16, u16)>, data: Vec<u8> },
    Encode(Vec<u8>),
    Decode(Vec<u8>, u8),
}

fn net_op() -> impl Strategy<Value = NetOp> {
    prop_oneof![
        3 => prop_oneof![
            3 => prop::collection::vec(any::<u8>(), 0..64),
            1 => (1usize..5000, any::<u8>()).prop_map(|(n, s)| (0..n).map(|i| (i as u8).wrapping_mul(s) ^ (i >> 7) as u8).collect()),
        ].prop_map(NetOp::Transmit),
        2 => Just(NetOp::Next),
        2 => (0i32..12, prop::option::of((0u16..3000, 0u16..1400)), prop::collection::vec(any::<u8>(), 0..80))
            .prop_map(|(seq, frag, data)| NetOp::Process { seq, frag, data }),
        1 => prop::collection::vec(any::<u8>(), 0..64).prop_map(NetOp::Encode),
        1 => (prop::collection::vec(any::<u8>(), 0..64), 0u8..8).prop_map(|(d, r)| NetOp::Decode(d, r)),
    ]
}

#[derive(Debug, Clone)]
struct NetClient {
    challenge: i32,
    out_seq: i32,
    last_cmd: Vec<u8>,
    reliable: Vec<Vec<u8>>,
}

fn net_client() -> impl Strategy<Value = NetClient> {
    let s = prop::collection::vec(prop_oneof![Just(b'%'), Just(200u8), 32u8..127], 0..12);
    (any::<i32>(), 0i32..5, s.clone(), prop::collection::vec(s, 0..8)).prop_map(|(challenge, out_seq, last_cmd, reliable)| {
        NetClient { challenge, out_seq, last_cmd, reliable }
    })
}

unsafe fn fill(buf: &mut [c_char], s: &[u8]) {
    for (i, &b) in s.iter().take(buf.len() - 1).enumerate() {
        buf[i] = b as c_char;
    }
}

unsafe fn msg_with(buf: &mut [u8], data: &[u8]) -> msg_t {
    let mut m: msg_t = zeroed();
    MSG_Init(&mut m, buf.as_mut_ptr(), buf.len() as c_int);
    buf[..data.len()].copy_from_slice(data);
    m.cursize = data.len() as c_int;
    m
}

unsafe fn netchan_run(c: bool, rec: &mut Rec, nc: &NetClient, ops: &[NetOp]) {
    let mut cl: Box<client_t> = Box::new(zeroed());
    cl.challenge = nc.challenge;
    qcommon::net_chan::Netchan_Setup(qcommon::net_chan::NS_SERVER, &mut cl.netchan, ip(10, 0, 0, 7, 27961), 1234);
    cl.netchan.outgoingSequence = nc.out_seq;
    fill(&mut cl.lastClientCommandString, &nc.last_cmd);
    for (i, r) in nc.reliable.iter().enumerate() {
        fill(&mut cl.reliableCommands[i * 9 % 64], r);
    }
    cl.netchan_start_queue = null_mut();
    cl.netchan_end_queue = &mut cl.netchan_start_queue;
    let clp: *mut client_t = &mut *cl;
    let mut buf = vec![0u8; MAX_MSGLEN as usize];
    for (k, op) in ops.iter().enumerate() {
        let label = format!("op {k}");
        match op {
            NetOp::Transmit(d) => {
                let mut m: msg_t = zeroed();
                MSG_Init(&mut m, buf.as_mut_ptr(), buf.len() as c_int);
                MSG_WriteData(&mut m, d.as_ptr() as *const c_void, d.len() as c_int);
                rec.step(&label, || unsafe {
                    side!(c, ref_SV_Netchan_Transmit, q3sv::sv_net_chan::SV_Netchan_Transmit, (clp, &mut m))
                });
                rec.push(format!("{label} msg"), hex(&buf[..m.cursize as usize]));
            }
            NetOp::Next => {
                if cl.netchan.unsentFragments == 0 && cl.netchan_start_queue.is_null() {
                    continue;
                }
                rec.step(&label, || unsafe {
                    side!(c, ref_SV_Netchan_TransmitNextFragment, q3sv::sv_net_chan::SV_Netchan_TransmitNextFragment, (clp))
                });
            }
            NetOp::Process { seq, frag, data } => {
                let mut p = Vec::new();
                let s = cl.netchan.incomingSequence.wrapping_add(*seq - 2);
                let s = if frag.is_some() { s | (1 << 31) } else { s };
                p.extend_from_slice(&s.to_le_bytes());
                p.extend_from_slice(&1234u16.to_le_bytes());
                if let Some((a, b)) = frag {
                    p.extend_from_slice(&a.to_le_bytes());
                    p.extend_from_slice(&b.to_le_bytes());
                }
                p.extend_from_slice(data);
                let mut m = msg_with(&mut buf, &p);
                let mut r = 0;
                rec.step(&label, || unsafe {
                    r = side!(c, ref_SV_Netchan_Process, q3sv::sv_net_chan::SV_Netchan_Process, (clp, &mut m))
                });
                rec.push(
                    format!("{label} result"),
                    format!("{r} {} {} {} {}", m.cursize, m.readcount, m.bit, hex(&buf[..m.cursize.clamp(0, 16384) as usize])),
                );
            }
            NetOp::Encode(d) => {
                let mut m = msg_with(&mut buf, d);
                m.readcount = 3;
                m.bit = 5;
                if c {
                    ref_w_SV_Netchan_Encode(clp, &mut m)
                } else {
                    q3sv::sv_net_chan::SV_Netchan_Encode(clp, &mut m)
                }
                rec.push(format!("{label} encoded"), format!("{} {} {}", m.readcount, m.bit, hex(&buf[..d.len()])));
            }
            NetOp::Decode(d, rc) => {
                let mut m = msg_with(&mut buf, d);
                m.readcount = (*rc as c_int).min(d.len() as c_int);
                m.bit = m.readcount * 8;
                if c {
                    ref_w_SV_Netchan_Decode(clp, &mut m)
                } else {
                    q3sv::sv_net_chan::SV_Netchan_Decode(clp, &mut m)
                }
                rec.push(format!("{label} decoded"), format!("{} {} {}", m.readcount, m.bit, hex(&buf[..d.len()])));
            }
        }
        rec.state(format!("{label} client"), || dump_client(clp));
    }
    // what is still queued, sent: the queue's contents are seen only when
    // they go out
    for k in 0..64 {
        if cl.netchan.unsentFragments == 0 && cl.netchan_start_queue.is_null() {
            break;
        }
        rec.step(&format!("drain {k}"), || unsafe {
            side!(c, ref_SV_Netchan_TransmitNextFragment, q3sv::sv_net_chan::SV_Netchan_TransmitNextFragment, (clp))
        });
    }
    // free what is still queued
    let mut q = cl.netchan_start_queue;
    while !q.is_null() {
        let n = (*q).next;
        qcommon::common::Z_Free(q as *mut c_void);
        q = n;
    }
}

#[test]
fn netchan() {
    let _g = setup();
    let mut runner = prop_runner(300);
    runner
        .run(&(net_client(), prop::collection::vec(net_op(), 1..16)), |(nc, ops)| {
            both("netchan", |c, rec| unsafe { netchan_run(c, rec, &nc, &ops) });
            Ok(())
        })
        .unwrap_or_else(|e| failed(e));
}

// ---------------------------------------------------------------- small pieces

#[test]
fn small() {
    let _g = setup();
    let mut runner = prop_runner(300);
    let s = prop::collection::vec(prop_oneof![Just(b'\n'), Just(b'\\'), Just(b'"'), 32u8..127], 0..1200);
    runner
        .run(&(s, any::<f32>(), prop::collection::vec(32u8..127, 0..20)), |(text, f, name)| {
            unsafe {
                // SV_ExpandNewlines (a static buffer of 1024)
                let t = cs(&String::from_utf8_lossy(&text));
                let a = cstr(ref_SV_ExpandNewlines(t.as_ptr() as *mut c_char));
                let b = cstr(q3sv::sv_main::SV_ExpandNewlines(t.as_ptr() as *mut c_char));
                prop_assert_eq!(a, b);
                prop_assert_eq!(ref_w_FloatAsInt(f), q3shared::FloatAsInt(f));
                // SV_IsDownloadablePak, on the paks the file system has
                let mut n = String::from_utf8_lossy(&name).into_owned();
                if name.len() % 3 == 0 {
                    n = "baseq3/pak0.pk3".into();
                }
                let nn = cs(&n);
                prop_assert_eq!(ref_w_SV_IsDownloadablePak(nn.as_ptr()), q3sv::sv_client::SV_IsDownloadablePak(nn.as_ptr()));
            }
            Ok(())
        })
        .unwrap_or_else(|e| failed(e));
}

// ---------------------------------------------------------------- bots: the import table

#[derive(Debug, Clone)]
enum ImpOp {
    Print(i32, u8),
    Trace([u8; 3], [u8; 3], [i8; 3], [u8; 3], i8, i32),
    EntityTrace([u8; 3], [u8; 3], u8, i32),
    Contents([u8; 3]),
    InPvs([u8; 3], [u8; 3]),
    EntityData,
    ModelBounds(i8),
    Memory(u16),
    Hunk(u16),
    PolyCreate(i32, u8),
    PolyShow(u8, i32, u8),
    PolyDelete(u8),
    Line(u8),
    ClientCommand(u8, u8),
    Draw(i32),
    Alloc,
    Free(u8),
    Console(u8, u8),
    Snapshot(u8, i8),
    /// a file written, opened again, a seek (offset, origin) and a read
    Files(u8, u8),
}

fn imp_op() -> impl Strategy<Value = ImpOp> {
    prop_oneof![
        (0i32..7, any::<u8>()).prop_map(|(t, s)| ImpOp::Print(t, s)),
        (any::<[u8; 3]>(), any::<[u8; 3]>(), any::<[i8; 3]>(), any::<[u8; 3]>(), -1i8..8, prop_oneof![Just(1), Just(-1)])
            .prop_map(|(a, b, mi, ma, p, m)| ImpOp::Trace(a, b, mi.map(|x| x / 8), ma.map(|x| x / 10), p, m)),
        (any::<[u8; 3]>(), any::<[u8; 3]>(), 0u8..8, prop_oneof![Just(1), Just(-1)]).prop_map(|(a, b, e, m)| ImpOp::EntityTrace(a, b, e, m)),
        any::<[u8; 3]>().prop_map(ImpOp::Contents),
        (any::<[u8; 3]>(), any::<[u8; 3]>()).prop_map(|(a, b)| ImpOp::InPvs(a, b)),
        Just(ImpOp::EntityData),
        (-2i8..10).prop_map(ImpOp::ModelBounds),
        (1u16..4000).prop_map(ImpOp::Memory),
        (1u16..4000).prop_map(ImpOp::Hunk),
        (0i32..8, 0u8..8).prop_map(|(c, n)| ImpOp::PolyCreate(c, n)),
        (0u8..4, 0i32..8, 0u8..8).prop_map(|(i, c, n)| ImpOp::PolyShow(i, c, n)),
        (0u8..4).prop_map(ImpOp::PolyDelete),
        (0u8..3).prop_map(ImpOp::Line),
        (0u8..4, 0u8..4).prop_map(|(c, s)| ImpOp::ClientCommand(c, s)),
        (0i32..3).prop_map(ImpOp::Draw),
        Just(ImpOp::Alloc),
        (0u8..4).prop_map(ImpOp::Free),
        (0u8..4, 0u8..40).prop_map(|(c, n)| ImpOp::Console(c, n)),
        (0u8..4, -1i8..4).prop_map(|(c, s)| ImpOp::Snapshot(c, s)),
        (0u8..48, 0u8..4).prop_map(|(o, w)| ImpOp::Files(o, w)),
    ]
}

/// One side's botlib imports behind q3botlib's interface: the C server's
/// table (as ref_GetBotLibAPI got it) through the C-table adapter, the
/// port's sv_bot.rs implementation itself.
unsafe fn import_of(c: bool) -> &'static dyn BotImport {
    static C_IMPORT: std::sync::OnceLock<CImport> = std::sync::OnceLock::new();
    if c {
        assert!(sup_import_c_set != 0);
        C_IMPORT.get_or_init(|| CImport(*(std::ptr::addr_of!(sup_import_c) as *const botlib_import_t)))
    } else {
        &q3sv::sv_bot::SV_BOT_IMPORT
    }
}

unsafe extern "C" fn draw_poly(color: c_int, n: c_int, points: *mut f32) {
    sup_draw_poly(color, n, points);
}

/// One side's bot pieces with a server spawned on the map (svs.clients
/// for the bot slots and their frames).
unsafe fn imports_run(c: bool, rec: &mut Rec, ops: &[ImpOp], b: &([f32; 3], [f32; 3])) {
    let imp = import_of(c);
    let mut mem: Vec<*mut c_void> = Vec::new();
    let mut failed = false;
    for (k, op) in ops.iter().enumerate() {
        let label = format!("op {k} {op:?}");
        let e = guarded(|| unsafe { match op {
            ImpOp::Print(t, s) => {
                let fmt = cs("%s %d %.2f\n");
                let text = cs(&format!("text{s}"));
                // the C's Print formats (variadic); the port's gets the
                // text the botlib formats, as libc's snprintf makes it
                if rec.step(&label, || {
                    if c {
                        let table = std::ptr::addr_of_mut!(sup_import_c) as *mut c_void;
                        sup_call_print(table, *t, fmt.as_ptr(), text.as_ptr(), *s as c_int, *s as f64 / 3.0)
                    } else {
                        let mut buf = [0 as c_char; 2048];
                        let (n, d) = (*s as c_int, *s as f64 / 3.0);
                        q3shared::libc::snprintf(buf.as_mut_ptr(), buf.len(), fmt.as_ptr(), text.as_ptr(), n, d);
                        imp.Print(*t, std::ffi::CStr::from_ptr(buf.as_ptr()))
                    }
                }) {
                    failed = true;
                    return;
                }
            }
            ImpOp::Trace(a, bb, mi, ma, p, m) => {
                let mut tr: bsp_trace_t = zeroed();
                let mut s = in_box(b, *a);
                let mut e = in_box(b, *bb);
                let mut mins = mi.map(|x| x as f32);
                let mut maxs = ma.map(|x| x as f32);
                failed |= rec.step(&label, || {
                    imp.Trace(&mut tr, s.as_mut_ptr(), mins.as_mut_ptr(), maxs.as_mut_ptr(), e.as_mut_ptr(), *p as c_int, *m)
                });
                rec.push(format!("{label} result"), hex(bytes_of(&tr)));
            }
            ImpOp::EntityTrace(a, bb, ent, m) => {
                let mut tr: bsp_trace_t = zeroed();
                let mut s = in_box(b, *a);
                let mut e = in_box(b, *bb);
                let mut mins = [-4f32; 3];
                let mut maxs = [4f32; 3];
                failed |= rec.step(&label, || {
                    imp.EntityTrace(&mut tr, s.as_mut_ptr(), mins.as_mut_ptr(), maxs.as_mut_ptr(), e.as_mut_ptr(), *ent as c_int, *m)
                });
                rec.push(format!("{label} result"), hex(bytes_of(&tr)));
            }
            ImpOp::Contents(a) => {
                let mut p = in_box(b, *a);
                let r = imp.PointContents(p.as_mut_ptr());
                rec.push(label.clone(), format!("{r}"));
            }
            ImpOp::InPvs(a, bb) => {
                let mut p = in_box(b, *a);
                let mut q = in_box(b, *bb);
                let r = imp.inPVS(p.as_mut_ptr(), q.as_mut_ptr());
                rec.push(label.clone(), format!("{r}"));
            }
            ImpOp::EntityData => {
                let p = imp.BSPEntityData();
                rec.push(label.clone(), format!("{}", p == qcommon::cm::load::CM_EntityString()));
            }
            ImpOp::ModelBounds(m) => {
                let mut angles = [0f32, if *m & 1 != 0 { 30.0 } else { 0.0 }, 0.0];
                let mut mins = [7f32; 3];
                let mut maxs = [7f32; 3];
                let mut origin = [7f32; 3];
                if rec.step(&label, || {
                    imp.BSPModelMinsMaxsOrigin(
                        *m as c_int,
                        angles.as_mut_ptr(),
                        mins.as_mut_ptr(),
                        maxs.as_mut_ptr(),
                        origin.as_mut_ptr(),
                    )
                }) {
                    failed = true;
                    return;
                }
                rec.push(format!("{label} result"), format!("{mins:?} {maxs:?} {origin:?}"));
            }
            ImpOp::Memory(n) => {
                // the zone's free total depends on what ran before (the
                // other side's cvars...): what the allocation took
                let before = imp.AvailableMemory();
                let p = imp.GetMemory(*n as c_int);
                std::ptr::write_bytes(p as *mut u8, 0x5a, *n as usize);
                mem.push(p);
                // (the zone's state is the sides' together: a remainder
                // under MINFRAGMENT goes with the block, so the exact
                // amount can differ by up to 64 bytes and the header)
                let took = before - imp.AvailableMemory();
                rec.push(label.clone(), format!("{}", took >= *n as c_int && took <= *n as c_int + 160));
                if mem.len() > 2 {
                    imp.FreeMemory(mem.remove(0));
                }
            }
            ImpOp::Hunk(n) => {
                let p = imp.HunkAlloc(*n as c_int);
                rec.push(label.clone(), format!("{}", p.is_null()));
            }
            ImpOp::PolyCreate(color, n) => {
                let mut pts: Vec<[f32; 3]> = (0..*n).map(|i| [i as f32, 2.0 * i as f32, -(i as f32)]).collect();
                let id = imp.DebugPolygonCreate(*color, *n as c_int, pts.as_mut_ptr() as *mut vec3_t);
                rec.push(label.clone(), format!("{id}"));
            }
            ImpOp::PolyShow(id, color, n) => {
                let mut pts: Vec<[f32; 3]> = (0..*n).map(|i| [-(i as f32), 3.0, i as f32 * 0.5]).collect();
                let id = (*id as c_int).min(q3sv::sv_bot::bot_maxdebugpolys - 1);
                if c {
                    q3ref_server_poly_show(id, *color, *n as c_int, pts.as_mut_ptr());
                } else {
                    q3sv::sv_bot::BotImport_DebugPolygonShow(id, *color, *n as c_int, pts.as_mut_ptr() as *mut vec3_t);
                }
                rec.out(label.clone());
            }
            ImpOp::PolyDelete(id) => {
                let id = (*id as c_int).min(q3sv::sv_bot::bot_maxdebugpolys - 1);
                imp.DebugPolygonDelete(id);
                rec.out(label.clone());
            }
            ImpOp::Line(w) => {
                let id = imp.DebugLineCreate();
                let mut s = [1f32, 2.0, 3.0];
                let mut e = [4f32, 5.0, 6.0];
                if *w == 1 {
                    imp.DebugLineShow(id, s.as_mut_ptr(), e.as_mut_ptr(), 3);
                } else if *w == 2 {
                    imp.DebugLineDelete(id);
                }
                rec.push(label.clone(), format!("{id}"));
                rec.out("line output");
            }
            ImpOp::ClientCommand(cl, s) => {
                let cmd = cs(["say hi", "score", "team red", "follow 1"][*s as usize]);
                let n = (*cl as c_int).min(sv_maxclients_of() as c_int - 1);
                if rec.step(&label, || imp.BotClientCommand(n, cmd.as_ptr() as *mut c_char)) {
                    failed = true;
                    return;
                }
            }
            ImpOp::Draw(v) => {
                // the C reads client 0's entity unchecked
                let svs = &mut *svs_of(c);
                if (*svs.clients).gentity.is_null() {
                    (*svs.clients).gentity = gent(0);
                }
                set_cvar("bot_debug", "1");
                set_cvar("bot_highlightarea", &format!("{v}"));
                failed |= rec.step(&label, || {
                    side!(c, ref_BotDrawDebugPolygons, q3sv::sv_bot::BotDrawDebugPolygons, (Some(draw_poly), *v))
                });
            }
            ImpOp::Alloc => {
                let mut r = 0;
                failed |= rec.step(&label, || { r = side!(c, ref_SV_BotAllocateClient, q3sv::sv_bot::SV_BotAllocateClient, ()) });
                rec.push(format!("{label} result"), format!("{r}"));
            }
            ImpOp::Free(n) => {
                if rec.step(&label, || {
                    side!(c, ref_SV_BotFreeClient, q3sv::sv_bot::SV_BotFreeClient, ((*n as c_int).min(sv_maxclients_of() as c_int - 1)))
                }) {
                    failed = true;
                    return;
                }
            }
            ImpOp::Console(cl, n) => {
                let cln = (*cl as c_int).min(sv_maxclients_of() as c_int - 1);
                let svs = &mut *svs_of(c);
                let clp = &mut *svs.clients.add(cln as usize);
                // a few reliable commands for it to hand out
                clp.reliableSequence = clp.reliableAcknowledge + (*n as c_int % 5);
                for i in 0..5 {
                    let k = ((clp.reliableAcknowledge + 1 + i) & 63) as usize;
                    fill(&mut clp.reliableCommands[k], format!("print \"m{i}\"").as_bytes());
                }
                let mut buf = [0x41 as c_char; 64];
                let mut r = 0;
                failed |= rec.step(&label, || {
                    r = side!(c, ref_SV_BotGetConsoleMessage, q3sv::sv_bot::SV_BotGetConsoleMessage, (
                        cln,
                        buf.as_mut_ptr(),
                        (*n as c_int).min(64)
                    ))
                });
                rec.push(format!("{label} result"), format!("{r} {}", cbuf(&buf)));
            }
            ImpOp::Snapshot(cl, s) => {
                let cln = (*cl as c_int).min(sv_maxclients_of() as c_int - 1);
                let r = side!(c, ref_SV_BotGetSnapshotEntity, q3sv::sv_bot::SV_BotGetSnapshotEntity, (cln, *s as c_int));
                rec.push(label.clone(), format!("{r}"));
            }
            ImpOp::Files(ofs, origin) => {
                let name = cs("botfs.dat");
                let data: Vec<u8> = (0..40u8).map(|i| i.wrapping_mul(7)).collect();
                let mut f: c_int = 0;
                let mut r = Vec::new();
                r.push(imp.FS_FOpenFile(name.as_ptr(), &mut f, FS_WRITE));
                r.push(imp.FS_Write(data.as_ptr() as *const c_void, data.len() as c_int, f));
                imp.FS_FCloseFile(f);
                r.push(imp.FS_FOpenFile(name.as_ptr(), &mut f, FS_READ));
                r.push(imp.FS_Seek(f, *ofs as std::ffi::c_long, *origin as c_int));
                let mut buf = [0xeeu8; 8];
                r.push(imp.FS_Read(buf.as_mut_ptr() as *mut c_void, buf.len() as c_int, f));
                imp.FS_FCloseFile(f);
                rec.push(label.clone(), format!("{r:?} {buf:?}"));
            }
        } });
        if e {
            rec.push(format!("{label} failed"), cut_at_error(&norm_output(&take_output())));
            return;
        }
        rec.out("output");
        if failed {
            return;
        }
    }
    for p in mem {
        imp.FreeMemory(p);
    }
    rec.state("svs", || dump_svs(c));
    // the C's debug polygons, the port's (both bot_maxdebugpolys of them)
    let polys = if c { ref_w_debugpolygons() as *const u8 } else { q3sv::sv_bot::debugpolygons as *const u8 };
    let n = q3sv::sv_bot::bot_maxdebugpolys.max(0) as usize * size_of::<q3sv::sv_bot::bot_debugpoly_t>();
    rec.state("debug polygons", || hex(std::slice::from_raw_parts(polys, n)));
}

/// The C's BotImport_DebugPolygonShow (it is in the import table only
/// through Create).
unsafe fn q3ref_server_poly_show(id: c_int, color: c_int, n: c_int, pts: *mut [f32; 3]) {
    extern "C" {
        fn ref_BotImport_DebugPolygonShow(id: c_int, color: c_int, numPoints: c_int, points: *mut [f32; 3]);
    }
    ref_BotImport_DebugPolygonShow(id, color, n, pts);
}

// ---------------------------------------------------------------- the scenario

/// The addresses packets come from: 0..4 on the LAN, 4 and 5 not (they
/// go through the authorize server), 6 the authorize server itself.
fn addr(k: u8) -> netadr_t {
    match k {
        0..=3 => ip(192, 168, 1, 10 + k, 27960 + k as u16),
        4 => ip(1, 2, 3, 4, 27960),
        5 => ip(5, 6, 7, 8, 1234),
        _ => ip(192, 246, 40, 56, 27952),
    }
}

#[derive(Debug, Clone)]
enum Oob {
    GetStatus,
    GetInfo,
    GetChallenge,
    Connect { proto_ok: bool, challenge_ok: bool, name: u8, extra: u8, qport: u16 },
    Authorize { from_auth: bool, of: u8, verdict: u8 },
    Rcon { pass: u8, cmd: u8 },
    Disconnect,
    Junk(Vec<u8>),
}

#[derive(Debug, Clone)]
struct ClientMsg {
    commands: Vec<u8>,
    cmd_seq: u8,
    moves: u8,
    nodelta: bool,
    serverid: u8,
    rel_back: u8,
    msg_back: u8,
    tail: u8,
    seed: u32,
}

#[derive(Debug, Clone)]
enum Step {
    Frame(u8),
    Oob(u8, Oob),
    Msg(u8, ClientMsg),
    Cmd(u8, u8),
    Sys(u16, [u8; 8]),
    Ent(u8, [u8; 3], u8, bool),
    Cvar(u8, u8),
}

fn oob() -> impl Strategy<Value = Oob> {
    prop_oneof![
        1 => Just(Oob::GetStatus),
        1 => Just(Oob::GetInfo),
        3 => Just(Oob::GetChallenge),
        4 => (prop_oneof![9 => Just(true), 1 => Just(false)], prop_oneof![9 => Just(true), 1 => Just(false)], any::<u8>(), any::<u8>(), any::<u16>())
            .prop_map(|(proto_ok, challenge_ok, name, extra, qport)| Oob::Connect { proto_ok, challenge_ok, name, extra, qport }),
        2 => (any::<bool>(), 0u8..7, 0u8..5).prop_map(|(from_auth, of, verdict)| Oob::Authorize { from_auth, of, verdict }),
        1 => (0u8..3, 0u8..6).prop_map(|(pass, cmd)| Oob::Rcon { pass, cmd }),
        1 => Just(Oob::Disconnect),
        1 => prop::collection::vec(32u8..127, 0..30).prop_map(Oob::Junk),
    ]
}

fn client_msg() -> impl Strategy<Value = ClientMsg> {
    (
        prop::collection::vec(0u8..24, 0..3),
        prop_oneof![8 => Just(0u8), 1 => Just(1u8), 1 => Just(2u8)],
        prop_oneof![3 => Just(0u8), 6 => 1u8..4, 1 => 30u8..36],
        prop_oneof![4 => Just(false), 1 => Just(true)],
        prop_oneof![8 => Just(0u8), 1 => Just(1u8), 1 => Just(2u8)],
        prop_oneof![6 => Just(0u8), 1 => 1u8..80],
        prop_oneof![6 => Just(0u8), 1 => 1u8..40],
        prop_oneof![12 => Just(0u8), 1 => 1u8..4],
        any::<u32>(),
    )
        .prop_map(|(commands, cmd_seq, moves, nodelta, serverid, rel_back, msg_back, tail, seed)| ClientMsg {
            commands,
            cmd_seq,
            moves,
            nodelta,
            serverid,
            rel_back,
            msg_back,
            tail,
            seed,
        })
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        6 => (1u8..120).prop_map(Step::Frame),
        5 => (prop_oneof![4 => 0u8..4, 1 => 4u8..7], oob()).prop_map(|(a, o)| Step::Oob(a, o)),
        9 => (0u8..4, client_msg()).prop_map(|(k, m)| Step::Msg(k, m)),
        2 => (0u8..21, any::<u8>()).prop_map(|(c, a)| Step::Cmd(c, a)),
        6 => (any::<u16>(), any::<[u8; 8]>()).prop_map(|(n, a)| Step::Sys(n, a)),
        3 => (0u8..24, any::<[u8; 3]>(), any::<u8>(), prop_oneof![5 => Just(true), 1 => Just(false)]).prop_map(|(e, p, f, l)| Step::Ent(e, p, f, l)),
        1 => (0u8..9, any::<u8>()).prop_map(|(v, x)| Step::Cvar(v, x)),
    ]
}

#[derive(Debug, Clone)]
struct Scn {
    map: Option<MapSpec>,
    shipped: u8,
    maxclients: u8,
    pure: bool,
    dedicated: u8,
    fps: u8,
    steps: Vec<Step>,
}

/// The test's model of each client slot's other end: the netchan sequence
/// it sends with, its qport, the last usercmd, the commands it sent.
#[derive(Clone, Copy)]
struct Peer {
    seq: i32,
    qport: u16,
    addr: u8,
    reliable: i32,
    cmd: usercmd_t,
}

impl Default for Peer {
    fn default() -> Peer {
        unsafe { zeroed() }
    }
}

const NAMES: [&str; 6] = ["Player", "^1Red^7Guy", "Bot", "a\"b", "loooooooooooooooooooooooooooooooooooooong", ""];

/// The client commands the clients send.
fn client_command(k: u8, cl: &client_t) -> String {
    let dl = ["dl/file.txt", "dl/small.txt", "dl/empty.txt", "baseq3/pak0.pk3", "../x.txt", "nofile.pk3", "dl/none.txt", TEST_PK3];
    match k {
        0 => "say hello".into(),
        1 => "userinfo \"\\name\\Changed\\rate\\4000\\snaps\\30\\cl_voip\\1\"".into(),
        2 => "userinfo \"\\name\\x\\rate\\90000\\snaps\\0\"".into(),
        3 => format!("download {}", dl[(cl.downloadCount as usize + cl.reliableSequence as usize) % dl.len()]),
        4 | 5 => format!("nextdl {}", cl.downloadClientBlock + (k as c_int - 4)),
        6 => "stopdl".into(),
        7 => "donedl".into(),
        8 => "disconnect".into(),
        9 => format!("cp {} @ 1 2 3", cl.challenge),
        10 => "cp 0 @".into(),
        11 => "vdr".into(),
        12 => "team red".into(),
        13 => "score".into(),
        14 => format!("download {TEST_PK3}"),
        15 => "nextdl -1".into(),
        16 => "nextdl 99".into(),
        17 => "userinfo \"\\name\\^3Col\\rate\\0\\ip\\1.2.3.4\"".into(),
        18 => "".into(),
        19 => "cp".into(),
        _ => "tell 0 hi".into(),
    }
}

const RCON: [&str; 6] = ["status", "serverinfo", "echo hi there", "dumpuser Player0", "systeminfo", "say from rcon"];

fn con_command(k: u8, a: u8) -> String {
    let who = ["Player0", "Player1", "all", "allbots", "nobody", "0", "1", "3", "x"][a as usize % 9];
    match k {
        0 => "status".into(),
        1 => "serverinfo".into(),
        2 => "systeminfo".into(),
        3 => format!("dumpuser {who}"),
        4 => format!("kick {who}"),
        5 => format!("clientkick {}", a as i32 % 6 - 1),
        6 => format!("banUser {who}"),
        7 => format!("banClient {}", a % 4),
        8 => "heartbeat".into(),
        9 => "sectorlist".into(),
        10 => format!("map_restart {}", a % 3),
        11 => "map_restart".into(),
        12 => "say console".into(),
        13 => "killserver".into(),
        14 => "dumpuser".into(),
        15 => "kick".into(),
        16 => "map nosuchmap".into(),
        17 => "clientkick".into(),
        18 => "banClient".into(),
        _ => "status extra".into(),
    }
}

/// The game system calls a step makes: the number, then for each
/// argument its kind:
/// i small int, c client number (-1 too: the C checks it), C a client
/// number in range (the C indexes svs.clients with it unchecked), e game entity, v vec3, p scratch,
/// s string, n size, f float, x anything (logged only), t trace_t,
/// k cvar name, g configstring index, h the open file handle (0 or the
/// one the run opened: the C reads an unopened handle's NULL FILE), o an
/// open mode (read, or a bad one: a file one side wrote would be there
/// for the other), m portal open flag, q a point count, d a polygon id.
/// G_FS_FCLOSE_FILE is left out (the handle stays open for the others),
/// and so are G_LOCATE_GAME_DATA (the game's entities stay where the test
/// has them) and G_REAL_TIME (the wall clock).
const SYSCALLS: &[(u32, &str)] = &[
    (G_PRINT, "s"),
    (G_ERROR, "s"),
    (G_MILLISECONDS, ""),
    (G_CVAR_REGISTER, "pksi"),
    (G_CVAR_UPDATE, "p"),
    (G_CVAR_SET, "ks"),
    (G_CVAR_VARIABLE_INTEGER_VALUE, "k"),
    (G_CVAR_VARIABLE_STRING_BUFFER, "kpn"),
    (G_ARGC, ""),
    (G_ARGV, "ipn"),
    (G_SEND_CONSOLE_COMMAND, "is"),
    (G_FS_FOPEN_FILE, "spo"),
    (G_FS_READ, "pnh"),
    (G_FS_WRITE, "pnh"),
    (G_FS_GETFILELIST, "sspn"),
    (G_FS_SEEK, "hii"),
    (G_DROP_CLIENT, "cs"),
    (G_SEND_SERVER_COMMAND, "cs"),
    (G_LINKENTITY, "e"),
    (G_UNLINKENTITY, "e"),
    (G_ENTITIES_IN_BOX, "vvpn"),
    (G_ENTITY_CONTACT, "vve"),
    (G_ENTITY_CONTACTCAPSULE, "vve"),
    (G_TRACE, "tvvvvii"),
    (G_TRACECAPSULE, "tvvvvii"),
    (G_POINT_CONTENTS, "vi"),
    (G_SET_BRUSH_MODEL, "es"),
    (G_IN_PVS, "vv"),
    (G_IN_PVS_IGNORE_PORTALS, "vv"),
    (G_SET_CONFIGSTRING, "gs"),
    (G_GET_CONFIGSTRING, "gpn"),
    (G_SET_USERINFO, "cs"),
    (G_GET_USERINFO, "cpn"),
    (G_GET_SERVERINFO, "pn"),
    (G_ADJUST_AREA_PORTAL_STATE, "em"),
    (G_AREAS_CONNECTED, "ii"),
    (G_BOT_ALLOCATE_CLIENT, ""),
    (G_BOT_FREE_CLIENT, "c"),
    (G_GET_USERCMD, "cp"),
    (G_GET_ENTITY_TOKEN, "pn"),
    (G_DEBUG_POLYGON_CREATE, "iqv"),
    (G_DEBUG_POLYGON_DELETE, "d"),
    (G_SNAPVECTOR, "v"),
    (BOTLIB_SETUP, ""),
    (BOTLIB_SHUTDOWN, ""),
    (BOTLIB_START_FRAME, "f"),
    (BOTLIB_GET_SNAPSHOT_ENTITY, "Ci"),
    (BOTLIB_GET_CONSOLE_MESSAGE, "Cpn"),
    (BOTLIB_USER_COMMAND, "Cp"),
    (BOTLIB_AAS_TIME, ""),
    (BOTLIB_AAS_PREDICT_CLIENT_MOVEMENT, "xxxxxxxxxfxxx"),
    (BOTLIB_EA_ACTION, "xx"),
    (TRAP_MEMSET, "pin"),
    (TRAP_MEMCPY, "ppn"),
    (TRAP_STRNCPY, "psn"),
    (TRAP_SIN, "f"),
    (TRAP_COS, "f"),
    (TRAP_ATAN2, "ff"),
    (TRAP_SQRT, "f"),
    (TRAP_FLOOR, "f"),
    (TRAP_CEIL, "f"),
    (TRAP_MATRIXMULTIPLY, "ppp"),
    (TRAP_ANGLEVECTORS, "vppp"),
    (TRAP_PERPENDICULARVECTOR, "pv"),
];

/// The game's scratch memory: strings, vectors and buffers the system
/// calls' pointers point into; the same address on both sides.
struct Scratch {
    buf: Vec<u8>,
    init: Vec<u8>,
}

const SCRATCH: usize = 1 << 16;
/// Where the long string is (after the short ones, before the vectors).
const LONG_AT: usize = 0x2000;
const STRINGS: &[&str] = &[
    "hello\n",
    "*1",
    "*0",
    "*99",
    "notamodel",
    "dl/small.txt",
    "out.txt",
    "dl/none.txt",
    "\\name\\Game\\rate\\5000",
    "cs \"text\"",
    "print \"%s %d\"\n",
    "",
    "dl",
    ".txt",
    "echo from game\n",
    "status\n",
];
const CVARS: &[&str] = &["g_t0", "g_t1", "sv_hostname", "g_gametype", "sv_running", "vm_game"];

impl Scratch {
    fn new() -> Scratch {
        let mut buf = vec![0u8; SCRATCH];
        // a string of 1500 characters at LONG_AT
        for i in 0..1500 {
            buf[LONG_AT + i] = b'a' + (i % 26) as u8;
        }
        // strings at 0x100 * k
        for (k, s) in STRINGS.iter().chain(CVARS.iter()).enumerate() {
            buf[k * 0x100..k * 0x100 + s.len()].copy_from_slice(s.as_bytes());
        }
        // vectors from 0x4000: small floats
        for i in 0..1024 {
            let v = ((i * 37 % 200) as f32 - 100.0) * 0.75;
            buf[0x4000 + i * 4..0x4000 + i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        // buffers from 0x8000: a pattern (some vmCvar_t handles in range)
        for i in 0x8000..SCRATCH {
            buf[i] = (i % 7) as u8;
        }
        Scratch { init: buf.clone(), buf }
    }
    fn reset(&mut self) {
        self.buf.copy_from_slice(&self.init);
    }
    fn at(&mut self, off: usize) -> isize {
        self.buf.as_mut_ptr() as isize + off as isize
    }
}

/// The botlib's system call numbers (BOTLIB_*, 200..=581 with gaps) the
/// game passes through to the botlib, without the ones SYSCALLS has with
/// their own argument kinds.
fn botlib_traps() -> Vec<u32> {
    let special = [BOTLIB_GET_SNAPSHOT_ENTITY, BOTLIB_GET_CONSOLE_MESSAGE, BOTLIB_USER_COMMAND, BOTLIB_START_FRAME, BOTLIB_AAS_PREDICT_CLIENT_MOVEMENT];
    (200..=211).chain(300..=318).chain(400..=423).chain(500..=581).filter(|n| !special.contains(n)).collect()
}

unsafe fn syscall_args(sc: &mut Scratch, which: u16, a: &[u8; 8], b: &([f32; 3], [f32; 3]), fh: c_int) -> (Vec<isize>, String) {
    let maxc = sv_maxclients_of() as isize;
    let traps = botlib_traps();
    let (num, sig): (u32, String) = if which & 3 == 3 {
        // a botlib pass-through with anything as arguments (the fake
        // logs them)
        (traps[(which as usize >> 2) % traps.len()], "xxxxxxxxxxxx".into())
    } else {
        // (by which / 16, so that every entry is reached whatever
        // which & 3 is)
        let (n, s) = SYSCALLS[(which as usize >> 4) % SYSCALLS.len()];
        (n, s.into())
    };
    let mut args = vec![num as isize];
    for (i, k) in sig.chars().enumerate() {
        let r = a[i % 8].wrapping_add((i as u8).wrapping_mul(31)) as isize;
        let v = match k {
            'i' => r % 9 - 2,
            'c' => {
                if r % 11 == 0 {
                    -1
                } else {
                    r % maxc.max(1)
                }
            }
            // a client the C indexes unchecked: in range
            'C' => r % maxc.max(1),
            'e' => gent((r % 24) as usize) as isize,
            'v' => {
                // a point in the map, written into the scratch vectors
                let p = in_box(b, [a[i % 8], a[(i + 3) % 8], a[(i + 5) % 8]]);
                let off = 0x4000 + (r as usize % 64) * 12;
                for j in 0..3 {
                    sc.buf[off + j * 4..off + j * 4 + 4].copy_from_slice(&p[j].to_le_bytes());
                }
                sc.at(off)
            }
            'p' | 't' => sc.at(0x8000 + (r as usize % 32) * 0x100),
            's' => {
                if r % 9 == 0 {
                    // the long string (configstrings sent in bcs chunks)
                    sc.at(LONG_AT)
                } else {
                    sc.at((r as usize % STRINGS.len()) * 0x100)
                }
            }
            'k' => sc.at((STRINGS.len() + r as usize % CVARS.len()) * 0x100),
            'n' => r % 70,
            'q' => r % 9,
            'd' => r % (q3sv::sv_bot::bot_maxdebugpolys.max(1) as isize),
            'f' => ((r as f32 - 128.0) * 0.37).to_bits() as isize,
            'g' => {
                if r % 13 == 0 {
                    1024 + r % 3 - 1
                } else {
                    r % 40
                }
            }
            'h' => {
                if r % 5 == 0 {
                    0
                } else {
                    fh as isize
                }
            }
            'o' => {
                if r % 4 == 0 {
                    7
                } else {
                    0
                }
            }
            'm' => r & 1,
            _ => {
                if r & 1 == 0 {
                    r
                } else {
                    sc.at(0x8000 + r as usize)
                }
            }
        };
        args.push(v);
    }
    while args.len() < 14 {
        args.push(0);
    }
    (args, sig)
}

/// The cvars a step may set (name, values).
fn cvar_step(v: u8, x: u8) -> (&'static str, String) {
    match v {
        0 => ("sv_hostname", format!("host{x}")),
        1 => ("sv_maxRate", format!("{}", x as i32 * 100)),
        2 => ("sv_floodProtect", format!("{}", x & 1)),
        3 => ("sv_minPing", format!("{}", x % 3 * 50)),
        4 => ("sv_maxPing", format!("{}", x % 3 * 100)),
        5 => ("sv_timeout", format!("{}", x % 4)),
        6 => ("sv_privateClients", format!("{}", x % 3)),
        // latched: the next map takes it (SV_ChangeMaxClients)
        8 => ("sv_maxclients", format!("{}", 4 + x % 6)),
        _ => ("sv_padPackets", format!("{}", x % 3)),
    }
}

/// Runs a connectionless packet through SV_PacketEvent.
unsafe fn oob_packet(c: bool, from: netadr_t, text: &[u8], compress: bool) {
    let mut buf = vec![0u8; MAX_MSGLEN as usize];
    let mut d = vec![0xffu8; 4];
    d.extend_from_slice(text);
    d.push(0);
    let mut m = msg_with(&mut buf, &d);
    if compress {
        qcommon::huffman::Huff_Compress(&mut m as *mut msg_t as *mut _, 12);
    }
    side!(c, ref_SV_PacketEvent, q3sv::sv_main::SV_PacketEvent, (from, &mut m));
}

/// What client slot k's other end sends: the CL_WritePacket layout,
/// encoded as CL_Netchan_Encode does, after the netchan header.
unsafe fn client_packet(c: bool, peer: &mut Peer, k: usize, m: &ClientMsg) -> Option<(netadr_t, Vec<u8>)> {
    let svs = &*svs_of(c);
    let sv = &*sv_of(c);
    if svs.clients.is_null() {
        return None;
    }
    let cl = &*svs.clients.add(k);
    let mut data = vec![0u8; MAX_MSGLEN as usize];
    let mut msg: msg_t = zeroed();
    MSG_Init(&mut msg, data.as_mut_ptr(), data.len() as c_int);
    MSG_Bitstream(&mut msg);
    let server_id = match m.serverid {
        0 => sv.serverId,
        1 => sv.serverId - 1,
        _ => sv.restartedServerId,
    };
    let msg_ack = cl.netchan.outgoingSequence - 1 - m.msg_back as c_int;
    let rel_ack = cl.reliableSequence - (m.rel_back as c_int).min(cl.reliableSequence - cl.reliableAcknowledge).max(0);
    MSG_WriteLong(&mut msg, server_id);
    MSG_WriteLong(&mut msg, msg_ack);
    MSG_WriteLong(&mut msg, rel_ack);
    for (i, &k) in m.commands.iter().enumerate() {
        let s = client_command(k, cl);
        let i = i as c_int;
        let seq = match m.cmd_seq {
            0 => cl.lastClientCommand + 1 + i,
            1 => cl.lastClientCommand + 2 + i,
            _ => cl.lastClientCommand - i,
        };
        MSG_WriteByte(&mut msg, clc_clientCommand as c_int);
        MSG_WriteLong(&mut msg, seq);
        let t = cs(&s);
        MSG_WriteString(&mut msg, t.as_ptr());
        peer.reliable = seq;
    }
    if m.moves > 0 {
        MSG_WriteByte(&mut msg, if m.nodelta { clc_moveNoDelta } else { clc_move } as c_int);
        MSG_WriteByte(&mut msg, m.moves as c_int);
        let key = sv.checksumFeed
            ^ msg_ack
            ^ qcommon::common::Com_HashKey(
                cl.reliableCommands[(rel_ack & (MAX_RELIABLE_COMMANDS - 1)) as usize].as_ptr() as *mut c_char,
                32,
            );
        let mut s = m.seed;
        for i in 0..m.moves {
            let mut next = || {
                s = s.wrapping_mul(1103515245).wrapping_add(12345);
                (s >> 8) as i32
            };
            let mut cmd = peer.cmd;
            cmd.serverTime = svs.time + i as c_int * 8 + next() % 50 - 10;
            cmd.angles[0] = next() & 0xffff;
            cmd.angles[1] = if next() & 1 == 0 { cmd.angles[1] } else { next() & 0xffff };
            cmd.buttons = next() & 0x3;
            cmd.forwardmove = (next() % 127) as i8 as _;
            cmd.weapon = (next() & 7) as u8 as _;
            MSG_WriteDeltaUsercmdKey(&mut msg, key, &mut peer.cmd, &mut cmd);
            peer.cmd = cmd;
        }
    }
    match m.tail {
        0 => MSG_WriteByte(&mut msg, clc_EOF as c_int),
        1 => MSG_WriteByte(&mut msg, 77),
        2 => {}
        _ => {
            MSG_WriteByte(&mut msg, clc_clientCommand as c_int);
            MSG_WriteLong(&mut msg, cl.lastClientCommand + 1);
        }
    }
    // CL_Netchan_Encode
    let size = msg.cursize as usize;
    if size > 12 {
        let string = cl.reliableCommands[(rel_ack & (MAX_RELIABLE_COMMANDS - 1)) as usize].as_ptr() as *const u8;
        let mut index = 0;
        let mut key = (cl.challenge ^ server_id ^ msg_ack) as u8;
        for i in 12..size {
            if *string.add(index) == 0 {
                index = 0;
            }
            let ch = *string.add(index);
            let ch = if ch > 127 || ch == b'%' { b'.' } else { ch };
            key ^= ((ch as c_int) << (i & 1)) as u8;
            index += 1;
            data[i] ^= key;
        }
    }
    peer.seq += 1;
    let mut p = Vec::new();
    p.extend_from_slice(&peer.seq.to_le_bytes());
    p.extend_from_slice(&peer.qport.to_le_bytes());
    p.extend_from_slice(&data[..size]);
    Some((addr(peer.addr), p))
}

/// A map change with a new sv_maxclients (SV_ChangeMaxClients) leaves the
/// C's netchan_end_queue of a client with an empty queue pointing into the
/// freed client array (see sv_init.rs); the C writes through it when a
/// message is queued behind unsent fragments. This puts it where the port
/// puts it, &netchan_start_queue. Anywhere else it changes nothing (an
/// empty queue's end pointer is already that).
unsafe fn repair_c_queues() {
    let svs = &*svs_of(true);
    if svs.clients.is_null() {
        return;
    }
    for i in 0..sv_maxclients_of() {
        let cl = svs.clients.add(i);
        if !(*cl).netchan_end_queue.is_null() && (*cl).netchan_start_queue.is_null() {
            (*cl).netchan_end_queue = std::ptr::addr_of_mut!((*cl).netchan_start_queue);
        }
    }
}

/// The side's server shut down (as Com_Error or killserver would).
unsafe fn shutdown_side(c: bool) {
    if c {
        repair_c_queues();
    }
    let svs = &*svs_of(c);
    if svs.initialized != 0 {
        qcommon::cvar::Cvar_Set2(cs("sv_running").as_ptr(), cs("1").as_ptr(), 1);
        let m = cs("test over\n");
        guarded(|| unsafe { side!(c, ref_SV_Shutdown, q3sv::sv_init::SV_Shutdown, (m.as_ptr() as *mut c_char)) });
    }
}

/// Closes the file handles a side left open (the game's).
unsafe fn close_handles() {
    for h in 1..64 {
        guarded(|| unsafe { qcommon::files::FS_FCloseFile(h) });
    }
}

/// What the server shows of its state, by default in place of the svs/sv
/// dumps: the status command (each client's state, score, ping, name,
/// address, rate), and through the game's system calls every configstring
/// and each client's userinfo. Empty while no server and game are up.
unsafe fn server_view(c: bool) -> String {
    take_output();
    let svs = &*svs_of(c);
    if (*qcommon::common::com_sv_running).integer == 0 || svs.clients.is_null() || (*gvm_of(c)).is_null() {
        return String::new();
    }
    let mut v = String::new();
    guarded(|| unsafe { ccmd(c, "status")() });
    v += &norm_output(&take_output());
    let mut buf = [0 as c_char; 1024];
    let mut sys = |v: &mut String, what: &str, call: c_int, i: usize| {
        buf[0] = 0;
        let mut args = [call as isize, i as isize, buf.as_mut_ptr() as isize, buf.len() as isize, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        guarded(|| unsafe {
            side!(c, ref_SV_GameSystemCalls, q3sv::sv_game::SV_GameSystemCalls, (args.as_mut_ptr()));
        });
        if buf[0] != 0 {
            *v += &format!("{what} {i}: {}\n", cbuf(&buf));
        }
    };
    for i in 0..MAX_CONFIGSTRINGS as usize {
        sys(&mut v, "cs", G_GET_CONFIGSTRING as c_int, i);
    }
    for i in 0..sv_maxclients_of() {
        sys(&mut v, "userinfo", G_GET_USERINFO as c_int, i);
    }
    v += &norm_output(&take_output());
    v
}

unsafe fn scenario_run(c: bool, rec: &mut Rec, s: &Scn, mapname: &str, sc: &mut Scratch, b: ([f32; 3], [f32; 3])) {
    sc.reset();
    // the arguments G_ARGC/G_ARGV read are the last command tokenized,
    // which is shared (qcommon): none, for both sides
    qcommon::cmd::Cmd_TokenizeString(c"".as_ptr());
    // the cvars the case runs with
    for (n, v) in [
        ("sv_maxclients", format!("{}", s.maxclients)),
        ("sv_pure", format!("{}", s.pure as u8)),
        ("dedicated", format!("{}", s.dedicated)),
        ("sv_fps", format!("{}", s.fps)),
        ("sv_hostname", "testhost".to_string()),
        ("rconPassword", "secret".into()),
        ("sv_privatePassword", "priv".into()),
        ("g_gametype", "0".into()),
        ("sv_allowDownload", "1".into()),
        ("sv_floodProtect", "1".into()),
        ("sv_strictAuth", "0".into()),
        ("bot_enable", "1".into()),
        ("sv_killserver", "0".into()),
    ] {
        qcommon::cvar::Cvar_Get(cs(n).as_ptr(), cs(&v).as_ptr(), 0);
        qcommon::cvar::Cvar_Set2(cs(n).as_ptr(), cs(&v).as_ptr(), 1);
    }
    qcommon::common::com_frameTime = sup_msec;
    // ("say" is registered only on a dedicated server)
    register_commands(c);
    let name = cs(mapname);
    let mut errored = false;
    let failed = rec.step("spawn", || unsafe {
        side!(c, ref_SV_SpawnServer, q3sv::sv_init::SV_SpawnServer, (name.as_ptr() as *mut c_char, 0))
    });
    if failed {
        errored = true;
    } else {
        rec.state("svs after spawn", || dump_svs(c));
        rec.state("sv after spawn", || dump_sv(c));
        rec.push("view after spawn", server_view(c));
    }
    let mut peers = [Peer::default(); MAX_CLIENTS as usize];
    // a file the game's reads and seeks use
    let mut fh: c_int = 0;
    if !errored {
        let n = cs("dl/file.txt");
        qcommon::files::FS_FOpenFileRead(n.as_ptr(), &mut fh, 1);
        // a read from the test pk3, which makes it downloadable
        let (n, mut h) = (cs(TEST_PK3_FILE), 0);
        qcommon::files::FS_FOpenFileRead(n.as_ptr(), &mut h, 1);
        if h != 0 {
            qcommon::files::FS_FCloseFile(h);
        }
        take_output();
    }
    let mut portals: Vec<(usize, isize)> = Vec::new();
    for (k, st) in s.steps.iter().enumerate() {
        if errored {
            break;
        }
        let label = format!("step {k} {st:?}");
        // after a killserver (or a failed map) there is no server: qcommon
        // hands packets to SV_PacketEvent only while sv_running is set, and
        // the game makes system calls only while it is loaded (the C
        // indexes the freed svs.clients otherwise)
        let running = (*qcommon::common::com_sv_running).integer != 0 && !(*svs_of(c)).clients.is_null();
        match st {
            Step::Oob(..) | Step::Msg(..) if !running => continue,
            Step::Sys(..) | Step::Ent(..) if !running || (*gvm_of(c)).is_null() => continue,
            _ => {}
        }
        let out_fn = |rec: &mut Rec, label: &str, f: &mut dyn FnMut()| -> bool {
            if std::env::var_os("Q3SV_TRACE").is_some() {
                eprintln!("{} {label}", if c { "C" } else { "port" });
            }
            let e = guarded(f);
            let o = norm_output(&take_output());
            if e {
                rec.push(label.to_string(), format!("{}<<Com_Error>>", cut_at_error(&o)));
            } else {
                rec.push(label.to_string(), o);
            }
            e
        };
        let e = match st {
            Step::Frame(ms) => {
                sup_msec += *ms as c_int;
                qcommon::common::com_frameTime = sup_msec;
                out_fn(rec, &label, &mut || unsafe { side!(c, ref_SV_Frame, q3sv::sv_main::SV_Frame, (*ms as c_int)) })
            }
            Step::Oob(a, o) => {
                let from = addr(*a);
                let svs = &*svs_of(c);
                let (text, compress) = match o {
                    Oob::GetStatus => ("getstatus xyz".to_string(), false),
                    Oob::GetInfo => ("getinfo abc".into(), false),
                    Oob::GetChallenge => ("getchallenge".into(), false),
                    Oob::Connect { proto_ok, challenge_ok, name, extra, qport } => {
                        let ch = svs
                            .challenges
                            .iter()
                            .find(|x| x.adr.ip == from.ip && x.adr.port == from.port)
                            .map(|x| x.challenge)
                            .unwrap_or(0);
                        let ch = if *challenge_ok { ch } else { ch ^ 0x55 };
                        let qp = if *qport & 7 == 0 { *qport } else { 1000 + *a as u16 };
                        peers_for_addr(&mut peers, *a, qp);
                        let nm = format!("{}{}", NAMES[*name as usize % NAMES.len()], a);
                        let ex = match extra % 6 {
                            0 => "\\password\\priv",
                            1 => "\\rate\\30000\\snaps\\40",
                            2 => "\\rate\\100",
                            _ => "",
                        };
                        (
                            format!(
                                "connect \"\\challenge\\{ch}\\qport\\{qp}\\protocol\\{}\\name\\{nm}{ex}\"",
                                if *proto_ok { 68 } else { 66 }
                            ),
                            true,
                        )
                    }
                    Oob::Authorize { from_auth: _, of, verdict } => {
                        let ch = svs
                            .challenges
                            .iter()
                            .find(|x| x.adr.ip == addr(*of).ip && x.adr.port == addr(*of).port)
                            .map(|x| x.challenge)
                            .unwrap_or(1234);
                        let v = ["accept", "deny", "unknown", "demo", "deny \"go away\""][*verdict as usize];
                        (format!("ipAuthorize {ch} {v} reason"), false)
                    }
                    Oob::Rcon { pass, cmd } => {
                        (format!("rcon {} {}", ["secret", "wrong", ""][*pass as usize], RCON[*cmd as usize]), false)
                    }
                    Oob::Disconnect => ("disconnect".into(), false),
                    Oob::Junk(j) => (String::from_utf8_lossy(j).into_owned(), false),
                };
                let from = match o {
                    Oob::Authorize { from_auth: true, .. } => addr(6),
                    _ => from,
                };
                if let Oob::Rcon { .. } = o {
                    mirrored(c, || out_fn(rec, &label, &mut || unsafe { oob_packet(c, from, text.as_bytes(), compress) }))
                } else {
                    out_fn(rec, &label, &mut || unsafe { oob_packet(c, from, text.as_bytes(), compress) })
                }
            }
            Step::Msg(kk, m) => {
                let n = (*kk as usize).min(sv_maxclients_of().saturating_sub(1));
                let svs = &*svs_of(c);
                if svs.clients.is_null() || (*svs.clients.add(n)).state < CS_CONNECTED {
                    continue;
                }
                let cl = &*svs.clients.add(n);
                if cl.netchan.remoteAddress.type_ != qcommon::net_chan::NA_IP {
                    continue;
                }
                let p = &mut peers[n];
                if p.qport != cl.netchan.qport as u16 || p.addr as usize >= 7 || addr(p.addr).ip != cl.netchan.remoteAddress.ip {
                    // the slot's peer: from its address and qport
                    let a = (0..7u8).find(|&a| addr(a).ip == cl.netchan.remoteAddress.ip).unwrap_or(0);
                    *p = Peer { seq: cl.netchan.incomingSequence, qport: cl.netchan.qport as u16, addr: a, ..Default::default() };
                }
                let Some((from, pkt)) = client_packet(c, p, n, m) else { continue };
                let mut buf = vec![0u8; MAX_MSGLEN as usize];
                out_fn(rec, &label, &mut || unsafe {
                    let mut mm = msg_with(&mut buf, &pkt);
                    side!(c, ref_SV_PacketEvent, q3sv::sv_main::SV_PacketEvent, (from, &mut mm))
                })
            }
            Step::Cmd(k, a) => {
                // 20: the map again (a running server's map change)
                let t = cs(&if *k == 20 { format!("map {mapname}") } else { con_command(*k, *a) });
                if *k == 12 {
                    mirrored(c, || out_fn(rec, &label, &mut || unsafe { qcommon::cmd::Cmd_ExecuteString(t.as_ptr()) }))
                } else {
                    out_fn(rec, &label, &mut || unsafe { qcommon::cmd::Cmd_ExecuteString(t.as_ptr()) })
                }
            }
            Step::Sys(which, a) => {
                let (mut args, _sig) = syscall_args(sc, *which, a, &b, fh);
                let mut r = 0isize;
                let e = mirrored(c, || out_fn(rec, &label, &mut || unsafe {
                    r = side!(c, ref_SV_GameSystemCalls, q3sv::sv_game::SV_GameSystemCalls, (args.as_mut_ptr()))
                }));
                if !e {
                    // the game marks a bot's entity (g_bot.c): a bot slot
                    // without SVF_BOT gets snapshots, and its netchan
                    // (never set up: netchan_end_queue NULL) is written
                    // through once a snapshot is fragmented
                    if args[0] == G_BOT_ALLOCATE_CLIENT as isize && r >= 0 {
                        (*gent(r as usize)).r.svFlags |= SVF_BOT;
                    }
                    if args[0] == G_ADJUST_AREA_PORTAL_STATE as isize {
                        portals.push((((args[1] - gent(0) as isize) / sup_gent_size as isize) as usize, args[2]));
                    }
                    // what the call returned and wrote
                    let ret = if args[0] == TRAP_STRNCPY as isize { (r - sc.at(0)).to_string() } else { r.to_string() };
                    rec.push(format!("{label} result"), format!("{ret} {}", hex(&sc.buf[0x8000..0x8000 + 32 * 0x100])));
                }
                e
            }
            Step::Ent(n, pos, f, link) => {
                let n = *n as usize;
                let g = &mut *gent(n);
                g.s.number = n as c_int;
                g.r.currentOrigin = in_box(&b, *pos);
                g.r.mins = [-15.0, -15.0, -24.0];
                g.r.maxs = [15.0, 15.0, 32.0];
                g.r.contents = if f & 1 != 0 { CONTENTS_BODY } else { 0 };
                g.r.svFlags = [0, SVF_NOCLIENT, SVF_BROADCAST, SVF_SINGLECLIENT, SVF_PORTAL, SVF_BOT, 0, 0][(f >> 1) as usize & 7];
                // (a bot slot's entity stays a bot's, as above)
                let svs = &*svs_of(c);
                if n < sv_maxclients_of() && !svs.clients.is_null() {
                    let cl = &*svs.clients.add(n);
                    if cl.state != 0 && cl.netchan.remoteAddress.type_ == qcommon::net_chan::NA_BOT {
                        g.r.svFlags |= SVF_BOT;
                    }
                }
                g.r.singleClient = (f >> 4) as c_int & 3;
                g.s.eType = (f >> 6) as c_int;
                g.s.origin = g.r.currentOrigin;
                g.s.pos.trBase = g.r.currentOrigin;
                g.s.origin2 = in_box(&b, [pos[2], pos[0], pos[1]]);
                if n < MAX_CLIENTS as usize {
                    let ps = &mut *gclient(n);
                    ps.clientNum = n as c_int;
                    ps.origin = g.r.currentOrigin;
                    ps.viewheight = 26;
                    ps.commandTime = sup_msec;
                }
                let mut args = [if *link { G_LINKENTITY } else { G_UNLINKENTITY } as isize, gent(n) as isize, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
                out_fn(rec, &label, &mut || unsafe {
                    side!(c, ref_SV_GameSystemCalls, q3sv::sv_game::SV_GameSystemCalls, (args.as_mut_ptr()));
                })
            }
            Step::Cvar(v, x) => {
                // as typed at the console (Cvar_Command): not forced, so a
                // latched cvar (sv_maxclients) waits for the next map;
                // Cvar_Set would force it, and the server would index
                // svs.clients past its end
                let (n, val) = cvar_step(*v, *x);
                let (n, val) = (cs(n), cs(&val));
                qcommon::cvar::Cvar_Set2(n.as_ptr(), val.as_ptr(), 0);
                take_output();
                false
            }
        };
        if c {
            repair_c_queues();
        }
        if e {
            errored = true;
            break;
        }
        if !c {
            cover_state(c);
        }
        rec.state(format!("{label} svs"), || dump_svs(c));
        rec.state(format!("{label} sv"), || dump_sv(c));
        rec.push(format!("{label} view"), server_view(c));
    }
    rec.push("scratch", hex(&sc.buf));
    if !c {
        cover(rec);
        // Q3SV_DUMP=1: the port's record, for looking at what a case did
        if std::env::var_os("Q3SV_DUMP").is_some() {
            for (l, t) in &rec.items {
                if !l.ends_with(" svs") && !l.ends_with(" sv") && !l.ends_with(" view") && !l.ends_with(" result") && l != "scratch" {
                    eprintln!("## {l}\n{t}");
                }
            }
        }
    }
    // the portals the game opened, closed again (the collision model is
    // shared)
    if !errored {
        for (e, open) in portals.into_iter().rev() {
            let mut args = [G_ADJUST_AREA_PORTAL_STATE as isize, gent(e) as isize, (open == 0) as isize, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            guarded(|| unsafe {
                side!(c, ref_SV_GameSystemCalls, q3sv::sv_game::SV_GameSystemCalls, (args.as_mut_ptr()));
            });
        }
        take_output();
        if c {
            repair_c_queues();
        }
        let svs = &*svs_of(c);
        if svs.initialized != 0 && (*qcommon::common::com_sv_running).integer != 0 {
            let m = cs("test over\n");
            let e = guarded(|| unsafe { side!(c, ref_SV_Shutdown, q3sv::sv_init::SV_Shutdown, (m.as_ptr() as *mut c_char)) });
            let o = norm_output(&take_output());
            rec.push("shutdown", if e { cut_at_error(&o) } else { o });
        }
    }
    shutdown_side(c);
    close_handles();
    take_output();
    // the side's state, back to none
    *gvm_of(c) = null_mut();
    qcommon::vm::VM_Clear();
    take_output();
}

/// On the C side, the port's game VM and server state stand in for the
/// C's while f runs: qcommon's Cmd_ExecuteString hands a command no one
/// registered to SV_GameCommand, which is the port's (qcommon is shared),
/// and SV_GameCommand reads only gvm and sv.state. f must not spawn or
/// shut down the server (nothing that calls Hunk_Clear); a Com_Error in it
/// shuts the stand-in down, which leaves the C's VM freed.
fn mirrored<T>(c: bool, f: impl FnOnce() -> T) -> T {
    if !c {
        return f();
    }
    unsafe {
        let g = q3sv::sv_main::gvm;
        let st = q3sv::sv_main::sv.state;
        q3sv::sv_main::gvm = ref_gvm;
        q3sv::sv_main::sv.state = ref_sv.state;
        let r = f();
        if q3sv::sv_main::gvm.is_null() {
            ref_gvm = null_mut();
        }
        q3sv::sv_main::gvm = g;
        q3sv::sv_main::sv.state = st;
        r
    }
}

/// What the port's runs reached, for the test's summary: client states
/// seen, steps run, steps that sent packets, downloads under way, the
/// Com_Errors.
static mut COVER: [usize; 7] = [0; 7];
const COVER_NAMES: [&str; 7] = ["cases", "steps", "steps sending packets", "client steps seen active", "client steps downloading", "Com_Error ends", "bot slots seen"];

unsafe fn cover(rec: &Rec) {
    COVER[0] += 1;
    for (l, t) in &rec.items {
        if l.starts_with("step ") && !l.ends_with(" svs") && !l.ends_with(" sv") && !l.ends_with(" view") && !l.ends_with(" result") {
            COVER[1] += 1;
            if t.contains("[packet ") {
                COVER[2] += 1;
            }
            if t.contains("<<Com_Error>>") {
                COVER[5] += 1;
            }
        }
    }
}

unsafe fn cover_state(c: bool) {
    let svs = &*svs_of(c);
    if svs.clients.is_null() {
        return;
    }
    for i in 0..sv_maxclients_of() {
        let cl = &*svs.clients.add(i);
        if cl.state == CS_ACTIVE {
            COVER[3] += 1;
        }
        if cl.download != 0 {
            COVER[4] += 1;
        }
        if cl.netchan.remoteAddress.type_ == qcommon::net_chan::NA_BOT && cl.state != 0 {
            COVER[6] += 1;
        }
    }
}

fn print_cover(what: &str) {
    unsafe {
        let v: Vec<String> = COVER.iter().zip(COVER_NAMES).map(|(n, s)| format!("{s} {n}")).collect();
        eprintln!("{what}: {}", v.join(", "));
        COVER = [0; 7];
    }
}

fn peers_for_addr(peers: &mut [Peer], a: u8, qport: u16) {
    for p in peers.iter_mut() {
        if p.addr == a && p.qport == qport {
            *p = Peer { addr: a, qport, ..Default::default() };
        }
    }
}

fn scenario(s: &Scn) {
    let mapname = if let Some(m) = &s.map {
        let bsp = build_map_ents(m, b"{\n\"classname\" \"worldspawn\"\n\"message\" \"gen\"\n}\n{\n\"classname\" \"info_player_deathmatch\"\n\"origin\" \"0 0 24\"\n}\n\0");
        if load_map("maps/svgen.bsp", Some(&bsp)).is_none() {
            return;
        }
        "svgen".to_string()
    } else {
        let m = ["q3dm1", "q3dm17", "q3tourney2", "q3ctf1"][s.shipped as usize % 4];
        if load_map(&format!("maps/{m}.bsp"), None).is_none() {
            return;
        }
        m.to_string()
    };
    let mut sc = Scratch::new();
    unsafe {
        SHARED_RANGES = vec![(sc.buf.as_ptr() as usize, SCRATCH, "S")];
        sup_resolve = 1;
        std::ptr::write_bytes(gents_ptr(), 0, gents_len());
        std::ptr::write_bytes(gclients_ptr(), 0, gclients_len());
        for i in 0..MAX_GENTITIES as usize {
            (*gent(i)).s.number = i as c_int;
        }
    }
    // the world's bounds before either side runs: a side's map change
    // (SV_SpawnServer clears the collision map first) that fails leaves no
    // map for the other side to read them from (Com_Error outside a test
    // frame aborted the run; Q3SV_SEED=810012152670519 scenario_shipped)
    let b = world_bounds();
    both("scenario", |c, rec| unsafe { scenario_run(c, rec, s, &mapname, &mut sc, b) });
    unsafe { SHARED_RANGES.clear() };
}

fn scn(shipped: bool) -> impl Strategy<Value = Scn> {
    let map = if shipped { Just(None).boxed() } else { map_spec().prop_map(Some).boxed() };
    (map, 0u8..4, 1u8..5, any::<bool>(), prop_oneof![3 => Just(0u8), 1 => Just(1u8), 1 => Just(2u8)], prop_oneof![Just(20u8), Just(10u8), Just(40u8)], prop::collection::vec(step(), 10..60))
        .prop_map(|(map, shipped, maxclients, pure, dedicated, fps, steps)| Scn { map, shipped, maxclients, pure, dedicated, fps, steps })
}

/// A scripted run first: every client connects and plays, so the
/// generated cases start from a known-good path.
fn scripted(map: Option<MapSpec>, shipped: u8) -> Scn {
    let mut steps = vec![Step::Frame(50)];
    for a in 0..3u8 {
        steps.push(Step::Oob(a, Oob::GetChallenge));
        steps.push(Step::Oob(a, Oob::Connect { proto_ok: true, challenge_ok: true, name: a, extra: a, qport: 1 }));
        steps.push(Step::Ent(a, [100 + a * 20, 120, 100], 1, true));
    }
    steps.push(Step::Oob(4, Oob::GetChallenge));
    steps.push(Step::Oob(4, Oob::Authorize { from_auth: true, of: 4, verdict: 0 }));
    steps.push(Step::Oob(4, Oob::Connect { proto_ok: true, challenge_ok: true, name: 0, extra: 1, qport: 8 }));
    let mv = |cmds: Vec<u8>, moves: u8, seed: u32| ClientMsg {
        commands: cmds,
        cmd_seq: 0,
        moves,
        nodelta: false,
        serverid: 0,
        rel_back: 0,
        msg_back: 0,
        tail: 0,
        seed,
    };
    for e in 4..12u8 {
        steps.push(Step::Ent(e, [e * 20, 255 - e * 20, 128], e, true));
    }
    for round in 0..6u8 {
        for k in 0..3u8 {
            steps.push(Step::Msg(k, ClientMsg { serverid: if round == 0 { 1 } else { 0 }, ..mv(vec![], 1, round as u32 * 7 + k as u32) }));
        }
        steps.push(Step::Frame(50));
    }
    steps.push(Step::Msg(0, mv(vec![0], 2, 1)));
    steps.push(Step::Msg(1, mv(vec![14], 1, 2)));
    steps.push(Step::Frame(50));
    for i in 0..4 {
        steps.push(Step::Msg(1, mv(vec![4], 1, 3 + i)));
        steps.push(Step::Frame(50));
    }
    steps.push(Step::Msg(2, mv(vec![1], 1, 9)));
    steps.push(Step::Cmd(0, 0));
    steps.push(Step::Cmd(3, 0));
    steps.push(Step::Oob(0, Oob::GetStatus));
    steps.push(Step::Oob(1, Oob::GetInfo));
    steps.push(Step::Oob(2, Oob::Rcon { pass: 0, cmd: 0 }));
    // (the SYSCALLS entry is which / 16)
    steps.push(Step::Sys(0, [1; 8]));
    steps.push(Step::Sys(18 << 4, [3; 8]));
    // a bot slot (G_BOT_ALLOCATE_CLIENT, slot 4), then its console
    // messages (BOTLIB_GET_CONSOLE_MESSAGE 4)
    steps.push(Step::Sys(36 << 4, [0; 8]));
    steps.push(Step::Sys(47 << 4, [4; 8]));
    // every botlib pass-through once
    for i in 0..botlib_traps().len() {
        steps.push(Step::Sys(((i << 2) | 3) as u16, [i as u8; 8]));
    }
    steps.push(Step::Cmd(10, 0));
    steps.push(Step::Frame(100));
    steps.push(Step::Msg(0, mv(vec![], 1, 5)));
    steps.push(Step::Frame(100));
    steps.push(Step::Msg(2, mv(vec![8], 0, 0)));
    steps.push(Step::Frame(100));
    // stopdl, donedl, vdr, cp; the console's say
    steps.push(Step::Msg(1, mv(vec![6], 1, 11)));
    steps.push(Step::Msg(1, mv(vec![7], 1, 12)));
    steps.push(Step::Msg(0, mv(vec![11], 1, 13)));
    steps.push(Step::Msg(0, mv(vec![9], 1, 14)));
    steps.push(Step::Cmd(12, 0));
    // a 1500-character configstring (G_SET_CONFIGSTRING 33, the long
    // string): bcs0/bcs1/bcs2 to the active clients
    steps.push(Step::Sys(29 << 4, [33, 5, 0, 0, 0, 0, 0, 0]));
    steps.push(Step::Frame(50));
    // client 2 dropped above is a zombie: a new client takes the free
    // slot after it, not the zombie's
    steps.push(Step::Oob(5, Oob::GetChallenge));
    steps.push(Step::Oob(5, Oob::Connect { proto_ok: true, challenge_ok: true, name: 5, extra: 3, qport: 1 }));
    // a map change with sv_maxclients 8 latched (SV_ChangeMaxClients),
    // then configstring 1023 and a client's gamestate (old serverid)
    steps.push(Step::Cvar(8, 4));
    steps.push(Step::Cmd(20, 0));
    steps.push(Step::Frame(50));
    steps.push(Step::Sys(29 << 4, [39, 0, 0, 0, 0, 0, 0, 0]));
    steps.push(Step::Msg(0, ClientMsg { serverid: 1, ..mv(vec![], 1, 15) }));
    steps.push(Step::Frame(50));
    steps.push(Step::Msg(0, mv(vec![], 1, 16)));
    steps.push(Step::Frame(50));
    steps.push(Step::Cmd(4, 1));
    steps.push(Step::Frame(255));
    let dedicated = map.is_some() as u8;
    Scn { map, shipped, maxclients: 6, pure: false, dedicated, fps: 20, steps }
}

#[test]
fn scenario_generated() {
    let _g = setup();
    scenario_generated_cases();
}

fn scenario_generated_cases() {
    let mut runner = prop_runner(1);
    runner
        .run(&map_spec(), |m| {
            scenario(&scripted(Some(m), 0));
            Ok(())
        })
        .unwrap_or_else(|e| failed(e));
    let mut runner = prop_runner(60);
    runner
        .run(&scn(false), |s| {
            scenario(&s);
            Ok(())
        })
        .unwrap_or_else(|e| failed(e));
    print_cover("scenario_generated");
}

/// Base seeds (Q3SV_SEED) that failed once, rerun as their test ran them:
/// the cases before the failing one matter (what one leaves behind is the
/// next one's start), so the whole run is pinned, not its minimal case.
const FAILED_SEEDS: &[(&str, u64)] = &[
    // the port's shutdown in the C side's record of an ERR_FATAL (first:
    // they need the port's master address unresolved, as at setup)
    ("scenario_generated", 1790712769113759208),
    ("scenario_generated", 751658328964468),
    ("scenario_generated", 1344626348567222),
    ("scenario_generated", 2290398605041608),
    // the world's bounds read after the C side's failed map change had
    // cleared the collision map (an abort: Com_Error outside a test frame)
    ("scenario_shipped", 810012152670519),
    ("scenario_generated", 2385453300648466),
    ("scenario_generated", 2828630262350057),
    // the C side's latched sv_maxclients left for the port's Cvar_Get
    ("scenario_shipped", 175588771228283),
];

#[test]
fn scenario_seeds() {
    let _g = setup();
    for &(test, seed) in FAILED_SEEDS {
        SEED.with(|s| s.set(Some((seed, 0))));
        match test {
            "scenario_generated" => scenario_generated_cases(),
            "scenario_shipped" => scenario_shipped_cases(),
            _ => unreachable!("{test}"),
        }
    }
}

/// Cases that failed once, pinned (proptest keeps no failure file here).
#[test]
fn scenario_regressions() {
    let _g = setup();
    // A cvar the game names that one side made mid-case (G_CVAR_SET,
    // G_CVAR_REGISTER) was there from the start for the other side: the
    // port's G_CVAR_VARIABLE_STRING_BUFFER read "\name\Game\rate\5000"
    // where the C found no cvar. (The test's fault: the cvars are made at
    // setup now.) Reads before and after the set and the register, on a
    // pure dedicated server with two clients, as the case that failed.
    let steps = vec![
        Step::Frame(40),
        Step::Oob(0, Oob::GetChallenge),
        Step::Oob(0, Oob::Connect { proto_ok: true, challenge_ok: true, name: 0, extra: 1, qport: 1 }),
        Step::Frame(38),
        Step::Sys(7 << 4, [0, 0, 0, 0, 0, 0, 0, 0]),
        Step::Sys(5 << 4, [0, 9, 0, 0, 0, 0, 0, 0]),
        Step::Sys(7 << 4, [0, 0, 0, 0, 0, 0, 0, 0]),
        Step::Sys(7 << 4, [1, 0, 0, 0, 0, 0, 0, 0]),
        Step::Sys(3 << 4, [0, 0, 0, 0, 0, 0, 0, 0]),
        Step::Sys(7 << 4, [1, 0, 0, 0, 0, 0, 0, 0]),
        Step::Frame(55),
    ];
    let mut runner = prop_runner(1);
    runner
        .run(&map_spec(), |m| {
            scenario(&Scn { map: Some(m), shipped: 0, maxclients: 2, pure: true, dedicated: 2, fps: 40, steps: steps.clone() });
            Ok(())
        })
        .unwrap_or_else(|e| failed(e));
}

#[test]
fn scenario_shipped() {
    let _g = setup();
    scenario_shipped_cases();
}

fn scenario_shipped_cases() {
    if unsafe { !HAVE_PAK0 } {
        q3testkit::paks::missing("pak0.pk3 (the shipped maps)");
        return;
    }
    for k in 0..4 {
        scenario(&scripted(None, k));
    }
    let mut runner = prop_runner(16);
    runner
        .run(&scn(true), |s| {
            scenario(&s);
            Ok(())
        })
        .unwrap_or_else(|e| failed(e));
    print_cover("scenario_shipped");
}

#[test]
fn bot_imports() {
    bot_imports_with(prop_runner(40), prop::collection::vec(imp_op(), 1..30));
}

/// The imports every case should reach, not only the random ones that
/// happen to: each print type (PRT_EXIT, an ERR_DROP, last) and the file
/// system at every seek origin.
#[test]
fn bot_imports_directed() {
    let mut ops: Vec<ImpOp> = [0, 1, 2, 3, 4, 6].iter().map(|&t| ImpOp::Print(t, 7)).collect();
    for origin in 0..4 {
        ops.extend([ImpOp::Files(0, origin), ImpOp::Files(5, origin), ImpOp::Files(45, origin)]);
    }
    ops.push(ImpOp::Print(5, 7));
    bot_imports_with(prop_runner(4), Just(ops));
}

/// q3cl's cgame and ui system calls reach the botlib's PC_* functions
/// through the server (q3host's Server): q3sv's goes to the server's
/// botlib (here support.c's fake, which logs each call with its
/// arguments).
#[test]
fn client_botlib_calls() {
    use qcommon::host::Server;
    let _g = setup();
    unsafe {
        let t = &q3sv::host::SERVER;
        let def = cs("CLIENT 1");
        let file = cs("ui/menus.txt");
        let mut token: pc_token_t = zeroed();
        let mut name = [0 as c_char; 64];
        let mut line: c_int = 0;
        take_output();
        let r = [
            t.pc_add_global_define(def.as_ptr() as *mut c_char),
            t.pc_load_source_handle(file.as_ptr()),
            t.pc_free_source_handle(3),
            t.pc_read_token_handle(4, &mut token),
            t.pc_source_file_and_line(5, name.as_mut_ptr(), &mut line),
        ];
        let out = take_output();
        for (slot, args) in [
            ("PC_AddGlobalDefine", ""),
            ("PC_LoadSourceHandle", ""),
            ("PC_FreeSourceHandle", " 3]"),
            ("PC_ReadTokenHandle", " 4 "),
            ("PC_SourceFileAndLine", " 5 "),
        ] {
            let at = out.find(&format!("[bot {slot}")).unwrap_or_else(|| panic!("{slot} not called: {out}"));
            assert!(out[at..].lines().next().unwrap().contains(args), "{slot}: {out}");
        }
        // the fake's results (1000 + its slot)
        assert!(r.iter().all(|&x| x >= 1000), "{r:?}");
    }
}

fn bot_imports_with(mut runner: TestRunner, ops: impl Strategy<Value = Vec<ImpOp>>) {
    let _g = setup();
    runner
        .run(&(map_spec(), 1u8..5, ops), |(m, maxc, ops)| {
            if load_map("maps/svbot.bsp", Some(&build_map(&m))).is_none() {
                return Ok(());
            }
            let b = world_bounds();
            unsafe {
                std::ptr::write_bytes(gents_ptr(), 0, gents_len());
                for i in 0..MAX_GENTITIES as usize {
                    (*gent(i)).s.number = i as c_int;
                }
            }
            both("bot imports", |c, rec| unsafe {
                set_cvar("sv_maxclients", &maxc.to_string());
                set_cvar("bot_enable", "1");
                qcommon::cvar::Cvar_Set2(cs("dedicated").as_ptr(), cs("0").as_ptr(), 1);
                let name = cs("svbot");
                if rec.step("spawn", || {
                    side!(c, ref_SV_SpawnServer, q3sv::sv_init::SV_SpawnServer, (name.as_ptr() as *mut c_char, 0))
                }) {
                    return;
                }
                imports_run(c, rec, &ops, &b);
                shutdown_side(c);
                take_output();
                *gvm_of(c) = null_mut();
                qcommon::vm::VM_Clear();
                take_output();
            });
            Ok(())
        })
        .unwrap_or_else(|e| failed(e));
}
