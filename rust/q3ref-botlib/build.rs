// Compile id's botlib C, with its exported names prefixed by ref_, so the
// q3botlib tests can run the C and the Rust side by side.
//
// The C is id's, from the upstream/ submodule, copied into OUT_DIR and
// patched with upstream-patches/botlib/*.patch (the 64-bit fixes this branch
// made to code/botlib before porting it) and with those patches in
// upstream-patches/ whose files are copied here (q_shared.h). A patch that
// does not apply stops the build.
//
// Built as the engine builds code/botlib (CMakeLists.txt): gnu90,
// -DBOTLIB, signed char, wrapping ints, common symbols.
use std::path::{Path, PathBuf};
use std::process::Command;

const BOTLIB: &[&str] = &[
    "be_aas_bspq3", "be_aas_cluster", "be_aas_debug", "be_aas_entity", "be_aas_file",
    "be_aas_main", "be_aas_move", "be_aas_optimize", "be_aas_reach", "be_aas_route",
    "be_aas_routealt", "be_aas_sample", "be_ai_char", "be_ai_chat", "be_ai_gen", "be_ai_goal",
    "be_ai_move", "be_ai_weap", "be_ai_weight", "be_ea", "be_interface", "l_crc", "l_libvar",
    "l_log", "l_memory", "l_precomp", "l_script", "l_struct",
];

const HEADERS: &[&str] = &[
    "botlib/aasfile.h", "botlib/be_aas_bsp.h", "botlib/be_aas_cluster.h", "botlib/be_aas_debug.h",
    "botlib/be_aas_def.h", "botlib/be_aas_entity.h", "botlib/be_aas_file.h", "botlib/be_aas_funcs.h",
    "botlib/be_aas_main.h", "botlib/be_aas_move.h", "botlib/be_aas_optimize.h", "botlib/be_aas_reach.h",
    "botlib/be_aas_route.h", "botlib/be_aas_routealt.h", "botlib/be_aas_sample.h", "botlib/be_ai_weight.h",
    "botlib/be_interface.h", "botlib/l_crc.h", "botlib/l_libvar.h", "botlib/l_log.h", "botlib/l_memory.h",
    "botlib/l_precomp.h", "botlib/l_script.h", "botlib/l_struct.h", "botlib/l_utils.h",
    "game/q_shared.h", "game/surfaceflags.h", "game/botlib.h", "game/be_aas.h", "game/be_ai_char.h",
    "game/be_ai_chat.h", "game/be_ai_gen.h", "game/be_ai_goal.h", "game/be_ai_move.h", "game/be_ai_weap.h",
    "game/be_ea.h",
];

// The files a patch changes ("+++ b/code/..." lines), relative to code/
fn patched_files(p: &Path) -> Vec<String> {
    std::fs::read_to_string(p)
        .unwrap()
        .lines()
        .filter_map(|l| l.strip_prefix("+++ b/code/"))
        .map(|l| l.split('\t').next().unwrap().to_string())
        .collect()
}

fn patches(dir: &Path) -> Vec<PathBuf> {
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "patch"))
        .collect();
    v.sort();
    v
}

fn oracle() -> PathBuf {
    let root = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let upstream = root.join("upstream/code");
    if !upstream.join("botlib/be_interface.c").exists() {
        panic!(
            "{} is missing: the C reference needs the upstream submodule \
             (git submodule update --init)",
            upstream.display()
        );
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("oracle");
    if out.exists() {
        std::fs::remove_dir_all(&out).unwrap();
    }
    let files: Vec<String> = BOTLIB
        .iter()
        .map(|f| format!("botlib/{f}.c"))
        .chain(HEADERS.iter().map(|h| h.to_string()))
        .collect();
    for f in &files {
        let to = out.join("code").join(f);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(upstream.join(f), &to)
            .unwrap_or_else(|e| panic!("copying upstream/code/{f}: {e}"));
        println!("cargo:rerun-if-changed={}", upstream.join(f).display());
    }
    // the general patches that touch only files copied here, then botlib's
    let mut list: Vec<PathBuf> = patches(&root.join("upstream-patches"))
        .into_iter()
        .filter(|p| patched_files(p).iter().all(|f| files.contains(f)))
        .collect();
    list.extend(patches(&root.join("upstream-patches/botlib")));
    for p in &list {
        println!("cargo:rerun-if-changed={}", p.display());
        let st = Command::new("patch")
            .args(["-p1", "--fuzz=0", "--batch", "--forward", "--no-backup-if-mismatch", "-s", "-d"])
            .arg(&out)
            .arg("-i")
            .arg(p)
            .status()
            .unwrap_or_else(|e| panic!("running patch (install GNU patch): {e}"));
        if !st.success() {
            panic!("{} does not apply to upstream/code", p.display());
        }
    }
    out.join("code")
}

fn main() {
    let code = oracle();
    let mut b = cc::Build::new();
    b.include(code.join("botlib"))
        .include(code.join("game"))
        .flag("-include")
        .flag(&format!("{}/src/rename.h", std::env::var("CARGO_MANIFEST_DIR").unwrap()))
        .flag("-std=gnu90")
        .flag("-fsigned-char")
        .flag("-fwrapv")
        .flag("-fno-strict-aliasing")
        .flag("-fcommon")
        .flag("-w")
        // locals the C reads before writing (PS_ExpectTokenType's str) are
        // 0, as the port makes them
        .flag("-ftrivial-auto-var-init=zero")
        .opt_level(2)
        .define("BOTLIB", None)
        .define("NDEBUG", None);
    for f in BOTLIB {
        b.file(code.join(format!("botlib/{f}.c")));
    }
    b.compile("q3ref_botlib");
    println!("cargo:rerun-if-changed=src/rename.h");

    // The test side, names unchanged: the botlib_import_t the tests hand to
    // both libraries, and the engine functions the botlib and q3shared call.
    cc::Build::new()
        .include(code.join("botlib"))
        .include(code.join("game"))
        .flag("-std=gnu99")
        .flag("-fsigned-char")
        .flag("-w")
        .define("BOTLIB", None)
        .file("src/import.c")
        .file("src/shim.c")
        .file("src/layout.c")
        .compile("q3ref_botlib_support");
    for f in ["src/import.c", "src/shim.c", "src/layout.c"] {
        println!("cargo:rerun-if-changed={f}");
    }
}
