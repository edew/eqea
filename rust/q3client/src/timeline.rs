//! quake3's time machine: the loop that runs the engine as a value, a
//! snapshot of it every few seconds of play, and what the console's `seek`,
//! `rewind`, `savestate` and `loadstate` do with them.
//!
//! The engine (`q3core::engine::Engine`) is everything the game has done:
//! the server, the client, the cvars, the renderer's tables, the sound
//! mixer, the QVMs' memory. What it is not is the machine: the window, the
//! GPU device, the sound device, the UDP socket and the terminal belong to
//! the platform and stay where they are (`q3core::global::platform_global`,
//! q3vk's and q3sdl's thread-locals). So a copy of the engine is a copy of
//! the game, and putting the engine back to a copy is:
//!
//! 1. the engine's open write handles (the log, a demo) move to the copy;
//! 2. the copy replays what the journal recorded after the snapshot (the
//!    snapshot is a recording at a [`Mark`]: its two files are read from
//!    there) until the time asked for, then goes live: the journal is cut
//!    there, and the clock, keys and sound carry on from the machine's;
//! 3. q3vk's textures are made what the copy's store of them says (the
//!    renderer's images name textures by number, and the GPU's textures are
//!    whatever the engine had last), the gamma ramp is set again, and the
//!    frame is made the size the snapshot drew at (a `vid_restart` to
//!    another mode since is undone: the window stretches the frame).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::c_int;
use std::time::Instant;

use q3core::engine::Engine;
use qcommon::host::journal::{self, Mark};
use qcommon::host::travel::Request;

/// A copy of the engine at the end of a frame
struct Snap {
    engine: Engine,
    /// the journal's time and the frame counter
    time: c_int,
    frame: c_int,
    /// where the recording was (a replay's own state is in the copy)
    mark: Option<Mark>,
    /// the size of the frame it drew at: the GPU's frame buffer is the
    /// platform's, and is made this size again when the snapshot is put back
    size: Option<(u32, u32)>,
    /// the journal up to it, for a state kept by name (a ring snapshot's is the
    /// file's first bytes, until the file is cut before it)
    prefix: Option<(Vec<u8>, Vec<u8>)>,
}

/// A seek that is replaying forward
struct Seeking {
    since: Instant,
    /// the time it left, and the frame counter it was put back to
    from: c_int,
    frame0: c_int,
}

/// The snapshots of a run, and the loop that runs it
pub struct Timeline {
    snaps: Vec<Snap>,
    named: Vec<(String, Snap)>,
    /// journal ms between snapshots; 0: none are taken
    every: c_int,
    /// how many ring snapshots are kept
    max: usize,
    seeking: Option<Seeking>,
    said_why_not: bool,
    /// `Q3_TIMELINE_LOG`: say each snapshot as it is taken (the harness reads them)
    log: bool,
    /// a request to save under a name is waiting for the frame to end
    pub restores: u32,
}

fn env_int(name: &str, default: c_int) -> c_int {
    std::env::var(name).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(default)
}

impl Timeline {
    /// `Q3_TIMELINE_MS` (default 5000) between snapshots, `Q3_TIMELINE_MAX`
    /// (default 16) kept; either 0 turns the timeline off
    pub fn new() -> Timeline {
        Timeline {
            snaps: Vec::new(),
            named: Vec::new(),
            every: env_int("Q3_TIMELINE_MS", 5000).max(0),
            max: env_int("Q3_TIMELINE_MAX", 16).max(0) as usize,
            seeking: None,
            said_why_not: false,
            log: std::env::var_os("Q3_TIMELINE_LOG").is_some(),
            restores: 0,
        }
    }

    fn on(&self) -> bool {
        self.every > 0 && self.max > 1
    }

    fn say(engine: &mut Engine, text: &str) {
        let msg = std::ffi::CString::new(format!("{text}\n")).unwrap_or_default();
        engine.run(|| q3shared::q_shared::com_printf(&msg));
    }

    /// Between two frames: what the frame that ended asked for, or a snapshot
    pub fn after_frame(&mut self, engine: &mut Engine, frame: c_int, time: c_int) {
        if let Some(r) = qcommon::host::travel::take() {
            self.serve(engine, r, frame, time);
            return;
        }
        if self.seeking.is_some() {
            // still replaying? a seek that has gone live says how long it took
            if !engine.run(journal::replaying) {
                let Some(s) = self.seeking.take() else { return };
                let ms = s.since.elapsed().as_secs_f64() * 1000.0;
                let line = format!(
                    "Time travel: live at {time} ms ({} ms back from {}), {} frames replayed in {ms:.0} ms",
                    s.from - time,
                    s.from,
                    frame - s.frame0
                );
                Self::say(engine, &line);
            }
        }
        if !self.on() {
            return;
        }
        let due = self.snaps.last().is_none_or(|s| time >= s.time + self.every);
        if due && frame > 0 {
            self.take(engine, frame, time);
        }
    }

    /// A copy of the engine as it is: None if it is not a state that can be
    /// put back (the journal is off, a remote server's peer has moved on)
    fn copy(&mut self, engine: &mut Engine, frame: c_int, time: c_int, keep_journal: bool) -> Option<Snap> {
        let (mark, replaying, remote, size, prefix) = engine.run(|| {
            let remote = q3cl::host::is_remote() || q3sv::host::has_remote_players();
            let mark = journal::mark();
            let replaying = journal::replaying();
            let prefix = if keep_journal { journal::so_far() } else { None };
            (mark, replaying, remote, q3vk::frame_size(), prefix)
        });
        if remote {
            return None;
        }
        if mark.is_none() && !replaying {
            if !self.said_why_not {
                self.said_why_not = true;
                Self::say(engine, "Timeline: no journal is running (journal_last 0): no snapshots");
            }
            return None;
        }
        if std::env::var_os("Q3_TIMELINE_COST").is_some() {
            let costs = engine.clone_costs();
            let total: usize = costs.iter().map(|c| c.1).sum();
            let top: Vec<String> = costs.iter().take(12).map(|(n, b)| format!("{n}={}K", b / 1024)).collect();
            Self::say(engine, &format!("Timeline cost: {} K in all: {}", total / 1024, top.join(" ")));
        }
        match engine.try_clone() {
            Ok(copy) => Some(Snap { engine: copy, time, frame, mark, size, prefix }),
            Err(blocked) => {
                if !self.said_why_not {
                    self.said_why_not = true;
                    Self::say(engine, &format!("Timeline: the engine cannot be copied ({blocked:?}): no snapshots"));
                }
                self.every = 0;
                None
            }
        }
    }

    fn take(&mut self, engine: &mut Engine, frame: c_int, time: c_int) {
        let Some(snap) = self.copy(engine, frame, time, false) else { return };
        if self.log {
            // straight to the tty (the console would show it in a picture of the frame)
            let line = std::ffi::CString::new(format!("Timeline: snapshot at {time} ms (frame {frame})\n")).unwrap_or_default();
            qcommon::host::platform().print(&line);
        }
        self.snaps.push(snap);
        if self.snaps.len() > self.max {
            // drop the one whose neighbours are closest: the first and the
            // last few stay, so a short rewind is cheap and a long one is possible
            let n = self.snaps.len();
            if let Some(i) = (1..n.saturating_sub(3)).min_by_key(|&i| self.snaps[i + 1].time - self.snaps[i - 1].time) {
                self.snaps.remove(i);
            }
        }
    }

    fn serve(&mut self, engine: &mut Engine, r: Request, frame: c_int, time: c_int) {
        match r {
            Request::Save(name) => {
                if let Some(snap) = self.copy(engine, frame, time, true) {
                    self.named.retain(|(n, _)| *n != name);
                    self.named.push((name.clone(), snap));
                    Self::say(engine, &format!("Kept state {name} in memory at {time} ms (frame {frame})"));
                } else {
                    Self::say(engine, &format!("savestate: {name} could not be kept in memory (the file has it)"));
                }
            }
            Request::Seek(ms) => self.seek(engine, ms, time),
            Request::Rewind(ms) => self.seek(engine, time.saturating_sub(ms), time),
            Request::Load(name) => self.load(engine, &name, time),
        }
    }

    fn refuse(engine: &mut Engine, why: &str) {
        Self::say(engine, why);
    }

    fn seek(&mut self, engine: &mut Engine, to: c_int, time: c_int) {
        if to > time {
            return Self::refuse(engine, &format!("seek: {to} ms has not happened (now is {time} ms)"));
        }
        if engine.run(|| q3cl::host::is_remote() || q3sv::host::has_remote_players()) {
            return Self::refuse(engine, "seek: connected to a server in another process, or serving a player in one: their clock does not go back: disconnect first");
        }
        // the last snapshot at or before it (whatever size it drew at: the frame is made that size again)
        let found = self.snaps.iter().rposition(|s| s.time <= to).or(if self.snaps.is_empty() { None } else { Some(0) });
        let Some(i) = found else {
            return Self::refuse(engine, "seek: no snapshot to go back to");
        };
        if self.snaps[i].time > to {
            Self::say(engine, &format!("seek: the earliest snapshot is at {} ms; going there", self.snaps[i].time));
        }
        let to = to.max(self.snaps[i].time);
        let snap = &self.snaps[i];
        let from = time;
        let (s_frame, s_time) = (snap.frame, snap.time);
        match Self::restore(engine, snap, to, false) {
            Ok(made) => {
                // later snapshots are of the time that is no more
                self.snaps.truncate(i + 1);
                self.restores += 1;
                self.seeking = Some(Seeking { since: Instant::now(), from, frame0: s_frame });
                let line = format!(
                    "Time travel: back to snapshot at {s_time} ms (frame {s_frame}), replaying to {to} ms ({made} textures made again)"
                );
                Self::say(engine, &line);
            }
            Err(e) => Self::refuse(engine, &format!("seek: {e}")),
        }
    }

    fn load(&mut self, engine: &mut Engine, name: &str, time: c_int) {
        if engine.run(|| q3cl::host::is_remote() || q3sv::host::has_remote_players()) {
            return Self::refuse(engine, "loadstate: connected to a server in another process, or serving a player in one: disconnect first");
        }
        if let Some(i) = self.named.iter().position(|(n, _)| n == name) {
            let snap = &self.named[i].1;
            let (s_frame, s_time) = (snap.frame, snap.time);
            match Self::restore(engine, snap, c_int::MAX, true) {
                Ok(made) => {
                    // snapshots of the ring are of the journal that was; the state's own
                    // journal is the file now, and the ring starts over from the state
                    self.snaps.clear();
                    self.restores += 1;
                    self.seeking = Some(Seeking { since: Instant::now(), from: time, frame0: s_frame });
                    Self::say(engine, &format!("Time travel: state {name} loaded: {s_time} ms (frame {s_frame}, {made} textures made again)"));
                }
                Err(e) => Self::refuse(engine, &format!("loadstate: {e}")),
            }
            return;
        }
        // a state file of this session: a prefix of the journal, at a time a snapshot can reach
        let file = engine.run(|| qcommon::journal::Com_SavedStatePosition(name));
        match file {
            Err(e) => Self::refuse(engine, &format!("loadstate: {e}")),
            Ok((to, events_len)) => {
                let Some(i) = self.snaps.iter().rposition(|s| s.time < to) else {
                    return Self::refuse(engine, "loadstate: no snapshot from before that state");
                };
                let snap = &self.snaps[i];
                let (s_frame, s_time) = (snap.frame, snap.time);
                match Self::restore_at(engine, snap, c_int::MAX, Some(events_len)) {
                    Ok(_) => {
                        self.snaps.truncate(i + 1);
                        self.restores += 1;
                        self.seeking = Some(Seeking { since: Instant::now(), from: time, frame0: s_frame });
                        Self::say(engine, &format!("Time travel: state {name}: back to snapshot at {s_time} ms, replaying to {to} ms"));
                    }
                    Err(e) => Self::refuse(engine, &format!("loadstate: {e}")),
                }
            }
        }
    }

    fn restore(engine: &mut Engine, snap: &Snap, to: c_int, exact: bool) -> Result<usize, String> {
        let stop = if exact { snap.mark.map(|m| m.events) } else { None };
        Self::restore_at(engine, snap, to, stop)
    }

    /// Puts `engine` back to `snap`, to replay up to the journal time `to`
    /// (or the events file's byte `stop_at`) and go live
    fn restore_at(engine: &mut Engine, snap: &Snap, to: c_int, stop_at: Option<u64>) -> Result<usize, String> {
        let mut copy = snap.engine.try_clone().map_err(|b| format!("not Clone: {b:?}"))?;
        // the journal is on disk for the copy to read
        engine.run(journal::flush);
        let (mark, size) = (snap.mark, snap.size);
        let rewrite = snap.prefix.as_ref().map(|(e, d)| (e.as_slice(), d.as_slice()));
        let ok = copy.run(|| {
            let ok = match mark {
                Some(m) => qcommon::journal::Com_ResumeJournal(m, to, stop_at, rewrite),
                None => {
                    // a copy made while replaying holds its files at their places
                    // (the files are the state's, if it kept them)
                    if let Some((e, d)) = rewrite {
                        if !qcommon::journal::Com_RewriteJournal(e, d) {
                            return (false, 0);
                        }
                    }
                    journal::set_seek(to);
                    if let Some(at) = stop_at {
                        journal::set_seek_position(at);
                    }
                    true
                }
            };
            let mut made = 0;
            if ok {
                if let Some((w, h)) = size {
                    q3vk::set_frame_size(w, h);
                }
                made = q3vk::resync();
                q3cl::host::restored();
            }
            (ok, made)
        });
        let (ok, made) = ok;
        if !ok {
            return Err("the journal's files could not be reopened".into());
        }
        // what the engine has open for writing (the log) moves to the copy
        let writers = engine.run(qcommon::files::FS_TakeWriters);
        copy.run(|| qcommon::files::FS_GiveWriters(writers));
        *engine = copy;
        Ok(made)
    }
}
