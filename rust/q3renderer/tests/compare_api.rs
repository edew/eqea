//! The rest of refexport_t on both renderers, with pak data: every model
//! (RegisterModel, ModelBounds, LerpTag over frames and tags), every skin,
//! every shader in the scripts (RegisterShader / NoMip), the console
//! commands (imagelist, shaderlist, skinlist, modellist, modelist,
//! gfxinfo, screenshot, screenshotJPEG), RemapShader, RegisterFont,
//! DrawStretchRaw/UploadCinematic, and on a loaded map MarkFragments,
//! LightForPoint, inPVS and GetEntityToken at generated inputs (proptest,
//! PROPTEST_RNG_SEED fixes the seed). Logs and results must be equal.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
mod common;

use common::*;
use proptest::prelude::*;
use proptest::test_runner::{Config, TestRunner};
use std::ffi::{c_char, c_int};

/// The shader names defined in the pak scripts (scripts/*.shader), in
/// file order.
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

#[test]
fn models_and_tags() {
    let _g = lock();
    let Some(r) = Renderers::init(&[], |_| {}) else { return };
    let p = paks().unwrap();
    let mut models = p.names(|n| (n.ends_with(".md3") || n.ends_with(".md4")) && !n.contains("_1.md3") && !n.contains("_2.md3"));
    models.sort();
    models.dedup();
    let tags = ["tag_head", "tag_torso", "tag_weapon", "tag_flash", "tag_barrel", "tag_floor", "no_such_tag"];
    let mut n = 0;
    for m in &models {
        let h = r.register_model(m);
        n += 1;
        let (mins, maxs) = r.both_ret(&format!("ModelBounds {m}"), |re| unsafe {
            let (mut a, mut b) = ([0f32; 3], [0f32; 3]);
            re.ModelBounds.unwrap()(h, a.as_mut_ptr(), b.as_mut_ptr());
            (a.map(f32::to_bits), b.map(f32::to_bits))
        });
        let _ = (mins, maxs);
        for (i, t) in tags.iter().enumerate() {
            let tn = cstr(t);
            let (f0, f1, frac) = ((i as c_int * 3) % 7 - 1, (i as c_int * 5) % 9, i as f32 * 0.17);
            r.both_ret(&format!("LerpTag {m} {t}"), |re| unsafe {
                let mut o: orientation_t = std::mem::zeroed();
                let ret = re.LerpTag.unwrap()(&mut o, h, f0, f1, frac, tn.as_ptr());
                (ret, bytes(&o))
            });
        }
    }
    for s in p.names(|n| n.ends_with(".skin")) {
        r.register_skin(&s);
    }
    r.register_skin("models/players/sarge/no_such.skin");
    // (a name not ending in .skin is not tried: the C then writes the
    // shader pointer past its 8-byte block, into the shader_t that
    // R_FindShader has just allocated after it; see tr_image.rs)
    r.cmd("modellist");
    r.cmd("skinlist");
    eprintln!("models_and_tags: {n} models, {} log lines equal", r.lines.get());
    r.shutdown(true);
}

#[test]
fn every_script_shader() {
    let _g = lock();
    let Some(r) = Renderers::init(&[("r_printShaders", "1")], |_| {}) else { return };
    let names = script_shaders();
    for (i, s) in names.iter().enumerate() {
        if i % 3 == 0 {
            r.register_shader_nomip(s);
        } else {
            r.register_shader(s);
        }
    }
    r.cmd("shaderlist");
    r.cmd("imagelist");
    r.cmd("gfxinfo");
    r.cmd("modelist");
    eprintln!("every_script_shader: {} shaders, {} log lines equal", names.len(), r.lines.get());
    r.shutdown(true);
}

#[test]
fn misc_exports() {
    let _g = lock();
    let Some(r) = Renderers::init(&[], |_| {}) else { return };
    r.load_world("maps/q3dm1.bsp");
    // RemapShader, then a frame that uses it
    for (a, b, t) in [
        ("textures/base_wall/metalfloor_wall_5", "textures/base_wall/metalfloor_wall_9b", "1.5"),
        ("white", "gfx/2d/bigchars", ""),
        ("no/such/shader", "textures/base_wall/metalfloor_wall_9b", "0"),
        (&"x".repeat(70), "white", "0"),
    ] {
        let (a, b, t) = (cstr(a), cstr(b), cstr(t));
        r.both("RemapShader", |re, _| unsafe { re.RemapShader.unwrap()(a.as_ptr(), b.as_ptr(), t.as_ptr()) });
    }
    // GetEntityToken until the end
    loop {
        let (ret, tok) = r.both_ret("GetEntityToken", |re| unsafe {
            let mut buf = [0 as c_char; 64];
            let ret = re.GetEntityToken.unwrap()(buf.as_mut_ptr(), buf.len() as c_int);
            (ret, buf.map(|c| c as u8).to_vec())
        });
        let _ = tok;
        if ret == 0 {
            break;
        }
    }
    // fonts (baseq3 has no font .dat files: the not-found path) and the
    // cinematic upload paths
    for (f, size) in [("fonts/fontImage", 12), ("fonts/fontImage", 16), ("fonts/fontImage", 20), ("fonts/fontImage", 12)] {
        let f = cstr(f);
        r.both_ret("RegisterFont", |re| unsafe {
            let mut fi: fontInfo_t = std::mem::zeroed();
            re.RegisterFont.unwrap()(f.as_ptr(), size, &mut fi);
            bytes(&fi)
        });
    }
    let raw: Vec<u8> = (0..256 * 128 * 4).map(|i| (i * 7 % 251) as u8).collect();
    r.frame("StretchRaw", |re| unsafe {
        re.DrawStretchRaw.unwrap()(10, 20, 300, 200, 256, 128, raw.as_ptr(), 0, qtrue);
        re.DrawStretchRaw.unwrap()(10, 20, 300, 200, 256, 128, raw.as_ptr(), 0, qfalse);
        re.UploadCinematic.unwrap()(256, 256, 128, 64, raw.as_ptr(), 1, qtrue);
        re.UploadCinematic.unwrap()(256, 256, 128, 64, raw.as_ptr(), 1, qfalse);
        re.UploadCinematic.unwrap()(256, 256, 256, 128, raw.as_ptr(), 1, qtrue);
    });
    let fd = refdef([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 100);
    let _ = fd;
    r.frame("frame after remap", |re| unsafe {
        let o = oracle::pak::entity_origins("maps/q3dm1.bsp", "info_player_deathmatch");
        let (org, yaw) = o[0];
        let fd = refdef([org[0], org[1], org[2] + 26.0], [0.0, yaw, 0.0], 2000);
        re.ClearScene.unwrap()();
        re.RenderScene.unwrap()(&fd);
    });
    for c in ["screenshot", "screenshot levelshot", "screenshot silent", "screenshotJPEG", "screenshotJPEG silent"] {
        r.frame(c, |_| {});
        r.cmd(c);
        r.frame("after screenshot", |_| {});
    }
    eprintln!("misc_exports: {} log lines equal", r.lines.get());
    r.shutdown(true);
}

/// MarkFragments, LightForPoint and inPVS at generated points of a map.
fn queries(map: &str, cases: u32) {
    let _g = lock();
    let Some(r) = Renderers::init(&[], |_| {}) else { return };
    r.load_world(map);
    let o = oracle::pak::entity_origins(map, "info_player_deathmatch");
    let base = if o.is_empty() { [0.0f32; 3] } else { o[0].0 };
    let pt = move || (-600.0f32..600.0, -600.0f32..600.0, -200.0f32..300.0).prop_map(move |(x, y, z)| [base[0] + x, base[1] + y, base[2] + z]);
    let mut runner = TestRunner::new(Config { cases, failure_persistence: None, ..Config::default() });
    runner
        .run(&(pt(), pt(), -64.0f32..64.0, -64.0f32..64.0, 1usize..8, 0usize..12, prop::bool::ANY), |(a, b, dx, dy, n, maxf, odd)| {
            // a polygon of n points around a, projected along a->b
            let mut pts = vec![[0f32; 3]; n];
            for (i, p) in pts.iter_mut().enumerate() {
                let ang = i as f32 * 6.2831855 / n as f32;
                *p = [a[0] + dx * ang.cos(), a[1] + dy * ang.sin(), a[2] + if odd { dx * 0.1 } else { 0.0 }];
            }
            let proj = [b[0] - a[0], b[1] - a[1], (b[2] - a[2]) * 0.1];
            r.both_ret("MarkFragments", |re| unsafe {
                let mut pbuf = [[0f32; 3]; 384];
                let mut frags: [markFragment_t; 128] = std::mem::zeroed();
                let k = re.MarkFragments.unwrap()(
                    n as c_int,
                    pts.as_ptr(),
                    proj.as_ptr(),
                    384,
                    pbuf.as_mut_ptr() as *mut f32,
                    maxf as c_int,
                    frags.as_mut_ptr(),
                );
                let fr = &frags[..(k.max(0) as usize).min(128)];
                let used: usize = fr.iter().map(|f| (f.firstPoint + f.numPoints) as usize).max().unwrap_or(0);
                (
                    k,
                    fr.iter().map(|f| (f.firstPoint, f.numPoints)).collect::<Vec<_>>(),
                    pbuf[..used.min(384)].iter().flatten().map(|f| f.to_bits()).collect::<Vec<_>>(),
                )
            });
            r.both_ret("LightForPoint", |re| unsafe {
                let (mut amb, mut dir, mut ldir) = ([0f32; 3], [0f32; 3], [0f32; 3]);
                let mut p = a;
                let k = re.LightForPoint.unwrap()(p.as_mut_ptr(), amb.as_mut_ptr(), dir.as_mut_ptr(), ldir.as_mut_ptr());
                (k, amb.map(f32::to_bits), dir.map(f32::to_bits), ldir.map(f32::to_bits))
            });
            r.both_ret("inPVS", |re| unsafe { re.inPVS.unwrap()(a.as_ptr(), b.as_ptr()) });
            Ok(())
        })
        .unwrap();
    eprintln!("queries {map}: {cases} cases, {} log lines equal", r.lines.get());
    r.shutdown(true);
}

#[test]
fn queries_q3dm1() {
    queries("maps/q3dm1.bsp", 256);
}

#[test]
fn queries_q3dm17() {
    queries("maps/q3dm17.bsp", 256);
}

#[test]
fn queries_q3ctf2() {
    queries("maps/q3ctf2.bsp", 128);
}
