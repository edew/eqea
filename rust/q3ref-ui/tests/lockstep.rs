//! The whole q3_ui module against id's C, in lockstep: the Rust module
//! (libq3ui.so) and the C reference (ui_baseq3.so, id's code/q3_ui) are
//! loaded into one process, each with an engine of its own (`Host`: cvars,
//! key bindings and catcher, command buffer, configstrings, connection
//! state, a made-up server list and ping replies, cd key, handles ...), and
//! are fed identical inputs: a scripted session (seeded) of UI_INIT, menus
//! brought up (main, in game with a made-up server and players, need cd,
//! bad cd key, the bad enums), key events (arrows, enter, escape, tab,
//! mouse buttons and wheel, editing keys, characters), mouse moves (random,
//! or onto an item of the menu on screen, then a click), refresh frames,
//! console commands (levelselect, postgame with scores, ui_cache,
//! ui_cinematics, ui_teamOrders, iamacheater, iamamonkey, ui_cdkey ...),
//! connect screens in every connection state, vid_restart (the module shut
//! down, loaded fresh and started again), and the engine running the
//! commands the ui sends (cvar commands, the server browser's localservers,
//! globalservers and ping). The paks are the real ones (q3testkit::paks:
//! Q3H_PAKS, the reference install or Steam's): the ui reads arenas, bots, player models, demos,
//! mods and configs from them.
//!
//! After every module call the two modules' calls are compared: every
//! syscall they made, normalised (call number, arguments as the engine
//! reads them: strings by content, floats by bits, structs by bytes,
//! pointers to the module's variables by name), what the host answered,
//! and the vmMain return values, and the console output; then, with
//! LOCKSTEP_STATE=call (or Q3H_STATE=1), the state: every global and static
//! variable of the module, field by field, laid out from the C module's
//! DWARF (pointers by what they point to: function names, strings,
//! variable+offset). The first difference stops the run with the case
//! seed, the step, the module call and a readable diff.
//!
//! Run (from rust/, through harness/heavy.sh):
//!
//! ```text
//! harness/heavy.sh sh -c 'cargo test --release -j 6 -p q3ref-ui --test lockstep -- --nocapture'
//! ```
//!
//! Environment: LOCKSTEP_SEED (base seed, default 1), LOCKSTEP_CASES
//! (default 8), LOCKSTEP_STEPS (input steps per case, default 3000),
//! LOCKSTEP_CASE (run only that case), LOCKSTEP_STATE (off: no internal
//! state compared, the default; call: the state after every module call,
//! the default with Q3H_STATE=1; step: after every step; with call or step
//! the syscalls' pointers are named by the global they point into and the
//! C variables without a Rust counterpart are checked against UNMATCHED),
//! LOCKSTEP_VERBOSE=1 (each step; 2: with all calls and syscalls),
//! LOCKSTEP_C_SO (another build of the C module, e.g. with gcov).
//!
//! The script (setup, next_act, act, screen) is q3_ui's menus and console
//! commands: this test always runs the q3ui pair. missionpack's ui has its
//! own script, lockstep_mp.rs, on the same host, native and state modules.

#![allow(static_mut_refs, clippy::missing_safety_doc, clippy::too_many_arguments)]

// the shims (Com_Printf, Z_Malloc ...) qcommon uses
extern crate q3ref;

#[path = "lockstep/dwarf.rs"]
mod dwarf;
#[path = "lockstep/host.rs"]
mod host;
#[path = "lockstep/native.rs"]
mod native;
#[path = "lockstep/state.rs"]
mod state;

use std::collections::HashMap;
use std::ffi::CString;
use std::path::PathBuf;

use host::*;
use native::Native;
use state::State;

// ------------------------------------------------------------------ RNG

/// xorshift64*: the script's own generator.
#[derive(Clone)]
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545F4914F6CDD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.next() % n
        }
    }
    fn range(&mut self, a: i32, b: i32) -> i32 {
        a + self.below((b - a + 1) as u64) as i32
    }
    fn chance(&mut self, p: f64) -> bool {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64 * 1.0 < p
    }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.below(v.len() as u64) as usize]
    }
}

// -------------------------------------------------------------- engine

/// baseq3's directory, from q3testkit::paks (Q3H_PAKS, the reference
/// install, Steam's; with Q3H_REQUIRE_PAKS=1 none is a failure).
fn paks_dir() -> Option<PathBuf> {
    q3testkit::paks::baseq3()
}

/// The game tree: baseq3 with links to the paks, a home directory.
fn tree(paks: &std::path::Path) -> PathBuf {
    let r = std::env::temp_dir().join(format!("q3ui-lockstep-{}", std::process::id()));
    if r.exists() {
        return r;
    }
    std::fs::create_dir_all(r.join("baseq3")).unwrap();
    std::fs::create_dir_all(r.join("home/baseq3")).unwrap();
    for i in 0..9 {
        let f = paks.join(format!("pak{i}.pk3"));
        if f.exists() {
            std::os::unix::fs::symlink(&f, r.join(format!("baseq3/pak{i}.pk3"))).unwrap();
        }
    }
    // a mod, a demo and configs for the mods, demos and load config menus
    std::fs::create_dir_all(r.join("home/mymod")).unwrap();
    std::fs::write(r.join("home/mymod/description.txt"), "My ^1Test^7 Mod").unwrap();
    std::fs::write(r.join("home/mymod/x.cfg"), "").unwrap();
    std::fs::write(r.join("home/mymod/zz.pk3"), "").unwrap();
    std::fs::create_dir_all(r.join("home/nodesc")).unwrap();
    std::fs::write(r.join("home/nodesc/a.pk3"), "").unwrap();
    std::fs::create_dir_all(r.join("missionpack")).unwrap();
    std::fs::write(r.join("missionpack/pak0.pk3"), "").unwrap();
    std::fs::write(r.join("missionpack/description.txt"), "Quake III Team Arena").unwrap();
    std::fs::create_dir_all(r.join("home/baseq3/demos")).unwrap();
    for d in ["four", "a_very_long_demo_name_that_goes_on_and_on", "z"] {
        std::fs::write(r.join(format!("home/baseq3/demos/{d}.dm_68")), "x").unwrap();
    }
    for c in ["q3config", "autoexec", "mine"] {
        std::fs::write(r.join(format!("home/baseq3/{c}.cfg")), "// cfg\n").unwrap();
    }
    r
}

unsafe fn qset(name: &str, value: &str) {
    let n = CString::new(name).unwrap();
    let v = CString::new(value).unwrap();
    qcommon::cvar::Cvar_Set(n.as_ptr(), v.as_ptr());
}

/// qcommon's cvars, commands and file system over the paks.
unsafe fn engine_up(paks: &std::path::Path) {
    qcommon::cvar::reset_for_tests();
    qcommon::cmd::reset_for_tests();
    qcommon::cmd::Cbuf_Init();
    qcommon::cmd::Cmd_Init();
    qcommon::cvar::Cvar_Init();
    qcommon::files::reset_for_tests();
    let r = tree(paks);
    let _ = host::HOME_PATH.set(r.join("home"));
    let _ = host::BASE_PATH.set(r.clone());
    qset("fs_basepath", r.to_str().unwrap());
    qset("fs_homepath", r.join("home").to_str().unwrap());
    qcommon::files::FS_InitFilesystem();
}

// ---------------------------------------------------------- crashes

/// The C variables the Rust module has no counterpart of (State's keys):
/// q3shared's q_shared.c port, whose statics are its own (and com_token is
/// a byte longer), bytedirs, which the C declares without a size, and the
/// q_math.c colour tables q3shared no longer has (nothing used them; they
/// are constant), what the port deleted as dead code (eventnames, the
/// unused colours of ui_qmenu.c, ui_connect.c's password globals, the
/// menus nothing opens: ui_loadconfig.c, ui_saveconfig.c, ui_options.c,
/// ui_spreset.c), and q_shared.c's com_parsename, which nothing the module
/// calls uses, so the linker leaves q3shared's out of the test.
/// `State::check_unmatched` fails when the list grows.
const UNMATCHED: &[&str] = &[
    "bytedirs",
    "colorBlue",
    "colorCyan",
    "colorDkGrey",
    "colorGreen",
    "colorLtGrey",
    "colorMagenta",
    "colorYellow",
    "color_blue",
    "color_dim",
    "color_lightOrange",
    "eventnames",
    "menu_dim_color",
    "passwordField",
    "passwordNeeded",
    "q_shared::com_parsename",
    "text_color_status",
    "ui_loadconfig::s_configs",
    "ui_options::s_options",
    "ui_saveconfig::saveConfig",
    "ui_spreset::s_reset",
    "q_shared::COM_ParseError::string",
    "q_shared::COM_ParseWarning::string",
    "q_shared::Info_ValueForKey::value",
    "q_shared::Info_ValueForKey::valueindex",
    "q_shared::com_token",
    "q_shared::va::index",
    "q_shared::va::string",
];

static mut IN_CALL: bool = false;
static mut CRASH: Option<(i32, usize)> = None;

unsafe extern "C" fn on_crash(sig: std::ffi::c_int, pc: usize) -> std::ffi::c_int {
    if !IN_CALL || host::CURRENT.is_null() {
        return 0;
    }
    CRASH = Some((sig, pc));
    1
}

// ------------------------------------------------------------- the case

const MAPS: &[&str] = &[
    "q3dm0", "q3dm1", "q3dm2", "q3dm3", "q3dm4", "q3dm5", "q3dm6", "q3dm7", "q3dm8", "q3dm9", "q3dm10", "q3dm11",
    "q3dm12", "q3dm13", "q3dm14", "q3dm15", "q3dm16", "q3dm17", "q3dm18", "q3dm19", "q3tourney1", "q3tourney2",
    "q3tourney3", "q3tourney4", "q3tourney5", "q3tourney6", "q3ctf1", "q3ctf2", "q3ctf3", "q3ctf4", "nosuchmap",
];

const NAMES: &[&str] = &[
    "Sarge", "^1Red^7Baron", "Visor", "Anarki", "Xaero", "a_very_long_player_name_indeed_yes", "Klesk", "", "Doom",
    "^^Weird^", "Bones", "Ranger",
];

const MODELS: &[&str] = &["sarge", "visor/blue", "anarki/red", "xaero", "nosuch/model", "major/daemia", "doom/red", "keel"];

fn fake_server(rng: &mut Rng, k: usize, local: bool) -> FakeServer {
    let adr = if local { format!("192.168.0.{}:{}", k + 2, 27960 + (k % 3) as i32) } else { format!("10.{}.{}.{}:27960", k / 200, k % 200, 7) };
    let ping = if rng.chance(0.85) { Some(rng.range(5, 999)) } else { None };
    let host = match rng.below(5) {
        0 => format!("^3Server ^1{k}^7 with a very long hostname that never ends"),
        1 => String::new(),
        _ => format!("srv{k}"),
    };
    let info = format!(
        "\\hostname\\{host}\\mapname\\{}\\clients\\{}\\sv_maxclients\\{}\\gametype\\{}\\nettype\\{}\\minping\\{}\\maxping\\{}\\game\\{}\\punkbuster\\{}",
        rng.pick(MAPS),
        rng.range(0, 16),
        rng.range(1, 16),
        rng.range(0, 8),
        rng.range(0, 2),
        rng.range(0, 300),
        rng.range(0, 999),
        rng.pick(&["", "baseq3", "missionpack", "osp", "cpma"]),
        rng.range(0, 1),
    );
    FakeServer { adr: adr.into_bytes(), ping, info: info.into_bytes() }
}

fn setup(rng: &mut Rng) -> Setup {
    let vid = *rng.pick(&[(640, 480), (1024, 768), (1280, 720), (800, 600), (1920, 1080), (320, 240)]);
    let cdkey = match rng.below(4) {
        0 => b"2373ABCDGHJLPRST".to_vec(),
        1 => b"BADKEY0000000000".to_vec(),
        2 => Vec::new(),
        _ => b"wwwwwwwwwwwwwwww".to_vec(),
    };
    let nloc = rng.below(25) as usize;
    let nglob = *rng.pick(&[0usize, 5, 60, 140]);
    let local = (0..nloc).map(|k| fake_server(rng, k, true)).collect();
    let global = (0..nglob).map(|k| fake_server(rng, k, false)).collect();
    let mplayer = (0..rng.below(4) as usize).map(|k| fake_server(rng, k + 300, false)).collect();
    let mut cvars: Vec<(String, String, i32)> = Vec::new();
    let mut cv = |n: &str, v: String, f: i32| cvars.push((n.to_string(), v, f));
    cv("sv_running", rng.range(0, 1).to_string(), CVAR_ROM);
    cv("bot_enable", rng.range(0, 1).to_string(), CVAR_LATCH);
    cv("cl_paused", "0".into(), CVAR_ROM);
    cv("protocol", "68".into(), CVAR_SERVERINFO | CVAR_ROM);
    cv("cl_maxPing", rng.pick(&["800", "50", "300"]).to_string(), CVAR_ARCHIVE);
    cv("r_mode", rng.range(-1, 11).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("r_fullscreen", rng.range(0, 1).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("r_colorbits", rng.pick(&["0", "16", "32"]).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("r_texturebits", rng.pick(&["0", "16", "32"]).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("r_depthbits", rng.pick(&["0", "16", "24"]).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("r_picmip", rng.range(0, 3).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("r_vertexLight", rng.range(0, 1).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("r_lodbias", rng.range(0, 2).to_string(), CVAR_ARCHIVE);
    cv("r_subdivisions", rng.pick(&["4", "12", "20", "80"]).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("r_allowExtensions", rng.range(0, 1).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("r_ext_compressed_textures", rng.range(0, 1).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("r_texturemode", rng.pick(&["GL_LINEAR_MIPMAP_NEAREST", "GL_LINEAR_MIPMAP_LINEAR"]).to_string(), CVAR_ARCHIVE);
    cv("r_gamma", rng.pick(&["1", "1.5", "0.7"]).to_string(), CVAR_ARCHIVE);
    cv("r_glDriver", rng.pick(&["libGL.so.1", "3dfxvgl"]).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("r_finish", rng.range(0, 1).to_string(), CVAR_ARCHIVE);
    cv("r_fastsky", rng.range(0, 1).to_string(), CVAR_ARCHIVE);
    cv("r_dynamiclight", rng.range(0, 1).to_string(), CVAR_ARCHIVE);
    cv("cg_drawFPS", rng.range(0, 1).to_string(), CVAR_ARCHIVE);
    cv("s_volume", rng.pick(&["0.8", "0", "1", "0.33"]).to_string(), CVAR_ARCHIVE);
    cv("s_musicvolume", rng.pick(&["0.25", "0", "1"]).to_string(), CVAR_ARCHIVE);
    cv("s_khz", rng.pick(&["22", "11", "44"]).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("s_compression", rng.range(0, 1).to_string(), CVAR_ARCHIVE);
    cv("rate", rng.pick(&["3000", "4000", "5000", "25000", "1"]).to_string(), CVAR_ARCHIVE | CVAR_USERINFO);
    cv("sensitivity", rng.pick(&["5", "2.5", "30"]).to_string(), CVAR_ARCHIVE);
    cv("m_pitch", rng.pick(&["0.022", "-0.022"]).to_string(), CVAR_ARCHIVE);
    cv("m_filter", rng.range(0, 1).to_string(), CVAR_ARCHIVE);
    cv("in_joystick", rng.range(0, 1).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("joy_threshold", "0.15".into(), CVAR_ARCHIVE);
    cv("cl_run", rng.range(0, 1).to_string(), CVAR_ARCHIVE);
    cv("cl_freelook", rng.range(0, 1).to_string(), CVAR_ARCHIVE);
    cv("cl_allowDownload", rng.range(0, 1).to_string(), CVAR_ARCHIVE);
    cv("name", rng.pick(NAMES).to_string(), CVAR_USERINFO | CVAR_ARCHIVE);
    cv("model", rng.pick(MODELS).to_string(), CVAR_USERINFO | CVAR_ARCHIVE);
    cv("headmodel", rng.pick(MODELS).to_string(), CVAR_USERINFO | CVAR_ARCHIVE);
    cv("color1", rng.range(0, 8).to_string(), CVAR_USERINFO | CVAR_ARCHIVE);
    cv("handicap", rng.pick(&["100", "50", "5", "abc"]).to_string(), CVAR_USERINFO | CVAR_ARCHIVE);
    cv("com_hunkmegs", "64".into(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("sv_pure", rng.range(0, 1).to_string(), CVAR_SYSTEMINFO);
    cv("dedicated", "0".into(), CVAR_LATCH);
    cv("g_gametype", rng.range(0, 4).to_string(), CVAR_SERVERINFO | CVAR_LATCH);
    cv("sv_maxclients", rng.range(1, 16).to_string(), CVAR_SERVERINFO | CVAR_LATCH);
    cv("cg_forcemodel", rng.range(0, 1).to_string(), CVAR_ARCHIVE);
    cv("cg_drawTeamOverlay", rng.range(0, 3).to_string(), CVAR_ARCHIVE);
    cv("cg_simpleItems", rng.range(0, 1).to_string(), CVAR_ARCHIVE);
    cv("cg_autoswitch", rng.range(0, 1).to_string(), CVAR_ARCHIVE);
    cv("com_blood", rng.range(0, 1).to_string(), CVAR_ARCHIVE);
    cv("cg_shadows", rng.range(0, 3).to_string(), CVAR_ARCHIVE);
    cv("cl_punkbuster", rng.range(0, 1).to_string(), CVAR_ARCHIVE);
    cv("sv_hostname", "noname".into(), CVAR_SERVERINFO | CVAR_ARCHIVE);
    cv("cg_marks", rng.range(0, 1).to_string(), CVAR_ARCHIVE);
    if rng.chance(0.5) {
        // a single player game in progress, best scores, awards
        cv("g_spScores1", "\\l1\\3\\l2\\1\\l5\\2".into(), CVAR_ARCHIVE | CVAR_ROM);
        cv("g_spScores2", "\\l1\\1\\l7\\4".into(), CVAR_ARCHIVE | CVAR_ROM);
        cv("g_spAwards", "\\a0\\3\\a1\\25\\a3\\101".into(), CVAR_ARCHIVE | CVAR_ROM);
        cv("g_spVideos", "\\tier1\\1".into(), CVAR_ARCHIVE | CVAR_ROM);
        cv("ui_spSelection", rng.range(0, 20).to_string(), CVAR_ROM);
    }
    let mut binds: Vec<(i32, String)> = vec![
        (key("K_UPARROW"), "+forward".into()),
        (b'w' as i32, "+forward".into()),
        (key("K_DOWNARROW"), "+back".into()),
        (b's' as i32, "+back".into()),
        (b'a' as i32, "+moveleft".into()),
        (b'd' as i32, "+moveright".into()),
        (key("K_SPACE"), "+moveup".into()),
        (b'c' as i32, "+movedown".into()),
        (key("K_MOUSE1"), "+attack".into()),
        (key("K_MOUSE2"), "+strafe".into()),
        (key("K_CTRL"), "+attack".into()),
        (b'1' as i32, "weapon 1".into()),
        (b'2' as i32, "weapon 2".into()),
        (b'3' as i32, "weapon 3".into()),
        (key("K_MWHEELUP"), "weapprev".into()),
        (key("K_MWHEELDOWN"), "weapnext".into()),
        (key("K_TAB"), "+scores".into()),
        (b't' as i32, "messagemode".into()),
        (key("K_F11"), "screenshot".into()),
        (key("K_SHIFT"), "+speed".into()),
        (b'z' as i32, "+zoom".into()),
        (b'`' as i32, "toggleconsole".into()),
        (key("K_ALT"), "+strafe".into()),
        (key("K_PAUSE"), "pause".into()),
    ];
    if rng.chance(0.3) {
        binds.retain(|_| rng.chance(0.5));
    }
    Setup {
        vid,
        glconfig_driver: rng.range(0, 2),
        cdkey,
        clipboard: match rng.below(3) {
            0 => None,
            1 => Some(b"pasted text".to_vec()),
            _ => Some(b"192.168.0.2:27960 and some more text past the field width".to_vec()),
        },
        memory_remaining: *rng.pick(&[64 << 20, 1 << 20]),
        local,
        global,
        mplayer,
        master_answers: rng.chance(0.8),
        cvars,
        binds,
    }
}

/// An engine action: what the step does to both hosts.
#[derive(Clone, Debug)]
enum Act {
    Refresh(i32),
    Key(i32, bool),
    Char(i32),
    Mouse(i32, i32),
    SetMenu(i32),
    Console(Vec<String>),
    ConnectScreen(i32, i32),
    IsFullscreen,
    HasUniqueCdKey,
    InGame(Vec<(usize, String)>, i32),
    Disconnect,
    Restart,
    SetCvar(String, String),
}

/// The module call or calls one action is.
unsafe fn act(h: &mut Host, a: &Act) {
    let ui = h.catcher & KEYCATCH_UI != 0;
    match a {
        Act::Refresh(dt) => {
            // CL_Frame: the main menu when disconnected and nothing caught
            if h.conn_state == CA_DISCONNECTED && !ui && h.cvar_int(b"sv_running") == 0 {
                h.vm_call(UI_SET_ACTIVE_MENU, &[1]);
            }
            h.realtime += dt;
            // SCR_DrawScreenField
            h.vm_call(UI_IS_FULLSCREEN, &[]);
            if (CA_CONNECTING..=CA_PRIMED).contains(&h.conn_state) {
                h.vm_call(UI_DRAW_CONNECT_SCREEN, &[0]);
            }
            if h.catcher & KEYCATCH_UI != 0 {
                h.vm_call(UI_REFRESH, &[h.realtime]);
            }
        }
        Act::Key(k, down) => {
            if (*k as usize) < h.keydown.len() {
                h.keydown[*k as usize] = *down;
            }
            if ui {
                h.vm_call(UI_KEY_EVENT, &[*k, *down as i32]);
            } else if *k == key("K_ESCAPE") && *down && h.conn_state == CA_ACTIVE {
                // CL_KeyEvent: escape in game brings up the in-game menu
                h.vm_call(UI_SET_ACTIVE_MENU, &[2]);
            }
        }
        Act::Char(c) => {
            if ui {
                h.vm_call(UI_KEY_EVENT, &[*c | 1024, 1]);
            }
        }
        Act::Mouse(dx, dy) => {
            if ui {
                h.vm_call(UI_MOUSE_EVENT, &[*dx, *dy]);
            }
        }
        Act::SetMenu(m) => {
            h.vm_call(UI_SET_ACTIVE_MENU, &[*m]);
        }
        Act::Console(argv) => {
            h.argv = argv.iter().map(|s| s.as_bytes().to_vec()).collect();
            h.vm_call(UI_CONSOLE_COMMAND, &[h.realtime]);
            h.argv.clear();
        }
        Act::ConnectScreen(state, overlay) => {
            h.conn_state = *state;
            h.connect_packet_count = (h.realtime / 100) % 7;
            h.vm_call(UI_DRAW_CONNECT_SCREEN, &[*overlay]);
        }
        Act::IsFullscreen => {
            h.vm_call(UI_IS_FULLSCREEN, &[]);
        }
        Act::HasUniqueCdKey => {
            h.vm_call(UI_HASUNIQUECDKEY, &[]);
        }
        Act::InGame(cs, client) => {
            h.conn_state = CA_ACTIVE;
            h.client_num = *client;
            h.configstrings = vec![None; MAX_CONFIGSTRINGS];
            for (i, s) in cs {
                h.configstrings[*i] = Some(s.as_bytes().to_vec());
            }
        }
        Act::Disconnect => {
            h.conn_state = CA_DISCONNECTED;
            h.configstrings = vec![None; MAX_CONFIGSTRINGS];
            h.catcher &= !KEYCATCH_UI;
        }
        Act::Restart => h.restart = true,
        Act::SetCvar(n, v) => {
            h.cvar_set2(n.as_bytes(), Some(v.as_bytes()), true);
        }
    }
}

/// CL_Vid_Restart_f for the ui: shut down, load fresh, start again.
unsafe fn restart(h: &mut Host) {
    h.restart = false;
    h.note("vid_restart".into());
    h.vm_call(UI_SHUTDOWN, &[]);
    h.catcher &= !KEYCATCH_UI;
    h.part.fresh();
    h.vm_call(UI_GETAPIVERSION, &[]);
    h.vm_call(UI_INIT, &[]);
}

/// The menu on screen in the C module: its items' rectangles and flags,
/// and the cursor.
struct Screen {
    items: Vec<(i32, i32, i32, i32, u32, i32)>,
    cursor: (i32, i32),
}

unsafe fn screen(st: &State, c: &Native) -> Option<Screen> {
    let t = &st.types;
    let uis = t.var("uis");
    let base = c.bias + uis.addr as usize;
    let (am_off, am_ty) = t.field(uis.ty, "activemenu");
    let (cx, _) = t.field(uis.ty, "cursorx");
    let (cy, _) = t.field(uis.ty, "cursory");
    let menu = *((base + am_off as usize) as *const usize);
    if menu == 0 {
        return None;
    }
    let mt = t.pointee(am_ty);
    let (ni, _) = t.field(mt, "nitems");
    let (it, _) = t.field(mt, "items");
    let n = *((menu + ni as usize) as *const i32);
    let mut items = Vec::new();
    for i in 0..n.clamp(0, 64) as usize {
        let p = *((menu + it as usize + i * 8) as *const usize);
        if p == 0 || !c.contains(p) {
            continue;
        }
        // menucommon_s: type 0, name 8, id 16, x 20, y 24, left 28, top 32,
        // right 36, bottom 40, parent 48, menuPosition 56, flags 60
        let r = |o: usize| *((p + o) as *const i32);
        items.push((r(28), r(32), r(36), r(40), r(60) as u32, r(0)));
    }
    let cursor = (*((base + cx as usize) as *const i32), *((base + cy as usize) as *const i32));
    Some(Screen { items, cursor })
}

fn console_command(rng: &mut Rng) -> Vec<String> {
    let c = *rng.pick(&[
        "levelselect", "postgame", "postgame", "ui_cache", "ui_cinematics", "ui_teamOrders", "iamacheater", "iamamonkey",
        "ui_cdkey", "UI_CACHE", "nosuchcommand", "",
    ]);
    let mut v = vec![c.to_string()];
    if c == "postgame" {
        let n = rng.range(0, 10);
        v.push(n.to_string());
        v.push(rng.range(0, 8).to_string());
        for _ in 0..6 {
            v.push(rng.pick(&["0", "1", "3", "50", "75", "100", "1000"]).to_string());
        }
        for k in 0..n {
            v.push(rng.range(0, 8).to_string());
            v.push(if rng.chance(0.2) { (k | 0x4000).to_string() } else { k.to_string() });
            v.push(rng.range(-5, 40).to_string());
        }
    }
    v
}

fn in_game(rng: &mut Rng) -> Act {
    let mut cs = Vec::new();
    let gt = rng.range(0, 4);
    let maxc = rng.range(2, 12);
    let map = rng.pick(MAPS).to_string();
    cs.push((
        CS_SERVERINFO,
        format!(
            "\\g_gametype\\{gt}\\sv_maxclients\\{maxc}\\mapname\\{map}\\sv_hostname\\test\\fraglimit\\{}\\timelimit\\{}",
            rng.range(0, 30),
            rng.range(0, 20)
        ),
    ));
    cs.push((CS_SYSTEMINFO, format!("\\sv_serverid\\{}\\sv_cheats\\0\\sv_pure\\1", rng.range(1, 99999))));
    let me = rng.range(0, maxc - 1);
    for i in 0..maxc {
        if i != me && rng.chance(0.4) {
            continue;
        }
        let mut s = format!("n\\{}\\t\\{}\\model\\{}\\hmodel\\{}", rng.pick(NAMES), rng.range(0, 3), rng.pick(MODELS), rng.pick(MODELS));
        if i != me && rng.chance(0.6) {
            s += &format!("\\skill\\{}", rng.range(1, 5));
        }
        cs.push((CS_PLAYERS + i as usize, s));
    }
    Act::InGame(cs, me)
}

const NAV_KEYS: &[&str] = &[
    "K_UPARROW", "K_DOWNARROW", "K_LEFTARROW", "K_RIGHTARROW", "K_ENTER", "K_ESCAPE", "K_TAB", "K_MOUSE1", "K_MOUSE2",
    "K_MWHEELUP", "K_MWHEELDOWN", "K_PGUP", "K_PGDN", "K_HOME", "K_END", "K_BACKSPACE", "K_DEL", "K_INS", "K_KP_UPARROW",
    "K_KP_DOWNARROW", "K_KP_LEFTARROW", "K_KP_RIGHTARROW", "K_KP_ENTER", "K_KP_HOME", "K_KP_END", "K_KP_PGUP",
    "K_KP_PGDN", "K_KP_INS", "K_KP_DEL", "K_JOY1", "K_JOY2", "K_JOY3", "K_JOY4", "K_AUX1", "K_SPACE", "K_F1", "K_F11",
    "K_F12", "K_SHIFT", "K_CTRL", "K_ALT", "K_MOUSE3",
];

/// The next action of the script.
unsafe fn next_act(rng: &mut Rng, st: &State, c: &Native, conn: i32, mouse_queue: &mut Vec<Act>) -> Act {
    if let Some(a) = mouse_queue.pop() {
        return a;
    }
    let r = rng.below(1000);
    if r < 330 {
        return Act::Refresh(*rng.pick(&[1, 16, 16, 33, 50, 100, 250, 1000, 5000]));
    }
    if r < 580 {
        // onto an item of the menu on screen, and click (or press enter)
        if let Some(s) = screen(st, c) {
            // mostly the items one can use (not hidden, grayed or inactive)
            let usable: Vec<_> = s.items.iter().copied().filter(|it| it.4 & 0x7000 == 0).collect();
            let items = if !usable.is_empty() && rng.chance(0.85) { &usable } else { &s.items };
            if !items.is_empty() {
                let it = *rng.pick(items);
                let (l, t, rr, b) = (it.0, it.1, it.2, it.3);
                let x = if rr > l { rng.range(l, rr) } else { l };
                let y = if b > t { rng.range(t, b) } else { t };
                let k = if rng.chance(0.8) { key("K_MOUSE1") } else { key(rng.pick(&["K_ENTER", "K_LEFTARROW", "K_RIGHTARROW", "K_MOUSE2"])) };
                mouse_queue.push(Act::Refresh(16));
                mouse_queue.push(Act::Key(k, false));
                mouse_queue.push(Act::Key(k, true));
                mouse_queue.push(Act::Refresh(16));
                return Act::Mouse(x - s.cursor.0, y - s.cursor.1);
            }
        }
        return Act::Key(key("K_MOUSE1"), true);
    }
    if r < 780 {
        let k = key(rng.pick(NAV_KEYS));
        let down = rng.chance(0.75);
        return Act::Key(k, down);
    }
    if r < 860 {
        let ch = *rng.pick(&[b'a', b'Z', b'1', b'0', b'.', b':', b' ', b'^', b'7', b'\\', b'"', b';', b'q', b'~', 0xe9, 8, 127, 3, 1]);
        return Act::Char(ch as i32);
    }
    if r < 920 {
        return Act::Mouse(rng.range(-80, 80), rng.range(-60, 60));
    }
    if r < 935 {
        return Act::Console(console_command(rng));
    }
    if r < 950 {
        let m = *rng.pick(&[0, 1, 1, 1, 2, 2, 3, 4, 5, 6, 99]);
        if m == 2 && conn != CA_ACTIVE {
            return in_game(rng);
        }
        return Act::SetMenu(m);
    }
    if r < 955 {
        return in_game(rng);
    }
    if r < 968 {
        return Act::Disconnect;
    }
    if r < 978 {
        let s = *rng.pick(&[CA_CONNECTING, CA_CHALLENGING, CA_CONNECTED, CA_LOADING, CA_PRIMED, CA_AUTHORIZING]);
        return Act::ConnectScreen(s, rng.range(0, 1));
    }
    if r < 983 {
        return Act::Restart;
    }
    if r < 990 {
        return if rng.chance(0.5) { Act::IsFullscreen } else { Act::HasUniqueCdKey };
    }
    let (n, v) = *rng.pick(&[
        ("sv_running", "1"),
        ("sv_running", "0"),
        ("g_gametype", "3"),
        ("ui_browserMaster", "1"),
        ("ui_browserMaster", "2"),
        ("ui_browserMaster", "3"),
        ("server1", "192.168.0.2:27960"),
        ("server3", "10.0.5.7"),
        ("server16", "bad address"),
        ("ui_spSelection", "7"),
        ("g_spSkill", "5"),
        ("cl_paused", "1"),
        ("bot_enable", "1"),
        // the error menu instead of the main menu
        ("com_errorMessage", "Server disconnected - lockstep test"),
        ("com_errorMessage", ""),
        // a download on the connect screen
        ("cl_downloadName", "maps/test.pk3"),
        ("cl_downloadName", ""),
        ("cl_downloadSize", "3500000"),
        ("cl_downloadSize", "1500000000"),
        ("cl_downloadSize", "900"),
        ("cl_downloadCount", "0"),
        ("cl_downloadCount", "1200000"),
        ("cl_downloadTime", "1"),
        ("cl_downloadTime", "0"),
    ]);
    Act::SetCvar(n.to_string(), v.to_string())
}

struct Pair {
    c: Box<Host>,
    r: Box<Host>,
}

/// The first event that differs, with the context of both streams.
fn diff_events(c: &[Ev], r: &[Ev]) -> Option<String> {
    let n = c.len().max(r.len());
    for i in 0..n {
        if c.get(i) != r.get(i) {
            let from = i.saturating_sub(6);
            let mut s = format!("event {i} of the call differs:\n");
            for j in from..i {
                s += &format!("    = {}\n", c[j].show());
            }
            s += &format!("  C:    {}\n", c.get(i).map(|e| e.show()).unwrap_or("(nothing)".into()));
            s += &format!("  Rust: {}\n", r.get(i).map(|e| e.show()).unwrap_or("(nothing)".into()));
            for j in i + 1..(i + 4).min(n) {
                s += &format!("  C+{}: {}\n", j - i, c.get(j).map(|e| e.show()).unwrap_or("-".into()));
                s += &format!("  R+{}: {}\n", j - i, r.get(j).map(|e| e.show()).unwrap_or("-".into()));
            }
            return Some(s);
        }
    }
    None
}

/// Runs both hosts through f, comparing the calls, the console and (per
/// mode) the state; on a difference, panics with the report.
unsafe fn both(p: &mut Pair, st: &State, what: &str, check_state: bool, f: &dyn Fn(&mut Host)) {
    for h in [&mut p.c, &mut p.r] {
        h.events.clear();
        IN_CALL = true;
        f(h);
        IN_CALL = false;
        if let Some((sig, pc)) = CRASH.take() {
            // compared: the signal (and every call before it). Not the
            // function: the Rust module's int division faults in c_div's
            // raise(), in libc, where the C's idiv faults in the function.
            let func = h.part.func_containing(pc).unwrap_or("? (outside the module)");
            eprintln!("{what}: {} module: signal {sig} in {func}", h.part.label);
            h.note(format!("crash: signal {sig}"));
        }
    }
    if let Some(d) = diff_events(&p.c.events, &p.r.events) {
        panic!("{what}: the calls differ\n{d}");
    }
    if p.c.console != p.r.console {
        panic!(
            "{what}: the console output differs:\n  C:    \"{}\"\n  Rust: \"{}\"",
            state::show_bytes(&p.c.console),
            state::show_bytes(&p.r.console)
        );
    }
    p.c.console.clear();
    p.r.console.clear();
    if check_state {
        if let Some((field, x, y)) = st.compare(&p.c.part, &p.r.part) {
            let calls: Vec<String> = p.c.events.iter().filter(|e| matches!(e, Ev::Call(..))).map(|e| e.show()).collect();
            panic!("{what}: the state differs after {}:\n  {field}\n  C:    {x}\n  Rust: {y}", calls.join(", "));
        }
    }
}

#[test]
fn lockstep() {
    q3ref_ui::select_target("q3ui");
    let Some(paks) = paks_dir() else {
        eprintln!("pak0.pk3 not found (Q3H_PAKS): lockstep skipped");
        return;
    };
    let env = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let seed = env("LOCKSTEP_SEED", 1);
    let cases = env("LOCKSTEP_CASES", 8);
    let steps = env("LOCKSTEP_STEPS", 3000);
    let only = std::env::var("LOCKSTEP_CASE").ok().and_then(|v| v.parse::<u64>().ok());
    let mode = state::StateMode::from_env();
    let per_call = mode == state::StateMode::Call;
    let at_ends = mode != state::StateMode::Off;
    let verbose = env("LOCKSTEP_VERBOSE", 0);
    unsafe {
        engine_up(&paks);
        q3ref_ui::q3ru_set_handler(host::handler);
        q3ref_ui::q3ru_catch_crashes(on_crash);
        let cmod = Native::load("c", q3ref_ui::c_module_path());
        let rmod = if q3ref_ui::c_against_c() {
            Native::load("rust", q3ref_ui::c_module_path())
        } else {
            use q3ui as r;
            // a constant the code folds, so the linker would leave it out
            std::hint::black_box(&raw const q3ui::bg_misc::bg_numItems);
            Native::rust("rust", "q3ui", std::mem::transmute(r::vmMain as *const ()), std::mem::transmute(r::dllEntry as *const ()), &cmod)
        };
        let types = dwarf::Types::read(&cmod.module.path);
        let st = State::new(types, &cmod, &rmod);
        eprintln!(
            "lockstep: {} variables compared, {} C variables without a Rust counterpart: {:?}",
            st.vars.len(),
            st.unmatched.len(),
            st.unmatched
        );
        if mode != state::StateMode::Off {
            st.check_unmatched(UNMATCHED);
        }
        let objs_c: *const state::Objects = &st.c_objs;
        let objs_r: *const state::Objects = &st.r_objs;
        let mut cmod = Some(cmod);
        let mut rmod = Some(rmod);
        let mut totals: HashMap<String, u64> = HashMap::new();
        for case in 0..cases {
            if only.is_some_and(|o| o != case) {
                continue;
            }
            let cseed = seed.wrapping_mul(1000).wrapping_add(case);
            let mut rng = Rng::new(cseed);
            let s = setup(&mut rng);
            let mut p = Pair { c: Host::new(cmod.take().unwrap(), s.clone()), r: Host::new(rmod.take().unwrap(), s) };
            // the syscalls' pointers named by the module global they point
            // into (internal layout): with the state comparison only
            if mode != state::StateMode::Off {
                p.c.objs = Some(objs_c);
                p.r.objs = Some(objs_r);
            }
            let label = |step: usize, what: &str| format!("case {case} (seed {cseed}), step {step}: {what}");
            both(&mut p, &st, &label(0, "start"), at_ends, &|h| {
                h.part.fresh();
                h.vm_call(UI_GETAPIVERSION, &[]);
                h.vm_call(UI_INIT, &[]);
            });
            let mut queue = Vec::new();
            for step in 1..=steps as usize {
                let a = next_act(&mut rng, &st, &p.c.part, p.c.conn_state, &mut queue);
                if verbose >= 1 {
                    eprintln!("case {case} step {step}: {a:?}");
                }
                let what = label(step, &format!("{a:?}"));
                both(&mut p, &st, &what, per_call, &|h| act(h, &a));
                if verbose >= 2 {
                    for e in &p.c.events {
                        eprintln!("{}", e.show());
                    }
                }
                // the commands the ui sent, as the next frame runs them
                both(&mut p, &st, &format!("{what}, then the command buffer"), per_call, &|h| {
                    h.cbuf_execute();
                    if h.restart {
                        restart(h);
                    }
                });
                if mode == state::StateMode::Step {
                    if let Some((field, x, y)) = st.compare(&p.c.part, &p.r.part) {
                        panic!("{what}: the state differs:\n  {field}\n  C:    {x}\n  Rust: {y}");
                    }
                }
            }
            both(&mut p, &st, &label(steps as usize + 1, "shutdown"), at_ends, &|h| {
                h.vm_call(UI_SHUTDOWN, &[]);
            });
            for (k, v) in &p.c.counts {
                *totals.entry(k.clone()).or_insert(0) += v;
            }
            eprintln!("case {case} (seed {cseed}): {steps} steps agree");
            let Pair { c, r } = p;
            cmod = Some(c.part);
            rmod = Some(r.part);
        }
        let mut t: Vec<_> = totals.into_iter().collect();
        t.sort();
        eprintln!("syscalls made (C module, all cases): {t:?}");
    }
}
