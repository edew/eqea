//! A small fleet three times in one test process: twice with the engines on
//! threads of their own and once with all of them values that one thread
//! runs in turn. The three runs must agree to the hash.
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
fn three_runs_of_four_clients_agree() {
    let Some(paks) = paks() else {
        eprintln!("no paks: skipped");
        return;
    };
    let base = paks.parent().unwrap().to_owned();
    let tmp = std::env::temp_dir().join(format!("q3fleet-test-{}", std::process::id()));
    let mut reports = Vec::new();
    for n in 0..3 {
        let mut cfg = Config::new(base.clone(), tmp.join(n.to_string()), "q3dm1");
        cfg.clients = 4;
        cfg.seconds = 10;
        cfg.one_thread = n == 2;
        reports.push(run(&cfg).unwrap_or_else(|e| panic!("{e}")));
    }
    let _ = std::fs::remove_dir_all(&tmp);
    let a = &reports[0];
    for b in &reports[1..] {
        assert_eq!(a.hashes, b.hashes);
        assert_eq!(a.per_second, b.per_second);
        assert_eq!(a.combined, b.combined);
    }
    assert_eq!(a.entered, 4, "every client entered the game");
    assert!(a.errors.is_empty(), "{:?}", a.errors);
    assert!(a.dropped > 0 && a.duplicated > 0, "the network was lossy");
}

/// Every engine of a fleet (a server and four clients, each a copy of a
/// value, the clients' cgame and ui included) is copied part-way through
/// the play; the run ends, goes back to the copies and plays that stretch
/// again. The second pass is the first, to the hash, and is the run that
/// never copied anything.
#[test]
fn a_fleet_played_again_from_copies_of_its_engines_is_the_same_run() {
    let Some(paks) = paks() else {
        eprintln!("no paks: skipped");
        return;
    };
    let base = paks.parent().unwrap().to_owned();
    let tmp = std::env::temp_dir().join(format!("q3fleet-rewind-{}", std::process::id()));
    let mut plain = Config::new(base.clone(), tmp.join("plain"), "q3dm1");
    plain.clients = 4;
    plain.seconds = 8;
    plain.one_thread = true;
    let mut rewound = plain.clone();
    rewound.homebase = tmp.join("rewound");
    rewound.rewind_at = Some(3);
    // a copy of a client's state is built on the stack before it is boxed:
    // the engines are run on a thread with the stack the fleet's own have
    let (a, b) = std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || (run(&plain).unwrap_or_else(|e| panic!("{e}")), run(&rewound).unwrap_or_else(|e| panic!("{e}"))))
        .unwrap()
        .join()
        .unwrap();
    let _ = std::fs::remove_dir_all(&tmp);
    assert_eq!(b.first_pass, Some(a.combined), "the first pass is the run without copies");
    assert_eq!(b.combined, a.combined, "and so is the second");
    assert_eq!(a.hashes, b.hashes);
    assert_eq!(b.entered, 4);
}
