//! A copy of the engine is the engine: cloned mid-run, the original and
//! the copy go on to the same hash stream, and a copy given other input
//! goes its own way. The first test needs no game data (an idle dedicated
//! server on an empty game directory); the second plays a bot match on
//! q3dm7 and needs the paks (`Q3H_PAKS`, as harness/common.sh has it).

use q3sim::engine::SimEngine;
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("q3sim-clone-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn args(base: &Path, home: &Path, extra: &[&str]) -> Vec<String> {
    let mut a: Vec<String> = ["+set", "fs_basepath", base.to_str().unwrap(), "+set", "fs_homepath", home.to_str().unwrap()]
        .iter()
        .map(|s| s.to_string())
        .collect();
    a.extend(["+set", "com_statehash", "1", "+set", "journal", "0"].iter().map(|s| s.to_string()));
    a.extend(extra.iter().map(|s| s.to_string()));
    a
}

fn hashes(e: &SimEngine, from: usize) -> Vec<(i32, i32, u64, u64)> {
    e.history()[from..].iter().map(|o| (o.frame, o.time, o.server_hash, o.client_hash)).collect()
}

fn paks() -> Option<PathBuf> {
    let dir = match std::env::var_os("Q3H_PAKS") {
        Some(d) => PathBuf::from(d),
        None => PathBuf::from(std::env::var_os("HOME")?)
            .join("snap/steam/common/.local/share/Steam/steamapps/common/Quake 3 Arena/baseq3"),
    };
    dir.join("pak0.pk3").exists().then_some(dir)
}

/// The three runs every test makes from one point: the original goes on;
/// a copy goes on the same; a copy is given a console line the others do not get.
fn check(mut orig: SimEngine, ahead_ms: i32, line: &str) {
    let now = orig.platform().now();
    let at = hashes(&orig, 0).len();
    let mut same = orig.fork().unwrap_or_else(|e| panic!("{e}"));
    let mut other = orig.fork().unwrap();
    other.platform().console_at(now + 20, line);
    orig.run_until(now + ahead_ms).unwrap();
    same.run_until(now + ahead_ms).unwrap();
    other.run_until(now + ahead_ms).unwrap();
    let (o, s, x) = (hashes(&orig, at), hashes(&same, at), hashes(&other, at));
    assert!(o.len() > 20, "{} frames", o.len());
    assert!(o.iter().any(|h| h.2 != 0), "the server ran a match");
    assert_eq!(o, s, "a copy goes on as the original does");
    assert_ne!(o, x, "a copy given other input does not");
    // and the original is what it was: a second copy made now, from the
    // finished original, agrees with it on what comes next
    let end = orig.platform().now();
    let mut later = orig.fork().unwrap();
    orig.run_until(end + 200).unwrap();
    later.run_until(end + 200).unwrap();
    assert_eq!(hashes(&orig, at + o.len()), hashes(&later, at + o.len()));
}

/// An idle server has nothing to hash: what a copy has of its own is its cvars
#[test]
fn a_copy_of_an_idle_server_has_state_of_its_own() {
    let base = tmp("base");
    std::fs::create_dir_all(base.join("demota")).unwrap();
    std::fs::write(base.join("demota/default.cfg"), "set x 1\n").unwrap();
    let home = tmp("home");
    let mut e = SimEngine::new(3, &args(&base, &home, &[])).unwrap_or_else(|e| panic!("{e}"));
    e.platform().console_at(100, "set foo 1");
    e.run_until(300).unwrap();
    if let Err(blocked) = e.snapshot() {
        panic!("not Clone: {blocked:#?}");
    }
    let mut copy = e.fork().unwrap_or_else(|e| panic!("{e}"));
    let foo = |e: &mut SimEngine| e.with(|| qcommon::cvar::Cvar_VariableString(c"foo").into_string().unwrap()).unwrap();
    copy.platform().console_at(copy.platform().now() + 10, "set foo 2");
    copy.run_until(600).unwrap();
    e.run_until(600).unwrap();
    assert_eq!((foo(&mut e), foo(&mut copy)), ("1".to_owned(), "2".to_owned()));
    assert_eq!(e.history().len(), copy.history().len());
}

fn bot_match(vm_game: &str) {
    let Some(paks) = paks() else {
        eprintln!("no paks: skipped");
        return;
    };
    let base = paks.parent().unwrap().to_owned();
    let home = tmp(&format!("match-home{vm_game}"));
    let a = args(
        &base,
        &home,
        &["+set", "vm_game", vm_game, "+set", "bot_enable", "1", "+set", "g_doWarmup", "0", "+set", "sv_pure", "0", "+map", "q3dm7"],
    );
    let mut e = SimEngine::new(1, &a).unwrap_or_else(|e| panic!("{e}"));
    for (ms, cmd) in [(1000, "addbot sarge 4"), (1000, "addbot doom 4"), (1500, "addbot major 3")] {
        e.platform().console_at(ms, cmd);
    }
    e.run_until(8000).unwrap();
    if let Err(blocked) = e.snapshot() {
        panic!("not Clone: {blocked:#?}");
    }
    check(e, 6000, "addbot visor 5");
}

#[test]
fn a_copy_of_a_bot_match_goes_on_as_the_original_does() {
    bot_match("0");
}

#[test]
fn a_copy_of_a_bot_match_on_the_qvm_goes_on_as_the_original_does() {
    bot_match("2");
}
