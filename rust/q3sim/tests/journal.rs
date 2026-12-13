//! Record and replay without the paks: q3sim on an empty "demota" game
//! directory (a lone default.cfg), idle, with a scripted console. What a
//! replay must reproduce is the recording's output and statehash stream,
//! from the journal alone: its script is gone, its clock step differs, and
//! the config file on disk has changed since.

use std::path::{Path, PathBuf};
use std::process::Command;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("q3sim-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A run of q3sim: stdout+stderr
fn run(base: &Path, home: &Path, args: &[&str], journal: u8) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_q3sim"))
        .args(["-echo"])
        .args(args)
        .arg("+set")
        .arg("fs_basepath")
        .arg(base)
        .arg("+set")
        .arg("fs_homepath")
        .arg(home)
        .args(["+set", "com_statehash", "1", "+set", "journal", &journal.to_string()])
        .output()
        .unwrap();
    assert!(out.status.success(), "q3sim failed: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn hashes(log: &str) -> Vec<&str> {
    log.lines().filter(|l| l.starts_with("statehash ")).collect()
}

fn lines_after_init<'a>(log: &'a str, needle: &str) -> Vec<&'a str> {
    log.lines().filter(|l| l.contains(needle)).collect()
}

#[test]
fn a_replay_is_the_recording_without_its_script_clock_or_config() {
    let base = tmp("base");
    std::fs::create_dir_all(base.join("demota")).unwrap();
    std::fs::write(base.join("demota/default.cfg"), "set x 1\n").unwrap();
    let home = tmp("home");
    std::fs::create_dir_all(home.join("demota")).unwrap();
    std::fs::write(home.join("demota/q3config.cfg"), "seta journaltest recorded\n").unwrap();
    let script = home.join("script.txt");
    std::fs::write(&script, "20 journaltest\n30 echo marker-a\n90 echo marker-b\n200 quit\n").unwrap();

    let rec = run(&base, &home, &["-step", "3", "-script", script.to_str().unwrap()], 1);
    assert!(rec.contains("Journaling events"));
    assert!(!lines_after_init(&rec, "\"journaltest\" is:\"recorded").is_empty(), "{rec}");
    let h = hashes(&rec);
    assert!(h.len() > 50, "{} statehash lines", h.len());

    // the config file has changed since, the sim's clock is different and
    // there is no script: the journal alone drives the replay
    std::fs::write(home.join("demota/q3config.cfg"), "seta journaltest changed\n").unwrap();
    let mut replays = Vec::new();
    for _ in 0..2 {
        let copy = tmp("replay-home");
        copy_dir(&home, &copy);
        let rep = run(&base, &copy, &["-step", "11"], 2);
        assert!(rep.contains("Replaying journaled events"));
        replays.push(rep);
    }
    for rep in &replays {
        assert!(!lines_after_init(rep, "\"journaltest\" is:\"recorded").is_empty(), "config came from disk:\n{rep}");
        assert!(rep.contains("marker-a") && rep.contains("marker-b"));
        assert_eq!(hashes(rep), h, "state hash stream differs from the recording");
    }
}

#[test]
fn a_missing_journal_falls_back_to_no_journal() {
    let base = tmp("base2");
    std::fs::create_dir_all(base.join("demota")).unwrap();
    std::fs::write(base.join("demota/default.cfg"), "set x 1\n").unwrap();
    let home = tmp("home2");
    let script = home.join("script.txt");
    std::fs::write(&script, "10 quit\n").unwrap();
    let log = run(&base, &home, &["-script", script.to_str().unwrap()], 2);
    assert!(log.contains("Couldn't open journal files"));
}

fn copy_dir(from: &Path, to: &Path) {
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dst = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            std::fs::create_dir_all(&dst).unwrap();
            copy_dir(&e.path(), &dst);
        } else {
            std::fs::copy(e.path(), dst).unwrap();
        }
    }
}

/// A run of q3sim with `args` after the usual ones, and a script
fn run_script(base: &Path, home: &Path, script: &str, args: &[&str]) -> String {
    let path = home.join("script.txt");
    std::fs::create_dir_all(home).unwrap();
    std::fs::write(&path, script).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_q3sim"))
        .args(["-echo", "-step", "3", "-script"])
        .arg(&path)
        .arg("+set")
        .arg("fs_basepath")
        .arg(base)
        .arg("+set")
        .arg("fs_homepath")
        .arg(home)
        .args(["+set", "com_statehash", "1"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "q3sim failed: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn demota(name: &str) -> (PathBuf, PathBuf) {
    let base = tmp(&format!("{name}-base"));
    std::fs::create_dir_all(base.join("demota")).unwrap();
    std::fs::write(base.join("demota/default.cfg"), "set x 1\n").unwrap();
    (base, tmp(&format!("{name}-home")))
}

const SESSION: &str = "20 echo marker-a\n60 savestate snap\n90 echo marker-b\n200 quit\n";

/// `+replay NAME` plays the journal and, at the quit that ended it, goes
/// live: the engine carries on from there on the platform's clock, the
/// journal grows, and a replay of the longer journal is the whole session.
#[test]
fn a_replay_that_goes_live_carries_on_and_extends_the_journal() {
    let (base, home) = demota("live");
    let rec = run_script(&base, &home, SESSION, &["+set", "journal", "1", "+set", "journal_name", "s"]);
    let h = hashes(&rec).into_iter().map(str::to_owned).collect::<Vec<_>>();
    assert!(h.len() > 50);

    let copy = tmp("live-copy");
    copy_dir(&home, &copy);
    let live = run_script(&base, &copy, "50 echo live-1\n150 quit\n", &["+replay", "s"]);
    assert!(live.contains("Replaying journaled events") && live.contains("Journal replay done: live from"), "{live}");
    let (a, b, l) = (live.find("marker-b"), live.find("Journal replay done"), live.find("live-1"));
    assert!(a.is_some() && b > a && l > b, "markers in order: {live}");
    let lh: Vec<&str> = hashes(&live);
    assert_eq!(lh[..h.len()].iter().map(|s| s.to_string()).collect::<Vec<_>>(), h, "the replay is the recording");
    assert!(lh.len() > h.len() + 40, "and the run goes on after it: {} frames", lh.len());

    // the journal is the whole session now: a plain replay of it ends where the live run did
    let again = tmp("live-again");
    copy_dir(&copy, &again);
    let rep = run_script(&base, &again, "", &["+set", "journal", "2", "+set", "journal_name", "s"]);
    assert!(rep.contains("live-1"));
    assert_eq!(hashes(&rep), lh, "the extended journal replays to the same stream");
}

/// A seek goes live at a time of the journal, cutting it there
#[test]
fn a_seek_cuts_the_journal_at_a_time() {
    let (base, home) = demota("seek");
    let rec = run_script(&base, &home, SESSION, &["+set", "journal", "1", "+set", "journal_name", "s"]);
    let h = hashes(&rec).into_iter().map(str::to_owned).collect::<Vec<_>>();
    let live = run_script(&base, &home, "30 echo live-1\n90 quit\n", &["+replay", "s", "+seek", "50"]);
    assert!(live.contains("marker-a") && !live.contains("marker-b"), "marker-b is after 50 ms: {live}");
    assert!(live.contains("live-1"));
    let lh = hashes(&live);
    // the frames up to 50 ms are the recording's, and the clock goes on in the same steps
    let upto = h.iter().take_while(|l| l.split(' ').nth(2).and_then(|t| t.parse::<i32>().ok()).is_some_and(|t| t <= 50)).count();
    assert!(upto > 10);
    assert_eq!(lh[..upto].iter().map(|s| s.to_string()).collect::<Vec<_>>(), h[..upto].to_vec());
    assert_eq!(lh[upto..].len() > 20, true);
    assert_eq!(lh[upto], h[upto], "the clock is continuous across the seek");
}

/// A saved state is a prefix of the journal: loaded, it plays to the save
/// and is live from there
#[test]
fn a_saved_state_loads_to_where_it_was_saved() {
    let (base, home) = demota("state");
    let rec = run_script(&base, &home, SESSION, &["+set", "journal", "1", "+set", "journal_name", "s"]);
    assert!(rec.contains("Saved snap-state.dat"), "{rec}");
    let h = hashes(&rec).into_iter().map(str::to_owned).collect::<Vec<_>>();
    assert!(home.join("demota/snap-state.dat").exists());

    let fresh = tmp("state-fresh");
    std::fs::create_dir_all(fresh.join("demota")).unwrap();
    std::fs::copy(home.join("demota/snap-state.dat"), fresh.join("demota/snap-state.dat")).unwrap();
    let live = run_script(&base, &fresh, "30 echo live-1\n90 quit\n", &["+loadstate", "snap"]);
    assert!(live.contains("Loading snap-state.dat"), "{live}");
    assert!(live.contains("marker-a") && !live.contains("marker-b"), "{live}");
    assert!(live.contains("live-1"));
    let lh = hashes(&live);
    let n = lh.len().min(h.len()).min(60);
    assert!(n > 20);
    assert_eq!(lh[..n], h[..n], "the loaded state is the recording up to the save, and the clock goes on in step");
}

fn paks() -> Option<PathBuf> {
    let dir = match std::env::var_os("Q3H_PAKS") {
        Some(d) => PathBuf::from(d),
        None => PathBuf::from(std::env::var_os("HOME")?)
            .join("snap/steam/common/.local/share/Steam/steamapps/common/Quake 3 Arena/baseq3"),
    };
    dir.join("pak0.pk3").exists().then_some(dir)
}

/// A bot match, recorded, replayed to its quit and live from there: the
/// replay is the recording to the hash, the live part is a match that goes
/// on (the bots play, the clock is the recording's), and the journal of the
/// whole replays to the same stream. Needs the paks.
#[test]
fn a_bot_match_replayed_live_goes_on_and_replays_whole() {
    let Some(paks) = paks() else {
        eprintln!("no paks: skipped");
        return;
    };
    let base = paks.parent().unwrap().to_owned();
    let home = tmp("match-home");
    let match_args = ["+set", "vm_game", "0", "+set", "bot_enable", "1", "+set", "g_doWarmup", "0", "+set", "sv_pure", "0", "+map", "q3dm7"];
    let mut rec_args = vec!["+set", "journal", "1", "+set", "journal_name", "m"];
    rec_args.extend(match_args);
    let rec = run_script(&base, &home, "1000 addbot sarge 4\n1000 addbot doom 4\n6000 quit\n", &rec_args);
    let h: Vec<String> = hashes(&rec).into_iter().map(str::to_owned).collect();
    assert!(h.len() > 100, "{} frames", h.len());

    let copy = tmp("match-copy");
    copy_dir(&home, &copy);
    let mut live_args = vec!["+replay", "m"];
    live_args.extend(match_args);
    // the clock of the platform starts at 0 at the quit: 3 more seconds
    let live = run_script(&base, &copy, "500 addbot major 3\n3000 quit\n", &live_args);
    assert!(live.contains("Journal replay done: live from"), "{live}");
    let lh: Vec<String> = hashes(&live).into_iter().map(str::to_owned).collect();
    assert_eq!(lh[..h.len()], h[..], "the replay is the recording");
    assert!(lh.len() > h.len() + 40, "{} frames after the {}", lh.len(), h.len());
    // the third bot joined the match that went on
    assert!(lh[h.len() + 20..].iter().any(|l| !l.ends_with("0000000000000000 0000000000000000")));

    let again = tmp("match-again");
    copy_dir(&copy, &again);
    let mut rep_args = vec!["+set", "journal", "2", "+set", "journal_name", "m"];
    rep_args.extend(match_args);
    let rep = run_script(&base, &again, "", &rep_args);
    assert_eq!(hashes(&rep), lh.iter().map(String::as_str).collect::<Vec<_>>(), "the journal of the whole replays to the same stream");
}
