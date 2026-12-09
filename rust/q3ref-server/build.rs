// Compile id's server C, with its exported names prefixed by ref_, so the
// q3sv tests can run the C and the Rust side by side.
//
// The C is id's, from the upstream/ submodule, copied into OUT_DIR and
// patched with upstream-patches/server/*.patch (this branch's changes to
// code/server before it was ported: the 64-bit syscall ABI and the
// download refusal) and with those general patches in upstream-patches/
// whose files are all copied here (q_shared.h, qcommon.h). A patch that
// does not apply stops the build.
//
// Built as the engine built code/server (CMakeLists.txt, before the port): gnu90, signed
// char, wrapping ints, common symbols; NDEBUG as the Rust side has
// debug_assertions off (SV_ExecuteClientMessage's drops).
//
// Each sv_*.c is compiled through src/wrap_sv_*.c, which includes it and
// adds ref_w_* entry points to its static functions. The engine the C
// calls (Cvar_*, MSG_*, CM_* ...) is the Rust qcommon, shared with the
// port; src/support.c (not renamed) is the platform, client, botlib and
// game module both servers call.
use std::path::PathBuf;

const SERVER: &[&str] = &[
    "sv_bot", "sv_ccmds", "sv_client", "sv_game", "sv_init", "sv_main", "sv_net_chan", "sv_snapshot",
    "sv_world",
];

const HEADERS: &[&str] = &[
    "server/server.h", "game/q_shared.h", "game/surfaceflags.h", "game/g_public.h", "game/bg_public.h",
    "game/botlib.h", "qcommon/qcommon.h", "qcommon/qfiles.h", "qcommon/cm_public.h",
];

fn oracle() -> PathBuf {
    let keep = |f: &str| {
        f.strip_prefix("code/").is_some_and(|f| {
            HEADERS.contains(&f)
                || f.strip_prefix("server/").and_then(|f| f.strip_suffix(".c")).is_some_and(|f| SERVER.contains(&f))
        })
    };
    // the oracle's fixes for undefined behaviour in id's C, each the
    // defined behaviour the port takes (ub-patches/): applied after the
    // fork's patches
    q3headers::oracle(&PathBuf::from(std::env::var("OUT_DIR").unwrap()), keep, &["server"], &["ub-patches"])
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
