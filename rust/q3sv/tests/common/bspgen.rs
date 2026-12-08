//! Small generated BSPs and the shipped maps, copied from
//! rust/qcommon/tests/compare_cm.rs (its generator; that file is another
//! crate's test and cannot be shared). See the notes there.
#![allow(dead_code, clippy::needless_range_loop, clippy::manual_is_multiple_of, clippy::type_complexity, clippy::unnecessary_cast)]

use proptest::prelude::*;
use qcommon::sys::*;
use std::ffi::c_char;
use std::mem::zeroed;

#[derive(Debug, Clone)]
pub struct BrushSpec {
    min: [i16; 3],
    size: [u8; 3],
    /// eighths added to the bounds
    frac: [u8; 3],
    shader: u8,
    /// slanted planes cutting the box: a direction and where along the box
    cuts: Vec<([i8; 3], u8)>,
}

#[derive(Debug, Clone)]
pub struct PatchSpec {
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
pub struct MapSpec {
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

pub fn brush_spec() -> impl Strategy<Value = BrushSpec> {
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

pub fn patch_spec() -> impl Strategy<Value = PatchSpec> {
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

pub fn map_spec() -> impl Strategy<Value = MapSpec> {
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

pub fn build_map(s: &MapSpec) -> Vec<u8> {
    build_map_ents(s, b"{\n\"classname\" \"worldspawn\"\n}\n\0")
}

/// build_map with the entity lump given (NUL-terminated).
pub fn build_map_ents(s: &MapSpec, entities: &[u8]) -> Vec<u8> {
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
    b.entities = entities.to_vec();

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


pub fn pak0() -> Option<std::path::PathBuf> {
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
