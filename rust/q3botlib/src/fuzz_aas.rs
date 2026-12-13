//! Fuzzing the AAS file loader: the lumps (`load_lumps`) and the index
//! check (`check_aas`) on random and mutated files, then the queries the bot
//! code makes on a world that passed the check. Loading gives a world that
//! passed, or `false`/`Err`; it never panics. (In the crate because the
//! loader is private.) Every failing assertion prints its seed and
//! iteration; `Rng::new(seed)` replays it. Run the long version with
//!
//!     Q3_FUZZ_ITERS=200000 cargo test --release -p q3botlib --lib fuzz_aas

use super::*;
use crate::be_aas_sample::*;
use crate::l_precomp::fuzz_pc::install;
use q3core::prng::{guarded, iterations, seed, Rng};

fn int(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// The record sizes of the 14 lumps, in lump order.
fn record_sizes() -> [usize; 14] {
    [
        size_of::<aas_bbox_t>(),
        size_of::<aas_vertex_t>(),
        size_of::<aas_plane_t>(),
        size_of::<aas_edge_t>(),
        size_of::<aas_edgeindex_t>(),
        size_of::<aas_face_t>(),
        size_of::<aas_faceindex_t>(),
        size_of::<aas_area_t>(),
        size_of::<aas_areasettings_t>(),
        size_of::<aas_reachability_t>(),
        size_of::<aas_node_t>(),
        size_of::<aas_portal_t>(),
        size_of::<aas_portalindex_t>(),
        size_of::<aas_cluster_t>(),
    ]
}

/// A file with `counts[i]` records in lump `i`, their ints small numbers (as
/// indexes into the other lumps are).
fn file_of(r: &mut Rng, counts: &[usize; 14], range: i64) -> Vec<u8> {
    let header_size = 12 + 14 * 8;
    let sizes = record_sizes();
    let mut body = Vec::new();
    let mut lumps = Vec::new();
    for (i, &c) in counts.iter().enumerate() {
        lumps.push((header_size + body.len(), c * sizes[i]));
        for _ in 0..c * sizes[i] / 4 {
            // (floats too: a small int's bits are a denormal, harmless)
            int(&mut body, r.range(-range, range) as i32);
        }
    }
    let mut f = Vec::new();
    int(&mut f, AASID);
    int(&mut f, AASVERSION_OLD);
    int(&mut f, 0);
    for (o, l) in lumps {
        int(&mut f, o as i32);
        int(&mut f, l as i32);
    }
    f.extend(body);
    f
}

/// What AAS_LoadAASFile does after reading the file, with the checksum
/// ignored: whether the file loaded, and the world.
fn load(file: &[u8]) -> Option<AasWorld> {
    let mut hbytes = [0u8; size_of::<aas_header_t>()];
    let n = file.len().min(hbytes.len());
    hbytes[..n].copy_from_slice(&file[..n]);
    let header = aas_header_t::read(&mut Reader(&hbytes));
    let mut w = AasWorld::default();
    if !load_lumps(file, &header, &mut w) || check_aas(&w).is_err() {
        return None;
    }
    w.loaded = qtrue;
    Some(w)
}

/// The queries the bot code makes on a loaded world.
fn query(w: &mut AasWorld, r: &mut Rng) {
    install();
    for _ in 0..4 {
        let p = [r.range(-100, 100) as f32, r.range(-100, 100) as f32, r.range(-100, 100) as f32];
        let _ = AAS_PointAreaNum(&p, w);
        let _ = AAS_PointPresenceType(&p, w);
        let _ = AAS_PointReachabilityAreaIndex(Some(&p), w);
        let a = r.range(-2, w.numareas as i64 + 2) as c_int;
        let _ = AAS_AreaPresenceType(a, w);
    }
}

#[test]
fn random_files_load_or_are_refused() {
    let n = iterations(5000);
    let (mut loaded, mut counted) = (0, 0);
    for i in 0..n {
        let s = seed(0xaa5, i);
        let mut r = Rng::new(s);
        let mut counts = [0usize; 14];
        for c in counts.iter_mut() {
            *c = r.below(4);
        }
        let range = [2, 4, 8][r.below(3)];
        let mut file = file_of(&mut r, &counts, range);
        if r.below(3) == 0 {
            file = r.mutate(&file);
        }
        guarded(s, i, || {
            counted += 1;
            if let Some(mut w) = load(&file) {
                loaded += 1;
                query(&mut w, &mut r);
            }
        });
    }
    eprintln!("{loaded} of {counted} random AAS files passed the check");
}

#[test]
fn garbage_is_not_an_aas_file() {
    let n = iterations(3000);
    for i in 0..n {
        let s = seed(0xaa6, i);
        let mut r = Rng::new(s);
        let len = r.below(600);
        let mut f = r.bytes(len);
        if len >= 12 && r.bool() {
            f[..4].copy_from_slice(&AASID.to_le_bytes());
            f[4..8].copy_from_slice(&AASVERSION_OLD.to_le_bytes());
        }
        guarded(s, i, || {
            let _ = load(&f);
        });
    }
}

/// Lumps whose offsets and lengths are hostile: past the file, negative,
/// overlapping, odd.
#[test]
fn hostile_lump_table() {
    let n = iterations(3000);
    for i in 0..n {
        let s = seed(0xaa7, i);
        let mut r = Rng::new(s);
        let mut counts = [0usize; 14];
        for c in counts.iter_mut() {
            *c = r.below(3);
        }
        let mut file = file_of(&mut r, &counts, 3);
        for _ in 0..1 + r.below(4) {
            let at = 12 + 4 * r.below(28);
            let v = *r.pick(&[-1, 0, 1, 3, 4, 7, i32::MAX, i32::MIN, file.len() as i32, file.len() as i32 - 4]);
            file[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        guarded(s, i, || {
            let _ = load(&file);
        });
    }
}

/// Two areas in one cluster, one face between them over one edge, one node
/// with both areas under it, and a reachability each way (the world of
/// be_aas_file's own tests).
fn world() -> AasWorld {
    let mut w = AasWorld::default();
    macro_rules! set {
        ($n:ident, $p:ident, $v:expr) => {
            w.$p = ($v).into();
            w.$n = w.$p.len() as c_int;
        };
    }
    set!(numvertexes, vertexes, vec![[0.0; 3]; 2]);
    set!(numplanes, planes, vec![aas_plane_t::default(); 2]);
    set!(numedges, edges, vec![aas_edge_t { v: [0, 0] }, aas_edge_t { v: [0, 1] }]);
    set!(edgeindexsize, edgeindex, vec![1]);
    let face = aas_face_t { planenum: 0, numedges: 1, firstedge: 0, frontarea: 1, backarea: 2, ..Default::default() };
    set!(numfaces, faces, vec![aas_face_t::default(), face]);
    set!(faceindexsize, faceindex, vec![1, -1]);
    let area = |firstface| aas_area_t { numfaces: 1, firstface, ..Default::default() };
    set!(numareas, areas, vec![aas_area_t::default(), area(0), area(1)]);
    let settings = |clusterareanum, firstreachablearea| aas_areasettings_t {
        cluster: 1,
        clusterareanum,
        numreachableareas: 1,
        firstreachablearea,
        ..Default::default()
    };
    set!(numareasettings, areasettings, vec![aas_areasettings_t::default(), settings(0, 0), settings(1, 1)]);
    let reach = |areanum| aas_reachability_t { areanum, ..Default::default() };
    set!(reachabilitysize, reachability, vec![reach(2), reach(1)]);
    set!(numnodes, nodes, vec![aas_node_t::default(), aas_node_t { planenum: 1, children: [-1, -2] }]);
    set!(numportals, portals, vec![aas_portal_t::default()]);
    let cluster = aas_cluster_t { numareas: 2, numreachabilityareas: 2, ..Default::default() };
    set!(numclusters, clusters, vec![aas_cluster_t::default(), cluster]);
    w
}

/// A world with a few of its indexes and counts replaced: when it still
/// passes the check, what the bot code does with it must hold up.
#[test]
fn checked_worlds_survive_the_queries() {
    assert!(check_aas(&world()).is_ok());
    let n = iterations(20000);
    let mut passed = 0;
    for i in 0..n {
        let s = seed(0xaa8, i);
        let mut r = Rng::new(s);
        let mut w = world();
        for _ in 0..1 + r.below(3) {
            let v = r.range(-3, 6) as c_int;
            let (a, b, c) = (r.below(3), r.below(2), r.below(2));
            match r.below(24) {
                0 => w.edges[b].v[c] = v,
                1 => w.edgeindex[0] = v,
                2 => w.faces[b].planenum = v,
                3 => w.faces[b].numedges = v,
                4 => w.faces[b].firstedge = v,
                5 => w.faces[b].frontarea = v,
                6 => w.faces[b].backarea = v,
                7 => w.faceindex[b] = v,
                8 => w.areas[a].firstface = v,
                9 => w.areas[a].numfaces = v,
                10 => w.areasettings[a].cluster = v,
                11 => w.areasettings[a].clusterareanum = v,
                12 => w.areasettings[a].firstreachablearea = v,
                13 => w.areasettings[a].numreachableareas = v,
                14 => w.reachability[b].areanum = v,
                15 => w.nodes[b].planenum = v,
                16 => w.nodes[1].children[c] = v,
                17 => w.clusters[1].numareas = v,
                18 => w.clusters[1].numreachabilityareas = v,
                19 => w.clusters[1].numportals = v,
                20 => w.areasettings[a].contents = v, // (the counts come from the lump sizes: they stay)
                21 => w.portals[0].areanum = v,
                22 => w.clusters[0].numareas = v,
                _ => w.areasettings[a].presencetype = v,
            }
        }
        guarded(s, i, || {
            if check_aas(&w).is_ok() {
                passed += 1;
                w.loaded = qtrue;
                query(&mut w, &mut r);
            }
        });
    }
    eprintln!("{passed} of {n} mutated worlds passed the check");
}
