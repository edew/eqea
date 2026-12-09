// Bindings for the engine's C structs the platform layer shares (sysEvent_t,
// netadr_t, msg_t, field_t, cvar_t), from the headers in code/, and
// unix_main.c's __DATE__ and __TIME__ for Sys_PrintBinVersion.
fn main() {
    let now = |fmt: &str, dflt: &str| {
        std::process::Command::new("date")
            .env("LC_ALL", "C")
            .arg(fmt)
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim_end().to_string())
            .unwrap_or_else(|| dflt.to_string())
    };
    // "Mmm dd yyyy", the day padded with a space, and "hh:mm:ss"
    println!("cargo:rustc-env=Q3_BUILD_DATE={}", now("+%b %e %Y", "Jan  1 1970"));
    println!("cargo:rustc-env=Q3_BUILD_TIME={}", now("+%H:%M:%S", "00:00:00"));

    let code = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../code");
    for h in ["game/q_shared.h", "qcommon/qcommon.h"] {
        println!("cargo:rerun-if-changed={}", code.join(h).display());
    }
    println!("cargo:rerun-if-changed=src/sys.h");
    let bindings = bindgen::Builder::default()
        .header("src/sys.h")
        .clang_arg(format!("-I{}", code.join("game").display()))
        .clang_arg(format!("-I{}", code.join("qcommon").display()))
        .allowlist_type("sysEvent_t|netadr_t|msg_t|field_t|cvar_t")
        .allowlist_var("MAX_MSGLEN|MAX_EDIT_LINE|PORT_SERVER|PORT_ANY|CPUID_GENERIC")
        .derive_default(true)
        .derive_copy(true)
        .layout_tests(true)
        .generate()
        .expect("bindgen failed on src/sys.h");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("sys.rs");
    bindings.write_to_file(out).expect("cannot write sys.rs");
}
