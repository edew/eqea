//! q3types is what `cargo xtask gen-types` writes from the headers as they
//! are now (`cargo xtask gen-types --check`): nobody edited the generated
//! files, and no header patch changed a shared type without regenerating
//! them. Needs libclang (bindgen) and rustfmt, as the oracle crates do.
use std::path::PathBuf;

#[test]
fn q3types_is_what_gen_types_writes() {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("q3types-gen-{}", std::process::id()));
    let code = q3headers::headers(&out);
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let files = xtask::gen_types::generate(&code);
    let stale: Vec<&str> = files
        .iter()
        .filter(|(rel, text)| std::fs::read_to_string(here.join(rel)).ok().as_deref() != Some(text.as_str()))
        .map(|(rel, _)| rel.as_str())
        .collect();
    assert!(stale.is_empty(), "out of date (run `cargo xtask gen-types` from rust/): {stale:?}");
    // and nothing in src/ the generator does not write
    for e in std::fs::read_dir(here.join("src")).unwrap() {
        let rel = format!("src/{}", e.unwrap().file_name().to_str().unwrap());
        assert!(files.iter().any(|(r, _)| *r == rel), "{rel} is not generated");
    }
    std::fs::remove_dir_all(&out).unwrap();
}
