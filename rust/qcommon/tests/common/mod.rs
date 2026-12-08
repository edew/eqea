//! A real file system for the tests whose code reads and writes files: one
//! small game tree that the C reference and the port both start on, so the
//! paths they print and keep in cvars are the same. A test that writes
//! runs one side to the end before the other.
#![allow(dead_code)]

use std::ffi::CString;
use std::path::{Path, PathBuf};

use q3ref::*;

/// The files exec reads in the cmd and cvar tests.
pub fn config_files() -> Vec<(&'static str, Vec<u8>)> {
    // a line longer than MAX_CMD_LINE
    let mut long = vec![b'x'; 1500];
    long[..5].copy_from_slice(b"echo ");
    long.extend_from_slice(b"\necho after\n");
    vec![
        ("a.cfg", b"echo from a; set fa 1\n".to_vec()),
        ("nested.cfg", b"exec a\necho nested done\n".to_vec()),
        ("wait.cfg", b"echo w1; wait; echo w2\n".to_vec()),
        ("quotes.cfg", b"echo \"a;b\" c;echo d // e\n/* f */ echo g".to_vec()),
        ("long.cfg", long),
    ]
}

/// productid.txt as the game ships it, which a restart needs.
pub fn product_id() -> Vec<u8> {
    const SCRAMBLED: [u8; 152] = [
        220, 129, 255, 108, 244, 163, 171, 55, 133, 65, 199, 36, 140, 222, 53, 99, 65, 171, 175, 232, 236, 193, 210,
        250, 169, 104, 231, 231, 21, 201, 170, 208, 135, 175, 130, 136, 85, 215, 71, 23, 96, 32, 96, 83, 44, 240,
        219, 138, 184, 215, 73, 27, 196, 247, 55, 139, 148, 68, 78, 203, 213, 238, 139, 23, 45, 205, 118, 186, 236,
        230, 231, 107, 212, 1, 10, 98, 30, 20, 116, 180, 216, 248, 166, 35, 45, 22, 215, 229, 35, 116, 250, 167, 117,
        3, 57, 55, 201, 229, 218, 222, 128, 12, 141, 149, 32, 110, 168, 215, 184, 53, 31, 147, 62, 12, 138, 67, 132,
        54, 125, 6, 221, 148, 140, 4, 21, 44, 198, 3, 126, 12, 100, 236, 61, 42, 44, 251, 15, 135, 14, 134, 89, 92,
        177, 246, 152, 106, 124, 78, 118, 80, 28, 42,
    ];
    let mut seed: i32 = 5000;
    SCRAMBLED
        .iter()
        .map(|&b| {
            let c = b ^ (seed & 255) as u8;
            seed = seed.wrapping_mul(69069).wrapping_add(1);
            c
        })
        .collect()
}

/// Writes root/rel, making its directories.
pub fn put(root: &Path, rel: &str, data: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, data).unwrap();
}

/// The tree's root, a directory for this test binary.
pub fn root(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("q3{tag}-{}", std::process::id()))
}

/// Sets a cvar on the C side (c) or the port's.
pub unsafe fn set(c: bool, name: &str, value: &[u8]) {
    let n = CString::new(name).unwrap();
    let v = CString::new(value).unwrap();
    if c {
        ref_Cvar_Set(n.as_ptr(), v.as_ptr());
    } else {
        qcommon::cvar::Cvar_Set(n.as_ptr(), v.as_ptr());
    }
}

/// Both file systems back to nothing. Call before resetting the cvars and
/// commands they registered.
pub unsafe fn fs_reset() {
    ref_fs_reset();
    qcommon::files::reset_for_tests();
}

/// Builds the tree with default.cfg, productid.txt and files in baseq3,
/// and starts both file systems on it. The cvars and commands must be up.
pub unsafe fn fs_start(tag: &str, files: &[(&str, Vec<u8>)]) -> PathBuf {
    let _ = std::fs::remove_dir_all(root(tag));
    fs_start_kept(tag, files)
}

/// fs_start on what is already in the tree.
pub unsafe fn fs_start_kept(tag: &str, files: &[(&str, Vec<u8>)]) -> PathBuf {
    let r = root(tag);
    put(&r, "baseq3/default.cfg", b"// default
");
    put(&r, "baseq3/productid.txt", &product_id());
    for (n, d) in files {
        put(&r, &format!("baseq3/{n}"), d);
    }
    for c in [true, false] {
        set(c, "fs_basepath", r.display().to_string().as_bytes());
        set(c, "fs_homepath", r.display().to_string().as_bytes());
    }
    ref_shim_set_fully_initialized(0);
    ref_FS_InitFilesystem();
    qcommon::files::FS_InitFilesystem();
    r
}
