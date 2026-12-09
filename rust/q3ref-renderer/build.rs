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
// tests/patched.rs checks the result is byte-identical to code/renderer.
//
// Built as CMakeLists.txt builds quake3: gnu90, signed char, wrapping ints,
// common symbols, -O2 -DNDEBUG, USE_SDL.
use std::path::{Path, PathBuf};
use std::process::Command;

const RENDERER: &[&str] = &[
    "tr_animation", "tr_backend", "tr_bsp", "tr_cmds", "tr_curve", "tr_flares", "tr_font", "tr_image",
    "tr_init", "tr_light", "tr_main", "tr_marks", "tr_mesh", "tr_model", "tr_noise", "tr_scene",
    "tr_shade", "tr_shade_calc", "tr_shader", "tr_shadows", "tr_sky", "tr_surface", "tr_world",
];

// CMakeLists.txt's JPEG list
const JPEG: &[&str] = &[
    "jcapimin", "jccoefct", "jccolor", "jcdctmgr", "jchuff", "jcinit", "jcmainct", "jcmarker",
    "jcmaster", "jcomapi", "jcparam", "jcphuff", "jcprepct", "jcsample", "jctrans", "jdapimin",
    "jdapistd", "jdatadst", "jdatasrc", "jdcoefct", "jdcolor", "jddctmgr", "jdhuff", "jdinput",
    "jdmainct", "jdmarker", "jdmaster", "jdpostct", "jdsample", "jdtrans", "jerror", "jfdctflt",
    "jidctflt", "jmemmgr", "jmemnobs", "jutils",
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
    if !upstream.join("renderer/tr_init.c").exists() {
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
    let mut files: Vec<String> = RENDERER
        .iter()
        .map(|f| format!("renderer/{f}.c"))
        .chain(JPEG.iter().map(|f| format!("jpeg-6/{f}.c")))
        .collect();
    headers(&upstream, "", &mut files);
    for f in &files {
        let to = out.join("code").join(f);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(upstream.join(f), &to).unwrap_or_else(|e| panic!("copying upstream/code/{f}: {e}"));
        println!("cargo:rerun-if-changed={}", upstream.join(f).display());
    }
    // the general patches that touch only files copied here, qgl.h's, then
    // the renderer's
    let mut list: Vec<PathBuf> = patches(&root.join("upstream-patches"))
        .into_iter()
        .filter(|p| patched_files(p).iter().all(|f| files.contains(f)))
        .collect();
    list.push(root.join("upstream-patches/platform/05-renderer-qgl.h.patch"));
    list.extend(patches(&root.join("upstream-patches/renderer")));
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
