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
// Built as CMakeLists.txt built the engine before the port (gnu90, signed char, wrapping
// ints, common symbols), quake3's files with USE_SDL, q3ded's null_*.c with
// DEDICATED and C_ONLY, and with NDEBUG exactly when the Rust has no debug
// assertions (cfg!(debug_assertions) is the port's !NDEBUG: Sys_Exit's
// assert and exit, or _exit).
use std::path::{Path, PathBuf};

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

fn oracle() -> PathBuf {
    // the sources and every header; the platform layer's patches also
    // create code/sdl
    let keep = |f: &str| {
        f.strip_prefix("code/").is_some_and(|f| SOURCES.contains(&f) || f.ends_with(".h"))
    };
    q3headers::oracle(&PathBuf::from(std::env::var("OUT_DIR").unwrap()), keep, &["platform"], &[])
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
