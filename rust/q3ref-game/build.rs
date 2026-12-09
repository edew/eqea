// Builds id's game module from upstream/code/game, patched with the
// fork's changes (upstream-patches/*.patch for the files in code/game, and
// upstream-patches/qagame/*.patch), as the reference the Rust port in
// q3game is compared with:
//
// - OUT_DIR/qagame_baseq3.so and OUT_DIR/qagame_missionpack.so: the whole
//   native module, built as CMakeLists.txt builds it (gnu90, -O2, signed
//   char, -fwrapv, -fcommon), for the tests to dlopen;
// - the layout tables (src/layout.c): sizeof and offsetof of every struct
//   in the headers, once without and once with MISSIONPACK.
use std::path::{Path, PathBuf};
use std::process::Command;

const GAME: &[&str] = &[
    "ai_chat.c", "ai_cmd.c", "ai_dmnet.c", "ai_dmq3.c", "ai_main.c", "ai_team.c", "ai_vcmd.c",
    "g_active.c", "g_arenas.c", "g_bot.c", "g_client.c", "g_cmds.c", "g_combat.c", "g_items.c",
    "g_main.c", "g_mem.c", "g_misc.c", "g_missile.c", "g_mover.c", "g_session.c", "g_spawn.c",
    "g_svcmds.c", "g_syscalls.c", "g_target.c", "g_team.c", "g_trigger.c", "g_utils.c", "g_weapon.c",
    "bg_misc.c", "bg_pmove.c", "bg_slidemove.c", "q_math.c", "q_shared.c",
];

fn patches(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "patch"))
        .collect();
    v.sort();
    v
}

/// The file a patch changes ("+++ b/code/game/x.c" -> "code/game/x.c")
fn target(p: &Path) -> String {
    let t = std::fs::read_to_string(p).unwrap();
    let l = t.lines().find(|l| l.starts_with("+++ ")).unwrap();
    l[4..].split_whitespace().next().unwrap().trim_start_matches("b/").to_string()
}

fn oracle(out: &Path) -> PathBuf {
    let root = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let up = root.join("upstream");
    if !up.join("code/game/g_main.c").exists() {
        panic!("upstream/ is missing: the C reference needs the submodule (git submodule update --init)");
    }
    let o = out.join("oracle");
    if o.exists() {
        std::fs::remove_dir_all(&o).unwrap();
    }
    std::fs::create_dir_all(o.join("code/game")).unwrap();
    std::fs::create_dir_all(o.join("ui")).unwrap();
    for e in std::fs::read_dir(up.join("code/game")).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "c" || x == "h") {
            std::fs::copy(&p, o.join("code/game").join(p.file_name().unwrap())).unwrap();
        }
    }
    // ai_dmq3.c and g_cmds.c include "../../ui/menudef.h"
    std::fs::copy(up.join("ui/menudef.h"), o.join("ui/menudef.h")).unwrap();
    println!("cargo:rerun-if-changed={}", up.join("code/game").display());
    let pdir = root.join("upstream-patches");
    println!("cargo:rerun-if-changed={}", pdir.display());
    println!("cargo:rerun-if-changed={}", pdir.join("qagame").display());
    let mut list: Vec<PathBuf> = patches(&pdir).into_iter().filter(|p| target(p).starts_with("code/game/")).collect();
    list.extend(patches(&pdir.join("qagame")));
    // Then the oracle's own fixes for undefined behaviour in id's C, each
    // the nearest defined behaviour the port also takes, so the
    // comparisons can run past them (see ub-patches/)
    let ub = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("ub-patches");
    println!("cargo:rerun-if-changed={}", ub.display());
    list.extend(patches(&ub));
    for p in &list {
        println!("cargo:rerun-if-changed={}", p.display());
        let st = Command::new("patch")
            .args(["-p1", "--fuzz=0", "--batch", "--forward", "--no-backup-if-mismatch", "-s", "-d"])
            .arg(&o)
            .arg("-i")
            .arg(p)
            .status()
            .unwrap_or_else(|e| panic!("running patch (install GNU patch): {e}"));
        if !st.success() {
            panic!("{} does not apply to upstream/code", p.display());
        }
    }
    o.join("code/game")
}

fn flags(b: &mut cc::Build, game: &Path, mp: bool) {
    b.include(game)
        .flag("-std=gnu90")
        .flag("-fsigned-char")
        .flag("-fcommon")
        .flag("-fno-strict-aliasing")
        .flag("-fwrapv")
        .flag("-w")
        .opt_level(2)
        .pic(true)
        .define("NDEBUG", None);
    if mp {
        b.define("MISSIONPACK", None);
    }
}

fn main() {
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let game = oracle(&out);
    for (name, mp) in [("baseq3", false), ("missionpack", true)] {
        let objdir = out.join(format!("obj-{name}"));
        std::fs::create_dir_all(&objdir).unwrap();
        let mut b = cc::Build::new();
        flags(&mut b, &game, mp);
        b.out_dir(&objdir);
        for f in GAME {
            b.file(game.join(f));
        }
        let objs = b.compile_intermediates();
        let so = out.join(format!("qagame_{name}.so"));
        let cc = b.get_compiler();
        let st = Command::new(cc.path())
            .arg("-shared")
            .arg("-o")
            .arg(&so)
            .args(&objs)
            .arg("-lm")
            .status()
            .unwrap();
        assert!(st.success(), "linking {}", so.display());

        let mut l = cc::Build::new();
        flags(&mut l, &game, mp);
        l.out_dir(out.join(format!("layout-{name}")))
            .define("LAYOUT_FN", if mp { "ref_layout_missionpack" } else { "ref_layout_baseq3" })
            .file("src/layout.c")
            .compile(&format!("layout_{name}"));
    }
    cc::Build::new().file("src/syscall.c").file("src/crash.c").file("src/botimport.c").flag("-w").compile("q3rg_syscall");
    println!("cargo:rerun-if-changed=src/syscall.c");
    println!("cargo:rerun-if-changed=src/crash.c");
    println!("cargo:rerun-if-changed=src/botimport.c");
    println!("cargo:rustc-env=Q3REF_GAME_DIR={}", out.display());
    println!("cargo:rerun-if-changed=src/layout.c");
}
