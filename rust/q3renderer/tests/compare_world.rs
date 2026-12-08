//! The back end on real maps against the C: fog volumes (the view inside
//! and outside, entities in fog with the ctest shaders), mirrors and
//! portals (with the RT_PORTALSURFACE entities the cgame would add), skies
//! and sky boxes, many dynamic lights, and generated views (proptest) over
//! several maps. GL call logs and back end globals compared after each
//! frame.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
mod common;
mod scene;

use common::*;
use proptest::prelude::*;
use scene::*;

fn spawns(map: &str) -> Vec<([f32; 3], f32)> {
    let p = format!("maps/{map}.bsp");
    let mut v = oracle::pak::entity_origins(&p, "info_player_deathmatch");
    v.extend(oracle::pak::entity_origins(&p, "info_player_start"));
    v.extend(oracle::pak::entity_origins(&p, "team_CTF_redspawn"));
    v
}

fn get<'a>(e: &'a [(String, String)], k: &str) -> Option<&'a str> {
    e.iter().find(|(a, _)| a == k).map(|(_, b)| b.as_str())
}

fn vec3(s: &str) -> [f32; 3] {
    let f: Vec<f32> = s.split_whitespace().filter_map(|x| x.parse().ok()).collect();
    [f[0], f[1], f[2]]
}

fn perpendicular(d: [f32; 3]) -> [f32; 3] {
    // any unit vector perpendicular to d
    let a = if d[0].abs() < 0.6 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let c = [d[1] * a[2] - d[2] * a[1], d[2] * a[0] - d[0] * a[2], d[0] * a[1] - d[1] * a[0]];
    let l = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
    [c[0] / l, c[1] / l, c[2] / l]
}

/// The RT_PORTALSURFACE entities of a map's misc_portal_surfaces, made as
/// g_misc.c and cg_ents.c would: a mirror (no target) has oldorigin ==
/// origin; a portal looks from its camera, rotating with the camera's
/// spawnflags.
fn portal_entities(map: &str) -> Vec<refEntity_t> {
    let ents = oracle::pak::entities(&format!("maps/{map}.bsp"));
    let mut v = Vec::new();
    for e in &ents {
        if get(e, "classname") != Some("misc_portal_surface") {
            continue;
        }
        let o = vec3(get(e, "origin").unwrap_or("0 0 0"));
        let mut r = entity(RT_PORTALSURFACE, o);
        if let Some(t) = get(e, "target") {
            let Some(cam) = ents.iter().find(|c| get(c, "targetname") == Some(t)) else { continue };
            let co = vec3(get(cam, "origin").unwrap_or("0 0 0"));
            r.oldorigin = co;
            let dir = match get(cam, "target").and_then(|t2| ents.iter().find(|c| get(c, "targetname") == Some(t2))) {
                Some(tg) => {
                    let to = vec3(get(tg, "origin").unwrap_or("0 0 0"));
                    let d = [to[0] - co[0], to[1] - co[1], to[2] - co[2]];
                    let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                    [d[0] / l, d[1] / l, d[2] / l]
                }
                None => {
                    let yaw: f32 = get(cam, "angle").and_then(|a| a.parse().ok()).unwrap_or(0.0);
                    angles_to_axis([0.0, yaw, 0.0])[0]
                }
            };
            let flags: i32 = get(cam, "spawnflags").and_then(|a| a.parse().ok()).unwrap_or(0);
            let roll: f32 = get(cam, "roll").and_then(|a| a.parse().ok()).unwrap_or(0.0);
            r.axis[0] = dir;
            let p = perpendicular(dir);
            r.axis[1] = [-p[0], -p[1], -p[2]];
            let (a, b) = (r.axis[0], r.axis[1]);
            r.axis[2] = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
            r.frame = if flags & 1 != 0 { 25 } else if flags & 2 != 0 { 75 } else { 0 };
            r.oldframe = if flags & 4 != 0 { 0 } else { 1 };
            r.skinNum = (roll / 360.0 * 256.0) as i32 * 360 / 256;
        }
        v.push(r);
    }
    v
}

fn load(r: &Renderers, map: &str) {
    assert!(!r.load_world(&format!("maps/{map}.bsp")), "{map}: {}", oracle::error_message());
}

/// Models with a few of the ctest-like real shaders, for entities in fog.
fn fog_entities(r: &Renderers, at: [f32; 3], k: usize) -> Vec<refEntity_t> {
    let upper = r.register_model("models/players/sarge/upper.md3");
    let rocket = r.register_model("models/ammo/rocket/rocket.md3");
    let shaders: Vec<qhandle_t> =
        ["sprites/plasma1", "railCore", "textures/sfx/flame1side", "powerups/quad", "rocketExplosion", "bloodTrail", "white"]
            .iter()
            .map(|s| r.register_shader(s))
            .collect();
    let mut v = Vec::new();
    let mut m = model(upper, at, k as i32 % 10, 3, 0.4);
    m.customShader = if k % 2 == 0 { 0 } else { shaders[3] };
    v.push(m);
    let mut m = model(rocket, [at[0] + 20.0, at[1], at[2] + 10.0], 0, 0, 0.0);
    m.customShader = shaders[(k + 2) % shaders.len()];
    v.push(m);
    for (i, &sh) in shaders.iter().enumerate() {
        let mut s = entity(RT_SPRITE, [at[0] - 20.0, at[1] + 15.0 * i as f32 - 45.0, at[2] + 20.0]);
        s.customShader = sh;
        s.radius = 6.0;
        s.shaderRGBA = [255, (30 * i) as u8, 128, (255 - 20 * i) as u8];
        v.push(s);
    }
    let mut rc = entity(RT_RAIL_CORE, at);
    rc.oldorigin = [at[0] + 300.0, at[1] + 100.0, at[2]];
    rc.customShader = shaders[1];
    v.push(rc);
    v
}

/// Views inside each fog volume, at its edges and outside looking in, with
/// entities in the fog.
#[test]
fn fog() {
    let _g = lock();
    for map in ["q3dm7", "q3dm9", "q3dm14", "q3ctf3", "q3tourney3", "q3dm19", "q3dm4"] {
        let Some(r) = Renderers::init(&[], |_| {}) else { return };
        load(&r, map);
        let fogs = fog_bounds();
        assert!(!fogs.is_empty(), "{map}: no fog");
        for (i, b) in fogs.iter().enumerate() {
            let c = [(b[0][0] + b[1][0]) / 2.0, (b[0][1] + b[1][1]) / 2.0, (b[0][2] + b[1][2]) / 2.0];
            let top = [c[0], c[1], b[1][2] - 8.0];
            let above = [c[0] + 30.0, c[1] - 20.0, b[1][2] + 64.0];
            let side = [b[0][0] - 100.0, c[1], c[2]];
            for (j, (eye, target)) in [(c, top), (top, c), (above, c), (side, c), ([c[0], c[1], b[0][2] + 4.0], above)].iter().enumerate() {
                let mut ang = look_at(*eye, *target);
                ang[1] += 13.0 * j as f32;
                let mut s = Scene::new(refdef(*eye, ang, 1000 + 100 * j as i32));
                s.entities = fog_entities(&r, ahead(*eye, ang, 80.0), j);
                s.dlights.push(Dlight { origin: ahead(*eye, ang, 60.0), intensity: 250.0, color: [1.0, 0.8, 0.5], additive: j % 2 == 1 });
                s.polys.push(quad(r.register_shader("bloodMark"), ahead(*eye, ang, 70.0), 12.0, [255, 255, 255, 200]));
                assert!(!frame(&r, &format!("{map} fog {i} view {j}"), &s));
            }
        }
        r.shutdown(true);
        eprintln!("fog {map}: {} fogs, {} log lines equal", fogs.len(), r.lines.get());
    }
}

/// Mirrors and portals: views of each portal surface, with the portal
/// entities, at several times (rotating cameras) and distances.
#[test]
fn portals_and_mirrors() {
    let _g = lock();
    for map in ["q3dm0", "q3dm7", "q3dm11", "q3tourney6", "q3ctf2", "q3dm8"] {
        let Some(r) = Renderers::init(&[], |_| {}) else { return };
        load(&r, map);
        let portals = portal_entities(map);
        let mut faces = faces_with_shader("mirror");
        faces.extend(faces_with_shader("portal_sfx"));
        faces.extend(faces_with_shader("common/portal"));
        // a few faces of each shader
        let mut seen = std::collections::HashMap::new();
        faces.retain(|(n, _, _)| {
            let c = seen.entry(n.clone()).or_insert(0);
            *c += 1;
            *c <= 3
        });
        // and around each portal entity (portal faces may be curves)
        for (k, p) in portals.iter().enumerate() {
            for d in 0..4 {
                let a = angles_to_axis([0.0, 90.0 * d as f32 + 20.0 * k as f32, 0.0])[0];
                faces.push((format!("portal entity {k} dir {d}"), p.origin, a));
            }
        }
        let player = r.register_model("models/players/sarge/upper.md3");
        for (i, (name, c, n)) in faces.iter().enumerate() {
            for (j, dist) in [48.0f32, 160.0, 400.0].iter().enumerate() {
                let eye = [c[0] + n[0] * dist + 10.0 * j as f32, c[1] + n[1] * dist, c[2] + n[2] * dist + 8.0];
                let ang = look_at(eye, *c);
                let mut s = Scene::new(refdef(eye, ang, 500 + 1777 * j as i32));
                s.entities = portals.clone();
                // the player, seen in the mirror only
                let mut p = model(player, [eye[0], eye[1], eye[2] - 20.0], 2, 3, 0.5);
                p.renderfx = RF_THIRD_PERSON as i32;
                s.entities.push(p);
                let mut sp = entity(RT_SPRITE, ahead(eye, ang, dist * 0.5));
                sp.customShader = r.register_shader("sprites/plasma1");
                sp.radius = 8.0;
                s.entities.push(sp);
                s.dlights.push(Dlight { origin: ahead(eye, ang, dist * 0.7), intensity: 200.0, color: [0.5, 1.0, 0.5], additive: false });
                assert!(!frame(&r, &format!("{map} {name} {i} at {dist}"), &s));
            }
        }
        r.shutdown(true);
        eprintln!("portals {map}: {} faces, {} portal entities, {} log lines equal", faces.len(), portals.len(), r.lines.get());
    }
}

/// Skies: looking up from the spawns, with r_fastsky and r_drawSun.
#[test]
fn skies() {
    let _g = lock();
    for map in ["q3dm10", "q3dm3", "q3dm6", "q3tourney1", "q3ctf1", "q3dm17", "q3tourney5"] {
        let Some(r) = Renderers::init(&[("r_drawSun", "1")], |_| {}) else { return };
        load(&r, map);
        for (i, (o, yaw)) in spawns(map).iter().enumerate().take(3) {
            for (j, pitch) in [-89.0f32, -45.0, -10.0].iter().enumerate() {
                cvar_set("r_fastsky", if (i + j) % 4 == 3 { "1" } else { "0" });
                let fd = refdef([o[0], o[1], o[2] + 40.0], [*pitch, *yaw + 30.0 * j as f32, 0.0], 3000 + 100 * i as i32);
                assert!(!frame(&r, &format!("{map} sky {i}/{j}"), &Scene::new(fd)));
            }
        }
        r.shutdown(true);
        eprintln!("skies {map}: {} log lines equal", r.lines.get());
    }
}

/// Up to the 32 dynamic lights, against walls, floors and curves.
#[test]
fn dlights() {
    let _g = lock();
    for map in ["q3dm1", "q3dm17", "q3dm6"] {
        let Some(r) = Renderers::init(&[], |_| {}) else { return };
        load(&r, map);
        for (i, (o, yaw)) in spawns(map).iter().enumerate().take(4) {
            let eye = [o[0], o[1], o[2] + 40.0];
            let ang = [20.0, *yaw, 0.0];
            let mut s = Scene::new(refdef(eye, ang, 100 * i as i32));
            let n = [1, 8, 33][i % 3];
            for k in 0..n {
                let a = angles_to_axis([(k * 37 % 90) as f32 - 30.0, *yaw + (k * 53 % 120) as f32 - 60.0, 0.0])[0];
                let d = 30.0 + (k * 41 % 300) as f32;
                s.dlights.push(Dlight {
                    origin: [eye[0] + a[0] * d, eye[1] + a[1] * d, eye[2] + a[2] * d - 30.0],
                    intensity: 50.0 + (k * 29 % 400) as f32,
                    color: [(k % 3) as f32 / 2.0, (k % 5) as f32 / 4.0, 1.0 - (k % 2) as f32],
                    additive: k % 4 == 1,
                });
            }
            let upper = r.register_model("models/players/sarge/upper.md3");
            s.entities.push(model(upper, ahead(eye, ang, 90.0), 1, 2, 0.5));
            assert!(!frame(&r, &format!("{map} dlights {i}"), &s));
        }
        r.shutdown(true);
        eprintln!("dlights {map}: {} log lines equal", r.lines.get());
    }
}

const MAPS: &[&str] = &["q3dm1", "q3dm7", "q3dm11", "q3dm13", "q3dm17", "q3tourney2", "q3ctf1", "q3dm5"];

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, failure_persistence: None, ..ProptestConfig::default() })]
    /// Generated views over the maps: a spawn, random angles and offset,
    /// time and field of view, a few entities and lights.
    #[test]
    fn views(
        map in 0..MAPS.len(),
        views in prop::collection::vec(
            (0..64usize, (-89.0f32..89.0, -180.0f32..180.0, -20.0f32..20.0), (-40.0f32..40.0, -40.0f32..40.0, -20.0f32..80.0),
             0..2_000_000i32, 30.0f32..130.0, 0..4usize),
            1..5),
    ) {
        let _g = lock();
        let Some(r) = Renderers::init(&[], |_| {}) else { return Ok(()) };
        let m = MAPS[map];
        load(&r, m);
        let sp = spawns(m);
        let upper = r.register_model("models/players/sarge/upper.md3");
        let plasma = r.register_shader("sprites/plasma1");
        let portals = portal_entities(m);
        for (k, (si, ang, off, time, fov, nents)) in views.iter().enumerate() {
            let (o, _) = sp[si % sp.len()];
            let eye = [o[0] + off.0, o[1] + off.1, o[2] + off.2];
            let ang = [ang.0, ang.1, ang.2];
            let mut fd = refdef(eye, ang, *time);
            fd.fov_x = *fov;
            let x = fd.width as f64 / (fd.fov_x as f64 / 360.0 * std::f64::consts::PI).tan();
            fd.fov_y = ((fd.height as f64).atan2(x) * 360.0 / std::f64::consts::PI) as f32;
            let mut s = Scene::new(fd);
            s.entities = portals.clone();
            for e in 0..*nents {
                let mut m = model(upper, ahead(eye, ang, 60.0 + 40.0 * e as f32), e as i32, e as i32 + 4, 0.25 * e as f32);
                m.shaderRGBA = [255, 0, 0, 255];
                s.entities.push(m);
                let mut sp = entity(RT_SPRITE, ahead(eye, [ang[0] + 10.0, ang[1] + 10.0 * e as f32, 0.0], 100.0));
                sp.customShader = plasma;
                sp.radius = 5.0 + e as f32;
                s.entities.push(sp);
                s.dlights.push(Dlight { origin: ahead(eye, ang, 50.0 * e as f32 + 20.0), intensity: 300.0, color: [1.0, 1.0, 1.0], additive: false });
            }
            let what = format!("{m} view {k}");
            assert!(!frame(&r, &what, &s));
        }
        r.shutdown(true);
    }
}
