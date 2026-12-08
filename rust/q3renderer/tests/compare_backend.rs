//! tr_backend.c (and the parts of tr_shade.c the debug cvars switch on)
//! against the C: 2D (SetColor, StretchPic, StretchRaw, cinematics), the
//! render command list (draw buffer, stereo, swap, screenshots), the debug
//! and performance cvars (r_showtris, r_shownormals, r_primitives,
//! r_measureOverdraw, r_showImages, r_speeds, r_finish, r_clear,
//! r_fastsky, r_nobind, r_lightmap, r_shadows ...), hyperspace, depth-hacked
//! entities, and GL configurations without multitexture, compiled vertex
//! arrays or GL_ADD. GL call logs and back end globals compared.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
mod common;
mod scene;

use common::*;
use scene::*;

const MAP: &str = "maps/q3dm7.bsp";

struct Assets {
    shaders: Vec<qhandle_t>,
    models: Vec<qhandle_t>,
}

fn assets(r: &Renderers) -> Assets {
    Assets {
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
fn hud(a: &Assets, n: usize) -> Vec<Draw2D> {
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
fn rich_scene(a: &Assets, k: usize, time: i32) -> Scene {
    let spawns = oracle::pak::entity_origins(MAP, "info_player_deathmatch");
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

fn frames(r: &Renderers, a: &Assets, what: &str, n: usize) {
    for k in 0..n {
        let s = rich_scene(a, k, 1000 + 333 * k as i32);
        assert!(!frame(r, &format!("{what} {k}"), &s), "{what} {k}: {}", oracle::error_message());
    }
}

fn world(cvars: &[(&str, &str)], gl: impl FnOnce(&mut oracle::TestGlConfig)) -> Option<(Renderers, Assets)> {
    let r = Renderers::init(cvars, gl)?;
    let a = assets(&r);
    assert!(!r.load_world(MAP));
    Some((r, a))
}

/// The cvars read each frame, toggled between frames.
#[test]
fn debug_cvars() {
    let _g = lock();
    let Some((r, a)) = world(&[], |_| {}) else { return };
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
        let Some((r, a)) = world(&cvars, gl) else { return };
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
    let a = assets(&r);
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
    let Some((r, a)) = world(&[], |_| {}) else { return };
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
    let Some((r, a)) = world(&[("r_stereo", "1")], |g| g.stereo = 1) else { return };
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
