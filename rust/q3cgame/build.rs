// Builds the C of code/cgame that is not ported yet into the module, as
// CMakeLists.txt builds the native module (gnu90, -O2, signed char,
// wrapping signed overflow). Shared with q3cgame-mp, which includes this
// file: the package name picks MISSIONPACK, which adds cg_newdraw.c and
// code/ui/ui_shared.c, as CMakeLists.txt does.
//
// cg_main.c's vmMain is renamed vmMain_c: the module's vmMain is Rust
// (cg_main.rs) and forwards to it until cg_main.c is ported.
//
// The lists shrink as files are ported; when they are empty no C is left.
//
// A file one of q3ref-cgame/ub-patches/*-cgame-* or *-ui-* patches (the
// fixes for undefined behaviour in id's C that the oracle and the port
// share) is compiled from a patched copy in OUT_DIR, so that the lockstep
// compares defined behaviour while the file is still C.
const C_FILES: &[&str] = &[
    "cg_consolecmds.c",
    "cg_draw.c",
    "cg_drawtools.c",
    "cg_effects.c",
    "cg_ents.c",
    "cg_event.c",
    "cg_info.c",
    "cg_localents.c",
    "cg_main.c",
    "cg_marks.c",
    "cg_players.c",
    "cg_playerstate.c",
    "cg_predict.c",
    "cg_scoreboard.c",
    "cg_servercmds.c",
    "cg_snapshot.c",
    "cg_view.c",
    "cg_weapons.c",
];
/// Missionpack only (code/cgame)
const C_FILES_MP: &[&str] = &[
    "cg_newdraw.c",
];
/// Missionpack only (code/ui)
const UI_FILES_MP: &[&str] = &["ui_shared.c"];

fn main() {
    let mp = std::env::var("CARGO_PKG_NAME").unwrap() == "q3cgame-mp";
    println!("cargo::rustc-check-cfg=cfg(missionpack)");
    if mp {
        println!("cargo::rustc-cfg=missionpack");
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cgame = root.join("code/cgame");
    let ui = root.join("code/ui");
    let mut files: Vec<std::path::PathBuf> = C_FILES.iter().map(|f| cgame.join(f)).collect();
    if mp {
        files.extend(C_FILES_MP.iter().map(|f| cgame.join(f)));
        files.extend(UI_FILES_MP.iter().map(|f| ui.join(f)));
    }
    println!("cargo::rerun-if-changed={}", cgame.display());
    println!("cargo::rerun-if-changed={}", ui.display());
    let ub = root.join("rust/q3ref-cgame/ub-patches");
    println!("cargo::rerun-if-changed={}", ub.display());
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("ub");
    let _ = std::fs::remove_dir_all(&out);
    let mut ub_patches: Vec<std::path::PathBuf> = std::fs::read_dir(&ub)
        .map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).collect())
        .unwrap_or_default();
    ub_patches.sort();
    for p in ub_patches {
        let text = std::fs::read_to_string(&p).unwrap();
        let Some(target) = text.lines().find_map(|l| l.strip_prefix("+++ b/")).map(|l| l.split('\t').next().unwrap().to_string())
        else {
            continue;
        };
        let Some(f) = files.iter_mut().find(|f| f.ends_with(&target)) else {
            continue; // a file not compiled here (ported, or not cgame)
        };
        let copy = out.join(&target);
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        if !copy.exists() {
            std::fs::copy(&*f, &copy).unwrap();
        }
        let st = std::process::Command::new("patch")
            .args(["-s", "-p1", "-d"])
            .arg(&out)
            .arg("-i")
            .arg(&p)
            .status()
            .unwrap_or_else(|e| panic!("running patch (install GNU patch): {e}"));
        assert!(st.success(), "{} does not apply to {}", p.display(), f.display());
        *f = copy;
    }
    if files.is_empty() {
        return;
    }
    let mut b = cc::Build::new();
    b.include(&cgame)
        .include(&ui)
        .flag("-std=gnu90")
        .flag("-fsigned-char")
        .flag("-fcommon")
        .flag("-fno-strict-aliasing")
        .flag("-fwrapv")
        .flag("-w")
        .opt_level(2)
        .define("NDEBUG", None)
        .define("vmMain", "vmMain_c");
    if mp {
        b.define("MISSIONPACK", None);
    }
    for f in &files {
        b.file(f);
    }
    b.compile(if mp { "cgame_c_mp" } else { "cgame_c" });
}
