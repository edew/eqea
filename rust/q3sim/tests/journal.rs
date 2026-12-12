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
