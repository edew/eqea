//! missionpack's ui (code/ui, Team Arena) against id's C, in lockstep: the
//! Rust module (libq3ui_mp.so, rust/q3ui-mp) and the C reference
//! (ui_missionpack.so) are loaded into one process, each with an engine of
//! its own (lockstep/host.rs, with lockstep/host_mp.rs for the syscalls
//! q3_ui does not make: the botlib's script parser the menus are read
//! with, fonts, the server browser's lists, pings and status requests,
//! cinematics), and fed identical inputs: a seeded session of UI_INIT
//! (which parses the shipped menu scripts, ui/menus.txt and ui/ingame.txt,
//! from missionpack/pak0.pk3), menus brought up (main, in game with a
//! made-up server and players, team, postgame, need cd, bad cd key, bad
//! values), key events, characters, mouse moves (random, or onto an item of
//! a menu on screen, then a click), refresh frames, console commands
//! (ui_test, ui_report, ui_load, remapShader, postgame, ui_cache,
//! ui_teamOrders, ui_cdkey), connect screens, cvars set, vid_restart, and
//! the engine running the commands the ui sends.
//!
//! The comparison is lockstep.rs's: every syscall, normalised, and after
//! every module call every global and static of the module by the C's
//! DWARF, plus ui_shared.c's memoryPool (the menus and items) word by word
//! (q3ref_ui::Target::pools).
//!
//! Run (from rust/, through harness/heavy.sh):
//!
//! ```text
//! harness/heavy.sh sh -c 'cargo test --release -j 6 -p q3ref-ui --test lockstep_mp -- --nocapture'
//! ```
//!
//! Environment as lockstep.rs's: LOCKSTEP_SEED, LOCKSTEP_CASES (default 6,
//! 2 in a debug build), LOCKSTEP_STEPS (default 2500, 300 in a debug
//! build), LOCKSTEP_CASE, LOCKSTEP_STATE (off, the default | call, the default with Q3H_STATE=1 |
//! step), LOCKSTEP_VERBOSE.
//! The paks: q3testkit::paks (baseq3 and missionpack: Q3H_PAKS /
//! Q3H_MP_PAKS, the reference install, Steam's).

#![allow(static_mut_refs, clippy::missing_safety_doc, clippy::too_many_arguments)]

// the shims (Com_Printf, Z_Malloc ...) qcommon uses
extern crate q3ref;

#[path = "lockstep/dwarf.rs"]
mod dwarf;
#[path = "lockstep/host.rs"]
mod host;
#[path = "lockstep/host_mp.rs"]
mod host_mp;
#[path = "lockstep/native.rs"]
mod native;
#[path = "lockstep/state.rs"]
mod state;

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CString};
use std::path::{Path, PathBuf};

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

/// The baseq3 and missionpack directories, from q3testkit::paks (Q3H_PAKS
/// / Q3H_MP_PAKS, the reference install, Steam's; with Q3H_REQUIRE_PAKS=1
/// a missing one is a failure).
fn paks_dirs() -> Option<(PathBuf, PathBuf)> {
    Some((q3testkit::paks::baseq3()?, q3testkit::paks::missionpack()?))
}

/// A menu set of the test's own (home/missionpack/ui/lockstep.txt, the
/// ui_menuFiles of some cases): menu and item keywords, item types, owner
/// draws and script commands the shipped menus leave out, then shipped
/// menus. Its "main" comes first, so it is the main menu; its buttons open
/// the shipped ones. lockstep_bad.menu has parse errors.
const LOCKSTEP_MENUS: &str = r#"{
	loadMenu { "ui/lockstep.menu" }
	loadMenu { "ui/lockstep_bad.menu" }
	loadMenu { "ui/main.menu" }
	loadMenu { "ui/joinserver.menu" }
	loadMenu { "ui/player.menu" }
	loadMenu { "ui/setup.menu" }
	loadMenu { "ui/fight.menu" }
	loadMenu { "ui/skirmish.menu" }
	loadMenu { "ui/createserver.menu" }
	loadMenu { "ui/controls.menu" }
	loadMenu { "ui/system.menu" }
	loadMenu { "ui/options.menu" }
	loadMenu { "ui/findplayer.menu" }
	loadMenu { "ui/serverinfo.menu" }
	loadMenu { "ui/error.menu" }
	loadMenu { "ui/connect.menu" }
	loadMenu { "ui/quit.menu" }
}
"#;

const LOCKSTEP_MENU: &str = r#"#include "ui/menudef.h"
{
menuDef {
	name "main"
	fullscreen 1
	rect 0 0 640 480
	visible 0
	font "fonts/font"
	style WINDOW_STYLE_FILLED
	border 1
	borderSize 2
	backcolor 0 0 0 1
	forecolor 1 1 1 1
	bordercolor .5 .5 .5 1
	outlinecolor 1 0 0 1
	focuscolor 1 .75 0 1
	disablecolor .5 .5 .5 1
	ownerdraw UI_GLINFO
	ownerdrawFlag UI_SHOW_NETANYNONTEAMGAME
	cinematic "logo.roq"
	outOfBoundsClick
	soundLoop "music/fla_mp03.wav"
	fadeClamp 1.0
	fadeCycle 1
	fadeAmount 0.075
	onOpen { setfocus lsopen1 ; setbackground "menuback_a" ; setteamcolor 1 0 0 1 ; orbit lsmodel 320 240 200 100 2000 }
	onClose { setcvar ui_lockstepClosed 1 }
	onESC { conditionalopen ui_lockstepClosed joinserver createserver }

	itemDef { name lsopen1 text "JOIN" type ITEM_TYPE_BUTTON rect 10 10 100 20 textscale .3 visible 1 action { open joinserver } }
	itemDef { name lsopen2 text "CREATE" type ITEM_TYPE_BUTTON rect 120 10 100 20 textscale .3 visible 1 action { open createserver } }
	itemDef { name lsopen3 text "PLAYER" type ITEM_TYPE_BUTTON rect 230 10 100 20 textscale .3 visible 1 action { open player } }
	itemDef { name lsopen4 text "SKIRMISH" type ITEM_TYPE_BUTTON rect 340 10 100 20 textscale .3 visible 1 action { open skirmish } }
	itemDef { name lsopen5 text "FIND" type ITEM_TYPE_BUTTON rect 450 10 80 20 textscale .3 visible 1 action { open findplayer } }
	itemDef { name lsopen6 text "SHIPPED" type ITEM_TYPE_BUTTON rect 540 10 90 20 textscale .3 visible 1
		action { close main ; conditionalopen ui_lockstepClosed setup controls } }

	itemDef {
		name lsscripts
		group lsgroup
		text "SCRIPTS"
		type ITEM_TYPE_BUTTON
		style WINDOW_STYLE_SHADER
		background "menuback_a"
		rect 10 40 120 20
		align ITEM_ALIGN_CENTER
		textalign ITEM_ALIGN_RIGHT
		textscale .25
		textstyle ITEM_TEXTSTYLE_SHADOWED
		border 2
		bordersize 1
		bordercolor 1 0 0 1
		outlinecolor 0 1 0 1
		forecolor 1 1 0 1
		backcolor 0 0 1 .5
		special 3
		focusSound "sound/misc/kcaction.wav"
		cinematic "logo.roq"
		visible 1
		onFocus { setcvar ui_lockstepFocus 1 ; show lsgroup }
		leaveFocus { setcvar ui_lockstepFocus 0 }
		mouseEnterText { setcolor backcolor 1 0 0 1 }
		mouseExitText { setcolor backcolor 0 0 1 1 }
		action { setplayermodel sarge ; setplayerhead sarge/blue ; setasset "menuback_a" ; setbackground "menuback_a" ;
			setteamcolor 0 0 1 1 ; setcvar ui_lockstepClosed 0 ; setfocus lsslider ; orbit lsmodel 100 100 50 50 500 ;
			conditionalopen ui_lockstepFocus joinserver player }
	}
	itemDef {
		name lsenable
		text "ENABLED IF"
		type ITEM_TYPE_BUTTON
		rect 140 40 120 20
		textscale .25
		cvarTest "ui_lockstepFocus"
		enableCvar { "1" }
		addColorRange 0 10 1 0 0 1
		addColorRange 10 100 0 1 0 1
		ownerdrawFlag UI_SHOW_ANYTEAMGAME
		visible 1
		action { setcvar ui_lockstepEnabled 1 }
	}
	itemDef {
		name lsmodel
		type ITEM_TYPE_MODEL
		rect 270 40 120 120
		asset_model "models/players/sarge/head.md3"
		model_origin 0 0 0
		model_fovx 40
		model_fovy 40
		model_rotation 10
		model_angle 30
		visible 1
	}
	itemDef { name lsimage rect 400 40 64 64 asset_shader "menuback_a" decoration visible 1 }
	itemDef {
		name lsslider
		type ITEM_TYPE_SLIDER
		text "Volume:"
		cvarFloat "s_volume" 0.7 0 1
		rect 10 70 250 20
		textalign ITEM_ALIGN_RIGHT
		textalignx 80
		textaligny 15
		textscale .25
		visible 1
	}
	itemDef {
		name lsheads
		type ITEM_TYPE_LISTBOX
		feeder FEEDER_HEADS
		elementtype LISTBOX_IMAGE
		elementwidth 40
		elementheight 40
		horizontalscroll
		notselectable
		rect 10 170 400 56
		border 1
		bordersize 1
		visible 1
	}
	itemDef {
		name lsmaps
		type ITEM_TYPE_LISTBOX
		feeder FEEDER_ALLMAPS
		elementtype LISTBOX_TEXT
		elementwidth 120
		elementheight 16
		columns 2 2 100 20 110 60 10
		doubleclick { setcvar ui_lockstepDouble 1 ; conditionalopen ui_lockstepDouble player joinserver }
		rect 420 170 210 100
		textscale .2
		visible 1
	}
	itemDef { name lsclan type ITEM_TYPE_OWNERDRAW ownerdraw UI_CLANNAME rect 540 70 90 20 textscale .2 visible 1 }
	itemDef { name lsod0 type ITEM_TYPE_OWNERDRAW ownerdraw UI_NETSOURCE addColorRange 0 1 1 0 0 1 addColorRange 1 10 0 0 1 1 rect 10 280 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod1 type ITEM_TYPE_OWNERDRAW ownerdraw UI_NETFILTER rect 115 280 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod2 type ITEM_TYPE_OWNERDRAW ownerdraw UI_NETGAMETYPE rect 220 280 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod3 type ITEM_TYPE_OWNERDRAW ownerdraw UI_JOINGAMETYPE rect 325 280 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod4 type ITEM_TYPE_OWNERDRAW ownerdraw UI_BOTNAME rect 430 280 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod5 type ITEM_TYPE_OWNERDRAW ownerdraw UI_BOTSKILL rect 535 280 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod6 type ITEM_TYPE_OWNERDRAW ownerdraw UI_REDBLUE rect 10 318 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod7 type ITEM_TYPE_OWNERDRAW ownerdraw UI_CROSSHAIR rect 115 318 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod8 type ITEM_TYPE_OWNERDRAW ownerdraw UI_SELECTEDPLAYER rect 220 318 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod9 type ITEM_TYPE_OWNERDRAW ownerdraw UI_TIER rect 325 318 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod10 type ITEM_TYPE_OWNERDRAW ownerdraw UI_TIERMAP1 rect 430 318 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod11 type ITEM_TYPE_OWNERDRAW ownerdraw UI_TIERMAP2 rect 535 318 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod12 type ITEM_TYPE_OWNERDRAW ownerdraw UI_TIER_MAPNAME rect 10 356 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod13 type ITEM_TYPE_OWNERDRAW ownerdraw UI_TIER_GAMETYPE rect 115 356 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod14 type ITEM_TYPE_OWNERDRAW ownerdraw UI_PLAYERLOGO rect 220 356 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod15 type ITEM_TYPE_OWNERDRAW ownerdraw UI_OPPONENTLOGO rect 325 356 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod16 type ITEM_TYPE_OWNERDRAW ownerdraw UI_PLAYERLOGO_METAL rect 430 356 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod17 type ITEM_TYPE_OWNERDRAW ownerdraw UI_OPPONENTLOGO_METAL rect 535 356 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod18 type ITEM_TYPE_OWNERDRAW ownerdraw UI_PLAYERLOGO_NAME rect 10 394 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod19 type ITEM_TYPE_OWNERDRAW ownerdraw UI_OPPONENTLOGO_NAME rect 115 394 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod20 type ITEM_TYPE_OWNERDRAW ownerdraw UI_CLANLOGO rect 220 394 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod21 type ITEM_TYPE_OWNERDRAW ownerdraw UI_ALLMAPS_SELECTION rect 325 394 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod22 type ITEM_TYPE_OWNERDRAW ownerdraw UI_OPPONENT_NAME rect 430 394 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod23 type ITEM_TYPE_OWNERDRAW ownerdraw UI_KEYBINDSTATUS rect 535 394 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod24 type ITEM_TYPE_OWNERDRAW ownerdraw UI_GLINFO rect 10 432 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
	itemDef { name lsod25 type ITEM_TYPE_OWNERDRAW ownerdraw UI_OPPONENTMODEL rect 115 432 100 34 textscale .2 forecolor 1 1 1 1 visible 1 }
}
}
"#;

/// Parse errors: a bad number, an unknown item keyword, end of file in an
/// item.
const LOCKSTEP_BAD_MENU: &str = r#"{
menuDef {
	name "lockstep_bad"
	rect 0 0 notanumber 480
	itemDef { name bad1 nosuchkeyword 1 }
}
menuDef {
	name "lockstep_bad2"
	itemDef { name bad2 rect 0 0 10
"#;

/// The game tree: baseq3 and missionpack with links to the paks, a home
/// directory (under build/: the test process's scratch).
fn tree(base: &Path, mp: &Path) -> PathBuf {
    let r = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../build/mpui-lockstep/{}", std::process::id()));
    if r.exists() {
        return r;
    }
    std::fs::create_dir_all(r.join("baseq3")).unwrap();
    std::fs::create_dir_all(r.join("missionpack")).unwrap();
    std::fs::create_dir_all(r.join("home/missionpack")).unwrap();
    for i in 0..9 {
        let f = base.join(format!("pak{i}.pk3"));
        if f.exists() {
            std::os::unix::fs::symlink(&f, r.join(format!("baseq3/pak{i}.pk3"))).unwrap();
        }
    }
    std::os::unix::fs::symlink(mp.join("pak0.pk3"), r.join("missionpack/pak0.pk3")).unwrap();
    // demos and a mod, for the demo and mod lists
    std::fs::create_dir_all(r.join("home/missionpack/demos")).unwrap();
    for d in ["four", "a_very_long_demo_name_that_goes_on_and_on", "z"] {
        std::fs::write(r.join(format!("home/missionpack/demos/{d}.dm_68")), "x").unwrap();
    }
    std::fs::create_dir_all(r.join("home/mymod")).unwrap();
    std::fs::write(r.join("home/mymod/description.txt"), "My ^1Test^7 Mod").unwrap();
    std::fs::write(r.join("home/mymod/zz.pk3"), "").unwrap();
    std::fs::create_dir_all(r.join("home/missionpack/ui")).unwrap();
    std::fs::write(r.join("home/missionpack/ui/lockstep.txt"), LOCKSTEP_MENUS).unwrap();
    std::fs::write(r.join("home/missionpack/ui/lockstep.menu"), LOCKSTEP_MENU).unwrap();
    std::fs::write(r.join("home/missionpack/ui/lockstep_bad.menu"), LOCKSTEP_BAD_MENU).unwrap();
    r
}

unsafe fn qset(name: &str, value: &str) {
    let n = CString::new(name).unwrap();
    let v = CString::new(value).unwrap();
    qcommon::cvar::Cvar_Set(n.as_ptr(), v.as_ptr());
}

/// qcommon's cvars, commands and file system over the paks, game
/// missionpack.
unsafe fn engine_up(base: &Path, mp: &Path) -> PathBuf {
    qcommon::cvar::reset_for_tests();
    qcommon::cmd::reset_for_tests();
    qcommon::cmd::Cbuf_Init();
    qcommon::cmd::Cmd_Init();
    qcommon::cvar::Cvar_Init();
    qcommon::files::reset_for_tests();
    let r = tree(base, mp);
    let _ = host::HOME_PATH.set(r.join("home"));
    let _ = host::BASE_PATH.set(r.clone());
    qset("fs_basepath", r.to_str().unwrap());
    qset("fs_homepath", r.join("home").to_str().unwrap());
    qset("fs_game", "missionpack");
    qcommon::files::FS_InitFilesystem();
    r
}

// ------------------------------------------------------------ botlib

unsafe extern "C" fn bi_fopen(qpath: *const c_char, f: *mut c_int, mode: c_int) -> c_int {
    qcommon::files::FS_FOpenFileByMode(qpath, f, mode as qcommon::sys::fsMode_t)
}
unsafe extern "C" fn bi_read(buf: *mut c_void, len: c_int, f: c_int) -> c_int {
    qcommon::files::FS_Read2(buf, len, f)
}
unsafe extern "C" fn bi_close(f: c_int) {
    qcommon::files::FS_FCloseFile(f)
}
unsafe extern "C" fn bi_alloc(size: c_int) -> *mut c_void {
    extern "C" {
        fn calloc(n: usize, s: usize) -> *mut c_void;
    }
    calloc(1, size.max(1) as usize)
}
unsafe extern "C" fn bi_free(p: *mut c_void) {
    extern "C" {
        fn free(p: *mut c_void);
    }
    free(p)
}
unsafe extern "C" fn bi_avail() -> c_int {
    64 << 20
}
extern "C" {
    fn q3ru_mp_botlib_print(t: c_int, fmt: *mut c_char, ...);
}

/// q3botlib's imports for the precompiler (PC_* syscalls).
unsafe fn botlib_setup() {
    let mut b: q3botlib::types::botlib_import_t = std::mem::zeroed();
    b.Print = Some(q3ru_mp_botlib_print);
    b.FS_FOpenFile = Some(std::mem::transmute(bi_fopen as unsafe extern "C" fn(*const c_char, *mut c_int, c_int) -> c_int));
    b.FS_Read = Some(std::mem::transmute(bi_read as unsafe extern "C" fn(*mut c_void, c_int, c_int) -> c_int));
    b.FS_FCloseFile = Some(std::mem::transmute(bi_close as unsafe extern "C" fn(c_int)));
    b.GetMemory = Some(bi_alloc);
    b.HunkAlloc = Some(bi_alloc);
    b.FreeMemory = Some(bi_free);
    b.AvailableMemory = Some(bi_avail);
    // through q3botlib's C-table adapter
    let b: &'static q3botlib::c_abi::CImport = Box::leak(Box::new(q3botlib::c_abi::CImport(b)));
    q3botlib::be_interface::GetBotLibAPI(q3botlib::types::BOTLIB_API_VERSION, b).expect("GetBotLibAPI");
}

// ---------------------------------------------------------- crashes

/// The C variables the Rust module has no counterpart of (State's keys):
/// q3shared's q_shared.c port, whose statics are its own (and com_token is
/// a byte longer), bytedirs, which the C declares without a size, the
/// q_math.c colour tables q3shared no longer has (nothing used them; they
/// are constant), the C's
/// ub_scratch (ub-patches), and the buffers of PC_SourceError /
/// PC_SourceWarning, which the port keeps in their va_list halves
/// (pc_source_*_v), what the port deleted as dead code (eventnames,
/// m_entersound, newUI, UI_Refresh's frameCount and startTime), and
/// q_shared.c's com_parsename, which nothing the module calls uses, so
/// the linker leaves q3shared's out of the test. `State::check_unmatched`
/// fails when the list grows.
const UNMATCHED: &[&str] = &[
    "bytedirs",
    "colorBlue",
    "colorCyan",
    "colorDkGrey",
    "colorGreen",
    "colorLtGrey",
    "colorMagenta",
    "colorYellow",
    "eventnames",
    "frameCount",
    "m_entersound",
    "newUI",
    "q_shared::com_parsename",
    "startTime",
    "q_shared::COM_ParseError::string",
    "q_shared::COM_ParseWarning::string",
    "q_shared::Info_ValueForKey::value",
    "q_shared::Info_ValueForKey::valueindex",
    "q_shared::com_token",
    "q_shared::va::index",
    "q_shared::va::string",
    "ui_main::ub_scratch",
    "ui_shared::PC_SourceError::string",
    "ui_shared::PC_SourceWarning::string",
];

static mut IN_CALL: bool = false;
static mut CRASH: Option<(i32, usize)> = None;

unsafe extern "C" fn on_crash(sig: c_int, pc: usize) -> c_int {
    if !IN_CALL || host::CURRENT.is_null() {
        return 0;
    }
    CRASH = Some((sig, pc));
    1
}

// ------------------------------------------------------------- the case

const MAPS: &[&str] = &[
    "mpteam1", "mpteam2", "mpteam3", "mpteam4", "mpteam5", "mpteam6", "mpterra1", "mpterra2", "mpterra3", "mpq3ctf1",
    "mpq3tourney6", "mpctf1", "q3dm6", "q3dm17", "nosuchmap",
];

const NAMES: &[&str] = &[
    "Sarge", "^1Red^7Baron", "Visor", "Anarki", "James", "a_very_long_player_name_indeed_yes", "Janet", "", "Lily",
    "^^Weird^", "Fritzkrieg", "Pi",
];

const MODELS: &[&str] =
    &["james", "janet/blue", "sarge", "visor/red", "nosuch/model", "major/daemia", "*james", "lily/default", "fritzkrieg"];

fn fake_server(rng: &mut Rng, k: usize, local: bool) -> FakeServer {
    let adr = if local { format!("192.168.0.{}:{}", k + 2, 27960 + (k % 3) as i32) } else { format!("10.{}.{}.7:27960", k / 200, k % 200) };
    let ping = if rng.chance(0.85) { Some(rng.range(5, 999)) } else { None };
    let host = match rng.below(5) {
        0 => format!("^3Server ^1{k}^7 with a very long hostname that never ends"),
        1 => String::new(),
        _ => format!("srv{k}"),
    };
    let info = format!(
        "\\hostname\\{host}\\mapname\\{}\\clients\\{}\\sv_maxclients\\{}\\gametype\\{}\\nettype\\{}\\minping\\{}\\maxping\\{}\\game\\{}\\punkbuster\\{}\\protocol\\68",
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
    cv("cl_paused", "0".into(), CVAR_ROM);
    cv("protocol", "68".into(), CVAR_SERVERINFO | CVAR_ROM);
    cv("fs_game", "missionpack".into(), CVAR_INIT | CVAR_SYSTEMINFO);
    cv("cl_maxPing", rng.pick(&["800", "50", "300"]).to_string(), CVAR_ARCHIVE);
    cv("r_mode", rng.range(-1, 11).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("r_fullscreen", rng.range(0, 1).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("r_colorbits", rng.pick(&["0", "16", "32"]).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("r_texturebits", rng.pick(&["0", "16", "32"]).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("r_picmip", rng.range(0, 3).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("r_vertexLight", rng.range(0, 1).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("r_lodbias", rng.range(0, 2).to_string(), CVAR_ARCHIVE);
    cv("r_texturemode", rng.pick(&["GL_LINEAR_MIPMAP_NEAREST", "GL_LINEAR_MIPMAP_LINEAR"]).to_string(), CVAR_ARCHIVE);
    cv("r_gamma", rng.pick(&["1", "1.5", "0.7"]).to_string(), CVAR_ARCHIVE);
    cv("s_volume", rng.pick(&["0.8", "0", "1", "0.33"]).to_string(), CVAR_ARCHIVE);
    cv("s_musicvolume", rng.pick(&["0.25", "0", "1"]).to_string(), CVAR_ARCHIVE);
    cv("rate", rng.pick(&["3000", "4000", "5000", "25000", "1"]).to_string(), CVAR_ARCHIVE | CVAR_USERINFO);
    cv("sensitivity", rng.pick(&["5", "2.5", "30"]).to_string(), CVAR_ARCHIVE);
    cv("name", rng.pick(NAMES).to_string(), CVAR_USERINFO | CVAR_ARCHIVE);
    cv("model", rng.pick(MODELS).to_string(), CVAR_USERINFO | CVAR_ARCHIVE);
    cv("headmodel", rng.pick(MODELS).to_string(), CVAR_USERINFO | CVAR_ARCHIVE);
    cv("team_model", rng.pick(MODELS).to_string(), CVAR_USERINFO | CVAR_ARCHIVE);
    cv("team_headmodel", rng.pick(MODELS).to_string(), CVAR_USERINFO | CVAR_ARCHIVE);
    cv("color1", rng.range(0, 8).to_string(), CVAR_USERINFO | CVAR_ARCHIVE);
    cv("handicap", rng.pick(&["100", "50", "5", "abc"]).to_string(), CVAR_USERINFO | CVAR_ARCHIVE);
    cv("com_hunkmegs", "64".into(), CVAR_ARCHIVE | CVAR_LATCH);
    cv("sv_pure", rng.range(0, 1).to_string(), CVAR_SYSTEMINFO);
    cv("dedicated", "0".into(), CVAR_LATCH);
    cv("g_gametype", rng.range(0, 7).to_string(), CVAR_SERVERINFO | CVAR_LATCH);
    cv("sv_maxclients", rng.range(1, 16).to_string(), CVAR_SERVERINFO | CVAR_LATCH);
    cv("cl_punkbuster", rng.range(0, 1).to_string(), CVAR_ARCHIVE);
    cv("sv_hostname", "noname".into(), CVAR_SERVERINFO | CVAR_ARCHIVE);
    if rng.chance(0.3) {
        // the test's own menus (LOCKSTEP_MENUS) from the start
        cv("ui_menuFiles", "ui/lockstep.txt".into(), CVAR_ARCHIVE);
    }
    cv("com_buildscript", "0".into(), 0);
    if rng.chance(0.6) {
        // the ui's own archived cvars as a player leaves them
        cv("ui_netSource", rng.range(0, 3).to_string(), CVAR_ARCHIVE);
        cv("ui_gameType", rng.range(0, 6).to_string(), CVAR_ARCHIVE);
        cv("ui_netGameType", rng.range(0, 6).to_string(), CVAR_ARCHIVE);
        cv("ui_actualNetGameType", rng.range(0, 7).to_string(), CVAR_ARCHIVE);
        cv("ui_joinGameType", rng.range(0, 6).to_string(), CVAR_ARCHIVE);
        cv("ui_currentMap", rng.range(0, 20).to_string(), CVAR_ARCHIVE);
        cv("ui_currentNetMap", rng.range(0, 20).to_string(), CVAR_ARCHIVE);
        cv("ui_mapIndex", rng.range(0, 20).to_string(), CVAR_ARCHIVE);
        cv("ui_browserShowFull", rng.range(0, 1).to_string(), CVAR_ARCHIVE);
        cv("ui_browserShowEmpty", rng.range(0, 1).to_string(), CVAR_ARCHIVE);
        cv("ui_serverStatusTimeOut", rng.pick(&["7000", "100"]).to_string(), CVAR_ARCHIVE);
        cv("ui_teamName", rng.pick(&["Pagans", "Stroggs", "Nosuch", "Crusaders"]).to_string(), CVAR_ARCHIVE);
        cv("ui_opponentName", rng.pick(&["Stroggs", "Pagans", "Intruders"]).to_string(), CVAR_ARCHIVE);
        cv("ui_findPlayer", rng.pick(&["Sarge", "", "Visor", "ab"]).to_string(), CVAR_ARCHIVE);
        cv("ui_lastServerRefresh_0", "".into(), CVAR_ARCHIVE);
        cv("ui_new", rng.range(0, 1).to_string(), CVAR_TEMP);
        cv("ui_debug", rng.range(0, 1).to_string(), CVAR_TEMP);
        cv("ui_selectedPlayer", rng.range(0, 3).to_string(), CVAR_ARCHIVE);
        cv("g_spSkill", rng.range(1, 5).to_string(), CVAR_ARCHIVE | CVAR_LATCH);
        cv("ui_recordSPDemo", rng.range(0, 1).to_string(), CVAR_ARCHIVE);
        cv("cg_brassTime", rng.pick(&["2500", "0"]).to_string(), CVAR_ARCHIVE);
        cv("cg_drawCrosshair", rng.range(0, 10).to_string(), CVAR_ARCHIVE);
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
        (b'1' as i32, "weapon 1".into()),
        (b'2' as i32, "weapon 2".into()),
        (key("K_MWHEELUP"), "weapprev".into()),
        (key("K_MWHEELDOWN"), "weapnext".into()),
        (key("K_TAB"), "+scores".into()),
        (b't' as i32, "messagemode".into()),
        (key("K_F11"), "screenshot".into()),
        (key("K_SHIFT"), "+speed".into()),
        (b'`' as i32, "toggleconsole".into()),
        (key("K_F1"), "vote yes".into()),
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

/// The visible menus' visible items in the C module (rectangles, the
/// focused menu's first), and the cursor.
struct Screen {
    items: Vec<(f32, f32, f32, f32)>,
    focused: usize,
    cursor: (i32, i32),
}

unsafe fn screen(st: &State, c: &Native) -> Option<Screen> {
    let t = &st.types;
    let menus = t.var("Menus");
    let count = t.var("menuCount");
    let n = *((c.bias + count.addr as usize) as *const i32);
    let mt = t.elem(menus.ty);
    let msize = t.size(mt) as usize;
    let (win, wt) = t.field(mt, "window");
    let (rect, _) = t.field(wt, "rect");
    let (flags, _) = t.field(wt, "flags");
    let (ic, _) = t.field(mt, "itemCount");
    let (its, _) = t.field(mt, "items");
    let wvis = 4; // WINDOW_VISIBLE
    let whasfocus = 2;
    let mut focused = Vec::new();
    let mut other = Vec::new();
    for i in 0..n.clamp(0, 64) as usize {
        let m = c.bias + menus.addr as usize + i * msize;
        let mf = *((m + (win + flags) as usize) as *const i32);
        if mf & wvis == 0 {
            continue;
        }
        let cnt = *((m + ic as usize) as *const i32);
        for k in 0..cnt.clamp(0, 96) as usize {
            let p = *((m + its as usize + k * 8) as *const usize);
            if p == 0 || !c.contains(p) {
                continue;
            }
            // itemDef_t starts with its windowDef_t
            let f = *((p + flags as usize) as *const i32);
            if f & wvis == 0 {
                continue;
            }
            let r = |o: u64| *((p + (rect + o) as usize) as *const f32);
            let it = (r(0), r(4), r(8), r(12));
            if mf & whasfocus != 0 {
                focused.push(it);
            } else {
                other.push(it);
            }
        }
    }
    let uiinfo = t.var("uiInfo");
    let (dc, dct) = t.field(uiinfo.ty, "uiDC");
    let (cx, _) = t.field(dct, "cursorx");
    let (cy, _) = t.field(dct, "cursory");
    let base = c.bias + uiinfo.addr as usize + dc as usize;
    let cursor = (*((base + cx as usize) as *const i32), *((base + cy as usize) as *const i32));
    let nf = focused.len();
    focused.extend(other);
    Some(Screen { items: focused, focused: nf, cursor })
}

fn console_command(rng: &mut Rng) -> Vec<String> {
    let c = *rng.pick(&[
        "ui_test", "ui_report", "ui_load", "remapShader", "postgame", "postgame", "ui_cache", "ui_teamOrders", "ui_cdkey",
        "UI_REPORT", "nosuchcommand", "",
    ]);
    let mut v = vec![c.to_string()];
    match c {
        "remapShader" => {
            for _ in 0..rng.range(0, 3) {
                v.push(rng.pick(&["textures/a", "ui/assets/fight", "x"]).to_string());
            }
        }
        "postgame" => {
            for _ in 0..rng.range(0, 6) {
                v.push(rng.range(-3, 300).to_string());
            }
        }
        _ => {}
    }
    v
}

fn in_game(rng: &mut Rng) -> Act {
    let mut cs = Vec::new();
    let gt = rng.range(0, 7);
    let maxc = rng.range(2, 12);
    let map = rng.pick(MAPS).to_string();
    cs.push((
        CS_SERVERINFO,
        format!(
            "\\g_gametype\\{gt}\\sv_maxclients\\{maxc}\\mapname\\{map}\\sv_hostname\\test\\fraglimit\\{}\\timelimit\\{}\\capturelimit\\{}",
            rng.range(0, 30),
            rng.range(0, 20),
            rng.range(0, 8)
        ),
    ));
    cs.push((CS_SYSTEMINFO, format!("\\sv_serverid\\{}\\sv_cheats\\0\\sv_pure\\1", rng.range(1, 99999))));
    let me = rng.range(0, maxc - 1);
    for i in 0..maxc {
        if i != me && rng.chance(0.4) {
            continue;
        }
        let mut s = format!(
            "n\\{}\\t\\{}\\model\\{}\\hmodel\\{}\\c1\\{}",
            rng.pick(NAMES),
            rng.range(0, 3),
            rng.pick(MODELS),
            rng.pick(MODELS),
            rng.range(0, 9)
        );
        if i != me && rng.chance(0.6) {
            s += &format!("\\skill\\{}", rng.range(1, 5));
        }
        cs.push((CS_PLAYERS + i as usize, s));
    }
    // CS_TEAMVOTE..., the cgame's: none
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
    if r < 300 {
        return Act::Refresh(*rng.pick(&[1, 16, 16, 33, 50, 100, 250, 1000]));
    }
    if r < 600 {
        // onto an item of a menu on screen (mostly the focused one's), and
        // click (or press a key on it)
        if let Some(s) = screen(st, c) {
            if !s.items.is_empty() {
                let i = if s.focused > 0 && rng.chance(0.85) { rng.below(s.focused as u64) } else { rng.below(s.items.len() as u64) };
                let (x, y, w, hh) = s.items[i as usize];
                let px = (x + (w.max(0.0) * rng.below(1000) as f32 / 1000.0)) as i32;
                let py = (y + (hh.max(0.0) * rng.below(1000) as f32 / 1000.0)) as i32;
                let k = if rng.chance(0.75) {
                    key("K_MOUSE1")
                } else {
                    key(rng.pick(&["K_ENTER", "K_LEFTARROW", "K_RIGHTARROW", "K_MOUSE2", "K_UPARROW", "K_DOWNARROW"]))
                };
                // (a stack: the last pushed is next)
                mouse_queue.push(Act::Refresh(16));
                mouse_queue.push(Act::Key(k, false));
                if k == key("K_MOUSE1") && rng.chance(0.3) {
                    // held and dragged: a slider's or a list's thumb, a
                    // list's arrows scrolling on their own (Item_StartCapture)
                    mouse_queue.push(Act::Refresh(*rng.pick(&[16, 250, 1000])));
                    mouse_queue.push(Act::Mouse(rng.range(-120, 120), rng.range(-60, 60)));
                    mouse_queue.push(Act::Refresh(*rng.pick(&[16, 100, 600])));
                }
                mouse_queue.push(Act::Key(k, true));
                mouse_queue.push(Act::Refresh(16));
                return Act::Mouse(px - s.cursor.0, py - s.cursor.1);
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
        let ch = *rng.pick(&[b'a', b'Z', b'1', b'0', b'.', b':', b' ', b'^', b'7', b'\\', b'"', b';', b'q', b'~', 0xe9, 8, 127, 3, 1, 22, 24]);
        return Act::Char(ch as i32);
    }
    if r < 920 {
        return Act::Mouse(rng.range(-80, 80), rng.range(-60, 60));
    }
    if r < 935 {
        return Act::Console(console_command(rng));
    }
    if r < 952 {
        let m = *rng.pick(&[0, 1, 1, 1, 2, 2, 3, 4, 5, 5, 6, 6, 99]);
        if m == 2 && conn != CA_ACTIVE {
            return in_game(rng);
        }
        return Act::SetMenu(m);
    }
    if r < 962 {
        return in_game(rng);
    }
    if r < 968 {
        return Act::Disconnect;
    }
    if r < 978 {
        let s = *rng.pick(&[CA_CONNECTING, CA_CHALLENGING, CA_CONNECTED, CA_LOADING, CA_PRIMED, CA_AUTHORIZING]);
        return Act::ConnectScreen(s, rng.range(0, 1));
    }
    if r < 982 {
        return Act::Restart;
    }
    if r < 990 {
        return if rng.chance(0.5) { Act::IsFullscreen } else { Act::HasUniqueCdKey };
    }
    let (n, v) = *rng.pick(&[
        ("sv_running", "1"),
        ("sv_running", "0"),
        ("g_gametype", "4"),
        ("ui_netSource", "0"),
        ("ui_netSource", "2"),
        ("ui_netSource", "3"),
        ("ui_gameType", "3"),
        ("ui_netGameType", "1"),
        ("ui_currentMap", "50"),
        ("cl_paused", "1"),
        ("cl_downloadName", "maps/x.pk3"),
        ("cl_downloadSize", "100000"),
        ("cl_downloadCount", "5000"),
        ("cl_downloadTime", "1"),
        ("com_errorMessage", "Server disconnected"),
        ("ui_menuFiles", "nosuch.txt"),
        ("ui_menuFiles", "ui/menus.txt"),
        ("ui_menuFiles", "ui/lockstep.txt"),
        ("ui_singlePlayerActive", "1"),
        ("ui_scoreAccuracy", "77"),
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
            for e in &c[from..i] {
                s += &format!("    = {}\n", e.show());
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
            // compared: the signal (and every call before it), not the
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
            let at = pool_offset(&field).and_then(|o| pool_item(st, &p.c.part, o)).map(|w| format!("\n  that is {w}")).unwrap_or_default();
            panic!("{what}: the state differs after {}:\n  {field}{at}\n  C:    {x}\n  Rust: {y}", calls.join(", "));
        }
    }
}

/// "ui_shared::memoryPool[N] ..." -> N
fn pool_offset(field: &str) -> Option<u64> {
    let r = field.strip_prefix("ui_shared::memoryPool[")?;
    r[..r.find(']')?].parse().ok()
}

/// The menu item (and its field) or item type data the C module's pool
/// offset o is in: "Menus[3] \"main\" item 5 \"lsimage\" .window.rect.x".
unsafe fn pool_item(st: &State, c: &Native, o: u64) -> Option<String> {
    let t = &st.types;
    let pool = c.bias + t.var("ui_shared::memoryPool").addr as usize;
    let addr = pool + o as usize;
    let menus = t.var("Menus");
    let n = *((c.bias + t.var("menuCount").addr as usize) as *const i32);
    let mt = t.elem(menus.ty);
    let msize = t.size(mt) as usize;
    let (win, wt) = t.field(mt, "window");
    let (name, _) = t.field(wt, "name");
    let (ic, _) = t.field(mt, "itemCount");
    let (its, itt) = t.field(mt, "items");
    let it = t.pointee(t.elem(itt));
    let isize = t.size(it) as usize;
    let (td, _) = t.field(it, "typeData");
    let s = |p: usize| if p != 0 && c.contains(p) { state::show_bytes(&read_cstr(p)) } else { "?".into() };
    for i in 0..n.clamp(0, 64) as usize {
        let m = c.bias + menus.addr as usize + i * msize;
        let mname = s(*((m + (win + name) as usize) as *const usize));
        let cnt = *((m + ic as usize) as *const i32);
        for k in 0..cnt.clamp(0, 96) as usize {
            let p = *((m + its as usize + k * 8) as *const usize);
            if p == 0 {
                continue;
            }
            let iname = s(*((p + (win + name) as usize) as *const usize));
            if addr >= p && addr < p + isize {
                let (path, _) = t.path_at(it, (addr - p) as u64);
                return Some(format!("Menus[{i}] \"{mname}\" item {k} \"{iname}\" {path}"));
            }
            let d = *((p + td as usize) as *const usize);
            if d != 0 && addr >= d && addr < d + 1024 {
                return Some(format!("Menus[{i}] \"{mname}\" item {k} \"{iname}\" typeData+{}", addr - d));
            }
        }
    }
    None
}

unsafe fn read_cstr(p: usize) -> Vec<u8> {
    let mut v = Vec::new();
    while v.len() < 64 && *((p + v.len()) as *const u8) != 0 {
        v.push(*((p + v.len()) as *const u8));
    }
    v
}

#[test]
fn lockstep_mp() {
    q3ref_ui::select_target("mpui");
    let Some((base, mpd)) = paks_dirs() else {
        eprintln!("baseq3 and missionpack pak0.pk3 not found (Q3H_PAKS): lockstep_mp skipped");
        return;
    };
    let env = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let seed = env("LOCKSTEP_SEED", 1);
    let cases = env("LOCKSTEP_CASES", if cfg!(debug_assertions) { 2 } else { 6 });
    let steps = env("LOCKSTEP_STEPS", if cfg!(debug_assertions) { 300 } else { 2500 });
    let only = std::env::var("LOCKSTEP_CASE").ok().and_then(|v| v.parse::<u64>().ok());
    let mode = state::StateMode::from_env();
    let per_call = mode == state::StateMode::Call;
    let at_ends = mode != state::StateMode::Off;
    let verbose = env("LOCKSTEP_VERBOSE", 0);
    unsafe {
        let root = engine_up(&base, &mpd);
        botlib_setup();
        host_mp::install();
        q3ref_ui::q3ru_set_handler(host::handler);
        q3ref_ui::q3ru_catch_crashes(on_crash);
        let cmod = Native::load("c", q3ref_ui::c_module_path());
        let rmod = if q3ref_ui::c_against_c() {
            Native::load("rust", q3ref_ui::c_module_path())
        } else {
            use q3ui_mp as r;
            // a constant the code folds, so the linker would leave it out
            std::hint::black_box(&raw const q3ui_mp::bg_misc::bg_numItems);
            Native::rust("rust", "q3ui_mp", std::mem::transmute(r::vmMain as *const ()), std::mem::transmute(r::dllEntry as *const ()), &cmod)
        };
        let types = dwarf::Types::read(&cmod.module.path);
        let st = State::new(types, &cmod, &rmod);
        eprintln!(
            "lockstep_mp: {} variables and {} pools compared, {} C variables without a Rust counterpart: {:?}",
            st.vars.len(),
            st.pools.len(),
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
        let _ = std::fs::remove_dir_all(&root);
    }
}
