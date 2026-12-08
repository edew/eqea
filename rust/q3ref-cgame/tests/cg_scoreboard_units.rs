//! cg_scoreboard.c: CG_DrawOldScoreboard and CG_DrawOldTourneyScoreboard
//! of the C reference module and the Rust module, with the same generated
//! scores, client infos (teams, flags, bot skills, handicaps, wins and
//! losses, team tasks, names), game types, fades, ranks and team scores;
//! compares every syscall (the heads and flags they draw through cg_draw.c
//! included) and the state the two functions change.

#![allow(dead_code, static_mut_refs, clippy::missing_safety_doc)]

#[path = "lockstep/native.rs"]
mod native;
#[path = "units/common.rs"]
mod common;
#[path = "lockstep/walk.rs"]
mod walk;

use common::*;
use native::Native;
use std::ffi::c_int;

#[derive(Debug, Clone)]
struct Client {
    num: usize,
    valid: bool,
    team: c_int,
    bot_skill: c_int,
    handicap: c_int,
    wins: c_int,
    losses: c_int,
    task: c_int,
    powerups: c_int,
    score: c_int,
    head: c_int,
    name: Vec<u8>,
}

#[derive(Debug, Clone)]
struct Board {
    clients: Vec<Client>,
    /// (client, score, ping, time)
    scores: Vec<(c_int, c_int, c_int, c_int)>,
    maxclients: c_int,
    gametype: c_int,
    show: bool,
    warmup: c_int,
    pm_type: c_int,
    time: c_int,
    fade_start: c_int,
    killer: Vec<u8>,
    team_scores: [c_int; 2],
    deferred: c_int,
    request_time: c_int,
    me: c_int,
    pers: [c_int; 4],
    ready: c_int,
    paused: c_int,
    icons: c_int,
    icons3d: c_int,
    motd: Vec<u8>,
}

fn client() -> impl Strategy<Value = Client> {
    (
        (0..64usize, prop::bool::weighted(0.85), prop::sample::select(vec![0, 1, 2, 3, 3, 1, 2])),
        (-1..7i32, prop::sample::select(vec![100, 100, 50, 99, 0])),
        (0..20i32, 0..20i32, 0..4i32),
        prop::sample::select(vec![0, 0, 1 << 7, 1 << 8, 1 << 9, 1 << 1, (1 << 7) | (1 << 8)]),
        (-10..200i32, 0..3i32, text()),
    )
        .prop_map(|((num, valid, team), (bot_skill, handicap), (wins, losses, task), powerups, (score, head, name))| Client {
            num,
            valid,
            team,
            bot_skill,
            handicap,
            wins,
            losses,
            task,
            powerups,
            score,
            head,
            name,
        })
}

fn board() -> impl Strategy<Value = Board> {
    (
        prop::collection::vec(client(), 0..20),
        prop::collection::vec((0..64i32, -20..300i32, prop::sample::select(vec![-1, 0, 50, 999]), 0..100i32), 0..24),
        (prop::sample::select(vec![64, 8, 16, 2]), 0..9i32, any::<bool>(), prop::sample::select(vec![0, 0, 5000, -1])),
        (prop::sample::select(vec![0, 3, 5, 4]), 0..400_000i32, prop::sample::select(vec![0, 1, 1000])),
        (prop::sample::select(vec![vec![], b"Visor".to_vec(), b"^1Red^7Guy".to_vec()]), (-5..30i32, -5..30i32)),
        (0..15i32, 0..400_000i32, 0..64i32),
        ((0..4i32, prop::sample::select(vec![0, 1, 2, 3, 16384, 16385]), -5..50i32, 0..4i32), any::<i32>()),
        (prop::sample::select(vec![0, 0, 1]), 0..2i32, 0..2i32, prop::sample::select(vec![vec![], b"Welcome".to_vec()])),
    )
        .prop_map(
            |(clients, scores, (maxclients, gametype, show, warmup), (pm_type, time, fade), (killer, ts), (deferred, request_time, me), (pers, ready), (paused, icons, icons3d, motd))| {
                Board {
                    clients,
                    scores,
                    maxclients,
                    gametype,
                    show,
                    warmup,
                    pm_type,
                    time,
                    fade_start: if fade == 0 { 0 } else { time - fade * 150 },
                    killer,
                    team_scores: [ts.0, ts.1],
                    deferred,
                    request_time,
                    me,
                    pers: [pers.0, pers.1, pers.2, pers.3],
                    ready,
                    paused,
                    icons,
                    icons3d,
                    motd,
                }
            },
        )
}

/// cg.snap per module
static mut SNAPS: [Option<Box<[u8; 1 << 16]>>; 4] = [None, None, None, None];

fn copy_name(dst: &mut [std::ffi::c_char], s: &[u8]) {
    dst.fill(0);
    for (i, &c) in s.iter().filter(|&&c| c != 0).take(dst.len() - 1).enumerate() {
        dst[i] = c as _;
    }
}

macro_rules! prepare {
    ($m:ident, $n:expr, $b:expr, $slot:expr) => {{
        use walk::$m as t;
        let cgs = sym::<t::cgs_t>($n, "cgs");
        let cg = sym::<t::cg_t>($n, "cg");
        (*cgs).screenXScale = 1.6;
        (*cgs).screenYScale = 1.6;
        (*cgs).glconfig.vidWidth = 1024;
        (*cgs).glconfig.vidHeight = 768;
        (*cgs).gametype = $b.gametype as _;
        (*cgs).maxclients = $b.maxclients;
        let media = &mut (*cgs).media as *mut _ as *mut c_int;
        for i in 0..std::mem::size_of_val(&(*cgs).media) / 4 {
            *media.add(i) = 1000 + i as c_int;
        }
        let mut cs = vec![];
        if !$b.motd.is_empty() {
            cs.push((4usize, $b.motd.clone()));
        }
        write_gamestate(&mut (*cgs).gameState as *mut _ as *mut u8, &cs);
        for ci in (*cgs).clientinfo.iter_mut() {
            *ci = std::mem::zeroed();
        }
        for c in &$b.clients {
            let ci = &mut (*cgs).clientinfo[c.num];
            ci.infoValid = c.valid as _;
            ci.team = c.team as _;
            ci.botSkill = c.bot_skill;
            ci.handicap = c.handicap;
            ci.wins = c.wins;
            ci.losses = c.losses;
            ci.teamTask = c.task;
            ci.powerups = c.powerups;
            ci.score = c.score;
            ci.headModel = c.head;
            ci.headSkin = c.head;
            ci.modelIcon = c.head * 3;
            copy_name(&mut ci.name, &c.name);
        }
        (*cg).numScores = $b.scores.len() as c_int;
        for (i, &(client, score, ping, time)) in $b.scores.iter().enumerate() {
            let s = &mut (*cg).scores[i];
            *s = std::mem::zeroed();
            s.client = client;
            s.score = score;
            s.ping = ping;
            s.time = time;
        }
        (*cg).showScores = $b.show as _;
        (*cg).warmup = $b.warmup;
        (*cg).predictedPlayerState.pm_type = $b.pm_type;
        (*cg).time = $b.time;
        (*cg).scoreFadeTime = $b.fade_start;
        copy_name(&mut (*cg).killerName, &$b.killer);
        (*cg).teamScores = $b.team_scores;
        (*cg).deferredPlayerLoading = $b.deferred;
        (*cg).scoresRequestTime = $b.request_time;
        let snap = SNAPS[$slot].get_or_insert_with(|| Box::new([0; 1 << 16]));
        let sp = snap.as_mut_ptr() as *mut t::snapshot_t;
        (*sp).ps.clientNum = $b.me;
        // PERS_SCORE, PERS_RANK, PERS_TEAM
        (*sp).ps.persistant[0] = $b.pers[2];
        (*sp).ps.persistant[2] = $b.pers[1];
        (*sp).ps.persistant[3] = $b.pers[0];
        // STAT_CLIENTS_READY: 5 in baseq3, 6 in missionpack
        (*sp).ps.stats[if stringify!($m) == "mp" { 6 } else { 5 }] = $b.ready;
        (*cg).snap = sp;
        (*sym::<t::vmCvar_t>($n, "cg_paused")).integer = $b.paused;
        (*sym::<t::vmCvar_t>($n, "cg_drawIcons")).integer = $b.icons;
        (*sym::<t::vmCvar_t>($n, "cg_draw3dIcons")).integer = $b.icons3d;
    }};
}

/// What the two functions change: cg's fields, and localClient.
macro_rules! state {
    ($m:ident, $n:expr) => {{
        use walk::$m as t;
        let cg = sym::<t::cg_t>($n, "cg");
        (
            (*cg).deferredPlayerLoading,
            (*cg).scoresRequestTime,
            (*cg).killerName[0],
            scalar($n, "localClient"),
        )
    }};
}

proptest! {
    #![proptest_config(config(600))]

    #[test]
    fn scoreboards(b in board()) {
        let _g = serial();
        for p in games() {
            unsafe {
                for (k, n) in p.both().into_iter().enumerate() {
                    if p.mp {
                        prepare!(mp, n, b, 2 + k);
                    } else {
                        prepare!(base, n, b, k);
                    }
                }
                let (a, c) = on_both(p, |n: &Native| {
                    let old: unsafe extern "C" fn() -> c_int = func(n, "CG_DrawOldScoreboard");
                    let r = old();
                    let tourney: unsafe extern "C" fn() = func(n, "CG_DrawOldTourneyScoreboard");
                    tourney();
                    let st = if p.mp { state!(mp, n) } else { state!(base, n) };
                    (r, st)
                });
                prop_assert_eq!(a, c);
            }
        }
    }
}
