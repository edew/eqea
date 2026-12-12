//! A small fleet twice in one test process: the engines of both runs live
//! on threads of this process, and the two runs must agree to the hash.
//! Needs the game's paks (`Q3H_PAKS`, the directory with pak0.pk3, as
//! harness/common.sh has it); without them the test passes without running.

use q3fleet::{run, Config};
use std::path::PathBuf;

fn paks() -> Option<PathBuf> {
    let dir = match std::env::var_os("Q3H_PAKS") {
        Some(d) => PathBuf::from(d),
        None => {
            let home = std::env::var_os("HOME")?;
            PathBuf::from(home).join("snap/steam/common/.local/share/Steam/steamapps/common/Quake 3 Arena/baseq3")
        }
    };
    dir.join("pak0.pk3").exists().then_some(dir)
}

#[test]
fn two_runs_of_four_clients_agree() {
    let Some(paks) = paks() else {
        eprintln!("no paks: skipped");
        return;
    };
    let base = paks.parent().unwrap().to_owned();
    let tmp = std::env::temp_dir().join(format!("q3fleet-test-{}", std::process::id()));
    let mut reports = Vec::new();
    for n in 0..2 {
        let mut cfg = Config::new(base.clone(), tmp.join(n.to_string()), "q3dm1");
        cfg.clients = 4;
        cfg.seconds = 10;
        reports.push(run(&cfg).unwrap_or_else(|e| panic!("{e}")));
    }
    let _ = std::fs::remove_dir_all(&tmp);
    let (a, b) = (&reports[0], &reports[1]);
    assert_eq!(a.entered, 4, "every client entered the game");
    assert!(a.errors.is_empty(), "{:?}", a.errors);
    assert!(a.dropped > 0 && a.duplicated > 0, "the network was lossy");
    assert_eq!(a.hashes, b.hashes);
    assert_eq!(a.per_second, b.per_second);
    assert_eq!(a.combined, b.combined);
}
