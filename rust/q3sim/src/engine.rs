//! [`SimEngine`]: the dedicated server as a value you can copy. An
//! [`Engine`](q3core::engine::Engine) on a [`SimPlatform`] of its own (the
//! platform is part of what a copy holds: the clock, the events still to
//! come), run a frame at a time, with each frame's [`Outputs`] kept. It is
//! what the clone tests, `q3sim`'s seek and bisect, and a [`Timeline`]'s
//! snapshots are made of.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_int, OsString};
use std::sync::{Arc, Mutex};

use q3core::engine::Engine;
use q3host::{Host, NativeModule};
use qcommon::common::{Com_Frame, Com_Outputs, Outputs};

use crate::{SimPlatform, SimState};

/// The game modules `vm_game 0` runs
pub static MODULES: [NativeModule; 2] = [
    q3platform::native_module!("qagame", "baseq3", q3game),
    q3platform::native_module!("qagame", "missionpack", q3game_mp),
];

/// A panic's message
fn panic_text(p: Box<dyn std::any::Any + Send>) -> String {
    p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "panic".into())
}

/// A copy of a [`SimEngine`] at one frame
pub struct Snapshot {
    engine: Engine,
    sim: SimState,
    /// how many frames' outputs the run had kept
    frames: usize,
}

impl Snapshot {
    /// How many frames had been run
    pub fn frames(&self) -> usize {
        self.frames
    }
}

/// A server engine on its own virtual platform
pub struct SimEngine {
    engine: Engine,
    sim: &'static SimPlatform,
    host: &'static Host,
    /// what the engine printed (its last lines), for a failure's message
    tail: Arc<Mutex<Vec<String>>>,
    /// every frame's outputs since Com_Init (`com_statehash` must be on)
    history: Vec<Outputs>,
}

impl SimEngine {
    /// Com_Init with `args` (what follows the program name: `+set ...`,
    /// `+map ...`), on a platform whose clock steps `step` ms a frame
    pub fn new(step: c_int, args: &[String]) -> Result<SimEngine, String> {
        let mut e = SimEngine::bare(step);
        let host = e.host;
        let args: Vec<OsString> = std::iter::once("q3sim".into()).chain(args.iter().map(OsString::from)).collect();
        let cmdline = q3platform::unix_main::merge_command_line(&args);
        e.guarded(|| {
            q3host::install_for_thread(host);
            qcommon::common::Com_Init(&cmdline);
        })?;
        Ok(e)
    }

    fn guarded<R>(&mut self, f: impl FnOnce() -> R) -> Result<R, String> {
        let engine = &mut self.engine;
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| engine.run(f)))
            .map_err(|p| format!("{}\n{}", panic_text(p), self.tail.lock().unwrap_or_else(|e| e.into_inner()).join("\n")))
    }

    /// The platform: schedule console lines and packets on it
    pub fn platform(&self) -> &'static SimPlatform {
        self.sim
    }

    /// The engine itself (runs of it are [`SimEngine::frame`]'s)
    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// Runs `f` as the engine, for a look at its state
    pub fn with<R>(&mut self, f: impl FnOnce() -> R) -> Result<R, String> {
        self.guarded(f)
    }

    /// One Com_Frame. Its outputs are kept (they are zero unless
    /// `com_statehash` is on).
    pub fn frame(&mut self) -> Result<Outputs, String> {
        let out = self.guarded(|| {
            Com_Frame();
            Com_Outputs()
        })?;
        self.history.push(out);
        Ok(out)
    }

    /// Frames until the virtual clock reaches `ms`
    pub fn run_until(&mut self, ms: c_int) -> Result<(), String> {
        while self.sim.now() < ms {
            self.frame()?;
        }
        Ok(())
    }

    /// `n` frames
    pub fn run_frames(&mut self, n: usize) -> Result<(), String> {
        for _ in 0..n {
            self.frame()?;
        }
        Ok(())
    }

    /// Every frame's outputs since Com_Init
    pub fn history(&self) -> &[Outputs] {
        &self.history
    }

    /// The last lines the engine printed that were not state hashes
    pub fn tail(&self) -> Vec<String> {
        self.tail.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// A copy of the engine and its platform as they are. `Err` names the
    /// states that are not `Clone`.
    pub fn snapshot(&self) -> Result<Snapshot, Vec<&'static str>> {
        Ok(Snapshot { engine: self.engine.try_clone()?, sim: self.sim.save(), frames: self.history.len() })
    }

    /// Puts the engine and its platform back to a snapshot (which stays
    /// as it is: it can be restored again)
    pub fn restore(&mut self, snap: &Snapshot) -> Result<(), String> {
        self.engine = snap.engine.try_clone().map_err(|b| format!("not Clone: {b:?}"))?;
        self.sim.load(&snap.sim);
        self.history.truncate(snap.frames);
        let host = self.host;
        // the copy's host is the one it was made under: this run's
        self.guarded(|| q3host::install_for_thread(host))
    }

    /// An engine of its own that continues from where this one is, on a
    /// platform of its own
    pub fn fork(&self) -> Result<SimEngine, String> {
        let snap = self.snapshot().map_err(|b| format!("not Clone: {b:?}"))?;
        let mut other = SimEngine::bare(1);
        other.history = self.history.clone();
        other.engine = snap.engine;
        other.sim.load(&snap.sim);
        let host = other.host;
        other.guarded(|| q3host::install_for_thread(host))?;
        Ok(other)
    }

    /// A platform and a host and an empty engine, not initialized. The
    /// platform and host are leaked: they live as long as the process.
    fn bare(step: c_int) -> SimEngine {
        q3host::install_modules(&MODULES);
        let sim: &'static SimPlatform = Box::leak(Box::new(SimPlatform::new()));
        sim.configure(step, 946_684_800);
        let tail = Arc::new(Mutex::new(Vec::<String>::new()));
        let host: &'static Host = Box::leak(Box::new(Host {
            engine: &qcommon::host::ENGINE,
            platform: sim,
            client: &q3server::null::NULL_CLIENT,
            server: &q3sv::host::SERVER,
            devices: &q3server::null::NULL_DEVICES,
            renderer: None,
        }));
        let t = tail.clone();
        let mut partial = String::new();
        sim.set_sink(Box::new(move |text| {
            partial.push_str(text);
            while let Some(i) = partial.find('\n') {
                let line: String = partial.drain(..=i).collect();
                if line.starts_with("statehash ") || line.starts_with("statedelta ") {
                    continue;
                }
                let mut t = t.lock().unwrap_or_else(|e| e.into_inner());
                if t.len() == 40 {
                    t.remove(0);
                }
                t.push(line.trim_end().to_owned());
            }
        }));
        SimEngine { engine: Engine::new(), sim, host, tail, history: Vec::new() }
    }
}

/// A run with a snapshot every `every` frames: [`Timeline::seek`] goes to
/// any frame by restoring the nearest snapshot before it and running
/// forward, and [`Timeline::rewind`] goes back some frames. The run is a
/// function of its platform's script (or of a journal), so a frame reached
/// by seeking is the frame the first run had.
pub struct Timeline {
    run: SimEngine,
    every: usize,
    snaps: Vec<Snapshot>,
}

impl Timeline {
    /// A timeline over `run` (at its first frame), with a snapshot every `every` frames
    pub fn new(run: SimEngine, every: usize) -> Result<Timeline, String> {
        let first = run.snapshot().map_err(|b| format!("not Clone: {b:?}"))?;
        Ok(Timeline { run, every: every.max(1), snaps: vec![first] })
    }

    /// The run, at the frame the timeline is at
    pub fn run(&self) -> &SimEngine {
        &self.run
    }

    pub fn run_mut(&mut self) -> &mut SimEngine {
        &mut self.run
    }

    /// The frames run so far: the frame the timeline is at
    pub fn frame(&self) -> usize {
        self.run.history.len()
    }

    /// How many snapshots it holds
    pub fn snapshots(&self) -> usize {
        self.snaps.len()
    }

    /// Runs forward to frame `n` (does nothing if the timeline is past it),
    /// taking a snapshot at every `every`th frame
    pub fn advance_to(&mut self, n: usize) -> Result<(), String> {
        while self.frame() < n {
            self.run.frame()?;
            let f = self.frame();
            if f % self.every == 0 && self.snaps.last().is_none_or(|s| s.frames < f) {
                self.snaps.push(self.run.snapshot().map_err(|b| format!("not Clone: {b:?}"))?);
            }
        }
        Ok(())
    }

    /// Goes to frame `n`, forward or back
    pub fn seek(&mut self, n: usize) -> Result<(), String> {
        if n < self.frame() {
            // the nearest snapshot at or before n: later ones are dropped
            // (the way forward from them is the way already run, and is
            // taken again as it is run)
            let at = self.snaps.iter().rposition(|s| s.frames <= n).unwrap_or(0);
            self.snaps.truncate(at + 1);
            let snap = &self.snaps[at];
            self.run.restore(snap)?;
        }
        self.advance_to(n)
    }

    /// Goes back `n` frames (to the first frame at most)
    pub fn rewind(&mut self, n: usize) -> Result<(), String> {
        self.seek(self.frame().saturating_sub(n))
    }
}

/// A field of the state two runs hold differently
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// "server" or "client"
    pub side: &'static str,
    /// `ent[2].s.pos.trBase[0]`
    pub path: String,
    /// its value in the first run and in the second (`<absent>` if a run has none)
    pub a: String,
    pub b: String,
}

/// Where two runs first part: the frame, and what differs in it
#[derive(Debug, Clone)]
pub struct Divergence {
    pub frame: usize,
    pub a: Outputs,
    pub b: Outputs,
    /// the first field (in path order) of the state after that frame that
    /// the two hold differently; `None` if the hashes cover something the
    /// state's dump does not
    pub field: Option<Field>,
}

/// The first frame two timelines differ in, and the first field: both are
/// run to `frames` frames, the first frame whose outputs (its time and the
/// server's and client's state hashes) differ is found, and both are
/// sought to just after it to read their states. `None` if every frame is
/// the same. Seeking is what makes this cheap: the states are read with
/// the engines where they were, not by running the whole of both again.
pub fn bisect(a: &mut Timeline, b: &mut Timeline, frames: usize) -> Result<Option<Divergence>, String> {
    a.advance_to(frames)?;
    b.advance_to(frames)?;
    let (ha, hb) = (a.run().history(), b.run().history());
    let first = ha.iter().zip(hb).position(|(x, y)| x != y);
    let Some(f) = first else {
        return Ok(None);
    };
    let (oa, ob) = (ha[f], hb[f]);
    a.seek(f + 1)?;
    b.seek(f + 1)?;
    let dump = |t: &mut Timeline| t.run_mut().with(|| (q3host::server().state_dump(), q3host::client().state_dump()));
    let (da, db) = (dump(a)?, dump(b)?);
    let side = if oa.server_hash != ob.server_hash { "server" } else { "client" };
    let (xa, xb) = if side == "server" { (da.0, db.0) } else { (da.1, db.1) };
    let ma: std::collections::BTreeMap<_, _> = xa.into_iter().collect();
    let mb: std::collections::BTreeMap<_, _> = xb.into_iter().collect();
    let keys: std::collections::BTreeSet<_> = ma.keys().chain(mb.keys()).cloned().collect();
    let field = keys.into_iter().find(|k| ma.get(k) != mb.get(k)).map(|path| Field {
        side,
        a: ma.get(&path).cloned().unwrap_or_else(|| "<absent>".into()),
        b: mb.get(&path).cloned().unwrap_or_else(|| "<absent>".into()),
        path,
    });
    Ok(Some(Divergence { frame: f, a: oa, b: ob, field }))
}
