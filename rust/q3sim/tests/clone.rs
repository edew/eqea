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

use q3sim::engine::Timeline;

fn match_args(base: &Path, home: &Path, extra: &[&str]) -> Vec<String> {
    let mut e = vec!["+set", "vm_game", "0", "+set", "bot_enable", "1", "+set", "g_doWarmup", "0", "+set", "sv_pure", "0", "+map", "q3dm7"];
    e.extend(extra);
    args(base, home, &e)
}

fn add_bots(e: &SimEngine) {
    for (ms, cmd) in [(1000, "addbot sarge 4"), (1000, "addbot doom 4"), (1500, "addbot major 3")] {
        e.platform().console_at(ms, cmd);
    }
}

/// Seeking is restoring a snapshot and running forward: every frame reached
/// that way has the hash the straight run had, going back and forth
#[test]
fn a_timeline_seeks_and_rewinds_to_the_frames_the_run_had() {
    let Some(paks) = paks() else {
        eprintln!("no paks: skipped");
        return;
    };
    let base = paks.parent().unwrap().to_owned();
    let a = match_args(&base, &tmp("tl-home-a"), &[]);
    let e = SimEngine::new(1, &a).unwrap_or_else(|e| panic!("{e}"));
    add_bots(&e);
    let mut straight = Timeline::new(e, 1000).unwrap_or_else(|e| panic!("{e}"));
    straight.advance_to(6000).unwrap();
    assert_eq!(straight.snapshots(), 7, "one at the first frame and one every 1000");
    let want = hashes(straight.run(), 0);
    assert!(want.iter().any(|h| h.2 != 0));

    // another run of the same: back to 2500, on to 4000, back 1200, to the end
    let e = SimEngine::new(1, &match_args(&base, &tmp("tl-home-b"), &[])).unwrap();
    add_bots(&e);
    let mut tl = Timeline::new(e, 1000).unwrap();
    tl.advance_to(5000).unwrap();
    tl.seek(2500).unwrap();
    assert_eq!(tl.frame(), 2500);
    assert_eq!(hashes(tl.run(), 0), want[..2500]);
    tl.advance_to(4000).unwrap();
    tl.rewind(1200).unwrap();
    assert_eq!(tl.frame(), 2800);
    tl.seek(6000).unwrap();
    assert_eq!(hashes(tl.run(), 0), want, "every frame is the straight run's");
    tl.seek(0).unwrap();
    assert_eq!(tl.frame(), 0);
}

/// The same over a journal: the engine that replays is copied too (its
/// files reopen where they were), and goes live at the end of the journal
/// in the copies as it did in the first run
#[test]
fn a_timeline_over_a_replay_goes_back_and_forth_across_the_end_of_the_journal() {
    let Some(paks) = paks() else {
        eprintln!("no paks: skipped");
        return;
    };
    let base = paks.parent().unwrap().to_owned();
    let home = tmp("tl-rec");
    let mut rec = SimEngine::new(1, &match_args(&base, &home, &["+set", "journal", "1", "+set", "journal_name", "t"])).unwrap();
    add_bots(&rec);
    rec.run_until(5000).unwrap();
    let recorded = hashes(&rec, 0);
    assert!(recorded.len() > 100);

    let copy = tmp("tl-play");
    copy_tree(&home, &copy);
    let e = SimEngine::new(1, &match_args(&base, &copy, &["+replay", "t"])).unwrap_or_else(|e| panic!("{e}"));
    let mut tl = Timeline::new(e, 500).unwrap();
    // a replay is as fast as the CPU: the whole journal, then live frames beyond it
    let end = recorded.len() + 300;
    tl.advance_to(end).unwrap();
    let played = hashes(tl.run(), 0);
    assert_eq!(played[..recorded.len()], recorded[..], "the replay is the recording");
    tl.seek(recorded.len() - 50).unwrap();
    tl.advance_to(end).unwrap();
    assert_eq!(hashes(tl.run(), 0), played, "across the end of the journal again, the same");
    tl.rewind(200).unwrap();
    assert_eq!(hashes(tl.run(), 0), played[..end - 200]);
}

fn copy_tree(from: &Path, to: &Path) {
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dst = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            std::fs::create_dir_all(&dst).unwrap();
            copy_tree(&e.path(), &dst);
        } else {
            std::fs::copy(e.path(), dst).unwrap();
        }
    }
}

/// Two runs that part: the frame is the first with another hash, the field
/// is named from the states read at that frame
#[test]
fn bisect_names_the_first_frame_and_field_two_runs_differ_in() {
    let Some(paks) = paks() else {
        eprintln!("no paks: skipped");
        return;
    };
    let base = paks.parent().unwrap().to_owned();
    let run = |name: &str, extra: Option<(i32, &str)>| {
        let e = SimEngine::new(1, &match_args(&base, &tmp(name), &[])).unwrap_or_else(|e| panic!("{e}"));
        add_bots(&e);
        if let Some((ms, cmd)) = extra {
            e.platform().console_at(ms, cmd);
        }
        Timeline::new(e, 500).unwrap()
    };
    let (mut a, mut b) = (run("bi-a", None), run("bi-b", None));
    assert!(q3sim::engine::bisect(&mut a, &mut b, 4000).unwrap().is_none(), "the same run is the same");

    // the second run is told to change gravity at 3000 ms
    let (mut a, mut b) = (run("bi-c", None), run("bi-d", Some((3000, "set g_gravity 400"))));
    let d = q3sim::engine::bisect(&mut a, &mut b, 4000).unwrap().expect("they differ");
    assert!((3000..3100).contains(&d.a.time) && d.a.time == d.b.time, "the first frame after the command: {} ms, frame {}", d.a.time, d.frame);
    assert_ne!(d.a.server_hash, d.b.server_hash);
    let f = d.field.expect("a field is named");
    assert_eq!(f.side, "server");
    // the server tells its clients: the first path in order is a reliable command
    assert!(f.b.contains("g_gravity changed to 400"), "{f:?}");
    assert_ne!(f.a, f.b);
}

/// What quake3's `rewind` does to its engine, without the window: a copy
/// made while the journal records, put back, replays the recording from where
/// the copy was to the time asked for (the frames are the ones it played the
/// first time, the console lines before the time are run again and the ones
/// after it are not), and goes live there with the journal cut.
#[test]
fn a_recording_put_back_to_a_snapshot_replays_to_a_time_and_goes_live() {
    let base = tmp("rb-base");
    std::fs::create_dir_all(base.join("demota")).unwrap();
    std::fs::write(base.join("demota/default.cfg"), "set x 1\n").unwrap();
    let home = tmp("rb-home");
    let a: Vec<String> = [
        "+set", "fs_basepath", base.to_str().unwrap(), "+set", "fs_homepath", home.to_str().unwrap(), "+set", "com_statehash", "1",
        "+set", "journal", "1", "+set", "journal_name", "rt",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let mut e = SimEngine::new(3, &a).unwrap_or_else(|e| panic!("{e}"));
    for (ms, line) in [(100, "set foo 1"), (500, "set bar 1"), (900, "set baz 1")] {
        e.platform().console_at(ms, line);
    }
    e.run_until(300).unwrap();
    let mark = e.with(qcommon::host::journal::mark).unwrap().expect("the journal records");
    let snap = e.snapshot().unwrap_or_else(|b| panic!("not Clone: {b:?}"));
    e.run_until(1200).unwrap();
    let first = hashes(&e, snap.frames());
    let journal = home.join("demota/rt-journal.dat");
    let whole = std::fs::metadata(&journal).unwrap().len();
    let cvar = |e: &mut SimEngine, n: &std::ffi::CStr| e.with(|| qcommon::cvar::Cvar_VariableString(n).into_string().unwrap()).unwrap();
    assert_eq!(cvar(&mut e, c"baz"), "1");

    // back to the snapshot, to replay as far as 700 ms
    e.restore(&snap).unwrap();
    assert_eq!(cvar(&mut e, c"bar"), "", "the copy is as it was at 300 ms");
    assert!(e.with(|| qcommon::journal::Com_ResumeJournal(mark, 700, None, None)).unwrap(), "the files reopen at the mark");
    assert!(e.with(qcommon::host::journal::replaying).unwrap());
    let from = e.history().len();
    while e.with(qcommon::host::journal::replaying).unwrap() {
        e.frame().unwrap();
        assert!(e.history().len() - from < 2000, "it goes live");
    }
    let replayed = hashes(&e, from);
    let n = replayed.len();
    assert!(n > 50, "{n} frames replayed");
    assert_eq!(replayed[..n - 1], first[..n - 1], "the frames are the ones played the first time");
    assert_eq!(cvar(&mut e, c"bar"), "1", "a console line before the time was run again");
    assert_eq!(cvar(&mut e, c"baz"), "", "and one after it was not");
    assert!(std::fs::metadata(&journal).unwrap().len() < whole, "the journal is cut where it went live");
    // and it is live: the platform's own events come in again
    e.run_until(e.platform().now() + 1500).unwrap();
    assert_eq!(cvar(&mut e, c"baz"), "1", "the script's line, at its time on the platform's clock");
}
