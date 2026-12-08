//! Both renderers on files the paks do not have, added in front of them
//! (oracle::pak::overlay_add): an MD4 skeletal model (tr_model's
//! R_LoadMD4, tr_animation's R_AddAnimSurfaces and RB_SurfaceAnim), font
//! .dat files (tr_font), and every shader of the pak scripts drawn in 2D
//! and in 3D (sprites, model custom shaders), with and without the
//! tess fast paths; and a synthetic script with one shader per back end
//! feature (see "the back end's features" below). Logs, results and the
//! back end's globals must be equal.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
mod common;

use common::*;
use std::ffi::c_int;
use std::mem::{offset_of, size_of};

/// A small deterministic generator (xorshift).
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

fn put_i(b: &mut Vec<u8>, at: usize, v: i32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}
fn put_f(b: &mut Vec<u8>, at: usize, v: f32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}
fn put_s(b: &mut Vec<u8>, at: usize, s: &str, n: usize) {
    let s = s.as_bytes();
    b[at..at + s.len().min(n - 1)].copy_from_slice(&s[..s.len().min(n - 1)]);
}

/// An MD4 file: `frames` frames of `bones` bones, one LOD with two
/// surfaces (shaders `shaders`), vertices with 1..3 weights.
fn md4(rng: &mut Rng, frames: usize, bones: usize, shaders: [&str; 2]) -> Vec<u8> {
    let hdr = size_of::<md4Header_t>();
    let frame_size = offset_of!(md4Frame_t, bones) + bones * size_of::<md4Bone_t>();
    let ofs_frames = hdr;
    let ofs_lods = ofs_frames + frames * frame_size;
    let mut b = vec![0u8; ofs_lods + size_of::<md4LOD_t>()];
    put_i(&mut b, 0, i32::from_le_bytes(*b"IDP4"));
    put_i(&mut b, offset_of!(md4Header_t, version), 1);
    put_s(&mut b, offset_of!(md4Header_t, name), "test.md4", 64);
    put_i(&mut b, offset_of!(md4Header_t, numFrames), frames as i32);
    put_i(&mut b, offset_of!(md4Header_t, numBones), bones as i32);
    put_i(&mut b, offset_of!(md4Header_t, ofsFrames), ofs_frames as i32);
    put_i(&mut b, offset_of!(md4Header_t, numLODs), 1);
    put_i(&mut b, offset_of!(md4Header_t, ofsLODs), ofs_lods as i32);
    for f in 0..frames {
        let at = ofs_frames + f * frame_size;
        for k in 0..3 {
            put_f(&mut b, at + 4 * k, -20.0 - f as f32);
            put_f(&mut b, at + 12 + 4 * k, 20.0 + f as f32);
            put_f(&mut b, at + 24 + 4 * k, rng.f(-2.0, 2.0));
        }
        put_f(&mut b, at + 36, 30.0 + f as f32);
        for bone in 0..bones {
            let m = at + offset_of!(md4Frame_t, bones) + bone * size_of::<md4Bone_t>();
            let a = rng.f(0.0, 6.28);
            let rot = [[a.cos(), -a.sin(), 0.0, rng.f(-8.0, 8.0)], [a.sin(), a.cos(), 0.0, rng.f(-8.0, 8.0)], [0.0, 0.0, 1.0, rng.f(-8.0, 8.0)]];
            for r in 0..3 {
                for c in 0..4 {
                    put_f(&mut b, m + (r * 4 + c) * 4, rot[r][c]);
                }
            }
        }
    }
    // the LOD and its surfaces
    let lod_at = ofs_lods;
    put_i(&mut b, lod_at, 2);
    put_i(&mut b, lod_at + 4, size_of::<md4LOD_t>() as i32);
    for (si, sh) in shaders.iter().enumerate() {
        let surf_at = b.len();
        let nverts = 12 + 5 * si;
        let ntris = nverts - 2;
        let sh_size = size_of::<md4Surface_t>();
        let mut s = vec![0u8; sh_size];
        put_i(&mut s, 0, 0);
        put_s(&mut s, offset_of!(md4Surface_t, name), &format!("Surf_{si}"), 64);
        put_s(&mut s, offset_of!(md4Surface_t, shader), sh, 64);
        put_i(&mut s, offset_of!(md4Surface_t, ofsHeader), -(surf_at as i32));
        put_i(&mut s, offset_of!(md4Surface_t, numVerts), nverts as i32);
        put_i(&mut s, offset_of!(md4Surface_t, numTriangles), ntris as i32);
        put_i(&mut s, offset_of!(md4Surface_t, ofsTriangles), sh_size as i32);
        // triangles
        let mut t = Vec::new();
        for i in 0..ntris {
            for k in [0, i + 1, i + 2] {
                t.extend_from_slice(&(k as i32).to_le_bytes());
            }
        }
        let ofs_verts = sh_size + t.len();
        put_i(&mut s, offset_of!(md4Surface_t, ofsVerts), ofs_verts as i32);
        let mut v = Vec::new();
        for i in 0..nverts {
            let a = i as f32 * 0.5;
            for x in [a.cos(), a.sin(), 0.3f32] {
                v.extend_from_slice(&x.to_le_bytes());
            }
            for x in [rng.f(0.0, 1.0), rng.f(0.0, 1.0)] {
                v.extend_from_slice(&x.to_le_bytes());
            }
            let nw = 1 + i % 3;
            v.extend_from_slice(&(nw as i32).to_le_bytes());
            for w in 0..nw {
                v.extend_from_slice(&(((i + w) % bones) as i32).to_le_bytes());
                v.extend_from_slice(&(1.0f32 / nw as f32).to_le_bytes());
                for x in [rng.f(-10.0, 10.0), rng.f(-10.0, 10.0), rng.f(-10.0, 10.0)] {
                    v.extend_from_slice(&x.to_le_bytes());
                }
            }
        }
        let ofs_end = ofs_verts + v.len();
        put_i(&mut s, offset_of!(md4Surface_t, ofsBoneReferences), ofs_end as i32);
        put_i(&mut s, offset_of!(md4Surface_t, ofsEnd), ofs_end as i32);
        b.extend_from_slice(&s);
        b.extend_from_slice(&t);
        b.extend_from_slice(&v);
    }
    let end = b.len();
    put_i(&mut b, lod_at + 8, (end - lod_at) as i32);
    put_i(&mut b, offset_of!(md4Header_t, ofsEnd), end as i32);
    b
}

#[test]
fn md4_models() {
    let _g = lock();
    if paks().is_none() {
        return;
    }
    let mut rng = Rng(0x1234_5678_9abc_def1);
    oracle::pak::overlay_add("models/test/anim.md4", md4(&mut rng, 4, 6, ["models/players/sarge/band", "no/such/shader"]));
    oracle::pak::overlay_add("models/test/big.md4", md4(&mut rng, 2, 1, ["textures/base_wall/metalfloor_wall_9b", "powerups/quad"]));
    let mut bad = md4(&mut rng, 1, 2, ["white", "white"]);
    put_i(&mut bad, offset_of!(md4Header_t, version), 2);
    oracle::pak::overlay_add("models/test/badversion.md4", bad);
    let mut noframes = md4(&mut rng, 1, 2, ["white", "white"]);
    put_i(&mut noframes, offset_of!(md4Header_t, numFrames), 0);
    oracle::pak::overlay_add("models/test/noframes.md4", noframes);
    let Some(r) = Renderers::init(&[], |_| {}) else { return };
    r.load_world("maps/q3dm1.bsp");
    let h: Vec<qhandle_t> = ["models/test/anim.md4", "models/test/big.md4", "models/test/badversion.md4", "models/test/noframes.md4"]
        .iter()
        .map(|m| r.register_model(m))
        .collect();
    for &m in &h {
        r.both_ret("ModelBounds md4", |re| unsafe {
            let (mut a, mut b) = ([0f32; 3], [0f32; 3]);
            re.ModelBounds.unwrap()(m, a.as_mut_ptr(), b.as_mut_ptr());
            (a.map(f32::to_bits), b.map(f32::to_bits))
        });
        r.both_ret("LerpTag md4", |re| unsafe {
            let mut o: orientation_t = std::mem::zeroed();
            let ret = re.LerpTag.unwrap()(&mut o, m, 0, 1, 0.5, c"tag_weapon".as_ptr());
            (ret, bytes(&o))
        });
    }
    let o = oracle::pak::entity_origins("maps/q3dm1.bsp", "info_player_deathmatch");
    for (i, (org, yaw)) in o.iter().take(4).enumerate() {
        let org = [org[0], org[1], org[2] + 26.0];
        r.frame(&format!("md4 frame {i}"), |re| unsafe {
            let fd = refdef(org, [10.0, *yaw, 0.0], 1000 + 100 * i as c_int);
            re.ClearScene.unwrap()();
            for (k, &m) in h.iter().enumerate() {
                let ax = angles_to_axis([0.0, *yaw, 0.0]);
                let mut e = entity(RT_MODEL, [org[0] + ax[0][0] * 80.0, org[1] + ax[0][1] * 80.0 + 20.0 * k as f32, org[2]]);
                e.hModel = m;
                e.frame = ((i + k) % 2) as c_int;
                e.oldframe = (i % 2) as c_int;
                e.backlerp = 0.25 * i as f32;
                re.AddRefEntityToScene.unwrap()(&e);
            }
            re.AddLightToScene.unwrap()(org.as_ptr(), 200.0, 1.0, 0.5, 0.2);
            re.RenderScene.unwrap()(&fd);
        });
    }
    r.cmd("modellist");
    eprintln!("md4_models: {} log lines equal", r.lines.get());
    r.shutdown(true);
    oracle::pak::overlay_clear();
}

/// A font .dat file (sizeof(fontInfo_t) bytes: 256 glyphs, glyphScale,
/// name), glyph shaders from `shaders`.
fn font_dat(rng: &mut Rng, shaders: &[&str]) -> Vec<u8> {
    let mut b = vec![0u8; size_of::<fontInfo_t>()];
    let g = size_of::<glyphInfo_t>();
    for i in 0..256 {
        let at = i * g;
        for k in 0..7 {
            put_i(&mut b, at + 4 * k, (rng.next() % 40) as i32 - 5);
        }
        for k in 0..4 {
            put_f(&mut b, at + 28 + 4 * k, rng.f(0.0, 1.0));
        }
        put_i(&mut b, at + 44, rng.next() as i32);
        put_s(&mut b, at + 48, shaders[i % shaders.len()], 32);
    }
    put_f(&mut b, 256 * g, rng.f(0.2, 1.5));
    put_s(&mut b, 256 * g + 4, "fonts/whatever", 64);
    b
}

#[test]
fn fonts() {
    let _g = lock();
    if paks().is_none() {
        return;
    }
    let mut rng = Rng(0x0bad_cafe_f00d_1234);
    oracle::pak::overlay_add("fonts/fontImage_12.dat", font_dat(&mut rng, &["gfx/2d/bigchars", "white", "fonts/no_such"]));
    oracle::pak::overlay_add("fonts/fontImage_16.dat", font_dat(&mut rng, &["console", "gfx/2d/bigchars"]));
    let mut short = font_dat(&mut rng, &["white"]);
    short.pop();
    oracle::pak::overlay_add("fonts/fontImage_20.dat", short);
    for s in [24, 28, 32, 36, 40, 44] {
        oracle::pak::overlay_add(&format!("fonts/fontImage_{s}.dat"), font_dat(&mut rng, &["white"]));
    }
    let Some(r) = Renderers::init(&[], |_| {}) else { return };
    for size in [12, 0, 16, 12, 20, -3, 24, 28, 32, 36, 40, 44, 16] {
        r.both_ret(&format!("RegisterFont {size}"), |re| unsafe {
            let mut fi: fontInfo_t = std::mem::zeroed();
            re.RegisterFont.unwrap()(c"fonts/whatever".as_ptr(), size, &mut fi);
            bytes(&fi)
        });
    }
    eprintln!("fonts: {} log lines equal", r.lines.get());
    r.shutdown(true);
    oracle::pak::overlay_clear();
}

/// The shader names defined in the pak scripts, in file order.
fn script_shaders() -> Vec<String> {
    let Some(p) = paks() else { return Vec::new() };
    let mut out = Vec::new();
    for f in p.list("scripts", ".shader") {
        let Some(b) = p.read(&format!("scripts/{f}")) else { continue };
        let text = String::from_utf8_lossy(&b).to_string();
        let mut depth = 0;
        for line in text.lines() {
            let line = line.split("//").next().unwrap();
            for tok in line.split_whitespace() {
                match tok {
                    "{" => depth += 1,
                    "}" => depth -= 1,
                    t if depth == 0 => out.push(t.to_string()),
                    _ => {}
                }
            }
        }
    }
    out
}

/// Every script shader drawn: in 2D (DrawStretchPic), as sprites and as
/// the custom shader of a model and of a rail in a map view, with
/// varying entity colours and shader times, 48 shaders a frame.
fn every_shader_drawn(cvars: &[(&str, &str)], gl: impl FnOnce(&mut oracle::TestGlConfig)) {
    let _g = lock();
    let Some(r) = Renderers::init(cvars, gl) else { return };
    r.load_world("maps/q3dm7.bsp");
    let names = script_shaders();
    let handles: Vec<qhandle_t> = names.iter().map(|n| r.register_shader(n)).collect();
    let model = r.register_model("models/powerups/armor/armor_red.md3");
    let o = oracle::pak::entity_origins("maps/q3dm7.bsp", "info_player_deathmatch");
    let mut rng = Rng(0x5eed_5eed_5eed_5eed);
    for (fi, chunk) in handles.chunks(48).enumerate() {
        let (org, yaw) = o[fi % o.len()];
        let org = [org[0], org[1], org[2] + 26.0];
        let seed = rng.next() as u64;
        r.frame(&format!("shaders {}..{}", fi * 48, fi * 48 + chunk.len()), |re| unsafe {
            let mut rng = Rng(seed | 1);
            let mut fd = refdef(org, [0.0, yaw, 0.0], 1000 + 37 * fi as c_int);
            for k in 0..8 {
                fd.set_text(k, &mut rng);
            }
            let ax = fd.viewaxis;
            re.ClearScene.unwrap()();
            for (k, &h) in chunk.iter().enumerate() {
                let (x, y) = ((k % 8) as f32, (k / 8) as f32);
                let p = [
                    org[0] + ax[0][0] * 120.0 + ax[1][0] * (x - 3.5) * 24.0,
                    org[1] + ax[0][1] * 120.0 + ax[1][1] * (x - 3.5) * 24.0,
                    org[2] + (y - 2.5) * 20.0,
                ];
                let mut e = entity(if k % 3 == 2 { RT_MODEL } else { RT_SPRITE }, p);
                e.customShader = h;
                e.hModel = model;
                e.radius = 10.0;
                e.rotation = rng.f(0.0, 360.0);
                e.shaderRGBA = [(rng.next() & 255) as u8, (rng.next() & 255) as u8, (rng.next() & 255) as u8, (rng.next() & 255) as u8];
                e.shaderTime = rng.f(0.0, 3.0);
                if k % 5 == 0 {
                    e.renderfx = RF_DEPTHHACK as c_int;
                }
                re.AddRefEntityToScene.unwrap()(&e);
            }
            let mut rail = entity(RT_RAIL_CORE, [org[0], org[1], org[2] - 10.0]);
            rail.oldorigin = [org[0] + ax[0][0] * 300.0, org[1] + ax[0][1] * 300.0, org[2] + 20.0];
            rail.customShader = chunk[0];
            re.AddRefEntityToScene.unwrap()(&rail);
            re.AddLightToScene.unwrap()(org.as_ptr(), 250.0, 1.0, 1.0, 1.0);
            re.RenderScene.unwrap()(&fd);
            for (k, &h) in chunk.iter().enumerate() {
                let (x, y) = ((k % 8) as f32 * 80.0, (k / 8) as f32 * 80.0);
                re.SetColor.unwrap()([rng.f(0.0, 1.0), 1.0, rng.f(0.0, 1.0), rng.f(0.2, 1.0)].as_ptr());
                re.DrawStretchPic.unwrap()(x, y, 70.0, 70.0, 0.0, 0.0, 1.0, 1.0, h);
            }
            re.SetColor.unwrap()(std::ptr::null());
        });
    }
    eprintln!("every_shader_drawn: {} shaders, {} log lines equal", names.len(), r.lines.get());
    r.shutdown(true);
}

/// refdef text (deformVertexes text0..7) and colours
trait RefdefText {
    unsafe fn set_text(&mut self, k: usize, rng: &mut Rng);
}
impl RefdefText for refdef_t {
    unsafe fn set_text(&mut self, k: usize, rng: &mut Rng) {
        let s = format!("{}{}", k, rng.next() % 1000);
        for (i, c) in s.bytes().enumerate() {
            self.text[k][i] = c as std::ffi::c_char;
        }
    }
}

#[test]
fn every_shader_drawn_default() {
    every_shader_drawn(&[], |_| {});
}

#[test]
fn every_shader_drawn_fast_paths() {
    every_shader_drawn(&[("r_ignoreFastPath", "0"), ("r_vertexLight", "1")], |_| {});
}

#[test]
fn every_shader_drawn_fast_paths_lightmapped() {
    every_shader_drawn(&[("r_ignoreFastPath", "0")], |g| g.textureEnvAdd = 0);
}

#[test]
fn every_shader_drawn_single_texture() {
    every_shader_drawn(&[("r_ignoreFastPath", "0"), ("r_detailTextures", "0")], |g| {
        g.multitexture = 0;
        g.maxActiveTextures = 1;
        g.compiledVertexArrays = 0;
    });
}

// ---- the back end's features, one synthetic shader each (tr_shade.c,
// tr_shade_calc.c): a script over the paks (scripts/ctest.shader) with
// every deformVertexes, tcGen, tcMod, rgbGen and alphaGen, every waveform,
// blend and alpha functions, cull, polygon offset, animMap, multitexture
// collapse. Each is drawn on md3 models (lerped), sprites, polys and in
// 2D, at several shader times, entity colours and texture coordinates,
// with and without a world and dynamic lights. CTEST_ONLY=substring picks
// shaders.

const WAVES: &[&str] = &["sin", "triangle", "square", "sawtooth", "inversesawtooth", "noise"];
const TEX: &str = "textures/base_floor/diamond2c.jpg";
const TEX2: &str = "gfx/misc/flare.jpg";
const TEXA: &str = "gfx/misc/smokepuff3.tga";

/// (name, body) of every test shader.
fn feature_shaders() -> Vec<(String, String)> {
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
    add("blend_premult", st("blendFunc GL_ONE GL_ONE_MINUS_SRC_ALPHA"));
    add("blend_dstalpha", st("blendFunc GL_ONE_MINUS_DST_ALPHA GL_DST_ALPHA"));
    add("clamptime", format!("\tclampTime 2\n{}", st("tcMod scroll 0.5 0.5\n\t\trgbGen wave sin 0 1 0 1")));
    add("videomap", "\t{\n\t\tvideoMap video/idlogo.roq\n\t}\n".into());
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

fn feature_script() -> String {
    let mut s = String::new();
    for (n, b) in feature_shaders() {
        s += &format!("{n}\n{{\n{b}}}\n\n");
    }
    s
}

struct FeatureAssets {
    models: Vec<qhandle_t>,
}

fn feature_setup(cvars: &[(&str, &str)]) -> Option<(Renderers, FeatureAssets)> {
    oracle::pak::overlay_add("scripts/ctest.shader", feature_script().into_bytes());
    let r = Renderers::init(cvars, |_| {})?;
    let models = vec![
        r.register_model("models/players/sarge/upper.md3"),
        r.register_model("models/ammo/rocket/rocket.md3"),
        r.register_model("models/powerups/armor/armor_red.md3"),
    ];
    Some((r, FeatureAssets { models }))
}

/// A scene of everything with one shader in front of a view.
fn shader_scene(base: &refdef_t, a: &FeatureAssets, h: qhandle_t, k: u32, dl: bool) -> Scene {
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
    let (_, mut tri) = quad(h, fwd(85.0, -35.0, 20.0), 6.0, [20, 200, 90, 255]);
    tri.pop();
    s.polys.push((h, tri.clone()));
    let mut five = tri;
    five.extend(quad(h, fwd(85.0, -35.0, 26.0), 4.0, [90, 90, 255, 128]).1[..2].iter().copied());
    s.polys.push((h, five));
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

const FEATURE_TIMES: &[i32] = &[0, 1234, 98_765, 3_600_000];

fn run_matrix(r: &Renderers, a: &FeatureAssets, base: &refdef_t, only: Option<&str>, extra: &[refEntity_t]) {
    let names = feature_shaders();
    for (n, _) in &names {
        if NOISE_ERRORS.iter().any(|e| n.strip_prefix("ctest/") == Some(e)) {
            continue; // the noise waveform is an error there (error_matrix)
        }
        if only.is_some_and(|o| !n.contains(o)) {
            continue;
        }
        let h = r.register_shader(n);
        for (k, &t) in FEATURE_TIMES.iter().enumerate() {
            let mut fd = *base;
            fd.time = t;
            let mut s = shader_scene(&fd, a, h, k as u32, k % 2 == 1);
            s.entities.extend_from_slice(extra);
            assert!(!frame(r, &format!("{n} t={t}"), &s), "{n}: an error");
        }
    }
}

fn feature_only() -> Option<String> {
    std::env::var("CTEST_ONLY").ok()
}

#[test]
fn feature_shaders_noworld() {
    let _g = lock();
    let Some((r, a)) = feature_setup(&[]) else { return };
    let mut fd = refdef([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 0);
    fd.rdflags = RDF_NOWORLDMODEL as i32;
    run_matrix(&r, &a, &fd, feature_only().as_deref(), &[]);
    r.shutdown(true);
    oracle::pak::overlay_clear();
    eprintln!("shaders_noworld: {} log lines equal", r.lines.get());
}

#[test]
fn feature_shaders_world() {
    let _g = lock();
    let Some((r, a)) = feature_setup(&[]) else { return };
    assert!(!r.load_world("maps/q3dm1.bsp"));
    let (o, yaw) = oracle::pak::entity_origins("maps/q3dm1.bsp", "info_player_deathmatch")[2];
    let fd = refdef([o[0], o[1], o[2] + 40.0], [5.0, yaw, 0.0], 0);
    run_matrix(&r, &a, &fd, feature_only().as_deref(), &[]);
    r.shutdown(true);
    oracle::pak::overlay_clear();
    eprintln!("shaders_world: {} log lines equal", r.lines.get());
}

/// Overbright (tr.identityLight 1/4), fullscreen with gamma.
#[test]
fn feature_shaders_overbright() {
    let _g = lock();
    oracle::pak::overlay_add("scripts/ctest.shader", feature_script().into_bytes());
    let Some(r) = Renderers::init(&[("r_overBrightBits", "2"), ("r_mapOverBrightBits", "3")], |g| {
        g.fullscreen = 1;
        g.deviceSupportsGamma = 1;
    }) else { return };
    let a = FeatureAssets { models: vec![r.register_model("models/players/sarge/upper.md3"), r.register_model("models/ammo/rocket/rocket.md3")] };
    assert!(!r.load_world("maps/q3dm17.bsp"));
    let (o, yaw) = oracle::pak::entity_origins("maps/q3dm17.bsp", "info_player_deathmatch")[1];
    let fd = refdef([o[0], o[1], o[2] + 40.0], [-5.0, yaw, 0.0], 0);
    run_matrix(&r, &a, &fd, feature_only().as_deref(), &[]);
    r.shutdown(true);
    oracle::pak::overlay_clear();
    eprintln!("shaders_overbright: {} log lines equal", r.lines.get());
}

/// Inside a fog volume (q3dm7): the fog pass and the colour adjustments.
#[test]
fn feature_shaders_fog() {
    let _g = lock();
    let Some((r, a)) = feature_setup(&[]) else { return };
    assert!(!r.load_world("maps/q3dm7.bsp"));
    for (i, b) in fog_bounds().iter().enumerate() {
        let c = [(b[0][0] + b[1][0]) / 2.0, (b[0][1] + b[1][1]) / 2.0, b[1][2] - 20.0];
        let fd = refdef(c, [10.0, 45.0 * i as f32, 0.0], 0);
        run_matrix(&r, &a, &fd, feature_only().as_deref(), &[]);
        // and from above the fog, looking down into it
        let fd = refdef([c[0], c[1], b[1][2] + 60.0], [60.0, 45.0 * i as f32, 0.0], 0);
        run_matrix(&r, &a, &fd, feature_only().as_deref(), &[]);
    }
    r.shutdown(true);
    oracle::pak::overlay_clear();
    eprintln!("shaders_fog: {} log lines equal", r.lines.get());
}

/// The fast paths in fog, with their log comments: the vertex lit
/// iterator's fog pass (ctest/vertexlit on the models).
#[test]
fn feature_shaders_fog_fast_paths() {
    let _g = lock();
    let Some((r, a)) = feature_setup(&[("r_ignoreFastPath", "0"), ("r_logFile", "1")]) else { return };
    assert!(!r.load_world("maps/q3dm7.bsp"));
    let b = fog_bounds()[0];
    let c = [(b[0][0] + b[1][0]) / 2.0, (b[0][1] + b[1][1]) / 2.0, b[1][2] - 20.0];
    run_matrix(&r, &a, &refdef(c, [10.0, 30.0, 0.0], 0), Some(feature_only().as_deref().unwrap_or("vertexlit")), &[]);
    run_matrix(&r, &a, &refdef(c, [10.0, 30.0, 0.0], 0), Some(feature_only().as_deref().unwrap_or("mt_")), &[]);
    // the world's faces on the vertex lit iterator, dynamically lit
    let mut world: Vec<String> = faces_with_shader("textures/").into_iter().map(|(n, _, _)| n).collect();
    world.sort();
    world.dedup();
    let world: Vec<_> = world.iter().map(|n| cstr(n)).collect();
    let (n, t) = (cstr("ctest/vertexlit"), cstr("0"));
    r.both("RemapShader", |re, _| unsafe {
        for w in &world {
            re.RemapShader.unwrap()(w.as_ptr(), n.as_ptr(), t.as_ptr());
        }
    });
    for (i, (o, yaw)) in oracle::pak::entity_origins("maps/q3dm7.bsp", "info_player_deathmatch").iter().enumerate().take(4) {
        let eye = [o[0], o[1], o[2] + 40.0];
        let ang = [30.0, *yaw, 0.0];
        let mut s = Scene::new(refdef(eye, ang, 100 * i as i32));
        for k in 0..4 {
            s.dlights.push(Dlight { origin: ahead(eye, [ang[0], ang[1] + 15.0 * k as f32, 0.0], 60.0), intensity: 250.0, color: [1.0, 0.5, 0.2], additive: k == 2 });
        }
        assert!(!frame(&r, &format!("vertexlit world {i}"), &s));
    }
    r.shutdown(true);
    oracle::pak::overlay_clear();
    eprintln!("shaders_fog_fast_paths: {} log lines equal", r.lines.get());
}

/// Vertex light with r_lightmap: $lightmap stages bind the white image.
#[test]
fn feature_shaders_vertex_light() {
    let _g = lock();
    let Some((r, a)) = feature_setup(&[("r_vertexLight", "1"), ("r_lightmap", "1")]) else { return };
    assert!(!r.load_world("maps/q3dm1.bsp"));
    let (o, yaw) = oracle::pak::entity_origins("maps/q3dm1.bsp", "info_player_deathmatch")[2];
    let fd = refdef([o[0], o[1], o[2] + 40.0], [5.0, yaw, 0.0], 0);
    run_matrix(&r, &a, &fd, feature_only().as_deref(), &[]);
    // the world's own shaders under it, remapped to the lightmap ones
    let mut world: Vec<String> = faces_with_shader("textures/").into_iter().map(|(n, _, _)| n).collect();
    world.dedup();
    let world: Vec<_> = world.iter().take(12).map(|n| cstr(n)).collect();
    for sh in ["ctest/mt_lightmap", "ctest/tc_lightmap_img", "ctest/mt_lightmap2"] {
        let (n, t) = (cstr(sh), cstr("0"));
        r.both("RemapShader", |re, _| unsafe {
            for w in &world {
                re.RemapShader.unwrap()(w.as_ptr(), n.as_ptr(), t.as_ptr());
            }
        });
        assert!(!frame(&r, &format!("remapped {sh}"), &Scene::new(fd)));
    }
    r.shutdown(true);
    oracle::pak::overlay_clear();
    eprintln!("shaders_vertex_light: {} log lines equal", r.lines.get());
}

/// Seen in a mirror (q3tourney6): culling and autosprites reversed.
#[test]
fn feature_shaders_mirror() {
    let _g = lock();
    let Some((r, a)) = feature_setup(&[]) else { return };
    assert!(!r.load_world("maps/q3tourney6.bsp"));
    let faces = faces_with_shader("mirror");
    assert!(!faces.is_empty());
    let (_, c, n) = faces[0].clone();
    let eye = [c[0] + n[0] * 240.0, c[1] + n[1] * 240.0, c[2] + n[2] * 240.0];
    let fd = refdef(eye, look_at(eye, c), 0);
    let mirror = entity(RT_PORTALSURFACE, c);
    run_matrix(&r, &a, &fd, feature_only().as_deref(), &[mirror]);
    r.shutdown(true);
    oracle::pak::overlay_clear();
    eprintln!("shaders_mirror: {} log lines equal", r.lines.get());
}

/// The waveforms where noise has no table: ri.Error on both sides.
#[test]
fn feature_noise_errors() {
    let _g = lock();
    for n in NOISE_ERRORS {
        let Some((r, a)) = feature_setup(&[]) else { return };
        let mut fd = refdef([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 500);
        fd.rdflags = RDF_NOWORLDMODEL as i32;
        let h = r.register_shader(&format!("ctest/{n}"));
        let s = shader_scene(&fd, &a, h, 1, false);
        assert!(frame(&r, n, &s), "{n}: no error");
        assert!(oracle::error_message().contains("TableForFunc"), "{n}: {}", oracle::error_message());
    }
    oracle::pak::overlay_clear();
}

fn get_i(b: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// The first surface of an MD3: its offset.
fn md3_surf0(b: &[u8]) -> usize {
    get_i(b, offset_of!(md3Header_t, ofsSurfaces)) as usize
}

/// MD3s patched from pak0's: LOD chains (all, a missing base, a bad
/// middle one), a bad fileid, version and frame count, surfaces over the
/// vertex and triangle limits, an unknown surface shader; a skin that
/// misses surfaces and names a missing shader; drawn with wrapped
/// frames, r_lodbias and r_lodscale out of range and planar shadows.
#[test]
fn md3_models() {
    let _g = lock();
    let Some(p) = paks() else { return };
    let base = p.read("models/players/sarge/upper.md3").expect("upper.md3");
    let add = |n: &str, b: &Vec<u8>| oracle::pak::overlay_add(&format!("models/test/{n}"), b.clone());
    let s0 = md3_surf0(&base);
    // every LOD
    for n in ["lods.md3", "lods_1.md3", "lods_2.md3"] {
        add(n, &base);
    }
    // no base LOD: md3[0] stays NULL (registered only, as below)
    for n in ["nobase_1.md3", "nobase_2.md3"] {
        add(n, &base);
    }
    let mut bad = base.clone();
    put_i(&mut bad, offset_of!(md3Header_t, version), 14);
    // a bad LOD between good ones: the C copies the missing md3[1] down
    // to md3[0] (NULL), so this model is only registered, never drawn
    add("badmid.md3", &base);
    add("badmid_1.md3", &bad);
    add("badmid_2.md3", &base);
    add("badversion.md3", &bad);
    let mut b = base.clone();
    b[0..4].copy_from_slice(b"IDP9");
    add("badid.md3", &b);
    let mut b = base.clone();
    put_i(&mut b, offset_of!(md3Header_t, numFrames), 0);
    add("noframes.md3", &b);
    let mut b = base.clone();
    put_i(&mut b, s0 + offset_of!(md3Surface_t, numVerts), SHADER_MAX_VERTEXES as i32 + 1);
    add("manyverts.md3", &b);
    let mut b = base.clone();
    put_i(&mut b, s0 + offset_of!(md3Surface_t, numTriangles), SHADER_MAX_INDEXES as i32 / 3 + 1);
    add("manytris.md3", &b);
    let mut b = base.clone();
    let sh = s0 + get_i(&b, s0 + offset_of!(md3Surface_t, ofsShaders)) as usize;
    b[sh..sh + 64].fill(0);
    put_s(&mut b, sh, "no/such/md3shader", 64);
    add("noshader.md3", &b);
    // a skin with a surface the model lacks, one the skin lacks, and a
    // missing shader
    let name0: String = base[s0 + 4..s0 + 68].iter().take_while(|&&c| c != 0).map(|&c| (c as char).to_ascii_lowercase()).collect();
    let name0 = name0.strip_suffix("_1").map(str::to_string).unwrap_or(name0);
    oracle::pak::overlay_add(
        "models/test/odd.skin",
        format!("no_such_surface,white\n{name0},models/test/no_such_skin_shader\n").into_bytes(),
    );

    let Some(r) = Renderers::init(&[("cg_shadows", "3"), ("r_lodscale", "30")], |_| {}) else {
        oracle::pak::overlay_clear();
        return;
    };
    r.load_world("maps/q3dm1.bsp");
    let mut h = Vec::new();
    for n in ["lods", "nobase", "badmid", "badversion", "badid", "noframes", "noshader"] {
        h.push((n, r.register_model(&format!("models/test/{n}.md3"))));
    }
    for n in ["manyverts", "manytris"] {
        let name = cstr(&format!("models/test/{n}.md3"));
        let err = r.both(&format!("RegisterModel {n}"), |re, _| unsafe {
            re.RegisterModel.unwrap()(name.as_ptr());
        });
        assert!(err, "{n}: no ERR_DROP");
    }
    // a NULL name, one too long
    r.both("RegisterModel NULL", |re, _| unsafe {
        re.RegisterModel.unwrap()(std::ptr::null());
    });
    r.register_model(&format!("models/{}.md3", "x".repeat(70)));
    let skin = r.register_skin("models/test/odd.skin");
    r.cmd("modellist");
    r.both("EndRegistration", |re, _| unsafe { re.EndRegistration.unwrap()() });

    let o = oracle::pak::entity_origins("maps/q3dm1.bsp", "info_player_deathmatch");
    let (org, yaw) = o[1];
    let eye = [org[0], org[1], org[2] + 26.0];
    let ax = angles_to_axis([0.0, yaw, 0.0]);
    for (i, bias) in ["0", "5", "-5", "1"].iter().enumerate() {
        cvar_set("r_lodbias", bias);
        r.frame(&format!("md3 r_lodbias {bias}"), |re| unsafe {
            let fd = refdef(eye, [10.0, yaw, 0.0], 1000 + 100 * i as c_int);
            re.ClearScene.unwrap()();
            for (k, &(n, m)) in h.iter().enumerate() {
                // md3[0] NULL: R_AddMD3Surfaces would crash on both sides
                if n == "badmid" || n == "nobase" {
                    continue;
                }
                for (d, dist) in [60.0f32, 400.0, 1500.0].iter().enumerate() {
                    let side = 30.0 * k as f32 - 90.0;
                    let mut e = entity(
                        RT_MODEL,
                        [eye[0] + ax[0][0] * dist + ax[1][0] * side, eye[1] + ax[0][1] * dist + ax[1][1] * side, eye[2] - 20.0],
                    );
                    e.axis = ax;
                    e.hModel = m;
                    e.frame = 3 + 40 * i as c_int + d as c_int;
                    e.oldframe = 1000 + d as c_int;
                    e.backlerp = 0.25;
                    e.renderfx = RF_WRAP_FRAMES | if d == 0 { RF_SHADOW_PLANE } else { 0 };
                    e.shadowPlane = eye[2] - 50.0;
                    if d == 1 {
                        e.customSkin = skin;
                    }
                    re.AddRefEntityToScene.unwrap()(&e);
                }
            }
            re.RenderScene.unwrap()(&fd);
        });
    }
    cvar_set("r_lodbias", "0");
    r.shutdown(true);
    oracle::pak::overlay_clear();
    eprintln!("md3: {} log lines equal", r.lines.get());
}
