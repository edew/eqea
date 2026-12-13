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

/// Runs `plain` and a rewound copy of it (on a thread with the fleet's stack)
fn plain_and_rewound(name: &str, mut plain: Config, rewind: impl FnOnce(&mut Config)) -> (q3fleet::Report, q3fleet::Report) {
    let tmp = std::env::temp_dir().join(format!("q3fleet-{name}-{}", std::process::id()));
    plain.homebase = tmp.join("plain");
    plain.clients = 3;
    plain.seconds = 6;
    plain.one_thread = true;
    let mut rewound = plain.clone();
    rewound.homebase = tmp.join("rewound");
    rewound.rewind_at = Some(2);
    rewind(&mut rewound);
    let r = std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || (run(&plain).unwrap_or_else(|e| panic!("{e}")), run(&rewound).unwrap_or_else(|e| panic!("{e}"))))
        .unwrap()
        .join()
        .unwrap();
    let _ = std::fs::remove_dir_all(&tmp);
    r
}

fn config(game: Option<bool>, client: Option<bool>) -> Option<Config> {
    let base = paks()?.parent().unwrap().to_owned();
    let mut c = Config::new(base, PathBuf::new(), "q3dm1");
    c.game_native = game;
    c.client_native = client;
    Some(c)
}

/// The rewind on the pak's QVMs: the game, and the clients' cgame and ui,
/// each in a VM whose memory and files the copy must carry; and mixed.
#[test]
fn a_fleet_on_qvms_played_again_from_copies_is_the_same_run() {
    for (name, game, client) in [("qvm", false, false), ("qvmgame", false, true), ("qvmclient", true, false)] {
        let Some(cfg) = config(Some(game), Some(client)) else {
            eprintln!("no paks: skipped");
            return;
        };
        let (a, b) = plain_and_rewound(name, cfg, |_| {});
        assert_eq!(b.first_pass, Some(a.combined), "{name}: the first pass is the run without copies");
        assert_eq!(b.combined, a.combined, "{name}: and so is the second");
        assert_eq!(a.hashes, b.hashes, "{name}");
        assert_eq!(b.entered, 3, "{name}");
        assert!(b.errors.is_empty(), "{name}: {:?}", b.errors);
    }
}

/// A fleet forked mid-match into two copies: with the same input they stay
/// one, and with other input (the clients' pilots reseeded) they part,
/// though what came before the fork is theirs in common.
#[test]
fn forks_of_a_fleet_fed_other_input_diverge() {
    let Some(cfg) = config(None, None) else {
        eprintln!("no paks: skipped");
        return;
    };
    let (plain, forked) = plain_and_rewound("fork", cfg.clone(), |c| c.rewind_seed = Some(77));
    // the first pass is the run as it was, the second the fork
    assert_eq!(forked.first_pass, Some(plain.combined), "the first pass is untouched by the copies");
    assert_ne!(forked.combined, plain.combined, "other input, another run");
    assert_ne!(forked.hashes, plain.hashes);
    // play starts at 16.4 s, the fork is 2 s in, at 18.4: the seconds before 18 are common
    assert_eq!(plain.per_second[..18], forked.per_second[..18], "what came before the fork is common");
    // the same input from the fork: still one run
    let (a, b) = plain_and_rewound("fork-same", cfg, |_| {});
    assert_eq!(b.first_pass, Some(a.combined));
    assert_eq!(a.combined, b.combined);
}
