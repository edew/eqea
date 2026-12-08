//! tr_shade.c and tr_shade_calc.c against the C: a synthetic shader script
//! (served over the paks as scripts/ctest.shader) with one shader per
//! feature: every deformVertexes, tcGen, tcMod, rgbGen and alphaGen, every
//! waveform, blend and alpha functions, cull, polygon offset, animMap,
//! multitexture collapse. Each is drawn on md3 models (lerped), sprites,
//! polys and in 2D, at several shader times, entity colours and texture
//! coordinates, with and without a world and a dynamic light, and the GL
//! call logs and back end globals compared.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
mod common;
mod scene;

use common::*;
use scene::*;

const WAVES: &[&str] = &["sin", "triangle", "square", "sawtooth", "inversesawtooth", "noise"];
const TEX: &str = "textures/base_floor/diamond2c.jpg";
const TEX2: &str = "gfx/misc/flare.jpg";
const TEXA: &str = "gfx/misc/smokepuff3.tga";

/// (name, body) of every test shader.
fn shaders() -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    let mut add = |n: &str, body: String| v.push((format!("ctest/{n}"), body));
    let st = |s: &str| format!("\t{{\n\t\tmap {TEX}\n\t\t{s}\n\t}}\n");

    // deforms
    for w in WAVES {
        add(&format!("dwave_{w}"), format!("\tdeformVertexes wave 64 {w} 0.5 3 0.25 1.3\n{}", st("rgbGen vertex")));
        add(&format!("dwave0_{w}"), format!("\tdeformVertexes wave 0 {w} 1 2 0.5 0.7\n{}", st("")));
        add(&format!("move_{w}"), format!("\tdeformVertexes move 1 2 3 {w} 0 2 0.1 0.7\n{}", st("")));
        add(&format!("rgbwave_{w}"), st(&format!("rgbGen wave {w} 0.3 0.6 0.1 2\n\t\tblendFunc blend")));
        add(&format!("alphawave_{w}"), st(&format!("alphaGen wave {w} 0.2 0.9 0.3 1.5\n\t\tblendFunc blend")));
        add(&format!("rgbwave_big_{w}"), st(&format!("rgbGen wave {w} -0.5 3 0.1 4")));
        add(&format!("stretch_{w}"), st(&format!("tcMod stretch {w} 1 0.2 0 0.5")));
        add(&format!("turb_{w}"), st(&format!("tcMod turb 0.1 0.2 0.3 {}", if *w == "sin" { "0.5" } else { "1.5" })));
    }
    add("normal", format!("\tdeformVertexes normal 0.3 1.5\n{}", st("tcGen environment")));
    add("bulge", format!("\tdeformVertexes bulge 3 6 2\n{}", st("")));
    add("bulge0", format!("\tdeformVertexes bulge 0 1 0\n{}", st("")));
    add("autosprite", format!("\tdeformVertexes autosprite\n{}", st("blendFunc add")));
    add("autosprite2", format!("\tdeformVertexes autosprite2\n{}", st("blendFunc add")));
    add("text0", format!("\tdeformVertexes text0\n\t{{\n\t\tmap gfx/2d/bigchars.tga\n\t\tblendFunc blend\n\t}}\n"));
    add("text1", format!("\tdeformVertexes text1\n\t{{\n\t\tmap gfx/2d/bigchars.tga\n\t}}\n"));
    add("projshadow", format!("\tdeformVertexes projectionShadow\n{}", st("")));
    add(
        "multideform",
        format!("\tdeformVertexes normal 0.2 1\n\tdeformVertexes wave 30 sin 0 2 0 1\n\tdeformVertexes move 0 0 2 square 0 1 0 1\n\tdeformVertexes bulge 2 4 1\n{}", st("tcGen environment\n\t\ttcMod scroll 0.1 0.2")),
    );

    // tcGen
    add("tc_env", st("tcGen environment"));
    add("tc_vector", st("tcGen vector ( 0.01 0.002 0 ) ( 0 0.003 0.02 )"));
    add("tc_lightmap", st("tcGen lightmap"));
    add("tc_base", st("tcGen base"));
    add("tc_lightmap_img", "\t{\n\t\tmap $lightmap\n\t}\n".to_string());

    // tcMod
    add("scale", st("tcMod scale 2 -3"));
    add("scroll", st("tcMod scroll 0.5 -0.25"));
    add("scroll_big", st("tcMod scroll 13.7 1001.3"));
    add("rotate", st("tcMod rotate 33"));
    add("rotate_neg", st("tcMod rotate -720"));
    add("transform", st("tcMod transform 1 0.2 0.3 1 0.1 0.2"));
    add("entity_translate", st("tcMod entityTranslate"));
    add("tcmods4", st("tcMod turb 0 0.1 0 0.5\n\t\ttcMod scale 2 2\n\t\ttcMod scroll 0.3 0.1\n\t\ttcMod rotate 45"));
    add("env_mods", st("tcGen environment\n\t\ttcMod rotate 10\n\t\ttcMod stretch sin 1 0.1 0 0.3"));

    // rgbGen
    for g in ["identity", "identityLighting", "entity", "oneMinusEntity", "vertex", "exactVertex", "oneMinusVertex", "lightingDiffuse", "const ( 0.2 0.4 0.8 )"] {
        let n = g.split_whitespace().next().unwrap();
        add(&format!("rgb_{n}"), st(&format!("rgbGen {g}")));
        add(&format!("rgbblend_{n}"), st(&format!("rgbGen {g}\n\t\tblendFunc GL_ONE GL_ONE")));
    }
    // alphaGen
    for g in ["const 0.3", "entity", "oneMinusEntity", "vertex", "oneMinusVertex", "lightingSpecular", "portal 300", "identity"] {
        let n = g.split_whitespace().next().unwrap();
        add(&format!("alpha_{n}"), st(&format!("alphaGen {g}\n\t\tblendFunc blend")));
        add(&format!("alphafunc_{n}"), st(&format!("alphaGen {g}\n\t\talphaFunc GE128\n\t\tdepthWrite")));
    }
    add("spec_diffuse", st("rgbGen lightingDiffuse\n\t\talphaGen lightingSpecular\n\t\tblendFunc GL_SRC_ALPHA GL_ONE_MINUS_SRC_ALPHA"));

    // state
    for b in [
        "add",
        "filter",
        "blend",
        "GL_SRC_ALPHA GL_ONE",
        "GL_DST_COLOR GL_SRC_COLOR",
        "GL_ONE_MINUS_DST_COLOR GL_ZERO",
        "GL_SRC_ALPHA_SATURATE GL_ONE",
        "GL_ZERO GL_ONE_MINUS_SRC_COLOR",
        "GL_DST_ALPHA GL_ONE_MINUS_DST_ALPHA",
        "GL_ONE_MINUS_SRC_ALPHA GL_SRC_ALPHA",
    ] {
        add(&format!("blend_{}", b.replace(' ', "_")), st(&format!("blendFunc {b}")));
    }
    for a in ["GT0", "LT128", "GE128"] {
        add(&format!("alphafunc_{a}"), format!("\t{{\n\t\tmap {TEXA}\n\t\talphaFunc {a}\n\t}}\n"));
    }
    add("depthequal", st("depthFunc equal\n\t\tblendFunc filter"));
    add("cull_none", format!("\tcull none\n{}", st("")));
    add("cull_back", format!("\tcull back\n{}", st("")));
    add("polyoffset", format!("\tpolygonOffset\n\tsort decal\n{}", st("blendFunc blend")));
    add("nearest", format!("\tsort nearest\n{}", st("blendFunc add")));
    add("animmap", format!("\t{{\n\t\tanimMap 7 {TEX} {TEX2} {TEXA} gfx/misc/tracer2.jpg\n\t\tblendFunc add\n\t}}\n"));
    add("clampmap", format!("\t{{\n\t\tclampMap {TEX2}\n\t\ttcMod rotate 90\n\t}}\n"));
    add("white", "\t{\n\t\tmap $whiteimage\n\t\trgbGen entity\n\t\talphaGen entity\n\t\tblendFunc blend\n\t}\n".into());
    add("nostage", "\tsurfaceparm nodraw\n".into());
    add("detail", format!("{}\t{{\n\t\tmap {TEX2}\n\t\tblendFunc GL_DST_COLOR GL_SRC_COLOR\n\t\tdetail\n\t\ttcMod scale 9 9\n\t}}\n", st("")));

    // multitexture: collapsed and not
    add("mt_filter", format!("{}\t{{\n\t\tmap {TEX2}\n\t\tblendFunc filter\n\t}}\n", st("")));
    add("mt_add", format!("{}\t{{\n\t\tmap {TEX2}\n\t\tblendFunc add\n\t}}\n", st("")));
    add("mt_lightmap", format!("\t{{\n\t\tmap $lightmap\n\t}}\n\t{{\n\t\tmap {TEX}\n\t\tblendFunc filter\n\t}}\n"));
    add("mt_lightmap2", format!("{}\t{{\n\t\tmap $lightmap\n\t\tblendFunc filter\n\t}}\n", st("")));
    add("mt_tcmod", format!("{}\t{{\n\t\tmap {TEX2}\n\t\tblendFunc filter\n\t\ttcGen environment\n\t\ttcMod scroll 0.1 0.1\n\t}}\n", st("tcMod scale 2 2")));
    add("mt_nocollapse", format!("{}\t{{\n\t\tmap {TEX2}\n\t\tblendFunc filter\n\t\trgbGen wave sin 0 1 0 1\n\t}}\n", st("")));
    add("three", format!("{}\t{{\n\t\tmap {TEX2}\n\t\tblendFunc add\n\t\ttcMod rotate 20\n\t}}\n\t{{\n\t\tmap {TEXA}\n\t\tblendFunc blend\n\t\talphaGen wave triangle 0 1 0 0.5\n\t}}\n", st("rgbGen lightingDiffuse")));
    add("vertexlit", st("rgbGen lightingDiffuse"));
    add("sky_like", format!("\tskyparms - 512 -\n{}", st("tcMod scroll 0.01 0.02")));
    add("fogged", format!("\tsurfaceparm fog\n\tfogparms ( 0.5 0.2 0.1 ) 300\n"));
    v
}

fn script() -> String {
    let mut s = String::new();
    for (n, b) in shaders() {
        s += &format!("{n}\n{{\n{b}}}\n\n");
    }
    s
}

struct Assets {
    models: Vec<qhandle_t>,
}

fn setup(cvars: &[(&str, &str)]) -> Option<(Renderers, Assets)> {
    let sc = script();
    overlay(&[("scripts/ctest.shader", sc.as_bytes())]);
    let r = Renderers::init(cvars, |_| {})?;
    let models = vec![
        r.register_model("models/players/sarge/upper.md3"),
        r.register_model("models/ammo/rocket/rocket.md3"),
        r.register_model("models/powerups/armor/armor_red.md3"),
    ];
    Some((r, Assets { models }))
}

/// A scene of everything with one shader in front of a view.
fn shader_scene(base: &refdef_t, a: &Assets, h: qhandle_t, k: u32, dl: bool) -> Scene {
    let mut s = Scene::new(*base);
    let ang = [0.0, 0.0, 0.0];
    let o = base.vieworg;
    let fwd = |d: f32, side: f32, up: f32| {
        let ax = base.viewaxis;
        [
            o[0] + ax[0][0] * d + ax[1][0] * side + ax[2][0] * up,
            o[1] + ax[0][1] * d + ax[1][1] * side + ax[2][1] * up,
            o[2] + ax[0][2] * d + ax[1][2] * side + ax[2][2] * up,
        ]
    };
    let _ = ang;
    let kf = k as f32;
    // the player torso, lerped between two frames
    let mut m = model(a.models[0], fwd(90.0, -20.0, -10.0), 3 + k as i32 % 5, 7, 0.25 + 0.125 * (k % 4) as f32);
    m.customShader = h;
    m.shaderRGBA = [200, (40 * k) as u8, 90, (255 - 30 * k) as u8];
    m.shaderTexCoord = [0.25 * kf, -0.5];
    m.shaderTime = 0.375 * kf;
    m.axis = angles_to_axis([10.0 * kf, 30.0 + 50.0 * kf, 5.0]);
    s.entities.push(m);
    // the rocket, not lerped, scaled axes
    let mut m = model(a.models[1], fwd(60.0, 25.0, 5.0), 0, 0, 0.0);
    m.customShader = h;
    m.nonNormalizedAxes = 1;
    m.axis = angles_to_axis([0.0, 90.0 * kf, 20.0]);
    for i in 0..3 {
        for j in 0..3 {
            m.axis[i][j] *= 1.5;
        }
    }
    m.shaderRGBA = [10, 250, 128, 64];
    s.entities.push(m);
    // a sprite and a rotated one
    let mut sp = entity(RT_SPRITE, fwd(120.0, 0.0, 30.0));
    sp.customShader = h;
    sp.radius = 12.0;
    sp.shaderRGBA = [255, 128, 0, 200];
    s.entities.push(sp);
    let mut sp = entity(RT_SPRITE, fwd(100.0, -30.0, 25.0));
    sp.customShader = h;
    sp.radius = 7.5;
    sp.rotation = 37.0 + 11.0 * kf;
    s.entities.push(sp);
    // a quad poly
    let p = fwd(80.0, 30.0, -20.0);
    s.polys.push(quad(h, p, 9.0, [250, 100, 30, 180]));
    if dl {
        s.dlights.push(Dlight { origin: fwd(70.0, 0.0, 0.0), intensity: 150.0, color: [1.0, 0.5, 0.25], additive: false });
        s.dlights.push(Dlight { origin: fwd(50.0, 20.0, 10.0), intensity: 90.0, color: [0.2, 0.5, 1.0], additive: true });
    }
    s.refdef.text[0][..6].copy_from_slice(&[b'h' as i8, b'e' as i8, b'l' as i8, b'l' as i8, b'o' as i8, 0]);
    s.refdef.text[1][..4].copy_from_slice(&[b'Q' as i8, b'3' as i8, b'A' as i8, 0]);
    // and in 2D
    s.draw2d.push(Draw2D::Color(Some([1.0, 0.5, 0.25, 0.75])));
    s.draw2d.push(Draw2D::Pic { x: 10.0, y: 20.0, w: 64.0, h: 48.0, s1: 0.0, t1: 0.0, s2: 1.0, t2: 1.0, shader: h });
    s.draw2d.push(Draw2D::Color(None));
    s.draw2d.push(Draw2D::Pic { x: 300.5, y: 200.25, w: 33.0, h: 17.0, s1: 0.25, t1: 0.5, s2: 2.0, t2: -1.0, shader: h });
    s
}

/// The shaders whose noise waveform has no table: ri.Error on both sides.
const NOISE_ERRORS: &[&str] = &["stretch_noise", "dwave_noise", "dwave0_noise", "move_noise", "alphawave_noise"];

const TIMES: &[i32] = &[0, 1234, 98_765, 3_600_000];

fn run_matrix(r: &Renderers, a: &Assets, base: &refdef_t, only: Option<&str>) {
    let names = shaders();
    for (n, _) in &names {
        if NOISE_ERRORS.iter().any(|e| n.strip_prefix("ctest/") == Some(e)) {
            continue; // the noise waveform is an error there (error_matrix)
        }
        if only.is_some_and(|o| !n.contains(o)) {
            continue;
        }
        let h = r.register_shader(n);
        for (k, &t) in TIMES.iter().enumerate() {
            let mut fd = *base;
            fd.time = t;
            let s = shader_scene(&fd, a, h, k as u32, k % 2 == 1);
            assert!(!frame(r, &format!("{n} t={t}"), &s), "{n}: an error");
        }
    }
}

fn only() -> Option<String> {
    std::env::var("CTEST_ONLY").ok()
}

#[test]
fn shaders_noworld() {
    let _g = lock();
    let Some((r, a)) = setup(&[]) else { return };
    let mut fd = refdef([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 0);
    fd.rdflags = RDF_NOWORLDMODEL as i32;
    run_matrix(&r, &a, &fd, only().as_deref());
    r.shutdown(true);
    eprintln!("shaders_noworld: {} log lines equal", r.lines.get());
}

#[test]
fn shaders_world() {
    let _g = lock();
    let Some((r, a)) = setup(&[]) else { return };
    assert!(!r.load_world("maps/q3dm1.bsp"));
    let (o, yaw) = oracle::pak::entity_origins("maps/q3dm1.bsp", "info_player_deathmatch")[2];
    let fd = refdef([o[0], o[1], o[2] + 40.0], [5.0, yaw, 0.0], 0);
    run_matrix(&r, &a, &fd, only().as_deref());
    r.shutdown(true);
    eprintln!("shaders_world: {} log lines equal", r.lines.get());
}

/// The waveforms where noise has no table: ri.Error on both sides.
#[test]
fn noise_errors() {
    let _g = lock();
    for n in NOISE_ERRORS {
        let Some((r, a)) = setup(&[]) else { return };
        let mut fd = refdef([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 500);
        fd.rdflags = RDF_NOWORLDMODEL as i32;
        let h = r.register_shader(&format!("ctest/{n}"));
        let s = shader_scene(&fd, &a, h, 1, false);
        assert!(frame(&r, n, &s), "{n}: no error");
        assert!(oracle::error_message().contains("TableForFunc"), "{n}: {}", oracle::error_message());
    }
}
