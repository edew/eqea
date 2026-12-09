// Compile id's client and sound C (code/client), with its exported names
// prefixed by ref_, so the q3cl tests can run the C and the Rust side by
// side.
//
// The C is id's, from the upstream/ submodule, copied into OUT_DIR and
// patched with the general patches in upstream-patches/ whose files are all
// copied here (q_shared.h, qcommon.h) and with upstream-patches/client/*.patch
// (this tree's 64-bit changes to code/client). A patch that does not apply
// stops the build. tests/compare_tree.rs in q3cl checks the patched copies
// are byte-identical to the tree's files.
//
// Built as CMakeLists.txt builds the quake3 target: gnu99, -O2 -DNDEBUG,
// signed char, wrapping ints, common symbols, USE_SDL. Each file is compiled
// through src/<file>_ref.c, which includes it and adds accessors for its
// static state. Everything outside the client (qcommon, the platform, the
// server, the renderer) is unrenamed: the test binary gets qcommon from
// rust/qcommon and the rest from src/shim.c.
use std::path::{Path, PathBuf};
use std::process::Command;

pub const CLIENT: &[&str] = &[
    "cl_cgame", "cl_cin", "cl_console", "cl_input", "cl_keys", "cl_main", "cl_net_chan", "cl_parse",
    "cl_scrn", "cl_ui", "snd_adpcm", "snd_dma", "snd_mem", "snd_mix", "snd_wavelet",
];

const HEADERS: &[&str] = &[
    "client/client.h",
    "client/keys.h",
    "client/snd_local.h",
    "client/snd_public.h",
    "cgame/cg_public.h",
    "cgame/tr_types.h",
    "game/bg_public.h",
    "game/botlib.h",
    "game/q_shared.h",
    "game/surfaceflags.h",
    "qcommon/cm_public.h",
    "qcommon/qcommon.h",
    "qcommon/qfiles.h",
    "renderer/tr_public.h",
    "ui/keycodes.h",
    "ui/ui_public.h",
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

fn oracle() -> (PathBuf, Vec<String>) {
    let root = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let upstream = root.join("upstream/code");
    if !upstream.join("client/cl_main.c").exists() {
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
    let files: Vec<String> = CLIENT
        .iter()
        .map(|f| format!("client/{f}.c"))
        .chain(HEADERS.iter().map(|h| h.to_string()))
        .collect();
    for f in &files {
        let to = out.join("code").join(f);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(upstream.join(f), &to)
            .unwrap_or_else(|e| panic!("copying upstream/code/{f}: {e}"));
        println!("cargo:rerun-if-changed={}", upstream.join(f).display());
    }
    // the general patches that touch only files copied here, then the client's
    let mut list: Vec<PathBuf> = patches(&root.join("upstream-patches"))
        .into_iter()
        .filter(|p| patched_files(p).iter().all(|f| files.contains(f)))
        .collect();
    list.extend(patches(&root.join("upstream-patches/client")));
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
    (out.join("code"), files)
}

fn main() {
    let (code, files) = oracle();
    // for the tree comparison test: the oracle's root and its file list
    println!("cargo:rustc-env=Q3REF_CLIENT_ORACLE={}", code.display());
    println!("cargo:rustc-env=Q3REF_CLIENT_FILES={}", files.join(","));

    let here = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let mut b = cc::Build::new();
    b.include(code.join("client"))
        .include(code.join("game"))
        .include(code.join("qcommon"))
        .flag("-include")
        .flag(here.join("src/rename.h").to_str().unwrap())
        .flag("-std=gnu99")
        .flag("-fsigned-char")
        .flag("-fwrapv")
        .flag("-fno-strict-aliasing")
        .flag("-fcommon")
        .flag("-ffunction-sections")
        .flag("-fdata-sections")
        .flag("-w")
        .opt_level(2)
        .define("NDEBUG", None)
        .define("USE_SDL", None);
    for f in CLIENT {
        let w = format!("src/{f}_ref.c");
        println!("cargo:rerun-if-changed={w}");
        b.file(here.join(w));
    }
    b.compile("q3ref_client");
    println!("cargo:rerun-if-changed=src/rename.h");

    // The test side, names unchanged: the platform, server and renderer
    // stand-ins both clients call, and output capture.
    cc::Build::new()
        .include(code.join("client"))
        .include(code.join("game"))
        .include(code.join("qcommon"))
        .flag("-std=gnu99")
        .flag("-fsigned-char")
        .flag("-fwrapv")
        .flag("-fcommon")
        .flag("-ffunction-sections")
        .flag("-fdata-sections")
        .flag("-w")
        .define("USE_SDL", None)
        .file(here.join("src/shim.c"))
        .compile("q3ref_client_shim");
    println!("cargo:rerun-if-changed=src/shim.c");
}
