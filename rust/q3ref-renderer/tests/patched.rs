//! upstream/code/renderer with the patches applied (what build.rs compiles)
//! is byte for byte what is left of this tree's code/renderer (the three
//! headers q3sdl's bindings read, since the .c files went at M1): the
//! oracle is the C the port replaces.
use std::path::Path;

#[test]
fn patched_upstream_is_the_tree() {
    let tree = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../code/renderer");
    let oracle = Path::new(env!("Q3REF_RENDERER_CODE")).join("renderer");
    if !tree.is_dir() {
        eprintln!("code/renderer is gone; nothing to compare");
        return;
    }
    let mut n = 0;
    for e in std::fs::read_dir(&tree).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_str().unwrap().to_string();
        if !(name.ends_with(".c") || name.ends_with(".h")) {
            continue;
        }
        let a = std::fs::read(&p).unwrap();
        let b = std::fs::read(oracle.join(&name)).unwrap_or_else(|e| panic!("oracle {name}: {e}"));
        assert!(a == b, "{name}: the patched upstream copy differs from code/renderer");
        n += 1;
    }
    assert!(n > 0, "no files compared");
}
