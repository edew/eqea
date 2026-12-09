// Builds id's cgame module from upstream/code/cgame (with code/game's bg_*,
// q_shared and q_math, and for missionpack code/ui/ui_shared.c), patched
// with the fork's changes (upstream-patches/*.patch for the files in
// code/game, code/cgame and code/ui, and upstream-patches/cgame/*.patch), as
// the reference the Rust port in q3cgame is compared with:
//
// - OUT_DIR/cgame_baseq3.so and OUT_DIR/cgame_missionpack.so: the whole
//   native module, built as CMakeLists.txt builds it (gnu90, -O2, signed
//   char, -fwrapv, -fcommon), for the tests to dlopen;
// - the layout tables (src/layout.c): sizeof and offsetof of every struct
//   in the cgame headers, once without and once with MISSIONPACK.
//
// After the fork's patches every file the module is built from that the
// tree still has (code/cgame, code/ui, code/game, ui/menudef.h) must be
// byte for byte the tree's: the build fails otherwise. Then the oracle's own
// fixes for undefined behaviour in id's C (ub-patches/) are applied.
use std::path::{Path, PathBuf};
use std::process::Command;

const CGAME: &[&str] = &[
    "cg_consolecmds.c", "cg_draw.c", "cg_drawtools.c", "cg_effects.c", "cg_ents.c", "cg_event.c", "cg_info.c",
    "cg_localents.c", "cg_main.c", "cg_marks.c", "cg_players.c", "cg_playerstate.c", "cg_predict.c",
    "cg_scoreboard.c", "cg_servercmds.c", "cg_snapshot.c", "cg_syscalls.c", "cg_view.c", "cg_weapons.c",
];
const GAME: &[&str] = &["bg_misc.c", "bg_pmove.c", "bg_slidemove.c", "q_math.c", "q_shared.c"];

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

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "c" || x == "h") {
            std::fs::copy(&p, to.join(p.file_name().unwrap())).unwrap();
        }
    }
}

fn apply(o: &Path, list: &[PathBuf]) {
    for p in list {
        println!("cargo:rerun-if-changed={}", p.display());
        let st = Command::new("patch")
            .args(["-p1", "--fuzz=0", "--batch", "--forward", "--no-backup-if-mismatch", "-s", "-d"])
            .arg(o)
            .arg("-i")
            .arg(p)
            .status()
            .unwrap_or_else(|e| panic!("running patch (install GNU patch): {e}"));
        if !st.success() {
            panic!("{} does not apply to upstream/code", p.display());
        }
    }
}

fn oracle(out: &Path) -> PathBuf {
    let root = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let up = root.join("upstream");
    if !up.join("code/cgame/cg_main.c").exists() {
        panic!("upstream/ is missing: the C reference needs the submodule (git submodule update --init)");
    }
    let o = out.join("oracle");
    if o.exists() {
        std::fs::remove_dir_all(&o).unwrap();
    }
    for d in ["code/cgame", "code/game", "code/ui"] {
        copy_dir(&up.join(d), &o.join(d));
        println!("cargo:rerun-if-changed={}", up.join(d).display());
    }
    std::fs::create_dir_all(o.join("ui")).unwrap();
    std::fs::copy(up.join("ui/menudef.h"), o.join("ui/menudef.h")).unwrap();
    let pdir = root.join("upstream-patches");
    println!("cargo:rerun-if-changed={}", pdir.display());
    println!("cargo:rerun-if-changed={}", pdir.join("cgame").display());
    let mut list: Vec<PathBuf> = patches(&pdir)
        .into_iter()
        .filter(|p| {
            let t = target(p);
            t.starts_with("code/game/") || t.starts_with("code/cgame/") || t.starts_with("code/ui/")
        })
        .collect();
    list.extend(patches(&pdir.join("cgame")));
    apply(&o, &list);

    // the patched upstream is the tree's C, byte for byte: every file the
    // module is built from or includes, if the tree still has it (q_shared.c
    // and q_math.c are ported)
    let mut checked = 0;
    let mut bad = Vec::new();
    let mut files: Vec<String> = std::fs::read_dir(o.join("code/cgame"))
        .unwrap()
        .map(|e| format!("code/cgame/{}", e.unwrap().file_name().to_str().unwrap()))
        .collect();
    for f in ["ui_shared.c", "ui_shared.h", "keycodes.h"] {
        files.push(format!("code/ui/{f}"));
    }
    for f in GAME.iter().chain(&["bg_public.h", "bg_local.h", "q_shared.h", "surfaceflags.h"]) {
        files.push(format!("code/game/{f}"));
    }
    files.push("ui/menudef.h".into());
    files.sort();
    for rel in &files {
        let t = root.join(rel);
        if !t.exists() {
            continue;
        }
        println!("cargo:rerun-if-changed={}", t.display());
        checked += 1;
        if std::fs::read(o.join(rel)).unwrap() != std::fs::read(&t).unwrap() {
            bad.push(rel.clone());
        }
    }
    assert!(bad.is_empty(), "the patched upstream differs from the tree in {bad:?}: update upstream-patches/");
    // the headers still in the tree, once its C is gone (every module is Rust)
    let headers = files.iter().filter(|f| f.ends_with(".h")).count();
    assert!(checked >= headers.min(10), "only {checked} files compared with the tree");

    // the oracle's own fixes for undefined behaviour in id's C, each the
    // nearest defined behaviour the port also takes (see ub-patches/)
    let ub = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("ub-patches");
    println!("cargo:rerun-if-changed={}", ub.display());
    apply(&o, &patches(&ub));
    o.join("code/cgame")
}

fn flags(b: &mut cc::Build, cgame: &Path, mp: bool) {
    b.include(cgame)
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
    let cgame = oracle(&out);
    let game = cgame.join("../game");
    let ui = cgame.join("../ui");
    for (name, mp) in [("baseq3", false), ("missionpack", true)] {
        let objdir = out.join(format!("obj-{name}"));
        std::fs::create_dir_all(&objdir).unwrap();
        let mut b = cc::Build::new();
        flags(&mut b, &cgame, mp);
        b.out_dir(&objdir);
        for f in CGAME {
            b.file(cgame.join(f));
        }
        for f in GAME {
            b.file(game.join(f));
        }
        if mp {
            b.file(cgame.join("cg_newdraw.c"));
            b.file(ui.join("ui_shared.c"));
        }
        let objs = b.compile_intermediates();
        let so = out.join(format!("cgame_{name}.so"));
        let cc = b.get_compiler();
        let st = Command::new(cc.path()).arg("-shared").arg("-o").arg(&so).args(&objs).arg("-lm").status().unwrap();
        assert!(st.success(), "linking {}", so.display());

        let mut l = cc::Build::new();
        flags(&mut l, &cgame, mp);
        l.out_dir(out.join(format!("layout-{name}")))
            .define("LAYOUT_FN", if mp { "ref_cg_layout_missionpack" } else { "ref_cg_layout_baseq3" })
            .file("src/layout.c")
            .compile(&format!("cg_layout_{name}"));
    }
    cc::Build::new().file("src/syscall.c").file("src/crash.c").file("src/botprint.c").flag("-w").compile("q3rc_syscall");
    println!("cargo:rerun-if-changed=src/syscall.c");
    println!("cargo:rerun-if-changed=src/crash.c");
    println!("cargo:rerun-if-changed=src/botprint.c");
    println!("cargo:rerun-if-changed=src/layout.c");
    println!("cargo:rustc-env=Q3REF_CGAME_DIR={}", out.display());
}
