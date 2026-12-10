//! `cargo xtask gen-types [--check]`: writes rust/q3types from id's headers
//! (q3headers: upstream/code with upstream-patches/), so that no crate runs
//! bindgen at build time.
//!
//! Each module of [`MODULES`] is its own translation unit (its headers,
//! built as quake3 builds them: USE_SDL, no MISSIONPACK), and keeps only
//! the items defined in its own headers
//! (`allowlist_file`, not recursive), so every type, constant and enum is
//! generated exactly once and the modules refer to each other through
//! `use crate::*`. Function and extern-variable declarations are dropped:
//! q3types holds only types and constants.
//!
//! It writes:
//! - `q3types/src/<module>.rs`, one per [`MODULES`] entry, and
//!   `q3types/src/lib.rs`;
//! - `q3types/tests/layout/<module>.c` and `q3types/tests/layout/rust.rs`:
//!   the size and alignment of every struct and union and the offset of
//!   every named field, as the C compiler and as rustc lay them out
//!   (tests/layout.rs compiles the C against the same headers and compares).
//!
//! With `--check` it writes nothing and fails if any file would change.
//! The output is a function of the headers, bindgen (Cargo.lock), libclang
//! and rustfmt only: rerunning on an unchanged tree gives the same bytes.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The defines the headers are read with, as quake3 builds them (the C
/// layout test uses the same).
pub const DEFINES: &[&str] = &["USE_SDL"];

/// A module of q3types. Modules are named after their header
/// (`q_shared_h`): a glob import of q3types brings the module names along,
/// and `qcommon`, `cm` or `client` would clash with the crates and modules
/// of those names.
pub struct Module {
    pub name: &'static str,
    /// the headers its translation unit includes (under code/, in order)
    pub includes: &'static [&'static str],
    /// the headers whose items it holds: a regex of paths under code/
    pub headers: &'static str,
    /// types and constants it takes from other headers (none of whose
    /// other items go anywhere): regexes
    pub types: &'static str,
    pub vars: &'static str,
    /// the same with MISSIONPACK defined, or the generator stops
    pub both_games: bool,
    /// Rust appended as is
    pub extra: &'static str,
}

const fn m(name: &'static str, includes: &'static [&'static str], headers: &'static str) -> Module {
    Module { name, includes, headers, types: "", vars: "", both_games: false, extra: "" }
}

const QS: &str = "game/q_shared.h";
const QC: &str = "qcommon/qcommon.h";

/// One translation unit per module: client.h and server.h both include
/// bg_public.h, which has no include guard, and tr_local.h and cm_patch.h
/// define MAX_GRID_SIZE differently (65 and 129: the renderer keeps its own).
pub const MODULES: &[Module] = &[
    m("q_shared_h", &[QS], r"game/q_shared\.h"),
    m("surfaceflags_h", &[QS], r"game/surfaceflags\.h"),
    m("qfiles_h", &[QS, "qcommon/qfiles.h"], r"qcommon/qfiles\.h"),
    m("qcommon_h", &[QS, QC], r"qcommon/(qcommon|cm_public)\.h"),
    Module {
        // stdio's FILE, which unz_s points to and only libc reads
        extra: "\n/// stdio.h's `FILE`, opaque\npub type FILE = ::core::ffi::c_void;\n",
        ..m("unzip_h", &[QS, QC, "qcommon/unzip.h"], r"qcommon/unzip\.h")
    },
    m("cm_local_h", &[QS, QC, "qcommon/cm_local.h", "qcommon/cm_patch.h"], r"qcommon/cm_(local|patch|polylib)\.h"),
    m("vm_local_h", &[QS, QC, "qcommon/vm_local.h"], r"qcommon/vm_local\.h"),
    m("tr_types_h", &[QS, "cgame/tr_types.h"], r"cgame/tr_types\.h"),
    m("tr_public_h", &[QS, QC, "renderer/tr_public.h"], r"renderer/tr_public\.h"),
    // the one renderer-internal struct another crate touches (q3sdl clears
    // the renderer's glState)
    Module { types: "glstate_t", ..m("tr_local_h", &["renderer/tr_local.h"], "") },
    m("keycodes_h", &["ui/keycodes.h"], r"ui/keycodes\.h"),
    m("client_h", &["client/client.h", "client/snd_local.h"], r"client/(client|keys|snd_public|snd_local)\.h"),
    m("server_h", &["server/server.h"], r"server/server\.h"),
    m("g_public_h", &[QS, "game/g_public.h"], r"game/g_public\.h"),
    m("cg_public_h", &[QS, "cgame/tr_types.h", "cgame/cg_public.h"], r"cgame/cg_public\.h"),
    m("ui_public_h", &[QS, "cgame/tr_types.h", "ui/ui_public.h"], r"ui/ui_public\.h"),
    m(
        "botlib_h",
        &[
            QS,
            "game/botlib.h",
            "game/be_aas.h",
            "game/be_ai_char.h",
            "game/be_ai_chat.h",
            "game/be_ai_gen.h",
            "game/be_ai_goal.h",
            "game/be_ai_move.h",
            "game/be_ai_weap.h",
            "game/be_ea.h",
        ],
        r"game/(botlib|be_aas|be_ai_[a-z]+|be_ea)\.h",
    ),
    m("aasfile_h", &[QS, "botlib/aasfile.h"], r"botlib/aasfile\.h"),
    // bg_public.h differs between baseq3 and Team Arena (its types stay in
    // q3bg), but the engine reads the game types and the configstring
    // indices, which are the same in both
    Module { types: "gametype_t", vars: r"CS_[A-Z_]+", both_games: true, ..m("bg_public_h", &[QS, "game/bg_public.h"], "") },
];

/// A module's translation unit.
pub fn wrapper(m: &Module) -> String {
    let mut s = format!("/* q3types::{}: generated by `cargo xtask gen-types` */\n", m.name);
    for i in m.includes {
        s.push_str(&format!("#include \"{i}\"\n"));
    }
    s
}

/// The include directories, relative to code/.
const INCLUDES: &[&str] = &["", "game", "qcommon", "cgame", "client", "server", "ui", "renderer", "botlib"];

/// `-I` and `-D` flags for a C compiler reading the headers in `code`.
pub fn c_flags(code: &Path) -> Vec<String> {
    let mut v: Vec<String> = INCLUDES.iter().map(|d| format!("-I{}", code.join(d).display())).collect();
    v.extend(DEFINES.iter().map(|d| format!("-D{d}")));
    v
}

const LIB_HEAD: &str = "\
//! Every `repr(C)` type, constant and enum that crosses a crate boundary,
//! from id's headers as this fork has them (upstream/code with
//! upstream-patches/), generated once by `cargo xtask gen-types` and checked
//! in: no crate runs bindgen at build time. One module per header (or group
//! of headers), named after it (`q_shared_h`); everything is also
//! re-exported here.
//!
//! bg_public.h is not here: it differs between baseq3 and Team Arena
//! (MISSIONPACK), so its types stay in q3bg.
//!
//! Generated: do not edit. Change rust/xtask/src/gen_types.rs and rerun
//! `cargo xtask gen-types`; `cargo xtask gen-types --check` (and this
//! crate's tests) fail when the files are not what the generator writes.
//! tests/layout.rs checks every struct's size and alignment and its fields'
//! offsets and sizes against the C compiler.
#![no_std]
#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code, unused_imports)]
#![allow(clippy::all)]

";

fn module_head(m: &Module) -> String {
    let what = if m.headers.is_empty() {
        let only = [m.types, m.vars].iter().filter(|s| !s.is_empty()).map(|s| format!("`{s}`")).collect::<Vec<_>>();
        let h = m.includes.last().unwrap();
        let both = if m.both_games { ", the same with and without MISSIONPACK" } else { "" };
        format!("{} only, from `{h}`{both}", only.join(" and "))
    } else {
        format!("the types and constants of `{}` (under code/)", m.headers.replace('\\', ""))
    };
    format!(
        "//! {what}.\n//! Generated by `cargo xtask gen-types`: do not edit.\n\nuse crate::*;\n\n"
    )
}

/// The bindgen output for one module, as a parsed file, functions and
/// extern variables dropped.
///
/// bindgen runs twice: once allowlisting the module's headers alone (not
/// recursively), which names the items that belong to the module, and once
/// recursively, which gives each of those items the derives (Copy, Clone,
/// Default) a full view of the types it holds allows; only the first run's
/// items are kept from the second.
fn bindgen_module(code: &Path, m: &Module, missionpack: bool) -> syn::File {
    let run = |recursive: bool| {
        let mut b = bindgen::Builder::default()
            .header_contents(&format!("{}.h", m.name), &wrapper(m))
            .clang_args(c_flags(code))
            .clang_args(missionpack.then_some("-DMISSIONPACK"))
            .use_core()
            .ctypes_prefix("::core::ffi")
            .derive_default(true)
            .derive_copy(true)
            .derive_debug(true)
            .layout_tests(false)
            .default_enum_style(bindgen::EnumVariation::Consts)
            .prepend_enum_name(false)
            .default_macro_constant_type(bindgen::MacroTypeVariation::Signed)
            .allowlist_recursively(recursive)
            .blocklist_function(".*")
            .formatter(bindgen::Formatter::None);
        let code_re = regex_escape(&code.display().to_string());
        if !m.headers.is_empty() {
            b = b.allowlist_file(format!("{code_re}/{}", m.headers));
        }
        for t in m.types.split('|').filter(|t| !t.is_empty()) {
            b = b.allowlist_type(format!("^{t}$"));
        }
        for v in m.vars.split('|').filter(|v| !v.is_empty()) {
            b = b.allowlist_var(format!("^{v}$"));
        }
        let s = b.generate().unwrap_or_else(|e| panic!("bindgen ({}): {e}", m.name)).to_string();
        let mut f: syn::File = syn::parse_str(&s).unwrap_or_else(|e| panic!("parsing bindgen's {}: {e}", m.name));
        f.items.retain(|i| !matches!(i, syn::Item::ForeignMod(_)));
        f
    };
    let own: BTreeSet<String> = run(false).items.iter().filter_map(item_name).collect();
    let mut f = run(true);
    f.items.retain(|i| match (item_name(i), impl_self(i)) {
        (Some(n), _) | (None, Some(n)) => own.contains(&n),
        (None, None) => false,
    });
    f
}

/// Where the Rust view of a type differs from the C's: refimport_t's
/// `Printf(level, fmt, ...)` and `Error(level, fmt, ...)` take the message
/// already formatted (the renderer formats at the call site: ri_printf!),
/// so the engine defines no C variadic for them. Same layout.
fn rust_view(m: &Module, mut f: syn::File) -> syn::File {
    if m.name != "tr_public_h" {
        return f;
    }
    let mut n = 0;
    for i in &mut f.items {
        let syn::Item::Struct(s) = i else { continue };
        if s.ident != "refimport_t" {
            continue;
        }
        for field in &mut s.fields {
            let name = field.ident.as_ref().map(|i| i.to_string());
            if let Some(level @ ("Printf" | "Error")) = name.as_deref() {
                let level = syn::Ident::new(if level == "Printf" { "printLevel" } else { "errorLevel" }, field.ident.as_ref().unwrap().span());
                field.ty = syn::parse_quote! {
                    ::core::option::Option<unsafe extern "C" fn(#level: ::core::ffi::c_int, msg: *const ::core::ffi::c_char)>
                };
                n += 1;
            }
        }
    }
    assert_eq!(n, 2, "refimport_t's Printf and Error");
    f
}

fn regex_escape(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        if "\\.+*?()|[]{}^$#&-~".contains(c) {
            o.push('\\');
        }
        o.push(c);
    }
    o
}

/// The name an item defines, if it is one that could be defined twice.
fn item_name(i: &syn::Item) -> Option<String> {
    Some(match i {
        syn::Item::Const(c) => c.ident.to_string(),
        syn::Item::Struct(s) => s.ident.to_string(),
        syn::Item::Union(u) => u.ident.to_string(),
        syn::Item::Type(t) => t.ident.to_string(),
        syn::Item::Enum(e) => e.ident.to_string(),
        syn::Item::Static(s) => s.ident.to_string(),
        _ => return None,
    })
}

/// An anonymous enum's enumerators get the enum's integer type itself, not
/// bindgen's `_bindgen_ty_N` alias for it (numbered per translation unit,
/// so meaningless outside one).
fn inline_anon_enums(mut f: syn::File) -> syn::File {
    let anon: BTreeMap<String, syn::Type> = f
        .items
        .iter()
        .filter_map(|i| match i {
            syn::Item::Type(t) if t.ident.to_string().starts_with("_bindgen_ty_") => {
                Some((t.ident.to_string(), (*t.ty).clone()))
            }
            _ => None,
        })
        .collect();
    f.items.retain(|i| !matches!(i, syn::Item::Type(t) if anon.contains_key(&t.ident.to_string())));
    for i in &mut f.items {
        if let syn::Item::Const(c) = i {
            if let syn::Type::Path(p) = &*c.ty {
                if let Some(t) = p.path.get_ident().and_then(|id| anon.get(&id.to_string())) {
                    *c.ty = t.clone();
                }
            }
        }
    }
    f
}

/// Whether `i` is a constant whose value is that of the constant `n` in `f`.
fn same_value(f: &syn::File, n: &str, i: &syn::Item) -> bool {
    let syn::Item::Const(c) = i else { return false };
    let value = |c: &syn::ItemConst| quote::ToTokens::to_token_stream(&c.expr).to_string();
    f.items.iter().any(|j| matches!(j, syn::Item::Const(d) if d.ident == n && value(d) == value(c)))
}

/// A struct bindgen could not see the inside of: declared, not defined,
/// in the headers it read.
fn is_opaque(i: &syn::Item) -> bool {
    let syn::Item::Struct(s) = i else { return false };
    s.fields.iter().any(|f| f.ident.as_ref().is_some_and(|n| n == "_unused" || n == "_address"))
}

/// The type an `impl` block is for.
fn impl_self(i: &syn::Item) -> Option<String> {
    let syn::Item::Impl(im) = i else { return None };
    let syn::Type::Path(p) = &*im.self_ty else { return None };
    Some(p.path.segments.last()?.ident.to_string())
}

/// rustfmt on `src`, as rustfmt formats the workspace's code.
fn rustfmt(src: &str) -> String {
    let mut c = Command::new(std::env::var("RUSTFMT").unwrap_or_else(|_| "rustfmt".into()))
        .args(["--edition", "2021", "--emit", "stdout", "--quiet"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("running rustfmt: {e}"));
    let mut stdin = c.stdin.take().unwrap();
    let src = src.to_string();
    let w = std::thread::spawn(move || {
        use std::io::Write;
        stdin.write_all(src.as_bytes()).unwrap();
    });
    let o = c.wait_with_output().unwrap();
    w.join().unwrap();
    assert!(o.status.success(), "rustfmt failed");
    String::from_utf8(o.stdout).unwrap()
}

/// A struct or union for the layout test: its Rust name, how C spells it,
/// and its named fields (Rust name, C name).
struct Layout {
    rust: String,
    c: String,
    fields: Vec<(String, String)>,
}

const KEYWORDS: &[&str] = &[
    "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in",
    "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super",
    "trait", "true", "type", "unsafe", "use", "where", "while", "async", "await", "dyn", "abstract", "become", "box",
    "do", "final", "macro", "override", "priv", "typeof", "unsized", "virtual", "yield", "try", "gen",
];

/// The C name of a field bindgen named `r` (it appends `_` to keywords).
fn c_field(r: &str) -> String {
    match r.strip_suffix('_') {
        Some(k) if KEYWORDS.contains(&k) => k.to_string(),
        _ => r.to_string(),
    }
}

/// The structs and unions of `f` the C can name, with how it names them:
/// `struct tag` / `union tag` when the headers use the name as a tag, the
/// bare name (a typedef of an anonymous struct) otherwise.
fn layouts(f: &syn::File, tags: &BTreeSet<(String, String)>, out: &mut Vec<Layout>) {
    for i in &f.items {
        let (name, kw, fields) = match i {
            syn::Item::Struct(s) => (s.ident.to_string(), "struct", s.fields.iter().collect::<Vec<_>>()),
            syn::Item::Union(u) => (u.ident.to_string(), "union", u.fields.named.iter().collect()),
            _ => continue,
        };
        if name.contains("__bindgen") || name.starts_with("__") {
            continue;
        }
        // an incomplete type (`_address: u8`, `_unused: [u8; 0]`)
        let field_names: Vec<String> = fields.iter().filter_map(|f| f.ident.as_ref()).map(|i| i.to_string()).collect();
        if field_names.iter().any(|f| f == "_unused" || f == "_address") {
            continue;
        }
        let c = if tags.contains(&(kw.to_string(), name.clone())) { format!("{kw} {name}") } else { name.clone() };
        let fs = field_names
            .into_iter()
            .filter(|r| !r.starts_with("__bindgen") && !r.starts_with("_bitfield"))
            .map(|r| {
                let c = c_field(&r);
                (r, c)
            })
            .collect();
        out.push(Layout { rust: name, c, fields: fs });
    }
}

/// Every struct and union the headers under `code` define with a tag
/// (`struct X {`, `union X {`).
fn tags(code: &Path) -> BTreeSet<(String, String)> {
    fn walk(d: &Path, text: &mut String) {
        let mut es: Vec<PathBuf> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()).collect();
        es.sort();
        for p in es {
            if p.is_dir() {
                walk(&p, text);
            } else if p.extension().is_some_and(|x| x == "h") {
                text.push_str(&std::fs::read_to_string(&p).unwrap_or_default());
                text.push('\n');
            }
        }
    }
    let mut text = String::new();
    walk(code, &mut text);
    // identifiers and single punctuation characters
    let mut toks: Vec<String> = Vec::new();
    let mut cur = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            cur.push(c);
            continue;
        }
        if !cur.is_empty() {
            toks.push(std::mem::take(&mut cur));
        }
        if !c.is_whitespace() {
            toks.push(c.to_string());
        }
    }
    let mut s = BTreeSet::new();
    for w in toks.windows(3) {
        if (w[0] == "struct" || w[0] == "union") && w[2] == "{" {
            s.insert((w[0].clone(), w[1].clone()));
        }
    }
    s
}

fn layout_c(m: &Module, ls: &[Layout]) -> String {
    let mut o = format!(
        "/* The size and alignment of every struct and union of q3types::{} and\n   \
         the offset of every named field, as the C compiler lays them out.\n   \
         Generated by `cargo xtask gen-types`: do not edit. */\n\
         #include <stdio.h>\n#include <stddef.h>\n{}\n\
         #define S( n, t ) printf( \"%s %zu %zu\\n\", n, sizeof( t ), _Alignof( t ) );\n\
         #define F( n, t, f ) printf( \"%s.%s %zu %zu\\n\", n, #f, offsetof( t, f ), sizeof( ( (t *)0 )->f ) );\n\n\
         int main( void ) {{\n",
        m.name,
        m.includes.iter().map(|i| format!("#include \"{i}\"\n")).collect::<String>()
    );
    for l in ls {
        o.push_str(&format!("\tS( \"{}\", {} )\n", l.rust, l.c));
        for (_, c) in &l.fields {
            o.push_str(&format!("\tF( \"{}\", {}, {} )\n", l.rust, l.c, c));
        }
    }
    o.push_str("\treturn 0;\n}\n");
    o
}

fn layout_rs(ls: &[Layout], unions: &BTreeSet<String>) -> String {
    let mut o = String::from(
        "// The size and alignment of every struct and union of q3types and the\n\
         // offset and size of every named field, as rustc lays them out, in the\n\
         // format of layout/*.c's output. Generated by `cargo xtask gen-types`:\n\
         // do not edit.\n\
         use core::mem::{align_of, offset_of, size_of};\n\
         use q3types::*;\n\n\
         fn size<T, F>(_: fn(&T) -> &F) -> usize {\n\
         size_of::<F>()\n\
         }\n\n\
         #[allow(unused_unsafe)]\n\
         pub fn layout() -> Vec<String> {\n\
         let mut v = Vec::new();\n",
    );
    for l in ls {
        let t = &l.rust;
        o.push_str(&format!("v.push(format!(\"{t} {{}} {{}}\", size_of::<{t}>(), align_of::<{t}>()));\n"));
        // a union's fields are all at 0
        let union = unions.contains(t);
        for (r, c) in &l.fields {
            let off = if union { "0".to_string() } else { format!("offset_of!({t}, {r})") };
            o.push_str(&format!(
                "v.push(format!(\"{t}.{c} {{}} {{}}\", {off}, size::<{t}, _>(|s| unsafe {{ &s.{r} }})));\n"
            ));
        }
    }
    o.push_str("v\n}\n");
    rustfmt(&o)
}

/// Generates q3types from the patched headers in `code` (q3headers'
/// `out/code`). Returns (path relative to rust/q3types, contents).
pub fn generate(code: &Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    let tags = tags(code);
    let mut ls = Vec::new();
    let mut unions = BTreeSet::new();
    let mut parsed: Vec<syn::File> = MODULES
        .iter()
        .map(|m| {
            let f = bindgen_module(code, m, false);
            if m.both_games {
                let text = |f: &syn::File| quote::ToTokens::to_token_stream(f).to_string();
                assert_eq!(text(&f), text(&bindgen_module(code, m, true)), "{} differs with MISSIONPACK", m.name);
            }
            rust_view(m, inline_anon_enums(f))
        })
        .collect();
    // Each name is defined once. A struct a header only declares (`typedef
    // struct vm_s vm_t;`) is opaque there: the module whose header defines
    // it holds it. Otherwise an item two headers define (a #define repeated
    // with the same value) stays in the first module, and two different
    // definitions stop the generator, but for constants with the same value
    // (be_aas.h's `#define SE_NONE 0` and qcommon.h's sysEventType_t
    // SE_NONE, which C never sees together). impls go with their type.
    let mut home: BTreeMap<String, (usize, String, bool)> = BTreeMap::new();
    for (k, f) in parsed.iter().enumerate() {
        for i in &f.items {
            let Some(n) = item_name(i) else { continue };
            let text = quote::ToTokens::to_token_stream(i).to_string();
            let opaque = is_opaque(i);
            match home.get(&n) {
                None => {
                    home.insert(n, (k, text, opaque));
                }
                Some((h, t, o)) if *t == text || opaque && !*o || same_value(&parsed[*h], &n, i) => {}
                Some((_, _, true)) if !opaque => {
                    home.insert(n, (k, text, opaque));
                }
                Some((_, t, _)) => panic!("{n} is defined twice, differently: {t} / {text}"),
            }
        }
    }
    for (k, f) in parsed.iter_mut().enumerate() {
        f.items.retain(|i| match (item_name(i), impl_self(i)) {
            (Some(n), _) => home[&n].0 == k && home[&n].1 == quote::ToTokens::to_token_stream(i).to_string(),
            (None, Some(t)) => home.get(&t).is_none_or(|h| h.0 == k),
            (None, None) => true,
        });
    }
    for (m, f) in MODULES.iter().zip(&parsed) {
        unions.extend(f.items.iter().filter_map(|i| match i {
            syn::Item::Union(u) => Some(u.ident.to_string()),
            _ => None,
        }));
        let mut lf = Vec::new();
        layouts(f, &tags, &mut lf);
        files.push((format!("tests/layout/{}.c", m.name), layout_c(m, &lf)));
        ls.extend(lf);
        let body = prettyplease::unparse(f);
        files.push((format!("src/{}.rs", m.name), rustfmt(&format!("{}{body}{}", module_head(m), m.extra))));
    }
    let mut lib = String::from(LIB_HEAD);
    for m in MODULES {
        lib.push_str(&format!("pub mod {};\n", m.name));
    }
    lib.push('\n');
    for m in MODULES {
        lib.push_str(&format!("pub use {}::*;\n", m.name));
    }
    files.insert(0, ("src/lib.rs".to_string(), rustfmt(&lib)));
    files.push(("tests/layout/rust.rs".to_string(), layout_rs(&ls, &unions)));
    files
}

/// The checkout: rust/xtask/../..
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("the checkout")
}

/// The patched headers, written under build/ (not /tmp, which is RAM).
pub fn headers_tree() -> PathBuf {
    let out = root().join("build/gen-types-q3types");
    q3headers::headers(&out)
}

/// `cargo xtask gen-types [--check]`
pub fn main(args: Vec<String>) {
    let check = match args.as_slice() {
        [] => false,
        [a] if a == "--check" => true,
        _ => {
            eprintln!("usage: cargo xtask gen-types [--check]");
            std::process::exit(2)
        }
    };
    let code = headers_tree();
    let dir = root().join("rust/q3types");
    let mut stale = Vec::new();
    for (rel, text) in generate(&code) {
        let p = dir.join(&rel);
        if std::fs::read_to_string(&p).ok().as_deref() == Some(text.as_str()) {
            continue;
        }
        if check {
            stale.push(rel);
        } else {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, text).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            eprintln!("gen-types: wrote {}", p.display());
        }
    }
    if !stale.is_empty() {
        eprintln!("gen-types: out of date (rerun `cargo xtask gen-types`): {}", stale.join(" "));
        std::process::exit(1);
    }
}
