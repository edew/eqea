// usage: gen CODE OUT                       public header types and constants
//        gen CODE OUT FILE.c BLOCKLIST TYPES  the private types of FILE.c
//        gen CODE OUT protos                  only the extern declarations
//                                             (functions and variables)
// In the first two forms the extern declarations are dropped; the third
// keeps only them (the headers' prototypes, which every module of
// q3renderer calls through, as the C does through tr_local.h).
use bindgen::callbacks::{IntKind, ParseCallbacks};

// GL's constants (gl.h, qgl.h) and the GL state bits (tr_local.h's GLS_*)
// are unsigned, as the GLenum/GLbitfield/unsigned parameters they go to;
// every other macro constant is a signed int.
#[derive(Debug)]
struct GlUnsigned;
impl ParseCallbacks for GlUnsigned {
    fn int_macro(&self, name: &str, value: i64) -> Option<IntKind> {
        if (name.starts_with("GL_") || name.starts_with("GLS_")) && value >= 0 && value <= u32::MAX as i64 {
            Some(IntKind::U32)
        } else {
            None
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let code = &a[1];
    let out = &a[2];
    let protos = a.len() == 4 && a[3] == "protos";
    let mut b = bindgen::Builder::default()
        .clang_arg(format!("-I{}/renderer", code))
        .clang_arg(format!("-I{}/game", code))
        .clang_arg(format!("-I{}/qcommon", code))
        .clang_arg(format!("-I{}/cgame", code))
        .clang_arg("-DUSE_SDL")
        .derive_default(true)
        .derive_copy(true)
        .derive_debug(false)
        .layout_tests(true)
        .generate_comments(false)
        .prepend_enum_name(false)
        .default_enum_style(bindgen::EnumVariation::Consts)
        .opaque_type("_IO_FILE")
        .blocklist_type("_IO_.*|__off.*")
        .parse_callbacks(Box::new(GlUnsigned))
        .ctypes_prefix("::std::ffi")
        .default_macro_constant_type(bindgen::MacroTypeVariation::Signed)
        ;
    if protos {
        b = b
            .header("wrapper.h")
            .allowlist_file(".*/(game|qcommon|renderer|cgame|jpeg-6)/[a-z_0-9]+\\.h")
            .blocklist_function("gl[A-Z].*");
    } else if a.len() > 3 {
        b = b.blocklist_function(".*").blocklist_var("qgl.*");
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
            .blocklist_function(".*")
            .blocklist_var("qgl.*")
            .header("wrapper.h")
            .allowlist_file(".*/(game|qcommon|renderer|cgame|jpeg-6)/[a-z_0-9]+\\.h")
            .allowlist_file(".*/GL/gl\\.h");
    }
    let s = b.generate().unwrap().to_string();
    // drop the extern blocks (q3renderer defines the globals), or keep
    // only them
    let mut o = String::new();
    let mut inside = false;
    for l in s.lines() {
        if !inside && (l.starts_with("extern \"C\" {") || l.starts_with("unsafe extern \"C\" {")) {
            inside = true;
            if protos {
                o.push_str("extern \"C\" {\n");
            }
            continue;
        }
        let keep = inside == protos;
        if inside && l == "}" {
            inside = false;
        }
        if keep {
            o.push_str(l);
            o.push('\n');
        }
    }
    std::fs::write(out, o).unwrap();
}
