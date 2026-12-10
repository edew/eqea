//! tr_flares.c: nothing in the game adds flares any more (tr_surface's
//! RB_SurfaceFlare is empty and RB_RenderFlares' call of
//! RB_AddDlightFlares is commented out), so this drives the back end's
//! flare functions directly after a rendered view, on both sides: flares
//! added at points in and out of view (with and without a normal, in fog
//! and not), dlight flares, then RB_RenderFlares over several frames
//! (depth test through the recording glReadPixels, set to read the far
//! plane, the near plane or a spread of depths; fading in and out,
//! drawing, removal).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
mod common;

use common::*;
use std::ffi::{c_int, c_void};

extern "C" {
    fn ref_RB_AddFlare(surface: *mut c_void, fogNum: c_int, point: *mut f32, color: *mut f32, normal: *mut f32);
    fn ref_RB_AddDlightFlares();
    fn ref_RB_RenderFlares();
}

// the port's, taking the renderer as an entry point does
unsafe extern "C" fn rust_add(surface: *mut c_void, fog_num: c_int, point: *mut f32, color: *mut f32, normal: *mut f32) {
    q3renderer::tr_flares::RB_AddFlare(q3renderer::tr_main::R.get(), surface, fog_num, point, color, normal)
}
unsafe extern "C" fn rust_dlight() {
    q3renderer::tr_flares::RB_AddDlightFlares(q3renderer::tr_main::R.get())
}
unsafe extern "C" fn rust_render() {
    q3renderer::tr_flares::RB_RenderFlares(q3renderer::tr_main::R.get())
}

#[test]
fn flares() {
    let _g = lock();
    let Some(r) = Renderers::init(&[("r_flares", "1"), ("r_flareSize", "40"), ("r_flareFade", "7")], |_| {}) else { return };
    let map = "maps/q3dm7.bsp";
    r.load_world(map);
    let o = oracle::pak::entity_origins(map, "info_player_deathmatch");
    let (org, yaw) = o[0];
    let org = [org[0], org[1], org[2] + 26.0];
    let ax = angles_to_axis([0.0, yaw, 0.0]);
    let at = |d: f32, s: f32, u: f32| [org[0] + ax[0][0] * d + ax[1][0] * s, org[1] + ax[0][1] * d + ax[1][1] * s, org[2] + u];
    // stable addresses for the flares' surface keys (compared by value)
    let keys: Vec<u8> = vec![0; 16];
    // what glReadPixels reads each round (negative: its spread of depths)
    let depths = [1.0f32, 1.0, 1.0, 0.0, 0.0, 1.0, -1.0, 1.0];
    for (round, &depth) in depths.iter().enumerate() {
        let round = round as c_int;
        unsafe { oracle::test_read_depth = depth };
        r.frame(&format!("view {round}"), |re| unsafe {
            let fd = refdef(org, [0.0, yaw, 0.0], 1000 + 60 * round);
            re.ClearScene.unwrap()();
            for i in 0..3 {
                let p = at(100.0 + 50.0 * i as f32, 20.0 * i as f32 - 20.0, 0.0);
                re.AddLightToScene.unwrap()(p.as_ptr(), 200.0, 1.0, 0.5, 0.25);
            }
            re.RenderScene.unwrap()(&fd);
        });
        r.each(&format!("flares {round}"), |side| unsafe {
            let (add, dl, render): (unsafe extern "C" fn(*mut c_void, c_int, *mut f32, *mut f32, *mut f32), unsafe extern "C" fn(), unsafe extern "C" fn()) =
                if side == SIDE_RUST {
                    (rust_add, rust_dlight, rust_render)
                } else {
                    (ref_RB_AddFlare, ref_RB_AddDlightFlares, ref_RB_RenderFlares)
                };
            // fewer flares each round, so some time out
            for i in 0..(9 - round) as usize {
                let mut p = at(60.0 + 40.0 * i as f32, (i as f32 - 3.5) * 30.0, (i as f32 - 4.0) * 10.0);
                let mut c = [1.0f32, 0.25 * i as f32, 0.5];
                let mut n = [-ax[0][0], -ax[0][1], 0.0f32];
                let normal = if i % 2 == 0 { n.as_mut_ptr() } else { std::ptr::null_mut() };
                add(keys.as_ptr().add(i) as *mut c_void, (i % 3) as c_int, p.as_mut_ptr(), c.as_mut_ptr(), normal);
            }
            // behind the view: dropped
            let mut p = at(-100.0, 0.0, 0.0);
            let mut c = [1.0f32; 3];
            add(keys.as_ptr().add(15) as *mut c_void, 0, p.as_mut_ptr(), c.as_mut_ptr(), std::ptr::null_mut());
            dl();
            render();
        });
    }
    unsafe { oracle::test_read_depth = -1.0 };
    eprintln!("flares: {} log lines equal", r.lines.get());
    r.shutdown(true);
}
