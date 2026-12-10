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
pub unsafe fn ScorePlum(ent: *mut gentity_t, origin: *mut vec_t, score: c_int, g: &mut Game) {
    let plum: *mut gentity_t;

    plum = G_TempEntity(origin, EV_SCOREPLUM, g);
    // only send this temp entity to a single client
    (*plum).r.svFlags |= SVF_SINGLECLIENT;
    (*plum).r.singleClient = (*ent).s.number;
    //
    (*plum).s.otherEntityNum = (*ent).s.number;
    (*plum).s.time = score;
}

/*
============
AddScore

Adds score to both the client and his team
============
*/
pub unsafe fn AddScore(ent: *mut gentity_t, origin: *mut vec_t, score: c_int, g: &mut Game) {
    if (*ent).client.is_null() {
        return;
    }
    // no scoring during pre-match warmup
    if g.level.warmupTime != 0 {
        return;
    }
    // show score plum
    ScorePlum(ent, origin, score, g);
    //
    let client = (*ent).client;
    (*client).ps.persistant[PERS_SCORE as usize] = (*client).ps.persistant[PERS_SCORE as usize].wrapping_add(score);
    if g_gametype.integer == GT_TEAM {
        let team = (*client).ps.persistant[PERS_TEAM as usize] as usize;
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
pub unsafe fn TossClientItems(self_: *mut gentity_t, g: &mut Game) {
    let mut item: *mut gitem_t;
    let mut weapon: c_int;
    let mut angle: f32;
    let mut i: c_int;
    let mut drop: *mut gentity_t;
    let client = (*self_).client;

    // drop the weapon if not a gauntlet or machinegun
    weapon = (*self_).s.weapon;

    // make a special check to see if they are changing to a new
    // weapon that isn't the mg or gauntlet.  Without this, a client
    // can pick up a weapon, be killed, and not drop the weapon because
    // their weapon change hasn't completed yet and they are still holding the MG.
    if weapon == WP_MACHINEGUN || weapon == WP_GRAPPLING_HOOK {
        if (*client).ps.weaponstate == WEAPON_DROPPING {
            weapon = (*client).pers.cmd.weapon as c_int;
        }
        // x86 shifts by the count modulo 32 (found in the C: weapon is up to 255)
        if (*client).ps.stats[STAT_WEAPONS as usize] & 1i32.wrapping_shl(weapon as u32) == 0 {
            weapon = WP_NONE;
        }
    }

    // found in the C: ammo[weapon] past the array reads as 0
    let ammo = if (weapon as u32) < MAX_WEAPONS as u32 { (*client).ps.ammo[weapon as usize] } else { 0 };
    if weapon > WP_MACHINEGUN && weapon != WP_GRAPPLING_HOOK && ammo != 0 {
        // find the item type for this weapon
        item = BG_FindItemForWeapon(weapon);

        // spawn the item
        Drop_Item(self_, item, 0.0, g);
    }

    // drop all the powerups if not in teamplay
    if g_gametype.integer != GT_TEAM {
        angle = 45.0;
        i = 1;
        while i < PW_NUM_POWERUPS {
            if (*client).ps.powerups[i as usize] > g.level.time {
                item = BG_FindItemForPowerup(i);
                if item.is_null() {
                    i += 1;
                    continue;
                }
                drop = Drop_Item(self_, item, angle, g);
                // decide how many seconds it has left
                (*drop).count = (*client).ps.powerups[i as usize].wrapping_sub(g.level.time) / 1000;
                if (*drop).count < 1 {
                    (*drop).count = 1;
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
pub unsafe fn TossClientCubes(self_: *mut gentity_t, g: &mut Game) {
    let item: *mut gitem_t;
    let drop: *mut gentity_t;
    let mut velocity: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];

    (*(*self_).client).ps.generic1 = 0;

    // this should never happen but we should never
    // get the server to crash due to skull being spawned in
    if G_EntitiesFree(g) == 0 {
        return;
    }

    if (*(*self_).client).sess.sessionTeam == TEAM_RED {
        item = BG_FindItem(c!("Red Cube"));
    } else {
        item = BG_FindItem(c!("Blue Cube"));
    }

    angles[YAW] = (g.level.time % 360) as f32;
    angles[PITCH] = 0.0; // always forward
    angles[ROLL] = 0.0;

    AngleVectors(angles.as_ptr(), velocity.as_mut_ptr(), null_mut(), null_mut());
    VectorScale(velocity.as_ptr(), 150.0, velocity.as_mut_ptr());
    velocity[2] = (velocity[2] as f64 + (200.0 + crandom() * 50.0)) as f32;

    if !g.neutralObelisk.ptr().is_null() {
        VectorCopy((*g.neutralObelisk.ptr()).s.pos.trBase.as_ptr(), origin.as_mut_ptr());
        origin[2] += 44.0;
    } else {
        VectorClear(origin.as_mut_ptr());
    }

    drop = LaunchItem(item, origin.as_mut_ptr(), velocity.as_mut_ptr(), g);

    (*drop).nextthink = g.level.time.wrapping_add(g_cubeTimeout.integer.wrapping_mul(1000));
    (*drop).think = Some(G_FreeEntity);
    (*drop).spawnflags = (*(*self_).client).sess.sessionTeam;
}

/*
=================
TossClientPersistantPowerups
=================
*/
#[cfg(missionpack)]
pub unsafe extern "C-unwind" fn TossClientPersistantPowerups(ent: *mut gentity_t) {
    let powerup: *mut gentity_t;

    if (*ent).client.is_null() {
        return;
    }

    if (*(*ent).client).persistantPowerup.ptr().is_null() {
        return;
    }

    powerup = (*(*ent).client).persistantPowerup.ptr();

    (*powerup).r.svFlags &= !SVF_NOCLIENT;
    (*powerup).s.eFlags &= !EF_NODRAW;
    (*powerup).r.contents = CONTENTS_TRIGGER;
    trap_LinkEntity(&mut *powerup);

    (*(*ent).client).ps.stats[STAT_PERSISTANT_POWERUP as usize] = 0;
    (*(*ent).client).persistantPowerup = EntIdx::NONE;
}

/*
==================
LookAtKiller
==================
*/
#[allow(unused_assignments)] // angles is computed and never used, as in the C
pub unsafe extern "C-unwind" fn LookAtKiller(
    self_: *mut gentity_t,
    inflictor: *mut gentity_t,
    attacker: *mut gentity_t,
) {
    let mut dir: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];

    if !attacker.is_null() && attacker != self_ {
        VectorSubtract((*attacker).s.pos.trBase.as_ptr(), (*self_).s.pos.trBase.as_ptr(), dir.as_mut_ptr());
    } else if !inflictor.is_null() && inflictor != self_ {
        VectorSubtract((*inflictor).s.pos.trBase.as_ptr(), (*self_).s.pos.trBase.as_ptr(), dir.as_mut_ptr());
    } else {
        (*(*self_).client).ps.stats[STAT_DEAD_YAW as usize] = c_ftoi((*self_).s.angles[YAW]);
        return;
    }

    (*(*self_).client).ps.stats[STAT_DEAD_YAW as usize] = c_ftoi(vectoyaw(dir.as_ptr()));

    angles[YAW] = vectoyaw(dir.as_ptr());
    angles[PITCH] = 0.0;
    angles[ROLL] = 0.0;
}

/*
==================
GibEntity
==================
*/
pub unsafe fn GibEntity(self_: *mut gentity_t, killer: c_int, g: &mut Game) {
    let mut ent: *mut gentity_t;
    let mut i: c_int;

    //if this entity still has kamikaze
    if (*self_).s.eFlags & EF_KAMIKAZE != 0 {
        // check if there is a kamikaze timer around for this owner
        i = 0;
        while i < MAX_GENTITIES {
            ent = addr_of_mut!(g_entities[i as usize]);
            i += 1;
            if (*ent).inuse == 0 {
                continue;
            }
            if (*ent).activator.ptr() != self_ {
                continue;
            }
            if strcmp((*ent).classname, c!("kamikaze timer")) != 0 {
                continue;
            }
            G_FreeEntity(ent, g);
            break;
        }
    }
    G_AddEvent(self_, EV_GIB_PLAYER, killer, g);
    (*self_).takedamage = qfalse;
    (*self_).s.eType = ET_INVISIBLE;
    (*self_).r.contents = 0;
}

/*
==================
body_die
==================
*/
pub unsafe fn body_die(
    self_: *mut gentity_t,
    _inflictor: *mut gentity_t,
    _attacker: *mut gentity_t,
    _damage: c_int,
    _meansOfDeath: c_int,
    g: &mut Game,
) {
    if (*self_).health > GIB_HEALTH {
        return;
    }
    if g_blood.integer == 0 {
        (*self_).health = GIB_HEALTH + 1;
        return;
    }

    GibEntity(self_, 0, g);
}

/// `modNames` is a C array of string pointers; this wrapper lets the static
/// hold raw pointers.
#[repr(transparent)]
pub struct ModNames(pub [*const c_char; MOD_NAMES_COUNT]);
unsafe impl Sync for ModNames {}

#[cfg(not(missionpack))]
const MOD_NAMES_COUNT: usize = 24;
#[cfg(missionpack)]
const MOD_NAMES_COUNT: usize = 29;

// these are just for logging, the client prints its own messages
pub static modNames: ModNames = ModNames([
    c!("MOD_UNKNOWN"),
    c!("MOD_SHOTGUN"),
    c!("MOD_GAUNTLET"),
    c!("MOD_MACHINEGUN"),
    c!("MOD_GRENADE"),
    c!("MOD_GRENADE_SPLASH"),
    c!("MOD_ROCKET"),
    c!("MOD_ROCKET_SPLASH"),
    c!("MOD_PLASMA"),
    c!("MOD_PLASMA_SPLASH"),
    c!("MOD_RAILGUN"),
    c!("MOD_LIGHTNING"),
    c!("MOD_BFG"),
    c!("MOD_BFG_SPLASH"),
    c!("MOD_WATER"),
    c!("MOD_SLIME"),
    c!("MOD_LAVA"),
    c!("MOD_CRUSH"),
    c!("MOD_TELEFRAG"),
    c!("MOD_FALLING"),
    c!("MOD_SUICIDE"),
    c!("MOD_TARGET_LASER"),
    c!("MOD_TRIGGER_HURT"),
    #[cfg(missionpack)]
    c!("MOD_NAIL"),
    #[cfg(missionpack)]
    c!("MOD_CHAINGUN"),
    #[cfg(missionpack)]
    c!("MOD_PROXIMITY_MINE"),
    #[cfg(missionpack)]
    c!("MOD_KAMIKAZE"),
    #[cfg(missionpack)]
    c!("MOD_JUICED"),
    c!("MOD_GRAPPLE"),
]);

/*
==================
Kamikaze_DeathActivate
==================
*/
#[cfg(missionpack)]
pub unsafe fn Kamikaze_DeathActivate(ent: *mut gentity_t, g: &mut Game) {
    G_StartKamikaze(ent, g);
    G_FreeEntity(ent, g);
}

/*
==================
Kamikaze_DeathTimer
==================
*/
#[cfg(missionpack)]
pub unsafe fn Kamikaze_DeathTimer(self_: *mut gentity_t, g: &mut Game) {
    let ent: *mut gentity_t;

    ent = G_Spawn(g);
    (*ent).classname = c!("kamikaze timer") as *mut c_char;
    VectorCopy((*self_).s.pos.trBase.as_ptr(), (*ent).s.pos.trBase.as_mut_ptr());
    (*ent).r.svFlags |= SVF_NOCLIENT;
    (*ent).think = Some(Kamikaze_DeathActivate);
    (*ent).nextthink = g.level.time.wrapping_add(5 * 1000);

    (*ent).activator = EntIdx::of(self_);
}

/*
==================
CheckAlmostCapture
==================
*/
pub unsafe fn CheckAlmostCapture(self_: *mut gentity_t, attacker: *mut gentity_t, g: &mut Game) {
    let mut ent: *mut gentity_t;
    let mut dir: vec3_t = [0.0; 3];
    let classname: *const c_char;
    let client = (*self_).client;

    // if this player was carrying a flag
    if (*client).ps.powerups[PW_REDFLAG as usize] != 0
        || (*client).ps.powerups[PW_BLUEFLAG as usize] != 0
        || (*client).ps.powerups[PW_NEUTRALFLAG as usize] != 0
    {
        // get the goal flag this player should have been going for
        if g_gametype.integer == GT_CTF {
            if (*client).sess.sessionTeam == TEAM_BLUE {
                classname = c!("team_CTF_blueflag");
            } else {
                classname = c!("team_CTF_redflag");
            }
        } else {
            if (*client).sess.sessionTeam == TEAM_BLUE {
                classname = c!("team_CTF_redflag");
            } else {
                classname = c!("team_CTF_blueflag");
            }
        }
        ent = null_mut();
        loop {
            ent = G_Find(ent, core::mem::offset_of!(gentity_t, classname) as c_int, classname, g);
            if !(!ent.is_null() && (*ent).flags & FL_DROPPED_ITEM != 0) {
                break;
            }
        }
        // if we found the destination flag and it's not picked up
        if !ent.is_null() && (*ent).r.svFlags & SVF_NOCLIENT == 0 {
            // if the player was *very* close
            VectorSubtract((*client).ps.origin.as_ptr(), (*ent).s.origin.as_ptr(), dir.as_mut_ptr());
            if VectorLength(dir.as_ptr()) < 200.0 {
                (*client).ps.persistant[PERS_PLAYEREVENTS as usize] ^= PLAYEREVENT_HOLYSHIT;
                if !(*attacker).client.is_null() {
                    (*(*attacker).client).ps.persistant[PERS_PLAYEREVENTS as usize] ^= PLAYEREVENT_HOLYSHIT;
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
pub unsafe fn CheckAlmostScored(self_: *mut gentity_t, attacker: *mut gentity_t, g: &mut Game) {
    let ent: *mut gentity_t;
    let mut dir: vec3_t = [0.0; 3];
    let classname: *const c_char;
    let client = (*self_).client;

    // if the player was carrying cubes
    if (*client).ps.generic1 != 0 {
        if (*client).sess.sessionTeam == TEAM_BLUE {
            classname = c!("team_redobelisk");
        } else {
            classname = c!("team_blueobelisk");
        }
        ent = G_Find(null_mut(), core::mem::offset_of!(gentity_t, classname) as c_int, classname, g);
        // if we found the destination obelisk
        if !ent.is_null() {
            // if the player was *very* close
            VectorSubtract((*client).ps.origin.as_ptr(), (*ent).s.origin.as_ptr(), dir.as_mut_ptr());
            if VectorLength(dir.as_ptr()) < 200.0 {
                (*client).ps.persistant[PERS_PLAYEREVENTS as usize] ^= PLAYEREVENT_HOLYSHIT;
                if !(*attacker).client.is_null() {
                    (*(*attacker).client).ps.persistant[PERS_PLAYEREVENTS as usize] ^= PLAYEREVENT_HOLYSHIT;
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
pub unsafe fn player_die(
    self_: *mut gentity_t,
    inflictor: *mut gentity_t,
    attacker: *mut gentity_t,
    _damage: c_int,
    meansOfDeath: c_int,
    g: &mut Game,
) {
    let ent: *mut gentity_t;
    let anim: c_int;
    let contents: c_int;
    let mut killer: c_int;
    let mut killerName: *const c_char;
    let obit: *const c_char;

    if (*(*self_).client).ps.pm_type == PM_DEAD {
        return;
    }

    if g.level.intermissiontime != 0 {
        return;
    }

    // check for an almost capture
    CheckAlmostCapture(self_, attacker, g);
    // check for a player that almost brought in cubes
    CheckAlmostScored(self_, attacker, g);

    if !(*self_).client.is_null() && !(*(*self_).client).hook.ptr().is_null() {
        Weapon_HookFree((*(*self_).client).hook.ptr(), g);
    }
    #[cfg(missionpack)]
    {
        if ((*(*self_).client).ps.eFlags & EF_TICKING) != 0 && !(*self_).activator.ptr().is_null() {
            (*(*self_).client).ps.eFlags &= !EF_TICKING;
            (*(*self_).activator.ptr()).think = Some(G_FreeEntity);
            (*(*self_).activator.ptr()).nextthink = g.level.time;
        }
    }
    let client = (*self_).client;
    (*client).ps.pm_type = PM_DEAD;

    if !attacker.is_null() {
        killer = (*attacker).s.number;
        if !(*attacker).client.is_null() {
            killerName = (*(*attacker).client).pers.netname.as_ptr();
        } else {
            killerName = c!("<non-client>");
        }
    } else {
        killer = ENTITYNUM_WORLD;
        killerName = c!("<world>");
    }

    if killer < 0 || killer >= MAX_CLIENTS {
        killer = ENTITYNUM_WORLD;
        killerName = c!("<world>");
    }

    if meansOfDeath < 0 || meansOfDeath as usize >= MOD_NAMES_COUNT {
        obit = c!("<bad obituary>");
    } else {
        obit = modNames.0[meansOfDeath as usize];
    }

    g_logprintf!(
        g,
        c!("Kill: %i %i %i: %s killed %s by %s\n"),
        killer,
        (*self_).s.number,
        meansOfDeath,
        killerName,
        (*client).pers.netname.as_ptr(),
        obit,
    );

    // broadcast the death event to everyone
    ent = G_TempEntity((*self_).r.currentOrigin.as_mut_ptr(), EV_OBITUARY, g);
    (*ent).s.eventParm = meansOfDeath;
    (*ent).s.otherEntityNum = (*self_).s.number;
    (*ent).s.otherEntityNum2 = killer;
    (*ent).r.svFlags = SVF_BROADCAST; // send to everyone

    (*self_).enemy = EntIdx::of(attacker);

    (*client).ps.persistant[PERS_KILLED as usize] = (*client).ps.persistant[PERS_KILLED as usize].wrapping_add(1);

    if !attacker.is_null() && !(*attacker).client.is_null() {
        let aclient = (*attacker).client;
        (*aclient).lastkilled_client = (*self_).s.number;

        if attacker == self_ || OnSameTeam(self_, attacker) != 0 {
            AddScore(attacker, (*self_).r.currentOrigin.as_mut_ptr(), -1, g);
        } else {
            AddScore(attacker, (*self_).r.currentOrigin.as_mut_ptr(), 1, g);

            if meansOfDeath == MOD_GAUNTLET {
                // play humiliation on player
                (*aclient).ps.persistant[PERS_GAUNTLET_FRAG_COUNT as usize] =
                    (*aclient).ps.persistant[PERS_GAUNTLET_FRAG_COUNT as usize].wrapping_add(1);

                // add the sprite over the player's head
                (*aclient).ps.eFlags &= !(EF_AWARD_IMPRESSIVE
                    | EF_AWARD_EXCELLENT
                    | EF_AWARD_GAUNTLET
                    | EF_AWARD_ASSIST
                    | EF_AWARD_DEFEND
                    | EF_AWARD_CAP);
                (*aclient).ps.eFlags |= EF_AWARD_GAUNTLET;
                (*aclient).rewardTime = g.level.time.wrapping_add(REWARD_SPRITE_TIME);

                // also play humiliation on target
                (*client).ps.persistant[PERS_PLAYEREVENTS as usize] ^= PLAYEREVENT_GAUNTLETREWARD;
            }

            // check for two kills in a short amount of time
            // if this is close enough to the last kill, give a reward sound
            if g.level.time.wrapping_sub((*aclient).lastKillTime) < CARNAGE_REWARD_TIME {
                // play excellent on player
                (*aclient).ps.persistant[PERS_EXCELLENT_COUNT as usize] =
                    (*aclient).ps.persistant[PERS_EXCELLENT_COUNT as usize].wrapping_add(1);

                // add the sprite over the player's head
                (*aclient).ps.eFlags &= !(EF_AWARD_IMPRESSIVE
                    | EF_AWARD_EXCELLENT
                    | EF_AWARD_GAUNTLET
                    | EF_AWARD_ASSIST
                    | EF_AWARD_DEFEND
                    | EF_AWARD_CAP);
                (*aclient).ps.eFlags |= EF_AWARD_EXCELLENT;
                (*aclient).rewardTime = g.level.time.wrapping_add(REWARD_SPRITE_TIME);
            }
            (*aclient).lastKillTime = g.level.time;
        }
    } else {
        AddScore(self_, (*self_).r.currentOrigin.as_mut_ptr(), -1, g);
    }

    // Add team bonuses
    Team_FragBonuses(self_, inflictor, attacker, g);

    // if I committed suicide, the flag does not fall, it returns.
    if meansOfDeath == MOD_SUICIDE {
        if (*client).ps.powerups[PW_NEUTRALFLAG as usize] != 0 {
            // only happens in One Flag CTF
            Team_ReturnFlag(TEAM_FREE, g);
            (*client).ps.powerups[PW_NEUTRALFLAG as usize] = 0;
        } else if (*client).ps.powerups[PW_REDFLAG as usize] != 0 {
            // only happens in standard CTF
            Team_ReturnFlag(TEAM_RED, g);
            (*client).ps.powerups[PW_REDFLAG as usize] = 0;
        } else if (*client).ps.powerups[PW_BLUEFLAG as usize] != 0 {
            // only happens in standard CTF
            Team_ReturnFlag(TEAM_BLUE, g);
            (*client).ps.powerups[PW_BLUEFLAG as usize] = 0;
        }
    }

    // if client is in a nodrop area, don't drop anything (but return CTF flags!)
    contents = trap_PointContents(&(*self_).r.currentOrigin, -1);
    if contents & CONTENTS_NODROP as c_int == 0 {
        TossClientItems(self_, g);
    } else {
        if (*client).ps.powerups[PW_NEUTRALFLAG as usize] != 0 {
            // only happens in One Flag CTF
            Team_ReturnFlag(TEAM_FREE, g);
        } else if (*client).ps.powerups[PW_REDFLAG as usize] != 0 {
            // only happens in standard CTF
            Team_ReturnFlag(TEAM_RED, g);
        } else if (*client).ps.powerups[PW_BLUEFLAG as usize] != 0 {
            // only happens in standard CTF
            Team_ReturnFlag(TEAM_BLUE, g);
        }
    }
    #[cfg(missionpack)]
    {
        TossClientPersistantPowerups(self_);
        if g_gametype.integer == GT_HARVESTER {
            TossClientCubes(self_, g);
        }
    }

    Cmd_Score_f(self_, g); // show scores
                           // send updated scores to any clients that are following this one,
                           // or they would get stale scoreboards
    let mut i: c_int = 0;
    while i < g.level.maxclients {
        let client: *mut gclient_t;

        client = g.level.clients.add(i as usize);
        if (*client).pers.connected != CON_CONNECTED {
            i += 1;
            continue;
        }
        if (*client).sess.sessionTeam != TEAM_SPECTATOR {
            i += 1;
            continue;
        }
        if (*client).sess.spectatorClient == (*self_).s.number {
            Cmd_Score_f(addr_of_mut!(g_entities[i as usize]), g);
        }
        i += 1;
    }

    (*self_).takedamage = qtrue; // can still be gibbed

    (*self_).s.weapon = WP_NONE;
    (*self_).s.powerups = 0;
    (*self_).r.contents = CONTENTS_CORPSE;

    (*self_).s.angles[0] = 0.0;
    (*self_).s.angles[2] = 0.0;
    LookAtKiller(self_, inflictor, attacker);

    VectorCopy((*self_).s.angles.as_ptr(), (*client).ps.viewangles.as_mut_ptr());

    (*self_).s.loopSound = 0;

    (*self_).r.maxs[2] = -8.0;

    // don't allow respawn until the death anim is done
    // g_forcerespawn may force spawning at some later time
    (*client).respawnTime = g.level.time.wrapping_add(1700);

    // remove powerups
    (*client).ps.powerups = [0; 16];

    // never gib in a nodrop
    if ((*self_).health <= GIB_HEALTH && contents & CONTENTS_NODROP as c_int == 0 && g_blood.integer != 0)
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
        if (*self_).health <= GIB_HEALTH {
            (*self_).health = GIB_HEALTH + 1;
        }

        (*client).ps.legsAnim = (((*client).ps.legsAnim & ANIM_TOGGLEBIT) ^ ANIM_TOGGLEBIT) | anim;
        (*client).ps.torsoAnim = (((*client).ps.torsoAnim & ANIM_TOGGLEBIT) ^ ANIM_TOGGLEBIT) | anim;

        G_AddEvent(self_, EV_DEATH1 + g.player_die_i, killer, g);

        // the body can still be gibbed
        (*self_).die = Some(body_die);

        // globally cycle through the different death animations
        g.player_die_i = (g.player_die_i + 1) % 3;

        #[cfg(missionpack)]
        {
            if (*self_).s.eFlags & EF_KAMIKAZE != 0 {
                Kamikaze_DeathTimer(self_, g);
            }
        }
    }

    trap_LinkEntity(&mut *self_);
}

/*
================
CheckArmor
================
*/
pub unsafe extern "C-unwind" fn CheckArmor(ent: *mut gentity_t, damage: c_int, dflags: c_int) -> c_int {
    let client: *mut gclient_t;
    let mut save: c_int;
    let count: c_int;

    if damage == 0 {
        return 0;
    }

    client = (*ent).client;

    if client.is_null() {
        return 0;
    }

    if dflags & DAMAGE_NO_ARMOR != 0 {
        return 0;
    }

    // armor
    count = (*client).ps.stats[STAT_ARMOR as usize];
    save = c_dtoi((damage as f64 * ARMOR_PROTECTION).ceil());
    if save >= count {
        save = count;
    }

    if save == 0 {
        return 0;
    }

    (*client).ps.stats[STAT_ARMOR as usize] = (*client).ps.stats[STAT_ARMOR as usize].wrapping_sub(save);

    save
}

/*
================
RaySphereIntersections
================
*/
#[cfg_attr(not(missionpack), allow(dead_code))] // MISSIONPACK code uses it
pub unsafe extern "C-unwind" fn RaySphereIntersections(
    origin: *mut vec_t,
    radius: f32,
    point: *mut vec_t,
    dir: *mut vec_t,
    intersections: *mut vec3_t,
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
    let (o, p, v) = (origin, point, dir);
    b = 2.0 * (*v * (*p - *o) + *v.add(1) * (*p.add(1) - *o.add(1)) + *v.add(2) * (*p.add(2) - *o.add(2)));
    c = (*p - *o) * (*p - *o)
        + (*p.add(1) - *o.add(1)) * (*p.add(1) - *o.add(1))
        + (*p.add(2) - *o.add(2)) * (*p.add(2) - *o.add(2))
        - radius * radius;

    d = b * b - 4.0 * c;
    if d > 0.0 {
        t = (((-b) as f64 + (d as f64).sqrt()) / 2.0) as f32;
        VectorMA(point, t, dir, (*intersections.add(0)).as_mut_ptr());
        t = (((-b) as f64 - (d as f64).sqrt()) / 2.0) as f32;
        VectorMA(point, t, dir, (*intersections.add(1)).as_mut_ptr());
        return 2;
    } else if d == 0.0 {
        t = (-b) / 2.0;
        VectorMA(point, t, dir, (*intersections.add(0)).as_mut_ptr());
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
pub unsafe fn G_InvulnerabilityEffect(
    targ: *mut gentity_t,
    dir: *mut vec_t,
    point: *mut vec_t,
    impactpoint: *mut vec_t,
    bouncedir: *mut vec_t,
    g: &mut Game,
) -> c_int {
    let impact: *mut gentity_t;
    let mut intersections: [vec3_t; 2] = [[0.0; 3]; 2];
    let mut vec: vec3_t = [0.0; 3];
    let n: c_int;

    if (*targ).client.is_null() {
        return qfalse as c_int;
    }
    VectorCopy(dir, vec.as_mut_ptr());
    VectorInverse(vec.as_mut_ptr());
    // sphere model radius = 42 units
    n = RaySphereIntersections(
        (*(*targ).client).ps.origin.as_mut_ptr(),
        42.0,
        point,
        vec.as_mut_ptr(),
        intersections.as_mut_ptr(),
    );
    if n > 0 {
        impact = G_TempEntity((*(*targ).client).ps.origin.as_mut_ptr(), EV_INVUL_IMPACT, g);
        VectorSubtract(intersections[0].as_ptr(), (*(*targ).client).ps.origin.as_ptr(), vec.as_mut_ptr());
        vectoangles(vec.as_ptr(), (*impact).s.angles.as_mut_ptr());
        (*impact).s.angles[0] += 90.0;
        if (*impact).s.angles[0] > 360.0 {
            (*impact).s.angles[0] -= 360.0;
        }
        if !impactpoint.is_null() {
            VectorCopy(intersections[0].as_ptr(), impactpoint);
        }
        if !bouncedir.is_null() {
            VectorCopy(vec.as_ptr(), bouncedir);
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
pub unsafe fn G_Damage(
    targ: *mut gentity_t,
    mut inflictor: *mut gentity_t,
    mut attacker: *mut gentity_t,
    dir: *mut vec_t,
    point: *mut vec_t,
    mut damage: c_int,
    mut dflags: c_int,
    mod_: c_int,
    g: &mut Game,
) {
    let client: *mut gclient_t;
    let mut take: c_int;
    let _save: c_int;
    let asave: c_int;
    let mut knockback: c_int;
    let mut max: c_int;
    #[cfg(missionpack)]
    let mut bouncedir: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut impactpoint: vec3_t = [0.0; 3];

    if (*targ).takedamage == 0 {
        return;
    }

    // the intermission has allready been qualified for, so don't
    // allow any extra scoring
    if g.level.intermissionQueued != 0 {
        return;
    }
    #[cfg(missionpack)]
    {
        if !(*targ).client.is_null() && mod_ != MOD_JUICED {
            if (*(*targ).client).invulnerabilityTime > g.level.time {
                if !dir.is_null() && !point.is_null() {
                    G_InvulnerabilityEffect(targ, dir, point, impactpoint.as_mut_ptr(), bouncedir.as_mut_ptr(), g);
                }
                return;
            }
        }
    }
    if inflictor.is_null() {
        inflictor = addr_of_mut!(g_entities[ENTITYNUM_WORLD as usize]);
    }
    if attacker.is_null() {
        attacker = addr_of_mut!(g_entities[ENTITYNUM_WORLD as usize]);
    }

    // shootable doors / buttons don't actually have any health
    if (*targ).s.eType == ET_MOVER {
        if let Some(use_) = (*targ).use_ {
            if (*targ).moverState == MOVER_POS1 {
                use_(targ, inflictor, attacker, g);
            }
        }
        return;
    }
    #[cfg(missionpack)]
    {
        if g_gametype.integer == GT_OBELISK && CheckObeliskAttack(targ, attacker, g) != 0 {
            return;
        }
    }
    // reduce damage by the attacker's handicap value
    // unless they are rocket jumping
    if !(*attacker).client.is_null() && attacker != targ {
        max = (*(*attacker).client).ps.stats[STAT_MAX_HEALTH as usize];
        #[cfg(missionpack)]
        {
            let pp = (*(*attacker).client).ps.stats[STAT_PERSISTANT_POWERUP as usize];
            if (*(addr_of_mut!(bg_itemlist) as *mut gitem_t).offset(pp as isize)).giTag == PW_GUARD {
                max /= 2;
            }
        }
        damage = damage.wrapping_mul(max) / 100;
    }

    client = (*targ).client;

    if !client.is_null() {
        if (*client).noclip != 0 {
            return;
        }
    }

    if dir.is_null() {
        dflags |= DAMAGE_NO_KNOCKBACK;
    } else {
        VectorNormalize(dir);
    }

    knockback = damage;
    if knockback > 200 {
        knockback = 200;
    }
    if (*targ).flags & FL_NO_KNOCKBACK != 0 {
        knockback = 0;
    }
    if dflags & DAMAGE_NO_KNOCKBACK != 0 {
        knockback = 0;
    }

    // figure momentum add, even if the damage won't be taken
    if knockback != 0 && !(*targ).client.is_null() {
        let mut kvel: vec3_t = [0.0; 3];
        let mass: f32;

        mass = 200.0;

        VectorScale(dir, g_knockback.value * knockback as f32 / mass, kvel.as_mut_ptr());
        let tc = (*targ).client;
        VectorAdd((*tc).ps.velocity.as_ptr(), kvel.as_ptr(), (*tc).ps.velocity.as_mut_ptr());

        // set the timer so that the other client can't cancel
        // out the movement immediately
        if (*tc).ps.pm_time == 0 {
            let mut t: c_int;

            t = knockback * 2;
            if t < 50 {
                t = 50;
            }
            if t > 200 {
                t = 200;
            }
            (*tc).ps.pm_time = t;
            (*tc).ps.pm_flags |= PMF_TIME_KNOCKBACK;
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
            && OnSameTeam(targ, attacker) != 0;
        #[cfg(not(missionpack))]
        let same_team = targ != attacker && OnSameTeam(targ, attacker) != 0;
        if same_team {
            if g_friendlyFire.integer == 0 {
                return;
            }
        }
        #[cfg(missionpack)]
        {
            if mod_ == MOD_PROXIMITY_MINE {
                if !inflictor.is_null()
                    && !(*inflictor).parent.ptr().is_null()
                    && OnSameTeam(targ, (*inflictor).parent.ptr()) != 0
                {
                    return;
                }
                if targ == attacker {
                    return;
                }
            }
        }

        // check for godmode
        if (*targ).flags & FL_GODMODE != 0 {
            return;
        }
    }

    // battlesuit protects from all radius damage (but takes knockback)
    // and protects 50% against all damage
    if !client.is_null() && (*client).ps.powerups[PW_BATTLESUIT as usize] != 0 {
        G_AddEvent(targ, EV_POWERUP_BATTLESUIT, 0, g);
        if (dflags & DAMAGE_RADIUS) != 0 || (mod_ == MOD_FALLING) {
            return;
        }
        damage = c_dtoi(damage as f64 * 0.5);
    }

    // add to the attacker's hit counter (if the target isn't a general entity like a prox mine)
    if !(*attacker).client.is_null()
        && targ != attacker
        && (*targ).health > 0
        && (*targ).s.eType != ET_MISSILE
        && (*targ).s.eType != ET_GENERAL
    {
        let ac = (*attacker).client;
        if OnSameTeam(targ, attacker) != 0 {
            (*ac).ps.persistant[PERS_HITS as usize] = (*ac).ps.persistant[PERS_HITS as usize].wrapping_sub(1);
        } else {
            (*ac).ps.persistant[PERS_HITS as usize] = (*ac).ps.persistant[PERS_HITS as usize].wrapping_add(1);
        }
        // found in the C: client can be NULL here; its armor reads as 0
        let armor = if client.is_null() { 0 } else { (*client).ps.stats[STAT_ARMOR as usize] };
        (*ac).ps.persistant[PERS_ATTACKEE_ARMOR as usize] = ((*targ).health << 8) | armor;
    }

    // always give half damage if hurting self
    // calculated after knockback, so rocket jumping works
    if targ == attacker {
        damage = c_dtoi(damage as f64 * 0.5);
    }

    if damage < 1 {
        damage = 1;
    }
    take = damage;
    _save = 0;

    // save some from armor
    asave = CheckArmor(targ, take, dflags);
    take -= asave;

    if g_debugDamage.integer != 0 {
        g_printf!(
            c!("%i: client:%i health:%i damage:%i armor:%i\n"),
            g.level.time,
            (*targ).s.number,
            (*targ).health,
            take,
            asave,
        );
    }

    // add to the damage inflicted on a player this frame
    // the total will be turned into screen blends and view angle kicks
    // at the end of the frame
    if !client.is_null() {
        if !attacker.is_null() {
            (*client).ps.persistant[PERS_ATTACKER as usize] = (*attacker).s.number;
        } else {
            (*client).ps.persistant[PERS_ATTACKER as usize] = ENTITYNUM_WORLD;
        }
        (*client).damage_armor = (*client).damage_armor.wrapping_add(asave);
        (*client).damage_blood = (*client).damage_blood.wrapping_add(take);
        (*client).damage_knockback = (*client).damage_knockback.wrapping_add(knockback);
        if !dir.is_null() {
            VectorCopy(dir, (*client).damage_from.as_mut_ptr());
            (*client).damage_fromWorld = qfalse;
        } else {
            VectorCopy((*targ).r.currentOrigin.as_ptr(), (*client).damage_from.as_mut_ptr());
            (*client).damage_fromWorld = qtrue;
        }
    }

    // See if it's the player hurting the emeny flag carrier
    #[cfg(missionpack)]
    let ctf = g_gametype.integer == GT_CTF || g_gametype.integer == GT_1FCTF;
    #[cfg(not(missionpack))]
    let ctf = g_gametype.integer == GT_CTF;
    if ctf {
        Team_CheckHurtCarrier(targ, attacker, g);
    }

    if !(*targ).client.is_null() {
        // set the last client who damaged the target
        (*(*targ).client).lasthurt_client = (*attacker).s.number;
        (*(*targ).client).lasthurt_mod = mod_;
    }

    // do the damage
    if take != 0 {
        (*targ).health = (*targ).health.wrapping_sub(take);
        if !(*targ).client.is_null() {
            (*(*targ).client).ps.stats[STAT_HEALTH as usize] = (*targ).health;
        }

        if (*targ).health <= 0 {
            if !client.is_null() {
                (*targ).flags |= FL_NO_KNOCKBACK;
            }

            if (*targ).health < -999 {
                (*targ).health = -999;
            }

            (*targ).enemy = EntIdx::of(attacker);
            match (*targ).die {
                Some(die) => die(targ, inflictor, attacker, take, mod_, g),
                // found in the C: a NULL die is called
                None => g_error!(c!("G_Damage: %s has no die function"), (*targ).classname as *const c_char),
            }
            return;
        } else if let Some(pain) = (*targ).pain {
            pain(targ, attacker, take, g);
        }
    }
}

/// `VectorScale(v, s, o)` with a double factor (the C's 0.5 literal): each
/// product in double, stored to float.
#[inline(always)]
pub(crate) unsafe fn VectorScale_d(v: *const vec_t, s: f64, o: *mut vec_t) {
    *o = (*v as f64 * s) as f32;
    *o.add(1) = (*v.add(1) as f64 * s) as f32;
    *o.add(2) = (*v.add(2) as f64 * s) as f32;
}

/*
============
CanDamage

Returns qtrue if the inflictor can directly damage the target.  Used for
explosions and melee attacks.
============
*/
pub unsafe extern "C-unwind" fn CanDamage(targ: *mut gentity_t, origin: *mut vec_t) -> qboolean {
    let mut dest: vec3_t = [0.0; 3];
    let mut tr: trace_t;
    let mut midpoint: vec3_t = [0.0; 3];
    let vo = addr_of!(vec3_origin) as *const vec_t;

    // use the midpoint of the bounds instead of the origin, because
    // bmodels may have their origin is 0,0,0
    VectorAdd((*targ).r.absmin.as_ptr(), (*targ).r.absmax.as_ptr(), midpoint.as_mut_ptr());
    VectorScale_d(midpoint.as_ptr(), 0.5, midpoint.as_mut_ptr());

    VectorCopy(midpoint.as_ptr(), dest.as_mut_ptr());
    tr = trap_Trace(v3(origin), ov3(vo), ov3(vo), &dest, ENTITYNUM_NONE, MASK_SOLID);
    if tr.fraction == 1.0 || tr.entityNum == (*targ).s.number {
        return qtrue;
    }

    // this should probably check in the plane of projection,
    // rather than in world coordinate, and also include Z
    VectorCopy(midpoint.as_ptr(), dest.as_mut_ptr());
    dest[0] = (dest[0] as f64 + 15.0) as f32;
    dest[1] = (dest[1] as f64 + 15.0) as f32;
    tr = trap_Trace(v3(origin), ov3(vo), ov3(vo), &dest, ENTITYNUM_NONE, MASK_SOLID);
    if tr.fraction == 1.0 {
        return qtrue;
    }

    VectorCopy(midpoint.as_ptr(), dest.as_mut_ptr());
    dest[0] = (dest[0] as f64 + 15.0) as f32;
    dest[1] = (dest[1] as f64 - 15.0) as f32;
    tr = trap_Trace(v3(origin), ov3(vo), ov3(vo), &dest, ENTITYNUM_NONE, MASK_SOLID);
    if tr.fraction == 1.0 {
        return qtrue;
    }

    VectorCopy(midpoint.as_ptr(), dest.as_mut_ptr());
    dest[0] = (dest[0] as f64 - 15.0) as f32;
    dest[1] = (dest[1] as f64 + 15.0) as f32;
    tr = trap_Trace(v3(origin), ov3(vo), ov3(vo), &dest, ENTITYNUM_NONE, MASK_SOLID);
    if tr.fraction == 1.0 {
        return qtrue;
    }

    VectorCopy(midpoint.as_ptr(), dest.as_mut_ptr());
    dest[0] = (dest[0] as f64 - 15.0) as f32;
    dest[1] = (dest[1] as f64 - 15.0) as f32;
    tr = trap_Trace(v3(origin), ov3(vo), ov3(vo), &dest, ENTITYNUM_NONE, MASK_SOLID);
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
pub unsafe fn G_RadiusDamage(
    origin: *mut vec_t,
    attacker: *mut gentity_t,
    damage: f32,
    mut radius: f32,
    ignore: *mut gentity_t,
    mod_: c_int,
    g: &mut Game,
) -> qboolean {
    let mut points: f32;
    let mut dist: f32;
    let mut ent: *mut gentity_t;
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
        mins[i] = *origin.add(i) - radius;
        maxs[i] = *origin.add(i) + radius;
    }

    numListedEntities = trap_EntitiesInBox(&mins, &maxs, &mut entityList);

    let mut e: c_int = 0;
    while e < numListedEntities {
        ent = addr_of_mut!(g_entities[entityList[e as usize] as usize]);
        e += 1;

        if ent == ignore {
            continue;
        }
        if (*ent).takedamage == 0 {
            continue;
        }

        // find the distance from the edge of the bounding box
        for i in 0..3 {
            if *origin.add(i) < (*ent).r.absmin[i] {
                v[i] = (*ent).r.absmin[i] - *origin.add(i);
            } else if *origin.add(i) > (*ent).r.absmax[i] {
                v[i] = *origin.add(i) - (*ent).r.absmax[i];
            } else {
                v[i] = 0.0;
            }
        }

        dist = VectorLength(v.as_ptr());
        if dist >= radius {
            continue;
        }

        points = (damage as f64 * (1.0 - (dist / radius) as f64)) as f32;

        if CanDamage(ent, origin) != 0 {
            if LogAccuracyHit(ent, attacker) != 0 {
                hitClient = qtrue;
            }
            VectorSubtract((*ent).r.currentOrigin.as_ptr(), origin, dir.as_mut_ptr());
            // push the center of mass higher than the origin so players
            // get knocked into the air more
            dir[2] += 24.0;
            G_Damage(ent, null_mut(), attacker, dir.as_mut_ptr(), origin, c_ftoi(points), DAMAGE_RADIUS, mod_, g);
        }
    }

    hitClient
}
