// Compile id's server C, with its exported names prefixed by ref_, so the
// q3sv tests can run the C and the Rust side by side.
//
// The C is id's, from the upstream/ submodule, copied into OUT_DIR and
// patched with upstream-patches/server/*.patch (this branch's changes to
// code/server before it was ported: the 64-bit syscall ABI and the
// download refusal) and with those general patches in upstream-patches/
// whose files are all copied here (q_shared.h, qcommon.h). A patch that
// does not apply stops the build, and so does a patched file that is not
// byte for byte the tree's code/ copy.
//
// Built as the engine builds code/server (CMakeLists.txt): gnu90, signed
// char, wrapping ints, common symbols; NDEBUG as the Rust side has
// debug_assertions off (SV_ExecuteClientMessage's drops).
//
// Each sv_*.c is compiled through src/wrap_sv_*.c, which includes it and
// adds ref_w_* entry points to its static functions. The engine the C
// calls (Cvar_*, MSG_*, CM_* ...) is the Rust qcommon, shared with the
// port; src/support.c (not renamed) is the platform, client, botlib and
// game module both servers call.
use std::path::{Path, PathBuf};
use std::process::Command;

const SERVER: &[&str] = &[
    "sv_bot", "sv_ccmds", "sv_client", "sv_game", "sv_init", "sv_main", "sv_net_chan", "sv_snapshot",
    "sv_world",
];

const HEADERS: &[&str] = &[
    "server/server.h", "game/q_shared.h", "game/surfaceflags.h", "game/g_public.h", "game/bg_public.h",
    "game/botlib.h", "qcommon/qcommon.h", "qcommon/qfiles.h", "qcommon/cm_public.h",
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
    let root = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let upstream = root.join("upstream/code");
    if !upstream.join("server/sv_main.c").exists() {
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
    let files: Vec<String> = SERVER
        .iter()
        .map(|f| format!("server/{f}.c"))
        .chain(HEADERS.iter().map(|h| h.to_string()))
        .collect();
    for f in &files {
        let to = out.join("code").join(f);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(upstream.join(f), &to).unwrap_or_else(|e| panic!("copying upstream/code/{f}: {e}"));
        println!("cargo:rerun-if-changed={}", upstream.join(f).display());
    }
    let mut list: Vec<PathBuf> = patches(&root.join("upstream-patches"))
        .into_iter()
        .filter(|p| patched_files(p).iter().all(|f| files.contains(f)))
        .collect();
    list.extend(patches(&root.join("upstream-patches/server")));
    // the oracle's fixes for undefined behaviour in id's C, each the
    // defined behaviour the port takes (ub-patches/): applied after the
    // comparison with the tree's C, which they are not part of
    let ub: Vec<PathBuf> = patches(&Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("ub-patches"));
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
    // the patched C must be the tree's C, byte for byte, where the tree
    // still has it (code/server itself is gone: it is rust/q3sv)
    for f in &files {
        let tree = root.join("code").join(f);
        println!("cargo:rerun-if-changed={}", tree.display());
        if !tree.exists() {
            continue;
        }
        let a = std::fs::read(out.join("code").join(f)).unwrap();
        let b = std::fs::read(&tree).unwrap_or_else(|e| panic!("{}: {e}", tree.display()));
        if a != b {
            panic!("upstream/code/{f} patched is not code/{f}: a patch in upstream-patches/ is missing");
        }
    }
    for p in &ub {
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
    // (the manifest directory at run time: a build script compiled for the
    // same package through another path is reused with its env! value)
    let rename = format!("{}/src/rename.h", std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let ndebug = std::env::var("CARGO_CFG_DEBUG_ASSERTIONS").is_err();
    let mut b = cc::Build::new();
    b.include(&code)
        .include(code.join("server"))
        .include(code.join("game"))
        .include(code.join("qcommon"))
        .flag("-include")
        .flag(&rename)
        .flag("-std=gnu90")
        .flag("-fsigned-char")
        .flag("-fwrapv")
        .flag("-fno-strict-aliasing")
        .flag("-fcommon")
        .flag("-w")
        .opt_level(2);
    if ndebug {
        b.define("NDEBUG", None);
    }
    for f in SERVER {
        b.file(format!("src/wrap_{f}.c"));
        println!("cargo:rerun-if-changed=src/wrap_{f}.c");
    }
    b.compile("q3ref_server");
    println!("cargo:rerun-if-changed=src/rename.h");

    // The test side, names unchanged
    cc::Build::new()
        .include(&code)
        .include(code.join("game"))
        .include(code.join("qcommon"))
        .include("src")
        .flag("-std=gnu99")
        .flag("-fsigned-char")
        .flag("-fno-strict-aliasing")
        .flag("-w")
        .file("src/support.c")
        .file("src/layout.c")
        .compile("q3ref_server_support");
    for f in ["src/support.c", "src/layout.c", "src/fakebot.h"] {
        println!("cargo:rerun-if-changed={f}");
    }
}
