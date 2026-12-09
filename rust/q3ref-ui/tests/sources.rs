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
    // code/q3_ui itself is gone since the module is all Rust (rust/q3ui);
    // the shared files it was built with are still compared
    if tree.join("q3_ui").is_dir() {
        for e in std::fs::read_dir(tree.join("q3_ui")).unwrap() {
            let n = e.unwrap().file_name().into_string().unwrap();
            if n.ends_with(".c") || n.ends_with(".h") {
                files.push(format!("q3_ui/{n}"));
            }
        }
        assert_eq!(files.iter().filter(|f| f.ends_with(".c")).count(), 40);
    }
    for f in [
        "ui/ui_syscalls.c", "ui/ui_local.h", "ui/ui_shared.h", "ui/ui_public.h", "ui/keycodes.h", "game/q_shared.h",
        "game/bg_public.h", "game/bg_misc.c", "game/surfaceflags.h",
        "cgame/tr_types.h",
    ] {
        // a .c of the tree's is gone once every module that built it is Rust
        if f.ends_with(".c") && !tree.join(f).exists() {
            continue;
        }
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

/// The same for missionpack's ui (code/ui with MISSIONPACK, ui_missionpack.so).
#[test]
fn patched_upstream_equals_tree_missionpack() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let oracle = q3ref_ui::oracle_dir();
    let mut files: Vec<String> = Vec::new();
    // code/ui's C is gone since missionpack ui and cgame are all Rust
    // (rust/q3ui-mp, rust/q3uishared); its headers are still compared
    for e in std::fs::read_dir(root.join("code/ui")).unwrap() {
        let n = e.unwrap().file_name().into_string().unwrap();
        if n.ends_with(".c") || n.ends_with(".h") {
            files.push(format!("code/ui/{n}"));
        }
    }
    for f in [
        "code/game/q_shared.h", "code/game/bg_public.h", "code/game/bg_misc.c", "code/game/surfaceflags.h",
        "code/cgame/tr_types.h", "ui/menudef.h",
    ] {
        if f.ends_with(".c") && !root.join(f).exists() {
            continue;
        }
        files.push(f.to_string());
    }
    // the oracle also has ub-patches/ (its fixes for undefined behaviour
    // in id's C, which the port takes too): the tree plus those equals it
    let tree = with_ub_patches(&root, &files);
    let mut bad = Vec::new();
    for f in &files {
        let a = std::fs::read(tree.join(f)).unwrap_or_else(|e| panic!("{f}: {e}"));
        let b = std::fs::read(oracle.join(f)).unwrap_or_else(|e| panic!("oracle {f}: {e}"));
        if a != b {
            bad.push(f.clone());
        }
    }
    assert!(bad.is_empty(), "the patched upstream differs from the tree (plus ub-patches/) in: {bad:?}");
    eprintln!("{} files equal", files.len());
}

/// A copy of root's files with the ub-patches that touch only them applied.
fn with_ub_patches(root: &Path, files: &[String]) -> std::path::PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("ub-tree-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for f in files {
        let to = dir.join(f);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(root.join(f), &to).unwrap_or_else(|e| panic!("{f}: {e}"));
    }
    let ub = Path::new(env!("CARGO_MANIFEST_DIR")).join("ub-patches");
    let mut patches: Vec<_> = std::fs::read_dir(&ub).unwrap().map(|e| e.unwrap().path()).collect();
    patches.sort();
    for p in patches {
        let text = std::fs::read_to_string(&p).unwrap();
        let targets: Vec<&str> = text.lines().filter_map(|l| l.strip_prefix("+++ b/")).map(|l| l.split('\t').next().unwrap()).collect();
        if !targets.iter().all(|t| files.iter().any(|f| f == t)) {
            continue;
        }
        let st = std::process::Command::new("patch")
            .args(["-p1", "--fuzz=0", "--batch", "--forward", "--no-backup-if-mismatch", "-s", "-d"])
            .arg(&dir)
            .arg("-i")
            .arg(&p)
            .status()
            .unwrap();
        assert!(st.success(), "{} does not apply to the tree", p.display());
    }
    dir
}
