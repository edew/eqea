// Compile the IJG jpeg-6 library as this tree builds it (the JPEG set in
// CMakeLists.txt), from the upstream/ submodule, with its exported names
// prefixed by ref_, so the q3jpeg tests can run the C and the Rust side by
// side.
//
// The C is id's copy of jpeg-6 from upstream/code/jpeg-6, copied into
// OUT_DIR and patched with upstream-patches/jpeg/*.patch if there are any
// (there are none: the tree's code/jpeg-6, before rust/q3jpeg replaced it,
// was upstream's minus the files the build leaves out). jerror.c and
// jmemnobs.c include ../renderer/tr_local.h for `ri`; src/tr_local.h stands
// in for it, declaring `ri` from the real tr_public.h. A patch that does
// not apply stops the build.
//
// Built as the engine builds code/jpeg-6 (CMakeLists.txt): gnu90, -O2,
// signed char, wrapping ints, common symbols.
use std::path::{Path, PathBuf};
use std::process::Command;

/// CMakeLists.txt's JPEG set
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
    if !dir.exists() {
        return Vec::new();
    }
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
    if !upstream.join("jpeg-6/jdhuff.c").exists() {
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
    let files: Vec<String> = JPEG
        .iter()
        .map(|f| format!("jpeg-6/{f}.c"))
        .chain(HEADERS.iter().map(|h| h.to_string()))
        .collect();
    for f in &files {
        let to = out.join("code").join(f);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(upstream.join(f), &to)
            .unwrap_or_else(|e| panic!("copying upstream/code/{f}: {e}"));
        println!("cargo:rerun-if-changed={}", upstream.join(f).display());
    }
    // the general patches that touch only files copied here (q_shared.h),
    // then jpeg's own
    let mut list: Vec<PathBuf> = patches(&root.join("upstream-patches"))
        .into_iter()
        .filter(|p| patched_files(p).iter().all(|f| files.contains(f)))
        .collect();
    list.extend(patches(&root.join("upstream-patches/jpeg")));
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
    let stub = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("src/tr_local.h");
    std::fs::copy(&stub, out.join("code/renderer/tr_local.h")).unwrap();
    println!("cargo:rerun-if-changed=src/tr_local.h");
    out.join("code")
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
