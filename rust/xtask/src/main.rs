//! Build tasks for the workspace, run as `cargo xtask ...` from rust/ (the
//! alias is in rust/.cargo/config.toml).
//!
//! `cargo xtask dist DIR [--debug] [--asan] [--sdl-bundled] [-- CARGO_ARGS]`
//! builds the game with cargo and lays it out in build/DIR (DIR with a `/`
//! is a path) as the CMake build did, so harness/ runs it unchanged:
//!
//! ```text
//! build/DIR/quake3                       the client       (q3client's bin)
//! build/DIR/q3ded                        the dedicated server (q3server's bin)
//! build/DIR/baseq3/qagamex86_64.so       q3game      build/DIR/missionpack/qagamex86_64.so  q3game-mp
//! build/DIR/baseq3/cgamex86_64.so        q3cgame     build/DIR/missionpack/cgamex86_64.so   q3cgame-mp
//! build/DIR/baseq3/uix86_64.so           q3ui        build/DIR/missionpack/uix86_64.so      q3ui-mp
//! ```
//!
//! The variants (CMakeLists.txt's options):
//! - default: the release profile (CMAKE_BUILD_TYPE Release).
//! - `--debug`: the dev profile (CMAKE_BUILD_TYPE Debug): debug assertions,
//!   and q3vk turns Khronos validation on by default.
//! - `--asan` (Q3_SANITIZE): the Rust with AddressSanitizer through stable
//!   rustc's unstable flag (RUSTC_BOOTSTRAP=1, -Zsanitizer=address), debug
//!   assertions, overflow checks and frame pointers, for an explicit
//!   `--target` so build scripts and proc-macros stay uninstrumented (std is
//!   not rebuilt; its allocations still go through ASan's malloc). The C the
//!   modules still compile (cc, in their build.rs) gets
//!   `-fsanitize=address,undefined`. Executables and modules link GCC's
//!   ASan and UBSan runtimes (libasan.so first, then libubsan.so;
//!   `-Zexternal-clangrt` so rustc does not add its own), as CMake's
//!   `-fsanitize=address,undefined` link did: one runtime for the Rust and
//!   the C.
//! - `--sdl-bundled` (Q3_SDL_BUNDLED): SDL3 built from source and linked
//!   statically (sdl3-sys's build-from-source-static), instead of the
//!   system's libSDL3.
//!
//! Cargo's target directory is CARGO_TARGET_DIR, else rust/target, so a
//! plain `cargo build --release` beforehand is reused. Arguments after `--`
//! go to `cargo build` (e.g. `-- -j 6`).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::path::{Path, PathBuf};
use std::process::{exit, Command};

/// The Rust triple an `--asan` build names explicitly.
const ASAN_TRIPLE: &str = "x86_64-unknown-linux-gnu";

/// (package, file cargo builds, where it goes under build/DIR)
const OUTPUTS: &[(&str, &str, &str)] = &[
    ("q3client", "quake3", "quake3"),
    ("q3server", "q3ded", "q3ded"),
    ("q3game", "libq3game.so", "baseq3/qagamex86_64.so"),
    ("q3cgame", "libq3cgame.so", "baseq3/cgamex86_64.so"),
    ("q3ui", "libq3ui.so", "baseq3/uix86_64.so"),
    ("q3game-mp", "libq3game_mp.so", "missionpack/qagamex86_64.so"),
    ("q3cgame-mp", "libq3cgame_mp.so", "missionpack/cgamex86_64.so"),
    ("q3ui-mp", "libq3ui_mp.so", "missionpack/uix86_64.so"),
];

fn usage() -> ! {
    eprintln!(
        "usage: cargo xtask dist DIR [--debug] [--asan] [--sdl-bundled] [-- CARGO_BUILD_ARGS]\n\
         \n\
         Builds quake3, q3ded and the six game modules and copies them to build/DIR\n\
         (DIR with a '/' is a path) in the layout harness/ expects."
    );
    exit(2)
}

fn main() {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("dist") => dist(args.collect()),
        _ => usage(),
    }
}

/// The checkout: rust/xtask/../..
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("the checkout")
}

fn dist(args: Vec<String>) {
    let (mut dir, mut debug, mut asan, mut bundled, mut extra) = (None, false, false, false, Vec::new());
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--debug" => debug = true,
            "--asan" => asan = true,
            "--sdl-bundled" => bundled = true,
            "--" => extra.extend(it.by_ref()),
            s if s.starts_with('-') => usage(),
            _ if dir.is_none() => dir = Some(a),
            _ => usage(),
        }
    }
    let Some(dir) = dir else { usage() };
    let root = root();
    let out = if dir.contains('/') { PathBuf::from(&dir) } else { root.join("build").join(&dir) };
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .map(|p| if p.is_relative() { root.join("rust").join(p) } else { p })
        .unwrap_or_else(|| root.join("rust/target"));

    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let mut cmd = Command::new(cargo);
    cmd.arg("build").arg("--manifest-path").arg(root.join("rust/Cargo.toml"));
    cmd.env("CARGO_TARGET_DIR", &target_dir);
    for (pkg, _, _) in OUTPUTS {
        cmd.args(["--package", pkg]);
    }
    if !debug {
        cmd.arg("--release");
    }
    if bundled {
        cmd.args(["--features", "q3client/sdl-bundled"]);
    }
    let mut artifacts = target_dir.clone();
    if asan {
        cmd.args(["--target", ASAN_TRIPLE]);
        artifacts.push(ASAN_TRIPLE);
        cmd.env("RUSTC_BOOTSTRAP", "1");
        let mut flags = std::env::var("RUSTFLAGS").unwrap_or_default();
        // GCC's runtimes, as `gcc -fsanitize=address,undefined` links them
        // (rustc passes -nodefaultlibs, so the driver flag alone adds
        // nothing): libasan first of the shared libraries, since ASan
        // checks that it is loaded first, and libubsan for the C.
        flags.push_str(
            " -Zsanitizer=address -Zexternal-clangrt -Cdebug-assertions -Coverflow-checks \
             -Cforce-frame-pointers=yes \
             -Zpre-link-arg=-Wl,--push-state,--no-as-needed,-lasan,--pop-state \
             -Clink-arg=-Wl,--push-state,--no-as-needed,-lubsan,--pop-state",
        );
        cmd.env("RUSTFLAGS", flags.trim());
        let cflags_var = format!("CFLAGS_{}", ASAN_TRIPLE.replace('-', "_"));
        let mut cflags = std::env::var(&cflags_var).unwrap_or_default();
        cflags.push_str(" -fsanitize=address,undefined -fno-omit-frame-pointer -g");
        cmd.env(cflags_var, cflags.trim());
    }
    artifacts.push(if debug { "debug" } else { "release" });
    cmd.args(&extra);

    eprintln!("xtask: {:?}", cmd);
    let status = cmd.status().unwrap_or_else(|e| fail(&format!("running cargo: {e}")));
    if !status.success() {
        fail("cargo build failed");
    }

    for (_, file, dest) in OUTPUTS {
        let from = artifacts.join(file);
        let to = out.join(dest);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap_or_else(|e| fail(&format!("{}: {e}", out.display())));
        // a new file, not one written over: a running game keeps its copy
        let _ = std::fs::remove_file(&to);
        std::fs::copy(&from, &to).unwrap_or_else(|e| fail(&format!("{} -> {}: {e}", from.display(), to.display())));
        eprintln!("xtask: {}", to.display());
    }
}

fn fail(msg: &str) -> ! {
    eprintln!("xtask: {msg}");
    exit(1)
}
