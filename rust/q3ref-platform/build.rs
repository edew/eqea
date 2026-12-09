// Compile id's platform layer C, with its exported names prefixed (ref_,
// refnull_ for code/null), so the q3platform, q3null and q3sdl tests can run
// the C and the Rust side by side.
//
// The C is id's, from the upstream/ submodule: every header of upstream/code
// and the files below are copied into OUT_DIR and patched with those
// patches of upstream-patches/ whose files are all copied (the q_shared.h
// and qcommon.h fixes), then with upstream-patches/platform/*.patch (the
// tree's changes to these files: x86_64, the SDL3 layer, which upstream does
// not have, and the q3vk backend in linux_qgl.c). A patch that does not
// apply stops the build.
//
// Built as CMakeLists.txt builds the engine (gnu90, signed char, wrapping
// ints, common symbols), quake3's files with USE_SDL, q3ded's null_*.c with
// DEDICATED and C_ONLY, and with NDEBUG exactly when the Rust has no debug
// assertions (cfg!(debug_assertions) is the port's !NDEBUG: Sys_Exit's
// assert and exit, or _exit).
use std::path::{Path, PathBuf};
use std::process::Command;

const SOURCES: &[&str] = &[
    "unix/unix_main.c",
    "unix/unix_net.c",
    "unix/unix_shared.c",
    "unix/linux_common.c",
    "unix/linux_signals.c",
    "unix/linux_qgl.c",
    "null/null_client.c",
    "null/null_input.c",
    "null/null_snddma.c",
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

fn headers(dir: &Path, rel: &str, out: &mut Vec<String>) {
    for e in std::fs::read_dir(dir.join(rel)).unwrap() {
        let e = e.unwrap();
        let name = e.file_name().into_string().unwrap();
        let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        if e.file_type().unwrap().is_dir() {
            headers(dir, &r, out);
        } else if name.ends_with(".h") {
            out.push(r);
        }
    }
}

fn oracle() -> PathBuf {
    let root = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let upstream = root.join("upstream/code");
    if !upstream.join("unix/unix_main.c").exists() {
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
    let mut files: Vec<String> = SOURCES.iter().map(|s| s.to_string()).collect();
    headers(&upstream, "", &mut files);
    for f in &files {
        let to = out.join("code").join(f);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(upstream.join(f), &to).unwrap_or_else(|e| panic!("copying upstream/code/{f}: {e}"));
        println!("cargo:rerun-if-changed={}", upstream.join(f).display());
    }
    // the general patches that touch only files copied here, then the
    // platform layer's (which also create code/sdl)
    let mut list: Vec<PathBuf> = patches(&root.join("upstream-patches"))
        .into_iter()
        .filter(|p| patched_files(p).iter().all(|f| files.contains(f)))
        .collect();
    list.extend(patches(&root.join("upstream-patches/platform")));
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

fn build(code: &Path) -> cc::Build {
    let mut b = cc::Build::new();
    b.include(code)
        .flag("-std=gnu90")
        .flag("-fsigned-char")
        .flag("-fwrapv")
        .flag("-fno-strict-aliasing")
        .flag("-fcommon")
        .flag("-w")
        .opt_level(2);
    if std::env::var("CARGO_CFG_DEBUG_ASSERTIONS").is_err() {
        b.define("NDEBUG", None);
    }
    b
}

fn main() {
    let code = oracle();
    let src = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("src");
    let sdl = std::env::var_os("CARGO_FEATURE_SDL").is_some();

    // quake3's unix_*.c and linux_*.c (USE_SDL), prefixed ref_
    let mut b = build(&code);
    b.flag("-include").flag(src.join("rename.h").to_str().unwrap()).define("USE_SDL", None);
    for f in ["unix_main_ref.c", "unix_net_ref.c", "unix_shared_ref.c", "linux_common_ref.c", "linux_signals_ref.c"] {
        b.file(src.join(f));
    }
    b.compile("q3ref_platform_unix");

    // q3ded's null_*.c (DEDICATED, C_ONLY), prefixed refnull_
    let mut b = build(&code);
    b.flag("-include")
        .flag(src.join("renamenull.h").to_str().unwrap())
        .define("DEDICATED", None)
        .define("C_ONLY", None);
    for f in ["null/null_client.c", "null/null_input.c", "null/null_snddma.c"] {
        b.file(code.join(f));
    }
    b.compile("q3ref_platform_null");

    if sdl {
        // quake3's sdl_*.c and linux_qgl.c (USE_SDL), prefixed ref_
        let mut b = build(&code);
        b.flag("-include")
            .flag(src.join("rename.h").to_str().unwrap())
            .flag("-include")
            .flag(src.join("rename_sdl.h").to_str().unwrap())
            .define("USE_SDL", None);
        for f in ["sdl_glimp_ref.c", "sdl_input_ref.c", "sdl_snd_ref.c", "linux_qgl_ref.c"] {
            b.file(src.join(f));
        }
        b.compile("q3ref_platform_sdl");
    }

    // The engine the platform layer calls, unrenamed, for both sides
    let mut b = build(&code);
    b.include(code.join("game")).include(code.join("qcommon")).file(src.join("shim.c"));
    if sdl {
        b.include(code.join("renderer")).define("USE_SDL", None).file(src.join("shim_sdl.c"));
    }
    b.compile("q3ref_platform_shim");
    if sdl {
        println!("cargo:rustc-link-lib=SDL3");
    }

    // game modules for the Sys_LoadDll tests (src/testdll.c)
    let dir = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("testdll");
    std::fs::create_dir_all(&dir).unwrap();
    let cc = cc::Build::new().get_compiler();
    for (name, defs) in [("qagamex86_64.so", &[][..]), ("nomainx86_64.so", &["-DNO_VMMAIN"][..])] {
        let st = cc
            .to_command()
            .args(["-shared", "-fPIC", "-O2", "-o"])
            .arg(dir.join(name))
            .args(defs)
            .arg(src.join("testdll.c"))
            .status()
            .unwrap();
        assert!(st.success(), "building {name}");
    }
    println!("cargo:rustc-env=Q3PLT_TESTDLL_DIR={}", dir.display());

    for f in std::fs::read_dir(&src).unwrap() {
        println!("cargo:rerun-if-changed={}", f.unwrap().path().display());
    }
}
