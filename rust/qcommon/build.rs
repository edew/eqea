// Generate Rust bindings for the engine's C structs, so the ports use the
// C layout itself rather than a hand-written copy of it.
fn main() {
    let code = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../code");
    for h in [
        "game/q_shared.h",
        "qcommon/qcommon.h",
        "game/surfaceflags.h",
        "qcommon/qfiles.h",
        "qcommon/cm_local.h",
        "qcommon/cm_patch.h",
        "qcommon/cm_polylib.h",
    ] {
        println!("cargo:rerun-if-changed={}", code.join(h).display());
    }
    println!("cargo:rerun-if-changed=src/sys.h");
    let bindings = bindgen::Builder::default()
        .header("src/sys.h")
        .clang_arg(format!("-I{}", code.join("game").display()))
        .clang_arg(format!("-I{}", code.join("qcommon").display()))
        .allowlist_type("msg_t|cvar_t|vmCvar_t|usercmd_t|entityState_t|playerState_t|unz_s|unz_file_info|unz_global_info|tm_unz|unz_file_info_internal")
        // cm_*.c: the BSP file format and the collision map
        .allowlist_type("trace_t|cplane_t|lump_t|dheader_t|dmodel_t|dshader_t|dplane_t|dnode_t|dleaf_t|dbrushside_t|dbrush_t|drawVert_t|dsurface_t")
        .allowlist_type("clipMap_t|cNode_t|cLeaf_t|cmodel_t|cbrushside_t|cbrush_t|cPatch_t|cArea_t|sphere_t|traceWork_t|leafList_t")
        .allowlist_type("patchPlane_t|facet_t|patchCollide_t|cGrid_t|winding_t")
        .allowlist_type("vm_t|vm_s|vmHeader_t")
        .derive_default(true)
        .layout_tests(true)
        .generate()
        .expect("bindgen failed on src/sys.h");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("sys.rs");
    bindings.write_to_file(out).expect("cannot write sys.rs");

    // FS_Printf is variadic, which stable Rust cannot define: it stays C
    println!("cargo:rerun-if-changed=src/fs_printf.c");
    cc::Build::new()
        .include(code.join("game"))
        .include(code.join("qcommon"))
        .flag("-std=gnu99")
        .flag("-w")
        .file("src/fs_printf.c")
        .compile("fs_printf");
}
