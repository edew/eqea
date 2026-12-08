//! tr_shader.c against the port: R_Init's internal and external shaders,
//! every shader the scripts define registered in each lightmap mode (2D
//! with and without mipmaps, by vertex, white image, none, and lightmaps
//! of a loaded map), implicit shaders made from images, missing names,
//! R_RemapShader, R_FindShaderByName and the shaderlist command. After
//! each batch, the whole state is compared (state::compare_state): every
//! shader_t, stage and image in the hunks, and `tr`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
mod common;

use common::*;
use common::state;
use std::ffi::c_int;

/// Registers `names` with R_FindShader(name, lm, mip) on both sides,
/// starting the renderers again (as a map change does, then `restart`)
/// before the images or shaders run out; the state compared at each.
fn register_all(r: &Renderers, names: &[String], lm: c_int, mip: bool, label: &str, restart: &dyn Fn(&Renderers)) {
    for (k, n) in names.iter().enumerate() {
        let cn = cstr(n);
        let mut idx = [0; 2];
        r.each(&format!("{label} R_FindShader {n} {lm} {mip}"), |s| unsafe {
            let sh = if s == SIDE_RUST {
                state::R_FindShader(cn.as_ptr(), lm, mip as qboolean)
            } else {
                state::ref_R_FindShader(cn.as_ptr(), lm, mip as qboolean)
            };
            idx[s as usize] = (*sh).index;
        });
        assert_eq!(idx[0], idx[1], "{label} {n}: the shader index");
        let t = state::tr(SIDE_C);
        if t.numImages > 1900 || t.numShaders > 16000 || k + 1 == names.len() {
            state::compare_state(&format!("{label} after {n} ({}/{})", k + 1, names.len()));
            r.cmd("shaderlist");
            r.cmd("imagelist");
            if k + 1 < names.len() {
                r.shutdown(false);
                r.begin_registration();
                restart(r);
            }
        }
    }
}

/// Both renderers started with `cvars` and the GL configuration `gl`,
/// on state::install_fs's file system.
fn start_gl(cvars: &[(&str, &str)], gl: impl FnOnce(&mut oracle::TestGlConfig), missionpack: bool) -> Option<Renderers> {
    let r = Renderers::init(cvars, gl)?;
    // the renderers started on the plain paks; start them again on ours
    state::install_fs(missionpack);
    r.shutdown(false);
    r.begin_registration();
    state::compare_state("init");
    Some(r)
}

fn start(cvars: &[(&str, &str)], missionpack: bool) -> Option<Renderers> {
    start_gl(cvars, |_| {}, missionpack)
}

fn no_restart(_: &Renderers) {}

#[test]
fn init_state() {
    let _g = lock();
    let Some(r) = start(&[], false) else { return };
    r.cmd("shaderlist");
    r.cmd("skinlist");
    r.cmd("imagelist");
    r.shutdown(true);
}

/// The state comparison itself: a change to one float of a Rust-side
/// shader stage, a hunk pointer, or the world must be found.
#[test]
fn state_compare_finds_changes() {
    let _g = lock();
    let Some(r) = start(&[], false) else { return };
    load_q3dm1(&r);
    let h = r.register_shader("textures/sfx/flame1");
    assert!(h > 0);
    unsafe {
        let sh = state::tr(SIDE_RUST).shaders[h as usize];
        let st = (*sh).stages[0];
        let keep = (*st).rgbWave.base;
        (*st).rgbWave.base = f32::from_bits(keep.to_bits() ^ 1);
        assert!(!state::state_differences().is_empty(), "a stage's float");
        (*st).rgbWave.base = keep;
        let keep = (*st).bundle[0].image[0];
        (*st).bundle[0].image[0] = state::tr(SIDE_RUST).whiteImage;
        assert!(!state::state_differences().is_empty(), "a stage's image");
        (*st).bundle[0].image[0] = keep;
        let w = &mut *state::tr(SIDE_RUST).world;
        w.lightGridSize[2] += 1.0;
        assert!(!state::state_differences().is_empty(), "the world");
        w.lightGridSize[2] -= 1.0;
        let n = (*w.surfaces.add(3)).fogIndex;
        (*w.surfaces.add(3)).fogIndex = n + 1;
        assert!(!state::state_differences().is_empty(), "a surface");
        (*w.surfaces.add(3)).fogIndex = n;
    }
    state::compare_state("restored");
    r.shutdown(true);
}

fn scripts(lm: c_int, mip: bool, label: &str) {
    let _g = lock();
    let Some(r) = start(&[], false) else { return };
    let names = state::script_shader_names(false);
    assert!(names.len() > 1000, "{} shader names", names.len());
    register_all(&r, &names, lm, mip, label, &no_restart);
    r.shutdown(true);
    eprintln!("{label}: {} shaders, {} log lines equal", names.len(), r.lines.get());
}

#[test]
fn scripts_2d() {
    scripts(LIGHTMAP_2D, true, "2d");
}

#[test]
fn scripts_2d_nomip() {
    scripts(LIGHTMAP_2D, false, "2d nomip");
}

#[test]
fn scripts_by_vertex() {
    scripts(LIGHTMAP_BY_VERTEX, true, "by vertex");
}

#[test]
fn scripts_white_image() {
    scripts(LIGHTMAP_WHITEIMAGE, true, "white image");
}

#[test]
fn scripts_none() {
    scripts(LIGHTMAP_NONE, true, "none");
}

fn load_q3dm1(r: &Renderers) {
    assert!(!r.load_world("maps/q3dm1.bsp"), "LoadWorld failed");
}

/// Lightmap indexes of a loaded map: the first, the last, and one past
/// the last (which R_FindShader turns into by-vertex).
#[test]
fn scripts_lightmaps() {
    let _g = lock();
    let Some(r) = start(&[], false) else { return };
    load_q3dm1(&r);
    let n = state::tr(SIDE_C).numLightmaps;
    assert!(n > 1);
    let names = state::script_shader_names(false);
    for lm in [0, n - 1, n] {
        register_all(&r, &names, lm, true, &format!("lightmap {lm}"), &load_q3dm1);
        r.shutdown(false);
        r.begin_registration();
        load_q3dm1(&r);
    }
    r.shutdown(true);
    eprintln!("lightmaps: {} log lines equal", r.lines.get());
}

/// The images in the paks (without extension) whose names the shaders
/// get when no script defines them: implicit shaders.
fn image_names(filter: impl Fn(&str) -> bool) -> Vec<String> {
    let mut v: Vec<String> = paks()
        .unwrap()
        .names(|n| (n.ends_with(".tga") || n.ends_with(".jpg")) && filter(n))
        .into_iter()
        .map(|n| n[..n.len() - 4].to_string())
        .collect();
    v.dedup();
    v
}

fn implicit(lm: c_int, mip: bool, label: &str, cvars: &[(&str, &str)], filter: impl Fn(&str) -> bool) {
    let _g = lock();
    let Some(r) = start(cvars, false) else { return };
    let names = image_names(filter);
    let restart: &dyn Fn(&Renderers) = if lm >= 0 { &load_q3dm1 } else { &no_restart };
    restart(&r);
    register_all(&r, &names, lm, mip, label, restart);
    r.shutdown(true);
    eprintln!("{label}: {} implicit shaders, {} log lines equal", names.len(), r.lines.get());
}

#[test]
fn implicit_none() {
    implicit(LIGHTMAP_NONE, true, "implicit none", &[], |_| true);
}

#[test]
fn implicit_2d_nomip() {
    implicit(LIGHTMAP_2D, false, "implicit 2d nomip", &[], |_| true);
}

#[test]
fn implicit_2d() {
    implicit(LIGHTMAP_2D, true, "implicit 2d", &[], |n| !n.starts_with("textures/"));
}

#[test]
fn implicit_by_vertex() {
    implicit(LIGHTMAP_BY_VERTEX, true, "implicit by vertex", &[], |n| n.starts_with("textures/"));
}

#[test]
fn implicit_white_image() {
    implicit(LIGHTMAP_WHITEIMAGE, true, "implicit white image", &[], |n| n.starts_with("textures/"));
}

#[test]
fn implicit_lightmap() {
    implicit(3, true, "implicit lightmap 3", &[], |n| n.starts_with("textures/"));
}

/// The script shaders under other GL configurations and cvars: vertex
/// lighting (and the hardware that forces it), no multitexture, no
/// texture_env_add, the 3Dfx and Rage Pro paths, no detail textures.
fn scripts_with(label: &str, cvars: &[(&str, &str)], gl: impl FnOnce(&mut oracle::TestGlConfig)) {
    let _g = lock();
    let Some(r) = start_gl(cvars, gl, false) else { return };
    load_q3dm1(&r);
    let names = state::script_shader_names(false);
    for lm in [LIGHTMAP_NONE, LIGHTMAP_2D, 0] {
        register_all(&r, &names, lm, true, &format!("{label} {lm}"), &load_q3dm1);
        r.shutdown(false);
        r.begin_registration();
        load_q3dm1(&r);
    }
    r.shutdown(true);
    eprintln!("{label}: {} log lines equal", r.lines.get());
}

#[test]
fn scripts_vertex_light() {
    scripts_with("r_vertexLight", &[("r_vertexLight", "1")], |_| {});
}

#[test]
fn scripts_permedia2() {
    scripts_with("permedia2", &[], |g| g.hardwareType = GLHW_PERMEDIA2 as i32);
}

#[test]
fn scripts_ragepro_voodoo() {
    scripts_with("ragepro voodoo", &[], |g| {
        g.hardwareType = GLHW_RAGEPRO as i32;
        g.driverType = GLDRV_VOODOO as i32;
    });
}

#[test]
fn scripts_no_multitexture() {
    scripts_with("no multitexture", &[("r_detailTextures", "0"), ("r_ignoreFastPath", "1")], |g| {
        g.multitexture = 0;
        g.textureEnvAdd = 0;
    });
}

#[test]
fn scripts_no_env_add() {
    scripts_with("no env add", &[("r_printShaders", "1"), ("r_uiFullScreen", "1")], |g| g.textureEnvAdd = 0);
}

/// Names the scripts and the images do not have, odd names, handles.
#[test]
fn names_and_handles() {
    let _g = lock();
    let Some(r) = start(&[], false) else { return };
    let long = "x".repeat(63);
    let longer = "textures/".to_string() + &"y".repeat(60);
    for n in [
        "", "no/such/shader", "no/such/shader", "NO/SUCH/SHADER.tga", "white", "WHITE", "white.jpg",
        "textures\\base_wall\\c_met5_2", "textures/base_wall/c_met5_2.tga", "textures/base_wall/c_met5_2.jpg",
        "gfx/2d/bigchars.tga", "levelshots/q3dm1", "levelshots/q3dm1.jpg", "*white", "$whiteimage",
        "console", "menu/art/font1_prop", ".tga", "a", long.as_str(), longer.as_str(),
    ] {
        r.register_shader(n);
        r.register_shader_nomip(n);
        let c = cstr(n);
        for lm in [LIGHTMAP_NONE, LIGHTMAP_2D, LIGHTMAP_BY_VERTEX, LIGHTMAP_WHITEIMAGE, 0, 7] {
            let mut h = [0; 2];
            r.each(&format!("RE_RegisterShaderLightMap {n} {lm}"), |s| unsafe {
                h[s as usize] = if s == SIDE_RUST {
                    state::RE_RegisterShaderLightMap(c.as_ptr(), lm)
                } else {
                    state::ref_RE_RegisterShaderLightMap(c.as_ptr(), lm)
                };
            });
            assert_eq!(h[0], h[1], "RE_RegisterShaderLightMap {n} {lm}");
        }
        let mut f = [0; 2];
        r.each(&format!("R_FindShaderByName {n}"), |s| unsafe {
            let sh = if s == SIDE_RUST {
                state::R_FindShaderByName(c.as_ptr())
            } else {
                state::ref_R_FindShaderByName(c.as_ptr())
            };
            f[s as usize] = (*sh).index;
        });
        assert_eq!(f[0], f[1], "R_FindShaderByName {n}");
    }
    // a name of MAX_QPATH or more
    let too_long = "z".repeat(64);
    r.register_shader(&too_long);
    r.register_shader_nomip(&too_long);
    let c = cstr(&too_long);
    let mut f = [0; 2];
    r.each("R_FindShaderByName too long", |s| unsafe {
        let sh = if s == SIDE_RUST {
            state::R_FindShaderByName(c.as_ptr())
        } else {
            state::ref_R_FindShaderByName(c.as_ptr())
        };
        f[s as usize] = (*sh).index;
    });
    assert_eq!(f[0], f[1]);
    state::compare_state("names");
    r.cmd("shaderlist");

    // shaders from images
    for (n, img, lm, mip) in [
        ("fromimage/a", "textures/base_wall/c_met5_2", LIGHTMAP_NONE, true),
        ("fromimage/a", "textures/base_wall/c_met5_2", LIGHTMAP_NONE, true),
        ("fromimage/b", "gfx/2d/bigchars", LIGHTMAP_2D, false),
        ("fromimage/c", "gfx/2d/bigchars", LIGHTMAP_BY_VERTEX, true),
        ("fromimage/d", "gfx/2d/bigchars", LIGHTMAP_WHITEIMAGE, true),
        ("no/such/shader", "gfx/2d/bigchars", LIGHTMAP_2D, true),
        ("White", "gfx/2d/bigchars", LIGHTMAP_2D, true),
    ] {
        let (cn, ci) = (cstr(n), cstr(img));
        let mut h = [0; 2];
        r.each(&format!("RE_RegisterShaderFromImage {n} {img} {lm}"), |s| unsafe {
            h[s as usize] = if s == SIDE_RUST {
                let im = state::R_FindImageFile(ci.as_ptr(), mip as qboolean, mip as qboolean, GL_REPEAT as c_int);
                state::RE_RegisterShaderFromImage(cn.as_ptr(), lm, im, mip as qboolean)
            } else {
                let im = state::ref_R_FindImageFile(ci.as_ptr(), mip as qboolean, mip as qboolean, GL_REPEAT as c_int);
                state::ref_RE_RegisterShaderFromImage(cn.as_ptr(), lm, im as *mut _, mip as qboolean)
            };
        });
        assert_eq!(h[0], h[1], "RE_RegisterShaderFromImage {n}");
    }
    state::compare_state("from image");
    r.shutdown(true);
}

fn remap(r: &Renderers, a: Option<&str>, b: Option<&str>, t: Option<&str>) {
    let ca = a.map(cstr);
    let cb = b.map(cstr);
    let ct = t.map(cstr);
    let p = |c: &Option<std::ffi::CString>| c.as_ref().map_or(std::ptr::null(), |c| c.as_ptr());
    r.each(&format!("R_RemapShader {a:?} {b:?} {t:?}"), |s| unsafe {
        if s == SIDE_RUST {
            state::R_RemapShader(p(&ca), p(&cb), p(&ct));
        } else {
            state::ref_R_RemapShader(p(&ca), p(&cb), p(&ct));
        }
    });
}

/// R_RemapShader (RE_RemapShader, from the cgame's CS_SHADERSTATE): to
/// shaders loaded and not, missing ones, itself, too-long names, with
/// and without a time offset; then a frame drawing remapped shaders.
#[test]
fn remap_shader() {
    let _g = lock();
    let Some(r) = start(&[], false) else { return };
    load_q3dm1(&r);
    let long = "w".repeat(64);
    let cases: &[(&str, &str, Option<&str>)] = &[
        ("textures/base_wall/c_met5_2", "textures/base_wall/basewall01bit", Some("1.5")),
        ("textures/base_wall/c_met5_2", "textures/base_wall/basewall01bit", None),
        ("textures/gothic_floor/xstepborder5", "textures/sfx/flame1", Some("-3")),
        ("textures/sfx/flame1", "textures/sfx/flame1", Some("0")),
        ("textures/base_wall/c_met5_2", "textures/base_wall/c_met5_2", None),
        ("no/such/shader", "textures/sfx/flame1", Some("2")),
        ("textures/sfx/flame1", "no/such/shader", Some("2")),
        ("textures/skies/xtoxicsky_dm9", "textures/skies/blacksky", Some("abc")),
        ("white", "console", Some("1e3")),
        ("console.tga", "white.jpg", None),
        (long.as_str(), "white", None),
        ("white", long.as_str(), None),
    ];
    for &(a, b, t) in cases {
        remap(&r, Some(a), Some(b), t);
        state::compare_state(&format!("remap {a} {b} {t:?}"));
    }
    r.cmd("shaderlist");
    let white = r.register_shader("white");
    let console = r.register_shader("console");
    r.frame("remapped 2d", |re| unsafe {
        re.DrawStretchPic.unwrap()(0.0, 0.0, 64.0, 64.0, 0.0, 0.0, 1.0, 1.0, white);
        re.DrawStretchPic.unwrap()(64.0, 0.0, 64.0, 64.0, 0.0, 0.0, 1.0, 1.0, console);
    });
    r.shutdown(true);
}

/// The missionpack's scripts (over baseq3's) and its own images, on one
/// of its maps.
#[test]
fn missionpack_shaders() {
    let _g = lock();
    let Some(mp) = state::missionpack() else {
        eprintln!("no missionpack paks; skipped");
        return;
    };
    let Some(r) = start(&[], true) else { return };
    let map = "maps/mpteam1.bsp";
    let load = |r: &Renderers| assert!(!r.load_world(map), "LoadWorld {map}");
    load(&r);
    let names = state::script_shader_names(true);
    let mut images: Vec<String> = mp
        .names(|n| n.ends_with(".tga") || n.ends_with(".jpg"))
        .into_iter()
        .map(|n| n[..n.len() - 4].to_string())
        .collect();
    images.dedup();
    for lm in [LIGHTMAP_NONE, LIGHTMAP_2D, 0] {
        register_all(&r, &names, lm, true, &format!("missionpack {lm}"), &load);
        register_all(&r, &images, lm, lm != LIGHTMAP_2D, &format!("missionpack images {lm}"), &load);
        r.shutdown(false);
        r.begin_registration();
        load(&r);
    }
    r.shutdown(true);
    eprintln!("missionpack: {} shaders, {} images, {} log lines equal", names.len(), images.len(), r.lines.get());
}
