// usage: gen CODE OUT
// The engine's own structs (qcommon::sys) are blocklisted: types.rs uses
// those, so a client_t's netchan_t is the netchan_t qcommon's functions take.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let code = &a[1];
    let out = &a[2];
    let engine = "entityState_s|entityState_t|playerState_s|playerState_t|usercmd_s|usercmd_t|msg_t|netchan_t|\
                  netadr_t|netadrtype_t|netsrc_t|cvar_s|cvar_t|vm_s|vm_t|trace_t|cplane_s|cplane_t|vec3_t|vec_t|\
                  qboolean|byte|cmodel_s|trajectory_t|trType_t|vmCvar_t|qtime_s|qtime_t|vmSymbol_s|vmHeader_t";
    let mut b = bindgen::Builder::default()
        .header("wrapper.h")
        .clang_arg(format!("-I{}", code))
        .derive_default(true)
        .derive_copy(true)
        .derive_debug(false)
        .layout_tests(true)
        .generate_comments(false)
        .default_enum_style(bindgen::EnumVariation::Consts)
        .prepend_enum_name(false)
        .ctypes_prefix("::std::ffi")
        .default_macro_constant_type(bindgen::MacroTypeVariation::Signed)
        .blocklist_function(".*")
        .allowlist_type(
            "svEntity_t|server_t|clientSnapshot_t|client_t|netchan_buffer_t|challenge_t|serverStatic_t|\
             serverState_t|clientState_t|sharedEntity_t|entityShared_t|botlib_import_t|botlib_export_t|\
             aas_export_t|ea_export_t|ai_export_t|bsp_trace_t|bsp_surface_t|gameImport_t|gameExport_t|\
             svc_ops_e|clc_ops_e|gametype_t|ha_pref|persEnum_t|sharedTraps_t|memtag_t|errorParm_t|\
             cbufExec_t|vmInterpret_t|clipHandle_t",
        )
        .allowlist_var(
            "MAX_[A-Z_]*|PACKET_[A-Z]*|GENTITYNUM_BITS|ENTITYNUM_[A-Z]*|SNAPFLAG_[A-Z_]*|CVAR_[A-Z]*|CS_[A-Z_]*|\
             SVF_[A-Z]*|CONTENTS_[A-Z_]*|SOLID_BMODEL|PROTOCOL_VERSION|PORT_[A-Z]*|AUTHORIZE_[A-Z_]*|\
             MASTER_SERVER_NAME|BASEGAME|PRT_[A-Z]*|BOTLIB_API_VERSION|BUTTON_[A-Z_]*|SV_ENCODE_START|\
             SV_DECODE_START|S_COLOR_[A-Z]*|GAME_API_VERSION|MAX_CHALLENGES|MAX_MASTERS",
        );
    for t in engine.split('|') {
        b = b.blocklist_type(format!("^{}$", t));
    }
    b.generate().unwrap().write_to_file(out).unwrap();
}
