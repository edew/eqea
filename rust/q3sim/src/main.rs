//! q3sim: the dedicated server on [`q3sim::SimPlatform`]: a virtual clock,
//! no sockets, no sleeping. Its console input is a script, so a run is a
//! function of its arguments.
//!
//!     q3sim [-step MS] [-script FILE] [-echo] ENGINE ARGS...
//!
//! FILE has one line per console command, `MS command...`, delivered when
//! the virtual clock reaches MS (blank lines and `#` comments are skipped).
//! ENGINE ARGS are q3ded's (`+set fs_basepath ...`, `+map q3dm1`).
//! With `+set journal 1` the run is recorded; `+set journal 2` replays it
//! (then no script is needed).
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
    eprintln!("usage: q3sim [-step MS] [-script FILE] [-echo] ENGINE ARGS...");
    std::process::exit(2)
}

fn main() {
    let mut args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let (mut step, mut script, mut echo) = (1, None, false);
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
            "-echo" => {
                echo = true;
                args.remove(0);
            }
            _ => break,
        }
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
        }
    })
}
