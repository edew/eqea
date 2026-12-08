// Compile the original C of each ported file, with its exported names
// prefixed by ref_, so tests can run the C and the Rust side by side.
fn main() {
    let code = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../code");
    let files = ["qcommon/md4.c", "qcommon/huffman.c", "qcommon/msg.c", "game/q_shared.c", "qcommon/unzip.c"];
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
        .file("src/cmd_ref.c");
    for f in files {
        b.file(code.join(f));
        println!("cargo:rerun-if-changed={}", code.join(f).display());
    }
    println!("cargo:rerun-if-changed=src/rename.h");
    println!("cargo:rerun-if-changed=src/shim.c");
    println!("cargo:rerun-if-changed=src/cvar_ref.c");
    println!("cargo:rerun-if-changed=src/cmd_ref.c");
    println!("cargo:rerun-if-changed={}", code.join("qcommon/cmd.c").display());
    println!("cargo:rerun-if-changed={}", code.join("qcommon/cvar.c").display());
    b.compile("q3ref");
}
