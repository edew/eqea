// Builds id's q3_ui module from upstream/code/q3_ui, patched with the
// fork's changes (upstream-patches/*.patch for the files the module
// compiles, and upstream-patches/q3_ui/*.patch), as the reference the Rust
// port in q3ui is compared with:
//
// - OUT_DIR/ui_baseq3.so: the whole native module, built as CMakeLists.txt
//   built it before the port (the 40 files of code/q3_ui, code/ui/ui_syscalls.c,
//   code/game/bg_misc.c, q_shared.c and q_math.c; gnu90, -O2, signed char,
//   -fwrapv, -fcommon), with -g: the lockstep test reads the types of its
//   globals from the DWARF, for the tests to dlopen;
// - OUT_DIR/ui_missionpack.so: missionpack's ui the same way (the 6 files
//   of code/ui with MISSIONPACK, ui_syscalls.c, bg_misc.c, q_shared.c,
//   q_math.c; upstream-patches/mpui), for the port in q3ui-mp;
// - OUT_DIR/oracle: the patched sources (the lockstep reads the
//   C there, to find the functions gcc folds into one).
use std::path::{Path, PathBuf};
use std::process::Command;

/// q_shared.c's fix (Info_RemoveKey's overlapping strcpy), shared with the
/// game oracle, which compiles the same q_shared.c
const UB_Q_SHARED: &str = "../q3ref-game/ub-patches/01-game-q_shared.c.patch";

pub const Q3UI: &[&str] = &[
    "ui_addbots", "ui_atoms", "ui_cdkey", "ui_cinematics", "ui_confirm", "ui_connect", "ui_controls2",
    "ui_credits", "ui_demo2", "ui_display", "ui_gameinfo", "ui_ingame", "ui_loadconfig", "ui_main", "ui_menu",
    "ui_mfield", "ui_mods", "ui_network", "ui_options", "ui_playermodel", "ui_players", "ui_playersettings",
    "ui_preferences", "ui_qmenu", "ui_removebots", "ui_saveconfig", "ui_serverinfo", "ui_servers2", "ui_setup",
    "ui_sound", "ui_sparena", "ui_specifyserver", "ui_splevel", "ui_sppostgame", "ui_spreset", "ui_spskill",
    "ui_startserver", "ui_team", "ui_teamorders", "ui_video",
];

/// missionpack's ui (code/ui), as CMakeLists.txt's MPUI was
pub const MPUI: &[&str] = &["ui_main", "ui_atoms", "ui_gameinfo", "ui_players", "ui_shared", "ui_util"];

/// code/{q3_ui,ui,game,cgame}'s C and headers, and ui/menudef.h
/// (code/ui/ui_shared.h includes "../../ui/menudef.h")
fn oracle(out: &Path) -> PathBuf {
    let keep = |f: &str| {
        f == "ui/menudef.h"
            || ["code/q3_ui/", "code/ui/", "code/game/", "code/cgame/"].iter().any(|d| {
                f.strip_prefix(d).is_some_and(|f| f.ends_with(".c") || f.ends_with(".h"))
            })
    };
    let own: Vec<&str> = MODULES.iter().map(|m| m.patches).collect();
    // then the oracle's own fixes for undefined behaviour in id's C, each
    // the nearest defined behaviour the port also takes, so the comparisons
    // can run past them (ub-patches/, and q3ref-game's for q_shared.c's
    // overlapping strcpy in Info_RemoveKey, which glibc garbles)
    q3headers::oracle(out, keep, &own, &[UB_Q_SHARED, "ub-patches"])
}

/// One C module the crate builds: OUT_DIR/<so>, from code/<dir>/<files>.c
/// plus `common` (paths under code/). The patched tree is one for all
/// modules: upstream-patches/<patches>/ of every module go on top of the
/// shared ones, so a file two modules compile (ui/ui_syscalls.c) is patched
/// in one place only. A second module (say missionpack's code/ui) is one
/// more entry in MODULES.
struct Oracle {
    so: &'static str,
    dir: &'static str,
    patches: &'static str,
    files: &'static [&'static str],
    common: &'static [&'static str],
    defines: &'static [&'static str],
}

const MODULES: &[Oracle] = &[Oracle {
    so: "ui_baseq3.so",
    dir: "q3_ui",
    patches: "q3_ui",
    files: Q3UI,
    common: &["ui/ui_syscalls.c", "game/bg_misc.c", "game/q_shared.c", "game/q_math.c"],
    defines: &[],
}, Oracle {
    so: "ui_missionpack.so",
    dir: "ui",
    patches: "mpui",
    files: MPUI,
    common: &["ui/ui_syscalls.c", "game/bg_misc.c", "game/q_shared.c", "game/q_math.c"],
    defines: &["MISSIONPACK"],
}];

fn build(out: &Path, code: &Path, m: &Oracle) {
    let mut b = cc::Build::new();
    b.include(code.join(m.dir))
        .flag("-std=gnu90")
        .flag("-fsigned-char")
        .flag("-fcommon")
        .flag("-fno-strict-aliasing")
        .flag("-fwrapv")
        .flag("-w")
        .flag("-g")
        .opt_level(2)
        .pic(true)
        .define("NDEBUG", None)
        .out_dir(out.join("obj").join(m.dir));
    for d in m.defines {
        b.define(d, None);
    }
    for f in m.files {
        b.file(code.join(m.dir).join(format!("{f}.c")));
    }
    for f in m.common {
        b.file(code.join(f));
    }
    let objs = b.compile_intermediates();
    let so = out.join(m.so);
    let st = Command::new(b.get_compiler().path())
        .arg("-shared")
        .arg("-o")
        .arg(&so)
        .args(&objs)
        .arg("-lm")
        .status()
        .unwrap();
    assert!(st.success(), "linking {}", so.display());
}

fn main() {
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let code = oracle(&out);
    for m in MODULES {
        build(&out, &code, m);
    }

    cc::Build::new().file("src/syscall.c").file("src/crash.c").file("src/botprint.c").flag("-w").compile("q3ru_syscall");
    println!("cargo:rerun-if-changed=src/syscall.c");
    println!("cargo:rerun-if-changed=src/crash.c");
    println!("cargo:rerun-if-changed=src/botprint.c");
    println!("cargo:rustc-env=Q3REF_UI_DIR={}", out.display());
}
