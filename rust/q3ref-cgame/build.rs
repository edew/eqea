// Builds id's cgame module from upstream/code/cgame (with code/game's bg_*,
// q_shared and q_math, and for missionpack code/ui/ui_shared.c), patched
// with the fork's changes (upstream-patches/*.patch for the files in
// code/game, code/cgame and code/ui, and upstream-patches/cgame/*.patch), as
// the reference the Rust port in q3cgame is compared with:
//
// - OUT_DIR/cgame_baseq3.so and OUT_DIR/cgame_missionpack.so: the whole
//   native module, built as CMakeLists.txt built it before the port (gnu90, -O2, signed
//   char, -fwrapv, -fcommon), for the tests to dlopen;
// - the layout tables (src/layout.c): sizeof and offsetof of every struct
//   in the cgame headers, once without and once with MISSIONPACK.
//
// After the fork's patches the oracle's own fixes for undefined behaviour
// in id's C (ub-patches/) are applied.
use std::path::{Path, PathBuf};
use std::process::Command;

/// q_shared.c's fix (Info_RemoveKey's overlapping strcpy), shared with the
/// game oracle, which compiles the same q_shared.c
const UB_Q_SHARED: &str = "../q3ref-game/ub-patches/01-game-q_shared.c.patch";

const CGAME: &[&str] = &[
    "cg_consolecmds.c", "cg_draw.c", "cg_drawtools.c", "cg_effects.c", "cg_ents.c", "cg_event.c", "cg_info.c",
    "cg_localents.c", "cg_main.c", "cg_marks.c", "cg_players.c", "cg_playerstate.c", "cg_predict.c",
    "cg_scoreboard.c", "cg_servercmds.c", "cg_snapshot.c", "cg_syscalls.c", "cg_view.c", "cg_weapons.c",
];
const GAME: &[&str] = &["bg_misc.c", "bg_pmove.c", "bg_slidemove.c", "q_math.c", "q_shared.c"];

/// code/cgame's, code/game's and code/ui's C and headers, and ui/menudef.h
fn oracle(out: &Path) -> PathBuf {
    let keep = |f: &str| {
        f == "ui/menudef.h"
            || ["code/cgame/", "code/game/", "code/ui/"].iter().any(|d| {
                f.strip_prefix(d).is_some_and(|f| f.ends_with(".c") || f.ends_with(".h"))
            })
    };
    // the oracle's own fixes for undefined behaviour in id's C, each the
    // nearest defined behaviour the port also takes (see ub-patches/; the
    // one in q_shared.c is q3ref-game's)
    q3headers::oracle(out, keep, &["cgame"], &[UB_Q_SHARED, "ub-patches"]).join("cgame")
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
