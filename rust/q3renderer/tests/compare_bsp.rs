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
