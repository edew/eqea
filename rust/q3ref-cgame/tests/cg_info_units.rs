//! cg_info.c, function by function: the loading screen (CG_DrawInformation)
//! and the loading icons (CG_LoadingItem, CG_LoadingClient) of the C
//! reference module and the Rust module, with the same generated
//! configstrings (server and system info, MOTD, map message, players),
//! game types, cvars and missing shaders; compares every syscall and the
//! loading icon state.

#![allow(dead_code, static_mut_refs, clippy::missing_safety_doc)]

#[path = "lockstep/native.rs"]
mod native;
#[path = "units/common.rs"]
mod common;
#[path = "lockstep/walk.rs"]
mod walk;

use common::*;
use native::Native;
use std::ffi::c_int;

#[derive(Debug, Clone)]
struct Setup {
    cs: Vec<(usize, Vec<u8>)>,
    gametype: c_int,
    info_text: Vec<u8>,
    sv_running: bool,
    missing: Vec<&'static str>,
    /// CG_LoadingItem / CG_LoadingClient calls before drawing:
    /// (true, item) or (false, client)
    loads: Vec<(bool, c_int)>,
}

fn word() -> impl Strategy<Value = String> {
    prop_oneof![
        prop::sample::select(vec!["q3dm6", "My ^1Server", "", "x", "Some long message of the day for this server", "^7^"])
            .prop_map(|s| s.to_string()),
        "[ -~&&[^\\\\\"]]{0,30}",
    ]
}

fn setup() -> impl Strategy<Value = Setup> {
    let num = || prop_oneof![Just(0i32), 1..60i32, Just(-3)];
    let flag = || prop::sample::select(vec!["0", "1", "", "10", "x"]);
    let model = prop::sample::select(vec!["sarge", "visor/blue", "keel/default", "nobody/none", "", "doom/", "/x", "james"]);
    let player = (word(), model).prop_map(|(n, m)| format!("n\\{n}\\t\\1\\model\\{m}\\hmodel\\{m}").into_bytes());
    (
        (word(), word(), num(), num(), num()),
        (flag(), flag()),
        (word(), word()),
        prop::collection::vec((0..64usize, player), 0..6),
        0..10i32,
        text(),
        any::<bool>(),
        prop::sample::subsequence(vec!["levelshots", "unknownmap", "icon_", "characters", "icons/"], 0..4),
        prop::collection::vec((any::<bool>(), 0..70i32), 0..40),
    )
        .prop_map(|((map, host, tl, fl, cl), (pure, cheats), (motd, msg), players, gametype, info_text, sv_running, missing, loads)| {
            let mut cs = vec![
                (0, format!("\\mapname\\{map}\\sv_hostname\\{host}\\timelimit\\{tl}\\fraglimit\\{fl}\\capturelimit\\{cl}").into_bytes()),
                (1, format!("\\sv_pure\\{pure}\\sv_cheats\\{cheats}").into_bytes()),
                (4, motd.into_bytes()),
                (3, msg.into_bytes()),
            ];
            for (c, p) in players {
                cs.push((544 + c, p));
            }
            Setup { cs, gametype, info_text, sv_running, missing, loads }
        })
}

macro_rules! prepare {
    ($m:ident, $n:expr, $s:expr) => {{
        let cgs = sym::<walk::$m::cgs_t>($n, "cgs");
        let cg = sym::<walk::$m::cg_t>($n, "cg");
        (*cgs).screenXScale = 1.6;
        (*cgs).screenYScale = 1.6;
        (*cgs).glconfig.vidWidth = 1024;
        (*cgs).glconfig.vidHeight = 768;
        (*cgs).gametype = $s.gametype as _;
        write_gamestate(&mut (*cgs).gameState as *mut _ as *mut u8, &$s.cs);
        let t = &mut (*cg).infoScreenText;
        t.fill(0);
        for (i, &c) in $s.info_text.iter().filter(|&&c| c != 0).take(t.len() - 1).enumerate() {
            t[i] = c as _;
        }
    }};
}

/// The loading icon state of a module.
unsafe fn icons(n: &Native) -> Vec<c_int> {
    let mut v = vec![*sym::<c_int>(n, "loadingPlayerIconCount"), *sym::<c_int>(n, "loadingItemIconCount")];
    v.extend_from_slice(&*sym::<[c_int; 16]>(n, "loadingPlayerIcons"));
    v.extend_from_slice(&*sym::<[c_int; 26]>(n, "loadingItemIcons"));
    v
}

unsafe fn reset_icons(n: &Native) {
    *sym::<c_int>(n, "loadingPlayerIconCount") = 0;
    *sym::<c_int>(n, "loadingItemIconCount") = 0;
}

proptest! {
    #![proptest_config(config(500))]

    #[test]
    fn loading_screen(s in setup(), reset in any::<bool>()) {
        let _g = serial();
        set_cvar("sv_running", if s.sv_running { b"1" } else { b"0" });
        set_missing(&s.missing);
        for p in games() {
            unsafe {
                for n in p.both() {
                    if p.mp {
                        prepare!(mp, n, s);
                    } else {
                        prepare!(base, n, s);
                    }
                    if reset {
                        reset_icons(n);
                    }
                }
                let (a, b) = on_both(p, |n: &Native| {
                    let items = *sym::<c_int>(n, "bg_numItems");
                    let item: unsafe extern "C" fn(c_int) = func(n, "CG_LoadingItem");
                    let client: unsafe extern "C" fn(c_int) = func(n, "CG_LoadingClient");
                    for &(is_item, k) in &s.loads {
                        if is_item {
                            item(1 + k % (items - 1));
                        } else {
                            client(k % 64);
                        }
                    }
                    let draw: unsafe extern "C" fn() = func(n, "CG_DrawInformation");
                    draw();
                    icons(n)
                });
                prop_assert_eq!(a, b);
            }
        }
    }
}
