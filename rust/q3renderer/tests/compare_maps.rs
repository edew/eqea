//! Every map in the paks through both renderers: LoadWorld, then frames
//! from the map's spawn points and intermission point (and points between
//! them), with the scene the cgame would add: player and item models,
//! sprites, beams, rails, lightning, dlights, polys, 2D on top. GL call
//! logs, prints and return values must be equal.
//!
//! Env: RENDERER_MAPS=q3dm1,q3dm7 to pick maps (default: all);
//! RENDERER_VIEWS (default 4) views per map.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
mod common;

use common::*;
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
            // or with the portal entities too far from their surfaces
            // (so no portal view is drawn)
            let ports: Vec<refEntity_t> = ports
                .iter()
                .map(|p| {
                    let mut p = *p;
                    match i % 4 {
                        1 => (p.oldframe, p.frame) = (1, 30),
                        2 => (p.oldframe, p.skinNum) = (0, 45),
                        3 => p.origin[2] += 1000.0,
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
    some_maps(&[("r_vertexLight", "1"), ("r_picmip", "2"), ("r_texturebits", "16"), ("r_roundImagesDown", "0")], |_| {});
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
