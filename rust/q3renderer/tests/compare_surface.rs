//! tr_surface.c against the C: every entity type the back end tessellates
//! (models, sprites, beams, rail cores and rings, lightning, the axis of a
//! model-less entity), polys, the tess overflow paths, md3 lerping, and
//! the world's faces, grids (curves at several LODs) and triangle soups.
//! GL call logs and back end globals compared after each frame.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
mod common;
mod scene;

use common::*;
use proptest::prelude::*;
use scene::*;

fn noworld(time: i32) -> refdef_t {
    let mut fd = refdef([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], time);
    fd.rdflags = RDF_NOWORLDMODEL as i32;
    fd
}

#[derive(Debug, Clone)]
struct Ent {
    kind: u32,
    o: [f32; 3],
    old: [f32; 3],
    rgba: [u8; 4],
    radius: f32,
    rotation: f32,
    frame: i32,
    oldframe: i32,
    backlerp: f32,
    angles: [f32; 3],
    shader: usize,
    model: usize,
    renderfx: i32,
}

const TYPES: &[u32] = &[RT_MODEL, RT_SPRITE, RT_BEAM, RT_RAIL_CORE, RT_RAIL_RINGS, RT_LIGHTNING, RT_PORTALSURFACE];

fn ent_strategy() -> impl Strategy<Value = Ent> {
    let v = || (-60.0f32..60.0, -60.0f32..60.0, -60.0f32..60.0);
    (
        (0..TYPES.len(), (40.0f32..200.0, -80.0f32..80.0, -60.0f32..60.0), v(), any::<[u8; 4]>()),
        (0.0f32..40.0, -400.0f32..400.0, 0..30i32, 0..30i32, prop_oneof![Just(0.0f32), 0.0f32..1.0]),
        ((-180.0f32..180.0, -180.0f32..180.0, -180.0f32..180.0), 0..8usize, 0..5usize, prop_oneof![Just(0), Just(RF_DEPTHHACK as i32), Just(RF_NOSHADOW as i32 | RF_LIGHTING_ORIGIN as i32)]),
    )
        .prop_map(|((k, o, d, rgba), (radius, rotation, frame, oldframe, backlerp), (a, shader, model, renderfx))| Ent {
            kind: TYPES[k],
            o: [o.0, o.1, o.2],
            old: [o.0 + d.0 * 3.0, o.1 + d.1 * 3.0, o.2 + d.2],
            rgba,
            radius,
            rotation,
            frame,
            oldframe,
            backlerp,
            angles: [a.0, a.1, a.2],
            shader,
            model,
            renderfx,
        })
}

const SHADERS: &[&str] = &[
    "railCore",
    "railDisc",
    "lightningBoltNew",
    "sprites/plasma1",
    "white",
    "textures/sfx/flame1side",
    "flareShader",
    "rocketExplosion",
];
const MODELS: &[&str] = &[
    "models/players/sarge/upper.md3",
    "models/players/sarge/lower.md3",
    "models/weapons2/rocketl/rocketl.md3",
    "models/ammo/rocket/rocket.md3",
    "no/such/model.md3",
];

struct Assets {
    shaders: Vec<qhandle_t>,
    models: Vec<qhandle_t>,
}

fn assets(r: &Renderers) -> Assets {
    Assets {
        shaders: SHADERS.iter().map(|s| r.register_shader(s)).collect(),
        models: MODELS.iter().map(|m| r.register_model(m)).collect(),
    }
}

fn make(e: &Ent, a: &Assets, base: &refdef_t) -> refEntity_t {
    let o = base.vieworg;
    let ax = base.viewaxis;
    let at = |p: [f32; 3]| {
        [
            o[0] + ax[0][0] * p[0] + ax[1][0] * p[1] + ax[2][0] * p[2],
            o[1] + ax[0][1] * p[0] + ax[1][1] * p[1] + ax[2][1] * p[2],
            o[2] + ax[0][2] * p[0] + ax[1][2] * p[1] + ax[2][2] * p[2],
        ]
    };
    let mut r = entity(e.kind, at(e.o));
    r.oldorigin = at(e.old);
    r.shaderRGBA = e.rgba;
    r.radius = e.radius;
    r.rotation = e.rotation;
    r.customShader = a.shaders[e.shader];
    r.renderfx = e.renderfx;
    if e.kind == RT_MODEL {
        r.hModel = a.models[e.model];
        r.frame = e.frame;
        r.oldframe = e.oldframe;
        r.backlerp = e.backlerp;
        r.axis = angles_to_axis(e.angles);
        if e.shader < 4 {
            r.customShader = 0;
        }
    }
    r
}

/// A scene of the entities in front of the origin.
fn ents_scene(ents: &[Ent], a: &Assets, base: &refdef_t) -> Scene {
    let mut s = Scene::new(*base);
    s.entities = ents.iter().map(|e| make(e, a, base)).collect();
    s
}

#[test]
fn entity_types() {
    let _g = lock();
    let Some(r) = Renderers::init(&[], |_| {}) else { return };
    let a = assets(&r);
    let base = noworld(1500);
    let fixed = |kind: u32, o: [f32; 3], old: [f32; 3], shader: usize| Ent {
        kind,
        o,
        old,
        rgba: [200, 100, 50, 255],
        radius: 8.0,
        rotation: 0.0,
        frame: 0,
        oldframe: 0,
        backlerp: 0.0,
        angles: [0.0; 3],
        shader,
        model: 4,
        renderfx: 0,
    };
    let cases: Vec<(&str, Vec<Ent>)> = vec![
        ("beam", vec![fixed(RT_BEAM, [80.0, -30.0, 0.0], [120.0, 40.0, 10.0], 4)]),
        ("beam zero", vec![fixed(RT_BEAM, [80.0, 0.0, 0.0], [80.0, 0.0, 0.0], 4)]),
        ("rail core", vec![fixed(RT_RAIL_CORE, [60.0, -40.0, -10.0], [300.0, 50.0, 20.0], 0)]),
        ("rail rings", vec![fixed(RT_RAIL_RINGS, [60.0, -40.0, -10.0], [300.0, 50.0, 20.0], 1)]),
        ("rail rings short", vec![fixed(RT_RAIL_RINGS, [60.0, 0.0, 0.0], [70.0, 0.0, 0.0], 1)]),
        ("rail rings one seg", vec![fixed(RT_RAIL_RINGS, [60.0, 0.0, 0.0], [100.0, 0.0, 0.0], 1)]),
        ("rail rings long", vec![fixed(RT_RAIL_RINGS, [40.0, -300.0, 0.0], [2000.0, 3000.0, 100.0], 1)]),
        ("lightning", vec![fixed(RT_LIGHTNING, [50.0, 10.0, -20.0], [400.0, -30.0, 40.0], 2)]),
        ("sprite", vec![fixed(RT_SPRITE, [90.0, 10.0, 0.0], [0.0; 3], 3)]),
        ("axis", vec![fixed(RT_MODEL, [90.0, 10.0, 0.0], [0.0; 3], 4)]),
        ("portal surface", vec![fixed(RT_PORTALSURFACE, [90.0, 10.0, 0.0], [0.0; 3], 4)]),
    ];
    for (n, ents) in &cases {
        let s = ents_scene(ents, &a, &base);
        assert!(!frame(&r, n, &s), "{n}");
    }
    // the rail cvars
    for (w, cw, seg) in [("4", "1", "8"), ("32", "12", "64"), ("0", "0", "16"), ("16", "6", "1000")] {
        cvar_set("r_railWidth", w);
        cvar_set("r_railCoreWidth", cw);
        cvar_set("r_railSegmentLength", seg);
        for (n, ents) in &cases[2..7] {
            let s = ents_scene(ents, &a, &base);
            assert!(!frame(&r, &format!("{n} {w} {cw} {seg}"), &s), "{n}");
        }
    }
    r.shutdown(true);
    eprintln!("entity_types: {} log lines equal", r.lines.get());
}

/// More of one shader than tess holds: RB_CheckOverflow flushes.
#[test]
fn overflow() {
    let _g = lock();
    let Some(r) = Renderers::init(&[], |_| {}) else { return };
    let a = assets(&r);
    let base = noworld(700);
    let mut s = Scene::new(base);
    for i in 0..700 {
        let mut e = entity(RT_SPRITE, [100.0 + (i % 7) as f32, (i % 40) as f32 * 3.0 - 60.0, (i / 40) as f32 * 3.0 - 30.0]);
        e.customShader = a.shaders[3];
        e.radius = 2.0;
        e.rotation = i as f32;
        s.entities.push(e);
    }
    for i in 0..30 {
        let mut e = entity(RT_RAIL_RINGS, [50.0, i as f32, 0.0]);
        e.oldorigin = [3000.0, i as f32 * 10.0, 50.0];
        e.customShader = a.shaders[1];
        s.entities.push(e);
    }
    for i in 0..12 {
        let mut e = model(a.models[0], [80.0 + i as f32 * 5.0, 0.0, 0.0], i, i + 1, 0.5);
        e.customShader = a.shaders[4];
        s.entities.push(e);
    }
    assert!(!frame(&r, "overflow", &s));
    // a poly of more than SHADER_MAX_VERTEXES: an error in RB_CheckOverflow
    let mut s = Scene::new(base);
    let n = SHADER_MAX_VERTEXES as usize + 4;
    let verts: Vec<polyVert_t> = (0..n)
        .map(|i| {
            let t = i as f32 / n as f32 * std::f32::consts::TAU;
            polyVert_t { xyz: [100.0, 30.0 * t.cos(), 30.0 * t.sin()], st: [t.cos(), t.sin()], modulate: [255, i as u8, 0, 255] }
        })
        .collect();
    s.polys.push((a.shaders[4], verts));
    let e = r.frame("poly too big", |re| unsafe { s.submit(re) });
    eprintln!("poly too big: error {e}: {}", oracle::error_message());
    r.shutdown(true);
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

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, failure_persistence: None, ..ProptestConfig::default() })]
    /// Random entities of every type in front of the view, with and without
    /// the world.
    #[test]
    fn random_entities(ents in prop::collection::vec(ent_strategy(), 1..12), time in 0..200_000i32, world in any::<bool>()) {
        let _g = lock();
        let Some(r) = Renderers::init(&[], |_| {}) else { return Ok(()) };
        let a = assets(&r);
        let base = if world {
            assert!(!r.load_world("maps/q3dm17.bsp"));
            let (o, yaw) = oracle::pak::entity_origins("maps/q3dm17.bsp", "info_player_deathmatch")[0];
            refdef([o[0], o[1], o[2] + 40.0], [0.0, yaw, 0.0], time)
        } else {
            noworld(time)
        };
        let s = ents_scene(&ents, &a, &base);
        assert!(!frame(&r, "random entities", &s));
        r.shutdown(true);
    }
}
