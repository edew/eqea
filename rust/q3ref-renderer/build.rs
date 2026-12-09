// Compile id's renderer front end C (code/renderer/tr_*.c), with every name
// it defines (and the qgl* pointers and GLimp_* functions it calls)
// prefixed ref_, so the q3renderer tests can run the C and the Rust side by
// side; and the test side both share (src/support.c: the refimport_t, a
// recording qgl, the GLimp_* stand-ins) and the JPEG library (jpeg-6,
// unprefixed: both sides call the same one).
//
// The C is id's, from the upstream/ submodule: every header of
// upstream/code and the files below are copied into OUT_DIR and patched
// with those patches of upstream-patches/ whose files are all copied (the
// q_shared.h and qcommon.h fixes), then upstream-patches/platform/05 (qgl.h
// under USE_SDL) and upstream-patches/renderer/*.patch (this tree's 64-bit
// changes to the renderer). A patch that does not apply stops the build.
//
// Built as CMakeLists.txt built quake3 before the port: gnu90, signed char, wrapping ints,
// common symbols, -O2 -DNDEBUG, USE_SDL.
use std::path::{Path, PathBuf};

const RENDERER: &[&str] = &[
    "tr_animation", "tr_backend", "tr_bsp", "tr_cmds", "tr_curve", "tr_flares", "tr_font", "tr_image",
    "tr_init", "tr_light", "tr_main", "tr_marks", "tr_mesh", "tr_model", "tr_noise", "tr_scene",
    "tr_shade", "tr_shade_calc", "tr_shader", "tr_shadows", "tr_sky", "tr_surface", "tr_world",
];

// CMakeLists.txt's JPEG list (before the port)
const JPEG: &[&str] = &[
    "jcapimin", "jccoefct", "jccolor", "jcdctmgr", "jchuff", "jcinit", "jcmainct", "jcmarker",
    "jcmaster", "jcomapi", "jcparam", "jcphuff", "jcprepct", "jcsample", "jctrans", "jdapimin",
    "jdapistd", "jdatadst", "jdatasrc", "jdcoefct", "jdcolor", "jddctmgr", "jdhuff", "jdinput",
    "jdmainct", "jdmarker", "jdmaster", "jdpostct", "jdsample", "jdtrans", "jerror", "jfdctflt",
    "jidctflt", "jmemmgr", "jmemnobs", "jutils",
];

fn oracle() -> PathBuf {
    let keep = |f: &str| {
        f.strip_prefix("code/").is_some_and(|f| {
            f.ends_with(".h")
                || f.strip_prefix("renderer/").and_then(|f| f.strip_suffix(".c")).is_some_and(|f| RENDERER.contains(&f))
                || f.strip_prefix("jpeg-6/").and_then(|f| f.strip_suffix(".c")).is_some_and(|f| JPEG.contains(&f))
        })
    };
    // qgl.h's patch (USE_SDL), then the renderer's
    q3headers::oracle(&PathBuf::from(std::env::var("OUT_DIR").unwrap()), keep, &["platform/05-renderer-qgl.h.patch", "renderer"], &[])
}

fn build(code: &Path) -> cc::Build {
    let mut b = cc::Build::new();
    b.include(code.join("renderer"))
        .flag("-std=gnu90")
        .flag("-fsigned-char")
        .flag("-fwrapv")
        .flag("-fno-strict-aliasing")
        .flag("-fcommon")
        .flag("-w")
        .opt_level(2)
        .debug(true)
        .define("NDEBUG", None)
        .define("USE_SDL", None);
    b
}

fn main() {
    let code = oracle();
    let src = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("src");
    println!("cargo:rustc-env=Q3REF_RENDERER_CODE={}", code.display());

    // the renderer, prefixed ref_
    let mut b = build(&code);
    b.flag("-include").flag(src.join("rename.h").to_str().unwrap());
    for f in RENDERER {
        b.file(code.join(format!("renderer/{f}.c")));
    }
    let renderer = b.compile_intermediates();
    println!("cargo:rerun-if-changed=src/rename.h");

    // jpeg-6, unprefixed, its `ri` (tr_local.h's, through jinclude.h) the
    // test's own import table
    let mut b = build(&code);
    b.define("ri", "jpeg_test_ri");
    for f in JPEG {
        b.file(code.join(format!("jpeg-6/{f}.c")));
    }
    let jpeg = b.compile_intermediates();

    // the test side, unprefixed; one archive for all three, as they refer
    // to each other both ways
    let mut b = build(&code);
    b.flag("-std=gnu99");
    b.file(src.join("support.c")).file(src.join("layout.c"));
    b.objects(renderer).objects(jpeg);
    b.compile("q3ref_renderer");
    for f in ["src/support.c", "src/layout.c"] {
        println!("cargo:rerun-if-changed={f}");
    }
}
