// Compile id's botlib C, with its exported names prefixed by ref_, so the
// q3botlib tests can run the C and the Rust side by side.
//
// The C is id's, from the upstream/ submodule, copied into OUT_DIR and
// patched with upstream-patches/botlib/*.patch (the 64-bit fixes this branch
// made to code/botlib before porting it), with those patches in
// upstream-patches/ whose files are copied here (q_shared.h), then with
// ub-patches/*.patch (where the port's defined behaviour differs from id's
// C). A patch that does not apply stops the build.
//
// Built as the engine built code/botlib (CMakeLists.txt, before the port): gnu90,
// -DBOTLIB, signed char, wrapping ints, common symbols.
use std::path::PathBuf;

const BOTLIB: &[&str] = &[
    "be_aas_bspq3", "be_aas_cluster", "be_aas_debug", "be_aas_entity", "be_aas_file",
    "be_aas_main", "be_aas_move", "be_aas_optimize", "be_aas_reach", "be_aas_route",
    "be_aas_routealt", "be_aas_sample", "be_ai_char", "be_ai_chat", "be_ai_gen", "be_ai_goal",
    "be_ai_move", "be_ai_weap", "be_ai_weight", "be_ea", "be_interface", "l_crc", "l_libvar",
    "l_log", "l_memory", "l_precomp", "l_script", "l_struct",
];

const HEADERS: &[&str] = &[
    "botlib/aasfile.h", "botlib/be_aas_bsp.h", "botlib/be_aas_cluster.h", "botlib/be_aas_debug.h",
    "botlib/be_aas_def.h", "botlib/be_aas_entity.h", "botlib/be_aas_file.h", "botlib/be_aas_funcs.h",
    "botlib/be_aas_main.h", "botlib/be_aas_move.h", "botlib/be_aas_optimize.h", "botlib/be_aas_reach.h",
    "botlib/be_aas_route.h", "botlib/be_aas_routealt.h", "botlib/be_aas_sample.h", "botlib/be_ai_weight.h",
    "botlib/be_interface.h", "botlib/l_crc.h", "botlib/l_libvar.h", "botlib/l_log.h", "botlib/l_memory.h",
    "botlib/l_precomp.h", "botlib/l_script.h", "botlib/l_struct.h", "botlib/l_utils.h",
    "game/q_shared.h", "game/surfaceflags.h", "game/botlib.h", "game/be_aas.h", "game/be_ai_char.h",
    "game/be_ai_chat.h", "game/be_ai_gen.h", "game/be_ai_goal.h", "game/be_ai_move.h", "game/be_ai_weap.h",
    "game/be_ea.h",
];

fn oracle() -> PathBuf {
    let keep = |f: &str| {
        f.strip_prefix("code/").is_some_and(|f| {
            HEADERS.contains(&f)
                || f.strip_prefix("botlib/").and_then(|f| f.strip_suffix(".c")).is_some_and(|f| BOTLIB.contains(&f))
        })
    };
    q3headers::oracle(&PathBuf::from(std::env::var("OUT_DIR").unwrap()), keep, &["botlib"], &["ub-patches"])
}

fn main() {
    let code = oracle();
    let mut b = cc::Build::new();
    b.include(code.join("botlib"))
        .include(code.join("game"))
        .flag("-include")
        .flag(&format!("{}/src/rename.h", std::env::var("CARGO_MANIFEST_DIR").unwrap()))
        .flag("-std=gnu90")
        .flag("-fsigned-char")
        .flag("-fwrapv")
        .flag("-fno-strict-aliasing")
        .flag("-fcommon")
        .flag("-w")
        // locals the C reads before writing (PS_ExpectTokenType's str) are
        // 0, as the port makes them
        .flag("-ftrivial-auto-var-init=zero")
        .opt_level(2)
        .define("BOTLIB", None)
        .define("NDEBUG", None);
    for f in BOTLIB {
        b.file(code.join(format!("botlib/{f}.c")));
    }
    b.compile("q3ref_botlib");
    println!("cargo:rerun-if-changed=src/rename.h");

    // The test side, names unchanged: the botlib_import_t the tests hand to
    // both libraries, and the engine functions the botlib and q3shared call.
    cc::Build::new()
        .include(code.join("botlib"))
        .include(code.join("game"))
        .flag("-std=gnu99")
        .flag("-fsigned-char")
        .flag("-w")
        .define("BOTLIB", None)
        .file("src/import.c")
        .file("src/shim.c")
        .file("src/layout.c")
        .compile("q3ref_botlib_support");
    for f in ["src/import.c", "src/shim.c", "src/layout.c"] {
        println!("cargo:rerun-if-changed={f}");
    }
}
