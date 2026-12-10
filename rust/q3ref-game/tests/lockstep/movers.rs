// The blocked mover (the test `lockstep_mover_blocked`): a scripted player
// that the random cases' players seldom are, standing where a mover closes
// on him. q3dm7's crusher gate (*5: a func_door, spawnflags 4, dmg 1000,
// moving down to open, opened by the trigger_multiple *2 beside it): the
// player walks into the trigger (setviewpos), the gate sinks, he stands in
// the gateway on it, and when it rises again it carries him up into the
// lintel: G_TryPushingEntity cannot push him further, G_MoverPush moves
// back what it pushed (the pushed[] record) and G_MoverTeam the gate, and
// Blocked_Door crushes him (the obituary's MOD_CRUSH, which the case
// requires). He respawns and does it again. About 0.1 s.
//
// Planted bugs, each alone in q3game's g_mover.rs and reverted: the
// rollback restoring the pushed entities at their origin plus the move
// (forwards, not back): caught (frame 92, the player G_LINKENTITY links);
// G_MoverTeam's going back without moving trTime on by the frame: caught
// (frame 92, the gate G_LINKENTITY links); the rollback in pushed[] order
// instead of backwards: not caught: it differs only for an entity pushed twice in one move (by two
// parts of a mover team), and the gate is one part.

use super::*;

/// The trigger in front of the gate, and the gateway (on the sunk gate;
/// the yaw: setviewpos's TeleportPlayer pushes the player along it, here
/// into the gate's jamb).
const TRIGGER: &str = "setviewpos 1648 -520 -150 0";
const GATEWAY: &str = "setviewpos 1644 -712 -150 0";
const MOD_CRUSH: i32 = 17;

pub fn run_crusher(seed: u64, frames: u32) -> Result<String, String> {
    unsafe { fs_for(false) };
    if !unsafe { load_map("q3dm7") } {
        return Ok("map q3dm7 not found: skipped".into());
    }
    let mut c: Case<Base> = new_case(false, seed, false);
    unsafe { q3ref_game::q3rg_set_handler(handler) };
    let mut r = Rng::new(seed);
    let sets: &[(&str, &str)] = &[
        ("g_gametype", "0"),
        ("sv_maxclients", "8"),
        ("g_log", ""),
        ("fraglimit", "0"),
        ("timelimit", "0"),
        ("g_doWarmup", "0"),
        ("g_inactivity", "0"),
        ("g_forcerespawn", "0"),
        ("bot_enable", "0"),
    ];
    c.cheats = true;
    c.each("server start", &mut |h: &mut Host| unsafe {
        engine_cvars(h, false);
        for (k, v) in sets {
            h.cvar_set2(k.as_bytes(), Some(v.as_bytes()), true);
            let i = h.find_var(k.as_bytes()).unwrap();
            h.cvars[i].flags |= CVAR_USER_CREATED;
        }
        h.cvar_set("sv_cheats", "1");
        h.svs_time = 1000;
        h.random_seed = seed as i32;
        h.spawn_server(b"q3dm7");
    })?;
    let ui = paths::path_userinfo(&mut r, false, 0, "").into_bytes();
    c.each("connect client 0", &mut |h: &mut Host| unsafe {
        h.connect(0, &ui, b"10.0.0.1:27960");
    })?;
    let debug = std::env::var("LOCKSTEP_MOVER_DEBUG").is_ok();
    // the script: frames since the (re)spawn
    let mut since = 0u32;
    let mut crushes = 0u32;
    let mut obits = vec![false; 1024];
    let mut last_time = 0;
    while c.frame < frames {
        c.frame += 1;
        since += 1;
        let ps = *c.ps(0);
        let dead = ps.stats[base::STAT_HEALTH as usize] <= 0 && c.hosts[0].clients[0].state == CState::Active;
        let cmd = match since {
            _ if dead => None,
            5 => Some(TRIGGER),
            40 => Some(GATEWAY),
            _ => None,
        };
        if let Some(cmd) = cmd {
            c.each(&format!("client 0 command \"{cmd}\""), &mut |h: &mut Host| unsafe { h.client_command(0, cmd.as_bytes()) })?;
        }
        // standing still; dead, the attack button respawns him
        let mut u: base::usercmd_s = unsafe { std::mem::zeroed() };
        u.serverTime = c.hosts[0].svs_time.max(last_time + 1);
        last_time = u.serverTime;
        if dead && since > 20 {
            u.buttons = (c.frame & 1) as i32;
        }
        c.each(&format!("client 0 usercmd {}", u.serverTime), &mut |h: &mut Host| unsafe { h.user_move(0, &[u]) })?;
        c.each(&format!("frame {}", c.frame), &mut |h: &mut Host| unsafe { h.frame(50) })?;
        let h = &c.hosts[0];
        // (an event entity lives for EVENT_VALID_MSEC)
        for i in 0..h.num_entities.min(1024) {
            let e = unsafe { &*h.gentity(i) };
            let obit = e.s.eType == base::ET_EVENTS as i32 + base::EV_OBITUARY as i32 && e.s.eventParm == MOD_CRUSH;
            if obit && !obits[i as usize] {
                crushes += 1;
                since = 0;
            }
            obits[i as usize] = obit;
        }
        if dead && c.ps(0).stats[base::STAT_HEALTH as usize] > 0 {
            since = 0;
        }
        if debug {
            let p = c.ps(0);
            eprintln!("frame {} since {since}: origin {:?} health {} crushes {crushes}", c.frame, p.origin, p.stats[base::STAT_HEALTH as usize]);
        }
    }
    c.each("shutdown", &mut |h: &mut Host| unsafe { h.shutdown() })?;
    if crushes == 0 {
        return Err("the gate crushed nobody: the scenario no longer reaches a blocked push".into());
    }
    Ok(format!("  ok: q3dm7's crusher gate, {} frames, {crushes} crushes, {} syscalls compared", c.frame, c.syscalls_compared))
}
