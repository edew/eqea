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

// g_client.c -- client functions that don't happen every frame

const playerMins: vec3_t = [-15.0, -15.0, -24.0];
const playerMaxs: vec3_t = [15.0, 15.0, 32.0];

/*QUAKED info_player_deathmatch (1 0 1) (-16 -16 -24) (16 16 32) initial
potential spawning position for deathmatch games.
The first time a player enters the game, they will be at an 'initial' spot.
Targets will be fired when someone spawns in on them.
"nobots" will prevent bots from using this spot.
"nohumans" will prevent non-bots from using this spot.
*/
pub fn SP_info_player_deathmatch(ent: EntNum, g: &mut Game) {
    let mut i: c_int = 0;

    G_SpawnInt(c"nobots", c"0", &mut i, g);
    if i != 0 {
        g.ents[ent].flags |= FL_NO_BOTS;
    }
    G_SpawnInt(c"nohumans", c"0", &mut i, g);
    if i != 0 {
        g.ents[ent].flags |= FL_NO_HUMANS;
    }
}

/*QUAKED info_player_start (1 0 0) (-16 -16 -24) (16 16 32)
equivelant to info_player_deathmatch
*/
pub fn SP_info_player_start(ent: EntNum, g: &mut Game) {
    g.ents[ent].classname = Some(c"info_player_deathmatch");
    SP_info_player_deathmatch(ent, g);
}

/*QUAKED info_player_intermission (1 0 1) (-16 -16 -24) (16 16 32)
The intermission will be viewed from this point.  Target an info_notnull for the view direction.
*/
pub fn SP_info_player_intermission(_ent: EntNum, _g: &mut Game) {}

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
pub fn SpotWouldTelefrag(spot: EntNum, g: &mut Game) -> qboolean {
    let mut i: c_int;
    let num: c_int;
    let mut touch: [c_int; MAX_GENTITIES as usize] = [0; MAX_GENTITIES as usize];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];

    VectorAdd(&g.ents[spot].s.origin, &playerMins, &mut mins);
    VectorAdd(&g.ents[spot].s.origin, &playerMaxs, &mut maxs);
    num = trap_EntitiesInBox(&mins, &maxs, &mut touch, g);

    i = 0;
    while i < num {
        let hit = touch[i as usize] as usize;
        //if ( hit->client && hit->client->ps.stats[STAT_HEALTH] > 0 ) {
        if g.ents[hit].client.is_some() {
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

/*
===========
SelectRandomFurthestSpawnPoint

Chooses a player start, deathmatch start, etc
============
*/
pub fn SelectRandomFurthestSpawnPoint(
    avoidPoint: &vec3_t,
    origin: &mut vec3_t,
    angles: &mut vec3_t,
    g: &mut Game,
) -> EntNum {
    let mut spot: Option<EntNum>;
    let mut delta: vec3_t = [0.0; 3];
    let mut dist: f32;
    let mut list_dist: [f32; 64] = [0.0; 64];
    let mut list_spot: [EntNum; 64] = [0; 64];
    let mut numSpots: c_int;
    let rnd: c_int;
    let mut i: c_int;
    let mut j: c_int;

    numSpots = 0;
    spot = None;

    loop {
        spot = G_Find(spot, |e| e.classname, c"info_player_deathmatch", g);
        let Some(sp) = spot else {
            break;
        };
        if SpotWouldTelefrag(sp, g) != 0 {
            continue;
        }
        VectorSubtract(&g.ents[sp].s.origin, avoidPoint, &mut delta);
        dist = VectorLength(&delta);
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
                list_spot[i as usize] = sp;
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
            list_spot[numSpots as usize] = sp;
            numSpots += 1;
        }
    }
    if numSpots == 0 {
        let Some(spot) = G_Find(None, |e| e.classname, c"info_player_deathmatch", g) else {
            g_error!(c"Couldn't find a spawn point");
            unreachable!("G_Error does not return");
        };
        VectorCopy(&g.ents[spot].s.origin, origin);
        origin[2] += 9.0;
        VectorCopy(&g.ents[spot].s.angles, angles);
        return spot;
    }

    // select a random spot from the spawn points furthest away
    rnd = c_ftoi(random() * (numSpots / 2) as f32);

    let chosen = list_spot[rnd as usize];
    VectorCopy(&g.ents[chosen].s.origin, origin);
    origin[2] += 9.0;
    VectorCopy(&g.ents[chosen].s.angles, angles);

    chosen
}

/*
===========
SelectSpawnPoint

Chooses a player start, deathmatch start, etc
============
*/
pub fn SelectSpawnPoint(avoidPoint: &vec3_t, origin: &mut vec3_t, angles: &mut vec3_t, g: &mut Game) -> EntNum {
    SelectRandomFurthestSpawnPoint(avoidPoint, origin, angles, g)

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
pub fn SelectInitialSpawnPoint(origin: &mut vec3_t, angles: &mut vec3_t, g: &mut Game) -> EntNum {
    let mut spot: Option<EntNum> = None;
    loop {
        spot = G_Find(spot, |e| e.classname, c"info_player_deathmatch", g);
        let Some(sp) = spot else {
            break;
        };
        if g.ents[sp].spawnflags & 1 != 0 {
            break;
        }
    }

    let spot = match spot {
        Some(sp) if SpotWouldTelefrag(sp, g) == 0 => sp,
        _ => return SelectSpawnPoint(&vec3_origin, origin, angles, g),
    };

    VectorCopy(&g.ents[spot].s.origin, origin);
    origin[2] += 9.0;
    VectorCopy(&g.ents[spot].s.angles, angles);

    spot
}

/*
===========
SelectSpectatorSpawnPoint

============
*/
pub fn SelectSpectatorSpawnPoint(origin: &mut vec3_t, angles: &mut vec3_t, g: &mut Game) -> Option<EntNum> {
    FindIntermissionPoint(g);

    VectorCopy(&g.level.intermission_origin, origin);
    VectorCopy(&g.level.intermission_angle, angles);

    None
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
pub fn InitBodyQue(g: &mut Game) {
    let mut i: c_int;

    g.level.bodyQueIndex = 0;
    i = 0;
    while i < BODY_QUEUE_SIZE {
        let ent = G_Spawn(g);
        g.ents[ent].classname = Some(c"bodyque");
        g.ents[ent].neverFree = qtrue;
        g.level.bodyQue[i as usize] = EntIdx::some(ent);
        i += 1;
    }
}

/*
=============
BodySink

After sitting around for five seconds, fall into the ground and dissapear
=============
*/
pub fn BodySink(ent: EntNum, g: &mut Game) {
    if g.level.time.wrapping_sub(g.ents[ent].timestamp) > 6500 {
        // the body ques are never actually freed, they are just unlinked
        trap_UnlinkEntity(&mut g.ents[ent]);
        g.ents[ent].physicsObject = qfalse;
        return;
    }
    g.ents[ent].nextthink = g.level.time.wrapping_add(100);
    g.ents[ent].s.pos.trBase[2] -= 1.0;
}

/*
=============
CopyToBodyQue

A player is respawning, so make an entity that looks
just like the existing corpse to leave behind.
=============
*/
pub fn CopyToBodyQue(ent: EntNum, g: &mut Game) {
    let contents: c_int;

    trap_UnlinkEntity(&mut g.ents[ent]);

    // if client is in a nodrop area, don't leave the body
    contents = { let a0 = g.ents[ent].s.origin; trap_PointContents(&a0, -1, g) };
    if contents & (CONTENTS_NODROP as c_int) != 0 {
        return;
    }

    // grab a body que and cycle to the next one
    let body = g.level.bodyQue[g.level.bodyQueIndex as usize].n();
    g.level.bodyQueIndex = (g.level.bodyQueIndex + 1) % BODY_QUEUE_SIZE;

    trap_UnlinkEntity(&mut g.ents[body]);

    g.ents[body].s = g.ents[ent].s;
    g.ents[body].s.eFlags = EF_DEAD; // clear EF_TALK, etc
    #[cfg(missionpack)]
    {
        if g.ents[ent].s.eFlags & EF_KAMIKAZE != 0 {
            g.ents[body].s.eFlags |= EF_KAMIKAZE;

            // check if there is a kamikaze timer around for this owner
            let mut i: c_int = 0;
            while i < MAX_GENTITIES {
                let e = i as usize;
                i += 1;
                if g.ents[e].inuse == 0 {
                    continue;
                }
                if g.ents[e].activator.get() != Some(ent) {
                    continue;
                }
                if g.ents[e].classname != Some(c"kamikaze timer") {
                    continue;
                }
                g.ents[e].activator = EntIdx::some(body);
                break;
            }
        }
    }
    g.ents[body].s.powerups = 0; // clear powerups
    g.ents[body].s.loopSound = 0; // clear lava burning
    g.ents[body].s.number = body as c_int;
    g.ents[body].timestamp = g.level.time;
    g.ents[body].physicsObject = qtrue;
    g.ents[body].physicsBounce = 0.0; // don't bounce
    if g.ents[body].s.groundEntityNum == ENTITYNUM_NONE {
        g.ents[body].s.pos.trType = TR_GRAVITY;
        g.ents[body].s.pos.trTime = g.level.time;
        let velocity = g.clients[g.ents[ent].client.n()].ps.velocity;
        VectorCopy(&velocity, &mut g.ents[body].s.pos.trDelta);
    } else {
        g.ents[body].s.pos.trType = TR_STATIONARY;
    }
    g.ents[body].s.event = 0;

    // change the animation to the last-frame only, so the sequence
    // doesn't repeat anew for the body
    match g.ents[body].s.legsAnim & !ANIM_TOGGLEBIT {
        BOTH_DEATH1 | BOTH_DEAD1 => {
            g.ents[body].s.legsAnim = BOTH_DEAD1;
            g.ents[body].s.torsoAnim = g.ents[body].s.legsAnim;
        }
        BOTH_DEATH2 | BOTH_DEAD2 => {
            g.ents[body].s.legsAnim = BOTH_DEAD2;
            g.ents[body].s.torsoAnim = g.ents[body].s.legsAnim;
        }
        _ => {
            // BOTH_DEATH3, BOTH_DEAD3 and the rest
            g.ents[body].s.legsAnim = BOTH_DEAD3;
            g.ents[body].s.torsoAnim = g.ents[body].s.legsAnim;
        }
    }

    g.ents[body].r.svFlags = g.ents[ent].r.svFlags;
    let (mins, maxs, absmin, absmax) =
        (g.ents[ent].r.mins, g.ents[ent].r.maxs, g.ents[ent].r.absmin, g.ents[ent].r.absmax);
    let b = &mut g.ents[body];
    VectorCopy(&mins, &mut b.r.mins);
    VectorCopy(&maxs, &mut b.r.maxs);
    VectorCopy(&absmin, &mut b.r.absmin);
    VectorCopy(&absmax, &mut b.r.absmax);

    b.clipmask = CONTENTS_SOLID | CONTENTS_PLAYERCLIP;
    b.r.contents = CONTENTS_CORPSE;
    b.r.ownerNum = ent as c_int;

    b.nextthink = g.level.time.wrapping_add(5000);
    b.think = Some(BodySink);

    b.die = Some(body_die);

    // don't take more damage if already gibbed
    if g.ents[ent].health <= GIB_HEALTH {
        g.ents[body].takedamage = qfalse;
    } else {
        g.ents[body].takedamage = qtrue;
    }

    let base = g.ents[body].s.pos.trBase;
    VectorCopy(&base, &mut g.ents[body].r.currentOrigin);
    trap_LinkEntity(&mut g.ents[body]);
}

//======================================================================

/*
==================
SetClientViewAngle

==================
*/
pub fn SetClientViewAngle(ent: EntNum, angle: &vec3_t, g: &mut Game) {
    let mut i: c_int;
    let client = g.ents[ent].client.n();

    // set the delta angle
    i = 0;
    while i < 3 {
        let cmdAngle: c_int;

        cmdAngle = ANGLE2SHORT(angle[i as usize]);
        g.clients[client].ps.delta_angles[i as usize] =
            cmdAngle.wrapping_sub(g.clients[client].pers.cmd.angles[i as usize]);
        i += 1;
    }
    VectorCopy(angle, &mut g.ents[ent].s.angles);
    let angles = g.ents[ent].s.angles;
    VectorCopy(&angles, &mut g.clients[client].ps.viewangles);
}

/*
================
respawn
================
*/
pub fn respawn(ent: EntNum, g: &mut Game) {
    CopyToBodyQue(ent, g);
    ClientSpawn(ent, g);

    // add a teleportation effect
    let origin = g.clients[g.ents[ent].client.n()].ps.origin;
    let tent = G_TempEntity(&origin, EV_PLAYER_TELEPORT_IN, g);
    g.ents[tent].s.clientNum = g.ents[ent].s.clientNum;
}

/*
================
TeamCount

Returns number of players on a team
================
*/
pub fn TeamCount(ignoreClientNum: c_int, team: c_int, g: &Game) -> team_t {
    let mut count: c_int = 0;

    for i in 0..g.level.maxclients {
        if i == ignoreClientNum {
            continue;
        }
        if g.clients[i as usize].pers.connected == CON_DISCONNECTED {
            continue;
        }
        if g.clients[i as usize].sess.sessionTeam == team {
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
pub fn TeamLeader(team: c_int, g: &Game) -> c_int {
    for i in 0..g.level.maxclients {
        if g.clients[i as usize].pers.connected == CON_DISCONNECTED {
            continue;
        }
        if g.clients[i as usize].sess.sessionTeam == team {
            if g.clients[i as usize].sess.teamLeader != 0 {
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
pub fn PickTeam(ignoreClientNum: c_int, g: &Game) -> team_t {
    let mut counts: [c_int; TEAM_NUM_TEAMS as usize] = [0; TEAM_NUM_TEAMS as usize];

    counts[TEAM_BLUE as usize] = TeamCount(ignoreClientNum, TEAM_BLUE, g);
    counts[TEAM_RED as usize] = TeamCount(ignoreClientNum, TEAM_RED, g);

    if counts[TEAM_BLUE as usize] > counts[TEAM_RED as usize] {
        return TEAM_RED;
    }
    if counts[TEAM_RED as usize] > counts[TEAM_BLUE as usize] {
        return TEAM_BLUE;
    }
    // equal team count, so join the team with the lowest score
    if g.level.teamScores[TEAM_BLUE as usize] > g.level.teamScores[TEAM_RED as usize] {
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
fn ClientCleanName(in_: &CStr, out: &mut [c_char]) {
    let mut len: c_int;
    let mut colorlessLen: c_int;
    let mut ch: c_char;
    let mut spaces: c_int;
    let inb = in_.to_bytes();
    let mut ip: usize = 0;
    let mut op: usize = 0;
    // the byte at in_ + n, the terminator past the end
    let at = |n: usize| -> c_char { inb.get(n).copied().unwrap_or(0) as c_char };

    //save room for trailing null byte
    let outSize: c_int = out.len() as c_int - 1;

    len = 0;
    colorlessLen = 0;
    out[0] = 0;
    spaces = 0;

    loop {
        ch = at(ip);
        ip += 1;
        if ch == 0 {
            break;
        }

        // don't allow leading spaces
        if out[0] == 0 && ch == b' ' as c_char {
            continue;
        }

        // check colors
        if ch == q3shared::q_shared::Q_COLOR_ESCAPE {
            // solo trailing carat is not a color prefix
            if at(ip) == 0 {
                break;
            }

            // don't allow black in a name, period
            if ColorIndex(at(ip) as c_int) == 0 {
                ip += 1;
                continue;
            }

            // make sure room in dest for both chars
            if len > outSize - 2 {
                break;
            }

            out[op] = ch;
            op += 1;
            out[op] = at(ip);
            op += 1;
            ip += 1;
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

        out[op] = ch;
        op += 1;
        colorlessLen += 1;
        len += 1;
    }
    out[op] = 0;

    // don't allow empty names
    if out[0] == 0 || colorlessLen == 0 {
        Q_strncpyz(&mut out[..outSize as usize], c"UnnamedPlayer");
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
pub fn ClientUserinfoChanged(clientNum: c_int, g: &mut Game) {
    let teamTask: c_int;
    let teamLeader: c_int;
    let team: c_int;
    let health: c_int;
    let mut s: CString;
    let mut model: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut headModel: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut oldname: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];
    let mut userinfo: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];

    let ent = clientNum as usize;
    let client = g.ents[ent].client.n();

    trap_GetUserinfo(clientNum, &mut userinfo);

    // check for malformed or illegal info strings
    if !Info_Validate(&cstr(&userinfo)) {
        Q_strncpyz(&mut userinfo, c"\\name\\badinfo");
    }
    let userinfo = cstr(&userinfo).to_owned();
    let userinfo: &CStr = &userinfo;

    // check for local client
    s = Info_ValueForKey(userinfo, c"ip");
    if s.as_c_str() == c"localhost" {
        g.clients[client].pers.localClient = qtrue;
    }

    // check the item prediction
    s = Info_ValueForKey(userinfo, c"cg_predictItems");
    if atoi(&s) == 0 {
        g.clients[client].pers.predictItemPickup = qfalse;
    } else {
        g.clients[client].pers.predictItemPickup = qtrue;
    }

    // set name
    Q_strncpyz(&mut oldname, &cstr(&g.clients[client].pers.netname));
    s = Info_ValueForKey(userinfo, c"name");
    ClientCleanName(&s, &mut g.clients[client].pers.netname);

    if g.clients[client].sess.sessionTeam == TEAM_SPECTATOR {
        if g.clients[client].sess.spectatorState == SPECTATOR_SCOREBOARD {
            Q_strncpyz(&mut g.clients[client].pers.netname, c"scoreboard");
        }
    }

    if g.clients[client].pers.connected == CON_CONNECTED {
        if cstr(&oldname) != cstr(&g.clients[client].pers.netname) {
            trap_SendServerCommand(
                -1,
                &va!(c"print \"%s^7 renamed to %s\n\"", oldname, g.clients[client].pers.netname),
            );
        }
    }

    // set max health
    #[cfg(missionpack)]
    {
        if g.clients[client].ps.powerups[PW_GUARD as usize] != 0 {
            g.clients[client].pers.maxHealth = 200;
        } else {
            health = atoi(&Info_ValueForKey(userinfo, c"handicap"));
            g.clients[client].pers.maxHealth = health;
            if g.clients[client].pers.maxHealth < 1 || g.clients[client].pers.maxHealth > 100 {
                g.clients[client].pers.maxHealth = 100;
            }
        }
    }
    #[cfg(not(missionpack))]
    {
        health = atoi(&Info_ValueForKey(userinfo, c"handicap"));
        g.clients[client].pers.maxHealth = health;
        if g.clients[client].pers.maxHealth < 1 || g.clients[client].pers.maxHealth > 100 {
            g.clients[client].pers.maxHealth = 100;
        }
    }
    g.clients[client].ps.stats[STAT_MAX_HEALTH as usize] = g.clients[client].pers.maxHealth;

    // set model
    if g.cv.g_gametype.integer >= GT_TEAM {
        Q_strncpyz(&mut model, &Info_ValueForKey(userinfo, c"team_model"));
        Q_strncpyz(&mut headModel, &Info_ValueForKey(userinfo, c"team_headmodel"));
    } else {
        Q_strncpyz(&mut model, &Info_ValueForKey(userinfo, c"model"));
        Q_strncpyz(&mut headModel, &Info_ValueForKey(userinfo, c"headmodel"));
    }

    // bots set their team a few frames later
    if g.cv.g_gametype.integer >= GT_TEAM && g.ents[ent].r.svFlags & SVF_BOT != 0 {
        s = Info_ValueForKey(userinfo, c"team");
        if Q_stricmp(&s, c"red") == 0 || Q_stricmp(&s, c"r") == 0 {
            team = TEAM_RED;
        } else if Q_stricmp(&s, c"blue") == 0 || Q_stricmp(&s, c"b") == 0 {
            team = TEAM_BLUE;
        } else {
            // pick the team with the least number of players
            team = PickTeam(clientNum, g);
        }
    } else {
        team = g.clients[client].sess.sessionTeam;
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
        if ( g.cv.g_gametype.integer >= GT_TEAM && team == TEAM_SPECTATOR) {
            ForceClientSkin(client, model, "red");
    //		ForceClientSkin(client, headModel, "red");
        }
    */

    #[cfg(missionpack)]
    {
        if g.cv.g_gametype.integer >= GT_TEAM {
            g.clients[client].pers.teamInfo = qtrue;
        } else {
            s = Info_ValueForKey(userinfo, c"teamoverlay");
            if s.as_bytes().is_empty() || atoi(&s) != 0 {
                g.clients[client].pers.teamInfo = qtrue;
            } else {
                g.clients[client].pers.teamInfo = qfalse;
            }
        }
    }
    #[cfg(not(missionpack))]
    {
        // teamInfo
        s = Info_ValueForKey(userinfo, c"teamoverlay");
        if s.as_bytes().is_empty() || atoi(&s) != 0 {
            g.clients[client].pers.teamInfo = qtrue;
        } else {
            g.clients[client].pers.teamInfo = qfalse;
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
    teamTask = atoi(&Info_ValueForKey(userinfo, c"teamtask"));
    // team Leader (1 = leader, 0 is normal player)
    teamLeader = g.clients[client].sess.teamLeader as c_int;

    // colors
    let c1 = Info_ValueForKey(userinfo, c"color1");
    let c2 = Info_ValueForKey(userinfo, c"color2");

    let redTeam = Info_ValueForKey(userinfo, c"g_redteam");
    let blueTeam = Info_ValueForKey(userinfo, c"g_blueteam");

    // send over a subset of the userinfo keys so other clients can
    // print scoreboards, display models, and play custom sounds
    let cl = &g.clients[client];
    if g.ents[ent].r.svFlags & SVF_BOT != 0 {
        s = va!(
            c"n\\%s\\t\\%i\\model\\%s\\hmodel\\%s\\c1\\%s\\c2\\%s\\hc\\%i\\w\\%i\\l\\%i\\skill\\%s\\tt\\%d\\tl\\%d",
            cl.pers.netname,
            team,
            model,
            headModel,
            c1,
            c2,
            cl.pers.maxHealth,
            cl.sess.wins,
            cl.sess.losses,
            Info_ValueForKey(userinfo, c"skill"),
            teamTask,
            teamLeader,
        );
    } else {
        s = va!(
            c"n\\%s\\t\\%i\\model\\%s\\hmodel\\%s\\g_redteam\\%s\\g_blueteam\\%s\\c1\\%s\\c2\\%s\\hc\\%i\\w\\%i\\l\\%i\\tt\\%d\\tl\\%d",
            cl.pers.netname,
            cl.sess.sessionTeam,
            model,
            headModel,
            redTeam,
            blueTeam,
            c1,
            c2,
            cl.pers.maxHealth,
            cl.sess.wins,
            cl.sess.losses,
            teamTask,
            teamLeader,
        );
    }

    trap_SetConfigstring(CS_PLAYERS + clientNum, s.as_c_str());

    // this is not the userinfo, more like the configstring actually
    g_logprintf!(g, c"ClientUserinfoChanged: %i %s\n", clientNum, s);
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
pub fn ClientConnect(clientNum: c_int, firstTime: qboolean, isBot: qboolean, g: &mut Game) -> Option<CString> {
    let mut value: CString;
    //	char		*areabits;
    let mut userinfo: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];

    let ent = clientNum as usize;

    trap_GetUserinfo(clientNum, &mut userinfo);

    // IP filtering
    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=500
    // recommanding PB based IP / GUID banning, the builtin system is pretty limited
    // check to see if they are on the banned IP list
    value = Info_ValueForKey(&cstr(&userinfo), c"ip");
    if G_FilterPacket(&value, g) != 0 {
        return Some(CString::from(c"You are banned from this server."));
    }

    // we don't check password for bots and local client
    // NOTE: local client <-> "ip" "localhost"
    //   this means this client is not running in our current process
    if (g.ents[ent].r.svFlags & SVF_BOT) == 0 && value.as_c_str() != c"localhost" {
        // check for a password
        value = Info_ValueForKey(&cstr(&userinfo), c"password");
        if g.cv.g_password.string[0] != 0
            && Q_stricmp(&cstr(&g.cv.g_password.string), c"none") != 0
            && cstr(&g.cv.g_password.string) != value.as_c_str()
        {
            return Some(CString::from(c"Invalid password"));
        }
    }

    // they can connect
    let client = clientNum as usize;
    g.ents[ent].client = EntIdx::some(client);

    //	areabits = client->areabits;

    g.clients[client] = q3zero::zeroed();

    g.clients[client].pers.connected = CON_CONNECTING;

    // read or initialize the session data
    if firstTime != 0 || g.level.newSession != 0 {
        G_InitSessionData(client, &cstr(&userinfo), g);
    }
    G_ReadSessionData(client, g);

    if isBot != 0 {
        g.ents[ent].r.svFlags |= SVF_BOT;
        g.ents[ent].inuse = qtrue;
        if G_BotConnect(clientNum, (firstTime == 0) as qboolean, g) == 0 {
            return Some(CString::from(c"BotConnectfailed"));
        }
    }

    // get and distribute relevent paramters
    g_logprintf!(g, c"ClientConnect: %i\n", clientNum);
    ClientUserinfoChanged(clientNum, g);

    // don't do the "xxx connected" messages if they were caried over from previous level
    if firstTime != 0 {
        trap_SendServerCommand(-1, &va!(c"print \"%s^7 connected\n\"", g.clients[client].pers.netname));
    }

    if g.cv.g_gametype.integer >= GT_TEAM && g.clients[client].sess.sessionTeam != TEAM_SPECTATOR {
        BroadcastTeamChange(client, -1, g);
    }

    // count current clients and rank for scoreboard
    CalculateRanks(g);

    // for statistics
    //	client->areabits = areabits;
    //	if ( !client->areabits )
    //		client->areabits = G_Alloc( (trap_AAS_PointReachabilityAreaIndex( NULL ) + 7) / 8 );

    None
}

/*
===========
ClientBegin

called when a client has finished connecting, and is ready
to be placed into the level.  This will happen every level load,
and on transition between teams, but doesn't happen on respawns
============
*/
pub fn ClientBegin(clientNum: c_int, g: &mut Game) {
    let flags: c_int;

    let ent = clientNum as usize;

    let client = clientNum as usize;

    if g.ents[ent].r.linked != 0 {
        trap_UnlinkEntity(&mut g.ents[ent]);
    }
    G_InitGentity(ent, g);
    g.ents[ent].touch = None;
    g.ents[ent].pain = None;
    g.ents[ent].client = EntIdx::some(client);

    g.clients[client].pers.connected = CON_CONNECTED;
    g.clients[client].pers.enterTime = g.level.time;
    g.clients[client].pers.teamState.state = TEAM_BEGIN;

    // save eflags around this, because changing teams will
    // cause this to happen with a valid entity, and we
    // want to make sure the teleport bit is set right
    // so the viewpoint doesn't interpolate through the
    // world to the new position
    flags = g.clients[client].ps.eFlags;
    let cleared: gclient_t = q3zero::zeroed();
    g.clients[client].ps = cleared.ps;
    g.clients[client].ps.eFlags = flags;

    // locate ent at a spawn point
    ClientSpawn(ent, g);

    if g.clients[client].sess.sessionTeam != TEAM_SPECTATOR {
        // send event
        let origin = g.clients[client].ps.origin;
        let tent = G_TempEntity(&origin, EV_PLAYER_TELEPORT_IN, g);
        g.ents[tent].s.clientNum = g.ents[ent].s.clientNum;

        if g.cv.g_gametype.integer != GT_TOURNAMENT {
            trap_SendServerCommand(-1, &va!(c"print \"%s^7 entered the game\n\"", g.clients[client].pers.netname));
        }
    }
    g_logprintf!(g, c"ClientBegin: %i\n", clientNum);

    // count current clients and rank for scoreboard
    CalculateRanks(g);
}

/*
===========
ClientSpawn

Called every time a client is placed fresh in the world:
after the first ClientBegin, and after each respawn
Initializes all non-persistant parts of playerState
============
*/
pub fn ClientSpawn(ent: EntNum, g: &mut Game) {
    let index: c_int;
    let mut spawn_origin: vec3_t = [0.0; 3];
    let mut spawn_angles: vec3_t = [0.0; 3];
    let mut i: c_int;
    let saved: clientPersistant_t;
    let savedSess: clientSession_t;
    let mut persistant: [c_int; MAX_PERSISTANT as usize] = [0; MAX_PERSISTANT as usize];
    let spawnPoint: Option<EntNum>;
    let mut flags: c_int;
    let savedPing: c_int;
    //	char	*savedAreaBits;
    let accuracy_hits: c_int;
    let accuracy_shots: c_int;
    let eventSequence: c_int;
    let mut userinfo: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];

    index = ent as c_int;
    let client = g.ents[ent].client.n();

    // find a spawn point
    // do it before setting health back up, so farthest
    // ranging doesn't count this client
    if g.clients[client].sess.sessionTeam == TEAM_SPECTATOR {
        spawnPoint = SelectSpectatorSpawnPoint(&mut spawn_origin, &mut spawn_angles, g);
    } else if g.cv.g_gametype.integer >= GT_CTF {
        // all base oriented team games use the CTF spawn points
        let (team, state) = (g.clients[client].sess.sessionTeam, g.clients[client].pers.teamState.state);
        spawnPoint = SelectCTFSpawnPoint(team, state, &mut spawn_origin, &mut spawn_angles, g);
    } else {
        loop {
            let sp: EntNum;
            // the first spawn should be at a good looking spot
            if g.clients[client].pers.initialSpawn == 0 && g.clients[client].pers.localClient != 0 {
                g.clients[client].pers.initialSpawn = qtrue;
                sp = SelectInitialSpawnPoint(&mut spawn_origin, &mut spawn_angles, g);
            } else {
                // don't spawn near existing origin if possible
                let porigin = g.clients[client].ps.origin;
                sp = SelectSpawnPoint(&porigin, &mut spawn_origin, &mut spawn_angles, g);
            }

            // Tim needs to prevent bots from spawning at the initial point
            // on q3dm0...
            if (g.ents[sp].flags & FL_NO_BOTS) != 0 && (g.ents[ent].r.svFlags & SVF_BOT) != 0 {
                continue; // try again
            }
            // just to be symetric, we have a nohumans option...
            if (g.ents[sp].flags & FL_NO_HUMANS) != 0 && (g.ents[ent].r.svFlags & SVF_BOT) == 0 {
                continue; // try again
            }

            spawnPoint = Some(sp);
            break;
        }
    }
    g.clients[client].pers.teamState.state = TEAM_ACTIVE;

    // always clear the kamikaze flag
    g.ents[ent].s.eFlags &= !EF_KAMIKAZE;

    // toggle the teleport bit so the client knows to not lerp
    // and never clear the voted flag
    flags = g.clients[client].ps.eFlags & (EF_TELEPORT_BIT | EF_VOTED | EF_TEAMVOTED);
    flags ^= EF_TELEPORT_BIT;

    // clear everything but the persistant data

    saved = g.clients[client].pers;
    savedSess = g.clients[client].sess;
    savedPing = g.clients[client].ps.ping;
    //	savedAreaBits = client->areabits;
    accuracy_hits = g.clients[client].accuracy_hits;
    accuracy_shots = g.clients[client].accuracy_shots;
    i = 0;
    while i < MAX_PERSISTANT {
        persistant[i as usize] = g.clients[client].ps.persistant[i as usize];
        i += 1;
    }
    eventSequence = g.clients[client].ps.eventSequence;

    g.clients[client] = q3zero::zeroed(); // bk FIXME: Com_Memset?

    g.clients[client].pers = saved;
    g.clients[client].sess = savedSess;
    g.clients[client].ps.ping = savedPing;
    //	client->areabits = savedAreaBits;
    g.clients[client].accuracy_hits = accuracy_hits;
    g.clients[client].accuracy_shots = accuracy_shots;
    g.clients[client].lastkilled_client = -1;

    i = 0;
    while i < MAX_PERSISTANT {
        g.clients[client].ps.persistant[i as usize] = persistant[i as usize];
        i += 1;
    }
    g.clients[client].ps.eventSequence = eventSequence;
    // increment the spawncount so the client will detect the respawn
    g.clients[client].ps.persistant[PERS_SPAWN_COUNT as usize] =
        g.clients[client].ps.persistant[PERS_SPAWN_COUNT as usize].wrapping_add(1);
    g.clients[client].ps.persistant[PERS_TEAM as usize] = g.clients[client].sess.sessionTeam;

    g.clients[client].airOutTime = g.level.time.wrapping_add(12000);

    trap_GetUserinfo(index, &mut userinfo);
    // set max health
    g.clients[client].pers.maxHealth = atoi(&Info_ValueForKey(&cstr(&userinfo), c"handicap"));
    if g.clients[client].pers.maxHealth < 1 || g.clients[client].pers.maxHealth > 100 {
        g.clients[client].pers.maxHealth = 100;
    }
    // clear entity values
    g.clients[client].ps.stats[STAT_MAX_HEALTH as usize] = g.clients[client].pers.maxHealth;
    g.clients[client].ps.eFlags = flags;

    g.ents[ent].s.groundEntityNum = ENTITYNUM_NONE;
    g.ents[ent].client = EntIdx::some(index as usize);
    g.ents[ent].takedamage = qtrue;
    g.ents[ent].inuse = qtrue;
    g.ents[ent].classname = Some(c"player");
    g.ents[ent].r.contents = CONTENTS_BODY;
    g.ents[ent].clipmask = MASK_PLAYERSOLID;
    g.ents[ent].die = Some(player_die);
    g.ents[ent].waterlevel = 0;
    g.ents[ent].watertype = 0;
    g.ents[ent].flags = 0;

    VectorCopy(&playerMins, &mut g.ents[ent].r.mins);
    VectorCopy(&playerMaxs, &mut g.ents[ent].r.maxs);

    g.clients[client].ps.clientNum = index;

    g.clients[client].ps.stats[STAT_WEAPONS as usize] = 1 << WP_MACHINEGUN;
    if g.cv.g_gametype.integer == GT_TEAM {
        g.clients[client].ps.ammo[WP_MACHINEGUN as usize] = 50;
    } else {
        g.clients[client].ps.ammo[WP_MACHINEGUN as usize] = 100;
    }

    g.clients[client].ps.stats[STAT_WEAPONS as usize] |= 1 << WP_GAUNTLET;
    g.clients[client].ps.ammo[WP_GAUNTLET as usize] = -1;
    g.clients[client].ps.ammo[WP_GRAPPLING_HOOK as usize] = -1;

    // health will count down towards max_health
    g.clients[client].ps.stats[STAT_HEALTH as usize] =
        g.clients[client].ps.stats[STAT_MAX_HEALTH as usize].wrapping_add(25);
    g.ents[ent].health = g.clients[client].ps.stats[STAT_HEALTH as usize];

    G_SetOrigin(ent, &spawn_origin, g);
    VectorCopy(&spawn_origin, &mut g.clients[client].ps.origin);

    // the respawned flag will be cleared after the attack and jump keys come up
    g.clients[client].ps.pm_flags |= PMF_RESPAWNED;

    g.clients[client].pers.cmd = trap_GetUsercmd(client as c_int);
    SetClientViewAngle(ent, &spawn_angles, g);

    if g.clients[client].sess.sessionTeam == TEAM_SPECTATOR {
    } else {
        G_KillBox(ent, g);
        trap_LinkEntity(&mut g.ents[ent]);

        // force the base weapon up
        g.clients[client].ps.weapon = WP_MACHINEGUN;
        g.clients[client].ps.weaponstate = WEAPON_READY;
    }

    // don't allow full run speed for a bit
    g.clients[client].ps.pm_flags |= PMF_TIME_KNOCKBACK;
    g.clients[client].ps.pm_time = 100;

    g.clients[client].respawnTime = g.level.time;
    g.clients[client].inactivityTime = g.level.time.wrapping_add(g.cv.g_inactivity.integer.wrapping_mul(1000));
    g.clients[client].latched_buttons = 0;

    // set default animations
    g.clients[client].ps.torsoAnim = TORSO_STAND;
    g.clients[client].ps.legsAnim = LEGS_IDLE;

    if g.level.intermissiontime != 0 {
        MoveClientToIntermission(ent, g);
    } else {
        // fire the targets of the spawn point
        if let Some(spawnPoint) = spawnPoint {
            G_UseTargets(spawnPoint, Some(ent), g);
        }

        // select the highest weapon number available, after any
        // spawn given items have fired
        g.clients[client].ps.weapon = 1;
        i = WP_NUM_WEAPONS - 1;
        while i > 0 {
            if g.clients[client].ps.stats[STAT_WEAPONS as usize] & (1 << i) != 0 {
                g.clients[client].ps.weapon = i;
                break;
            }
            i -= 1;
        }
    }

    // run a client frame to drop exactly to the floor,
    // initialize animations and other things
    g.clients[client].ps.commandTime = g.level.time.wrapping_sub(100);
    g.clients[client].pers.cmd.serverTime = g.level.time;
    ClientThink(ent as c_int, g);

    // positively link the client, even if the command times are weird
    if g.clients[client].sess.sessionTeam != TEAM_SPECTATOR {
        BG_PlayerStateToEntityState(&mut g.clients[client].ps, &mut g.ents[ent].s, true);
        let origin = g.clients[client].ps.origin;
        VectorCopy(&origin, &mut g.ents[ent].r.currentOrigin);
        trap_LinkEntity(&mut g.ents[ent]);
    }

    // run the presend to set anything else
    ClientEndFrame(ent, g);

    // clear entity state values
    BG_PlayerStateToEntityState(&mut g.clients[client].ps, &mut g.ents[ent].s, true);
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
pub fn ClientDisconnect(clientNum: c_int, g: &mut Game) {
    let mut i: c_int;

    // cleanup if we are kicking a bot that
    // hasn't spawned yet
    G_RemoveQueuedBotBegin(clientNum, g);

    let ent = clientNum as usize;
    let Some(client) = g.ents[ent].client.get() else {
        return;
    };

    // stop any following clients
    i = 0;
    while i < g.level.maxclients {
        let cl = &g.clients[i as usize];
        if cl.sess.sessionTeam == TEAM_SPECTATOR
            && cl.sess.spectatorState == SPECTATOR_FOLLOW
            && cl.sess.spectatorClient == clientNum
        {
            StopFollowing(i as usize, g);
        }
        i += 1;
    }

    // send effect if they were completely connected
    if g.clients[client].pers.connected == CON_CONNECTED && g.clients[client].sess.sessionTeam != TEAM_SPECTATOR {
        let origin = g.clients[client].ps.origin;
        let tent = G_TempEntity(&origin, EV_PLAYER_TELEPORT_OUT, g);
        g.ents[tent].s.clientNum = g.ents[ent].s.clientNum;

        // They don't get to take powerups with them!
        // Especially important for stuff like CTF flags
        TossClientItems(ent, g);
        #[cfg(missionpack)]
        {
            TossClientPersistantPowerups(ent, g);
            if g.cv.g_gametype.integer == GT_HARVESTER {
                TossClientCubes(ent, g);
            }
        }
    }

    g_logprintf!(g, c"ClientDisconnect: %i\n", clientNum);

    // if we are playing in tourney mode and losing, give a win to the other player
    if (g.cv.g_gametype.integer == GT_TOURNAMENT)
        && g.level.intermissiontime == 0
        && g.level.warmupTime == 0
        && g.level.sortedClients[1] == clientNum
    {
        let cl = g.level.sortedClients[0] as usize;
        g.clients[cl].sess.wins = g.clients[cl].sess.wins.wrapping_add(1);
        ClientUserinfoChanged(g.level.sortedClients[0], g);
    }

    trap_UnlinkEntity(&mut g.ents[ent]);
    g.ents[ent].s.modelindex = 0;
    g.ents[ent].inuse = qfalse;
    g.ents[ent].classname = Some(c"disconnected");
    g.clients[client].pers.connected = CON_DISCONNECTED;
    g.clients[client].ps.persistant[PERS_TEAM as usize] = TEAM_FREE;
    g.clients[client].sess.sessionTeam = TEAM_FREE;

    trap_SetConfigstring(CS_PLAYERS + clientNum, c"");

    CalculateRanks(g);

    if g.ents[ent].r.svFlags & SVF_BOT != 0 {
        BotAIShutdownClient(clientNum, qfalse, g);
    }
}
