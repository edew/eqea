// Bindings for the C structs and constants the SDL layer and linux_qgl.c
// share with the renderer (glconfig_t, glstate_t, refimport_t), the client
// (clientStatic_t, the key numbers) and the sound code (dma_t), from the
// headers in code/, built as quake3 builds them (USE_SDL).
fn main() {
    let code = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../code");
    for h in [
        "game/q_shared.h",
        "qcommon/qcommon.h",
        "renderer/tr_local.h",
        "renderer/tr_public.h",
        "renderer/qgl.h",
        "cgame/tr_types.h",
        "client/client.h",
        "client/keys.h",
        "client/snd_local.h",
        "ui/keycodes.h",
    ] {
        println!("cargo:rerun-if-changed={}", code.join(h).display());
    }
    println!("cargo:rerun-if-changed=src/sys.h");
    let bindings = bindgen::Builder::default()
        .header("src/sys.h")
        .clang_arg(format!("-I{}", code.display()))
        .clang_arg(format!("-I{}", code.join("renderer").display()))
        .clang_arg("-DUSE_SDL")
        .allowlist_type("glconfig_t|glstate_t|refimport_t|clientStatic_t|dma_t|cvar_t|keyNum_t|sysEventType_t")
        .allowlist_type("printParm_t|errorParm_t|cbufExec_t|textureCompression_t|glDriverType_t|glHardwareType_t|joystickAxis_t")
        .allowlist_var("KEYCATCH_CONSOLE|CVAR_ARCHIVE|CVAR_LATCH|CVAR_TEMP|GL_VENDOR|GL_RENDERER|GL_VERSION|GL_EXTENSIONS|GL_MAX_ACTIVE_TEXTURES_ARB")
        .prepend_enum_name(false)
        .derive_default(true)
        .layout_tests(true)
        .generate()
        .expect("bindgen failed on src/sys.h");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("sys.rs");
    bindings.write_to_file(out).expect("cannot write sys.rs");
}
