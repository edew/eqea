//! q3headers::headers writes upstream's headers with the fork's header
//! patches, and nothing else.
use q3headers::*;
use std::path::PathBuf;

/// Every header patch's added lines are in the headers written, and the
/// rest of the headers are upstream's, byte for byte.
#[test]
fn headers_are_upstream_plus_the_header_patches() {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("q3headers-{}", std::process::id()));
    let code = headers(&out);
    let root = root();
    let mut patched = std::collections::BTreeSet::new();
    for p in patches(&root) {
        let t = targets(&p);
        if !t.iter().all(|f| f.ends_with(".h")) {
            continue;
        }
        let text = std::fs::read_to_string(&p).unwrap();
        let mut file = None;
        for l in text.lines() {
            if let Some(f) = l.strip_prefix("+++ b/") {
                file = Some(std::fs::read_to_string(out.join(f.split('\t').next().unwrap())).unwrap());
            } else if let Some(add) = l.strip_prefix('+') {
                assert!(file.as_ref().unwrap().contains(add), "{}: {add:?} missing", p.display());
            }
        }
        patched.extend(t);
    }
    // 5 since 3cc0013/e7484ce deleted the SDL and renderer header patches
    assert!(patched.len() >= 5, "only {patched:?} patched");
    assert!(patched.contains("code/game/q_shared.h"));
    let mut n = 0;
    let mut stack = vec![code.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let rel = p.strip_prefix(&out).unwrap().to_str().unwrap().to_string();
            assert!(rel.ends_with(".h"), "{rel} is not a header");
            n += 1;
            if !patched.contains(&rel) {
                assert_eq!(std::fs::read(&p).unwrap(), std::fs::read(root.join("upstream").join(&rel)).unwrap(), "{rel}");
            }
        }
    }
    assert!(n > 100, "only {n} headers");
    std::fs::remove_dir_all(&out).unwrap();
}
