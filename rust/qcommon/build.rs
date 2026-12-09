// Generate Rust bindings for the engine's C structs, so the ports use the
// C layout itself rather than a hand-written copy of it.
fn main() {
    // __DATE__ for Com_Init's banner and the version cvar: "Mmm dd yyyy",
    // the day padded with a space
    let date = std::process::Command::new("date")
        .env("LC_ALL", "C")
        .arg("+%b %e %Y")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim_end().to_string())
        .unwrap_or_else(|| "Jan  1 1970".to_string());
    println!("cargo:rustc-env=Q3_BUILD_DATE={date}");
    let code = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../code");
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
        // common.c, net_chan.c
        .allowlist_type("sysEvent_t|netadr_t|field_t|qtime_t|netchan_t|netsrc_t")
        .derive_default(true)
        .layout_tests(true)
        .generate()
        .expect("bindgen failed on src/sys.h");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("sys.rs");
    bindings.write_to_file(out).expect("cannot write sys.rs");

    // q_struct_sizes.c: the sizes of file, network and QVM-shared structs,
    // asserted at compile time in src/struct_sizes.rs
    println!("cargo:rerun-if-changed=src/struct_sizes.h");
    let sizes = bindgen::Builder::default()
        .header("src/struct_sizes.h")
        .clang_arg(format!("-I{}", code.join("game").display()))
        .clang_arg(format!("-I{}", code.join("qcommon").display()))
        .clang_arg(format!("-I{}", code.join("cgame").display()))
        .allowlist_type("lump_t|dheader_t|dmodel_t|dshader_t|dplane_t|dnode_t|dleaf_t|dbrushside_t|dbrush_t|dfog_t|drawVert_t|dsurface_t|md3Frame_t|md3Tag_t|md3Surface_t|md3Shader_t|md3Triangle_t|md3St_t|md3XyzNormal_t|md3Header_t|md4Weight_t|md4Vertex_t|md4Triangle_t|md4Surface_t|md4Bone_t|md4Frame_t|md4LOD_t|md4Header_t|vmHeader_t|aas_lump_t|aas_header_t|aas_bbox_t|aas_reachability_t|aas_areasettings_t|aas_portal_t|aas_cluster_t|aas_plane_t|aas_edge_t|aas_face_t|aas_area_t|aas_node_t|entityState_t|playerState_t|usercmd_t|gameState_t|vmCvar_t|cplane_t|trace_t|markFragment_t|orientation_t|glyphInfo_t|fontInfo_t|qtime_t|entityShared_t|sharedEntity_t|snapshot_t|polyVert_t|refEntity_t|refdef_t|glconfig_t|uiClientState_t|bot_input_t|bsp_trace_t|bot_entitystate_t|aas_entityinfo_t|aas_areainfo_t|aas_clientmove_t|aas_altroutegoal_t|aas_predictroute_t|bot_goal_t|bot_initmove_t|bot_moveresult_t|bot_avoidspot_t|bot_match_t|weaponinfo_t|bot_consolemessage_t")
        .layout_tests(false)
        .generate()
        .expect("bindgen failed on src/struct_sizes.h");
    sizes
        .write_to_file(std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("struct_sizes_sys.rs"))
        .expect("cannot write struct_sizes_sys.rs");
}
