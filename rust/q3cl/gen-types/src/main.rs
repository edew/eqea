// usage: gen CODE OUT                       public header types and constants
//        gen CODE OUT FILE.c BLOCKLIST TYPES  the private types of FILE.c
// Extern variable declarations are dropped: q3cl defines the client's
// globals itself.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let code = &a[1];
    let out = &a[2];
    let mut b = bindgen::Builder::default()
        .clang_arg(format!("-I{}/game", code))
        .clang_arg(format!("-I{}/qcommon", code))
        .clang_arg(format!("-I{}/client", code))
        .clang_arg(format!("-I{}/cgame", code))
        .clang_arg(format!("-I{}/ui", code))
        .clang_arg(format!("-I{}/renderer", code))
        .derive_default(true)
        .derive_copy(true)
        .derive_debug(false)
        .layout_tests(true)
        .generate_comments(false)
        .prepend_enum_name(false)
        .default_enum_style(bindgen::EnumVariation::Consts)
        .opaque_type("_IO_FILE")
        .ctypes_prefix("::std::ffi")
        .default_macro_constant_type(bindgen::MacroTypeVariation::Signed)
        .blocklist_function(".*");
    if a.len() > 3 {
        b = b.header(a[3].clone()).blocklist_var(".*");
        for t in a[4].split(',') {
            if !t.is_empty() {
                b = b.blocklist_type(format!("^{}$", t));
            }
        }
        for t in a[5].split(',') {
            b = b.allowlist_type(format!("^{}$", t));
        }
    } else {
        b = b
            .header("wrapper.h")
            .allowlist_file(".*/(game|qcommon|client|cgame|ui|renderer)/[a-z_0-9]+\\.h");
    }
    let s = b.generate().unwrap().to_string();
    // drop the extern blocks (variables: q3cl defines them)
    let mut o = String::new();
    let mut skip = 0;
    for l in s.lines() {
        if skip == 0 && (l.starts_with("extern \"C\" {") || l.starts_with("unsafe extern \"C\" {")) {
            skip = 1;
            continue;
        }
        if skip > 0 {
            if l == "}" {
                skip = 0;
            }
            continue;
        }
        o.push_str(l);
        o.push('\n');
    }
    std::fs::write(out, o).unwrap();
}
