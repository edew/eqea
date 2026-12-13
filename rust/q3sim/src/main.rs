//! q3sim: the dedicated server on [`q3sim::SimPlatform`]: a virtual clock,
//! no sockets, no sleeping. Its console input is a script, so a run is a
//! function of its arguments.
//!
//!     q3sim [-step MS] [-script FILE] [-until FRAME] [-echo] ENGINE ARGS...
//!     q3sim [-step MS] [-script FILE] -bisect FRAMES ARGS_A... -- ARGS_B...
//!
//! FILE has one line per console command, `MS command...`, delivered when
//! the virtual clock reaches MS (blank lines and `#` comments are skipped).
//! ENGINE ARGS are q3ded's (`+set fs_basepath ...`, `+map q3dm1`).
//! With `+set journal 1` the run is recorded; `+set journal 2` replays it
//! (then no script is needed). `+replay NAME +seek end|MS` replays the
//! journal NAME and goes live where it says, on the script's clock.
//! `-until FRAME` stops after that frame (`harness/bisect.sh` uses it).
//!
//! `-bisect FRAMES` runs two engines in this process, one with the
//! arguments before `--` and one with those after, each over the same
//! script, for FRAMES frames (`com_statehash 1` is set), and prints the
//! first frame whose state hashes differ and the first field that does
//! (a `quit` line of the script is skipped; what `q3sim::engine::bisect` finds, by seeking: the engines are
//! copied every 500 frames). Exit status 1 if they differ. Two journals
//! under one build are two `+set fs_homepath`s with `+replay NAME`; two
//! builds are `harness/bisect.sh`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![forbid(unsafe_code)]

use q3host::{Host, NativeModule};
use q3sim::SimPlatform;

static MODULES: [NativeModule; 2] = [
    q3platform::native_module!("qagame", "baseq3", q3game),
    q3platform::native_module!("qagame", "missionpack", q3game_mp),
];

static SIM: SimPlatform = SimPlatform::new();

static HOST: Host = Host {
    engine: &qcommon::host::ENGINE,
    platform: &SIM,
    client: &q3server::null::NULL_CLIENT,
    server: &q3sv::host::SERVER,
    devices: &q3server::null::NULL_DEVICES,
    renderer: None,
};

fn usage() -> ! {
    eprintln!("usage: q3sim [-step MS] [-script FILE] [-until FRAME] [-echo] ENGINE ARGS...\n       q3sim [-step MS] [-script FILE] -bisect FRAMES ARGS_A... -- ARGS_B...");
    std::process::exit(2)
}

fn main() {
    let mut args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let (mut step, mut script, mut echo, mut until, mut bisect) = (1, None, false, None::<i32>, None::<usize>);
    while let Some(a) = args.first().and_then(|a| a.to_str()).map(str::to_owned) {
        match a.as_str() {
            "-step" if args.len() > 1 => {
                step = args[1].to_str().and_then(|s| s.parse().ok()).unwrap_or_else(|| usage());
                args.drain(..2);
            }
            "-script" if args.len() > 1 => {
                script = Some(args[1].clone());
                args.drain(..2);
            }
            "-until" if args.len() > 1 => {
                until = Some(args[1].to_str().and_then(|s| s.parse().ok()).unwrap_or_else(|| usage()));
                args.drain(..2);
            }
            "-bisect" if args.len() > 1 => {
                bisect = Some(args[1].to_str().and_then(|s| s.parse().ok()).unwrap_or_else(|| usage()));
                args.drain(..2);
            }
            "-echo" => {
                echo = true;
                args.remove(0);
            }
            _ => break,
        }
    }
    if let Some(frames) = bisect {
        std::process::exit(bisect_main(step, script, frames, args));
    }
    let sim = &SIM;
    sim.configure(step, 946_684_800); // 2000-01-01 00:00:00 UTC
    sim.echo(echo);
    if let Some(f) = script {
        let text = std::fs::read_to_string(&f).unwrap_or_else(|e| {
            eprintln!("q3sim: {}: {e}", f.to_string_lossy());
            std::process::exit(2)
        });
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let (ms, cmd) = line.split_once(char::is_whitespace).unwrap_or_else(|| usage());
            sim.console_at(ms.parse().unwrap_or_else(|_| usage()), cmd.trim());
        }
    }
    q3host::install(&HOST);
    q3host::install_modules(&MODULES);
    // as q3platform's sys_main: Com_Init, then frames until a quit
    let all: Vec<std::ffi::OsString> = std::iter::once("q3sim".into()).chain(args).collect();
    let cmdline = q3platform::unix_main::merge_command_line(&all);
    q3core::engine::Engine::new().run(|| {
        qcommon::common::Com_Init(&cmdline);
        loop {
            qcommon::common::Com_Frame();
            // `until` is the last frame to run (frames count from 0)
            if until.is_some_and(|n| qcommon::common::Com_FrameNumber() > n) {
                std::process::exit(0);
            }
        }
    })
}

/// `-bisect`: two engines on one script, and the first frame and field they differ in
fn bisect_main(step: i32, script: Option<std::ffi::OsString>, frames: usize, args: Vec<std::ffi::OsString>) -> i32 {
    use q3sim::engine::{bisect, SimEngine, Timeline};
    let text = script.map(|f| {
        std::fs::read_to_string(&f).unwrap_or_else(|e| {
            eprintln!("q3sim: {}: {e}", f.to_string_lossy());
            std::process::exit(2)
        })
    });
    let args: Vec<String> = args.into_iter().map(|a| a.to_string_lossy().into_owned()).collect();
    let Some(split) = args.iter().position(|a| a == "--") else { usage() };
    let make = |a: &[String]| -> Timeline {
        let mut a = a.to_vec();
        a.extend(["+set".into(), "com_statehash".into(), "1".into()]);
        let e = SimEngine::new(step, &a).unwrap_or_else(|e| {
            eprintln!("q3sim: {e}");
            std::process::exit(2)
        });
        for line in text.iter().flat_map(|t| t.lines()).map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let (ms, cmd) = line.split_once(char::is_whitespace).unwrap_or_else(|| usage());
            // a quit would end the process, with both engines in it
            if cmd.trim() != "quit" {
                e.platform().console_at(ms.parse().unwrap_or_else(|_| usage()), cmd.trim());
            }
        }
        Timeline::new(e, 500).unwrap_or_else(|e| {
            eprintln!("q3sim: {e}");
            std::process::exit(2)
        })
    };
    let (mut a, mut b) = (make(&args[..split]), make(&args[split + 1..]));
    match bisect(&mut a, &mut b, frames) {
        Err(e) => {
            eprintln!("q3sim: {e}");
            2
        }
        Ok(None) => {
            println!("bisect: the runs are identical for {frames} frames");
            0
        }
        Ok(Some(d)) => {
            println!("bisect: first difference at frame {} ({} ms)", d.frame, d.a.time);
            println!("bisect: server hash {:016x} {:016x}", d.a.server_hash, d.b.server_hash);
            println!("bisect: client hash {:016x} {:016x}", d.a.client_hash, d.b.client_hash);
            match d.field {
                Some(f) => println!("bisect: {} {}: {} | {}", f.side, f.path, f.a, f.b),
                None => println!("bisect: no field named: the hash covers state the dump does not"),
            }
            1
        }
    }
}
