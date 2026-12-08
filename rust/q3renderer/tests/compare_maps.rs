//! Every map in the paks through both renderers: LoadWorld, then frames
//! from the map's spawn points and intermission point (and points between
//! them), with the scene the cgame would add: player and item models,
//! sprites, beams, rails, lightning, dlights, polys, 2D on top. GL call
//! logs, prints and return values must be equal; and the back end at
//! chosen places and settings (see "the back end on chosen places" below).
//!
//! Env: RENDERER_MAPS=q3dm1,q3dm7 to pick maps (default: all);
//! RENDERER_VIEWS (default 4) views per map.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
mod common;

use common::*;
use proptest::prelude::*;
use std::ffi::c_int;

/// The maps to test: maps/*.bsp in the paks, or RENDERER_MAPS.
fn maps() -> Vec<String> {
    if let Ok(m) = std::env::var("RENDERER_MAPS") {
        return m.split(',').map(|s| format!("maps/{s}.bsp")).collect();
    }
    let Some(p) = paks() else { return Vec::new() };
    let mut v = p.names(|n| n.starts_with("maps/") && n.ends_with(".bsp"));
    v.sort();
    v.dedup();
    v
}

fn views() -> usize {
    std::env::var("RENDERER_VIEWS").ok().and_then(|v| v.parse().ok()).unwrap_or(4)
}

/// A small deterministic generator (xorshift) for the scene contents.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as u32
    }
    fn f(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (self.next() % 10000) as f32 / 10000.0 * (hi - lo)
    }
}

/// A map's misc_portal_surface entities as the cgame adds them
/// (CG_Portal): origin, oldorigin = the targeted camera (or the surface
/// itself for a mirror), axis[0] the camera's view direction, frame the
/// rotate speed, oldframe the swing flag, skinNum the rotate offset.
fn portals(map: &str) -> Vec<refEntity_t> {
    let ents = oracle::pak::entities(map);
    let get = |e: &Vec<(String, String)>, k: &str| e.iter().find(|(a, _)| a == k).map(|(_, b)| b.clone());
    let vec3 = |s: Option<String>| -> Option<[f32; 3]> {
        let f: Vec<f32> = s?.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        (f.len() == 3).then(|| [f[0], f[1], f[2]])
    };
    let mut out = Vec::new();
    for e in &ents {
        if get(e, "classname").as_deref() != Some("misc_portal_surface") {
            continue;
        }
        let Some(o) = vec3(get(e, "origin")) else { continue };
        let mut re = entity(RT_PORTALSURFACE, o);
        if let Some(t) = get(e, "target") {
            if let Some(cam) = ents.iter().find(|c| get(c, "targetname").as_deref() == Some(t.as_str())) {
                if let Some(co) = vec3(get(cam, "origin")) {
                    re.oldorigin = co;
                }
                let flags: i32 = get(cam, "spawnflags").and_then(|v| v.parse().ok()).unwrap_or(0);
                re.frame = if flags & 1 != 0 { 25 } else if flags & 2 != 0 { 75 } else { 0 };
                re.oldframe = (flags & 4 == 0) as i32;
                let yaw: f32 = get(cam, "angle").and_then(|v| v.parse().ok()).unwrap_or(0.0);
                re.axis = angles_to_axis([0.0, yaw, 0.0]);
                re.skinNum = 90;
            }
        }
        out.push(re);
    }
    out
}

/// Media the scenes use (registered once per map, as the cgame does).
struct Media {
    models: Vec<qhandle_t>,
    shaders: Vec<qhandle_t>,
    skin: qhandle_t,
    rail_core: qhandle_t,
    rail_rings: qhandle_t,
    lightning: qhandle_t,
    beam: qhandle_t,
    mark: qhandle_t,
    flare: qhandle_t,
    chars: qhandle_t,
}

fn register_media(r: &Renderers) -> Media {
    let models = [
        "models/players/sarge/upper.md3",
        "models/players/sarge/lower.md3",
        "models/players/sarge/head.md3",
        "models/weapons2/rocketl/rocketl.md3",
        "models/weapons2/railgun/railgun.md3",
        "models/powerups/health/large_cross.md3",
        "models/powerups/armor/armor_red.md3",
        "models/ammo/rocket/rocket.md3",
        "models/flags/r_flag.md3",
        "models/gibs/skull.md3",
    ]
    .iter()
    .map(|m| r.register_model(m))
    .collect();
    let shaders = [
        "sprites/plasma1",
        "sprites/balloon3",
        "waterBubble",
        "smokePuff",
        "viewBloodBlend",
        "powerups/quad",
        "powerups/regen",
        "models/weapons2/rocketl/muzzy",
    ]
    .iter()
    .map(|s| r.register_shader(s))
    .collect();
    Media {
        models,
        shaders,
        skin: r.register_skin("models/players/sarge/upper_default.skin"),
        rail_core: r.register_shader("railCore"),
        rail_rings: r.register_shader("railDisc"),
        lightning: r.register_shader("lightningBoltNew"),
        beam: r.register_shader("lightningBolt"),
        mark: r.register_shader("gfx/damage/burn_med_mrk"),
        flare: r.register_shader("flareShader"),
        chars: r.register_shader("gfx/2d/bigchars"),
    }
}

/// The views of a map: spawn points, the intermission point, and points
/// between pairs of them, looking along their yaw (or a generated one).
fn viewpoints(map: &str, n: usize, rng: &mut Rng) -> Vec<([f32; 3], [f32; 3])> {
    let mut pts: Vec<([f32; 3], f32)> = Vec::new();
    for class in ["info_player_intermission", "info_player_deathmatch", "team_CTF_redspawn", "info_player_start"] {
        pts.extend(oracle::pak::entity_origins(map, class));
    }
    if pts.is_empty() {
        pts.push(([0.0, 0.0, 64.0], 0.0));
    }
    let mut v = Vec::new();
    // looking at each portal surface from in front of it (from each side)
    for p in portals(map) {
        for (dx, yaw) in [(-96.0, 0.0), (96.0, 180.0), (0.0, 90.0), (0.0, 270.0)] {
            let o = if yaw == 90.0 || yaw == 270.0 {
                [p.origin[0], p.origin[1] - dx - if yaw == 90.0 { 96.0 } else { -96.0 }, p.origin[2]]
            } else {
                [p.origin[0] + dx, p.origin[1], p.origin[2]]
            };
            v.push((o, [0.0, yaw, 0.0]));
        }
    }
    for i in 0..n {
        let (mut o, yaw) = pts[i * 7 % pts.len()];
        if i >= pts.len() {
            let (o2, _) = pts[(i * 3 + 1) % pts.len()];
            for k in 0..3 {
                o[k] = (o[k] + o2[k]) * 0.5;
            }
        }
        o[2] += 26.0;
        let pitch = rng.f(-30.0, 30.0);
        let yaw = if i % 2 == 0 { yaw } else { rng.f(0.0, 360.0) };
        v.push((o, [pitch, yaw, 0.0]));
    }
    v
}

/// One frame: a scene from `org` with entities, dlights and polys in front
/// of the view, then 2D.
unsafe fn scene(re: &refexport_t, m: &Media, portals: &[refEntity_t], org: [f32; 3], ang: [f32; 3], time: c_int, seed: u64) {
    let mut rng = Rng(seed | 1);
    let fd = refdef(org, ang, time);
    let fwd = fd.viewaxis[0];
    let right = fd.viewaxis[1];
    let at = |d: f32, s: f32, u: f32| -> [f32; 3] {
        let mut p = org;
        for k in 0..3 {
            p[k] += fwd[k] * d + right[k] * s;
        }
        p[2] += u;
        p
    };
    re.ClearScene.unwrap()();
    for p in portals {
        re.AddRefEntityToScene.unwrap()(p);
    }

    // models: players (lerped frames, skin), items, weapons
    for (i, &h) in m.models.iter().enumerate() {
        let mut e = entity(RT_MODEL, at(80.0 + 30.0 * i as f32, rng.f(-60.0, 60.0), rng.f(-20.0, 10.0)));
        e.hModel = h;
        e.frame = (rng.next() % 4) as c_int;
        e.oldframe = (rng.next() % 4) as c_int;
        e.backlerp = rng.f(0.0, 1.0);
        e.axis = angles_to_axis([0.0, rng.f(0.0, 360.0), 0.0]);
        if i == 0 {
            e.customSkin = m.skin;
        }
        if i == 3 {
            e.renderfx = RF_MINLIGHT as c_int | RF_FIRST_PERSON as c_int;
        }
        if i == 5 {
            e.nonNormalizedAxes = qtrue;
            for k in 0..3 {
                for j in 0..3 {
                    e.axis[k][j] *= 1.5;
                }
            }
        }
        if i == 6 {
            e.customShader = m.shaders[5];
        }
        e.shaderRGBA = [255, (rng.next() & 255) as u8, 128, 255];
        e.shaderTime = rng.f(0.0, 2.0);
        re.AddRefEntityToScene.unwrap()(&e);
    }
    // sprites
    for (i, &s) in m.shaders.iter().enumerate() {
        let mut e = entity(RT_SPRITE, at(60.0 + 20.0 * i as f32, rng.f(-40.0, 40.0), rng.f(-10.0, 20.0)));
        e.customShader = s;
        e.radius = rng.f(4.0, 24.0);
        e.rotation = rng.f(0.0, 360.0);
        e.shaderRGBA = [(rng.next() & 255) as u8, 255, 255, (rng.next() & 255) as u8];
        re.AddRefEntityToScene.unwrap()(&e);
    }
    // a rail (core and rings), a lightning bolt, a beam
    let mut e = entity(RT_RAIL_CORE, at(10.0, -20.0, -8.0));
    e.oldorigin = at(400.0, 30.0, 10.0);
    e.customShader = m.rail_core;
    e.shaderRGBA = [0, 255, 128, 255];
    re.AddRefEntityToScene.unwrap()(&e);
    e.reType = RT_RAIL_RINGS;
    e.customShader = m.rail_rings;
    re.AddRefEntityToScene.unwrap()(&e);
    let mut e = entity(RT_LIGHTNING, at(10.0, 10.0, -8.0));
    e.oldorigin = at(300.0, -50.0, 0.0);
    e.customShader = m.lightning;
    re.AddRefEntityToScene.unwrap()(&e);
    let mut e = entity(RT_BEAM, at(20.0, 0.0, 0.0));
    e.oldorigin = at(200.0, 0.0, 40.0);
    e.customShader = m.beam;
    re.AddRefEntityToScene.unwrap()(&e);

    // marks and a flare-ish poly
    for i in 0..4 {
        let c = at(100.0 + 40.0 * i as f32, rng.f(-50.0, 50.0), -30.0);
        let mut v: [polyVert_t; 4] = std::mem::zeroed();
        let st = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let d = [[-8.0, -8.0], [8.0, -8.0], [8.0, 8.0], [-8.0, 8.0]];
        for k in 0..4 {
            v[k].xyz = [c[0] + d[k][0], c[1] + d[k][1], c[2]];
            v[k].st = st[k];
            v[k].modulate = [255, 200, 100, 255];
        }
        re.AddPolyToScene.unwrap()(if i == 3 { m.flare } else { m.mark }, 4, v.as_ptr(), 1);
    }
    // dlights
    for i in 0..4 {
        let p = at(50.0 + 60.0 * i as f32, rng.f(-80.0, 80.0), rng.f(-30.0, 30.0));
        if i % 2 == 0 {
            re.AddLightToScene.unwrap()(p.as_ptr(), rng.f(100.0, 300.0), 1.0, rng.f(0.0, 1.0), 0.5);
        } else {
            re.AddAdditiveLightToScene.unwrap()(p.as_ptr(), rng.f(100.0, 300.0), 0.2, 0.4, 1.0);
        }
    }
    re.RenderScene.unwrap()(&fd);

    // 2D on top: a small second view (as the cgame's model views), text
    re.ClearScene.unwrap()();
    let mut fd2 = refdef(org, [0.0, ang[1] + 180.0, 0.0], time);
    fd2.x = 500;
    fd2.y = 20;
    fd2.width = 120;
    fd2.height = 90;
    fd2.rdflags = RDF_NOWORLDMODEL as c_int;
    let mut e = entity(RT_MODEL, [fd2.vieworg[0] - 70.0, fd2.vieworg[1], fd2.vieworg[2]]);
    e.hModel = m.models[2];
    re.AddRefEntityToScene.unwrap()(&e);
    re.RenderScene.unwrap()(&fd2);
    re.SetColor.unwrap()([1.0f32, 1.0, 0.0, 0.75].as_ptr());
    for i in 0..8 {
        let ch = (b'A' + i) as f32;
        let (row, col) = ((ch as i32 >> 4) as f32, (ch as i32 & 15) as f32);
        re.DrawStretchPic.unwrap()(
            10.0 + 16.0 * i as f32,
            440.0,
            16.0,
            16.0,
            col * 0.0625,
            row * 0.0625,
            col * 0.0625 + 0.0625,
            row * 0.0625 + 0.0625,
            m.chars,
        );
    }
    re.SetColor.unwrap()(std::ptr::null());
}

fn run_maps(list: Vec<String>, cvars: &[(&str, &str)], gl: impl Fn(&mut oracle::TestGlConfig) + Copy, nviews: usize) {
    let _g = lock();
    let Some(r) = Renderers::init(cvars, gl) else { return };
    let mut first = true;
    for map in &list {
        if !first {
            r.shutdown(false);
            r.begin_registration();
        }
        first = false;
        let t = std::time::Instant::now();
        if r.load_world(map) {
            eprintln!("{map}: LoadWorld ended in an error on both sides: {}", oracle::error_message());
            continue;
        }
        let media = register_media(&r);
        r.both("EndRegistration", |re, _| unsafe { re.EndRegistration.unwrap()() });
        let mut rng = Rng(0x9e3779b97f4a7c15 ^ map.len() as u64);
        let ports = portals(map);
        for (i, (org, ang)) in viewpoints(map, nviews, &mut rng).into_iter().enumerate() {
            let time = 1000 + 1733 * i as c_int;
            let seed = rng.next() as u64;
            // the portal cameras as the maps have them, rotating, rolled,
            // with the portal entities too far from their surfaces (so no
            // portal view is drawn), or as mirrors
            let ports: Vec<refEntity_t> = ports
                .iter()
                .map(|p| {
                    let mut p = *p;
                    match (i + map.len()) % 5 {
                        1 => (p.oldframe, p.frame) = (1, 30),
                        2 => (p.oldframe, p.skinNum) = (0, 45),
                        3 => p.origin[2] += 1000.0,
                        4 => p.oldorigin = p.origin,
                        _ => {}
                    }
                    p
                })
                .collect();
            r.frame(&format!("{map} view {i} at {org:?} {ang:?}"), |re| unsafe {
                scene(re, &media, &ports, org, ang, time, seed)
            });
        }
        eprintln!("{map}: {} portals, {} views equal ({:.1} s, {} log lines so far)", ports.len(), nviews, t.elapsed().as_secs_f32(), r.lines.get());
    }
    r.shutdown(true);
}

#[test]
fn maps_default() {
    run_maps(maps(), &[("r_flares", "1"), ("r_dynamiclight", "1")], |_| {}, views());
}

/// A few maps (fog, sky, portals, curves, flares) under one setting.
fn some_maps(cvars: &[(&str, &str)], gl: impl Fn(&mut oracle::TestGlConfig) + Copy) {
    let list = if std::env::var_os("RENDERER_MAPS").is_some() {
        maps()
    } else {
        ["q3dm0", "q3dm7", "q3dm11", "q3dm12", "q3ctf1", "q3tourney2", "q3dm17"]
            .iter()
            .map(|m| format!("maps/{m}.bsp"))
            .collect()
    };
    if paks().is_some() {
        run_maps(list, cvars, gl, 3);
    }
}

#[test]
fn maps_no_multitexture_no_cva() {
    some_maps(&[("r_flares", "1")], |g| {
        g.multitexture = 0;
        g.compiledVertexArrays = 0;
        g.maxActiveTextures = 1;
    });
}

#[test]
fn maps_vertex_light_picmip() {
    some_maps(&[("r_vertexLight", "1"), ("r_picmip", "2"), ("r_texturebits", "16"), ("r_roundImagesDown", "0"), ("r_drawSun", "1")], |_| {});
}

#[test]
fn maps_debug_views() {
    some_maps(
        &[
            ("r_showtris", "1"),
            ("r_shownormals", "1"),
            ("r_lightmap", "1"),
            ("r_speeds", "1"),
            ("r_measureOverdraw", "1"),
            ("r_debugSort", "1000"),
            ("r_clear", "1"),
            ("r_showImages", "1"),
        ],
        |_| {},
    );
}

#[test]
fn maps_shadows_fullbright_lods() {
    some_maps(
        &[
            ("cg_shadows", "2"),
            ("r_fullbright", "1"),
            ("r_lodbias", "1"),
            ("r_subdivisions", "8"),
            ("r_fastsky", "1"),
            ("r_novis", "1"),
            ("r_nocull", "1"),
            ("r_drawSun", "1"),
            ("r_lightmap", "2"),
        ],
        |_| {},
    );
}

#[test]
fn maps_shadows_planar_misc() {
    some_maps(
        &[
            ("cg_shadows", "3"),
            ("r_colorMipLevels", "1"),
            ("r_simpleMipMaps", "0"),
            ("r_overBrightBits", "0"),
            ("r_intensity", "1.5"),
            ("r_gamma", "1.3"),
            ("r_dlightBacks", "0"),
            ("r_singleShader", "1"),
            ("r_textureMode", "GL_LINEAR_MIPMAP_NEAREST"),
            ("r_detailTextures", "0"),
            ("r_ignoreFastPath", "1"),
        ],
        |g| {
            g.textureEnvAdd = 0;
            g.deviceSupportsGamma = 0;
            g.textureCompression = 1;
            g.hardwareType = 2;
        },
    );
}

// ---- the back end on chosen places (tr_backend.c, tr_shade.c,
// tr_surface.c): fog volumes (the view inside and outside, entities in
// fog), mirrors and portals, skies, many dynamic lights, generated views
// (proptest), curves at several LODs; the debug cvars one at a time, the
// latched cvars and GL configurations, 2D, StretchRaw, draw buffers,
// stereo, hyperspace and screenshots. Scenes are common::Scene.

fn spawns(map: &str) -> Vec<([f32; 3], f32)> {
    let p = format!("maps/{map}.bsp");
    let mut v = oracle::pak::entity_origins(&p, "info_player_deathmatch");
    v.extend(oracle::pak::entity_origins(&p, "info_player_start"));
    v.extend(oracle::pak::entity_origins(&p, "team_CTF_redspawn"));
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
fn fog_volumes() {
    fog_volumes_with(&[]);
}

/// The fog pass of the fast-path iterators (vertex lit, lightmapped
/// multitexture), with their log comments.
#[test]
fn fog_volumes_fast_paths() {
    fog_volumes_with(&[("r_ignoreFastPath", "0"), ("r_logFile", "1")]);
    fog_volumes_with(&[("r_ignoreFastPath", "0"), ("r_vertexLight", "1"), ("r_logFile", "1")]);
}

fn fog_volumes_with(cvars: &[(&str, &str)]) {
    let _g = lock();
    for map in ["q3dm7", "q3dm9", "q3dm14", "q3ctf3", "q3tourney3", "q3dm19", "q3dm4"] {
        let Some(r) = Renderers::init(cvars, |_| {}) else { return };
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
        let portals = portals(&format!("maps/{map}.bsp"));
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
fn many_dlights() {
    many_dlights_with(&[]);
}

/// Dynamic lights on the fast-path iterators, and r_lightmap there.
#[test]
fn many_dlights_fast_paths() {
    many_dlights_with(&[("r_ignoreFastPath", "0")]);
    many_dlights_with(&[("r_ignoreFastPath", "0"), ("r_vertexLight", "1"), ("r_lightmap", "1")]);
    many_dlights_with(&[("r_ignoreFastPath", "0"), ("r_lightmap", "1")]);
}

fn many_dlights_with(cvars: &[(&str, &str)]) {
    let _g = lock();
    for map in ["q3dm1", "q3dm17", "q3dm6", "q3dm12"] {
        let Some(r) = Renderers::init(cvars, |_| {}) else { return };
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
        // the brush models (doors, platforms), lit: their dlights are
        // transformed into the entity's space (R_TransformDlights)
        for k in 1..6 {
            let h = r.register_model(&format!("*{k}"));
            let b = r.both_ret(&format!("ModelBounds *{k}"), |re| unsafe {
                let (mut mins, mut maxs) = ([0f32; 3], [0f32; 3]);
                re.ModelBounds.unwrap()(h, mins.as_mut_ptr(), maxs.as_mut_ptr());
                [mins, maxs].concat().iter().map(|f| f.to_bits()).collect::<Vec<u32>>()
            });
            let b: Vec<f32> = b.iter().map(|&x| f32::from_bits(x)).collect();
            let c = [(b[0] + b[3]) / 2.0, (b[1] + b[4]) / 2.0, (b[2] + b[5]) / 2.0];
            let eye = [c[0] - 150.0, c[1] + 40.0, c[2] + 50.0];
            let mut s = Scene::new(refdef(eye, look_at(eye, c), 700 + k));
            let mut e = entity(RT_MODEL, [0.0, 0.0, 0.0]);
            e.hModel = h;
            s.entities.push(e);
            let mut e2 = e;
            e2.origin = [8.0, -4.0, 2.0];
            e2.axis = angles_to_axis([0.0, 3.0, 0.0]);
            s.entities.push(e2);
            s.dlights.push(Dlight { origin: [c[0] - 20.0, c[1], c[2]], intensity: 300.0, color: [1.0, 0.5, 0.5], additive: false });
            s.dlights.push(Dlight { origin: [c[0], c[1] + 30.0, c[2] + 10.0], intensity: 200.0, color: [0.5, 0.5, 1.0], additive: true });
            assert!(!frame(&r, &format!("{map} bmodel *{k}"), &s));
        }
        r.shutdown(true);
        eprintln!("dlights {map}: {} log lines equal", r.lines.get());
    }
}

const VIEW_MAPS: &[&str] = &["q3dm1", "q3dm7", "q3dm11", "q3dm13", "q3dm17", "q3tourney2", "q3ctf1", "q3dm5"];

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, failure_persistence: None, ..ProptestConfig::default() })]
    /// Generated views over the maps: a spawn, random angles and offset,
    /// time and field of view, a few entities and lights.
    #[test]
    fn generated_views(
        map in 0..VIEW_MAPS.len(),
        views in prop::collection::vec(
            (0..64usize, (-89.0f32..89.0, -180.0f32..180.0, -20.0f32..20.0), (-40.0f32..40.0, -40.0f32..40.0, -20.0f32..80.0),
             0..2_000_000i32, 30.0f32..130.0, 0..4usize),
            1..5),
    ) {
        let _g = lock();
        let Some(r) = Renderers::init(&[], |_| {}) else { return Ok(()) };
        let m = VIEW_MAPS[map];
        load(&r, m);
        let sp = spawns(m);
        let upper = r.register_model("models/players/sarge/upper.md3");
        let plasma = r.register_shader("sprites/plasma1");
        let portals = portals(&format!("maps/{m}.bsp"));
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

/// The world: faces, curves at several distances (LOD), triangle soups,
/// flares; under r_lodCurveError and r_subdivisions settings.
#[test]
fn world_surfaces() {
    let _g = lock();
    for (map, cvars) in [
        ("q3dm1", vec![]),
        ("q3dm17", vec![("r_lodCurveError", "10000"), ("r_subdivisions", "1")]),
        ("q3dm6", vec![("r_lodCurveError", "1"), ("r_subdivisions", "20")]),
        ("q3tourney2", vec![("r_flares", "1")]),
    ] {
        let Some(r) = Renderers::init(&cvars, |_| {}) else { return };
        let path = format!("maps/{map}.bsp");
        assert!(!r.load_world(&path));
        let spawns = oracle::pak::entity_origins(&path, "info_player_deathmatch");
        for (i, (o, yaw)) in spawns.iter().enumerate().take(6) {
            for (j, pitch) in [-30.0f32, 0.0, 40.0].iter().enumerate() {
                let fd = refdef([o[0], o[1], o[2] + 40.0], [*pitch, *yaw + 60.0 * j as f32, 0.0], 1000 + 77 * i as i32);
                let s = Scene::new(fd);
                assert!(!frame(&r, &format!("{map} view {i}/{j}"), &s));
            }
        }
        r.shutdown(true);
        eprintln!("world_surfaces {map}: {} log lines equal", r.lines.get());
    }
}

const BACKEND_MAP: &str = "maps/q3dm7.bsp";

struct BackendAssets {
    shaders: Vec<qhandle_t>,
    models: Vec<qhandle_t>,
}

fn backend_assets(r: &Renderers) -> BackendAssets {
    BackendAssets {
        shaders: ["white", "console", "gfx/2d/bigchars", "railCore", "sprites/plasma1", "textures/sfx/flame1side", "menuback", "gfx/2d/crosshaira", "no/such"]
            .iter()
            .map(|s| r.register_shader(s))
            .collect(),
        models: ["models/players/sarge/upper.md3", "models/weapons2/rocketl/rocketl.md3", "models/ammo/rocket/rocket.md3", "models/players/sarge/head.md3"]
            .iter()
            .map(|m| r.register_model(m))
            .collect(),
    }
}

/// The 2D of a HUD: pics of several shaders, colours and NULL colour.
fn hud(a: &BackendAssets, n: usize) -> Vec<Draw2D> {
    let mut v = Vec::new();
    for i in 0..n {
        let sh = a.shaders[i % a.shaders.len()];
        if i % 3 == 0 {
            v.push(Draw2D::Color(Some([1.0, i as f32 / n as f32, 0.25, 0.5 + (i % 2) as f32 * 0.5])));
        } else if i % 5 == 0 {
            v.push(Draw2D::Color(None));
        }
        let f = i as f32;
        v.push(Draw2D::Pic {
            x: (f * 37.5) % 600.0,
            y: (f * 13.25) % 440.0,
            w: 8.0 + f % 50.0,
            h: 16.0 + f % 20.0,
            s1: 0.0625 * (i % 16) as f32,
            t1: 0.0625 * (i / 16 % 16) as f32,
            s2: 0.0625 * (i % 16 + 1) as f32,
            t2: 0.0625 * (i / 16 % 16 + 1) as f32,
            shader: sh,
        });
    }
    v
}

/// A world view on q3dm7 with entities of each kind, dynamic lights, and a
/// HUD.
fn rich_scene(a: &BackendAssets, k: usize, time: i32) -> Scene {
    let spawns = oracle::pak::entity_origins(BACKEND_MAP, "info_player_deathmatch");
    let (o, yaw) = spawns[k % spawns.len()];
    let fd = refdef([o[0], o[1], o[2] + 40.0], [10.0, yaw, 0.0], time);
    let mut s = Scene::new(fd);
    let at = |d: f32, side: f32, up: f32| {
        let ax = fd.viewaxis;
        let o = fd.vieworg;
        [
            o[0] + ax[0][0] * d + ax[1][0] * side + ax[2][0] * up,
            o[1] + ax[0][1] * d + ax[1][1] * side + ax[2][1] * up,
            o[2] + ax[0][2] * d + ax[1][2] * side + ax[2][2] * up,
        ]
    };
    let mut m = model(a.models[0], at(100.0, 0.0, -10.0), 5, 9, 0.3);
    m.axis = angles_to_axis([0.0, yaw + 180.0, 0.0]);
    s.entities.push(m);
    // the weapon: depth hacked, first person
    let mut w = model(a.models[1], at(12.0, -6.0, -8.0), 0, 0, 0.0);
    w.renderfx = (RF_DEPTHHACK | RF_FIRST_PERSON | RF_MINLIGHT) as i32;
    w.axis = fd.viewaxis;
    s.entities.push(w);
    let mut m = model(a.models[2], at(70.0, 20.0, 5.0), 0, 0, 0.0);
    m.renderfx = RF_NOSHADOW as i32;
    s.entities.push(m);
    let mut sp = entity(RT_SPRITE, at(80.0, -25.0, 10.0));
    sp.customShader = a.shaders[4];
    sp.radius = 10.0;
    s.entities.push(sp);
    let mut rc = entity(RT_RAIL_CORE, at(30.0, 5.0, -5.0));
    rc.oldorigin = at(600.0, 40.0, 30.0);
    rc.customShader = a.shaders[3];
    s.entities.push(rc);
    s.polys.push(quad(a.shaders[5], at(90.0, 30.0, 0.0), 10.0, [255, 200, 100, 255]));
    s.dlights.push(Dlight { origin: at(60.0, 0.0, 0.0), intensity: 200.0, color: [1.0, 0.7, 0.3], additive: false });
    s.dlights.push(Dlight { origin: at(150.0, -40.0, -30.0), intensity: 300.0, color: [0.3, 0.3, 1.0], additive: true });
    s.draw2d = hud(a, 12);
    s
}

fn frames(r: &Renderers, a: &BackendAssets, what: &str, n: usize) {
    for k in 0..n {
        let s = rich_scene(a, k, 1000 + 333 * k as i32);
        assert!(!frame(r, &format!("{what} {k}"), &s), "{what} {k}: {}", oracle::error_message());
    }
}

fn backend_world(cvars: &[(&str, &str)], gl: impl FnOnce(&mut oracle::TestGlConfig)) -> Option<(Renderers, BackendAssets)> {
    let r = Renderers::init(cvars, gl)?;
    let a = backend_assets(&r);
    assert!(!r.load_world(BACKEND_MAP));
    Some((r, a))
}

/// The cvars read each frame, toggled between frames.
#[test]
fn debug_cvars() {
    let _g = lock();
    let Some((r, a)) = backend_world(&[], |_| {}) else { return };
    frames(&r, &a, "default", 2);
    for (cv, vals) in [
        ("r_showtris", &["1"][..]),
        ("r_shownormals", &["1"]),
        ("r_primitives", &["1", "2", "3", "-1"]),
        ("r_measureOverdraw", &["1"]),
        ("r_showImages", &["1", "2"]),
        ("r_speeds", &["1", "2", "3", "4", "5", "6"]),
        ("r_finish", &["1"]),
        ("r_clear", &["1"]),
        ("r_fastsky", &["1"]),
        ("r_nobind", &["1"]),
        ("r_lightmap", &["1"]),
        ("r_logFile", &["1"]),
        ("cg_shadows", &["1", "2", "3"]),
        ("r_dlightBacks", &["0"]),
        ("r_showsky", &["1"]),
        ("r_skipBackEnd", &["1"]),
        ("r_singleShader", &["1"]),
        ("r_debugSurface", &["1"]),
        ("r_drawSun", &["1"]),
        ("r_dynamiclight", &["0"]),
        ("r_drawentities", &["0"]),
        ("r_offsetfactor", &["-3"]),
        ("r_offsetunits", &["-7"]),
        ("r_debugSort", &["1"]),
        ("r_portalOnly", &["1"]),
        ("r_lodbias", &["2"]),
        ("r_znear", &["1"]),
        ("r_norefresh", &["1"]),
    ] {
        let c = unsafe { oracle::test_cvar(SIDE_C, cstr(cv).as_ptr()) };
        assert!(!c.is_null(), "no cvar {cv}");
        let old = unsafe { std::ffi::CStr::from_ptr((*c).string) }.to_string_lossy().into_owned();
        for v in vals {
            cvar_set(cv, v);
            frames(&r, &a, &format!("{cv} {v}"), 2);
        }
        cvar_set(cv, &old);
    }
    // r_showImages with no 2D drawn (RB_ShowImages sets up 2D itself)
    cvar_set("r_showImages", "1");
    let mut s = rich_scene(&a, 1, 900);
    s.draw2d.clear();
    assert!(!frame(&r, "r_showImages no 2D", &s));
    cvar_set("r_showImages", "0");
    // all the debug drawing at once
    cvar_set("r_showtris", "1");
    cvar_set("r_shownormals", "1");
    cvar_set("r_primitives", "2");
    frames(&r, &a, "showtris+shownormals", 2);
    r.shutdown(true);
    eprintln!("debug_cvars: {} log lines equal", r.lines.get());
}

/// The latched cvars and GL configurations: a new renderer each.
#[test]
fn configurations() {
    let _g = lock();
    type Gl = fn(&mut oracle::TestGlConfig);
    let configs: Vec<(&str, Vec<(&str, &str)>, Gl)> = vec![
        ("fast path", vec![("r_ignoreFastPath", "0")], |_| {}),
        ("vertex light", vec![("r_vertexLight", "1")], |_| {}),
        ("vertex light, fast path", vec![("r_vertexLight", "1"), ("r_ignoreFastPath", "0")], |_| {}),
        ("fullbright", vec![("r_fullbright", "1")], |_| {}),
        ("no multitexture", vec![("r_ignoreFastPath", "0")], |g| g.multitexture = 0),
        ("no CVA", vec![("r_ignoreFastPath", "0")], |g| g.compiledVertexArrays = 0),
        ("no env add", vec![], |g| g.textureEnvAdd = 0),
        ("ext off", vec![("r_ext_multitexture", "0"), ("r_ext_compiled_vertex_array", "0"), ("r_ext_texture_env_add", "0")], |_| {}),
        ("permedia2", vec![("r_lightmap", "1")], |g| g.hardwareType = GLHW_PERMEDIA2 as i32),
        ("ragepro", vec![], |g| g.hardwareType = GLHW_RAGEPRO as i32),
        ("overbright", vec![("r_overBrightBits", "2"), ("r_mapOverBrightBits", "3")], |g| g.deviceSupportsGamma = 1),
        ("no stencil", vec![("cg_shadows", "2"), ("r_measureOverdraw", "1")], |g| g.stencilBits = 0),
        ("stencil shadows", vec![("cg_shadows", "2"), ("r_stencilbits", "8")], |g| g.stencilBits = 8),
        ("picmip", vec![("r_picmip", "2"), ("r_colorbits", "16"), ("r_texturebits", "16")], |_| {}),
    ];
    for (name, cvars, gl) in configs {
        let Some((r, a)) = backend_world(&cvars, gl) else { return };
        frames(&r, &a, name, 3);
        r.shutdown(true);
        eprintln!("configurations {name}: {} log lines equal", r.lines.get());
    }
}

/// 2D only: many pics (more than tess holds), shader changes, colours,
/// StretchRaw and cinematics.
#[test]
fn draw_2d() {
    let _g = lock();
    let Some(r) = Renderers::init(&[], |_| {}) else { return };
    let a = backend_assets(&r);
    let mut s = Scene::new(refdef([0.0; 3], [0.0; 3], 0));
    s.render = false;
    s.draw2d = hud(&a, 40);
    assert!(!frame(&r, "hud", &s));
    // one shader, more quads than tess holds
    s.draw2d = (0..400)
        .map(|i| Draw2D::Pic { x: i as f32, y: (i * 3 % 480) as f32, w: 8.0, h: 8.0, s1: 0.0, t1: 0.0, s2: 1.0, t2: 1.0, shader: a.shaders[2] })
        .collect();
    assert!(!frame(&r, "many pics", &s));
    // a 3D scene, then 2D, then 3D again in one frame
    let mut fd = refdef([0.0; 3], [0.0; 3], 100);
    fd.rdflags = RDF_NOWORLDMODEL as i32;
    let ent = model(a.models[3], [60.0, 0.0, 0.0], 0, 0, 0.0);
    let pics = hud(&a, 6);
    r.frame("3d 2d 3d", |re| unsafe {
        for pass in 0..2 {
            re.ClearScene.unwrap()();
            re.AddRefEntityToScene.unwrap()(&ent);
            let mut f = fd;
            f.x = 100 * pass;
            f.width = 320;
            f.height = 240;
            re.RenderScene.unwrap()(&f);
            let s = Scene { render: false, draw2d: pics.clone(), ..Scene::new(fd) };
            s.submit(re);
        }
    });
    check_globals("3d 2d 3d");

    // StretchRaw and UploadCinematic
    let data: Vec<u8> = (0..256 * 128 * 4).map(|i| (i * 7 % 251) as u8).collect();
    for (cols, rows, client, dirty) in [(256, 128, 0, 1), (256, 128, 0, 0), (256, 128, 0, 1), (64, 64, 1, 1), (128, 256, 0, 1)] {
        r.frame(&format!("StretchRaw {cols}x{rows} {client} {dirty}"), |re| unsafe {
            re.DrawStretchRaw.unwrap()(10, 20, 300, 200, cols, rows, data.as_ptr(), client, dirty);
            re.UploadCinematic.unwrap()(300, 200, cols, rows, data.as_ptr(), client + 1, dirty);
            re.UploadCinematic.unwrap()(300, 200, cols, rows, data.as_ptr(), client + 1, 1 - dirty);
        });
        check_globals("StretchRaw");
    }
    cvar_set("r_speeds", "1");
    r.frame("StretchRaw r_speeds", |re| unsafe {
        re.DrawStretchRaw.unwrap()(0, 0, 640, 480, 64, 64, data.as_ptr(), 2, 1);
    });
    // not a power of two: an error
    let e = r.frame("StretchRaw 100x64", |re| unsafe {
        re.DrawStretchRaw.unwrap()(0, 0, 640, 480, 100, 64, data.as_ptr(), 2, 1);
    });
    assert!(e);
    r.shutdown(true);
    eprintln!("draw_2d: {} log lines equal", r.lines.get());
}

/// The command list: draw buffers, stereo, hyperspace, screenshots.
#[test]
fn commands() {
    let _g = lock();
    let Some((r, a)) = backend_world(&[], |_| {}) else { return };
    for buf in ["GL_FRONT", "GL_BACK", "junk"] {
        cvar_set("r_drawBuffer", buf);
        frames(&r, &a, &format!("r_drawBuffer {buf}"), 1);
    }
    cvar_set("r_drawBuffer", "GL_BACK");
    // hyperspace
    let mut s = rich_scene(&a, 0, 4321);
    s.refdef.rdflags |= RDF_HYPERSPACE as i32;
    assert!(!frame(&r, "hyperspace", &s));
    s.refdef.time = 4500;
    assert!(!frame(&r, "hyperspace 2", &s));
    // screenshots: the command, then the frame that executes it
    for c in ["screenshot", "screenshot silent", "screenshot shot0001", "screenshotJPEG", "screenshotJPEG silent", "screenshot levelshot"] {
        r.cmd(c);
        frames(&r, &a, c, 1);
    }
    r.shutdown(true);

    // stereo
    let Some((r, a)) = backend_world(&[("r_stereo", "1")], |g| g.stereo = 1) else { return };
    for k in 0..2 {
        let s = rich_scene(&a, k, 2000 + k as i32);
        r.both("stereo", |re, _| unsafe {
            re.BeginFrame.unwrap()(STEREO_LEFT);
            s.submit(re);
            re.BeginFrame.unwrap()(STEREO_RIGHT);
            s.submit(re);
            let (mut fe, mut be) = (0, 0);
            re.EndFrame.unwrap()(&mut fe, &mut be);
        });
        check_globals("stereo");
    }
    r.shutdown(true);
    eprintln!("commands: {} log lines equal", r.lines.get());
}
