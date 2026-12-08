//! g_client.c: client functions that don't happen every frame. The spawn
//! points (SelectSpawnPoint and friends), the body queue, and the client's
//! life cycle: ClientConnect, ClientUserinfoChanged, ClientBegin,
//! ClientSpawn and ClientDisconnect.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
//!
//! Found in the C:
//! - SelectRandomDeathmatchSpawnPoint stores every spawn point that would
//!   not telefrag in `spots[MAX_SPAWN_POINTS]` without a bound: a map with
//!   more than 128 of them overruns the array. Here the extra spots are
//!   not stored (the first 128 are the candidates).

use super::*;

#[inline(always)]
unsafe fn g_ent(n: c_int) -> *mut gentity_t {
    (addr_of_mut!(g_entities) as *mut gentity_t).offset(n as isize)
}

#[inline(always)]
unsafe fn ent_num(e: *const gentity_t) -> c_int {
    e.offset_from(addr_of!(g_entities) as *const gentity_t) as c_int
}

/// FOFS(classname)
const FOFS_classname: c_int = core::mem::offset_of!(gentity_t, classname) as c_int;

// g_client.c -- client functions that don't happen every frame

static mut playerMins: vec3_t = [-15.0, -15.0, -24.0];
static mut playerMaxs: vec3_t = [15.0, 15.0, 32.0];

/*QUAKED info_player_deathmatch (1 0 1) (-16 -16 -24) (16 16 32) initial
potential spawning position for deathmatch games.
The first time a player enters the game, they will be at an 'initial' spot.
Targets will be fired when someone spawns in on them.
"nobots" will prevent bots from using this spot.
"nohumans" will prevent non-bots from using this spot.
*/
#[no_mangle]
pub unsafe extern "C" fn SP_info_player_deathmatch(ent: *mut gentity_t) {
    let mut i: c_int = 0;

    G_SpawnInt(c!("nobots"), c!("0"), &mut i);
    if i != 0 {
        (*ent).flags |= FL_NO_BOTS;
    }
    G_SpawnInt(c!("nohumans"), c!("0"), &mut i);
    if i != 0 {
        (*ent).flags |= FL_NO_HUMANS;
    }
}

/*QUAKED info_player_start (1 0 0) (-16 -16 -24) (16 16 32)
equivelant to info_player_deathmatch
*/
#[no_mangle]
pub unsafe extern "C" fn SP_info_player_start(ent: *mut gentity_t) {
    (*ent).classname = c!("info_player_deathmatch") as *mut c_char;
    SP_info_player_deathmatch(ent);
}

/*QUAKED info_player_intermission (1 0 1) (-16 -16 -24) (16 16 32)
The intermission will be viewed from this point.  Target an info_notnull for the view direction.
*/
#[no_mangle]
pub unsafe extern "C" fn SP_info_player_intermission(_ent: *mut gentity_t) {}

/*
=======================================================================

  SelectSpawnPoint

=======================================================================
*/

/*
================
SpotWouldTelefrag

================
*/
#[no_mangle]
pub unsafe extern "C" fn SpotWouldTelefrag(spot: *mut gentity_t) -> qboolean {
    let mut i: c_int;
    let num: c_int;
    let mut touch: [c_int; MAX_GENTITIES as usize] = [0; MAX_GENTITIES as usize];
    let mut hit: *mut gentity_t;
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];

    VectorAdd((*spot).s.origin.as_ptr(), addr_of!(playerMins) as *const vec_t, mins.as_mut_ptr());
    VectorAdd((*spot).s.origin.as_ptr(), addr_of!(playerMaxs) as *const vec_t, maxs.as_mut_ptr());
    num = trap_EntitiesInBox(mins.as_ptr(), maxs.as_ptr(), touch.as_mut_ptr(), MAX_GENTITIES);

    i = 0;
    while i < num {
        hit = g_ent(touch[i as usize]);
        //if ( hit->client && hit->client->ps.stats[STAT_HEALTH] > 0 ) {
        if !(*hit).client.is_null() {
            return qtrue;
        }
        i += 1;
    }

    qfalse
}

/*
================
SelectNearestDeathmatchSpawnPoint

Find the spot that we DON'T want to use
================
*/
const MAX_SPAWN_POINTS: usize = 128;
#[no_mangle]
pub unsafe extern "C" fn SelectNearestDeathmatchSpawnPoint(from: *mut vec_t) -> *mut gentity_t {
    let mut spot: *mut gentity_t;
    let mut delta: vec3_t = [0.0; 3];
    let mut dist: f32;
    let mut nearestDist: f32;
    let mut nearestSpot: *mut gentity_t;

    nearestDist = 999999.0;
    nearestSpot = null_mut();
    spot = null_mut();

    loop {
        spot = G_Find(spot, FOFS_classname, c!("info_player_deathmatch"));
        if spot.is_null() {
            break;
        }

        VectorSubtract((*spot).s.origin.as_ptr(), from, delta.as_mut_ptr());
        dist = VectorLength(delta.as_ptr());
        if dist < nearestDist {
            nearestDist = dist;
            nearestSpot = spot;
        }
    }

    nearestSpot
}

/*
================
SelectRandomDeathmatchSpawnPoint

go to a random point that doesn't telefrag
================
*/
#[no_mangle]
pub unsafe extern "C" fn SelectRandomDeathmatchSpawnPoint() -> *mut gentity_t {
    let mut spot: *mut gentity_t;
    let mut count: c_int;
    let selection: c_int;
    let mut spots: [*mut gentity_t; MAX_SPAWN_POINTS] = [null_mut(); MAX_SPAWN_POINTS];

    count = 0;
    spot = null_mut();

    loop {
        spot = G_Find(spot, FOFS_classname, c!("info_player_deathmatch"));
        if spot.is_null() {
            break;
        }
        if SpotWouldTelefrag(spot) != 0 {
            continue;
        }
        if count as usize >= MAX_SPAWN_POINTS {
            // the C writes past spots[] here (see the module comment)
            continue;
        }
        spots[count as usize] = spot;
        count += 1;
    }

    if count == 0 {
        // no spots that won't telefrag
        return G_Find(null_mut(), FOFS_classname, c!("info_player_deathmatch"));
    }

    selection = rand() % count;
    spots[selection as usize]
}

/*
===========
SelectRandomFurthestSpawnPoint

Chooses a player start, deathmatch start, etc
============
*/
#[no_mangle]
pub unsafe extern "C" fn SelectRandomFurthestSpawnPoint(
    avoidPoint: *mut vec_t,
    origin: *mut vec_t,
    angles: *mut vec_t,
) -> *mut gentity_t {
    let mut spot: *mut gentity_t;
    let mut delta: vec3_t = [0.0; 3];
    let mut dist: f32;
    let mut list_dist: [f32; 64] = [0.0; 64];
    let mut list_spot: [*mut gentity_t; 64] = [null_mut(); 64];
    let mut numSpots: c_int;
    let rnd: c_int;
    let mut i: c_int;
    let mut j: c_int;

    numSpots = 0;
    spot = null_mut();

    loop {
        spot = G_Find(spot, FOFS_classname, c!("info_player_deathmatch"));
        if spot.is_null() {
            break;
        }
        if SpotWouldTelefrag(spot) != 0 {
            continue;
        }
        VectorSubtract((*spot).s.origin.as_ptr(), avoidPoint, delta.as_mut_ptr());
        dist = VectorLength(delta.as_ptr());
        i = 0;
        while i < numSpots {
            if dist > list_dist[i as usize] {
                if numSpots >= 64 {
                    numSpots = 64 - 1;
                }
                j = numSpots;
                while j > i {
                    list_dist[j as usize] = list_dist[(j - 1) as usize];
                    list_spot[j as usize] = list_spot[(j - 1) as usize];
                    j -= 1;
                }
                list_dist[i as usize] = dist;
                list_spot[i as usize] = spot;
                numSpots += 1;
                if numSpots > 64 {
                    numSpots = 64;
                }
                break;
            }
            i += 1;
        }
        if i >= numSpots && numSpots < 64 {
            list_dist[numSpots as usize] = dist;
            list_spot[numSpots as usize] = spot;
            numSpots += 1;
        }
    }
    if numSpots == 0 {
        spot = G_Find(null_mut(), FOFS_classname, c!("info_player_deathmatch"));
        if spot.is_null() {
            G_Error(c!("Couldn't find a spawn point"));
        }
        VectorCopy((*spot).s.origin.as_ptr(), origin);
        *origin.add(2) += 9.0;
        VectorCopy((*spot).s.angles.as_ptr(), angles);
        return spot;
    }

    // select a random spot from the spawn points furthest away
    rnd = c_ftoi(random() * (numSpots / 2) as f32);

    VectorCopy((*list_spot[rnd as usize]).s.origin.as_ptr(), origin);
    *origin.add(2) += 9.0;
    VectorCopy((*list_spot[rnd as usize]).s.angles.as_ptr(), angles);

    list_spot[rnd as usize]
}

/*
===========
SelectSpawnPoint

Chooses a player start, deathmatch start, etc
============
*/
#[no_mangle]
pub unsafe extern "C" fn SelectSpawnPoint(avoidPoint: *mut vec_t, origin: *mut vec_t, angles: *mut vec_t) -> *mut gentity_t {
    SelectRandomFurthestSpawnPoint(avoidPoint, origin, angles)

    /*
    gentity_t	*spot;
    gentity_t	*nearestSpot;

    nearestSpot = SelectNearestDeathmatchSpawnPoint( avoidPoint );

    spot = SelectRandomDeathmatchSpawnPoint ( );
    if ( spot == nearestSpot ) {
        // roll again if it would be real close to point of death
        spot = SelectRandomDeathmatchSpawnPoint ( );
        if ( spot == nearestSpot ) {
            // last try
            spot = SelectRandomDeathmatchSpawnPoint ( );
        }
    }

    // find a single player start spot
    if (!spot) {
        G_Error( "Couldn't find a spawn point" );
    }

    VectorCopy (spot->s.origin, origin);
    origin[2] += 9;
    VectorCopy (spot->s.angles, angles);

    return spot;
    */
}

/*
===========
SelectInitialSpawnPoint

Try to find a spawn point marked 'initial', otherwise
use normal spawn selection.
============
*/
#[no_mangle]
pub unsafe extern "C" fn SelectInitialSpawnPoint(origin: *mut vec_t, angles: *mut vec_t) -> *mut gentity_t {
    let mut spot: *mut gentity_t;

    spot = null_mut();
    loop {
        spot = G_Find(spot, FOFS_classname, c!("info_player_deathmatch"));
        if spot.is_null() {
            break;
        }
        if (*spot).spawnflags & 1 != 0 {
            break;
        }
    }

    if spot.is_null() || SpotWouldTelefrag(spot) != 0 {
        return SelectSpawnPoint(addr_of_mut!(vec3_origin) as *mut vec_t, origin, angles);
    }

    VectorCopy((*spot).s.origin.as_ptr(), origin);
    *origin.add(2) += 9.0;
    VectorCopy((*spot).s.angles.as_ptr(), angles);

    spot
}

/*
===========
SelectSpectatorSpawnPoint

============
*/
#[no_mangle]
pub unsafe extern "C" fn SelectSpectatorSpawnPoint(origin: *mut vec_t, angles: *mut vec_t) -> *mut gentity_t {
    FindIntermissionPoint();

    VectorCopy(level.intermission_origin.as_ptr(), origin);
    VectorCopy(level.intermission_angle.as_ptr(), angles);

    null_mut()
}

/*
=======================================================================

BODYQUE

=======================================================================
*/

/*
===============
InitBodyQue
===============
*/
#[no_mangle]
pub unsafe extern "C" fn InitBodyQue() {
    let mut i: c_int;
    let mut ent: *mut gentity_t;

    level.bodyQueIndex = 0;
    i = 0;
    while i < BODY_QUEUE_SIZE {
        ent = G_Spawn();
        (*ent).classname = c!("bodyque") as *mut c_char;
        (*ent).neverFree = qtrue;
        level.bodyQue[i as usize] = ent;
        i += 1;
    }
}

/*
=============
BodySink

After sitting around for five seconds, fall into the ground and dissapear
=============
*/
#[no_mangle]
pub unsafe extern "C" fn BodySink(ent: *mut gentity_t) {
    if level.time.wrapping_sub((*ent).timestamp) > 6500 {
        // the body ques are never actually freed, they are just unlinked
        trap_UnlinkEntity(ent);
        (*ent).physicsObject = qfalse;
        return;
    }
    (*ent).nextthink = level.time.wrapping_add(100);
    (*ent).s.pos.trBase[2] -= 1.0;
}

/*
=============
CopyToBodyQue

A player is respawning, so make an entity that looks
just like the existing corpse to leave behind.
=============
*/
#[no_mangle]
pub unsafe extern "C" fn CopyToBodyQue(ent: *mut gentity_t) {
    #[cfg(missionpack)]
    let mut e: *mut gentity_t;
    #[cfg(missionpack)]
    let mut i: c_int;
    let body: *mut gentity_t;
    let contents: c_int;

    trap_UnlinkEntity(ent);

    // if client is in a nodrop area, don't leave the body
    contents = trap_PointContents((*ent).s.origin.as_ptr(), -1);
    if contents & (CONTENTS_NODROP as c_int) != 0 {
        return;
    }

    // grab a body que and cycle to the next one
    body = level.bodyQue[level.bodyQueIndex as usize];
    level.bodyQueIndex = (level.bodyQueIndex + 1) % BODY_QUEUE_SIZE;

    trap_UnlinkEntity(body);

    (*body).s = (*ent).s;
    (*body).s.eFlags = EF_DEAD; // clear EF_TALK, etc
    #[cfg(missionpack)]
    {
        if (*ent).s.eFlags & EF_KAMIKAZE != 0 {
            (*body).s.eFlags |= EF_KAMIKAZE;

            // check if there is a kamikaze timer around for this owner
            i = 0;
            while i < MAX_GENTITIES {
                e = g_ent(i);
                i += 1;
                if (*e).inuse == 0 {
                    continue;
                }
                if (*e).activator != ent {
                    continue;
                }
                if strcmp((*e).classname, c!("kamikaze timer")) != 0 {
                    continue;
                }
                (*e).activator = body;
                break;
            }
        }
    }
    (*body).s.powerups = 0; // clear powerups
    (*body).s.loopSound = 0; // clear lava burning
    (*body).s.number = ent_num(body);
    (*body).timestamp = level.time;
    (*body).physicsObject = qtrue;
    (*body).physicsBounce = 0.0; // don't bounce
    if (*body).s.groundEntityNum == ENTITYNUM_NONE {
        (*body).s.pos.trType = TR_GRAVITY;
        (*body).s.pos.trTime = level.time;
        VectorCopy((*(*ent).client).ps.velocity.as_ptr(), (*body).s.pos.trDelta.as_mut_ptr());
    } else {
        (*body).s.pos.trType = TR_STATIONARY;
    }
    (*body).s.event = 0;

    // change the animation to the last-frame only, so the sequence
    // doesn't repeat anew for the body
    match (*body).s.legsAnim & !ANIM_TOGGLEBIT {
        BOTH_DEATH1 | BOTH_DEAD1 => {
            (*body).s.legsAnim = BOTH_DEAD1;
            (*body).s.torsoAnim = (*body).s.legsAnim;
        }
        BOTH_DEATH2 | BOTH_DEAD2 => {
            (*body).s.legsAnim = BOTH_DEAD2;
            (*body).s.torsoAnim = (*body).s.legsAnim;
        }
        _ => {
            // BOTH_DEATH3, BOTH_DEAD3 and the rest
            (*body).s.legsAnim = BOTH_DEAD3;
            (*body).s.torsoAnim = (*body).s.legsAnim;
        }
    }

    (*body).r.svFlags = (*ent).r.svFlags;
    VectorCopy((*ent).r.mins.as_ptr(), (*body).r.mins.as_mut_ptr());
    VectorCopy((*ent).r.maxs.as_ptr(), (*body).r.maxs.as_mut_ptr());
    VectorCopy((*ent).r.absmin.as_ptr(), (*body).r.absmin.as_mut_ptr());
    VectorCopy((*ent).r.absmax.as_ptr(), (*body).r.absmax.as_mut_ptr());

    (*body).clipmask = CONTENTS_SOLID | CONTENTS_PLAYERCLIP;
    (*body).r.contents = CONTENTS_CORPSE;
    (*body).r.ownerNum = (*ent).s.number;

    (*body).nextthink = level.time.wrapping_add(5000);
    (*body).think = Some(BodySink);

    (*body).die = Some(body_die);

    // don't take more damage if already gibbed
    if (*ent).health <= GIB_HEALTH {
        (*body).takedamage = qfalse;
    } else {
        (*body).takedamage = qtrue;
    }

    VectorCopy((*body).s.pos.trBase.as_ptr(), (*body).r.currentOrigin.as_mut_ptr());
    trap_LinkEntity(body);
}

//======================================================================

/*
==================
SetClientViewAngle

==================
*/
#[no_mangle]
pub unsafe extern "C" fn SetClientViewAngle(ent: *mut gentity_t, angle: *mut vec_t) {
    let mut i: c_int;

    // set the delta angle
    i = 0;
    while i < 3 {
        let cmdAngle: c_int;

        cmdAngle = ANGLE2SHORT(*angle.offset(i as isize));
        (*(*ent).client).ps.delta_angles[i as usize] =
            cmdAngle.wrapping_sub((*(*ent).client).pers.cmd.angles[i as usize]);
        i += 1;
    }
    VectorCopy(angle, (*ent).s.angles.as_mut_ptr());
    VectorCopy((*ent).s.angles.as_ptr(), (*(*ent).client).ps.viewangles.as_mut_ptr());
}

/*
================
respawn
================
*/
#[no_mangle]
pub unsafe extern "C" fn respawn(ent: *mut gentity_t) {
    let tent: *mut gentity_t;

    CopyToBodyQue(ent);
    ClientSpawn(ent);

    // add a teleportation effect
    tent = G_TempEntity((*(*ent).client).ps.origin.as_mut_ptr(), EV_PLAYER_TELEPORT_IN);
    (*tent).s.clientNum = (*ent).s.clientNum;
}

/*
================
TeamCount

Returns number of players on a team
================
*/
#[no_mangle]
pub unsafe extern "C" fn TeamCount(ignoreClientNum: c_int, team: c_int) -> team_t {
    let mut count: c_int = 0;

    for i in 0..level.maxclients {
        if i == ignoreClientNum {
            continue;
        }
        if (*level.clients.offset(i as isize)).pers.connected == CON_DISCONNECTED {
            continue;
        }
        if (*level.clients.offset(i as isize)).sess.sessionTeam == team {
            count += 1;
        }
    }

    count
}

/*
================
TeamLeader

Returns the client number of the team leader
================
*/
#[no_mangle]
pub unsafe extern "C" fn TeamLeader(team: c_int) -> c_int {
    for i in 0..level.maxclients {
        if (*level.clients.offset(i as isize)).pers.connected == CON_DISCONNECTED {
            continue;
        }
        if (*level.clients.offset(i as isize)).sess.sessionTeam == team {
            if (*level.clients.offset(i as isize)).sess.teamLeader != 0 {
                return i;
            }
        }
    }

    -1
}

/*
================
PickTeam

================
*/
#[no_mangle]
pub unsafe extern "C" fn PickTeam(ignoreClientNum: c_int) -> team_t {
    let mut counts: [c_int; TEAM_NUM_TEAMS as usize] = [0; TEAM_NUM_TEAMS as usize];

    counts[TEAM_BLUE as usize] = TeamCount(ignoreClientNum, TEAM_BLUE);
    counts[TEAM_RED as usize] = TeamCount(ignoreClientNum, TEAM_RED);

    if counts[TEAM_BLUE as usize] > counts[TEAM_RED as usize] {
        return TEAM_RED;
    }
    if counts[TEAM_RED as usize] > counts[TEAM_BLUE as usize] {
        return TEAM_BLUE;
    }
    // equal team count, so join the team with the lowest score
    if level.teamScores[TEAM_BLUE as usize] > level.teamScores[TEAM_RED as usize] {
        return TEAM_RED;
    }
    TEAM_BLUE
}

/*
===========
ForceClientSkin

Forces a client's skin (for teamplay)
===========
*/
/*
static void ForceClientSkin( gclient_t *client, char *model, const char *skin ) {
    char *p;

    if ((p = Q_strrchr(model, '/')) != 0) {
        *p = 0;
    }

    Q_strcat(model, MAX_QPATH, "/");
    Q_strcat(model, MAX_QPATH, skin);
}
*/

/*
===========
ClientCheckName
============
*/
unsafe fn ClientCleanName(mut in_: *const c_char, mut out: *mut c_char, mut outSize: c_int) {
    let mut len: c_int;
    let mut colorlessLen: c_int;
    let mut ch: c_char;
    let p: *mut c_char;
    let mut spaces: c_int;

    //save room for trailing null byte
    outSize -= 1;

    len = 0;
    colorlessLen = 0;
    p = out;
    *p = 0;
    spaces = 0;

    loop {
        ch = *in_;
        in_ = in_.add(1);
        if ch == 0 {
            break;
        }

        // don't allow leading spaces
        if *p == 0 && ch == b' ' as c_char {
            continue;
        }

        // check colors
        if ch == Q_COLOR_ESCAPE {
            // solo trailing carat is not a color prefix
            if *in_ == 0 {
                break;
            }

            // don't allow black in a name, period
            if ColorIndex(*in_ as c_int) == 0 {
                in_ = in_.add(1);
                continue;
            }

            // make sure room in dest for both chars
            if len > outSize - 2 {
                break;
            }

            *out = ch;
            out = out.add(1);
            *out = *in_;
            out = out.add(1);
            in_ = in_.add(1);
            len += 2;
            continue;
        }

        // don't allow too many consecutive spaces
        if ch == b' ' as c_char {
            spaces += 1;
            if spaces > 3 {
                continue;
            }
        } else {
            spaces = 0;
        }

        if len > outSize - 1 {
            break;
        }

        *out = ch;
        out = out.add(1);
        colorlessLen += 1;
        len += 1;
    }
    *out = 0;

    // don't allow empty names
    if *p == 0 || colorlessLen == 0 {
        Q_strncpyz(p, c!("UnnamedPlayer"), outSize);
    }
}

/*
===========
ClientUserInfoChanged

Called from ClientConnect when the player first connects and
directly by the server system when the player updates a userinfo variable.

The game can override any of the settings and call trap_SetUserinfo
if desired.
============
*/
#[no_mangle]
pub unsafe extern "C" fn ClientUserinfoChanged(clientNum: c_int) {
    let ent: *mut gentity_t;
    let teamTask: c_int;
    let teamLeader: c_int;
    let team: c_int;
    let health: c_int;
    let mut s: *mut c_char;
    let mut model: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut headModel: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut oldname: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];
    let client: *mut gclient_t;
    let mut c1: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];
    let mut c2: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];
    let mut redTeam: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];
    let mut blueTeam: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];
    let mut userinfo: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];
    let userinfo_p = userinfo.as_mut_ptr();

    ent = g_ent(clientNum);
    client = (*ent).client;

    trap_GetUserinfo(clientNum, userinfo_p, size_of_val(&userinfo) as c_int);

    // check for malformed or illegal info strings
    if Info_Validate(userinfo_p) == 0 {
        strcpy(userinfo_p, c!("\\name\\badinfo"));
    }

    // check for local client
    s = Info_ValueForKey(userinfo_p, c!("ip"));
    if strcmp(s, c!("localhost")) == 0 {
        (*client).pers.localClient = qtrue;
    }

    // check the item prediction
    s = Info_ValueForKey(userinfo_p, c!("cg_predictItems"));
    if atoi(s) == 0 {
        (*client).pers.predictItemPickup = qfalse;
    } else {
        (*client).pers.predictItemPickup = qtrue;
    }

    // set name
    Q_strncpyz(oldname.as_mut_ptr(), (*client).pers.netname.as_ptr(), size_of_val(&oldname) as c_int);
    s = Info_ValueForKey(userinfo_p, c!("name"));
    ClientCleanName(s, (*client).pers.netname.as_mut_ptr(), size_of_val(&(*client).pers.netname) as c_int);

    if (*client).sess.sessionTeam == TEAM_SPECTATOR {
        if (*client).sess.spectatorState == SPECTATOR_SCOREBOARD {
            Q_strncpyz(
                (*client).pers.netname.as_mut_ptr(),
                c!("scoreboard"),
                size_of_val(&(*client).pers.netname) as c_int,
            );
        }
    }

    if (*client).pers.connected == CON_CONNECTED {
        if strcmp(oldname.as_ptr(), (*client).pers.netname.as_ptr()) != 0 {
            trap_SendServerCommand(
                -1,
                va(c!("print \"%s^7 renamed to %s\n\""), oldname.as_ptr(), (*client).pers.netname.as_ptr()),
            );
        }
    }

    // set max health
    #[cfg(missionpack)]
    {
        if (*client).ps.powerups[PW_GUARD as usize] != 0 {
            (*client).pers.maxHealth = 200;
        } else {
            health = atoi(Info_ValueForKey(userinfo_p, c!("handicap")));
            (*client).pers.maxHealth = health;
            if (*client).pers.maxHealth < 1 || (*client).pers.maxHealth > 100 {
                (*client).pers.maxHealth = 100;
            }
        }
    }
    #[cfg(not(missionpack))]
    {
        health = atoi(Info_ValueForKey(userinfo_p, c!("handicap")));
        (*client).pers.maxHealth = health;
        if (*client).pers.maxHealth < 1 || (*client).pers.maxHealth > 100 {
            (*client).pers.maxHealth = 100;
        }
    }
    (*client).ps.stats[STAT_MAX_HEALTH as usize] = (*client).pers.maxHealth;

    // set model
    if g_gametype.integer >= GT_TEAM {
        Q_strncpyz(model.as_mut_ptr(), Info_ValueForKey(userinfo_p, c!("team_model")), size_of_val(&model) as c_int);
        Q_strncpyz(
            headModel.as_mut_ptr(),
            Info_ValueForKey(userinfo_p, c!("team_headmodel")),
            size_of_val(&headModel) as c_int,
        );
    } else {
        Q_strncpyz(model.as_mut_ptr(), Info_ValueForKey(userinfo_p, c!("model")), size_of_val(&model) as c_int);
        Q_strncpyz(
            headModel.as_mut_ptr(),
            Info_ValueForKey(userinfo_p, c!("headmodel")),
            size_of_val(&headModel) as c_int,
        );
    }

    // bots set their team a few frames later
    if g_gametype.integer >= GT_TEAM && (*g_ent(clientNum)).r.svFlags & SVF_BOT != 0 {
        s = Info_ValueForKey(userinfo_p, c!("team"));
        if Q_stricmp(s, c!("red")) == 0 || Q_stricmp(s, c!("r")) == 0 {
            team = TEAM_RED;
        } else if Q_stricmp(s, c!("blue")) == 0 || Q_stricmp(s, c!("b")) == 0 {
            team = TEAM_BLUE;
        } else {
            // pick the team with the least number of players
            team = PickTeam(clientNum);
        }
    } else {
        team = (*client).sess.sessionTeam;
    }

    /*	NOTE: all client side now

    // team
    switch( team ) {
    case TEAM_RED:
        ForceClientSkin(client, model, "red");
//		ForceClientSkin(client, headModel, "red");
        break;
    case TEAM_BLUE:
        ForceClientSkin(client, model, "blue");
//		ForceClientSkin(client, headModel, "blue");
        break;
    }
    // don't ever use a default skin in teamplay, it would just waste memory
    // however bots will always join a team but they spawn in as spectator
    if ( g_gametype.integer >= GT_TEAM && team == TEAM_SPECTATOR) {
        ForceClientSkin(client, model, "red");
//		ForceClientSkin(client, headModel, "red");
    }
*/

    #[cfg(missionpack)]
    {
        if g_gametype.integer >= GT_TEAM {
            (*client).pers.teamInfo = qtrue;
        } else {
            s = Info_ValueForKey(userinfo_p, c!("teamoverlay"));
            if *s == 0 || atoi(s) != 0 {
                (*client).pers.teamInfo = qtrue;
            } else {
                (*client).pers.teamInfo = qfalse;
            }
        }
    }
    #[cfg(not(missionpack))]
    {
        // teamInfo
        s = Info_ValueForKey(userinfo_p, c!("teamoverlay"));
        if *s == 0 || atoi(s) != 0 {
            (*client).pers.teamInfo = qtrue;
        } else {
            (*client).pers.teamInfo = qfalse;
        }
    }
    /*
    s = Info_ValueForKey( userinfo, "cg_pmove_fixed" );
    if ( !*s || atoi( s ) == 0 ) {
        client->pers.pmoveFixed = qfalse;
    }
    else {
        client->pers.pmoveFixed = qtrue;
    }
    */

    // team task (0 = none, 1 = offence, 2 = defence)
    teamTask = atoi(Info_ValueForKey(userinfo_p, c!("teamtask")));
    // team Leader (1 = leader, 0 is normal player)
    teamLeader = (*client).sess.teamLeader;

    // colors
    strcpy(c1.as_mut_ptr(), Info_ValueForKey(userinfo_p, c!("color1")));
    strcpy(c2.as_mut_ptr(), Info_ValueForKey(userinfo_p, c!("color2")));

    strcpy(redTeam.as_mut_ptr(), Info_ValueForKey(userinfo_p, c!("g_redteam")));
    strcpy(blueTeam.as_mut_ptr(), Info_ValueForKey(userinfo_p, c!("g_blueteam")));

    // send over a subset of the userinfo keys so other clients can
    // print scoreboards, display models, and play custom sounds
    if (*ent).r.svFlags & SVF_BOT != 0 {
        s = va(
            c!("n\\%s\\t\\%i\\model\\%s\\hmodel\\%s\\c1\\%s\\c2\\%s\\hc\\%i\\w\\%i\\l\\%i\\skill\\%s\\tt\\%d\\tl\\%d"),
            (*client).pers.netname.as_ptr(),
            team,
            model.as_ptr(),
            headModel.as_ptr(),
            c1.as_ptr(),
            c2.as_ptr(),
            (*client).pers.maxHealth,
            (*client).sess.wins,
            (*client).sess.losses,
            Info_ValueForKey(userinfo_p, c!("skill")),
            teamTask,
            teamLeader,
        );
    } else {
        s = va(
            c!("n\\%s\\t\\%i\\model\\%s\\hmodel\\%s\\g_redteam\\%s\\g_blueteam\\%s\\c1\\%s\\c2\\%s\\hc\\%i\\w\\%i\\l\\%i\\tt\\%d\\tl\\%d"),
            (*client).pers.netname.as_ptr(),
            (*client).sess.sessionTeam,
            model.as_ptr(),
            headModel.as_ptr(),
            redTeam.as_ptr(),
            blueTeam.as_ptr(),
            c1.as_ptr(),
            c2.as_ptr(),
            (*client).pers.maxHealth,
            (*client).sess.wins,
            (*client).sess.losses,
            teamTask,
            teamLeader,
        );
    }

    trap_SetConfigstring(CS_PLAYERS + clientNum, s);

    // this is not the userinfo, more like the configstring actually
    G_LogPrintf(c!("ClientUserinfoChanged: %i %s\n"), clientNum, s);
}

/*
===========
ClientConnect

Called when a player begins connecting to the server.
Called again for every map change or tournement restart.

The session information will be valid after exit.

Return NULL if the client should be allowed, otherwise return
a string with the reason for denial.

Otherwise, the client will be sent the current gamestate
and will eventually get to ClientBegin.

firstTime will be qtrue the very first time a client connects
to the server machine, but qfalse on map changes and tournement
restarts.
============
*/
#[no_mangle]
pub unsafe extern "C" fn ClientConnect(clientNum: c_int, firstTime: qboolean, isBot: qboolean) -> *mut c_char {
    let mut value: *mut c_char;
    //	char		*areabits;
    let client: *mut gclient_t;
    let mut userinfo: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];
    let ent: *mut gentity_t;

    ent = g_ent(clientNum);

    trap_GetUserinfo(clientNum, userinfo.as_mut_ptr(), size_of_val(&userinfo) as c_int);

    // IP filtering
    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=500
    // recommanding PB based IP / GUID banning, the builtin system is pretty limited
    // check to see if they are on the banned IP list
    value = Info_ValueForKey(userinfo.as_ptr(), c!("ip"));
    if G_FilterPacket(value) != 0 {
        return c!("You are banned from this server.") as *mut c_char;
    }

    // we don't check password for bots and local client
    // NOTE: local client <-> "ip" "localhost"
    //   this means this client is not running in our current process
    if ((*ent).r.svFlags & SVF_BOT) == 0 && strcmp(value, c!("localhost")) != 0 {
        // check for a password
        value = Info_ValueForKey(userinfo.as_ptr(), c!("password"));
        if g_password.string[0] != 0
            && Q_stricmp(g_password.string.as_ptr(), c!("none")) != 0
            && strcmp(g_password.string.as_ptr(), value) != 0
        {
            return c!("Invalid password") as *mut c_char;
        }
    }

    // they can connect
    (*ent).client = level.clients.offset(clientNum as isize);
    client = (*ent).client;

    //	areabits = client->areabits;

    memset(client as *mut c_void, 0, size_of::<gclient_t>());

    (*client).pers.connected = CON_CONNECTING;

    // read or initialize the session data
    if firstTime != 0 || level.newSession != 0 {
        G_InitSessionData(client, userinfo.as_mut_ptr());
    }
    G_ReadSessionData(client);

    if isBot != 0 {
        (*ent).r.svFlags |= SVF_BOT;
        (*ent).inuse = qtrue;
        if G_BotConnect(clientNum, (firstTime == 0) as qboolean) == 0 {
            return c!("BotConnectfailed") as *mut c_char;
        }
    }

    // get and distribute relevent paramters
    G_LogPrintf(c!("ClientConnect: %i\n"), clientNum);
    ClientUserinfoChanged(clientNum);

    // don't do the "xxx connected" messages if they were caried over from previous level
    if firstTime != 0 {
        trap_SendServerCommand(-1, va(c!("print \"%s^7 connected\n\""), (*client).pers.netname.as_ptr()));
    }

    if g_gametype.integer >= GT_TEAM && (*client).sess.sessionTeam != TEAM_SPECTATOR {
        BroadcastTeamChange(client, -1);
    }

    // count current clients and rank for scoreboard
    CalculateRanks();

    // for statistics
    //	client->areabits = areabits;
    //	if ( !client->areabits )
    //		client->areabits = G_Alloc( (trap_AAS_PointReachabilityAreaIndex( NULL ) + 7) / 8 );

    null_mut()
}

/*
===========
ClientBegin

called when a client has finished connecting, and is ready
to be placed into the level.  This will happen every level load,
and on transition between teams, but doesn't happen on respawns
============
*/
#[no_mangle]
pub unsafe extern "C" fn ClientBegin(clientNum: c_int) {
    let ent: *mut gentity_t;
    let client: *mut gclient_t;
    let tent: *mut gentity_t;
    let flags: c_int;

    ent = g_ent(clientNum);

    client = level.clients.offset(clientNum as isize);

    if (*ent).r.linked != 0 {
        trap_UnlinkEntity(ent);
    }
    G_InitGentity(ent);
    (*ent).touch = None;
    (*ent).pain = None;
    (*ent).client = client;

    (*client).pers.connected = CON_CONNECTED;
    (*client).pers.enterTime = level.time;
    (*client).pers.teamState.state = TEAM_BEGIN;

    // save eflags around this, because changing teams will
    // cause this to happen with a valid entity, and we
    // want to make sure the teleport bit is set right
    // so the viewpoint doesn't interpolate through the
    // world to the new position
    flags = (*client).ps.eFlags;
    memset(addr_of_mut!((*client).ps) as *mut c_void, 0, size_of::<playerState_t>());
    (*client).ps.eFlags = flags;

    // locate ent at a spawn point
    ClientSpawn(ent);

    if (*client).sess.sessionTeam != TEAM_SPECTATOR {
        // send event
        tent = G_TempEntity((*(*ent).client).ps.origin.as_mut_ptr(), EV_PLAYER_TELEPORT_IN);
        (*tent).s.clientNum = (*ent).s.clientNum;

        if g_gametype.integer != GT_TOURNAMENT {
            trap_SendServerCommand(-1, va(c!("print \"%s^7 entered the game\n\""), (*client).pers.netname.as_ptr()));
        }
    }
    G_LogPrintf(c!("ClientBegin: %i\n"), clientNum);

    // count current clients and rank for scoreboard
    CalculateRanks();
}

/*
===========
ClientSpawn

Called every time a client is placed fresh in the world:
after the first ClientBegin, and after each respawn
Initializes all non-persistant parts of playerState
============
*/
#[no_mangle]
pub unsafe extern "C" fn ClientSpawn(ent: *mut gentity_t) {
    let index: c_int;
    let mut spawn_origin: vec3_t = [0.0; 3];
    let mut spawn_angles: vec3_t = [0.0; 3];
    let client: *mut gclient_t;
    let mut i: c_int;
    let saved: clientPersistant_t;
    let savedSess: clientSession_t;
    let mut persistant: [c_int; MAX_PERSISTANT as usize] = [0; MAX_PERSISTANT as usize];
    let mut spawnPoint: *mut gentity_t;
    let mut flags: c_int;
    let savedPing: c_int;
    //	char	*savedAreaBits;
    let accuracy_hits: c_int;
    let accuracy_shots: c_int;
    let eventSequence: c_int;
    let mut userinfo: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];

    index = ent_num(ent);
    client = (*ent).client;

    // find a spawn point
    // do it before setting health back up, so farthest
    // ranging doesn't count this client
    if (*client).sess.sessionTeam == TEAM_SPECTATOR {
        spawnPoint = SelectSpectatorSpawnPoint(spawn_origin.as_mut_ptr(), spawn_angles.as_mut_ptr());
    } else if g_gametype.integer >= GT_CTF {
        // all base oriented team games use the CTF spawn points
        spawnPoint = SelectCTFSpawnPoint(
            (*client).sess.sessionTeam,
            (*client).pers.teamState.state,
            spawn_origin.as_mut_ptr(),
            spawn_angles.as_mut_ptr(),
        );
    } else {
        loop {
            // the first spawn should be at a good looking spot
            if (*client).pers.initialSpawn == 0 && (*client).pers.localClient != 0 {
                (*client).pers.initialSpawn = qtrue;
                spawnPoint = SelectInitialSpawnPoint(spawn_origin.as_mut_ptr(), spawn_angles.as_mut_ptr());
            } else {
                // don't spawn near existing origin if possible
                spawnPoint = SelectSpawnPoint(
                    (*client).ps.origin.as_mut_ptr(),
                    spawn_origin.as_mut_ptr(),
                    spawn_angles.as_mut_ptr(),
                );
            }

            // Tim needs to prevent bots from spawning at the initial point
            // on q3dm0...
            if ((*spawnPoint).flags & FL_NO_BOTS) != 0 && ((*ent).r.svFlags & SVF_BOT) != 0 {
                continue; // try again
            }
            // just to be symetric, we have a nohumans option...
            if ((*spawnPoint).flags & FL_NO_HUMANS) != 0 && ((*ent).r.svFlags & SVF_BOT) == 0 {
                continue; // try again
            }

            break;
        }
    }
    (*client).pers.teamState.state = TEAM_ACTIVE;

    // always clear the kamikaze flag
    (*ent).s.eFlags &= !EF_KAMIKAZE;

    // toggle the teleport bit so the client knows to not lerp
    // and never clear the voted flag
    flags = (*(*ent).client).ps.eFlags & (EF_TELEPORT_BIT | EF_VOTED | EF_TEAMVOTED);
    flags ^= EF_TELEPORT_BIT;

    // clear everything but the persistant data

    saved = (*client).pers;
    savedSess = (*client).sess;
    savedPing = (*client).ps.ping;
    //	savedAreaBits = client->areabits;
    accuracy_hits = (*client).accuracy_hits;
    accuracy_shots = (*client).accuracy_shots;
    i = 0;
    while i < MAX_PERSISTANT {
        persistant[i as usize] = (*client).ps.persistant[i as usize];
        i += 1;
    }
    eventSequence = (*client).ps.eventSequence;

    memset(client as *mut c_void, 0, size_of::<gclient_t>()); // bk FIXME: Com_Memset?

    (*client).pers = saved;
    (*client).sess = savedSess;
    (*client).ps.ping = savedPing;
    //	client->areabits = savedAreaBits;
    (*client).accuracy_hits = accuracy_hits;
    (*client).accuracy_shots = accuracy_shots;
    (*client).lastkilled_client = -1;

    i = 0;
    while i < MAX_PERSISTANT {
        (*client).ps.persistant[i as usize] = persistant[i as usize];
        i += 1;
    }
    (*client).ps.eventSequence = eventSequence;
    // increment the spawncount so the client will detect the respawn
    (*client).ps.persistant[PERS_SPAWN_COUNT as usize] = (*client).ps.persistant[PERS_SPAWN_COUNT as usize].wrapping_add(1);
    (*client).ps.persistant[PERS_TEAM as usize] = (*client).sess.sessionTeam;

    (*client).airOutTime = level.time.wrapping_add(12000);

    trap_GetUserinfo(index, userinfo.as_mut_ptr(), size_of_val(&userinfo) as c_int);
    // set max health
    (*client).pers.maxHealth = atoi(Info_ValueForKey(userinfo.as_ptr(), c!("handicap")));
    if (*client).pers.maxHealth < 1 || (*client).pers.maxHealth > 100 {
        (*client).pers.maxHealth = 100;
    }
    // clear entity values
    (*client).ps.stats[STAT_MAX_HEALTH as usize] = (*client).pers.maxHealth;
    (*client).ps.eFlags = flags;

    (*ent).s.groundEntityNum = ENTITYNUM_NONE;
    (*ent).client = level.clients.offset(index as isize);
    (*ent).takedamage = qtrue;
    (*ent).inuse = qtrue;
    (*ent).classname = c!("player") as *mut c_char;
    (*ent).r.contents = CONTENTS_BODY;
    (*ent).clipmask = MASK_PLAYERSOLID;
    (*ent).die = Some(player_die);
    (*ent).waterlevel = 0;
    (*ent).watertype = 0;
    (*ent).flags = 0;

    VectorCopy(addr_of!(playerMins) as *const vec_t, (*ent).r.mins.as_mut_ptr());
    VectorCopy(addr_of!(playerMaxs) as *const vec_t, (*ent).r.maxs.as_mut_ptr());

    (*client).ps.clientNum = index;

    (*client).ps.stats[STAT_WEAPONS as usize] = 1 << WP_MACHINEGUN;
    if g_gametype.integer == GT_TEAM {
        (*client).ps.ammo[WP_MACHINEGUN as usize] = 50;
    } else {
        (*client).ps.ammo[WP_MACHINEGUN as usize] = 100;
    }

    (*client).ps.stats[STAT_WEAPONS as usize] |= 1 << WP_GAUNTLET;
    (*client).ps.ammo[WP_GAUNTLET as usize] = -1;
    (*client).ps.ammo[WP_GRAPPLING_HOOK as usize] = -1;

    // health will count down towards max_health
    (*client).ps.stats[STAT_HEALTH as usize] = (*client).ps.stats[STAT_MAX_HEALTH as usize].wrapping_add(25);
    (*ent).health = (*client).ps.stats[STAT_HEALTH as usize];

    G_SetOrigin(ent, spawn_origin.as_mut_ptr());
    VectorCopy(spawn_origin.as_ptr(), (*client).ps.origin.as_mut_ptr());

    // the respawned flag will be cleared after the attack and jump keys come up
    (*client).ps.pm_flags |= PMF_RESPAWNED;

    trap_GetUsercmd(client.offset_from(level.clients) as c_int, &mut (*(*ent).client).pers.cmd);
    SetClientViewAngle(ent, spawn_angles.as_mut_ptr());

    if (*(*ent).client).sess.sessionTeam == TEAM_SPECTATOR {
    } else {
        G_KillBox(ent);
        trap_LinkEntity(ent);

        // force the base weapon up
        (*client).ps.weapon = WP_MACHINEGUN;
        (*client).ps.weaponstate = WEAPON_READY;
    }

    // don't allow full run speed for a bit
    (*client).ps.pm_flags |= PMF_TIME_KNOCKBACK;
    (*client).ps.pm_time = 100;

    (*client).respawnTime = level.time;
    (*client).inactivityTime = level.time.wrapping_add(g_inactivity.integer.wrapping_mul(1000));
    (*client).latched_buttons = 0;

    // set default animations
    (*client).ps.torsoAnim = TORSO_STAND;
    (*client).ps.legsAnim = LEGS_IDLE;

    if level.intermissiontime != 0 {
        MoveClientToIntermission(ent);
    } else {
        // fire the targets of the spawn point
        G_UseTargets(spawnPoint, ent);

        // select the highest weapon number available, after any
        // spawn given items have fired
        (*client).ps.weapon = 1;
        i = WP_NUM_WEAPONS - 1;
        while i > 0 {
            if (*client).ps.stats[STAT_WEAPONS as usize] & (1 << i) != 0 {
                (*client).ps.weapon = i;
                break;
            }
            i -= 1;
        }
    }

    // run a client frame to drop exactly to the floor,
    // initialize animations and other things
    (*client).ps.commandTime = level.time.wrapping_sub(100);
    (*(*ent).client).pers.cmd.serverTime = level.time;
    ClientThink(ent_num(ent));

    // positively link the client, even if the command times are weird
    if (*(*ent).client).sess.sessionTeam != TEAM_SPECTATOR {
        BG_PlayerStateToEntityState(&mut (*client).ps, &mut (*ent).s, qtrue);
        VectorCopy((*(*ent).client).ps.origin.as_ptr(), (*ent).r.currentOrigin.as_mut_ptr());
        trap_LinkEntity(ent);
    }

    // run the presend to set anything else
    ClientEndFrame(ent);

    // clear entity state values
    BG_PlayerStateToEntityState(&mut (*client).ps, &mut (*ent).s, qtrue);
}

/*
===========
ClientDisconnect

Called when a player drops from the server.
Will not be called between levels.

This should NOT be called directly by any game logic,
call trap_DropClient(), which will call this and do
server system housekeeping.
============
*/
#[no_mangle]
pub unsafe extern "C" fn ClientDisconnect(clientNum: c_int) {
    let ent: *mut gentity_t;
    let tent: *mut gentity_t;
    let mut i: c_int;

    // cleanup if we are kicking a bot that
    // hasn't spawned yet
    G_RemoveQueuedBotBegin(clientNum);

    ent = g_ent(clientNum);
    if (*ent).client.is_null() {
        return;
    }

    // stop any following clients
    i = 0;
    while i < level.maxclients {
        let cl = level.clients.offset(i as isize);
        if (*cl).sess.sessionTeam == TEAM_SPECTATOR
            && (*cl).sess.spectatorState == SPECTATOR_FOLLOW
            && (*cl).sess.spectatorClient == clientNum
        {
            StopFollowing(g_ent(i));
        }
        i += 1;
    }

    // send effect if they were completely connected
    if (*(*ent).client).pers.connected == CON_CONNECTED && (*(*ent).client).sess.sessionTeam != TEAM_SPECTATOR {
        tent = G_TempEntity((*(*ent).client).ps.origin.as_mut_ptr(), EV_PLAYER_TELEPORT_OUT);
        (*tent).s.clientNum = (*ent).s.clientNum;

        // They don't get to take powerups with them!
        // Especially important for stuff like CTF flags
        TossClientItems(ent);
        #[cfg(missionpack)]
        {
            TossClientPersistantPowerups(ent);
            if g_gametype.integer == GT_HARVESTER {
                TossClientCubes(ent);
            }
        }
    }

    G_LogPrintf(c!("ClientDisconnect: %i\n"), clientNum);

    // if we are playing in tourney mode and losing, give a win to the other player
    if (g_gametype.integer == GT_TOURNAMENT)
        && level.intermissiontime == 0
        && level.warmupTime == 0
        && level.sortedClients[1] == clientNum
    {
        let cl = level.clients.offset(level.sortedClients[0] as isize);
        (*cl).sess.wins = (*cl).sess.wins.wrapping_add(1);
        ClientUserinfoChanged(level.sortedClients[0]);
    }

    trap_UnlinkEntity(ent);
    (*ent).s.modelindex = 0;
    (*ent).inuse = qfalse;
    (*ent).classname = c!("disconnected") as *mut c_char;
    (*(*ent).client).pers.connected = CON_DISCONNECTED;
    (*(*ent).client).ps.persistant[PERS_TEAM as usize] = TEAM_FREE;
    (*(*ent).client).sess.sessionTeam = TEAM_FREE;

    trap_SetConfigstring(CS_PLAYERS + clientNum, c!(""));

    CalculateRanks();

    if (*ent).r.svFlags & SVF_BOT != 0 {
        BotAIShutdownClient(clientNum, qfalse);
    }
}
