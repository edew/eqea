// Builds the C of code/ui that is not ported yet into the missionpack ui
// module, as CMakeLists.txt builds the native module (gnu90, -O2, signed
// char, wrapping signed overflow, MISSIONPACK).
//
// ui_main.c's vmMain is renamed vmMain_c while ui_main.c is C: the module's
// vmMain is Rust (transition.rs) and forwards to it, because a cdylib
// exports only the Rust module's own symbols.
//
// The list shrinks as files are ported; when it is empty no C is left.
const C_FILES: &[&str] = &["ui_main.c", "ui_atoms.c", "ui_gameinfo.c", "ui_players.c", "ui_shared.c", "ui_util.c"];

fn main() {
    // bg_public.h's and ui_shared.h's missionpack variants (rust/q3bg,
    // rust/q3uishared)
    println!("cargo::rustc-check-cfg=cfg(missionpack)");
    println!("cargo::rustc-cfg=missionpack");
    if C_FILES.is_empty() {
        return;
    }
    let code = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../code/ui");
    let mut b = cc::Build::new();
    b.include(&code)
        .flag("-std=gnu90")
        .flag("-fsigned-char")
        .flag("-fcommon")
        .flag("-fno-strict-aliasing")
        .flag("-fwrapv")
        .flag("-w")
        .opt_level(2)
        .define("NDEBUG", None)
        .define("MISSIONPACK", None)
        .define("vmMain", "vmMain_c");
    for f in C_FILES {
        b.file(code.join(f));
    }
    println!("cargo::rerun-if-changed={}", code.display());
    println!("cargo::rerun-if-changed={}", code.join("../game").display());
    println!("cargo::rerun-if-changed={}", code.join("../cgame/tr_types.h").display());
    println!("cargo::rerun-if-changed={}", code.join("../../ui/menudef.h").display());
    b.compile("q3ui_mp_c");
}
