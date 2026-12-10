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

pub static mut podium1: *mut gentity_t = null_mut();
pub static mut podium2: *mut gentity_t = null_mut();
pub static mut podium3: *mut gentity_t = null_mut();

/*
==================
UpdateTournamentInfo
==================
*/
pub unsafe fn UpdateTournamentInfo(g: &mut Game) {
    let mut i: c_int;
    let mut player: *mut gentity_t;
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
    player = null_mut();
    i = 0;
    while i < g.level.maxclients {
        player = addr_of_mut!(g_entities[i as usize]);
        if (*player).inuse == 0 {
            i += 1;
            continue;
        }
        if (*player).r.svFlags & SVF_BOT == 0 {
            break;
        }
        i += 1;
    }
    // this should never happen!
    if player.is_null() || i == g.level.maxclients {
        return;
    }
    playerClientNum = i;

    CalculateRanks(g);

    let pcl = g.level.clients.offset(playerClientNum as isize);
    if (*pcl).sess.sessionTeam == TEAM_SPECTATOR {
        #[cfg(missionpack)]
        com_sprintf!(
            msg.as_mut_ptr(),
            msg.len() as c_int,
            c!("postgame %i %i 0 0 0 0 0 0 0 0 0 0 0"),
            g.level.numNonSpectatorClients,
            playerClientNum,
        );
        #[cfg(not(missionpack))]
        com_sprintf!(
            msg.as_mut_ptr(),
            msg.len() as c_int,
            c!("postgame %i %i 0 0 0 0 0 0"),
            g.level.numNonSpectatorClients,
            playerClientNum,
        );
    } else {
        let client = (*player).client;
        if (*client).accuracy_shots != 0 {
            accuracy = (*client).accuracy_hits.wrapping_mul(100).wrapping_div((*client).accuracy_shots);
        } else {
            accuracy = 0;
        }
        #[cfg(missionpack)]
        {
            let sorted = |k: usize| g.level.clients.offset(g.level.sortedClients[k] as isize);
            won = qfalse;
            if g_gametype.integer >= GT_CTF {
                score1 = g.level.teamScores[TEAM_RED as usize];
                score2 = g.level.teamScores[TEAM_BLUE as usize];
                if (*pcl).sess.sessionTeam == TEAM_RED {
                    won = (g.level.teamScores[TEAM_RED as usize] > g.level.teamScores[TEAM_BLUE as usize]) as qboolean;
                } else {
                    won = (g.level.teamScores[TEAM_BLUE as usize] > g.level.teamScores[TEAM_RED as usize]) as qboolean;
                }
            } else {
                if pcl == sorted(0) {
                    won = qtrue;
                    score1 = (*sorted(0)).ps.persistant[PERS_SCORE as usize];
                    score2 = (*sorted(1)).ps.persistant[PERS_SCORE as usize];
                } else {
                    score2 = (*sorted(0)).ps.persistant[PERS_SCORE as usize];
                    score1 = (*sorted(1)).ps.persistant[PERS_SCORE as usize];
                }
            }
            if won != 0 && (*client).ps.persistant[PERS_KILLED as usize] == 0 {
                perfect = 1;
            } else {
                perfect = 0;
            }
            let pers = &(*client).ps.persistant;
            com_sprintf!(
                msg.as_mut_ptr(),
                msg.len() as c_int,
                c!("postgame %i %i %i %i %i %i %i %i %i %i %i %i %i %i"),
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
            perfect = if (*pcl).ps.persistant[PERS_RANK as usize] == 0
                && (*client).ps.persistant[PERS_KILLED as usize] == 0
            {
                1
            } else {
                0
            };
            let pers = &(*client).ps.persistant;
            com_sprintf!(
                msg.as_mut_ptr(),
                msg.len() as c_int,
                c!("postgame %i %i %i %i %i %i %i %i"),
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

    msglen = strlen(msg.as_ptr()) as c_int;
    i = 0;
    while i < g.level.numNonSpectatorClients {
        n = g.level.sortedClients[i as usize];
        let cn = g.level.clients.offset(n as isize);
        com_sprintf!(
            buf.as_mut_ptr(),
            buf.len() as c_int,
            c!(" %i %i %i"),
            n,
            (*cn).ps.persistant[PERS_RANK as usize],
            (*cn).ps.persistant[PERS_SCORE as usize],
        );
        buflen = strlen(buf.as_ptr()) as c_int;
        // int + int + 1 against a size_t, so unsigned in the C
        if (msglen.wrapping_add(buflen).wrapping_add(1) as usize) >= msg.len() {
            break;
        }
        strcat(msg.as_mut_ptr(), buf.as_ptr());
        i += 1;
    }
    trap_SendConsoleCommand(EXEC_APPEND as c_int, cs(msg.as_ptr()));
}

// The victory podium: !MISSIONPACK only (BeginIntermission spawns it).
#[cfg_attr(missionpack, allow(dead_code))]
unsafe fn SpawnModelOnVictoryPad(
    pad: *mut gentity_t,
    offset: *mut vec_t,
    ent: *mut gentity_t,
    place: c_int, g: &mut Game
) -> *mut gentity_t {
    let body: *mut gentity_t;
    let mut vec: vec3_t = [0.0; 3];
    let mut f: vec3_t = [0.0; 3];
    let mut r: vec3_t = [0.0; 3];
    let mut u: vec3_t = [0.0; 3];

    body = G_Spawn(g);
    if body.is_null() {
        g_printf!(c!("^1ERROR: out of gentities\n"));
        return null_mut();
    }

    (*body).classname = (*(*ent).client).pers.netname.as_mut_ptr();
    (*body).client = (*ent).client;
    (*body).s = (*ent).s;
    (*body).s.eType = ET_PLAYER; // could be ET_INVISIBLE
    (*body).s.eFlags = 0; // clear EF_TALK, etc
    (*body).s.powerups = 0; // clear powerups
    (*body).s.loopSound = 0; // clear lava burning
    (*body).s.number = body.offset_from(addr_of_mut!(g_entities) as *mut gentity_t) as c_int;
    (*body).timestamp = g.level.time;
    (*body).physicsObject = qtrue;
    (*body).physicsBounce = 0.0; // don't bounce
    (*body).s.event = 0;
    (*body).s.pos.trType = TR_STATIONARY;
    (*body).s.groundEntityNum = ENTITYNUM_WORLD;
    (*body).s.legsAnim = LEGS_IDLE;
    (*body).s.torsoAnim = TORSO_STAND;
    if (*body).s.weapon == WP_NONE {
        (*body).s.weapon = WP_MACHINEGUN;
    }
    if (*body).s.weapon == WP_GAUNTLET {
        (*body).s.torsoAnim = TORSO_STAND2;
    }
    (*body).s.event = 0;
    (*body).r.svFlags = (*ent).r.svFlags;
    VectorCopy((*ent).r.mins.as_ptr(), (*body).r.mins.as_mut_ptr());
    VectorCopy((*ent).r.maxs.as_ptr(), (*body).r.maxs.as_mut_ptr());
    VectorCopy((*ent).r.absmin.as_ptr(), (*body).r.absmin.as_mut_ptr());
    VectorCopy((*ent).r.absmax.as_ptr(), (*body).r.absmax.as_mut_ptr());
    (*body).clipmask = CONTENTS_SOLID | CONTENTS_PLAYERCLIP;
    (*body).r.contents = CONTENTS_BODY;
    (*body).r.ownerNum = (*ent).r.ownerNum;
    (*body).takedamage = qfalse;

    VectorSubtract(g.level.intermission_origin.as_ptr(), (*pad).r.currentOrigin.as_ptr(), vec.as_mut_ptr());
    vectoangles(vec.as_ptr(), (*body).s.apos.trBase.as_mut_ptr());
    (*body).s.apos.trBase[PITCH] = 0.0;
    (*body).s.apos.trBase[ROLL] = 0.0;

    AngleVectors((*body).s.apos.trBase.as_ptr(), f.as_mut_ptr(), r.as_mut_ptr(), u.as_mut_ptr());
    VectorMA((*pad).r.currentOrigin.as_ptr(), *offset, f.as_ptr(), vec.as_mut_ptr());
    VectorMA(vec.as_ptr(), *offset.add(1), r.as_ptr(), vec.as_mut_ptr());
    VectorMA(vec.as_ptr(), *offset.add(2), u.as_ptr(), vec.as_mut_ptr());

    G_SetOrigin(body, vec.as_mut_ptr());

    trap_LinkEntity(&mut *body);

    (*body).count = place;

    body
}

unsafe fn CelebrateStop(player: *mut gentity_t, _g: &mut Game) {
    let anim: c_int;

    if (*player).s.weapon == WP_GAUNTLET {
        anim = TORSO_STAND2;
    } else {
        anim = TORSO_STAND;
    }
    (*player).s.torsoAnim = (((*player).s.torsoAnim & ANIM_TOGGLEBIT) ^ ANIM_TOGGLEBIT) | anim;
}

#[cfg_attr(missionpack, allow(dead_code))]
const TIMER_GESTURE: c_int = 34 * 66 + 50;
#[cfg_attr(missionpack, allow(dead_code))]
unsafe fn CelebrateStart(player: *mut gentity_t, g: &mut Game) {
    (*player).s.torsoAnim = (((*player).s.torsoAnim & ANIM_TOGGLEBIT) ^ ANIM_TOGGLEBIT) | TORSO_GESTURE;
    (*player).nextthink = g.level.time.wrapping_add(TIMER_GESTURE);
    (*player).think = Some(CelebrateStop);

    /*
    player->client->ps.events[player->client->ps.eventSequence & (MAX_PS_EVENTS-1)] = EV_TAUNT;
    player->client->ps.eventParms[player->client->ps.eventSequence & (MAX_PS_EVENTS-1)] = 0;
    player->client->ps.eventSequence++;
    */
    G_AddEvent(player, EV_TAUNT, 0, g);
}

#[cfg_attr(missionpack, allow(dead_code))]
static mut offsetFirst: vec3_t = [0.0, 0.0, 74.0];
#[cfg_attr(missionpack, allow(dead_code))]
static mut offsetSecond: vec3_t = [-10.0, 60.0, 54.0];
#[cfg_attr(missionpack, allow(dead_code))]
static mut offsetThird: vec3_t = [-19.0, -60.0, 45.0];

#[cfg_attr(missionpack, allow(dead_code))]
/// The C's `VectorMA( level.intermission_origin,
/// trap_Cvar_VariableIntegerValue( "g_podiumDist" ), vec, origin )`, the
/// scale evaluated (the syscall made) once per component as the macro does.
unsafe fn podium_origin(vec: *const vec_t, origin: *mut vec_t, g: &mut Game) {
    let io = addr_of!(g.level.intermission_origin) as *const vec_t;
    let mut k = 0;
    while k < 3 {
        *origin.add(k) = *io.add(k) + *vec.add(k) * trap_Cvar_VariableIntegerValue(c"g_podiumDist") as f32;
        k += 1;
    }
}

#[cfg_attr(missionpack, allow(dead_code))]
/// Places one of the podium bodies (podium1..3) on the podium at offset.
unsafe fn place_on_podium(podium: *mut gentity_t, body: *mut gentity_t, offset: *const vec_t, g: &mut Game) {
    let mut vec: vec3_t = [0.0; 3];
    let mut f: vec3_t = [0.0; 3];
    let mut r: vec3_t = [0.0; 3];
    let mut u: vec3_t = [0.0; 3];

    VectorSubtract(g.level.intermission_origin.as_ptr(), (*podium).r.currentOrigin.as_ptr(), vec.as_mut_ptr());
    vectoangles(vec.as_ptr(), (*body).s.apos.trBase.as_mut_ptr());
    (*body).s.apos.trBase[PITCH] = 0.0;
    (*body).s.apos.trBase[ROLL] = 0.0;

    AngleVectors((*body).s.apos.trBase.as_ptr(), f.as_mut_ptr(), r.as_mut_ptr(), u.as_mut_ptr());
    VectorMA((*podium).r.currentOrigin.as_ptr(), *offset, f.as_ptr(), vec.as_mut_ptr());
    VectorMA(vec.as_ptr(), *offset.add(1), r.as_ptr(), vec.as_mut_ptr());
    VectorMA(vec.as_ptr(), *offset.add(2), u.as_ptr(), vec.as_mut_ptr());

    G_SetOrigin(body, vec.as_mut_ptr());
}

#[cfg_attr(missionpack, allow(dead_code))]
unsafe fn PodiumPlacementThink(podium: *mut gentity_t, g: &mut Game) {
    let mut vec: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];

    (*podium).nextthink = g.level.time.wrapping_add(100);

    AngleVectors(g.level.intermission_angle.as_ptr(), vec.as_mut_ptr(), null_mut(), null_mut());
    podium_origin(vec.as_ptr(), origin.as_mut_ptr(), g);
    origin[2] -= trap_Cvar_VariableIntegerValue(c"g_podiumDrop") as f32;
    G_SetOrigin(podium, origin.as_mut_ptr());

    // the C repeats this block for each of the three
    if !podium1.is_null() {
        place_on_podium(podium, podium1, addr_of!(offsetFirst) as *const vec_t, g);
    }

    if !podium2.is_null() {
        place_on_podium(podium, podium2, addr_of!(offsetSecond) as *const vec_t, g);
    }

    if !podium3.is_null() {
        place_on_podium(podium, podium3, addr_of!(offsetThird) as *const vec_t, g);
    }
}

#[cfg_attr(missionpack, allow(dead_code))]
unsafe fn SpawnPodium(g: &mut Game) -> *mut gentity_t {
    let podium: *mut gentity_t;
    let mut vec: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];

    podium = G_Spawn(g);
    if podium.is_null() {
        return null_mut();
    }

    (*podium).classname = c!("podium") as *mut c_char;
    (*podium).s.eType = ET_GENERAL;
    (*podium).s.number = podium.offset_from(addr_of_mut!(g_entities) as *mut gentity_t) as c_int;
    (*podium).clipmask = CONTENTS_SOLID;
    (*podium).r.contents = CONTENTS_SOLID;
    (*podium).s.modelindex = G_ModelIndex(SP_PODIUM_MODEL.as_ptr() as *mut c_char);

    AngleVectors(g.level.intermission_angle.as_ptr(), vec.as_mut_ptr(), null_mut(), null_mut());
    podium_origin(vec.as_ptr(), origin.as_mut_ptr(), g);
    origin[2] -= trap_Cvar_VariableIntegerValue(c"g_podiumDrop") as f32;
    G_SetOrigin(podium, origin.as_mut_ptr());

    VectorSubtract(g.level.intermission_origin.as_ptr(), (*podium).r.currentOrigin.as_ptr(), vec.as_mut_ptr());
    (*podium).s.apos.trBase[YAW] = vectoyaw(vec.as_ptr());
    trap_LinkEntity(&mut *podium);

    (*podium).think = Some(PodiumPlacementThink);
    (*podium).nextthink = g.level.time.wrapping_add(100);
    podium
}

/*
==================
SpawnModelsOnVictoryPads
==================
*/
#[cfg_attr(missionpack, allow(dead_code))]
pub unsafe fn SpawnModelsOnVictoryPads(g: &mut Game) {
    let mut player: *mut gentity_t;
    let podium: *mut gentity_t;
    let ents = addr_of_mut!(g_entities) as *mut gentity_t;
    let rank = |g: &Game, k: usize| {
        (*g.level.clients.offset(g.level.sortedClients[k] as isize)).ps.persistant[PERS_RANK as usize] & !RANK_TIED_FLAG
    };

    podium1 = null_mut();
    podium2 = null_mut();
    podium3 = null_mut();

    podium = SpawnPodium(g);

    player = SpawnModelOnVictoryPad(
        podium,
        addr_of_mut!(offsetFirst) as *mut vec_t,
        ents.offset(g.level.sortedClients[0] as isize),
        rank(g, 0), g
    );
    if !player.is_null() {
        (*player).nextthink = g.level.time.wrapping_add(2000);
        (*player).think = Some(CelebrateStart);
        podium1 = player;
    }

    player = SpawnModelOnVictoryPad(
        podium,
        addr_of_mut!(offsetSecond) as *mut vec_t,
        ents.offset(g.level.sortedClients[1] as isize),
        rank(g, 1), g
    );
    if !player.is_null() {
        podium2 = player;
    }

    if g.level.numNonSpectatorClients > 2 {
        player = SpawnModelOnVictoryPad(
            podium,
            addr_of_mut!(offsetThird) as *mut vec_t,
            ents.offset(g.level.sortedClients[2] as isize),
            rank(g, 2), g
        );
        if !player.is_null() {
            podium3 = player;
        }
    }
}

/*
===============
Svcmd_AbortPodium_f
===============
*/
pub unsafe fn Svcmd_AbortPodium_f(g: &mut Game) {
    if g_gametype.integer != GT_SINGLE_PLAYER {
        return;
    }

    if !podium1.is_null() {
        (*podium1).nextthink = g.level.time;
        (*podium1).think = Some(CelebrateStop);
    }
}
