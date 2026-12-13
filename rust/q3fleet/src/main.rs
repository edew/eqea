//! q3fleet: a server and N real clients in one process, on a virtual clock
//! and a seeded lossy network (see the library). One map per run.
//!
//!     q3fleet -basepath DIR -home DIR [-game baseq3|missionpack] [-map NAME]
//!             [-clients N] [-seconds S] [-seed N] [-loss PCT] [-dup PCT]
//!             [-latency MS] [-jitter MS] [-qvm] [-qvm-game] [-qvm-client] [-one-thread]
//!             [-rewind-at S [-rewind-seed N]]
//!
//! Prints `fleet-hash MAP HASH` (everything the engines' state hashes did),
//! `fleet-engine`, `fleet-second` lines for each engine and second, and
//! `fleet-error` for any error line an engine printed; two runs with the
//! same arguments print the same hashes. Exit status 1 if an engine failed
//! or fewer clients entered the game than were started.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![forbid(unsafe_code)]

use q3fleet::{run, Config};

fn usage() -> ! {
    eprintln!("usage: q3fleet -basepath DIR -home DIR [-game G] [-map NAME] [-clients N] [-seconds S] [-seed N] [-loss PCT] [-dup PCT] [-latency MS] [-jitter MS] [-qvm] [-qvm-game] [-qvm-client] [-one-thread] [-rewind-at S] [-rewind-seed N] [-quiet]");
    std::process::exit(2)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut base, mut home, mut map) = (None, None, "q3dm1".to_owned());
    let mut cfg = Config::new(Default::default(), Default::default(), &map);
    let mut quiet = false;
    while let Some(a) = args.next() {
        let mut val = || args.next().unwrap_or_else(|| usage());
        let num = |s: String| -> i64 { s.parse().unwrap_or_else(|_| usage()) };
        match a.as_str() {
            "-basepath" => base = Some(val()),
            "-home" => home = Some(val()),
            "-game" => cfg.game = val(),
            "-map" => map = val(),
            "-clients" => cfg.clients = num(val()) as usize,
            "-seconds" => cfg.seconds = num(val()) as u32,
            "-seed" => cfg.seed = num(val()) as u64,
            "-loss" => cfg.loss_pct = num(val()) as u32,
            "-dup" => cfg.dup_pct = num(val()) as u32,
            "-latency" => cfg.latency_ms = num(val()) as i32,
            "-jitter" => cfg.jitter_ms = num(val()) as i32,
            "-qvm" => cfg.native = false,
            "-one-thread" => cfg.one_thread = true,
            "-qvm-game" => cfg.game_native = Some(false),
            "-qvm-client" => cfg.client_native = Some(false),
            "-rewind-at" => {
                cfg.one_thread = true;
                cfg.rewind_at = Some(num(val()) as u32)
            }
            "-rewind-seed" => cfg.rewind_seed = Some(num(val()) as u64),
            "-quiet" => quiet = true,
            _ => usage(),
        }
    }
    cfg.basepath = base.unwrap_or_else(|| usage()).into();
    cfg.homebase = home.unwrap_or_else(|| usage()).into();
    cfg.map = map;
    // a copy of an engine is built on the stack before it is boxed
    let cfg2 = cfg.clone();
    let result = std::thread::Builder::new().stack_size(64 << 20).spawn(move || run(&cfg2)).expect("a thread").join().expect("the run");
    match result {
        Err(e) => {
            eprintln!("fleet: FAIL {}: {e}", cfg.map);
            std::process::exit(1);
        }
        Ok(r) => {
            println!(
                "fleet {}: {} engines, {} s of play, {} of {} clients entered; packets {} sent, {} lost, {} duplicated",
                r.map,
                r.hashes.len(),
                cfg.seconds,
                r.entered,
                cfg.clients,
                r.sent,
                r.dropped,
                r.duplicated
            );
            if !quiet {
                for (i, (h, frames)) in r.hashes.iter().enumerate() {
                    println!("fleet-engine {} {i} {h:016x} {frames}", r.map);
                }
                for (s, h) in r.per_second.iter().enumerate() {
                    println!("fleet-second {} {s} {h:016x}", r.map);
                }
            }
            for (i, e) in &r.errors {
                println!("fleet-error {} {i} {e}", r.map);
            }
            if let Some(f) = r.first_pass {
                println!("fleet-first-pass {} {f:016x}", r.map);
            }
            println!("fleet-hash {} {:016x}", r.map, r.combined);
            if (r.entered as usize) < cfg.clients {
                eprintln!("fleet: FAIL {}: only {} of {} clients entered the game", r.map, r.entered, cfg.clients);
                std::process::exit(1);
            }
        }
    }
}
