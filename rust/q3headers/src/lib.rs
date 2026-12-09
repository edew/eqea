//! id's C as this fork has it: `upstream/code` (id's release, a submodule)
//! with the fork's changes in `upstream-patches/` applied, written out to a
//! directory. The tree keeps no copy of its own (`code/` went once every C
//! file was ported), so a build script that runs bindgen on id's headers
//! calls [`headers`] and points `-I` at the result:
//!
//! ```ignore
//! let code = q3headers::headers(&PathBuf::from(std::env::var("OUT_DIR").unwrap()));
//! bindgen::Builder::default().clang_arg(format!("-I{}", code.join("game").display()))
//! ```
//!
//! [`tree`] does the same for any set of files (`q3headers DIR --all`, the
//! binary, writes the whole patched tree for the gen-types scripts).
//!
//! No file is patched twice in `upstream-patches/` (its subdirectories split
//! the patches by the oracle crate that applies them), so applying every
//! patch whose files were copied gives the fork's copy of each file. A patch
//! that does not apply stops the build.
use std::path::{Path, PathBuf};
use std::process::Command;

/// The repository's root: the nearest directory above the running crate's
/// manifest (CARGO_MANIFEST_DIR, read at run time: a build script's is its
/// own crate's) or, failing that, the current directory, that holds
/// `upstream-patches/`.
pub fn root() -> PathBuf {
    let start = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap());
    let root = start
        .ancestors()
        .find(|d| d.join("upstream-patches").is_dir())
        .unwrap_or_else(|| panic!("no upstream-patches/ above {}", start.display()))
        .to_path_buf();
    if !root.join("upstream/code/game/q_shared.h").exists() {
        panic!(
            "{}/upstream is missing: id's headers come from the submodule (git submodule update --init)",
            root.display()
        );
    }
    root
}

/// Every patch under `upstream-patches/` (its subdirectories included),
/// sorted by path.
pub fn patches(root: &Path) -> Vec<PathBuf> {
    fn walk(d: &Path, v: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(d).unwrap_or_else(|e| panic!("{}: {e}", d.display())) {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, v);
            } else if p.extension().is_some_and(|x| x == "patch") {
                v.push(p);
            }
        }
    }
    let mut v = Vec::new();
    walk(&root.join("upstream-patches"), &mut v);
    v.sort();
    v
}

/// The files a patch changes or creates, relative to the root (`code/...`).
pub fn targets(patch: &Path) -> Vec<String> {
    std::fs::read_to_string(patch)
        .unwrap_or_else(|e| panic!("{}: {e}", patch.display()))
        .lines()
        .filter_map(|l| l.strip_prefix("+++ b/"))
        .map(|l| l.split('\t').next().unwrap().to_string())
        .collect()
}

/// Writes `out/code`: the files of `upstream/code` that `keep` accepts (it
/// gets the path relative to the root, `code/game/q_shared.h`), patched by
/// every patch in `upstream-patches/` whose files `keep` all accepts.
/// Returns `out/code`. In a build script, the script reruns when anything
/// in `upstream/code` or `upstream-patches/` changes (and only then: the
/// tree in OUT_DIR is the cache).
pub fn tree(out: &Path, keep: impl Fn(&str) -> bool) -> PathBuf {
    let root = root();
    let up = root.join("upstream");
    if std::env::var_os("OUT_DIR").is_some() {
        // a build script (cargo sets OUT_DIR for it at run time)
        println!("cargo:rerun-if-changed={}", up.join("code").display());
        println!("cargo:rerun-if-changed={}", root.join("upstream-patches").display());
    }
    let code = out.join("code");
    if code.exists() {
        std::fs::remove_dir_all(&code).unwrap();
    }
    fn copy(up: &Path, rel: &str, out: &Path, keep: &dyn Fn(&str) -> bool) {
        for e in std::fs::read_dir(up.join(rel)).unwrap() {
            let e = e.unwrap();
            let r = format!("{rel}/{}", e.file_name().to_str().unwrap());
            if e.file_type().unwrap().is_dir() {
                copy(up, &r, out, keep);
            } else if keep(&r) {
                let to = out.join(&r);
                std::fs::create_dir_all(to.parent().unwrap()).unwrap();
                std::fs::copy(e.path(), &to).unwrap_or_else(|e| panic!("copying upstream/{r}: {e}"));
            }
        }
    }
    copy(&up, "code", out, &keep);
    for p in patches(&root) {
        let t = targets(&p);
        if t.is_empty() || !t.iter().all(|f| keep(f)) {
            continue;
        }
        let st = Command::new("patch")
            .args(["-p1", "--fuzz=0", "--batch", "--forward", "--no-backup-if-mismatch", "-s", "-d"])
            .arg(out)
            .arg("-i")
            .arg(&p)
            .status()
            .unwrap_or_else(|e| panic!("running patch (install GNU patch): {e}"));
        if !st.success() {
            panic!("{} does not apply to upstream/code", p.display());
        }
    }
    code
}

/// [`tree`] for the headers: `out/code` holds every `.h` of `upstream/code`
/// with the fork's header patches (q_shared.h, qcommon.h, vm_local.h,
/// g_local.h, renderer/qgl.h, and the new sdl/qvk.h and sdl/sdl_local.h).
pub fn headers(out: &Path) -> PathBuf {
    tree(out, |f| f.ends_with(".h"))
}
