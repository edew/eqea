//! Both renderers on files the paks do not have, added in front of them
//! (oracle::pak::overlay_add): an MD4 skeletal model (tr_model's
//! R_LoadMD4, tr_animation's R_AddAnimSurfaces and RB_SurfaceAnim), font
//! .dat files (tr_font), and every shader of the pak scripts drawn in 2D
//! and in 3D (sprites, model custom shaders), with and without the
//! tess fast paths. Logs and results must be equal.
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
