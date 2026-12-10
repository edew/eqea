//! Plumbing the test crates share: where id's paks are ([`paks`]),
//! golden files recorded from id's C ([`golden`]), and whether a
//! differential test also compares internal state ([`state`]).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

/// id's paks (Steam's Quake III Arena, or the reference install in
/// build/reference/game), read only: nothing here writes there.
///
/// A test that needs the paks and finds none skips with a note on stderr,
/// so the suite runs on a machine without them. With `Q3H_REQUIRE_PAKS=1`
/// (harness/fulltest.sh sets it) it fails instead: there a missing pak
/// would otherwise pass most of the map, botlib, renderer and lockstep
/// coverage silently. [`baseq3`], [`pak0`] and [`missionpack`] panic
/// themselves then, so a test that skips on their `None` needs no check of
/// its own; [`missing`] is for any other skip on missing data.
pub mod paks {
    use std::path::{Path, PathBuf};

    /// Whether a missing pak fails the test (`Q3H_REQUIRE_PAKS` set to
    /// anything but empty or `0`).
    pub fn required() -> bool {
        std::env::var("Q3H_REQUIRE_PAKS").is_ok_and(|v| !v.is_empty() && v != "0")
    }

    /// A test skips for want of `what` (e.g. "pak0.pk3: the shipped maps"):
    /// with [`required`] that is a failure, else a note on stderr.
    #[track_caller]
    pub fn missing(what: &str) {
        if required() {
            panic!("Q3H_REQUIRE_PAKS=1 and {what} is missing");
        }
        eprintln!("{what} not found (set Q3H_PAKS, Q3H_MP_PAKS): skipped");
    }

    /// The `build/reference/game/<game>` directory of the main checkout:
    /// the nearest one above this crate, so a worktree under build/wt
    /// finds the main checkout's.
    fn reference(game: &str) -> Option<PathBuf> {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .map(|d| d.join("build/reference/game").join(game))
            .find(|d| d.join("pak0.pk3").is_file())
    }

    /// Where baseq3's paks may be, in order: `$Q3H_PAKS` alone if it is
    /// set; else `$Q3H_STEAM/Quake 3 Arena/baseq3` alone if that is set;
    /// else the reference install, then the Steam installs (the snap's,
    /// ~/.steam's, ~/.local/share's).
    fn baseq3_dirs() -> Vec<PathBuf> {
        if let Some(d) = std::env::var_os("Q3H_PAKS") {
            return vec![PathBuf::from(d)];
        }
        if let Some(s) = std::env::var_os("Q3H_STEAM") {
            return vec![PathBuf::from(s).join("Quake 3 Arena/baseq3")];
        }
        let mut v: Vec<PathBuf> = reference("baseq3").into_iter().collect();
        if let Some(h) = std::env::var_os("HOME") {
            let h = PathBuf::from(h);
            for s in ["snap/steam/common/.local/share/Steam", ".steam/steam", ".local/share/Steam"] {
                v.push(h.join(s).join("steamapps/common/Quake 3 Arena/baseq3"));
            }
        }
        v
    }

    fn find_baseq3() -> Option<PathBuf> {
        baseq3_dirs().into_iter().find(|d| d.join("pak0.pk3").is_file())
    }

    /// The baseq3 directory with pak0.pk3 (and pak1-8 next to it).
    #[track_caller]
    pub fn baseq3() -> Option<PathBuf> {
        let d = find_baseq3();
        if d.is_none() && required() {
            let tried: Vec<String> = baseq3_dirs().iter().map(|d| d.display().to_string()).collect();
            panic!("Q3H_REQUIRE_PAKS=1 and pak0.pk3 is in none of: {}", tried.join(", "));
        }
        d
    }

    /// baseq3's pak0.pk3.
    #[track_caller]
    pub fn pak0() -> Option<PathBuf> {
        baseq3().map(|d| d.join("pak0.pk3"))
    }

    /// Team Arena's directory with its pak0.pk3: `$Q3H_MP_PAKS` alone if it
    /// is set; else the reference install's (Steam's pak0 and the 1.32
    /// point release's pak1-3, with the 1.32 QVMs); else `missionpack`
    /// next to [`baseq3`]'s directory (Steam ships pak0 only).
    #[track_caller]
    pub fn missionpack() -> Option<PathBuf> {
        let tried: Vec<PathBuf> = match std::env::var_os("Q3H_MP_PAKS") {
            Some(d) => vec![PathBuf::from(d)],
            None => reference("missionpack")
                .into_iter()
                .chain(find_baseq3().and_then(|b| Some(b.parent()?.join("missionpack"))))
                .collect(),
        };
        let d = tried.iter().find(|d| d.join("pak0.pk3").is_file()).cloned();
        if d.is_none() && required() {
            let tried: Vec<String> = tried.iter().map(|d| d.display().to_string()).collect();
            panic!("Q3H_REQUIRE_PAKS=1 and Team Arena's pak0.pk3 is in none of: [{}]", tried.join(", "));
        }
        d
    }
}

/// Whether a differential test compares the two sides' internal state
/// (globals, allocator layout, struct bytes) as well as their outputs.
///
/// Off by default: an internal comparison breaks on any refactor of the
/// Rust side's data (a global into an owned struct, a field reordered),
/// while every observable output must still match. Turn it on with
/// `Q3H_STATE=1` to find the first diverging field when an output
/// comparison fails.
pub mod state {
    /// `Q3H_STATE` set to anything but empty or `0`.
    pub fn enabled() -> bool {
        std::env::var("Q3H_STATE").is_ok_and(|v| !v.is_empty() && v != "0")
    }
}

/// Golden files: expected outputs recorded once from id's C, stored under
/// the test crate's `tests/golden/`, so the everyday run compares the Rust
/// side with a file instead of a live oracle, and survives any refactor
/// that keeps the outputs.
///
/// Rules (rust/PORTING.md):
/// - a golden is recorded from the C oracle: [`check`]'s `record` runs the
///   C, and recording also asserts the Rust output equals it;
/// - inputs are stored or generated deterministically in the test, never
///   as proptest seeds (seed to input depends on proptest's version);
/// - anything derived from id's paks is stored only as a digest ([`fnv64`]),
///   never as content: no game data in git;
/// - a golden file is at most [`MAX_BYTES`];
/// - re-recording one says why in the commit message.
///
/// Record or re-record with `Q3H_BLESS=1`.
pub mod golden {
    use std::path::{Path, PathBuf};

    /// The largest golden file [`check`] accepts.
    pub const MAX_BYTES: usize = 1 << 20;

    /// `Q3H_BLESS` set to anything but empty or `0`: record goldens.
    pub fn bless() -> bool {
        std::env::var("Q3H_BLESS").is_ok_and(|v| !v.is_empty() && v != "0")
    }

    /// 64-bit FNV-1a: a digest that is the same on every machine and Rust
    /// version (std's hashers promise neither).
    pub fn fnv64(bytes: &[u8]) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h
    }

    /// `<manifest_dir>/tests/golden/<name>`.
    pub fn path(manifest_dir: &str, name: &str) -> PathBuf {
        Path::new(manifest_dir).join("tests/golden").join(name)
    }

    /// Compares `actual` (the Rust side's output) with the golden file
    /// `name`. With [`bless`], first runs `record` (the C oracle), asserts
    /// `actual` equals it, and writes it as the golden. Use the
    /// [`golden!`](crate::golden!) macro, which passes the calling crate's
    /// directory.
    #[track_caller]
    pub fn check(manifest_dir: &str, name: &str, actual: &[u8], record: impl FnOnce() -> Vec<u8>) {
        let p = path(manifest_dir, name);
        if bless() {
            let c = record();
            assert!(c.len() <= MAX_BYTES, "golden {name}: {} bytes, over {MAX_BYTES}", c.len());
            compare(name, &c, actual, "the C oracle's output");
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            if std::fs::read(&p).ok().as_deref() != Some(&c[..]) {
                std::fs::write(&p, &c).unwrap_or_else(|e| panic!("writing {}: {e}", p.display()));
                eprintln!("golden {name}: recorded {}", p.display());
            }
            return;
        }
        let want = std::fs::read(&p).unwrap_or_else(|e| {
            panic!("golden {name}: {} ({e}); record it with Q3H_BLESS=1", p.display())
        });
        compare(name, &want, actual, "the golden file");
    }

    /// Asserts `actual == want`; on a difference, names the first differing
    /// line (text) or byte offset (binary).
    #[track_caller]
    fn compare(name: &str, want: &[u8], actual: &[u8], what: &str) {
        if want == actual {
            return;
        }
        if let (Ok(w), Ok(a)) = (std::str::from_utf8(want), std::str::from_utf8(actual)) {
            let (wl, al): (Vec<&str>, Vec<&str>) = (w.lines().collect(), a.lines().collect());
            let i = wl.iter().zip(&al).position(|(x, y)| x != y).unwrap_or(wl.len().min(al.len()));
            panic!(
                "golden {name}: Rust differs from {what} at line {} ({} vs {} lines)\n  want: {}\n  got:  {}",
                i + 1,
                wl.len(),
                al.len(),
                wl.get(i).unwrap_or(&"<end>"),
                al.get(i).unwrap_or(&"<end>")
            );
        }
        let i = want.iter().zip(actual).position(|(x, y)| x != y).unwrap_or(want.len().min(actual.len()));
        panic!(
            "golden {name}: Rust differs from {what} at byte {i} ({} vs {} bytes): want {:?}, got {:?}",
            want.len(),
            actual.len(),
            want.get(i),
            actual.get(i)
        );
    }
}

/// `golden!(name, actual, record)`: [`golden::check`] on the calling
/// crate's `tests/golden/<name>`. `actual` is anything that derefs to
/// `[u8]` (a `String`, `Vec<u8>`, `&str`...); `record` is a closure
/// returning the C oracle's output as `Vec<u8>`.
#[macro_export]
macro_rules! golden {
    ($name:expr, $actual:expr, $record:expr) => {
        $crate::golden::check(env!("CARGO_MANIFEST_DIR"), $name, AsRef::<[u8]>::as_ref(&$actual), $record)
    };
}

#[cfg(test)]
mod tests {
    use super::paks;
    use std::panic::catch_unwind;

    // one test: it sets the process's environment
    #[test]
    fn require_paks_turns_a_skip_into_a_failure() {
        let empty = std::env::temp_dir().join(format!("q3testkit-nopaks-{}", std::process::id()));
        std::env::set_var("Q3H_PAKS", &empty);
        std::env::set_var("Q3H_MP_PAKS", &empty);
        std::env::remove_var("Q3H_REQUIRE_PAKS");
        assert!(!paks::required());
        assert_eq!(paks::baseq3(), None);
        assert_eq!(paks::pak0(), None);
        assert_eq!(paks::missionpack(), None);
        paks::missing("pak0.pk3");
        for v in ["0", ""] {
            std::env::set_var("Q3H_REQUIRE_PAKS", v);
            assert!(!paks::required());
        }
        std::env::set_var("Q3H_REQUIRE_PAKS", "1");
        assert!(paks::required());
        assert!(catch_unwind(paks::baseq3).is_err());
        assert!(catch_unwind(paks::pak0).is_err());
        assert!(catch_unwind(paks::missionpack).is_err());
        assert!(catch_unwind(|| paks::missing("pak0.pk3")).is_err());
        std::env::remove_var("Q3H_REQUIRE_PAKS");
    }

    #[test]
    fn fnv64_is_fnv1a() {
        assert_eq!(super::golden::fnv64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(super::golden::fnv64(b"a"), 0xaf63_dc4c_8601_ec8c);
    }

    // golden::check without Q3H_BLESS (never set by this crate's tests)
    #[test]
    fn golden_check_compares_with_the_file() {
        let dir = std::env::temp_dir().join(format!("q3testkit-golden-{}", std::process::id()));
        let d = dir.to_str().unwrap();
        std::fs::create_dir_all(dir.join("tests/golden")).unwrap();
        std::fs::write(super::golden::path(d, "g.txt"), "one\ntwo\n").unwrap();
        super::golden::check(d, "g.txt", b"one\ntwo\n", || unreachable!());
        let e = catch_unwind(|| super::golden::check(d, "g.txt", b"one\nthree\n", Vec::new)).unwrap_err();
        assert!(e.downcast_ref::<String>().unwrap().contains("line 2"));
        assert!(catch_unwind(|| super::golden::check(d, "missing", b"", Vec::new)).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// `c_dll_entry!(krate::dllEntry)`: a C-ABI `dllEntry` for a Rust module,
/// taking id's variadic `intptr_t syscall(intptr_t, ...)` (the oracles'
/// q3rg_syscall, q3rc_syscall, q3ru_syscall), so a test hands the C and
/// the Rust module the same entry. The Rust module gets a system call
/// function (q3host's SyscallFn) that passes its 16 arguments on to the
/// variadic. Each use has its own stored variadic. Test-only: the engine
/// hands the module its Rust function directly.
#[macro_export]
macro_rules! c_dll_entry {
    ($entry:path) => {{
        type Variadic = unsafe extern "C" fn(isize, ...) -> isize;
        static VARIADIC: ::std::sync::atomic::AtomicUsize = ::std::sync::atomic::AtomicUsize::new(0);
        unsafe fn forward(a: &[isize; 16]) -> isize {
            let f = VARIADIC.load(::std::sync::atomic::Ordering::Relaxed);
            assert!(f != 0, "a system call before dllEntry");
            let f: Variadic = ::std::mem::transmute::<usize, Variadic>(f);
            f(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], a[12], a[13], a[14], a[15])
        }
        unsafe extern "C" fn entry(f: Variadic) {
            VARIADIC.store(f as usize, ::std::sync::atomic::Ordering::Relaxed);
            $entry(forward)
        }
        entry as unsafe extern "C" fn(Variadic)
    }};
}
