//! tr_bsp.c against the port: RE_LoadWorldMap of every map in the paks
//! (baseq3's, and the missionpack's when its paks are there), with the
//! GL call log (lightmap uploads) and the whole state compared after each
//! (state::compare_state: the world's shaders, planes, nodes and leaves,
//! surfaces (faces, patches with their stitching and LOD fixes, triangle
//! soups, flares), marksurfaces, fogs, the light grid, vis, entity string,
//! bmodels, lightmap images, and `tr`); the entity tokens
//! (R_GetEntityToken); and the cvars and hardware that change the load:
//! r_vertexLight, r_fullbright, r_lightmap, r_singleShader,
//! r_mapOverBrightBits, the hardware gamma (tr.overbrightBits), Permedia2
//! and Riva128, and external vis data (RE_SetWorldVisData).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
mod common;

use common::*;
use common::state;

fn start(cvars: &[(&str, &str)], gl: impl FnOnce(&mut oracle::TestGlConfig), missionpack: bool) -> Option<Renderers> {
    let r = Renderers::init(cvars, gl)?;
    state::install_fs(missionpack);
    r.shutdown(false);
    r.begin_registration();
    Some(r)
}

/// Loads a map on both sides, compares everything, reads the entity
/// tokens, then starts the renderers again for the next map.
fn load(r: &Renderers, map: &str) {
    assert!(!r.load_world(map), "LoadWorld {map} ended in an error");
    state::compare_state(&format!("LoadWorld {map}"));
    let mut n = 0;
    loop {
        let t = r.both_ret(&format!("GetEntityToken {map} {n}"), |re| unsafe {
            let mut buf = [0i8; 1024];
            let more = re.GetEntityToken.unwrap()(buf.as_mut_ptr(), buf.len() as i32);
            (more, buf.to_vec())
        });
        n += 1;
        if t.0 == 0 {
            break;
        }
    }
    state::compare_state(&format!("{map} after the entity tokens"));
    r.shutdown(false);
    r.begin_registration();
}

fn maps(p: &oracle::pak::Paks) -> Vec<String> {
    p.names(|n| n.starts_with("maps/") && n.ends_with(".bsp"))
}

#[test]
fn every_baseq3_map() {
    let _g = lock();
    let Some(r) = start(&[], |_| {}, false) else { return };
    let list = maps(paks().unwrap());
    assert!(list.len() >= 30, "{} maps", list.len());
    for m in &list {
        load(&r, m);
    }
    r.shutdown(true);
    eprintln!("{} maps, {} log lines equal", list.len(), r.lines.get());
}

#[test]
fn every_missionpack_map() {
    let _g = lock();
    let Some(mp) = state::missionpack() else {
        eprintln!("no missionpack paks; skipped");
        return;
    };
    let Some(r) = start(&[], |_| {}, true) else { return };
    let list = maps(mp);
    for m in &list {
        load(&r, m);
    }
    r.shutdown(true);
    eprintln!("{} missionpack maps, {} log lines equal", list.len(), r.lines.get());
}

/// A few maps (patches, fog, flares, terrain-like soups, a sky) under
/// the cvars and hardware that change what the load makes.
fn variant(label: &str, cvars: &[(&str, &str)], gl: impl FnOnce(&mut oracle::TestGlConfig)) {
    let _g = lock();
    let Some(r) = start(cvars, gl, false) else { return };
    for m in ["maps/q3dm1.bsp", "maps/q3dm7.bsp", "maps/q3dm12.bsp", "maps/q3ctf4.bsp", "maps/q3tourney6_ctf.bsp"] {
        load(&r, m);
    }
    r.shutdown(true);
    eprintln!("{label}: {} log lines equal", r.lines.get());
}

#[test]
fn vertex_light() {
    variant("r_vertexLight", &[("r_vertexLight", "1")], |_| {});
}

#[test]
fn fullbright() {
    variant("r_fullbright", &[("r_fullbright", "1")], |_| {});
}

#[test]
fn lightmap_only_single_shader() {
    variant("r_lightmap r_singleShader", &[("r_lightmap", "1"), ("r_singleShader", "1")], |_| {});
}

#[test]
fn overbright() {
    variant(
        "overbright",
        &[("r_mapOverBrightBits", "3"), ("r_overBrightBits", "1"), ("r_fullscreen", "1")],
        |g| {
            g.deviceSupportsGamma = 1;
            g.fullscreen = 1;
        },
    );
}

#[test]
fn map_overbright_0() {
    variant("r_mapOverBrightBits 0", &[("r_mapOverBrightBits", "0")], |_| {});
}

#[test]
fn permedia2() {
    variant("permedia2", &[], |g| g.hardwareType = GLHW_PERMEDIA2 as i32);
}

#[test]
fn riva128() {
    variant("riva128", &[], |g| g.hardwareType = GLHW_RIVA128 as i32);
}

#[test]
fn subdivisions() {
    variant("r_subdivisions", &[("r_subdivisions", "1"), ("r_lodCurveError", "1000")], |_| {});
}

/// RE_SetWorldVisData: the engine's copy of the vis, used instead of the
/// map's own.
#[test]
fn external_vis() {
    let _g = lock();
    let Some(r) = start(&[], |_| {}, false) else { return };
    let vis: Vec<u8> = (0..1 << 20).map(|i: u32| (i.wrapping_mul(2654435761) >> 11) as u8).collect();
    r.both("SetWorldVisData", |re, _| unsafe { re.SetWorldVisData.unwrap()(vis.as_ptr()) });
    assert!(!r.load_world("maps/q3dm1.bsp"));
    state::compare_state("LoadWorld with external vis");
    r.shutdown(true);
}

/// Loading a map that is not there, and a second map without a new
/// registration (ri.Error).
#[test]
fn errors() {
    let _g = lock();
    let Some(r) = start(&[], |_| {}, false) else { return };
    assert!(r.load_world("maps/no_such_map.bsp"));
    r.shutdown(false);
    r.begin_registration();
    assert!(!r.load_world("maps/q3dm17.bsp"));
    assert!(r.load_world("maps/q3dm17.bsp"));
    state::compare_state("after the errors");
    r.shutdown(true);
}

// ---------------------------------------------------------- malformed maps

const LUMPS: usize = 17;

fn lump(b: &[u8], i: usize) -> (usize, usize) {
    let at = 8 + i * 8;
    let r = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as usize;
    (r(at), r(at + 4))
}

fn set_lump(b: &mut [u8], i: usize, ofs: usize, len: usize) {
    let at = 8 + i * 8;
    b[at..at + 4].copy_from_slice(&(ofs as u32).to_le_bytes());
    b[at + 4..at + 8].copy_from_slice(&(len as u32).to_le_bytes());
}

fn put_i(b: &mut [u8], at: usize, v: i32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

fn get_i(b: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// A copy of `map` with a new lump `i` appended at the end of the file.
fn with_lump(b: &[u8], i: usize, data: &[u8]) -> Vec<u8> {
    let mut v = b.to_vec();
    while v.len() % 4 != 0 {
        v.push(0);
    }
    let ofs = v.len();
    v.extend_from_slice(data);
    set_lump(&mut v, i, ofs, data.len());
    v
}

/// Loads `data` as maps/synth_N.bsp on both sides: whether it ended in an
/// error must match (`err`), and the state after it.
fn load_synth(r: &Renderers, label: &str, data: Vec<u8>, err: Option<bool>) {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let name = format!("maps/synth_{}.bsp", N.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    oracle::pak::overlay_add(&name, data);
    let e = r.load_world(&name);
    if let Some(want) = err {
        assert_eq!(e, want, "{label}: ended in an error: {e}");
    }
    // (after an error the half-loaded world holds the malloc'd patch grids
    // not yet moved to the hunk: compared after the restart instead)
    if !e {
        state::compare_state(label);
    }
    r.shutdown(false);
    r.begin_registration();
    if e {
        state::compare_state(&format!("{label}, restarted"));
    }
}

/// Maps with broken headers and lumps (in the ways the C checks, or reads
/// without going out of the file): wrong version, lumps of odd sizes,
/// missing lightmaps/vis/fogs, a light grid of the wrong size, one
/// lightmap, bad shader numbers, surface types and triangle indexes, fog
/// brushes out of range, and worldspawn keys (gridsize, remapshader,
/// vertexremapshader, with and without the ';').
fn malformed(cvars: &[(&str, &str)]) {
    let _g = lock();
    let Some(r) = start(cvars, |_| {}, false) else { return };
    let p = paks().unwrap();
    let base = p.read("maps/q3dm1.bsp").unwrap();
    // a map with fogs
    let foggy = ["maps/q3dm11.bsp", "maps/q3dm7.bsp", "maps/q3tourney3.bsp", "maps/q3dm14.bsp", "maps/q3ctf4.bsp"]
        .iter()
        .map(|m| p.read(m).unwrap())
        .find(|b| lump(b, 12).1 > 0)
        .expect("a map with fog");

    let mut b = base.clone();
    put_i(&mut b, 4, 45);
    load_synth(&r, "version 45", b, Some(true));
    let mut b = base.clone();
    b[0] = b'X';
    load_synth(&r, "ident", b, None);

    // lumps the loaders check for a whole number of records
    for i in [1, 2, 3, 4, 5, 7, 10, 11, 12, 13] {
        let (ofs, len) = lump(&base, i);
        if ofs + len + 1 > base.len() {
            continue; // the C would read past the file
        }
        let mut b = base.clone();
        set_lump(&mut b, i, ofs, len + 1);
        load_synth(&r, &format!("lump {i} one byte longer"), b, None);
    }
    // missing lumps the loaders allow
    for i in [12, 14, 15, 16] {
        let mut b = base.clone();
        set_lump(&mut b, i, 0, 0);
        load_synth(&r, &format!("lump {i} empty"), b, Some(false));
    }
    // the light grid a record short; a vis lump of 8 bytes (no clusters)
    let (ofs, len) = lump(&base, 15);
    let mut b = base.clone();
    set_lump(&mut b, 15, ofs, len - 8);
    load_synth(&r, "light grid mismatch", b, Some(false));
    let b = with_lump(&base, 16, &[0u8; 8]);
    load_synth(&r, "vis 0 clusters", b, Some(false));
    // one lightmap: the C's hack makes two, the second from the next bytes
    let (ofs, _) = lump(&base, 14);
    let mut b = base.clone();
    set_lump(&mut b, 14, ofs, 128 * 128 * 3);
    load_synth(&r, "one lightmap", b, Some(false));
    // a lightmap lump that is not a whole number of lightmaps
    let mut b = base.clone();
    set_lump(&mut b, 14, ofs, 128 * 128 * 3 * 2 + 77);
    load_synth(&r, "lightmaps and a bit", b, Some(false));

    // surfaces: dsurface_t is 26 ints (104 bytes)
    let (sofs, slen) = lump(&base, 13);
    let nsurf = slen / 104;
    let (_, shlen) = lump(&base, 1);
    let nshaders = (shlen / 72) as i32;
    let mut b = base.clone();
    put_i(&mut b, sofs + 5 * 104, nshaders);
    load_synth(&r, "shader number = numShaders", b, Some(true));
    let mut b = base.clone();
    put_i(&mut b, sofs + 7 * 104, -1);
    load_synth(&r, "shader number -1", b, Some(true));
    let mut b = base.clone();
    put_i(&mut b, sofs + 3 * 104 + 8, 9);
    load_synth(&r, "surface type 9", b, Some(true));
    let mut b = base.clone();
    put_i(&mut b, sofs + 3 * 104 + 8, 0);
    load_synth(&r, "surface type 0 (bad)", b, None);
    // a flare where a face was, and a face's fog number changed
    let mut b = base.clone();
    let face = (0..nsurf).find(|&k| get_i(&base, sofs + k * 104 + 8) == 1).unwrap();
    put_i(&mut b, sofs + face * 104 + 8, 4);
    put_i(&mut b, sofs + (face + 1) * 104 + 4, 0);
    load_synth(&r, "a face as a flare", b, None);
    // a triangle soup with an index out of its vertexes
    if let Some(soup) = (0..nsurf).find(|&k| get_i(&base, sofs + k * 104 + 8) == 3) {
        let at = sofs + soup * 104;
        let (iofs, _) = lump(&base, 11);
        let first = get_i(&base, at + 20) as usize;
        let nverts = get_i(&base, at + 16);
        let mut b = base.clone();
        put_i(&mut b, iofs + first * 4 + 4, nverts);
        load_synth(&r, "soup index = numVerts", b, Some(true));
        let mut b = base.clone();
        put_i(&mut b, iofs + first * 4, -1);
        load_synth(&r, "soup index -1", b, Some(true));
    }

    // fogs: dfog_t is 64 + 2 ints
    let (fofs, _) = lump(&foggy, 12);
    let mut b = foggy.clone();
    put_i(&mut b, fofs + 64, 1 << 20);
    load_synth(&r, "fog brush out of range", b, Some(true));
    let mut b = foggy.clone();
    put_i(&mut b, fofs + 68, -1);
    load_synth(&r, "fog side -1", b, Some(false));
    // (a visibleSide past the brush's sides is not checked: the C reads
    // past the sides lump)

    // worldspawn keys
    for ents in [
        "{\n\"classname\" \"worldspawn\"\n\"gridsize\" \"32 48 96\"\n}\n",
        "{\n\"gridsize\" \"200 1 7.5\"\n\"remapshader\" \"textures/base_wall/c_met5_2;textures/sfx/flame1\"\n}\n",
        "{\n\"vertexremapshader\" \"textures/base_wall/c_met5_2;textures/sfx/flame1\"\n\"remapshader2\" \"white;console\"\n}\n",
        "{\n\"remapshader\" \"no semicolon\"\n\"gridsize\" \"16 16 16\"\n}\n",
        "{\n\"vertexremapshader\" \"no semicolon\"\n}\n",
        "{\n\"classname\"\n}\n",
        "{\n\"key\" }\n",
        "no brace\n",
        "",
        "{ \"gridsize\" \"8\" }",
    ] {
        let mut e = ents.as_bytes().to_vec();
        e.push(0);
        let b = with_lump(&base, 0, &e);
        load_synth(&r, &format!("entities {ents:?}"), b, Some(false));
    }
    r.shutdown(true);
}

#[test]
fn malformed_maps() {
    malformed(&[]);
}

#[test]
fn malformed_maps_vertex_light() {
    malformed(&[("r_vertexLight", "1")]);
}
