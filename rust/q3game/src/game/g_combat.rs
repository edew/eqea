//! g_combat.c: damage and death. G_Damage (handicap, knockback, armor,
//! godmode, battlesuit, the hit counters, pain and die callbacks),
//! G_RadiusDamage and CanDamage for splash damage, player_die (the
//! obituary, scores and awards, dropped items, death animations), gibbing,
//! and the score plums. Missionpack adds the kamikaze death timer, the
//! invulnerability sphere effect and the cubes and persistant powerups a
//! dying player drops.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
//!
//! Found in the C:
//! - G_Damage reads the target's `client->ps.stats[STAT_ARMOR]` for the
//!   attacker's PERS_ATTACKEE_ARMOR without checking that the target has a
//!   client: a NULL dereference when a client hurts an entity with no
//!   client, health > 0 and an eType other than ET_MISSILE and ET_GENERAL.
//!   Here the armor reads as 0 then.
//! - G_Damage calls `targ->die` without checking it; a NULL die is a
//!   G_Error here instead of a jump to address 0.
//! - TossClientItems takes the weapon from `pers.cmd.weapon` (a byte from
//!   the client, 0..255): `1 << weapon` is shifted as x86 does (the count
//!   modulo 32), and `ps.ammo[weapon]` past MAX_WEAPONS (outside the
//!   array) reads as 0 here.

// The C's #ifdef MISSIONPACK leaves some variables unused or never
// reassigned in baseq3.
#![cfg_attr(not(missionpack), allow(unused_mut, unused_variables))]

use super::*;

/*
============
ScorePlum
============
*/
pub fn ScorePlum(ent: EntNum, origin: &vec3_t, score: c_int, g: &mut Game) {
    let plum = G_TempEntity(origin, EV_SCOREPLUM, g);
    let number = g.ents[ent].s.number;
    // only send this temp entity to a single client
    g.ents[plum].r.svFlags |= SVF_SINGLECLIENT;
    g.ents[plum].r.singleClient = number;
    //
    g.ents[plum].s.otherEntityNum = number;
    g.ents[plum].s.time = score;
}

/*
============
AddScore

Adds score to both the client and his team
============
*/
pub fn AddScore(ent: EntNum, origin: &vec3_t, score: c_int, g: &mut Game) {
    let Some(client) = g.ents[ent].client.get() else {
        return;
    };
    // no scoring during pre-match warmup
    if g.level.warmupTime != 0 {
        return;
    }
    // show score plum
    ScorePlum(ent, origin, score, g);
    //
    let ps = &mut g.clients[client].ps;
    ps.persistant[PERS_SCORE as usize] = ps.persistant[PERS_SCORE as usize].wrapping_add(score);
    if g.cv.g_gametype.integer == GT_TEAM {
        let team = g.clients[client].ps.persistant[PERS_TEAM as usize] as usize;
        g.level.teamScores[team] = g.level.teamScores[team].wrapping_add(score);
    }
    CalculateRanks(g);
}

/*
=================
TossClientItems

Toss the weapon and powerups for the killed player
=================
*/
pub fn TossClientItems(self_: EntNum, g: &mut Game) {
    let mut weapon: c_int;
    let mut angle: f32;
    let mut i: c_int;
    let client = g.ents[self_].client.n();

    // drop the weapon if not a gauntlet or machinegun
    weapon = g.ents[self_].s.weapon;

    // make a special check to see if they are changing to a new
    // weapon that isn't the mg or gauntlet.  Without this, a client
    // can pick up a weapon, be killed, and not drop the weapon because
    // their weapon change hasn't completed yet and they are still holding the MG.
    if weapon == WP_MACHINEGUN || weapon == WP_GRAPPLING_HOOK {
        if g.clients[client].ps.weaponstate == WEAPON_DROPPING {
            weapon = g.clients[client].pers.cmd.weapon as c_int;
        }
        // x86 shifts by the count modulo 32 (found in the C: weapon is up to 255)
        if g.clients[client].ps.stats[STAT_WEAPONS as usize] & 1i32.wrapping_shl(weapon as u32) == 0 {
            weapon = WP_NONE;
        }
    }

    // found in the C: ammo[weapon] past the array reads as 0
    let ammo = if (weapon as u32) < MAX_WEAPONS as u32 { g.clients[client].ps.ammo[weapon as usize] } else { 0 };
    if weapon > WP_MACHINEGUN && weapon != WP_GRAPPLING_HOOK && ammo != 0 {
        // find the item type for this weapon
        let item = BG_FindItemForWeapon(weapon);

        // spawn the item
        Drop_Item(self_, item, 0.0, g);
    }

    // drop all the powerups if not in teamplay
    if g.cv.g_gametype.integer != GT_TEAM {
        angle = 45.0;
        i = 1;
        while i < PW_NUM_POWERUPS {
            if g.clients[client].ps.powerups[i as usize] > g.level.time {
                let Some(item) = BG_FindItemForPowerup(i) else {
                    i += 1;
                    continue;
                };
                let drop = Drop_Item(self_, item, angle, g);
                // decide how many seconds it has left
                g.ents[drop].count = g.clients[client].ps.powerups[i as usize].wrapping_sub(g.level.time) / 1000;
                if g.ents[drop].count < 1 {
                    g.ents[drop].count = 1;
                }
                angle += 45.0;
            }
            i += 1;
        }
    }
}

/*
=================
TossClientCubes
=================
*/
#[cfg(missionpack)]
pub fn TossClientCubes(self_: EntNum, g: &mut Game) {
    let item: usize;
    let mut velocity: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let client = g.ents[self_].client.n();

    g.clients[client].ps.generic1 = 0;

    // this should never happen but we should never
    // get the server to crash due to skull being spawned in
    if G_EntitiesFree(g) == 0 {
        return;
    }

    if g.clients[client].sess.sessionTeam == TEAM_RED {
        item = BG_FindItem(c"Red Cube").expect("Red Cube");
    } else {
        item = BG_FindItem(c"Blue Cube").expect("Blue Cube");
    }

    angles[YAW] = (g.level.time % 360) as f32;
    angles[PITCH] = 0.0; // always forward
    angles[ROLL] = 0.0;

    AngleVectors(&angles, Some(&mut velocity), None, None);
    let v = velocity;
    VectorScale(&v, 150.0, &mut velocity);
    velocity[2] += 200.0 + crandom() * 50.0;

    if let Some(obelisk) = g.neutralObelisk.get() {
        VectorCopy(&g.ents[obelisk].s.pos.trBase, &mut origin);
        origin[2] += 44.0;
    } else {
        VectorClear(&mut origin);
    }

    let drop = LaunchItem(item, &origin, &velocity, g);

    g.ents[drop].nextthink = g.level.time.wrapping_add(g.cv.g_cubeTimeout.integer.wrapping_mul(1000));
    g.ents[drop].think = Some(G_FreeEntity);
    g.ents[drop].spawnflags = g.clients[client].sess.sessionTeam;
}

/*
=================
TossClientPersistantPowerups
=================
*/
#[cfg(missionpack)]
pub fn TossClientPersistantPowerups(ent: EntNum, g: &mut Game) {
    let Some(client) = g.ents[ent].client.get() else {
        return;
    };

    let Some(powerup) = g.clients[client].persistantPowerup.get() else {
        return;
    };

    g.ents[powerup].r.svFlags &= !SVF_NOCLIENT;
    g.ents[powerup].s.eFlags &= !EF_NODRAW;
    g.ents[powerup].r.contents = CONTENTS_TRIGGER;
    trap_LinkEntity(&mut g.ents[powerup]);

    g.clients[client].ps.stats[STAT_PERSISTANT_POWERUP as usize] = 0;
    g.clients[client].persistantPowerup = EntIdx::NONE;
}

/*
==================
LookAtKiller
==================
*/
#[allow(unused_assignments)] // angles is computed and never used, as in the C
pub fn LookAtKiller(self_: EntNum, inflictor: EntNum, attacker: EntNum, g: &mut Game) {
    let mut dir: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    let client = g.ents[self_].client.n();

    if attacker != self_ {
        VectorSubtract(&g.ents[attacker].s.pos.trBase, &g.ents[self_].s.pos.trBase, &mut dir);
    } else if inflictor != self_ {
        VectorSubtract(&g.ents[inflictor].s.pos.trBase, &g.ents[self_].s.pos.trBase, &mut dir);
    } else {
        g.clients[client].ps.stats[STAT_DEAD_YAW as usize] = c_ftoi(g.ents[self_].s.angles[YAW]);
        return;
    }

    g.clients[client].ps.stats[STAT_DEAD_YAW as usize] = c_ftoi(vectoyaw(&dir));

    angles[YAW] = vectoyaw(&dir);
    angles[PITCH] = 0.0;
    angles[ROLL] = 0.0;
}

/*
==================
GibEntity
==================
*/
pub fn GibEntity(self_: EntNum, killer: c_int, g: &mut Game) {
    //if this entity still has kamikaze
    if g.ents[self_].s.eFlags & EF_KAMIKAZE != 0 {
        // check if there is a kamikaze timer around for this owner
        let mut i: c_int = 0;
        while i < MAX_GENTITIES {
            let ent = i as usize;
            i += 1;
            if g.ents[ent].inuse == 0 {
                continue;
            }
            if g.ents[ent].activator.get() != Some(self_) {
                continue;
            }
            if g.ents[ent].classname != Some(c"kamikaze timer") {
                continue;
            }
            G_FreeEntity(ent, g);
            break;
        }
    }
    G_AddEvent(self_, EV_GIB_PLAYER, killer, g);
    g.ents[self_].takedamage = qfalse;
    g.ents[self_].s.eType = ET_INVISIBLE;
    g.ents[self_].r.contents = 0;
}

/*
==================
body_die
==================
*/
pub fn body_die(self_: EntNum, _inflictor: EntNum, _attacker: EntNum, _damage: c_int, _meansOfDeath: c_int, g: &mut Game) {
    if g.ents[self_].health > GIB_HEALTH {
        return;
    }
    if g.cv.g_blood.integer == 0 {
        g.ents[self_].health = GIB_HEALTH + 1;
        return;
    }

    GibEntity(self_, 0, g);
}

#[cfg(not(missionpack))]
const MOD_NAMES_COUNT: usize = 24;
#[cfg(missionpack)]
const MOD_NAMES_COUNT: usize = 29;

// these are just for logging, the client prints its own messages
pub static modNames: [&CStr; MOD_NAMES_COUNT] = [
    c"MOD_UNKNOWN",
    c"MOD_SHOTGUN",
    c"MOD_GAUNTLET",
    c"MOD_MACHINEGUN",
    c"MOD_GRENADE",
    c"MOD_GRENADE_SPLASH",
    c"MOD_ROCKET",
    c"MOD_ROCKET_SPLASH",
    c"MOD_PLASMA",
    c"MOD_PLASMA_SPLASH",
    c"MOD_RAILGUN",
    c"MOD_LIGHTNING",
    c"MOD_BFG",
    c"MOD_BFG_SPLASH",
    c"MOD_WATER",
    c"MOD_SLIME",
    c"MOD_LAVA",
    c"MOD_CRUSH",
    c"MOD_TELEFRAG",
    c"MOD_FALLING",
    c"MOD_SUICIDE",
    c"MOD_TARGET_LASER",
    c"MOD_TRIGGER_HURT",
    #[cfg(missionpack)]
    c"MOD_NAIL",
    #[cfg(missionpack)]
    c"MOD_CHAINGUN",
    #[cfg(missionpack)]
    c"MOD_PROXIMITY_MINE",
    #[cfg(missionpack)]
    c"MOD_KAMIKAZE",
    #[cfg(missionpack)]
    c"MOD_JUICED",
    c"MOD_GRAPPLE",
];

/*
==================
Kamikaze_DeathActivate
==================
*/
#[cfg(missionpack)]
pub fn Kamikaze_DeathActivate(ent: EntNum, g: &mut Game) {
    G_StartKamikaze(ent, g);
    G_FreeEntity(ent, g);
}

/*
==================
Kamikaze_DeathTimer
==================
*/
#[cfg(missionpack)]
pub fn Kamikaze_DeathTimer(self_: EntNum, g: &mut Game) {
    let ent = G_Spawn(g);
    g.ents[ent].classname = Some(c"kamikaze timer");
    let base = g.ents[self_].s.pos.trBase;
    VectorCopy(&base, &mut g.ents[ent].s.pos.trBase);
    g.ents[ent].r.svFlags |= SVF_NOCLIENT;
    g.ents[ent].think = Some(Kamikaze_DeathActivate);
    g.ents[ent].nextthink = g.level.time.wrapping_add(5 * 1000);

    g.ents[ent].activator = EntIdx::some(self_);
}

/*
==================
CheckAlmostCapture
==================
*/
pub fn CheckAlmostCapture(self_: EntNum, attacker: EntNum, g: &mut Game) {
    let mut dir: vec3_t = [0.0; 3];
    let classname: &CStr;
    let client = g.ents[self_].client.n();

    // if this player was carrying a flag
    if g.clients[client].ps.powerups[PW_REDFLAG as usize] != 0
        || g.clients[client].ps.powerups[PW_BLUEFLAG as usize] != 0
        || g.clients[client].ps.powerups[PW_NEUTRALFLAG as usize] != 0
    {
        // get the goal flag this player should have been going for
        if g.cv.g_gametype.integer == GT_CTF {
            if g.clients[client].sess.sessionTeam == TEAM_BLUE {
                classname = c"team_CTF_blueflag";
            } else {
                classname = c"team_CTF_redflag";
            }
        } else {
            if g.clients[client].sess.sessionTeam == TEAM_BLUE {
                classname = c"team_CTF_redflag";
            } else {
                classname = c"team_CTF_blueflag";
            }
        }
        let mut ent: Option<EntNum> = None;
        loop {
            ent = G_Find(ent, |e| e.classname, classname, g);
            match ent {
                Some(e) if g.ents[e].flags & FL_DROPPED_ITEM != 0 => continue,
                _ => break,
            }
        }
        // if we found the destination flag and it's not picked up
        if let Some(ent) = ent {
            if g.ents[ent].r.svFlags & SVF_NOCLIENT == 0 {
                // if the player was *very* close
                VectorSubtract(&g.clients[client].ps.origin, &g.ents[ent].s.origin, &mut dir);
                if VectorLength(&dir) < 200.0 {
                    g.clients[client].ps.persistant[PERS_PLAYEREVENTS as usize] ^= PLAYEREVENT_HOLYSHIT;
                    if let Some(ac) = g.ents[attacker].client.get() {
                        g.clients[ac].ps.persistant[PERS_PLAYEREVENTS as usize] ^= PLAYEREVENT_HOLYSHIT;
                    }
                }
            }
        }
    }
}

/*
==================
CheckAlmostScored
==================
*/
pub fn CheckAlmostScored(self_: EntNum, attacker: EntNum, g: &mut Game) {
    let mut dir: vec3_t = [0.0; 3];
    let classname: &CStr;
    let client = g.ents[self_].client.n();

    // if the player was carrying cubes
    if g.clients[client].ps.generic1 != 0 {
        if g.clients[client].sess.sessionTeam == TEAM_BLUE {
            classname = c"team_redobelisk";
        } else {
            classname = c"team_blueobelisk";
        }
        let ent = G_Find(None, |e| e.classname, classname, g);
        // if we found the destination obelisk
        if let Some(ent) = ent {
            // if the player was *very* close
            VectorSubtract(&g.clients[client].ps.origin, &g.ents[ent].s.origin, &mut dir);
            if VectorLength(&dir) < 200.0 {
                g.clients[client].ps.persistant[PERS_PLAYEREVENTS as usize] ^= PLAYEREVENT_HOLYSHIT;
                if let Some(ac) = g.ents[attacker].client.get() {
                    g.clients[ac].ps.persistant[PERS_PLAYEREVENTS as usize] ^= PLAYEREVENT_HOLYSHIT;
                }
            }
        }
    }
}

/*
==================
player_die
==================
*/
pub fn player_die(
    self_: EntNum,
    inflictor: EntNum,
    attacker: EntNum,
    _damage: c_int,
    meansOfDeath: c_int,
    g: &mut Game,
) {
    let anim: c_int;
    let contents: c_int;
    let mut killer: c_int;
    let mut killerName: CString;
    let obit: &CStr;

    let client = g.ents[self_].client.n();

    if g.clients[client].ps.pm_type == PM_DEAD {
        return;
    }

    if g.level.intermissiontime != 0 {
        return;
    }

    // check for an almost capture
    CheckAlmostCapture(self_, attacker, g);
    // check for a player that almost brought in cubes
    CheckAlmostScored(self_, attacker, g);

    if let Some(hook) = g.clients[client].hook.get() {
        Weapon_HookFree(hook, g);
    }
    #[cfg(missionpack)]
    {
        if (g.clients[client].ps.eFlags & EF_TICKING) != 0 {
            if let Some(activator) = g.ents[self_].activator.get() {
                g.clients[client].ps.eFlags &= !EF_TICKING;
                g.ents[activator].think = Some(G_FreeEntity);
                g.ents[activator].nextthink = g.level.time;
            }
        }
    }
    g.clients[client].ps.pm_type = PM_DEAD;

    // the attacker is never NULL here (G_Damage and the callers pass an entity)
    killer = g.ents[attacker].s.number;
    if let Some(ac) = g.ents[attacker].client.get() {
        killerName = cstr(&g.clients[ac].pers.netname).to_owned();
    } else {
        killerName = CString::from(c"<non-client>");
    }

    if killer < 0 || killer >= MAX_CLIENTS {
        killer = ENTITYNUM_WORLD;
        killerName = CString::from(c"<world>");
    }

    if meansOfDeath < 0 || meansOfDeath as usize >= MOD_NAMES_COUNT {
        obit = c"<bad obituary>";
    } else {
        obit = modNames[meansOfDeath as usize];
    }

    g_logprintf!(
        g,
        c"Kill: %i %i %i: %s killed %s by %s\n",
        killer,
        g.ents[self_].s.number,
        meansOfDeath,
        killerName,
        g.clients[client].pers.netname,
        obit,
    );

    // broadcast the death event to everyone
    let org = g.ents[self_].r.currentOrigin;
    let ent = G_TempEntity(&org, EV_OBITUARY, g);
    g.ents[ent].s.eventParm = meansOfDeath;
    g.ents[ent].s.otherEntityNum = g.ents[self_].s.number;
    g.ents[ent].s.otherEntityNum2 = killer;
    g.ents[ent].r.svFlags = SVF_BROADCAST; // send to everyone

    g.ents[self_].enemy = EntIdx::some(attacker);

    g.clients[client].ps.persistant[PERS_KILLED as usize] =
        g.clients[client].ps.persistant[PERS_KILLED as usize].wrapping_add(1);

    if let Some(aclient) = g.ents[attacker].client.get() {
        g.clients[aclient].lastkilled_client = g.ents[self_].s.number;

        if attacker == self_ || OnSameTeam(self_, attacker, g) != 0 {
            AddScore(attacker, &org, -1, g);
        } else {
            AddScore(attacker, &org, 1, g);

            if meansOfDeath == MOD_GAUNTLET {
                // play humiliation on player
                g.clients[aclient].ps.persistant[PERS_GAUNTLET_FRAG_COUNT as usize] =
                    g.clients[aclient].ps.persistant[PERS_GAUNTLET_FRAG_COUNT as usize].wrapping_add(1);

                // add the sprite over the player's head
                g.clients[aclient].ps.eFlags &= !(EF_AWARD_IMPRESSIVE
                    | EF_AWARD_EXCELLENT
                    | EF_AWARD_GAUNTLET
                    | EF_AWARD_ASSIST
                    | EF_AWARD_DEFEND
                    | EF_AWARD_CAP);
                g.clients[aclient].ps.eFlags |= EF_AWARD_GAUNTLET;
                g.clients[aclient].rewardTime = g.level.time.wrapping_add(REWARD_SPRITE_TIME);

                // also play humiliation on target
                g.clients[client].ps.persistant[PERS_PLAYEREVENTS as usize] ^= PLAYEREVENT_GAUNTLETREWARD;
            }

            // check for two kills in a short amount of time
            // if this is close enough to the last kill, give a reward sound
            if g.level.time.wrapping_sub(g.clients[aclient].lastKillTime) < CARNAGE_REWARD_TIME {
                // play excellent on player
                g.clients[aclient].ps.persistant[PERS_EXCELLENT_COUNT as usize] =
                    g.clients[aclient].ps.persistant[PERS_EXCELLENT_COUNT as usize].wrapping_add(1);

                // add the sprite over the player's head
                g.clients[aclient].ps.eFlags &= !(EF_AWARD_IMPRESSIVE
                    | EF_AWARD_EXCELLENT
                    | EF_AWARD_GAUNTLET
                    | EF_AWARD_ASSIST
                    | EF_AWARD_DEFEND
                    | EF_AWARD_CAP);
                g.clients[aclient].ps.eFlags |= EF_AWARD_EXCELLENT;
                g.clients[aclient].rewardTime = g.level.time.wrapping_add(REWARD_SPRITE_TIME);
            }
            g.clients[aclient].lastKillTime = g.level.time;
        }
    } else {
        AddScore(self_, &org, -1, g);
    }

    // Add team bonuses
    Team_FragBonuses(self_, inflictor, attacker, g);

    // if I committed suicide, the flag does not fall, it returns.
    if meansOfDeath == MOD_SUICIDE {
        if g.clients[client].ps.powerups[PW_NEUTRALFLAG as usize] != 0 {
            // only happens in One Flag CTF
            Team_ReturnFlag(TEAM_FREE, g);
            g.clients[client].ps.powerups[PW_NEUTRALFLAG as usize] = 0;
        } else if g.clients[client].ps.powerups[PW_REDFLAG as usize] != 0 {
            // only happens in standard CTF
            Team_ReturnFlag(TEAM_RED, g);
            g.clients[client].ps.powerups[PW_REDFLAG as usize] = 0;
        } else if g.clients[client].ps.powerups[PW_BLUEFLAG as usize] != 0 {
            // only happens in standard CTF
            Team_ReturnFlag(TEAM_BLUE, g);
            g.clients[client].ps.powerups[PW_BLUEFLAG as usize] = 0;
        }
    }

    // if client is in a nodrop area, don't drop anything (but return CTF flags!)
    contents = { let a0 = g.ents[self_].r.currentOrigin; trap_PointContents(&a0, -1, g) };
    if contents & CONTENTS_NODROP as c_int == 0 {
        TossClientItems(self_, g);
    } else {
        if g.clients[client].ps.powerups[PW_NEUTRALFLAG as usize] != 0 {
            // only happens in One Flag CTF
            Team_ReturnFlag(TEAM_FREE, g);
        } else if g.clients[client].ps.powerups[PW_REDFLAG as usize] != 0 {
            // only happens in standard CTF
            Team_ReturnFlag(TEAM_RED, g);
        } else if g.clients[client].ps.powerups[PW_BLUEFLAG as usize] != 0 {
            // only happens in standard CTF
            Team_ReturnFlag(TEAM_BLUE, g);
        }
    }
    #[cfg(missionpack)]
    {
        TossClientPersistantPowerups(self_, g);
        if g.cv.g_gametype.integer == GT_HARVESTER {
            TossClientCubes(self_, g);
        }
    }

    Cmd_Score_f(self_, g); // show scores
                           // send updated scores to any clients that are following this one,
                           // or they would get stale scoreboards
    let mut i: c_int = 0;
    while i < g.level.maxclients {
        let c = &g.clients[i as usize];
        if c.pers.connected != CON_CONNECTED {
            i += 1;
            continue;
        }
        if c.sess.sessionTeam != TEAM_SPECTATOR {
            i += 1;
            continue;
        }
        if c.sess.spectatorClient == g.ents[self_].s.number {
            Cmd_Score_f(i as usize, g);
        }
        i += 1;
    }

    g.ents[self_].takedamage = qtrue; // can still be gibbed

    g.ents[self_].s.weapon = WP_NONE;
    g.ents[self_].s.powerups = 0;
    g.ents[self_].r.contents = CONTENTS_CORPSE;

    g.ents[self_].s.angles[0] = 0.0;
    g.ents[self_].s.angles[2] = 0.0;
    LookAtKiller(self_, inflictor, attacker, g);

    let angles = g.ents[self_].s.angles;
    VectorCopy(&angles, &mut g.clients[client].ps.viewangles);

    g.ents[self_].s.loopSound = 0;

    g.ents[self_].r.maxs[2] = -8.0;

    // don't allow respawn until the death anim is done
    // g_forcerespawn may force spawning at some later time
    g.clients[client].respawnTime = g.level.time.wrapping_add(1700);

    // remove powerups
    g.clients[client].ps.powerups = [0; 16];

    // never gib in a nodrop
    if (g.ents[self_].health <= GIB_HEALTH && contents & CONTENTS_NODROP as c_int == 0 && g.cv.g_blood.integer != 0)
        || meansOfDeath == MOD_SUICIDE
    {
        // gib death
        GibEntity(self_, killer, g);
    } else {
        // normal death

        match g.player_die_i {
            0 => {
                anim = BOTH_DEATH1;
            }
            1 => {
                anim = BOTH_DEATH2;
            }
            _ => {
                anim = BOTH_DEATH3;
            }
        }

        // for the no-blood option, we need to prevent the health
        // from going to gib level
        if g.ents[self_].health <= GIB_HEALTH {
            g.ents[self_].health = GIB_HEALTH + 1;
        }

        let ps = &mut g.clients[client].ps;
        ps.legsAnim = ((ps.legsAnim & ANIM_TOGGLEBIT) ^ ANIM_TOGGLEBIT) | anim;
        ps.torsoAnim = ((ps.torsoAnim & ANIM_TOGGLEBIT) ^ ANIM_TOGGLEBIT) | anim;

        G_AddEvent(self_, EV_DEATH1 + g.player_die_i, killer, g);

        // the body can still be gibbed
        g.ents[self_].die = Some(body_die);

        // globally cycle through the different death animations
        g.player_die_i = (g.player_die_i + 1) % 3;

        #[cfg(missionpack)]
        {
            if g.ents[self_].s.eFlags & EF_KAMIKAZE != 0 {
                Kamikaze_DeathTimer(self_, g);
            }
        }
    }

    trap_LinkEntity(&mut g.ents[self_]);
}

/*
================
CheckArmor
================
*/
pub fn CheckArmor(ent: EntNum, damage: c_int, dflags: c_int, g: &mut Game) -> c_int {
    let mut save: c_int;
    let count: c_int;

    if damage == 0 {
        return 0;
    }

    let Some(client) = g.ents[ent].client.get() else {
        return 0;
    };

    if dflags & DAMAGE_NO_ARMOR != 0 {
        return 0;
    }

    // armor
    count = g.clients[client].ps.stats[STAT_ARMOR as usize];
    save = c_ftoi((damage as f32 * ARMOR_PROTECTION as f32).ceil());
    if save >= count {
        save = count;
    }

    if save == 0 {
        return 0;
    }

    g.clients[client].ps.stats[STAT_ARMOR as usize] =
        g.clients[client].ps.stats[STAT_ARMOR as usize].wrapping_sub(save);

    save
}

/*
================
RaySphereIntersections
================
*/
#[cfg_attr(not(missionpack), allow(dead_code))] // MISSIONPACK code uses it
pub fn RaySphereIntersections(
    origin: &vec3_t,
    radius: f32,
    point: &vec3_t,
    dir: &mut vec3_t,
    intersections: &mut [vec3_t; 2],
) -> c_int {
    let b: f32;
    let c: f32;
    let d: f32;
    let mut t: f32;

    //	| origin - (point + t * dir) | = radius
    //	a = dir[0]^2 + dir[1]^2 + dir[2]^2;
    //	b = 2 * (dir[0] * (point[0] - origin[0]) + dir[1] * (point[1] - origin[1]) + dir[2] * (point[2] - origin[2]));
    //	c = (point[0] - origin[0])^2 + (point[1] - origin[1])^2 + (point[2] - origin[2])^2 - radius^2;

    // normalize dir so a = 1
    VectorNormalize(dir);
    let (o, p, v) = (origin, point, &*dir);
    b = 2.0 * (v[0] * (p[0] - o[0]) + v[1] * (p[1] - o[1]) + v[2] * (p[2] - o[2]));
    c = (p[0] - o[0]) * (p[0] - o[0]) + (p[1] - o[1]) * (p[1] - o[1]) + (p[2] - o[2]) * (p[2] - o[2])
        - radius * radius;

    d = b * b - 4.0 * c;
    if d > 0.0 {
        t = (-b + d.sqrt()) / 2.0;
        VectorMA(point, t, dir, &mut intersections[0]);
        t = (-b - d.sqrt()) / 2.0;
        VectorMA(point, t, dir, &mut intersections[1]);
        return 2;
    } else if d == 0.0 {
        t = (-b) / 2.0;
        VectorMA(point, t, dir, &mut intersections[0]);
        return 1;
    }
    0
}

/*
================
G_InvulnerabilityEffect
================
*/
#[cfg(missionpack)]
pub fn G_InvulnerabilityEffect(
    targ: EntNum,
    dir: &vec3_t,
    point: &vec3_t,
    impactpoint: Option<&mut vec3_t>,
    bouncedir: Option<&mut vec3_t>,
    g: &mut Game,
) -> c_int {
    let mut intersections: [vec3_t; 2] = [[0.0; 3]; 2];
    let mut vec: vec3_t = [0.0; 3];
    let n: c_int;

    let Some(client) = g.ents[targ].client.get() else {
        return qfalse as c_int;
    };
    VectorCopy(dir, &mut vec);
    VectorInverse(&mut vec);
    // sphere model radius = 42 units
    let porigin = g.clients[client].ps.origin;
    n = RaySphereIntersections(&porigin, 42.0, point, &mut vec, &mut intersections);
    if n > 0 {
        let impact = G_TempEntity(&porigin, EV_INVUL_IMPACT, g);
        VectorSubtract(&intersections[0], &porigin, &mut vec);
        let mut angles = g.ents[impact].s.angles;
        vectoangles(&vec, &mut angles);
        g.ents[impact].s.angles = angles;
        g.ents[impact].s.angles[0] += 90.0;
        if g.ents[impact].s.angles[0] > 360.0 {
            g.ents[impact].s.angles[0] -= 360.0;
        }
        if let Some(impactpoint) = impactpoint {
            VectorCopy(&intersections[0], impactpoint);
        }
        if let Some(bouncedir) = bouncedir {
            VectorCopy(&vec, bouncedir);
            VectorNormalize(bouncedir);
        }
        qtrue as c_int
    } else {
        qfalse as c_int
    }
}

/*
============
T_Damage

targ		entity that is being damaged
inflictor	entity that is causing the damage
attacker	entity that caused the inflictor to damage targ
    example: targ=monster, inflictor=rocket, attacker=player

dir			direction of the attack for knockback
point		point at which the damage is being inflicted, used for headshots
damage		amount of damage being inflicted
knockback	force to be applied against targ as a result of the damage

inflictor, attacker, dir, and point can be NULL for environmental effects

dflags		these flags are used to control how T_Damage works
    DAMAGE_RADIUS			damage was indirect (from a nearby explosion)
    DAMAGE_NO_ARMOR			armor does not protect from this damage
    DAMAGE_NO_KNOCKBACK		do not affect velocity, just view angles
    DAMAGE_NO_PROTECTION	kills godmode, armor, everything
============
*/
pub fn G_Damage(
    targ: EntNum,
    inflictor: Option<EntNum>,
    attacker: Option<EntNum>,
    dir: Option<&vec3_t>,
    point: Option<&vec3_t>,
    mut damage: c_int,
    mut dflags: c_int,
    mod_: c_int,
    g: &mut Game,
) {
    let mut take: c_int;
    let _save: c_int;
    let asave: c_int;
    let mut knockback: c_int;
    let mut max: c_int;
    #[cfg(missionpack)]
    let mut bouncedir: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut impactpoint: vec3_t = [0.0; 3];

    if g.ents[targ].takedamage == 0 {
        return;
    }

    // the intermission has allready been qualified for, so don't
    // allow any extra scoring
    if g.level.intermissionQueued != 0 {
        return;
    }
    #[cfg(missionpack)]
    {
        if let Some(tc) = g.ents[targ].client.get() {
            if mod_ != MOD_JUICED {
                if g.clients[tc].invulnerabilityTime > g.level.time {
                    if let (Some(dir), Some(point)) = (dir, point) {
                        G_InvulnerabilityEffect(
                            targ,
                            dir,
                            point,
                            Some(&mut impactpoint),
                            Some(&mut bouncedir),
                            g,
                        );
                    }
                    return;
                }
            }
        }
    }
    let inflictor = inflictor.unwrap_or(ENTITYNUM_WORLD as usize);
    let attacker = attacker.unwrap_or(ENTITYNUM_WORLD as usize);

    // shootable doors / buttons don't actually have any health
    if g.ents[targ].s.eType == ET_MOVER {
        if let Some(use_) = g.ents[targ].use_ {
            if g.ents[targ].moverState == MOVER_POS1 {
                use_(targ, inflictor, Some(attacker), g);
            }
        }
        return;
    }
    #[cfg(missionpack)]
    {
        if g.cv.g_gametype.integer == GT_OBELISK && CheckObeliskAttack(targ, attacker, g) != 0 {
            return;
        }
    }
    // reduce damage by the attacker's handicap value
    // unless they are rocket jumping
    if let Some(ac) = g.ents[attacker].client.get() {
        if attacker != targ {
            max = g.clients[ac].ps.stats[STAT_MAX_HEALTH as usize];
            #[cfg(missionpack)]
            {
                let pp = g.clients[ac].ps.stats[STAT_PERSISTANT_POWERUP as usize];
                if bg_itemlist_giTag(pp) == PW_GUARD {
                    max /= 2;
                }
            }
            damage = damage.wrapping_mul(max) / 100;
        }
    }

    let client = g.ents[targ].client.get();

    if let Some(client) = client {
        if g.clients[client].noclip != 0 {
            return;
        }
    }

    // dir is normalized (the C does it in place, in the caller's vector)
    let mut dirv: vec3_t;
    let dir = match dir {
        None => {
            dflags |= DAMAGE_NO_KNOCKBACK;
            None
        }
        Some(d) => {
            dirv = *d;
            VectorNormalize(&mut dirv);
            Some(&dirv)
        }
    };

    knockback = damage;
    if knockback > 200 {
        knockback = 200;
    }
    if g.ents[targ].flags & FL_NO_KNOCKBACK != 0 {
        knockback = 0;
    }
    if dflags & DAMAGE_NO_KNOCKBACK != 0 {
        knockback = 0;
    }

    // figure momentum add, even if the damage won't be taken
    if knockback != 0 {
        if let Some(tc) = g.ents[targ].client.get() {
            let mut kvel: vec3_t = [0.0; 3];
            let mass: f32;

            mass = 200.0;

            VectorScale(dir.unwrap(), g.cv.g_knockback.value * knockback as f32 / mass, &mut kvel);
            let v = g.clients[tc].ps.velocity;
            VectorAdd(&v, &kvel, &mut g.clients[tc].ps.velocity);

            // set the timer so that the other client can't cancel
            // out the movement immediately
            if g.clients[tc].ps.pm_time == 0 {
                let mut t: c_int;

                t = knockback * 2;
                if t < 50 {
                    t = 50;
                }
                if t > 200 {
                    t = 200;
                }
                g.clients[tc].ps.pm_time = t;
                g.clients[tc].ps.pm_flags |= PMF_TIME_KNOCKBACK;
            }
        }
    }

    // check for completely getting out of the damage
    if dflags & DAMAGE_NO_PROTECTION == 0 {
        // if TF_NO_FRIENDLY_FIRE is set, don't do damage to the target
        // if the attacker was on the same team
        #[cfg(missionpack)]
        let same_team = mod_ != MOD_JUICED
            && targ != attacker
            && dflags & DAMAGE_NO_TEAM_PROTECTION == 0
            && OnSameTeam(targ, attacker, g) != 0;
        #[cfg(not(missionpack))]
        let same_team = targ != attacker && OnSameTeam(targ, attacker, g) != 0;
        if same_team {
            if g.cv.g_friendlyFire.integer == 0 {
                return;
            }
        }
        #[cfg(missionpack)]
        {
            if mod_ == MOD_PROXIMITY_MINE {
                if let Some(parent) = g.ents[inflictor].parent.get() {
                    if OnSameTeam(targ, parent, g) != 0 {
                        return;
                    }
                }
                if targ == attacker {
                    return;
                }
            }
        }

        // check for godmode
        if g.ents[targ].flags & FL_GODMODE != 0 {
            return;
        }
    }

    // battlesuit protects from all radius damage (but takes knockback)
    // and protects 50% against all damage
    if let Some(client) = client {
        if g.clients[client].ps.powerups[PW_BATTLESUIT as usize] != 0 {
            G_AddEvent(targ, EV_POWERUP_BATTLESUIT, 0, g);
            if (dflags & DAMAGE_RADIUS) != 0 || (mod_ == MOD_FALLING) {
                return;
            }
            damage = c_ftoi(damage as f32 * 0.5);
        }
    }

    // add to the attacker's hit counter (if the target isn't a general entity like a prox mine)
    if let Some(ac) = g.ents[attacker].client.get() {
        if targ != attacker
            && g.ents[targ].health > 0
            && g.ents[targ].s.eType != ET_MISSILE
            && g.ents[targ].s.eType != ET_GENERAL
        {
            if OnSameTeam(targ, attacker, g) != 0 {
                g.clients[ac].ps.persistant[PERS_HITS as usize] =
                    g.clients[ac].ps.persistant[PERS_HITS as usize].wrapping_sub(1);
            } else {
                g.clients[ac].ps.persistant[PERS_HITS as usize] =
                    g.clients[ac].ps.persistant[PERS_HITS as usize].wrapping_add(1);
            }
            // found in the C: client can be NULL here; its armor reads as 0
            let armor = match client {
                None => 0,
                Some(client) => g.clients[client].ps.stats[STAT_ARMOR as usize],
            };
            g.clients[ac].ps.persistant[PERS_ATTACKEE_ARMOR as usize] = (g.ents[targ].health << 8) | armor;
        }
    }

    // always give half damage if hurting self
    // calculated after knockback, so rocket jumping works
    if targ == attacker {
        damage = c_ftoi(damage as f32 * 0.5);
    }

    if damage < 1 {
        damage = 1;
    }
    take = damage;
    _save = 0;

    // save some from armor
    asave = CheckArmor(targ, take, dflags, g);
    take -= asave;

    if g.cv.g_debugDamage.integer != 0 {
        g_printf!(
            c"%i: client:%i health:%i damage:%i armor:%i\n",
            g.level.time,
            g.ents[targ].s.number,
            g.ents[targ].health,
            take,
            asave,
        );
    }

    // add to the damage inflicted on a player this frame
    // the total will be turned into screen blends and view angle kicks
    // at the end of the frame
    if let Some(client) = client {
        let attacker_number = g.ents[attacker].s.number;
        let current_origin = g.ents[targ].r.currentOrigin;
        let c = &mut g.clients[client];
        c.ps.persistant[PERS_ATTACKER as usize] = attacker_number;
        c.damage_armor = c.damage_armor.wrapping_add(asave);
        c.damage_blood = c.damage_blood.wrapping_add(take);
        c.damage_knockback = c.damage_knockback.wrapping_add(knockback);
        if let Some(dir) = dir {
            VectorCopy(dir, &mut c.damage_from);
            c.damage_fromWorld = qfalse;
        } else {
            VectorCopy(&current_origin, &mut c.damage_from);
            c.damage_fromWorld = qtrue;
        }
    }

    // See if it's the player hurting the emeny flag carrier
    #[cfg(missionpack)]
    let ctf = g.cv.g_gametype.integer == GT_CTF || g.cv.g_gametype.integer == GT_1FCTF;
    #[cfg(not(missionpack))]
    let ctf = g.cv.g_gametype.integer == GT_CTF;
    if ctf {
        Team_CheckHurtCarrier(targ, attacker, g);
    }

    if let Some(tc) = g.ents[targ].client.get() {
        // set the last client who damaged the target
        g.clients[tc].lasthurt_client = g.ents[attacker].s.number;
        g.clients[tc].lasthurt_mod = mod_;
    }

    // do the damage
    if take != 0 {
        g.ents[targ].health = g.ents[targ].health.wrapping_sub(take);
        if let Some(tc) = g.ents[targ].client.get() {
            g.clients[tc].ps.stats[STAT_HEALTH as usize] = g.ents[targ].health;
        }

        if g.ents[targ].health <= 0 {
            if client.is_some() {
                g.ents[targ].flags |= FL_NO_KNOCKBACK;
            }

            if g.ents[targ].health < -999 {
                g.ents[targ].health = -999;
            }

            g.ents[targ].enemy = EntIdx::some(attacker);
            match g.ents[targ].die {
                Some(die) => die(targ, inflictor, attacker, take, mod_, g),
                // found in the C: a NULL die is called
                None => g_error!(c"G_Damage: %s has no die function", g.ents[targ].classname.unwrap_or(c"(null)")),
            }
            return;
        } else if let Some(pain) = g.ents[targ].pain {
            pain(targ, attacker, take, g);
        }
    }
}

/*
============
CanDamage

Returns qtrue if the inflictor can directly damage the target.  Used for
explosions and melee attacks.
============
*/
pub fn CanDamage(targ: EntNum, origin: &vec3_t, g: &mut Game) -> qboolean {
    let mut dest: vec3_t = [0.0; 3];
    let mut tr: trace_t;
    let mut midpoint: vec3_t = [0.0; 3];
    let vo = &vec3_origin;

    // use the midpoint of the bounds instead of the origin, because
    // bmodels may have their origin is 0,0,0
    VectorAdd(&g.ents[targ].r.absmin, &g.ents[targ].r.absmax, &mut midpoint);
    let m = midpoint;
    VectorScale(&m, 0.5, &mut midpoint);

    VectorCopy(&midpoint, &mut dest);
    tr = trap_Trace(origin, Some(vo), Some(vo), &dest, ENTITYNUM_NONE, MASK_SOLID, g);
    if tr.fraction == 1.0 || tr.entityNum == g.ents[targ].s.number {
        return qtrue;
    }

    // this should probably check in the plane of projection,
    // rather than in world coordinate, and also include Z
    VectorCopy(&midpoint, &mut dest);
    dest[0] += 15.0;
    dest[1] += 15.0;
    tr = trap_Trace(origin, Some(vo), Some(vo), &dest, ENTITYNUM_NONE, MASK_SOLID, g);
    if tr.fraction == 1.0 {
        return qtrue;
    }

    VectorCopy(&midpoint, &mut dest);
    dest[0] += 15.0;
    dest[1] -= 15.0;
    tr = trap_Trace(origin, Some(vo), Some(vo), &dest, ENTITYNUM_NONE, MASK_SOLID, g);
    if tr.fraction == 1.0 {
        return qtrue;
    }

    VectorCopy(&midpoint, &mut dest);
    dest[0] -= 15.0;
    dest[1] += 15.0;
    tr = trap_Trace(origin, Some(vo), Some(vo), &dest, ENTITYNUM_NONE, MASK_SOLID, g);
    if tr.fraction == 1.0 {
        return qtrue;
    }

    VectorCopy(&midpoint, &mut dest);
    dest[0] -= 15.0;
    dest[1] -= 15.0;
    tr = trap_Trace(origin, Some(vo), Some(vo), &dest, ENTITYNUM_NONE, MASK_SOLID, g);
    if tr.fraction == 1.0 {
        return qtrue;
    }

    qfalse
}

/*
============
G_RadiusDamage
============
*/
pub fn G_RadiusDamage(
    origin: &vec3_t,
    attacker: EntNum,
    damage: f32,
    mut radius: f32,
    ignore: Option<EntNum>,
    mod_: c_int,
    g: &mut Game,
) -> qboolean {
    let mut points: f32;
    let mut dist: f32;
    let mut entityList: [c_int; MAX_GENTITIES as usize] = [0; MAX_GENTITIES as usize];
    let numListedEntities: c_int;
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut v: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];
    let mut hitClient: qboolean = qfalse;

    if radius < 1.0 {
        radius = 1.0;
    }

    for i in 0..3 {
        mins[i] = origin[i] - radius;
        maxs[i] = origin[i] + radius;
    }

    numListedEntities = trap_EntitiesInBox(&mins, &maxs, &mut entityList, g);

    let mut e: c_int = 0;
    while e < numListedEntities {
        let ent = entityList[e as usize] as usize;
        e += 1;

        if Some(ent) == ignore {
            continue;
        }
        if g.ents[ent].takedamage == 0 {
            continue;
        }

        // find the distance from the edge of the bounding box
        for i in 0..3 {
            if origin[i] < g.ents[ent].r.absmin[i] {
                v[i] = g.ents[ent].r.absmin[i] - origin[i];
            } else if origin[i] > g.ents[ent].r.absmax[i] {
                v[i] = origin[i] - g.ents[ent].r.absmax[i];
            } else {
                v[i] = 0.0;
            }
        }

        dist = VectorLength(&v);
        if dist >= radius {
            continue;
        }

        points = damage * (1.0 - dist / radius);

        if CanDamage(ent, origin, g) != 0 {
            if LogAccuracyHit(ent, attacker, g) != 0 {
                hitClient = qtrue;
            }
            VectorSubtract(&g.ents[ent].r.currentOrigin, origin, &mut dir);
            // push the center of mass higher than the origin so players
            // get knocked into the air more
            dir[2] += 24.0;
            G_Damage(ent, None, Some(attacker), Some(&dir), Some(origin), c_ftoi(points), DAMAGE_RADIUS, mod_, g);
        }
    }

    hitClient
}
