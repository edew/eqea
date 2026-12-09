//! Plumbing the test crates share. For now: where id's paks are.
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
}
