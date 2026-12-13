//! A server and N real clients in one process: every engine a value
//! ([`q3core::engine::Engine`]) that a thread of its own runs a tick at a
//! time, or one thread runs in turn ([`Config::one_thread`]), on `q3sim::SimPlatform`'s
//! virtual clock, joined by a seeded lossy network in memory. The clients
//! are the quake3 client without a window, a sound device or a renderer
//! ([`null_renderer`]), running the game's cgame and ui; their input is a
//! seeded random walk fed to them as console commands and mouse events.
//!
//! A run is a function of its [`Config`]. Time moves in ticks (10 ms): all
//! engines run one tick in parallel, then the packets they sent are routed
//! (dropped, duplicated, delayed) in a fixed order, to arrive at least one
//! tick later, so no engine ever waits on another within a tick and the
//! threads' timing cannot matter. Each engine's `com_statehash` stream is
//! folded into a hash as it prints; the [`Report`] holds those, and a rerun
//! must give the same.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![forbid(unsafe_code)]

pub mod null_renderer;

use std::collections::VecDeque;
use std::ffi::{c_int, OsString};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;
use std::sync::{Arc, Mutex};

use q3core::engine::Engine;
use q3core::hash::StateHasher;
use q3core::prng::Rng;
use q3host::{Host, NativeModule};
use q3sim::SimPlatform;
use q3types::{netadr_t, sysEvent_t, NA_IP, SE_MOUSE};

/// The game modules a thread's engine runs for `vm_game 0`, `vm_cgame 0`
/// and `vm_ui 0`
static MODULES: [NativeModule; 6] = [
    q3platform::native_module!("qagame", "baseq3", q3game),
    q3platform::native_module!("qagame", "missionpack", q3game_mp),
    q3platform::native_module!("cgame", "baseq3", q3cgame),
    q3platform::native_module!("cgame", "missionpack", q3cgame_mp),
    q3platform::native_module!("ui", "baseq3", q3ui),
    q3platform::native_module!("ui", "missionpack", q3ui_mp),
];

/// Virtual milliseconds per tick, and the shortest a packet takes
pub const TICK_MS: c_int = 10;
/// The clients' and the server's clock step: each `Com_Frame` that has
/// nothing to do moves the clock this far
const STEP_MS: c_int = 5;
/// The server's address; client `i` (1-based) is 10.0.1.i, port 27960 + i
const SERVER_ADR: [u8; 4] = [10, 0, 0, 1];
const SERVER_PORT: u16 = 27960;
/// How long one tick may take in real time before the run calls it stuck
fn hang() -> Duration {
    Duration::from_secs(std::env::var("Q3FLEET_HANG").ok().and_then(|s| s.parse().ok()).unwrap_or(120))
}

#[derive(Clone, Debug)]
pub struct Config {
    /// fs_basepath: the directory with baseq3
    pub basepath: PathBuf,
    /// where each engine's fs_homepath goes (a directory of its own each)
    pub homebase: PathBuf,
    /// "baseq3" or "missionpack"
    pub game: String,
    pub map: String,
    /// real clients, each an engine
    pub clients: usize,
    /// simulated seconds after the clients connect
    pub seconds: u32,
    pub seed: u64,
    /// percent of packets lost, each way
    pub loss_pct: u32,
    /// percent of packets delivered twice
    pub dup_pct: u32,
    /// one-way delay: `latency_ms` plus up to `jitter_ms`
    pub latency_ms: c_int,
    pub jitter_ms: c_int,
    /// vm_game, vm_cgame and vm_ui 0 (the Rust modules), else the QVMs
    pub native: bool,
    /// all engines on this thread, one tick each in turn, where the
    /// default is a thread each: the engines are values, so the hashes
    /// must not tell
    pub one_thread: bool,
    /// Needs `one_thread`. At this many seconds into the play every engine
    /// is copied (with its platform and what the run has seen of it);
    /// when the run ends it goes back to the copies and plays that stretch
    /// again, to the end. The report is the second pass's, and
    /// [`Report::first_pass`] the first's: they must be one (a copy of an
    /// engine is the engine).
    pub rewind_at: Option<u32>,
    /// With `rewind_at`: the second pass's clients are flown by pilots of
    /// this seed instead (a fork fed other input: it must diverge)
    pub rewind_seed: Option<u64>,
    /// Override `native` for the server's game (`Some(false)`: the QVM)
    pub game_native: Option<bool>,
    /// Override `native` for the clients' cgame and ui
    pub client_native: Option<bool>,
}

impl Config {
    pub fn new(basepath: PathBuf, homebase: PathBuf, map: &str) -> Config {
        Config {
            basepath,
            homebase,
            game: "baseq3".into(),
            map: map.into(),
            clients: 16,
            seconds: 60,
            seed: 1,
            loss_pct: 5,
            dup_pct: 1,
            latency_ms: 40,
            jitter_ms: 30,
            native: true,
            one_thread: false,
            rewind_at: None,
            rewind_seed: None,
            game_native: None,
            client_native: None,
        }
    }
}

/// What one engine printed, as far as the run keeps it
#[derive(Default, Clone)]
struct Log {
    /// every `statehash` line so far
    hasher: StateHasher,
    frames: u64,
    /// the hash after each simulated second
    seconds: Vec<u64>,
    /// "entered the game" lines (the server's)
    entered: u32,
    /// the last lines that were not hashes
    tail: VecDeque<String>,
    /// lines that look like errors
    errors: Vec<String>,
}

impl Log {
    fn line(&mut self, line: &str) {
        if let Some(rest) = line.strip_prefix("statehash ") {
            self.hasher.bytes(line.as_bytes());
            self.hasher.u8(b'\n');
            self.frames += 1;
            // "FRAME TIME SERVER CLIENT"
            let time: i64 = rest.split(' ').nth(1).and_then(|t| t.parse().ok()).unwrap_or(0);
            while (self.seconds.len() as i64) < time / 1000 {
                self.seconds.push(self.hasher.finish());
            }
            return;
        }
        if line.is_empty() {
            return;
        }
        if line.contains("entered the game") {
            self.entered += 1;
        }
        if line.contains("ERROR") || line.contains("Error") || line.contains("crashed") {
            if self.errors.len() < 20 {
                self.errors.push(line.to_owned());
            }
        }
        if self.tail.len() == 40 {
            self.tail.pop_front();
        }
        self.tail.push_back(line.to_owned());
    }
}

/// What a run measured
#[derive(Debug)]
pub struct Report {
    pub map: String,
    /// per engine (the server first): the hash of its whole statehash
    /// stream, and the number of frames
    pub hashes: Vec<(u64, u64)>,
    /// all engines' hashes at the end of each simulated second
    pub per_second: Vec<u64>,
    /// the hash of everything above
    pub combined: u64,
    /// clients the server let into the game
    pub entered: u32,
    pub sent: u64,
    pub dropped: u64,
    pub duplicated: u64,
    /// engines' lines that look like errors, with the engine's number
    pub errors: Vec<(usize, String)>,
    /// with [`Config::rewind_at`]: the hash of the first pass over the
    /// stretch that was played twice (`combined` is the second's)
    pub first_pass: Option<u64>,
}

/// One engine and what the coordinator keeps of it
struct Node {
    sim: &'static SimPlatform,
    log: Arc<Mutex<Log>>,
    exec: Exec,
    adr: netadr_t,
}

/// Where an engine runs
enum Exec {
    /// a thread of its own, told the time to run to
    Thread {
        go: Option<Sender<c_int>>,
        done: Receiver<Result<(), String>>,
        thread: Option<std::thread::JoinHandle<()>>,
    },
    /// on the coordinator's thread, in turn: the result of the last order
    Inline { runner: Box<Runner>, result: Option<Result<(), String>> },
}

fn adr(ip: [u8; 4], port: u16) -> netadr_t {
    // the wire port is big-endian, as NET_StringToAdr makes it
    netadr_t { type_: NA_IP, ip, port: port.to_be(), ..Default::default() }
}

/// An engine and what runs it: the value, its platform, its host
struct Runner {
    engine: Engine,
    sim: &'static SimPlatform,
    host: &'static Host,
    name: String,
}

/// A panic's message
fn panic_text(p: Box<dyn std::any::Any + Send>) -> String {
    p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "panic".into())
}

impl Runner {
    fn echo(&self, what: &str) {
        if std::env::var_os("Q3FLEET_ECHO").is_some() {
            eprintln!("[{}] {what}", self.name);
        }
    }

    /// Com_Init with `args` (what follows the program name)
    fn init(&mut self, args: Vec<String>) -> Result<(), String> {
        let host = self.host;
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.engine.run(|| {
                q3host::install_for_thread(host);
                let all: Vec<OsString> =
                    std::iter::once("q3fleet".into()).chain(args.into_iter().map(OsString::from)).collect();
                qcommon::common::Com_Init(&q3platform::unix_main::merge_command_line(&all));
            })
        }))
        .map_err(panic_text)?;
        self.echo("init done");
        
        Ok(())
    }

    /// Frames until the engine's clock reaches `until`
    fn tick(&mut self, until: c_int) -> Result<(), String> {
        let sim = self.sim;
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.engine.run(|| {
                while sim.now() < until {
                    qcommon::common::Com_Frame();
                }
            })
        }))
        .map_err(panic_text)
    }
}

/// An engine copied, with its platform and its log
struct NodeSnap {
    engine: Engine,
    sim: q3sim::SimState,
    log: Log,
}

impl Node {
    /// A copy of the engine that is run in turn on this thread
    fn snapshot(&self) -> Result<NodeSnap, String> {
        let Exec::Inline { runner, .. } = &self.exec else {
            return Err("rewind_at needs one_thread".into());
        };
        let engine = runner.engine.try_clone().map_err(|b| format!("not Clone: {b:?}"))?;
        Ok(NodeSnap { engine, sim: self.sim.save(), log: self.log.lock().unwrap_or_else(|e| e.into_inner()).clone() })
    }

    /// Back to a copy (which stays)
    fn restore(&mut self, snap: &NodeSnap) -> Result<(), String> {
        let Exec::Inline { runner, .. } = &mut self.exec else {
            return Err("rewind_at needs one_thread".into());
        };
        runner.engine = snap.engine.try_clone().map_err(|b| format!("not Clone: {b:?}"))?;
        self.sim.load(&snap.sim);
        *self.log.lock().unwrap_or_else(|e| e.into_inner()) = snap.log.clone();
        Ok(())
    }

    /// An engine for the server or a client, started with `args`. On a
    /// thread of its own it initializes there; inline, here.
    fn spawn(name: &str, host_kind: Kind, args: Vec<String>, one_thread: bool) -> Node {
        let sim: &'static SimPlatform = Box::leak(Box::new(SimPlatform::new()));
        sim.configure(STEP_MS, 946_684_800);
        let log = Arc::new(Mutex::new(Log::default()));
        let sink_log = log.clone();
        let mut partial = String::new();
        let echo = std::env::var_os("Q3FLEET_ECHO").is_some();
        let tag = name.to_owned();
        let thread_name = name.to_owned();
        let runner_name = name.to_owned();
        // Q3FLEET_SERVER_LOG=FILE keeps everything the server prints (with
        // Q3FLEET_STATEHASH=2 or 3, its statedelta lines: what differs between two runs)
        let mut file = (name == "server")
            .then(|| std::env::var_os("Q3FLEET_SERVER_LOG"))
            .flatten()
            .and_then(|p| std::fs::File::create(p).ok())
            .map(std::io::BufWriter::new);
        sim.set_sink(Box::new(move |text| {
            partial.push_str(text);
            while let Some(i) = partial.find('\n') {
                let line: String = partial.drain(..=i).collect();
                if let Some(f) = file.as_mut() {
                    use std::io::Write;
                    let _ = f.write_all(line.as_bytes());
                }
                if echo && !line.starts_with("statehash ") {
                    eprint!("[{tag}] {line}");
                }
                sink_log.lock().unwrap_or_else(|e| e.into_inner()).line(line.trim_end());
            }
        }));
        let host: &'static Host = Box::leak(Box::new(match host_kind {
            Kind::Server => Host {
                engine: &qcommon::host::ENGINE,
                platform: sim,
                client: &q3server::null::NULL_CLIENT,
                server: &q3sv::host::SERVER,
                devices: &q3server::null::NULL_DEVICES,
                renderer: None,
            },
            Kind::Client => Host {
                engine: &qcommon::host::ENGINE,
                platform: sim,
                client: &q3cl::host::CLIENT,
                server: &q3sv::host::SERVER,
                devices: &q3server::null::NULL_DEVICES,
                renderer: Some(&null_renderer::RENDERER),
            },
        }));
        if one_thread {
            let mut runner = Runner { engine: Engine::new(), sim, host, name: name.to_owned() };
            let result = runner.init(args);
            return Node { sim, log, exec: Exec::Inline { runner: Box::new(runner), result: Some(result) }, adr: netadr_t::default() };
        }
        let (go, go_rx) = channel::<c_int>();
        let (done_tx, done) = channel::<Result<(), String>>();
        let thread = std::thread::Builder::new()
            .name(thread_name)
            .stack_size(64 << 20)
            .spawn(move || {
                // the engine is built here: it is not Send, and need not be
                let mut runner = Runner { engine: Engine::new(), sim, host, name: runner_name };
                runner.echo("thread up");
                let _ = done_tx.send(runner.init(args));
                while let Ok(until) = go_rx.recv() {
                    if done_tx.send(runner.tick(until)).is_err() {
                        break;
                    }
                }
                // Q3FLEET_UNCLONABLE=1: what stops `Engine::try_clone`, per engine (M5's worklist)
                if std::env::var_os("Q3FLEET_UNCLONABLE").is_some() {
                    for (ty, clonable) in runner.engine.describe() {
                        if !clonable {
                            eprintln!("fleet-unclonable {} {ty}", runner.name);
                        }
                    }
                }
            })
            .expect("an engine thread");
        Node { sim, log, exec: Exec::Thread { go: Some(go), done, thread: Some(thread) }, adr: netadr_t::default() }
    }

    /// Orders the engine to run to `until`; false if it cannot be told
    fn go(&mut self, until: c_int) -> bool {
        match &mut self.exec {
            Exec::Thread { go, .. } => go.as_ref().is_none_or(|g| g.send(until).is_ok()),
            Exec::Inline { runner, result } => {
                *result = Some(runner.tick(until));
                true
            }
        }
    }

    /// What the engine answered its last order
    fn finished(&mut self) -> Result<Result<(), String>, RecvTimeoutError> {
        match &mut self.exec {
            Exec::Thread { done, .. } => done.recv_timeout(hang()),
            Exec::Inline { result, .. } => Ok(result.take().unwrap_or(Ok(()))),
        }
    }

    /// Tells the engine's thread to end
    fn stop(&mut self) {
        if let Exec::Thread { go, .. } = &mut self.exec {
            *go = None;
        }
    }

    fn join(&mut self) {
        if let Exec::Thread { thread, .. } = &mut self.exec {
            if let Some(t) = thread.take() {
                let _ = t.join();
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Server,
    Client,
}

/// The tail of an engine's output, for a failure's message
fn tail(e: &Node) -> String {
    let l = e.log.lock().unwrap_or_else(|e| e.into_inner());
    l.tail.iter().cloned().collect::<Vec<_>>().join("\n")
}

/// A client's input: a seeded random walk, new commands every 100 ms
#[derive(Clone)]
struct Pilot {
    rng: Rng,
    forward: bool,
    attack: bool,
    jump: bool,
}

impl Pilot {
    fn new(seed: u64, n: usize) -> Pilot {
        Pilot { rng: Rng::new(seed ^ (n as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)), forward: false, attack: false, jump: false }
    }

    /// What the player does in the next 100 ms, at `ms`
    fn act(&mut self, sim: &SimPlatform, ms: c_int) {
        let r = &mut self.rng;
        let mut cmds = Vec::new();
        let mut toggle = |on: &mut bool, want: bool, name: &str| {
            if *on != want {
                *on = want;
                cmds.push(format!("{}{name}", if want { '+' } else { '-' }));
            }
        };
        toggle(&mut self.forward, r.below(10) < 8, "forward");
        toggle(&mut self.attack, r.below(10) < 4, "attack");
        toggle(&mut self.jump, r.below(10) < 1, "moveup");
        if r.below(10) == 0 {
            cmds.push(format!("weapon {}", 1 + r.below(9)));
        }
        if r.below(4) == 0 {
            cmds.push(["+moveleft", "-moveleft", "+moveright", "-moveright"][r.below(4)].to_owned());
        }
        if !cmds.is_empty() {
            sim.console_at(ms, &cmds.join(";"));
        }
        // the view: a few mouse moves across the 100 ms
        for k in 0..3 {
            let dx = r.range(-40, 40) as c_int;
            let dy = r.range(-8, 8) as c_int;
            sim.event_at(
                ms + k * 30,
                sysEvent_t { evType: SE_MOUSE, evValue: dx, evValue2: dy, ..Default::default() },
            );
        }
    }
}

/// Runs the server and the clients for `cfg.seconds` after they connect.
/// Err: an engine failed (its message and the tail of its output).
pub fn run(cfg: &Config) -> Result<Report, String> {
    q3host::install_modules(&MODULES);
    let game = &cfg.game;
    let common = |home: &str| -> Vec<String> {
        let mut a: Vec<String> = Vec::new();
        let mut set = |k: &str, v: &str| a.extend(["+set".to_owned(), k.to_owned(), v.to_owned()]);
        set("fs_basepath", &cfg.basepath.to_string_lossy());
        set("fs_homepath", home);
        if game != "baseq3" {
            set("fs_game", game);
        }
        let hash_level = std::env::var("Q3FLEET_STATEHASH").unwrap_or_else(|_| "1".into());
        set("com_statehash", if home.ends_with("server") { &hash_level } else { "1" });
        set("journal", "0");
        // seventeen engines recording 'last' would only fill the disk
        set("journal_last", "0");
        set("sv_pure", "0");
        set("developer", "0");
        let server = home.ends_with("server");
        let native = if server { cfg.game_native } else { cfg.client_native }.unwrap_or(cfg.native);
        let vm = if native { "0" } else { "2" };
        set("vm_game", vm);
        set("vm_cgame", vm);
        set("vm_ui", vm);
        a
    };
    let mut engines: Vec<Node> = Vec::new();

    // the server
    let home = cfg.homebase.join("server");
    std::fs::create_dir_all(&home).map_err(|e| format!("{}: {e}", home.display()))?;
    let mut a = common(&home.to_string_lossy());
    for (k, v) in [
        ("dedicated", "1"),
        ("sv_maxclients", &(cfg.clients + 1).to_string()),
        ("sv_fps", "20"),
        ("g_doWarmup", "0"),
        ("g_gametype", "0"),
        ("timelimit", "0"),
        ("fraglimit", "0"),
        ("bot_enable", "0"),
        ("sv_allowDownload", "0"),
        ("sv_hostname", "fleet"),
        ("sv_floodProtect", "0"),
        ("g_inactivity", "0"),
    ] {
        a.extend(["+set".to_owned(), k.to_owned(), v.to_owned()]);
    }
    a.extend(["+map".to_owned(), cfg.map.clone()]);
    let mut server = Node::spawn("server", Kind::Server, a, cfg.one_thread);
    server.adr = adr(SERVER_ADR, SERVER_PORT);
    engines.push(server);

    // the clients
    for n in 1..=cfg.clients {
        let home = cfg.homebase.join(format!("client{n}"));
        std::fs::create_dir_all(&home).map_err(|e| format!("{}: {e}", home.display()))?;
        let mut a = common(&home.to_string_lossy());
        for (k, v) in [
            ("dedicated", "0"),
            ("name", &format!("Fleet{n:02}")),
            ("s_initsound", "0"),
            ("cl_allowDownload", "0"),
            ("com_maxfps", "60"),
            ("rate", "25000"),
            ("snaps", "20"),
            ("cl_maxpackets", "40"),
            ("cl_motd", "0"),
            ("cl_nodelta", "0"),
            ("cg_drawGun", "0"),
            ("cg_marks", "0"),
            ("com_introPlayed", "1"),
            ("ui_cdkeychecked", "1"),
        ] {
            a.extend(["+set".to_owned(), k.to_owned(), v.to_owned()]);
        }
        // a command line with a command in it, which stops the intro cinematic
        a.extend(["+echo".to_owned(), format!("client{n}")]);
        let mut c = Node::spawn(&format!("client{n}"), Kind::Client, a, cfg.one_thread);
        c.adr = adr([10, 0, 1, n as u8], SERVER_PORT + n as u16);
        engines.push(c);
    }

    // Com_Init on each (the server loads its map there)
    let mut fail = None;
    for (i, e) in engines.iter_mut().enumerate() {
        match e.finished() {
            Ok(Ok(())) => {}
            Ok(Err(m)) => fail = fail.or(Some(format!("engine {i} failed in Com_Init: {m}\n{}", tail(e)))),
            Err(_) => fail = fail.or(Some(format!("engine {i} died in Com_Init\n{}", tail(e)))),
        }
    }
    if let Some(f) = fail {
        return Err(f);
    }

    // the clients connect, a little apart; then they play
    let join_ms: c_int = 1000;
    for (i, e) in engines.iter().enumerate().skip(1) {
        e.sim.console_at(join_ms + 100 * i as c_int, &format!("connect {}.{}.{}.{}:{}", SERVER_ADR[0], SERVER_ADR[1], SERVER_ADR[2], SERVER_ADR[3], SERVER_PORT));
    }
    let play_from = join_ms + 100 * (cfg.clients as c_int + 1) + 15_000;
    let end = play_from + cfg.seconds as c_int * 1000;
    let mut pilots: Vec<Pilot> = (1..=cfg.clients).map(|n| Pilot::new(cfg.seed, n)).collect();

    let mut net = Rng::new(cfg.seed ^ 0x5eed_5eed);
    let (mut sent, mut dropped, mut duplicated) = (0u64, 0u64, 0u64);
    let mut now: c_int = 0;
    let mut result = Ok(());
    if cfg.rewind_at.is_some() && !cfg.one_thread {
        return Err("rewind_at needs one_thread".into());
    }
    let rewind_ms = cfg.rewind_at.map(|s| play_from + s as c_int * 1000);
    // the run's own state at the copy: (engines, pilots, network, counters, now)
    let mut saved: Option<(Vec<NodeSnap>, Vec<Pilot>, Rng, (u64, u64, u64), c_int)> = None;
    let mut first_pass = None;
    'run: loop {
        if now >= end {
            // a rewind: go back to the copies, once
            match saved.take() {
                Some((snaps, p, n, counters, at)) if first_pass.is_none() => {
                    first_pass = Some(report_of(cfg, &engines, (sent, dropped, duplicated)).combined);
                    for (e, snap) in engines.iter_mut().zip(&snaps) {
                        if let Err(m) = e.restore(snap) {
                            result = Err(m);
                            break 'run;
                        }
                    }
                    (pilots, net, (sent, dropped, duplicated), now) = (p, n, counters, at);
                    if let Some(seed) = cfg.rewind_seed {
                        pilots = (1..=cfg.clients).map(|n| Pilot::new(seed, n)).collect();
                    }
                }
                _ => break,
            }
        }
        if Some(now) == rewind_ms && saved.is_none() && first_pass.is_none() {
            let mut snaps = Vec::new();
            for e in &engines {
                match e.snapshot() {
                    Ok(s) => snaps.push(s),
                    Err(m) => {
                        result = Err(m);
                        break 'run;
                    }
                }
            }
            saved = Some((snaps, pilots.clone(), net.clone(), (sent, dropped, duplicated), now));
        }
        // the clients' input for the next 100 ms
        if now >= play_from && now % 100 == 0 {
            for (p, e) in pilots.iter_mut().zip(engines.iter().skip(1)) {
                p.act(e.sim, now);
            }
        }
        let until = now + TICK_MS;
        for e in engines.iter_mut() {
            if !e.go(until) {
                result = Err("an engine thread is gone".to_owned());
                break 'run;
            }
        }
        for (i, e) in engines.iter_mut().enumerate() {
            match e.finished() {
                Ok(Ok(())) => {}
                Err(RecvTimeoutError::Timeout) => {
                    result = Err(format!("engine {i} is stuck: its clock is {} ms, the tick ends at {until}\n{}", e.sim.now(), tail(e)));
                    break 'run;
                }
                Ok(Err(m)) => {
                    result = Err(format!("engine {i} failed at {now} ms: {m}\n{}", tail(e)));
                    break 'run;
                }
                Err(RecvTimeoutError::Disconnected) => {
                    result = Err(format!("engine {i} died at {now} ms\n{}", tail(e)));
                    break 'run;
                }
            }
        }
        // the network: what was sent this tick, in engine order
        let mut routed: Vec<(usize, c_int, netadr_t, Vec<u8>)> = Vec::new();
        for (i, e) in engines.iter().enumerate() {
            for (to, data) in e.sim.take_sent() {
                sent += 1;
                let Some(dst) = engines.iter().position(|d| d.adr.ip == to.ip && d.adr.port == to.port) else {
                    continue;
                };
                if net.below(100) < cfg.loss_pct as usize {
                    dropped += 1;
                    continue;
                }
                let copies = if net.below(100) < cfg.dup_pct as usize { 2 } else { 1 };
                duplicated += copies - 1;
                for _ in 0..copies {
                    let at = until + cfg.latency_ms.max(TICK_MS) + net.below(cfg.jitter_ms.max(0) as usize + 1) as c_int;
                    routed.push((dst, at, engines[i].adr, data.clone()));
                }
            }
        }
        for (dst, at, from, data) in routed {
            engines[dst].sim.packet_at(at, from, &data);
        }
        now = until;
    }

    // stop the threads
    for e in engines.iter_mut() {
        e.stop();
    }
    let ok = result.is_ok();
    for e in engines.iter_mut() {
        if ok {
            e.join();
        }
    }
    result?;

    let mut report = report_of(cfg, &engines, (sent, dropped, duplicated));
    report.first_pass = first_pass;
    Ok(report)
}

/// The report of the run so far
fn report_of(cfg: &Config, engines: &[Node], (sent, dropped, duplicated): (u64, u64, u64)) -> Report {
    let mut report = Report {
        map: cfg.map.clone(),
        hashes: Vec::new(),
        per_second: Vec::new(),
        combined: 0,
        entered: engines[0].log.lock().unwrap_or_else(|e| e.into_inner()).entered,
        sent,
        dropped,
        duplicated,
        errors: Vec::new(),
        first_pass: None,
    };
    let mut all = StateHasher::new();
    let seconds = engines.iter().map(|e| e.log.lock().unwrap_or_else(|e| e.into_inner()).seconds.len()).min().unwrap_or(0);
    for s in 0..seconds {
        let mut h = StateHasher::new();
        for e in engines {
            h.u64(e.log.lock().unwrap_or_else(|e| e.into_inner()).seconds[s]);
        }
        report.per_second.push(h.finish());
    }
    for (i, e) in engines.iter().enumerate() {
        let l = e.log.lock().unwrap_or_else(|e| e.into_inner());
        report.hashes.push((l.hasher.finish(), l.frames));
        all.u64(l.hasher.finish());
        all.u64(l.frames);
        for m in &l.errors {
            report.errors.push((i, m.clone()));
        }
    }
    for h in &report.per_second {
        all.u64(*h);
    }
    report.combined = all.finish();
    report
}
