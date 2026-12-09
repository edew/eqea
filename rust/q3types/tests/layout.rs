//! Every struct and union of q3types has the size and alignment the C
//! compiler gives it, and every named field the C's offset: layout/*.c
//! (one per module, written by `cargo xtask gen-types`) are compiled with
//! the system C compiler ($CC, else cc) against the same patched headers
//! (q3headers) and run, and their output is compared with rustc's
//! (layout/rust.rs).
use std::path::PathBuf;
use std::process::Command;

mod rust_layout {
    include!("layout/rust.rs");
}

#[test]
fn layout_is_the_c_compilers() {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("q3types-layout-{}", std::process::id()));
    let code = q3headers::headers(&out);
    let cc = std::env::var("CC").unwrap_or_else(|_| "cc".into());
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/layout");
    let mut c = Vec::new();
    for m in xtask::gen_types::MODULES {
        let exe = out.join(format!("layout-{}", m.name));
        let st = Command::new(&cc)
            .args(xtask::gen_types::c_flags(&code))
            .arg(here.join(format!("{}.c", m.name)))
            .arg("-o")
            .arg(&exe)
            .status()
            .unwrap_or_else(|e| panic!("running {cc}: {e}"));
        assert!(st.success(), "{cc} failed on layout/{}.c", m.name);
        let o = Command::new(&exe).output().unwrap();
        assert!(o.status.success(), "layout-{} failed", m.name);
        c.extend(String::from_utf8(o.stdout).unwrap().lines().map(str::to_string));
    }
    let rust = rust_layout::layout();
    let differ: Vec<String> =
        c.iter().zip(&rust).filter(|(c, r)| c != r).map(|(c, r)| format!("C: {c}   Rust: {r}")).collect();
    assert!(differ.is_empty(), "layouts differ:\n{}", differ.join("\n"));
    assert_eq!(c.len(), rust.len(), "the C and Rust tables have different lengths");
    // every struct of q3types is in the tables
    assert!(rust.len() > 1000, "only {} lines", rust.len());
    std::fs::remove_dir_all(&out).unwrap();
}
