//! q3wire: reads a client demo (`.dm_68`, the server messages a client
//! recorded) and compares two of them, snapshot by snapshot and field by
//! field. The wire oracle (harness/wire.sh) records one demo from the real
//! 1.32 q3ded and one from ours, running the same map and bots, with a
//! client that sits as a spectator, and q3wire names what the servers sent
//! differently: configstrings, entity baselines, and for every server time
//! both demos hold, each entity and the player state.
//!
//!     q3wire dump DEMO               every field of the gamestate and snapshots
//!     q3wire diff REF DEMO [-v]      compare (exit 1 if anything differs)
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::ffi::c_int;

use q3core::dump::flatten;
use q3types::*;
use qcommon::msg::*;

const MAX_MSGLEN: c_int = 16384;

#[derive(Clone, Default)]
struct Snap {
    server_time: i32,
    message_num: i32,
    ps: playerState_t,
    ents: BTreeMap<i32, entityState_t>,
}

#[derive(Default)]
struct Demo {
    configstrings: BTreeMap<i32, String>,
    baselines: BTreeMap<i32, entityState_t>,
    client_num: i32,
    commands: Vec<(i32, String)>,
    snaps: Vec<Snap>,
}

fn e<T>(r: Result<T, impl std::fmt::Debug>, what: &str) -> Result<T, String> {
    r.map_err(|x| format!("{what}: {x:?}"))
}

fn parse(path: &str) -> Result<Demo, String> {
    let bytes = std::fs::read(path).map_err(|x| format!("{path}: {x}"))?;
    let mut d = Demo::default();
    let mut by_num: BTreeMap<i32, Snap> = BTreeMap::new();
    let mut at = 0;
    let rd = |at: &mut usize| -> Option<i32> {
        let v = i32::from_le_bytes(bytes.get(*at..*at + 4)?.try_into().ok()?);
        *at += 4;
        Some(v)
    };
    while let (Some(seq), Some(len)) = (rd(&mut at), rd(&mut at)) {
        if len < 0 || at + len as usize > bytes.len() {
            break;
        }
        let mut m = msg_t::from_bytes(&bytes[at..at + len as usize], MAX_MSGLEN);
        at += len as usize;
        MSG_Bitstream(&mut m);
        let _reliable_ack = e(MSG_ReadLong(&mut m), "reliableAcknowledge")?;
        loop {
            if m.readcount > m.cursize {
                return Err("read past the end of a message".into());
            }
            let cmd = e(MSG_ReadByte(&mut m), "svc")? as u32;
            match cmd {
                svc_EOF => break,
                svc_nop => {}
                svc_serverCommand => {
                    let n = e(MSG_ReadLong(&mut m), "command number")?;
                    let s = e(MSG_ReadString(&mut m), "command")?;
                    d.commands.push((n, s.to_string_lossy().into_owned()));
                }
                svc_gamestate => {
                    let _seq = e(MSG_ReadLong(&mut m), "serverCommandSequence")?;
                    loop {
                        match e(MSG_ReadByte(&mut m), "gamestate op")? as u32 {
                            svc_EOF => break,
                            svc_configstring => {
                                let i = e(MSG_ReadShort(&mut m), "configstring number")?;
                                let s = e(MSG_ReadBigString(&mut m), "configstring")?;
                                d.configstrings.insert(i, s.to_string_lossy().into_owned());
                            }
                            svc_baseline => {
                                let n = e(MSG_ReadBits(&mut m, GENTITYNUM_BITS), "baseline number")?;
                                let mut es = entityState_t::default();
                                e(MSG_ReadDeltaEntity(&mut m, &entityState_t::default(), &mut es, n), "baseline")?;
                                d.baselines.insert(n, es);
                            }
                            x => return Err(format!("bad gamestate op {x}")),
                        }
                    }
                    d.client_num = e(MSG_ReadLong(&mut m), "clientNum")?;
                    let _feed = e(MSG_ReadLong(&mut m), "checksumFeed")?;
                    by_num.clear();
                }
                svc_snapshot => {
                    let mut s = Snap { server_time: e(MSG_ReadLong(&mut m), "serverTime")?, message_num: seq, ..Default::default() };
                    let delta = e(MSG_ReadByte(&mut m), "deltaNum")?;
                    let _flags = e(MSG_ReadByte(&mut m), "snapFlags")?;
                    let old = if delta == 0 { None } else { by_num.get(&(seq - delta)).cloned() };
                    if delta != 0 && old.is_none() {
                        // a delta from a snapshot the demo does not hold: the
                        // client skips it too (it was before the recording)
                    }
                    let alen = e(MSG_ReadByte(&mut m), "areamask length")?;
                    let mut area = vec![0u8; alen.clamp(0, 32) as usize];
                    e(MSG_ReadData(&mut m, &mut area), "areamask")?;
                    e(MSG_ReadDeltaPlayerstate(&mut m, old.as_ref().map(|o| &o.ps), &mut s.ps), "playerstate")?;
                    // the packet entities, as CL_ParsePacketEntities
                    let olds: Vec<(i32, entityState_t)> = old.as_ref().map_or(Vec::new(), |o| o.ents.iter().map(|(k, v)| (*k, *v)).collect());
                    let mut oi = 0;
                    let onum = |oi: usize| olds.get(oi).map_or(99999, |o| o.0);
                    loop {
                        let newnum = e(MSG_ReadBits(&mut m, GENTITYNUM_BITS), "entity number")?;
                        if newnum == MAX_GENTITIES - 1 {
                            break;
                        }
                        while onum(oi) < newnum {
                            s.ents.insert(olds[oi].0, olds[oi].1);
                            oi += 1;
                        }
                        let mut es = entityState_t::default();
                        if onum(oi) == newnum {
                            e(MSG_ReadDeltaEntity(&mut m, &olds[oi].1, &mut es, newnum), "entity")?;
                            oi += 1;
                        } else {
                            let base = d.baselines.get(&newnum).copied().unwrap_or_default();
                            e(MSG_ReadDeltaEntity(&mut m, &base, &mut es, newnum), "entity")?;
                        }
                        if es.number != MAX_GENTITIES - 1 {
                            s.ents.insert(newnum, es);
                        }
                    }
                    while oi < olds.len() {
                        s.ents.insert(olds[oi].0, olds[oi].1);
                        oi += 1;
                    }
                    if delta == 0 || old.is_some() {
                        by_num.insert(seq, s.clone());
                        d.snaps.push(s);
                    }
                }
                svc_download => return Err("a download in the demo".into()),
                x => return Err(format!("illegible server message ({x})")),
            }
        }
    }
    Ok(d)
}

fn fields(prefix: &str, v: &dyn std::fmt::Debug) -> BTreeMap<String, String> {
    let mut out = Vec::new();
    flatten(prefix, v, &mut out);
    out.into_iter().collect()
}

/// `ent[12].pos.trBase[0]` as `ent.pos.trBase`: what kind of field it is
fn class(path: &str) -> String {
    let mut out = String::new();
    let mut skip = false;
    for c in path.chars() {
        match c {
            '[' => skip = true,
            ']' => skip = false,
            _ if !skip => out.push(c),
            _ => {}
        }
    }
    out
}

fn dump(d: &Demo) {
    for (i, s) in &d.configstrings {
        println!("configstring[{i}] = {s:?}");
    }
    for (n, es) in &d.baselines {
        for (k, v) in fields(&format!("baseline[{n}]"), es) {
            println!("{k} = {v}");
        }
    }
    println!("clientNum = {}", d.client_num);
    for s in &d.snaps {
        let t = s.server_time;
        for (k, v) in fields("ps", &s.ps) {
            println!("{t} {k} = {v}");
        }
        for (n, es) in &s.ents {
            for (k, v) in fields(&format!("ent[{n}]"), es) {
                println!("{t} {k} = {v}");
            }
        }
    }
}

struct Report {
    first: Option<String>,
    classes: BTreeMap<String, (usize, String)>,
    verbose: bool,
}

impl Report {
    fn differ(&mut self, at: &str, path: &str, a: &str, b: &str) {
        let line = format!("{at} {path}: ref {a}, ours {b}");
        if self.first.is_none() {
            self.first = Some(line.clone());
        }
        if self.verbose {
            println!("  {line}");
        }
        let c = self.classes.entry(class(path)).or_insert((0, line));
        c.0 += 1;
    }

    fn compare(&mut self, at: &str, prefix: &str, a: &dyn std::fmt::Debug, b: &dyn std::fmt::Debug) {
        let (fa, fb) = (fields(prefix, a), fields(prefix, b));
        for (k, va) in &fa {
            let vb = fb.get(k).map_or("<absent>", |s| s.as_str());
            if va != vb {
                self.differ(at, k, va, vb);
            }
        }
    }
}

/// A server's configstring without the keys in which ours is meant to differ
/// from 1.32c's (TODO.md): `version` names the build, and `sv_punkbuster` is
/// a cvar of 1.32c's PunkBuster support, which this port does not have;
/// `sv_serverid` is the clock at each map start.
fn known(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.split('\\').skip(1);
    while let (Some(k), Some(v)) = (it.next(), it.next()) {
        if !matches!(k, "version" | "sv_punkbuster" | "sv_serverid") {
            out += &format!("\\{k}\\{v}");
        }
    }
    if s.starts_with('\\') { out } else { s.to_owned() }
}

fn diff(a: &Demo, b: &Demo, verbose: bool) -> bool {
    let mut r = Report { first: None, classes: BTreeMap::new(), verbose };
    // the gamestate: configstrings and baselines
    let keys: std::collections::BTreeSet<_> = a.configstrings.keys().chain(b.configstrings.keys()).collect();
    for k in keys {
        let (x, y) = (a.configstrings.get(k).map(|s| known(s)), b.configstrings.get(k).map(|s| known(s)));
        if x != y {
            r.differ("gamestate", &format!("configstring[{k}]"), &format!("{x:?}"), &format!("{y:?}"));
        }
    }
    let bk: std::collections::BTreeSet<_> = a.baselines.keys().chain(b.baselines.keys()).collect();
    for k in bk {
        match (a.baselines.get(k), b.baselines.get(k)) {
            (Some(x), Some(y)) => r.compare("gamestate", &format!("baseline[{k}]"), x, y),
            (x, y) => r.differ("gamestate", &format!("baseline[{k}]"), &x.is_some().to_string(), &y.is_some().to_string()),
        }
    }
    // snapshots at the server times both demos hold
    let bt: BTreeMap<i32, &Snap> = b.snaps.iter().map(|s| (s.server_time, s)).collect();
    let (mut common, mut ents) = (0, 0);
    for sa in &a.snaps {
        let Some(sb) = bt.get(&sa.server_time) else { continue };
        common += 1;
        let at = format!("t={}", sa.server_time);
        // the recording client's own entity and player state are its own
        // (its timing is its own): not compared
        let nums: std::collections::BTreeSet<_> = sa.ents.keys().chain(sb.ents.keys()).collect();
        for n in nums {
            if *n == a.client_num || *n == b.client_num {
                continue;
            }
            ents += 1;
            match (sa.ents.get(n), sb.ents.get(n)) {
                (Some(x), Some(y)) => r.compare(&at, &format!("ent[{n}]"), x, y),
                (x, y) => r.differ(&at, &format!("ent[{n}]"), &if x.is_some() { "present" } else { "absent" }.to_string(), &if y.is_some() { "present" } else { "absent" }.to_string()),
            }
        }
    }
    println!(
        "q3wire: {} configstrings, {} baselines, {} snapshots against {}, {} at the same server time, {} entity states compared",
        a.configstrings.len(),
        a.baselines.len(),
        a.snaps.len(),
        b.snaps.len(),
        common,
        ents
    );
    if common == 0 {
        println!("q3wire: no server time in common");
        return false;
    }
    match &r.first {
        None => {
            println!("q3wire: identical");
            true
        }
        Some(f) => {
            println!("q3wire: first difference: {f}");
            for (c, (n, ex)) in &r.classes {
                println!("  {n:8} x {c}   e.g. {ex}");
            }
            false
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let load = |p: &str| {
        parse(p).unwrap_or_else(|x| {
            eprintln!("q3wire: {x}");
            std::process::exit(2)
        })
    };
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["dump", demo] => dump(&load(demo)),
        ["diff", a, b] | ["diff", a, b, "-v"] => {
            let verbose = args.len() == 4;
            std::process::exit(if diff(&load(a), &load(b), verbose) { 0 } else { 1 });
        }
        _ => {
            eprintln!("usage: q3wire dump DEMO | q3wire diff REF DEMO [-v]");
            std::process::exit(2)
        }
    }
}
