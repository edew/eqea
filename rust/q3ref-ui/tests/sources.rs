//! The oracle's sources (upstream plus upstream-patches) equal the tree's
//! for every file the q3_ui module is built from (CMakeLists.txt; q_shared.c
//! and q_math.c are rust/q3shared in the tree, upstream C in the oracle), so the
//! C reference is this tree's q3_ui.

use std::path::Path;

#[test]
fn patched_upstream_equals_tree() {
    let tree = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../code");
    let oracle = q3ref_ui::oracle_dir().join("code");
    let mut files: Vec<String> = Vec::new();
    for e in std::fs::read_dir(tree.join("q3_ui")).unwrap() {
        let n = e.unwrap().file_name().into_string().unwrap();
        if n.ends_with(".c") || n.ends_with(".h") {
            files.push(format!("q3_ui/{n}"));
        }
    }
    assert_eq!(files.iter().filter(|f| f.ends_with(".c")).count(), 40);
    for f in [
        "ui/ui_syscalls.c", "ui/ui_local.h", "ui/ui_shared.h", "ui/ui_public.h", "ui/keycodes.h", "game/q_shared.h",
        "game/bg_public.h", "game/bg_misc.c", "game/surfaceflags.h",
        "cgame/tr_types.h",
    ] {
        files.push(f.to_string());
    }
    let mut bad = Vec::new();
    for f in &files {
        let a = std::fs::read(tree.join(f)).unwrap_or_else(|e| panic!("{f}: {e}"));
        let b = std::fs::read(oracle.join(f)).unwrap_or_else(|e| panic!("oracle {f}: {e}"));
        if a != b {
            bad.push(f.clone());
        }
    }
    assert!(bad.is_empty(), "the patched upstream differs from code/ in: {bad:?}");
    eprintln!("{} files equal", files.len());
}
