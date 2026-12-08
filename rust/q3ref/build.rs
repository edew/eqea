// Compile the original C of each ported file, with its exported names
// prefixed by ref_, so tests can run the C and the Rust side by side.
fn main() {
    let code = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../code");
    let files = ["qcommon/md4.c", "qcommon/huffman.c", "qcommon/msg.c", "game/q_shared.c", "qcommon/unzip.c", "qcommon/vm_interpreted.c"];
    let mut b = cc::Build::new();
    b.include(code.join("qcommon"))
        .include(code.join("game"))
        .flag("-include")
        .flag(concat!(env!("CARGO_MANIFEST_DIR"), "/src/rename.h"))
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
        println!("cargo:rerun-if-changed={}", code.join(f).display());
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
    cmb.include(code.join("qcommon"))
        .include(code.join("game"))
        .flag("-include")
        .flag(concat!(env!("CARGO_MANIFEST_DIR"), "/src/rename.h"))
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
        println!("cargo:rerun-if-changed={}", code.join(f).display());
    }
    for h in ["qcommon/cm_local.h", "qcommon/cm_patch.h", "qcommon/cm_polylib.h", "qcommon/qfiles.h"] {
        println!("cargo:rerun-if-changed={}", code.join(h).display());
    }
    println!("cargo:rerun-if-changed=src/cm_ref.c");
    cmb.compile("q3ref_cm");

    println!("cargo:rerun-if-changed=src/rename.h");
    println!("cargo:rerun-if-changed=src/shim.c");
    println!("cargo:rerun-if-changed=src/cvar_ref.c");
    println!("cargo:rerun-if-changed=src/cmd_ref.c");
    println!("cargo:rerun-if-changed={}", code.join("qcommon/cmd.c").display());
    println!("cargo:rerun-if-changed={}", code.join("qcommon/cvar.c").display());
    println!("cargo:rerun-if-changed={}", code.join("qcommon/files.c").display());
    println!("cargo:rerun-if-changed=src/fs_ref.c");
    println!("cargo:rerun-if-changed={}", code.join("qcommon/vm_local.h").display());
    b.compile("q3ref");

    // What the port's files.rs calls back into, with the names unchanged
    cc::Build::new()
        .include(code.join("qcommon"))
        .include(code.join("game"))
        .flag("-std=gnu99")
        .flag("-w")
        .file("src/shim_rust.c")
        .compile("q3ref_rust");
    println!("cargo:rerun-if-changed=src/shim_rust.c");
}
