// usage: gen CODE OUT                       public header types and constants
//        gen CODE OUT FILE.c BLOCKLIST TYPES  the private types of FILE.c
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let code = &a[1];
    let out = &a[2];
    let mut b = bindgen::Builder::default()
        .clang_arg(format!("-I{}/game", code))
        .clang_arg(format!("-I{}/botlib", code))
        .clang_arg("-DBOTLIB")
        .derive_default(true)
        .derive_copy(true)
        .derive_debug(false)
        .layout_tests(true)
        .generate_comments(false)
        .default_enum_style(bindgen::EnumVariation::Consts)
        .opaque_type("_IO_FILE")
        .blocklist_type("_IO_.*|__off.*|__uint64_t")
        .ctypes_prefix("::std::ffi").default_macro_constant_type(bindgen::MacroTypeVariation::Signed)
        .blocklist_function(".*");
    if a.len() > 3 {
        b = b.header(a[3].clone()).blocklist_var(".*");
        for t in a[4].split(',') { if !t.is_empty() { b = b.blocklist_type(format!("^{}$", t)); } }
        for t in a[5].split(',') { b = b.allowlist_type(format!("^{}$", t)); }
    } else {
        b = b.header("wrapper.h")
            .allowlist_file(".*/(botlib/[a-z_0-9]+\\.h|game/(botlib|be_[a-z_]+)\\.h)")
            .allowlist_var("TT_.*")
            .allowlist_var("TT_.*")
            .allowlist_type("cplane_t|pc_token_t|fsMode_t|bsp_trace_t|qboolean|fileHandle_t|vec2_t|vec4_t");
    }
    b.generate().unwrap().write_to_file(out).unwrap();
}
