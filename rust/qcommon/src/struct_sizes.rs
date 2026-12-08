//! q_struct_sizes.c: compile-time checks that structs read from files,
//! sent over the network or shared with 32-bit QVMs keep the sizes they had
//! in the original 32-bit build. Nothing here runs: a wrong size fails the
//! build. The types come from bindgen on the C headers (src/struct_sizes.h);
//! when the headers go, the hand-written Rust structs take these asserts.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, dead_code, clippy::all)]

mod c {
    #![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, dead_code, improper_ctypes, clippy::all)]
    include!(concat!(env!("OUT_DIR"), "/struct_sizes_sys.rs"));
}

macro_rules! assert_size {
    ($t:ident, $n:expr) => {
        const _: () = assert!(std::mem::size_of::<c::$t>() == $n, stringify!($t));
    };
}


// BSP files (qfiles.h)
assert_size!(lump_t, 8);
assert_size!(dheader_t, 144);
assert_size!(dmodel_t, 40);
assert_size!(dshader_t, 72);
assert_size!(dplane_t, 16);
assert_size!(dnode_t, 36);
assert_size!(dleaf_t, 48);
assert_size!(dbrushside_t, 8);
assert_size!(dbrush_t, 12);
assert_size!(dfog_t, 72);
assert_size!(drawVert_t, 44);
assert_size!(dsurface_t, 104);

// MD3 and MD4 models (qfiles.h)
assert_size!(md3Frame_t, 56);
assert_size!(md3Tag_t, 112);
assert_size!(md3Surface_t, 108);
assert_size!(md3Shader_t, 68);
assert_size!(md3Triangle_t, 12);
assert_size!(md3St_t, 8);
assert_size!(md3XyzNormal_t, 8);
assert_size!(md3Header_t, 108);
assert_size!(md4Weight_t, 20);
assert_size!(md4Vertex_t, 44);
assert_size!(md4Triangle_t, 12);
assert_size!(md4Surface_t, 168);
assert_size!(md4Bone_t, 48);
assert_size!(md4Frame_t, 88);
assert_size!(md4LOD_t, 12);
assert_size!(md4Header_t, 100);

// QVM files (qfiles.h)
assert_size!(vmHeader_t, 32);

// AAS files (aasfile.h)
assert_size!(aas_lump_t, 8);
assert_size!(aas_header_t, 124);
assert_size!(aas_bbox_t, 32);
assert_size!(aas_reachability_t, 44);
assert_size!(aas_areasettings_t, 28);
assert_size!(aas_portal_t, 20);
assert_size!(aas_cluster_t, 16);
assert_size!(aas_plane_t, 20);
assert_size!(aas_edge_t, 8);
assert_size!(aas_face_t, 24);
assert_size!(aas_area_t, 48);
assert_size!(aas_node_t, 12);

// Network and demos (q_shared.h)
assert_size!(entityState_t, 208);
assert_size!(playerState_t, 468);
assert_size!(usercmd_t, 24);
assert_size!(gameState_t, 20100);

// Shared with game modules through the syscall interface
assert_size!(vmCvar_t, 272);
assert_size!(cplane_t, 20);
assert_size!(trace_t, 56);
assert_size!(markFragment_t, 8);
assert_size!(orientation_t, 48);
assert_size!(glyphInfo_t, 80);
assert_size!(fontInfo_t, 20548);
assert_size!(qtime_t, 36);
assert_size!(entityShared_t, 308);
assert_size!(sharedEntity_t, 516);
assert_size!(snapshot_t, 53772);
assert_size!(polyVert_t, 24);
assert_size!(refEntity_t, 140);
assert_size!(refdef_t, 368);
assert_size!(glconfig_t, 11332);
assert_size!(uiClientState_t, 3084);
assert_size!(bot_input_t, 40);
assert_size!(bsp_trace_t, 84);
assert_size!(bot_entitystate_t, 112);
assert_size!(aas_entityinfo_t, 140);
assert_size!(aas_areainfo_t, 52);
assert_size!(aas_clientmove_t, 84);
assert_size!(aas_altroutegoal_t, 24);
assert_size!(aas_predictroute_t, 36);
assert_size!(bot_goal_t, 56);
assert_size!(bot_initmove_t, 68);
assert_size!(bot_moveresult_t, 52);
assert_size!(bot_avoidspot_t, 20);
assert_size!(bot_match_t, 328);
assert_size!(weaponinfo_t, 552);

// bot_consolemessage_t ends with list pointers the engine keeps to itself
// (see BotNextConsoleMessage); the fields copied to the game module must
// sit where a 32-bit QVM has them.
const _: () = assert!(std::mem::offset_of!(c::bot_consolemessage_t, message) == 12);
