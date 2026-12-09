// Compile the original C of each ported file, with its exported names
// prefixed by ref_, so tests can run the C and the Rust side by side.
//
// The C is id's, from the upstream/ submodule (id's last commit), copied
// into OUT_DIR and patched with upstream-patches/: the changes this branch
// made to those files (64-bit fixes, the files.c download fix...) before
// they were ported. A patch that does not apply stops the build.
use std::path::PathBuf;

// Every file the reference compiles or includes, under upstream/code
const ORACLE: &[&str] = &[
    "qcommon/md4.c",
    "qcommon/huffman.c",
    "qcommon/msg.c",
    "qcommon/cvar.c",
    "qcommon/cmd.c",
    "qcommon/unzip.c",
    "qcommon/files.c",
    "qcommon/cm_load.c",
    "qcommon/cm_patch.c",
    "qcommon/cm_polylib.c",
    "qcommon/cm_test.c",
    "qcommon/cm_trace.c",
    "qcommon/vm_interpreted.c",
    "qcommon/common.c",
    "qcommon/net_chan.c",
    "qcommon/vm.c",
    "game/q_shared.c",
    "game/q_math.c",
    "game/q_shared.h",
    "game/surfaceflags.h",
    "game/bg_public.h",
    "cgame/cg_public.h",
    "cgame/tr_types.h",
    "client/client.h",
    "client/keys.h",
    "client/snd_public.h",
    "qcommon/cm_public.h",
    "qcommon/qcommon.h",
    "qcommon/qfiles.h",
    "qcommon/cm_local.h",
    "qcommon/cm_patch.h",
    "qcommon/cm_polylib.h",
    "qcommon/unzip.h",
    "qcommon/vm_local.h",
    "renderer/tr_public.h",
    "ui/keycodes.h",
    "ui/ui_public.h",
];

// Copy ORACLE from upstream/code into OUT_DIR/oracle/code and apply the
// shared patches; returns OUT_DIR/oracle/code.
fn oracle() -> PathBuf {
    let keep = |f: &str| f.strip_prefix("code/").is_some_and(|f| ORACLE.contains(&f));
    q3headers::oracle(&PathBuf::from(std::env::var("OUT_DIR").unwrap()), keep, &[], &[])
}

fn main() {
    let code = oracle();
    let files = [
        "qcommon/md4.c",
        "qcommon/huffman.c",
        "qcommon/msg.c",
        "game/q_shared.c",
        "qcommon/unzip.c",
    ];
    let mut b = cc::Build::new();
    b.include(&code)
        .include(code.join("qcommon"))
        .include(code.join("game"))
        .flag("-include")
        .flag(&format!("{}/src/rename.h", std::env::var("CARGO_MANIFEST_DIR").unwrap()))
        .flag("-std=gnu99")
        .flag("-fno-strict-aliasing")
        .flag("-w")
        // locals the C reads before writing (unzip.c's fields read past
        // the end of a file) are 0, as the ports make them
        .flag("-ftrivial-auto-var-init=zero")
        .file("src/shim.c")
        .file("src/cvar_ref.c")
        .file("src/cmd_ref.c")
        // files.c, with reset and inspection functions
        .file("src/fs_ref.c");
    for f in files {
        b.file(code.join(f));
    }
    // The collision map, built as the engine is (-DNDEBUG compiles out
    // CM_Trace's assert), with q_math.c, which is not renamed: the C and the
    // Rust share it as they do in the game.
    let cm_files = [
        "qcommon/cm_load.c",
        "qcommon/cm_patch.c",
        "qcommon/cm_polylib.c",
        "qcommon/cm_test.c",
        "qcommon/cm_trace.c",
        "game/q_math.c",
    ];
    let mut cmb = cc::Build::new();
    cmb.include(&code)
        .include(code.join("qcommon"))
        .include(code.join("game"))
        .flag("-include")
        .flag(&format!("{}/src/rename.h", std::env::var("CARGO_MANIFEST_DIR").unwrap()))
        .flag("-std=gnu99")
        .flag("-fno-strict-aliasing")
        .flag("-fwrapv")
        .flag("-fsigned-char")
        .flag("-w")
        .flag("-ftrivial-auto-var-init=zero")
        .define("NDEBUG", None)
        .file("src/cm_ref.c");
    for f in cm_files {
        cmb.file(code.join(f));
    }
    println!("cargo:rerun-if-changed=src/cm_ref.c");
    cmb.compile("q3ref_cm");

    println!("cargo:rerun-if-changed=src/rename.h");
    println!("cargo:rerun-if-changed=src/shim.c");
    println!("cargo:rerun-if-changed=src/listfiles.c");
    println!("cargo:rerun-if-changed=src/cvar_ref.c");
    println!("cargo:rerun-if-changed=src/cmd_ref.c");
    println!("cargo:rerun-if-changed=src/fs_ref.c");
    b.compile("q3ref");

    // common.c, net_chan.c and vm.c, with their own prefix (crename.h):
    // cref_*, calling the reference above and cref_stubs.c
    let mut cref = cc::Build::new();
    cref.include(&code)
        .include(code.join("qcommon"))
        .include(code.join("game"))
        .include(&format!("{}/src", std::env::var("CARGO_MANIFEST_DIR").unwrap()))
        .flag("-include")
        .flag(&format!("{}/src/crename.h", std::env::var("CARGO_MANIFEST_DIR").unwrap()))
        .flag("-std=gnu99")
        .flag("-fno-strict-aliasing")
        .flag("-fwrapv")
        .flag("-fsigned-char")
        .flag("-w")
        .file("src/cref_stubs.c");
    for f in ["qcommon/common.c", "qcommon/net_chan.c", "qcommon/vm.c"] {
        cref.file(code.join(f));
    }
    println!("cargo:rerun-if-changed=src/crename.h");
    println!("cargo:rerun-if-changed=src/cref_stubs.c");
    println!("cargo:rerun-if-changed=src/platform_stubs.h");
    cref.compile("q3ref_common");

    // vm_interpreted.c as the engine builds it (-O2, -fwrapv,
    // -fsigned-char): with two NaN operands, OP_ADDF and OP_MULF give
    // whichever NaN the compiler put first, and -O0 puts opStack[0] first
    let mut vmi = cc::Build::new();
    vmi.include(&code)
        .include(code.join("qcommon"))
        .include(code.join("game"))
        .flag("-include")
        .flag(&format!("{}/src/rename.h", std::env::var("CARGO_MANIFEST_DIR").unwrap()))
        .flag("-std=gnu99")
        .flag("-fno-strict-aliasing")
        .flag("-fwrapv")
        .flag("-fsigned-char")
        .flag("-w")
        .flag("-ftrivial-auto-var-init=zero")
        .opt_level(2)
        .file(code.join("qcommon/vm_interpreted.c"));
    vmi.compile("q3ref_vmi");

    // What the port's files.rs calls back into, with the names unchanged
    cc::Build::new()
        .include(code.join("qcommon"))
        .include(code.join("game"))
        .include(&format!("{}/src", std::env::var("CARGO_MANIFEST_DIR").unwrap()))
        .flag("-std=gnu99")
        .flag("-w")
        .file("src/shim_rust.c")
        .compile("q3ref_rust");
    println!("cargo:rerun-if-changed=src/shim_rust.c");
}
