//! cg_drawtools.c, function by function: the C reference module and the
//! Rust module called with the same inputs (strings with colour escapes
//! and high-bit bytes, odd floats, screen scales, styles), comparing the
//! results and every syscall (the renderer calls, floats by bits).

#![allow(dead_code, static_mut_refs, clippy::missing_safety_doc, clippy::too_many_arguments)]


#[path = "lockstep/native.rs"]
mod native;
#[path = "units/common.rs"]
mod common;
#[path = "lockstep/walk.rs"]
mod walk;

use common::*;
use native::Native;
use std::ffi::{c_char, c_int};

/// The parts of cg and cgs cg_drawtools.c reads.
#[derive(Debug, Clone)]
struct Screen {
    xscale: f32,
    yscale: f32,
    xbias: f32,
    vid_w: c_int,
    vid_h: c_int,
    refdef: [c_int; 4],
    time: c_int,
    health: c_int,
    armor: c_int,
}

fn screen() -> impl Strategy<Value = Screen> {
    (
        prop::sample::select(vec![1.0f32, 1.6, 0.5, 1.25, 2.0, 0.333]),
        prop::sample::select(vec![1.0f32, 1.6, 0.5, 1.25, 2.0, 0.777]),
        prop::sample::select(vec![0.0f32, 128.0, 13.5]),
        prop::sample::select(vec![(640, 480), (1024, 768), (1920, 1080), (800, 600)]),
        (0..200i32, 0..200i32, 0..1920i32, 0..1080i32),
        -5000..2_000_000i32,
        (-50..250i32, -10..250i32),
    )
        .prop_map(|(xscale, yscale, xbias, (vid_w, vid_h), (x, y, w, h), time, (health, armor))| Screen {
            xscale,
            yscale,
            xbias,
            vid_w,
            vid_h,
            refdef: [x, y, w, h],
            time,
            health,
            armor,
        })
}

/// A snapshot per module for cg.snap
static mut SNAPS: [Option<Box<[u8; 1 << 16]>>; 4] = [None, None, None, None];

macro_rules! set_screen {
    ($m:ident, $n:expr, $s:expr, $slot:expr) => {{
        let cgs = sym::<walk::$m::cgs_t>($n, "cgs");
        let cg = sym::<walk::$m::cg_t>($n, "cg");
        (*cgs).screenXScale = $s.xscale;
        (*cgs).screenYScale = $s.yscale;
        (*cgs).screenXBias = $s.xbias;
        (*cgs).glconfig.vidWidth = $s.vid_w;
        (*cgs).glconfig.vidHeight = $s.vid_h;
        (*cg).refdef.x = $s.refdef[0];
        (*cg).refdef.y = $s.refdef[1];
        (*cg).refdef.width = $s.refdef[2];
        (*cg).refdef.height = $s.refdef[3];
        (*cg).time = $s.time;
        // the media handles: distinct numbers
        let media = &mut (*cgs).media as *mut _ as *mut c_int;
        for i in 0..std::mem::size_of_val(&(*cgs).media) / 4 {
            *media.add(i) = 1000 + i as c_int;
        }
        let snap = SNAPS[$slot].get_or_insert_with(|| Box::new([0; 1 << 16]));
        assert!(std::mem::size_of::<walk::$m::snapshot_t>() <= snap.len());
        let sp = snap.as_mut_ptr() as *mut walk::$m::snapshot_t;
        (*sp).ps.stats[0] = $s.health;
        // STAT_ARMOR: 3 in baseq3, 4 in missionpack
        (*sp).ps.stats[if stringify!($m) == "mp" { 4 } else { 3 }] = $s.armor;
        (*cg).snap = sp;
    }};
}

unsafe fn set_screen(p: &Pair, s: &Screen) {
    for (k, n) in p.both().into_iter().enumerate() {
        if p.mp {
            set_screen!(mp, n, s, 2 + k);
        } else {
            set_screen!(base, n, s, k);
        }
    }
}

type F4 = [f32; 4];

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|f| f.to_bits()).collect()
}

proptest! {
    #![proptest_config(config(400))]

    #[test]
    fn strings(s in text(), sc in screen(), x in -100..700i32, y in -100..500i32,
               color in prop::array::uniform4(0.0f32..1.0), force in 0..2i32, shadow in 0..2i32,
               cw in 0..40i32, ch in 0..40i32, max in -2..40i32, style in 0..0x8000i32) {
        let _g = serial();
        let st = leak(&s);
        for p in games() {
            unsafe {
                set_screen(p, &sc);
                let mut col = color;
                let c = col.as_mut_ptr();
                let (a, b) = on_both(p, |n: &Native| {
                    let ext: unsafe extern "C" fn(c_int, c_int, *const c_char, *const f32, c_int, c_int, c_int, c_int, c_int) = func(n, "CG_DrawStringExt");
                    ext(x, y, st, c, force, shadow, cw, ch, max);
                    let f: unsafe extern "C" fn(c_int, c_int, *const c_char, f32) = func(n, "CG_DrawBigString");
                    f(x, y, st, color[3]);
                    let f: unsafe extern "C" fn(c_int, c_int, *const c_char, f32) = func(n, "CG_DrawSmallString");
                    f(x, y, st, color[1]);
                    let f: unsafe extern "C" fn(c_int, c_int, *const c_char, *mut f32) = func(n, "CG_DrawBigStringColor");
                    f(x, y, st, c);
                    let f: unsafe extern "C" fn(c_int, c_int, *const c_char, *mut f32) = func(n, "CG_DrawSmallStringColor");
                    f(x, y, st, c);
                    let f: unsafe extern "C" fn(c_int, c_int, *const c_char, c_int, *mut f32) = func(n, "UI_DrawProportionalString");
                    f(x, y, st, style, c);
                    let f: unsafe extern "C" fn(c_int, c_int, *const c_char, c_int, *mut f32) = func(n, "UI_DrawBannerString");
                    f(x, y, st, style, c);
                    let l: unsafe extern "C" fn(*const c_char) -> c_int = func(n, "CG_DrawStrlen");
                    let w: unsafe extern "C" fn(*const c_char) -> c_int = func(n, "UI_ProportionalStringWidth");
                    let z: unsafe extern "C" fn(c_int) -> f32 = func(n, "UI_ProportionalSizeScale");
                    (l(st), w(st), z(style).to_bits())
                });
                prop_assert_eq!(a, b);
            }
        }
    }

    #[test]
    fn chars_and_rects(sc in screen(), x in float(), y in float(), w in float(), h in float(), size in float(),
                       ix in -100..700i32, iy in -100..500i32, ch in -300..300i32,
                       color in prop::array::uniform4(0.0f32..1.0), shader in 0..2000i32) {
        let _g = serial();
        for p in games() {
            unsafe {
                set_screen(p, &sc);
                let col = color;
                on_both(p, |n: &Native| {
                    let f: unsafe extern "C" fn(c_int, c_int, c_int, c_int, c_int) = func(n, "CG_DrawChar");
                    f(ix, iy, ix / 7, iy / 9, ch);
                    let f: unsafe extern "C" fn(f32, f32, f32, f32, *const f32) = func(n, "CG_FillRect");
                    f(x, y, w, h, col.as_ptr());
                    let f: unsafe extern "C" fn(f32, f32, f32, f32, f32, *const f32) = func(n, "CG_DrawRect");
                    f(x, y, w, h, size, col.as_ptr());
                    let f: unsafe extern "C" fn(f32, f32, f32, f32, f32) = func(n, "CG_DrawSides");
                    f(x, y, w, h, size);
                    let f: unsafe extern "C" fn(f32, f32, f32, f32, f32) = func(n, "CG_DrawTopBottom");
                    f(x, y, w, h, size);
                    let f: unsafe extern "C" fn(f32, f32, f32, f32, c_int) = func(n, "CG_DrawPic");
                    f(x, y, w, h, shader);
                    let f: unsafe extern "C" fn() = func(n, "CG_TileClear");
                    f();
                    let (mut a, mut b, mut c, mut d) = (x, y, w, h);
                    let f: unsafe extern "C" fn(*mut f32, *mut f32, *mut f32, *mut f32) = func(n, "CG_AdjustFrom640");
                    f(&mut a, &mut b, &mut c, &mut d);
                    (a.to_bits(), b.to_bits(), c.to_bits(), d.to_bits())
                });
            }
        }
    }

    #[test]
    fn colors(sc in screen(), start in -10..2_000_000i32, total in -10..10000i32, team in -2..6i32,
              health in -100..400i32, armor in -100..400i32) {
        let _g = serial();
        for p in games() {
            unsafe {
                set_screen(p, &sc);
                let (a, b) = on_both(p, |n: &Native| {
                    let f: unsafe extern "C" fn(c_int, c_int) -> *mut f32 = func(n, "CG_FadeColor");
                    let fade = f(start, total);
                    let fade = (!fade.is_null()).then(|| bits(&*(fade as *const F4)));
                    let f: unsafe extern "C" fn(c_int) -> *mut f32 = func(n, "CG_TeamColor");
                    let team = bits(&*(f(team) as *const F4));
                    let mut hc: F4 = [9.0; 4];
                    let f: unsafe extern "C" fn(c_int, c_int, *mut f32) = func(n, "CG_GetColorForHealth");
                    f(health, armor, hc.as_mut_ptr());
                    let mut hc2: F4 = [9.0; 4];
                    let f: unsafe extern "C" fn(*mut f32) = func(n, "CG_ColorForHealth");
                    f(hc2.as_mut_ptr());
                    (fade, team, bits(&hc), bits(&hc2))
                });
                prop_assert_eq!(a, b);
            }
        }
    }
}
