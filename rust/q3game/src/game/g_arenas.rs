//! g_arenas.c: the end of a single player match: the "postgame" command
//! for the UI (UpdateTournamentInfo), and the podium with the three best
//! players' bodies on it at the intermission point (baseq3).
//!
//! The C's VectorMA is a macro that evaluates its scale three times: where
//! the scale is trap_Cvar_VariableIntegerValue("g_podiumDist"), the syscall
//! runs once per component, and so it does here.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/*
==================
UpdateTournamentInfo
==================
*/
pub fn UpdateTournamentInfo(g: &mut Game) {
    let mut i: c_int;
    let playerClientNum: c_int;
    let mut n: c_int;
    let accuracy: c_int;
    let perfect: c_int;
    let msglen: c_int;
    let mut buflen: c_int;
    #[cfg(missionpack)] // bk001205
    let score1: c_int;
    #[cfg(missionpack)]
    let score2: c_int;
    #[cfg(missionpack)]
    let mut won: qboolean;
    let mut buf = [0 as c_char; 32];
    let mut msg = [0 as c_char; MAX_STRING_CHARS as usize];

    // find the real player
    i = 0;
    while i < g.level.maxclients {
        let player = &g.ents[i as usize];
        if player.inuse == 0 {
            i += 1;
            continue;
        }
        if player.r.svFlags & SVF_BOT == 0 {
            break;
        }
        i += 1;
    }
    // this should never happen!
    if i == g.level.maxclients {
        return;
    }
    let player = i as usize;
    playerClientNum = i;

    CalculateRanks(g);

    let pcl = playerClientNum as usize;
    if g.clients[pcl].sess.sessionTeam == TEAM_SPECTATOR {
        #[cfg(missionpack)]
        com_sprintf!(
            &mut msg,
            c"postgame %i %i 0 0 0 0 0 0 0 0 0 0 0",
            g.level.numNonSpectatorClients,
            playerClientNum,
        );
        #[cfg(not(missionpack))]
        com_sprintf!(&mut msg, c"postgame %i %i 0 0 0 0 0 0", g.level.numNonSpectatorClients, playerClientNum);
    } else {
        let client = g.ents[player].client.n();
        if g.clients[client].accuracy_shots != 0 {
            accuracy = g.clients[client].accuracy_hits.wrapping_mul(100).wrapping_div(g.clients[client].accuracy_shots);
        } else {
            accuracy = 0;
        }
        #[cfg(missionpack)]
        {
            let sorted = |k: usize| g.level.sortedClients[k] as usize;
            won = qfalse;
            if g.cv.g_gametype.integer >= GT_CTF {
                score1 = g.level.teamScores[TEAM_RED as usize];
                score2 = g.level.teamScores[TEAM_BLUE as usize];
                if g.clients[pcl].sess.sessionTeam == TEAM_RED {
                    won = (g.level.teamScores[TEAM_RED as usize] > g.level.teamScores[TEAM_BLUE as usize]) as qboolean;
                } else {
                    won = (g.level.teamScores[TEAM_BLUE as usize] > g.level.teamScores[TEAM_RED as usize]) as qboolean;
                }
            } else {
                if pcl == sorted(0) {
                    won = qtrue;
                    score1 = g.clients[sorted(0)].ps.persistant[PERS_SCORE as usize];
                    score2 = g.clients[sorted(1)].ps.persistant[PERS_SCORE as usize];
                } else {
                    score2 = g.clients[sorted(0)].ps.persistant[PERS_SCORE as usize];
                    score1 = g.clients[sorted(1)].ps.persistant[PERS_SCORE as usize];
                }
            }
            if won != 0 && g.clients[client].ps.persistant[PERS_KILLED as usize] == 0 {
                perfect = 1;
            } else {
                perfect = 0;
            }
            let pers = &g.clients[client].ps.persistant;
            com_sprintf!(
                &mut msg,
                c"postgame %i %i %i %i %i %i %i %i %i %i %i %i %i %i",
                g.level.numNonSpectatorClients,
                playerClientNum,
                accuracy,
                pers[PERS_IMPRESSIVE_COUNT as usize],
                pers[PERS_EXCELLENT_COUNT as usize],
                pers[PERS_DEFEND_COUNT as usize],
                pers[PERS_ASSIST_COUNT as usize],
                pers[PERS_GAUNTLET_FRAG_COUNT as usize],
                pers[PERS_SCORE as usize],
                perfect,
                score1,
                score2,
                g.level.time,
                pers[PERS_CAPTURES as usize],
            );
        }
        #[cfg(not(missionpack))]
        {
            perfect = if g.clients[pcl].ps.persistant[PERS_RANK as usize] == 0
                && g.clients[client].ps.persistant[PERS_KILLED as usize] == 0
            {
                1
            } else {
                0
            };
            let pers = &g.clients[client].ps.persistant;
            com_sprintf!(
                &mut msg,
                c"postgame %i %i %i %i %i %i %i %i",
                g.level.numNonSpectatorClients,
                playerClientNum,
                accuracy,
                pers[PERS_IMPRESSIVE_COUNT as usize],
                pers[PERS_EXCELLENT_COUNT as usize],
                pers[PERS_GAUNTLET_FRAG_COUNT as usize],
                pers[PERS_SCORE as usize],
                perfect,
            );
        }
    }

    msglen = cstr(&msg).to_bytes().len() as c_int;
    i = 0;
    while i < g.level.numNonSpectatorClients {
        n = g.level.sortedClients[i as usize];
        let cn = &g.clients[n as usize];
        com_sprintf!(
            &mut buf,
            c" %i %i %i",
            n,
            cn.ps.persistant[PERS_RANK as usize],
            cn.ps.persistant[PERS_SCORE as usize],
        );
        buflen = cstr(&buf).to_bytes().len() as c_int;
        // int + int + 1 against a size_t, so unsigned in the C
        if (msglen.wrapping_add(buflen).wrapping_add(1) as usize) >= msg.len() {
            break;
        }
        Q_strcat(&mut msg, &cstr(&buf));
        i += 1;
    }
    trap_SendConsoleCommand(EXEC_APPEND as c_int, &cstr(&msg));
}

// The victory podium: !MISSIONPACK only (BeginIntermission spawns it).
#[cfg_attr(missionpack, allow(dead_code))]
fn SpawnModelOnVictoryPad(pad: EntNum, offset: &vec3_t, ent: EntNum, place: c_int, g: &mut Game) -> EntNum {
    let mut vec: vec3_t = [0.0; 3];
    let mut f: vec3_t = [0.0; 3];
    let mut r: vec3_t = [0.0; 3];
    let mut u: vec3_t = [0.0; 3];

    let body = G_Spawn(g);

    let client = g.ents[ent].client;
    let netname = intern(&cstr(&g.clients[client.n()].pers.netname));
    let ent_s = g.ents[ent].s;
    let (svFlags, mins, maxs, absmin, absmax, ownerNum) = {
        let r = &g.ents[ent].r;
        (r.svFlags, r.mins, r.maxs, r.absmin, r.absmax, r.ownerNum)
    };
    let time = g.level.time;
    let pad_origin = g.ents[pad].r.currentOrigin;
    let intermission_origin = g.level.intermission_origin;

    let b = &mut g.ents[body];
    b.classname = Some(netname);
    b.client = client;
    b.s = ent_s;
    b.s.eType = ET_PLAYER; // could be ET_INVISIBLE
    b.s.eFlags = 0; // clear EF_TALK, etc
    b.s.powerups = 0; // clear powerups
    b.s.loopSound = 0; // clear lava burning
    b.s.number = body as c_int;
    b.timestamp = time;
    b.physicsObject = qtrue;
    b.physicsBounce = 0.0; // don't bounce
    b.s.event = 0;
    b.s.pos.trType = TR_STATIONARY;
    b.s.groundEntityNum = ENTITYNUM_WORLD;
    b.s.legsAnim = LEGS_IDLE;
    b.s.torsoAnim = TORSO_STAND;
    if b.s.weapon == WP_NONE {
        b.s.weapon = WP_MACHINEGUN;
    }
    if b.s.weapon == WP_GAUNTLET {
        b.s.torsoAnim = TORSO_STAND2;
    }
    b.s.event = 0;
    b.r.svFlags = svFlags;
    VectorCopy(&mins, &mut b.r.mins);
    VectorCopy(&maxs, &mut b.r.maxs);
    VectorCopy(&absmin, &mut b.r.absmin);
    VectorCopy(&absmax, &mut b.r.absmax);
    b.clipmask = CONTENTS_SOLID | CONTENTS_PLAYERCLIP;
    b.r.contents = CONTENTS_BODY;
    b.r.ownerNum = ownerNum;
    b.takedamage = qfalse;

    VectorSubtract(&intermission_origin, &pad_origin, &mut vec);
    vectoangles(&vec, &mut b.s.apos.trBase);
    b.s.apos.trBase[PITCH] = 0.0;
    b.s.apos.trBase[ROLL] = 0.0;

    AngleVectors(&b.s.apos.trBase, Some(&mut f), Some(&mut r), Some(&mut u));
    VectorMA(&pad_origin, offset[0], &f, &mut vec);
    let v = vec;
    VectorMA(&v, offset[1], &r, &mut vec);
    let v = vec;
    VectorMA(&v, offset[2], &u, &mut vec);

    G_SetOrigin(body, &vec, g);

    trap_LinkEntity(&mut g.ents[body]);

    g.ents[body].count = place;

    body
}

fn CelebrateStop(player: EntNum, g: &mut Game) {
    let anim: c_int;

    let p = &mut g.ents[player];
    if p.s.weapon == WP_GAUNTLET {
        anim = TORSO_STAND2;
    } else {
        anim = TORSO_STAND;
    }
    p.s.torsoAnim = ((p.s.torsoAnim & ANIM_TOGGLEBIT) ^ ANIM_TOGGLEBIT) | anim;
}

#[cfg_attr(missionpack, allow(dead_code))]
const TIMER_GESTURE: c_int = 34 * 66 + 50;
#[cfg_attr(missionpack, allow(dead_code))]
fn CelebrateStart(player: EntNum, g: &mut Game) {
    let time = g.level.time;
    let p = &mut g.ents[player];
    p.s.torsoAnim = ((p.s.torsoAnim & ANIM_TOGGLEBIT) ^ ANIM_TOGGLEBIT) | TORSO_GESTURE;
    p.nextthink = time.wrapping_add(TIMER_GESTURE);
    p.think = Some(CelebrateStop);

    /*
    player->client->ps.events[player->client->ps.eventSequence & (MAX_PS_EVENTS-1)] = EV_TAUNT;
    player->client->ps.eventParms[player->client->ps.eventSequence & (MAX_PS_EVENTS-1)] = 0;
    player->client->ps.eventSequence++;
    */
    G_AddEvent(player, EV_TAUNT, 0, g);
}

#[cfg_attr(missionpack, allow(dead_code))]
static offsetFirst: vec3_t = [0.0, 0.0, 74.0];
#[cfg_attr(missionpack, allow(dead_code))]
static offsetSecond: vec3_t = [-10.0, 60.0, 54.0];
#[cfg_attr(missionpack, allow(dead_code))]
static offsetThird: vec3_t = [-19.0, -60.0, 45.0];

#[cfg_attr(missionpack, allow(dead_code))]
/// The C's `VectorMA( level.intermission_origin,
/// trap_Cvar_VariableIntegerValue( "g_podiumDist" ), vec, origin )`, the
/// scale evaluated (the syscall made) once per component as the macro does.
fn podium_origin(vec: &vec3_t, origin: &mut vec3_t, g: &Game) {
    let io = &g.level.intermission_origin;
    let mut k = 0;
    while k < 3 {
        origin[k] = io[k] + vec[k] * trap_Cvar_VariableIntegerValue(c"g_podiumDist") as f32;
        k += 1;
    }
}

#[cfg_attr(missionpack, allow(dead_code))]
/// Places one of the podium bodies (podium1..3) on the podium at offset.
fn place_on_podium(podium: EntNum, body: EntNum, offset: &vec3_t, g: &mut Game) {
    let mut vec: vec3_t = [0.0; 3];
    let mut f: vec3_t = [0.0; 3];
    let mut r: vec3_t = [0.0; 3];
    let mut u: vec3_t = [0.0; 3];

    let podium_origin = g.ents[podium].r.currentOrigin;
    VectorSubtract(&g.level.intermission_origin, &podium_origin, &mut vec);
    vectoangles(&vec, &mut g.ents[body].s.apos.trBase);
    g.ents[body].s.apos.trBase[PITCH] = 0.0;
    g.ents[body].s.apos.trBase[ROLL] = 0.0;

    AngleVectors(&g.ents[body].s.apos.trBase, Some(&mut f), Some(&mut r), Some(&mut u));
    VectorMA(&podium_origin, offset[0], &f, &mut vec);
    let v = vec;
    VectorMA(&v, offset[1], &r, &mut vec);
    let v = vec;
    VectorMA(&v, offset[2], &u, &mut vec);

    G_SetOrigin(body, &vec, g);
}

#[cfg_attr(missionpack, allow(dead_code))]
fn PodiumPlacementThink(podium: EntNum, g: &mut Game) {
    let mut vec: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];

    g.ents[podium].nextthink = g.level.time.wrapping_add(100);

    AngleVectors(&g.level.intermission_angle, Some(&mut vec), None, None);
    podium_origin(&vec, &mut origin, g);
    origin[2] -= trap_Cvar_VariableIntegerValue(c"g_podiumDrop") as f32;
    G_SetOrigin(podium, &origin, g);

    // the C repeats this block for each of the three
    if let Some(p) = g.podium1.get() {
        place_on_podium(podium, p, &offsetFirst, g);
    }

    if let Some(p) = g.podium2.get() {
        place_on_podium(podium, p, &offsetSecond, g);
    }

    if let Some(p) = g.podium3.get() {
        place_on_podium(podium, p, &offsetThird, g);
    }
}

#[cfg_attr(missionpack, allow(dead_code))]
fn SpawnPodium(g: &mut Game) -> EntNum {
    let mut vec: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];

    let podium = G_Spawn(g);

    let p = &mut g.ents[podium];
    p.classname = Some(c"podium");
    p.s.eType = ET_GENERAL;
    p.s.number = podium as c_int;
    p.clipmask = CONTENTS_SOLID;
    p.r.contents = CONTENTS_SOLID;
    g.ents[podium].s.modelindex = G_ModelIndex(SP_PODIUM_MODEL);

    AngleVectors(&g.level.intermission_angle, Some(&mut vec), None, None);
    podium_origin(&vec, &mut origin, g);
    origin[2] -= trap_Cvar_VariableIntegerValue(c"g_podiumDrop") as f32;
    G_SetOrigin(podium, &origin, g);

    VectorSubtract(&g.level.intermission_origin, &g.ents[podium].r.currentOrigin, &mut vec);
    g.ents[podium].s.apos.trBase[YAW] = vectoyaw(&vec);
    trap_LinkEntity(&mut g.ents[podium]);

    g.ents[podium].think = Some(PodiumPlacementThink);
    g.ents[podium].nextthink = g.level.time.wrapping_add(100);
    podium
}

/*
==================
SpawnModelsOnVictoryPads
==================
*/
#[cfg_attr(missionpack, allow(dead_code))]
pub fn SpawnModelsOnVictoryPads(g: &mut Game) {
    let rank = |g: &Game, k: usize| {
        g.clients[g.level.sortedClients[k] as usize].ps.persistant[PERS_RANK as usize] & !RANK_TIED_FLAG
    };

    g.podium1 = EntIdx::NONE;
    g.podium2 = EntIdx::NONE;
    g.podium3 = EntIdx::NONE;

    let podium = SpawnPodium(g);

    let ent = g.level.sortedClients[0] as usize;
    let place = rank(g, 0);
    let player = SpawnModelOnVictoryPad(podium, &offsetFirst, ent, place, g);
    g.ents[player].nextthink = g.level.time.wrapping_add(2000);
    g.ents[player].think = Some(CelebrateStart);
    g.podium1 = EntIdx::some(player);

    let ent = g.level.sortedClients[1] as usize;
    let place = rank(g, 1);
    let player = SpawnModelOnVictoryPad(podium, &offsetSecond, ent, place, g);
    g.podium2 = EntIdx::some(player);

    if g.level.numNonSpectatorClients > 2 {
        let ent = g.level.sortedClients[2] as usize;
        let place = rank(g, 2);
        let player = SpawnModelOnVictoryPad(podium, &offsetThird, ent, place, g);
        g.podium3 = EntIdx::some(player);
    }
}

/*
===============
Svcmd_AbortPodium_f
===============
*/
pub fn Svcmd_AbortPodium_f(g: &mut Game) {
    if g.cv.g_gametype.integer != GT_SINGLE_PLAYER {
        return;
    }

    if let Some(p) = g.podium1.get() {
        g.ents[p].nextthink = g.level.time;
        g.ents[p].think = Some(CelebrateStop);
    }
}
