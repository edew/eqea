// Compile id's client and sound C (code/client), with its exported names
// prefixed by ref_, so the q3cl tests can run the C and the Rust side by
// side.
//
// The C is id's, from the upstream/ submodule, copied into OUT_DIR and
// patched with the general patches in upstream-patches/ whose files are all
// copied here (q_shared.h, qcommon.h) and with upstream-patches/client/*.patch
// (this tree's 64-bit changes to code/client). A patch that does not apply
// stops the build.
//
// Built as CMakeLists.txt built the quake3 target before the port: gnu99, -O2 -DNDEBUG,
// signed char, wrapping ints, common symbols, USE_SDL. Each file is compiled
// through src/<file>_ref.c, which includes it and adds accessors for its
// static state. Everything outside the client (qcommon, the platform, the
// server, the renderer) is unrenamed: the test binary gets qcommon from
// rust/qcommon and the rest from src/shim.c.
use std::path::PathBuf;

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

fn oracle() -> PathBuf {
    let keep = |f: &str| {
        f.strip_prefix("code/").is_some_and(|f| {
            HEADERS.contains(&f)
                || f.strip_prefix("client/").and_then(|f| f.strip_suffix(".c")).is_some_and(|f| CLIENT.contains(&f))
        })
    };
    // then the C's undefined behaviour made the defined behaviour the port
    // takes (ub-patches/)
    q3headers::oracle(&PathBuf::from(std::env::var("OUT_DIR").unwrap()), keep, &["client"], &["ub-patches"])
}

fn main() {
    let code = oracle();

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
