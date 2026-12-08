//! The rest of the front end that the map runs don't reach: the SMP front
//! end (a render "thread" that runs a frame late), r_speeds 1-6 and
//! r_showSmp, r_debuglight, brush models (with dlights on them), lighting
//! origins, degenerate entity axes, cvar range warnings, too few stencil
//! bits for r_measureOverdraw, GL errors (GL_CheckErrors and RE_BeginFrame),
//! screenshots with gamma correction and with every name taken, and
//! R_GetModeInfo.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
mod common;

use common::*;
use std::ffi::{c_float, c_int};

extern "C" {
    static mut renderThreadActive: c_int;
    fn R_GetModeInfo(width: *mut c_int, height: *mut c_int, aspect: *mut c_float, mode: c_int) -> qboolean;
    fn ref_R_GetModeInfo(width: *mut c_int, height: *mut c_int, aspect: *mut c_float, mode: c_int) -> c_int;
}

fn model(h: qhandle_t, origin: [f32; 3], yaw: f32) -> refEntity_t {
    let mut e = entity(RT_MODEL, origin);
    e.hModel = h;
    e.axis = angles_to_axis([0.0, yaw, 0.0]);
    e
}

/// SMP, r_speeds, r_showSmp, r_debuglight, brush models and dlights,
/// lighting origins, cvar range warnings, overdraw without stencil.
#[test]
fn smp_speeds_brush_models() {
    let _g = lock();
    unsafe { oracle::test_smp = 1 };
    let cvars = [
        ("r_smp", "1"),
        ("r_showSmp", "1"),
        ("r_debuglight", "1"),
        ("r_measureOverdraw", "1"),
        ("r_dynamiclight", "1"),
        ("r_picmip", "1.5"),
        ("r_znear", "0"),
        ("r_displayRefresh", "300"),
    ];
    let Some(r) = Renderers::init(&cvars, |g| g.stencilBits = 0) else {
        unsafe { oracle::test_smp = 0 };
        return;
    };
    let map = "maps/q3dm7.bsp";
    r.load_world(map);
    let upper = r.register_model("models/players/sarge/upper.md3");
    let gun = r.register_model("models/weapons2/rocketl/rocketl.md3");
    // the brush models, as the cgame registers them
    let mut bmodels = Vec::new();
    for i in 1..40 {
        let h = r.register_model(&format!("*{i}"));
        if h == 0 {
            break;
        }
        let b = r.both_ret(&format!("ModelBounds *{i}"), |re| unsafe {
            let (mut mins, mut maxs) = ([0f32; 3], [0f32; 3]);
            re.ModelBounds.unwrap()(h, mins.as_mut_ptr(), maxs.as_mut_ptr());
            [mins, maxs].concat().iter().map(|f| f.to_bits()).collect::<Vec<_>>()
        });
        let b: Vec<f32> = b.into_iter().map(f32::from_bits).collect();
        bmodels.push((h, [(b[0] + b[3]) / 2.0, (b[1] + b[4]) / 2.0, (b[2] + b[5]) / 2.0]));
    }
    eprintln!("{map}: {} brush models", bmodels.len());
    r.both("EndRegistration", |re, _| unsafe { re.EndRegistration.unwrap()() });
    let o = oracle::pak::entity_origins(map, "info_player_deathmatch");
    for (i, speeds) in (0..=6).chain([1, 0]).enumerate() {
        cvar_set("r_speeds", &speeds.to_string());
        if i == 3 {
            // the "thread" still busy: R_IssueRenderCommands counts a block on it
            unsafe {
                renderThreadActive = 1;
                oracle::ref_renderThreadActive = 1;
            }
        }
        let (org, yaw) = o[i % o.len()];
        let eye = [org[0], org[1], org[2] + 26.0];
        r.frame(&format!("r_speeds {speeds} view {i}"), |re| unsafe {
            let fd = refdef(eye, [10.0, yaw, 0.0], 1000 + 100 * i as c_int);
            re.ClearScene.unwrap()();
            for (n, &(h, c)) in bmodels.iter().enumerate() {
                // in place, and some moved and turned (a door, a plat)
                let mut e = model(h, [0.0; 3], 0.0);
                if n % 3 == 1 {
                    e.origin = [0.0, 0.0, 8.0 * i as f32];
                    e.axis = angles_to_axis([0.0, 5.0 * i as f32, 0.0]);
                }
                re.AddRefEntityToScene.unwrap()(&e);
                if n % 2 == 0 {
                    re.AddLightToScene.unwrap()(c.as_ptr(), 150.0 + 20.0 * n as f32, 1.0, 0.8, 0.6);
                }
            }
            let ax = angles_to_axis([0.0, yaw, 0.0]);
            let ahead = |d: f32| [eye[0] + ax[0][0] * d, eye[1] + ax[0][1] * d, eye[2] - 10.0];
            // first person, lit from elsewhere
            let mut e = model(gun, ahead(20.0), yaw);
            e.renderfx = RF_FIRST_PERSON | RF_LIGHTING_ORIGIN | RF_MINLIGHT;
            e.lightingOrigin = ahead(-50.0);
            re.AddRefEntityToScene.unwrap()(&e);
            // lit from its origin, first person without a lighting origin
            let mut e = model(upper, ahead(80.0), yaw + 180.0);
            e.renderfx = RF_FIRST_PERSON;
            re.AddRefEntityToScene.unwrap()(&e);
            // degenerate axes: a zero forward axis with nonNormalizedAxes,
            // and a scaled one
            let mut e = model(upper, ahead(120.0), yaw);
            e.nonNormalizedAxes = qtrue;
            e.axis[0] = [0.0; 3];
            re.AddRefEntityToScene.unwrap()(&e);
            let mut e = model(upper, ahead(160.0), yaw);
            e.nonNormalizedAxes = qtrue;
            for a in e.axis.iter_mut() {
                for v in a.iter_mut() {
                    *v *= 1.5;
                }
            }
            re.AddRefEntityToScene.unwrap()(&e);
            re.AddLightToScene.unwrap()(ahead(100.0).as_ptr(), 300.0, 0.2, 1.0, 0.2);
            re.RenderScene.unwrap()(&fd);
        });
    }
    unsafe {
        renderThreadActive = 0;
        oracle::ref_renderThreadActive = 0;
    }
    cvar_set("r_speeds", "0");
    // registration syncs with the "thread"; then a shutdown stops it
    r.register_shader("textures/base_wall/metalfloor_wall_9b");
    r.shutdown(true);
    unsafe { oracle::test_smp = 0 };
    eprintln!("smp: {} log lines equal", r.lines.get());
}

/// GL_CheckErrors after an upload, for each error code, and RE_BeginFrame's
/// check; each an ERR_FATAL (unless r_ignoreGLErrors).
#[test]
fn gl_errors() {
    let _g = lock();
    let Some(r) = Renderers::init(&[("r_ignoreGLErrors", "0")], |_| {}) else { return };
    let codes = [0x500, 0x501, 0x502, 0x503, 0x504, 0x505, 0x1234];
    for (i, code) in codes.iter().enumerate() {
        let name = cstr(&format!("gfx/2d/crosshair{}", (b'a' + i as u8) as char));
        let err = r.both(&format!("GL error {code:#x}"), |re, _| unsafe {
            oracle::test_gl_error = *code;
            re.RegisterShaderNoMip.unwrap()(name.as_ptr());
        });
        assert!(err, "GL error {code:#x}: no ERR_FATAL");
    }
    let err = r.both("GL error at BeginFrame", |re, _| unsafe {
        oracle::test_gl_error = 0x502;
        re.BeginFrame.unwrap()(STEREO_CENTER);
    });
    assert!(err, "BeginFrame: no ERR_FATAL");
    // ignored
    cvar_set("r_ignoreGLErrors", "1");
    let name = cstr("gfx/2d/crosshairi");
    let err = r.both("GL error ignored", |re, _| unsafe {
        oracle::test_gl_error = 0x500;
        re.RegisterShaderNoMip.unwrap()(name.as_ptr());
    });
    assert!(!err);
    unsafe { oracle::test_gl_error = 0 };
    r.frame("after the errors", |_| {});
    r.shutdown(true);
    eprintln!("gl errors: {} log lines equal", r.lines.get());
}

/// Screenshots with hardware gamma and overbright bits (gamma-corrected),
/// with every shotNNNN name taken, and a levelshot.
#[test]
fn screenshots_gamma() {
    let _g = lock();
    let Some(r) = Renderers::init(&[("r_overBrightBits", "1"), ("r_gamma", "1.3")], |g| {
        g.fullscreen = 1;
        g.colorBits = 32;
        g.deviceSupportsGamma = 1;
    }) else {
        return;
    };
    r.load_world("maps/q3dm1.bsp");
    let o = oracle::pak::entity_origins("maps/q3dm1.bsp", "info_player_deathmatch");
    let (org, yaw) = o[0];
    r.frame("view", |re| unsafe {
        let fd = refdef([org[0], org[1], org[2] + 26.0], [0.0, yaw, 0.0], 1000);
        re.ClearScene.unwrap()();
        re.RenderScene.unwrap()(&fd);
    });
    for c in ["screenshot", "screenshot levelshot", "screenshotJPEG", "screenshotJPEG levelshot", "screenshot named", "screenshotJPEG named"] {
        r.cmd(c);
        r.frame(&format!("after {c}"), |_| {});
    }
    unsafe { oracle::test_file_exists = 1 };
    for c in ["screenshot", "screenshotJPEG", "screenshot silent"] {
        r.cmd(c);
        r.frame(&format!("after {c}, every name taken"), |_| {});
    }
    unsafe { oracle::test_file_exists = 0 };
    r.shutdown(true);
    eprintln!("screenshots: {} log lines equal", r.lines.get());
}

/// R_GetModeInfo for every mode, the custom one and out of range ones.
#[test]
fn mode_info() {
    let _g = lock();
    let Some(r) = Renderers::init(&[("r_customwidth", "1000"), ("r_customheight", "700"), ("r_customaspect", "1.25")], |_| {}) else {
        return;
    };
    for mode in -3..16 {
        let get = |f: &dyn Fn(*mut c_int, *mut c_int, *mut c_float) -> c_int| {
            let (mut w, mut h, mut a) = (-7, -7, -7.0f32);
            let ok = f(&mut w, &mut h, &mut a);
            (ok, w, h, a.to_bits())
        };
        let rust = get(&|w, h, a| unsafe { R_GetModeInfo(w, h, a, mode) as c_int });
        let c = get(&|w, h, a| unsafe { ref_R_GetModeInfo(w, h, a, mode) });
        assert_eq!(rust, c, "R_GetModeInfo mode {mode}");
    }
    r.shutdown(true);
}

fn quad(c: [f32; 3], s: f32) -> [polyVert_t; 4] {
    let mut v: [polyVert_t; 4] = unsafe { std::mem::zeroed() };
    for (i, (dx, dy)) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().enumerate() {
        v[i].xyz = [c[0], c[1] + dx * s, c[2] + dy * s];
        v[i].st = [(dx + 1.0) / 2.0, (dy + 1.0) / 2.0];
        v[i].modulate = [200, 100, 50, 255];
    }
    v
}

/// The scene's guards and limits: polys with no shader, past r_maxpolys
/// and r_maxpolyverts, with no world loaded, on a Rage Pro; too many
/// entities, a bad reType, too many dlights, dlights of no intensity;
/// RenderScene with no world, with r_norefresh, an areamask change; and
/// every call after the renderer has shut down.
#[test]
fn scene_limits() {
    let _g = lock();
    let Some(r) = Renderers::init(&[("r_maxpolys", "6"), ("r_maxpolyverts", "20")], |g| g.hardwareType = GLHW_RAGEPRO as c_int) else {
        return;
    };
    let sh = r.register_shader("sprites/plasma1");
    let polys = |re: &refexport_t| unsafe {
        re.AddPolyToScene.unwrap()(0, 4, quad([100.0, 0.0, 0.0], 8.0).as_ptr(), 1);
        let mut many = Vec::new();
        for i in 0..3 {
            many.extend_from_slice(&quad([100.0, 10.0 * i as f32, 0.0], 4.0));
        }
        re.AddPolyToScene.unwrap()(sh, 4, many.as_ptr(), 3);
        // past the limits
        re.AddPolyToScene.unwrap()(sh, 4, many.as_ptr(), 3);
    };
    // no world loaded: polys and entities in a RDF_NOWORLDMODEL view
    r.frame("no world", |re| unsafe {
        let mut fd = refdef([0.0; 3], [0.0; 3], 1000);
        fd.rdflags = RDF_NOWORLDMODEL as c_int;
        re.ClearScene.unwrap()();
        polys(re);
        re.RenderScene.unwrap()(&fd);
    });
    let err = r.both("RenderScene with no world", |re, _| unsafe {
        let fd = refdef([0.0; 3], [0.0; 3], 1000);
        re.ClearScene.unwrap()();
        re.RenderScene.unwrap()(&fd);
    });
    assert!(err, "RenderScene with no world: no ERR_DROP");
    let map = "maps/q3dm1.bsp";
    r.load_world(map);
    let model = r.register_model("models/powerups/health/large_cross.md3");
    let o = oracle::pak::entity_origins(map, "info_player_deathmatch");
    let (org, yaw) = o[0];
    let eye = [org[0], org[1], org[2] + 26.0];
    let err = r.both("bad reType", |re, _| unsafe {
        re.ClearScene.unwrap()();
        let mut e = entity(RT_MODEL, eye);
        e.reType = RT_MAX_REF_ENTITY_TYPE + 3;
        re.AddRefEntityToScene.unwrap()(&e);
    });
    assert!(err, "bad reType: no ERR_DROP");
    for (i, norefresh) in ["0", "1", "0"].iter().enumerate() {
        cvar_set("r_norefresh", norefresh);
        r.frame(&format!("limits {i} r_norefresh {norefresh}"), |re| unsafe {
            let mut fd = refdef(eye, [0.0, yaw, 0.0], 1000 + 100 * i as c_int);
            // a door opens
            if i == 2 {
                fd.areamask[3] = 0xff;
            }
            re.ClearScene.unwrap()();
            polys(re);
            let ax = angles_to_axis([0.0, yaw, 0.0]);
            for n in 0..1100 {
                let d = 40.0 + (n % 50) as f32 * 8.0;
                let s = (n / 50) as f32 * 10.0 - 100.0;
                let mut e = entity(RT_MODEL, [eye[0] + ax[0][0] * d + ax[1][0] * s, eye[1] + ax[0][1] * d + ax[1][1] * s, eye[2] - 10.0]);
                e.hModel = model;
                re.AddRefEntityToScene.unwrap()(&e);
            }
            for n in 0..40 {
                let p = [eye[0] + ax[0][0] * 30.0 * n as f32, eye[1] + ax[0][1] * 30.0 * n as f32, eye[2]];
                re.AddLightToScene.unwrap()(p.as_ptr(), if n % 5 == 0 { 0.0 } else { 100.0 }, 1.0, 1.0, 1.0);
            }
            re.RenderScene.unwrap()(&fd);
        });
    }
    cvar_set("r_norefresh", "0");
    r.shutdown(true);
    // after the shutdown: all ignored
    r.both("after shutdown", |re, _| unsafe {
        let fd = refdef(eye, [0.0, yaw, 0.0], 2000);
        re.ClearScene.unwrap()();
        re.AddPolyToScene.unwrap()(sh, 4, quad(eye, 4.0).as_ptr(), 1);
        re.AddRefEntityToScene.unwrap()(&entity(RT_SPRITE, eye));
        re.AddLightToScene.unwrap()(eye.as_ptr(), 100.0, 1.0, 1.0, 1.0);
        re.RenderScene.unwrap()(&fd);
    });
    eprintln!("scene limits: {} log lines equal", r.lines.get());
}

/// Stereo frames (and the wrong frame for the mode), r_drawBuffer, the
/// command buffer filled up, r_debugSurface, r_nocurves, r_drawworld 0,
/// third-person and bad-model entities, and the frame calls after a
/// shutdown.
#[test]
fn frames_stereo_and_full() {
    let _g = lock();
    let map = "maps/q3dm1.bsp";
    let o = oracle::pak::entity_origins(map, "info_player_deathmatch");
    let (org, yaw) = o[2];
    let eye = [org[0], org[1], org[2] + 26.0];
    let ax = angles_to_axis([0.0, yaw, 0.0]);
    let ahead = |d: f32| [eye[0] + ax[0][0] * d, eye[1] + ax[0][1] * d, eye[2] - 10.0];
    let Some(r) = Renderers::init(&[], |g| g.stereo = 1) else { return };
    r.load_world(map);
    let m = r.register_model("models/powerups/health/large_cross.md3");
    let view = |re: &refexport_t, t: c_int| unsafe {
        let fd = refdef(eye, [0.0, yaw, 0.0], t);
        re.ClearScene.unwrap()();
        let mut e = entity(RT_MODEL, ahead(80.0));
        e.hModel = m;
        re.AddRefEntityToScene.unwrap()(&e);
        // not drawn outside a portal view
        e.renderfx = RF_THIRD_PERSON;
        e.origin = ahead(120.0);
        re.AddRefEntityToScene.unwrap()(&e);
        // no such model: drawn with the default shader
        e.renderfx = 0;
        e.hModel = 0;
        e.origin = ahead(160.0);
        re.AddRefEntityToScene.unwrap()(&e);
        re.RenderScene.unwrap()(&fd);
    };
    for (i, st) in [STEREO_LEFT, STEREO_RIGHT].iter().enumerate() {
        r.both(&format!("stereo frame {i}"), |re, _| unsafe {
            re.BeginFrame.unwrap()(*st);
            view(re, 1000 + 50 * i as c_int);
            let (mut fe, mut be) = (0, 0);
            re.EndFrame.unwrap()(&mut fe, &mut be);
        });
    }
    let err = r.both("stereo, center frame", |re, _| unsafe { re.BeginFrame.unwrap()(STEREO_CENTER) });
    assert!(err, "stereo, center frame: no ERR_FATAL");
    r.shutdown(true);

    let Some(r) = Renderers::init(&[("r_drawBuffer", "GL_FRONT"), ("r_debugSurface", "1")], |_| {}) else { return };
    r.load_world(map);
    let m2 = r.register_model("models/powerups/health/large_cross.md3");
    assert_eq!(m, m2);
    let err = r.both("mono, left frame", |re, _| unsafe { re.BeginFrame.unwrap()(STEREO_LEFT) });
    assert!(err, "mono, left frame: no ERR_FATAL");
    r.frame("r_drawBuffer GL_FRONT, r_debugSurface 1", |re| view(re, 2000));
    cvar_set("r_debugSurface", "0");
    cvar_set("r_nocurves", "1");
    r.frame("r_nocurves 1", |re| view(re, 2100));
    cvar_set("r_nocurves", "0");
    cvar_set("r_drawworld", "0");
    r.frame("r_drawworld 0", |re| view(re, 2200));
    cvar_set("r_drawworld", "1");
    // the command buffer runs out: the rest of the frame's commands
    // (and EndFrame's swap) are dropped
    let white = r.register_shader_nomip("white");
    r.frame("command buffer full", |re| unsafe {
        view(re, 2300);
        for i in 0..8000 {
            let c = [1.0, (i % 7) as f32 / 7.0, 0.5, 1.0];
            re.SetColor.unwrap()(c.as_ptr());
            re.DrawStretchPic.unwrap()((i % 600) as f32, (i % 400) as f32, 8.0, 8.0, 0.0, 0.0, 1.0, 1.0, white);
        }
        view(re, 2300);
    });
    r.frame("after the full frame", |re| view(re, 2400));
    r.shutdown(true);
    r.both("frame calls after shutdown", |re, _| unsafe {
        re.BeginFrame.unwrap()(STEREO_CENTER);
        re.SetColor.unwrap()(std::ptr::null());
        re.DrawStretchPic.unwrap()(0.0, 0.0, 8.0, 8.0, 0.0, 0.0, 1.0, 1.0, white);
        let (mut fe, mut be) = (0, 0);
        re.EndFrame.unwrap()(&mut fe, &mut be);
    });
    eprintln!("frames: {} log lines equal", r.lines.get());
}
