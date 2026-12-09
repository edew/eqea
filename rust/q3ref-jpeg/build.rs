// Compile the IJG jpeg-6 library as this tree built it (the JPEG set in
// CMakeLists.txt, before the port), from the upstream/ submodule, with its
// exported names prefixed by ref_, so the q3jpeg tests can run the C and
// the Rust side by side.
//
// The C is id's copy of jpeg-6 from upstream/code/jpeg-6, copied into
// OUT_DIR and patched with the shared patches whose files are copied
// (q_shared.h); jpeg-6 has none of its own (the tree's code/jpeg-6, before
// rust/q3jpeg replaced it, was upstream's minus the files the build left
// out). jerror.c and jmemnobs.c include ../renderer/tr_local.h for `ri`;
// src/tr_local.h stands in for it, declaring `ri` from the real
// tr_public.h. A patch that does not apply stops the build.
//
// Built as the engine built code/jpeg-6 (CMakeLists.txt, before the port):
// gnu90, -O2, signed char, wrapping ints, common symbols.
use std::path::{Path, PathBuf};

/// CMakeLists.txt's JPEG set (before the port)
const JPEG: &[&str] = &[
    "jcapimin", "jccoefct", "jccolor", "jcdctmgr", "jchuff", "jcinit", "jcmainct", "jcmarker",
    "jcmaster", "jcomapi", "jcparam", "jcphuff", "jcprepct", "jcsample", "jctrans", "jdapimin",
    "jdapistd", "jdatadst", "jdatasrc", "jdcoefct", "jdcolor", "jddctmgr", "jdhuff", "jdinput",
    "jdmainct", "jdmarker", "jdmaster", "jdpostct", "jdsample", "jdtrans", "jerror", "jfdctflt",
    "jidctflt", "jmemmgr", "jmemnobs", "jutils",
];

const HEADERS: &[&str] = &[
    "jpeg-6/jchuff.h", "jpeg-6/jconfig.h", "jpeg-6/jdct.h", "jpeg-6/jdhuff.h", "jpeg-6/jerror.h",
    "jpeg-6/jinclude.h", "jpeg-6/jmemsys.h", "jpeg-6/jmorecfg.h", "jpeg-6/jpegint.h",
    "jpeg-6/jpeglib.h", "jpeg-6/jversion.h", "game/q_shared.h", "game/surfaceflags.h",
    "cgame/tr_types.h", "renderer/tr_public.h",
];

fn oracle() -> PathBuf {
    let keep = |f: &str| {
        f.strip_prefix("code/").is_some_and(|f| {
            HEADERS.contains(&f)
                || f.strip_prefix("jpeg-6/").and_then(|f| f.strip_suffix(".c")).is_some_and(|f| JPEG.contains(&f))
        })
    };
    let code = q3headers::oracle(&PathBuf::from(std::env::var("OUT_DIR").unwrap()), keep, &[], &[]);
    let stub = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("src/tr_local.h");
    std::fs::copy(&stub, code.join("renderer/tr_local.h")).unwrap();
    println!("cargo:rerun-if-changed=src/tr_local.h");
    code
}

fn base(code: &Path) -> cc::Build {
    let mut b = cc::Build::new();
    b.include(code.join("jpeg-6"))
        .include(code.join("game"))
        .include(code.join("renderer"))
        .flag("-std=gnu90")
        .flag("-fsigned-char")
        .flag("-fwrapv")
        .flag("-fno-strict-aliasing")
        .flag("-fcommon")
        .flag("-w")
        .opt_level(2)
        .define("NDEBUG", None);
    b
}

fn main() {
    let code = oracle();
    let rename = &format!("{}/src/rename.h", std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let mut b = base(&code);
    b.flag("-include").flag(rename);
    for f in JPEG {
        b.file(code.join(format!("jpeg-6/{f}.c")));
    }
    b.compile("q3ref_jpeg");
    println!("cargo:rerun-if-changed=src/rename.h");

    // The test drivers: tr_image.c's LoadJPG and SaveJPG (and a few more
    // uses of the library) once against the oracle (names renamed) ...
    let mut b = base(&code);
    b.flag("-include").flag(rename).file("src/driver_ref.c");
    b.compile("q3ref_jpeg_driver_ref");
    // ... and once against the port, through a table of function pointers
    // the tests fill (so this archive does not need q3jpeg at link time)
    let mut b = base(&code);
    b.flag("-std=gnu99").file("src/driver_port.c");
    b.compile("q3ref_jpeg_driver_port");

    // The test side, names unchanged: the refimport_t both libraries get
    // (ri for the port, ref_ri for the oracle), logging, and the layouts.
    let mut b = base(&code);
    b.flag("-std=gnu99").file("src/support.c").file("src/layout.c");
    b.compile("q3ref_jpeg_support");
    for f in ["src/driver.c", "src/driver_ref.c", "src/driver_port.c", "src/support.c", "src/layout.c", "src/jt.h"] {
        println!("cargo:rerun-if-changed={f}");
    }
}
