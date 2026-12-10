//! g_missile.c: projectiles. Firing them (plasma, grenade, BFG, rocket,
//! grappling hook; missionpack's nails and prox mines), moving them each
//! frame (G_RunMissile), and their impacts: bounces, direct and splash
//! damage, the explosion event, the grapple attaching, and missionpack's
//! prox mines sticking to walls or players and bouncing off invulnerability
//! spheres.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
//!
//! Found in the C: nothing undefined. (g_local.h declares fire_blaster,
//! which no C file defines; its declaration stays.)

// The C's #ifdef MISSIONPACK leaves some variables unused or never
// reassigned in baseq3.
#![cfg_attr(not(missionpack), allow(unused_mut, unused_variables))]

use super::*;

const MISSILE_PRESTEP_TIME: c_int = 50;

/*
================
G_BounceMissile

================
*/
pub unsafe fn G_BounceMissile(ent: *mut gentity_t, trace: *mut trace_t, g: &mut Game) {
    let mut velocity: vec3_t = [0.0; 3];
    let dot: f32;
    let hitTime: c_int;

    // reflect the velocity on the trace plane
    hitTime = c_ftoi(
        g.level.previousTime as f32 + g.level.time.wrapping_sub(g.level.previousTime) as f32 * (*trace).fraction,
    );
    BG_EvaluateTrajectoryDelta(&(*ent).s.pos, hitTime, velocity.as_mut_ptr());
    dot = DotProduct(velocity.as_ptr(), (*trace).plane.normal.as_ptr());
    VectorMA(velocity.as_ptr(), -2.0 * dot, (*trace).plane.normal.as_ptr(), (*ent).s.pos.trDelta.as_mut_ptr());

    if (*ent).s.eFlags & EF_BOUNCE_HALF != 0 {
        VectorScale_d((*ent).s.pos.trDelta.as_ptr(), 0.65, (*ent).s.pos.trDelta.as_mut_ptr());
        // check for stop
        if (*trace).plane.normal[2] as f64 > 0.2 && VectorLength((*ent).s.pos.trDelta.as_ptr()) < 40.0 {
            G_SetOrigin(ent, (*trace).endpos.as_mut_ptr());
            return;
        }
    }

    VectorAdd((*ent).r.currentOrigin.as_ptr(), (*trace).plane.normal.as_ptr(), (*ent).r.currentOrigin.as_mut_ptr());
    VectorCopy((*ent).r.currentOrigin.as_ptr(), (*ent).s.pos.trBase.as_mut_ptr());
    (*ent).s.pos.trTime = g.level.time;
}

/*
================
G_ExplodeMissile

Explode a missile without an impact
================
*/
pub unsafe fn G_ExplodeMissile(ent: *mut gentity_t, g: &mut Game) {
    let mut dir: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];

    BG_EvaluateTrajectory(&(*ent).s.pos, g.level.time, origin.as_mut_ptr());
    SnapVector(origin.as_mut_ptr());
    G_SetOrigin(ent, origin.as_mut_ptr());

    // we don't have a valid direction, so just point straight up
    dir[1] = 0.0;
    dir[0] = 0.0;
    dir[2] = 1.0;

    (*ent).s.eType = ET_GENERAL;
    G_AddEvent(ent, EV_MISSILE_MISS, DirToByte(dir.as_mut_ptr()), g);

    (*ent).freeAfterEvent = qtrue;

    // splash damage
    if (*ent).splashDamage != 0 {
        if G_RadiusDamage(
            (*ent).r.currentOrigin.as_mut_ptr(),
            (*ent).parent.ptr(),
            (*ent).splashDamage as f32,
            (*ent).splashRadius as f32,
            ent,
            (*ent).splashMethodOfDeath,
            g,
        ) != 0
        {
            let c = g_entities[(*ent).r.ownerNum as usize].client;
            (*c).accuracy_hits = (*c).accuracy_hits.wrapping_add(1);
        }
    }

    trap_LinkEntity(&mut *ent);
}

/*
================
ProximityMine_Explode
================
*/
#[cfg(missionpack)]
unsafe fn ProximityMine_Explode(mine: *mut gentity_t, g: &mut Game) {
    G_ExplodeMissile(mine, g);
    // if the prox mine has a trigger free it
    if !(*mine).activator.ptr().is_null() {
        G_FreeEntity((*mine).activator.ptr(), g);
        (*mine).activator = EntIdx::NONE;
    }
}

/*
================
ProximityMine_Die
================
*/
#[cfg(missionpack)]
unsafe fn ProximityMine_Die(
    ent: *mut gentity_t,
    _inflictor: *mut gentity_t,
    _attacker: *mut gentity_t,
    _damage: c_int,
    _mod: c_int,
    g: &mut Game,
) {
    (*ent).think = Some(ProximityMine_Explode);
    (*ent).nextthink = g.level.time.wrapping_add(1);
}

/*
================
ProximityMine_Trigger
================
*/
#[cfg(missionpack)]
pub unsafe fn ProximityMine_Trigger(
    trigger: *mut gentity_t,
    other: *mut gentity_t,
    _trace: *mut trace_t,
    g: &mut Game,
) {
    let mut v: vec3_t = [0.0; 3];
    let mine: *mut gentity_t;

    if (*other).client.is_null() {
        return;
    }

    // trigger is a cube, do a distance test now to act as if it's a sphere
    VectorSubtract((*trigger).s.pos.trBase.as_ptr(), (*other).s.pos.trBase.as_ptr(), v.as_mut_ptr());
    if VectorLength(v.as_ptr()) > (*(*trigger).parent.ptr()).splashRadius as f32 {
        return;
    }

    if g_gametype.integer >= GT_TEAM {
        // don't trigger same team mines
        if (*(*trigger).parent.ptr()).s.generic1 == (*(*other).client).sess.sessionTeam {
            return;
        }
    }

    // ok, now check for ability to damage so we don't get triggered thru walls, closed doors, etc...
    if CanDamage(other, (*trigger).s.pos.trBase.as_mut_ptr()) == 0 {
        return;
    }

    // trigger the mine!
    mine = (*trigger).parent.ptr();
    (*mine).s.loopSound = 0;
    G_AddEvent(mine, EV_PROXIMITY_MINE_TRIGGER, 0, g);
    (*mine).nextthink = g.level.time.wrapping_add(500);

    G_FreeEntity(trigger, g);
}

/*
================
ProximityMine_Activate
================
*/
#[cfg(missionpack)]
unsafe fn ProximityMine_Activate(ent: *mut gentity_t, g: &mut Game) {
    let trigger: *mut gentity_t;
    let r: f32;

    (*ent).think = Some(ProximityMine_Explode);
    (*ent).nextthink = g.level.time.wrapping_add(g_proxMineTimeout.integer);

    (*ent).takedamage = qtrue;
    (*ent).health = 1;
    (*ent).die = Some(ProximityMine_Die);

    (*ent).s.loopSound = G_SoundIndex(c!("sound/weapons/proxmine/wstbtick.wav") as *mut c_char);

    // build the proximity trigger
    trigger = G_Spawn(g);

    (*trigger).classname = c!("proxmine_trigger") as *mut c_char;

    r = (*ent).splashRadius as f32;
    VectorSet((*trigger).r.mins.as_mut_ptr(), -r, -r, -r);
    VectorSet((*trigger).r.maxs.as_mut_ptr(), r, r, r);

    G_SetOrigin(trigger, (*ent).s.pos.trBase.as_mut_ptr());

    (*trigger).parent = EntIdx::of(ent);
    (*trigger).r.contents = CONTENTS_TRIGGER;
    (*trigger).touch = Some(ProximityMine_Trigger);

    trap_LinkEntity(&mut *trigger);

    // set pointer to trigger so the entity can be freed when the mine explodes
    (*ent).activator = EntIdx::of(trigger);
}

/*
================
ProximityMine_ExplodeOnPlayer
================
*/
#[cfg(missionpack)]
unsafe fn ProximityMine_ExplodeOnPlayer(mine: *mut gentity_t, g: &mut Game) {
    let player: *mut gentity_t;

    player = (*mine).enemy.ptr();
    (*(*player).client).ps.eFlags &= !EF_TICKING;

    if (*(*player).client).invulnerabilityTime > g.level.time {
        G_Damage(
            player,
            (*mine).parent.ptr(),
            (*mine).parent.ptr(),
            addr_of_mut!(vec3_origin) as *mut vec_t,
            (*mine).s.origin.as_mut_ptr(),
            1000,
            DAMAGE_NO_KNOCKBACK,
            MOD_JUICED,
            g,
        );
        (*(*player).client).invulnerabilityTime = 0;
        G_TempEntity((*(*player).client).ps.origin.as_mut_ptr(), EV_JUICED, g);
    } else {
        G_SetOrigin(mine, (*player).s.pos.trBase.as_mut_ptr());
        // make sure the explosion gets to the client
        (*mine).r.svFlags &= !SVF_NOCLIENT;
        (*mine).splashMethodOfDeath = MOD_PROXIMITY_MINE;
        G_ExplodeMissile(mine, g);
    }
}

/*
================
ProximityMine_Player
================
*/
#[cfg(missionpack)]
unsafe fn ProximityMine_Player(mine: *mut gentity_t, player: *mut gentity_t, g: &mut Game) {
    if (*mine).s.eFlags & EF_NODRAW != 0 {
        return;
    }

    G_AddEvent(mine, EV_PROXIMITY_MINE_STICK, 0, g);

    if (*player).s.eFlags & EF_TICKING != 0 {
        let act = (*player).activator.ptr();
        (*act).splashDamage = (*act).splashDamage.wrapping_add((*mine).splashDamage);
        (*act).splashRadius = c_dtoi((*act).splashRadius as f64 * 1.50);
        (*mine).think = Some(G_FreeEntity);
        (*mine).nextthink = g.level.time;
        return;
    }

    (*(*player).client).ps.eFlags |= EF_TICKING;
    (*player).activator = EntIdx::of(mine);

    (*mine).s.eFlags |= EF_NODRAW;
    (*mine).r.svFlags |= SVF_NOCLIENT;
    (*mine).s.pos.trType = TR_LINEAR;
    VectorClear((*mine).s.pos.trDelta.as_mut_ptr());

    (*mine).enemy = EntIdx::of(player);
    (*mine).think = Some(ProximityMine_ExplodeOnPlayer);
    if (*(*player).client).invulnerabilityTime > g.level.time {
        (*mine).nextthink = g.level.time.wrapping_add(2 * 1000);
    } else {
        (*mine).nextthink = g.level.time.wrapping_add(10 * 1000);
    }
}

/*
================
G_MissileImpact
================
*/
pub unsafe fn G_MissileImpact(ent: *mut gentity_t, trace: *mut trace_t, g: &mut Game) {
    let other: *mut gentity_t;
    let mut hitClient: qboolean = qfalse;
    #[cfg(missionpack)]
    let mut forward: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut impactpoint: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut bouncedir: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let eFlags: c_int;
    other = addr_of_mut!(g_entities[(*trace).entityNum as usize]);

    // check for bounce
    if (*other).takedamage == 0 && ((*ent).s.eFlags & (EF_BOUNCE | EF_BOUNCE_HALF)) != 0 {
        G_BounceMissile(ent, trace, g);
        G_AddEvent(ent, EV_GRENADE_BOUNCE, 0, g);
        return;
    }

    #[cfg(missionpack)]
    {
        if (*other).takedamage != 0 {
            if (*ent).s.weapon != WP_PROX_LAUNCHER {
                if !(*other).client.is_null() && (*(*other).client).invulnerabilityTime > g.level.time {
                    //
                    VectorCopy((*ent).s.pos.trDelta.as_ptr(), forward.as_mut_ptr());
                    VectorNormalize(forward.as_mut_ptr());
                    if G_InvulnerabilityEffect(
                        other,
                        forward.as_mut_ptr(),
                        (*ent).s.pos.trBase.as_mut_ptr(),
                        impactpoint.as_mut_ptr(),
                        bouncedir.as_mut_ptr(),
                        g,
                    ) != 0
                    {
                        VectorCopy(bouncedir.as_ptr(), (*trace).plane.normal.as_mut_ptr());
                        eFlags = (*ent).s.eFlags & EF_BOUNCE_HALF;
                        (*ent).s.eFlags &= !EF_BOUNCE_HALF;
                        G_BounceMissile(ent, trace, g);
                        (*ent).s.eFlags |= eFlags;
                    }
                    (*ent).target_ent = EntIdx::of(other);
                    return;
                }
            }
        }
    }
    // impact damage
    if (*other).takedamage != 0 {
        // FIXME: wrong damage direction?
        if (*ent).damage != 0 {
            let mut velocity: vec3_t = [0.0; 3];
            let owner = addr_of_mut!(g_entities[(*ent).r.ownerNum as usize]);

            if LogAccuracyHit(other, owner) != 0 {
                (*(*owner).client).accuracy_hits = (*(*owner).client).accuracy_hits.wrapping_add(1);
                hitClient = qtrue;
            }
            BG_EvaluateTrajectoryDelta(&(*ent).s.pos, g.level.time, velocity.as_mut_ptr());
            if VectorLength(velocity.as_ptr()) == 0.0 {
                velocity[2] = 1.0; // stepped on a grenade
            }
            G_Damage(
                other,
                ent,
                owner,
                velocity.as_mut_ptr(),
                (*ent).s.origin.as_mut_ptr(),
                (*ent).damage,
                0,
                (*ent).methodOfDeath,
                g,
            );
        }
    }

    #[cfg(missionpack)]
    {
        if (*ent).s.weapon == WP_PROX_LAUNCHER {
            if (*ent).s.pos.trType != TR_GRAVITY {
                return;
            }

            // if it's a player, stick it on to them (flag them and remove this entity)
            if (*other).s.eType == ET_PLAYER && (*other).health > 0 {
                ProximityMine_Player(ent, other, g);
                return;
            }

            SnapVectorTowards((*trace).endpos.as_mut_ptr(), (*ent).s.pos.trBase.as_mut_ptr());
            G_SetOrigin(ent, (*trace).endpos.as_mut_ptr());
            (*ent).s.pos.trType = TR_STATIONARY;
            VectorClear((*ent).s.pos.trDelta.as_mut_ptr());

            G_AddEvent(ent, EV_PROXIMITY_MINE_STICK, (*trace).surfaceFlags, g);

            (*ent).think = Some(ProximityMine_Activate);
            (*ent).nextthink = g.level.time.wrapping_add(2000);

            vectoangles((*trace).plane.normal.as_ptr(), (*ent).s.angles.as_mut_ptr());
            (*ent).s.angles[0] += 90.0;

            // link the prox mine to the other entity
            (*ent).enemy = EntIdx::of(other);
            (*ent).die = Some(ProximityMine_Die);
            VectorCopy((*trace).plane.normal.as_ptr(), (*ent).movedir.as_mut_ptr());
            VectorSet((*ent).r.mins.as_mut_ptr(), -4.0, -4.0, -4.0);
            VectorSet((*ent).r.maxs.as_mut_ptr(), 4.0, 4.0, 4.0);
            trap_LinkEntity(&mut *ent);

            return;
        }
    }

    if strcmp((*ent).classname, c!("hook")) == 0 {
        let nent: *mut gentity_t;
        let mut v: vec3_t = [0.0; 3];

        nent = G_Spawn(g);
        if (*other).takedamage != 0 && !(*other).client.is_null() {
            G_AddEvent(nent, EV_MISSILE_HIT, DirToByte((*trace).plane.normal.as_mut_ptr()), g);
            (*nent).s.otherEntityNum = (*other).s.number;

            (*ent).enemy = EntIdx::of(other);

            for k in 0..3 {
                v[k] = ((*other).r.currentOrigin[k] as f64 + ((*other).r.mins[k] + (*other).r.maxs[k]) as f64 * 0.5)
                    as f32;
            }

            SnapVectorTowards(v.as_mut_ptr(), (*ent).s.pos.trBase.as_mut_ptr());
        // save net bandwidth
        } else {
            VectorCopy((*trace).endpos.as_ptr(), v.as_mut_ptr());
            G_AddEvent(nent, EV_MISSILE_MISS, DirToByte((*trace).plane.normal.as_mut_ptr()), g);
            (*ent).enemy = EntIdx::NONE;
        }

        SnapVectorTowards(v.as_mut_ptr(), (*ent).s.pos.trBase.as_mut_ptr()); // save net bandwidth

        (*nent).freeAfterEvent = qtrue;
        // change over to a normal entity right at the point of impact
        (*nent).s.eType = ET_GENERAL;
        (*ent).s.eType = ET_GRAPPLE;

        G_SetOrigin(ent, v.as_mut_ptr());
        G_SetOrigin(nent, v.as_mut_ptr());

        (*ent).think = Some(Weapon_HookThink);
        (*ent).nextthink = g.level.time.wrapping_add(FRAMETIME);

        (*(*(*ent).parent.ptr()).client).ps.pm_flags |= PMF_GRAPPLE_PULL;
        VectorCopy((*ent).r.currentOrigin.as_ptr(), (*(*(*ent).parent.ptr()).client).ps.grapplePoint.as_mut_ptr());

        trap_LinkEntity(&mut *ent);
        trap_LinkEntity(&mut *nent);

        return;
    }

    // is it cheaper in bandwidth to just remove this ent and create a new
    // one, rather than changing the missile into the explosion?

    if (*other).takedamage != 0 && !(*other).client.is_null() {
        G_AddEvent(ent, EV_MISSILE_HIT, DirToByte((*trace).plane.normal.as_mut_ptr()), g);
        (*ent).s.otherEntityNum = (*other).s.number;
    } else if (*trace).surfaceFlags & SURF_METALSTEPS != 0 {
        G_AddEvent(ent, EV_MISSILE_MISS_METAL, DirToByte((*trace).plane.normal.as_mut_ptr()), g);
    } else {
        G_AddEvent(ent, EV_MISSILE_MISS, DirToByte((*trace).plane.normal.as_mut_ptr()), g);
    }

    (*ent).freeAfterEvent = qtrue;

    // change over to a normal entity right at the point of impact
    (*ent).s.eType = ET_GENERAL;

    SnapVectorTowards((*trace).endpos.as_mut_ptr(), (*ent).s.pos.trBase.as_mut_ptr()); // save net bandwidth

    G_SetOrigin(ent, (*trace).endpos.as_mut_ptr());

    // splash damage (doesn't apply to person directly hit)
    if (*ent).splashDamage != 0 {
        if G_RadiusDamage(
            (*trace).endpos.as_mut_ptr(),
            (*ent).parent.ptr(),
            (*ent).splashDamage as f32,
            (*ent).splashRadius as f32,
            other,
            (*ent).splashMethodOfDeath,
            g,
        ) != 0
        {
            if hitClient == 0 {
                let c = g_entities[(*ent).r.ownerNum as usize].client;
                (*c).accuracy_hits = (*c).accuracy_hits.wrapping_add(1);
            }
        }
    }

    trap_LinkEntity(&mut *ent);
}

/*
================
G_RunMissile
================
*/
pub unsafe fn G_RunMissile(ent: *mut gentity_t, g: &mut Game) {
    let mut origin: vec3_t = [0.0; 3];
    let mut tr: trace_t;
    let passent: c_int;

    // get current position
    BG_EvaluateTrajectory(&(*ent).s.pos, g.level.time, origin.as_mut_ptr());

    // if this missile bounced off an invulnerability sphere
    #[cfg(missionpack)]
    let prox_out = (*ent).s.weapon == WP_PROX_LAUNCHER && (*ent).count != 0;
    #[cfg(not(missionpack))]
    let prox_out = false;
    if !(*ent).target_ent.ptr().is_null() {
        passent = (*(*ent).target_ent.ptr()).s.number;
    }
    // prox mines that left the owner bbox will attach to anything, even the owner
    else if prox_out {
        passent = ENTITYNUM_NONE;
    } else {
        // ignore interactions with the missile owner
        passent = (*ent).r.ownerNum;
    }
    // trace a line from the previous position to the current position
    tr = trap_Trace(
        &(*ent).r.currentOrigin,
        Some(&(*ent).r.mins),
        Some(&(*ent).r.maxs),
        &origin,
        passent,
        (*ent).clipmask,
    );

    if tr.startsolid != 0 || tr.allsolid != 0 {
        // make sure the tr.entityNum is set to the entity we're stuck in
        tr = trap_Trace(
            &(*ent).r.currentOrigin,
            Some(&(*ent).r.mins),
            Some(&(*ent).r.maxs),
            &(*ent).r.currentOrigin,
            passent,
            (*ent).clipmask,
        );
        tr.fraction = 0.0;
    } else {
        VectorCopy(tr.endpos.as_ptr(), (*ent).r.currentOrigin.as_mut_ptr());
    }

    trap_LinkEntity(&mut *ent);

    if tr.fraction != 1.0 {
        // never explode or bounce on sky
        if tr.surfaceFlags & SURF_NOIMPACT != 0 {
            // If grapple, reset owner
            if !(*ent).parent.ptr().is_null()
                && !(*(*ent).parent.ptr()).client.is_null()
                && (*(*(*ent).parent.ptr()).client).hook.ptr() == ent
            {
                (*(*(*ent).parent.ptr()).client).hook = EntIdx::NONE;
            }
            G_FreeEntity(ent, g);
            return;
        }
        G_MissileImpact(ent, &mut tr, g);
        if (*ent).s.eType != ET_MISSILE {
            return; // exploded
        }
    }
    #[cfg(missionpack)]
    {
        // if the prox mine wasn't yet outside the player body
        if (*ent).s.weapon == WP_PROX_LAUNCHER && (*ent).count == 0 {
            // check if the prox mine is outside the owner bbox
            tr = trap_Trace(
                &(*ent).r.currentOrigin,
                Some(&(*ent).r.mins),
                Some(&(*ent).r.maxs),
                &(*ent).r.currentOrigin,
                ENTITYNUM_NONE,
                (*ent).clipmask,
            );
            if tr.startsolid == 0 || tr.entityNum != (*ent).r.ownerNum {
                (*ent).count = 1;
            }
        }
    }
    // check think function after bouncing
    G_RunThink(ent, g);
}

//=============================================================================

/*
=================
fire_plasma

=================
*/
pub unsafe fn fire_plasma(self_: *mut gentity_t, start: *mut vec_t, dir: *mut vec_t, g: &mut Game) -> *mut gentity_t {
    let bolt: *mut gentity_t;

    VectorNormalize(dir);

    bolt = G_Spawn(g);
    (*bolt).classname = c!("plasma") as *mut c_char;
    (*bolt).nextthink = g.level.time.wrapping_add(10000);
    (*bolt).think = Some(G_ExplodeMissile);
    (*bolt).s.eType = ET_MISSILE;
    (*bolt).r.svFlags = SVF_USE_CURRENT_ORIGIN;
    (*bolt).s.weapon = WP_PLASMAGUN;
    (*bolt).r.ownerNum = (*self_).s.number;
    (*bolt).parent = EntIdx::of(self_);
    (*bolt).damage = 20;
    (*bolt).splashDamage = 15;
    (*bolt).splashRadius = 20;
    (*bolt).methodOfDeath = MOD_PLASMA;
    (*bolt).splashMethodOfDeath = MOD_PLASMA_SPLASH;
    (*bolt).clipmask = MASK_SHOT;
    (*bolt).target_ent = EntIdx::NONE;

    (*bolt).s.pos.trType = TR_LINEAR;
    (*bolt).s.pos.trTime = g.level.time.wrapping_sub(MISSILE_PRESTEP_TIME); // move a bit on the very first frame
    VectorCopy(start, (*bolt).s.pos.trBase.as_mut_ptr());
    VectorScale(dir, 2000.0, (*bolt).s.pos.trDelta.as_mut_ptr());
    SnapVector((*bolt).s.pos.trDelta.as_mut_ptr()); // save net bandwidth

    VectorCopy(start, (*bolt).r.currentOrigin.as_mut_ptr());

    bolt
}

//=============================================================================

/*
=================
fire_grenade
=================
*/
pub unsafe fn fire_grenade(self_: *mut gentity_t, start: *mut vec_t, dir: *mut vec_t, g: &mut Game) -> *mut gentity_t {
    let bolt: *mut gentity_t;

    VectorNormalize(dir);

    bolt = G_Spawn(g);
    (*bolt).classname = c!("grenade") as *mut c_char;
    (*bolt).nextthink = g.level.time.wrapping_add(2500);
    (*bolt).think = Some(G_ExplodeMissile);
    (*bolt).s.eType = ET_MISSILE;
    (*bolt).r.svFlags = SVF_USE_CURRENT_ORIGIN;
    (*bolt).s.weapon = WP_GRENADE_LAUNCHER;
    (*bolt).s.eFlags = EF_BOUNCE_HALF;
    (*bolt).r.ownerNum = (*self_).s.number;
    (*bolt).parent = EntIdx::of(self_);
    (*bolt).damage = 100;
    (*bolt).splashDamage = 100;
    (*bolt).splashRadius = 150;
    (*bolt).methodOfDeath = MOD_GRENADE;
    (*bolt).splashMethodOfDeath = MOD_GRENADE_SPLASH;
    (*bolt).clipmask = MASK_SHOT;
    (*bolt).target_ent = EntIdx::NONE;

    (*bolt).s.pos.trType = TR_GRAVITY;
    (*bolt).s.pos.trTime = g.level.time.wrapping_sub(MISSILE_PRESTEP_TIME); // move a bit on the very first frame
    VectorCopy(start, (*bolt).s.pos.trBase.as_mut_ptr());
    VectorScale(dir, 700.0, (*bolt).s.pos.trDelta.as_mut_ptr());
    SnapVector((*bolt).s.pos.trDelta.as_mut_ptr()); // save net bandwidth

    VectorCopy(start, (*bolt).r.currentOrigin.as_mut_ptr());

    bolt
}

//=============================================================================

/*
=================
fire_bfg
=================
*/
pub unsafe fn fire_bfg(self_: *mut gentity_t, start: *mut vec_t, dir: *mut vec_t, g: &mut Game) -> *mut gentity_t {
    let bolt: *mut gentity_t;

    VectorNormalize(dir);

    bolt = G_Spawn(g);
    (*bolt).classname = c!("bfg") as *mut c_char;
    (*bolt).nextthink = g.level.time.wrapping_add(10000);
    (*bolt).think = Some(G_ExplodeMissile);
    (*bolt).s.eType = ET_MISSILE;
    (*bolt).r.svFlags = SVF_USE_CURRENT_ORIGIN;
    (*bolt).s.weapon = WP_BFG;
    (*bolt).r.ownerNum = (*self_).s.number;
    (*bolt).parent = EntIdx::of(self_);
    (*bolt).damage = 100;
    (*bolt).splashDamage = 100;
    (*bolt).splashRadius = 120;
    (*bolt).methodOfDeath = MOD_BFG;
    (*bolt).splashMethodOfDeath = MOD_BFG_SPLASH;
    (*bolt).clipmask = MASK_SHOT;
    (*bolt).target_ent = EntIdx::NONE;

    (*bolt).s.pos.trType = TR_LINEAR;
    (*bolt).s.pos.trTime = g.level.time.wrapping_sub(MISSILE_PRESTEP_TIME); // move a bit on the very first frame
    VectorCopy(start, (*bolt).s.pos.trBase.as_mut_ptr());
    VectorScale(dir, 2000.0, (*bolt).s.pos.trDelta.as_mut_ptr());
    SnapVector((*bolt).s.pos.trDelta.as_mut_ptr()); // save net bandwidth
    VectorCopy(start, (*bolt).r.currentOrigin.as_mut_ptr());

    bolt
}

//=============================================================================

/*
=================
fire_rocket
=================
*/
pub unsafe fn fire_rocket(self_: *mut gentity_t, start: *mut vec_t, dir: *mut vec_t, g: &mut Game) -> *mut gentity_t {
    let bolt: *mut gentity_t;

    VectorNormalize(dir);

    bolt = G_Spawn(g);
    (*bolt).classname = c!("rocket") as *mut c_char;
    (*bolt).nextthink = g.level.time.wrapping_add(15000);
    (*bolt).think = Some(G_ExplodeMissile);
    (*bolt).s.eType = ET_MISSILE;
    (*bolt).r.svFlags = SVF_USE_CURRENT_ORIGIN;
    (*bolt).s.weapon = WP_ROCKET_LAUNCHER;
    (*bolt).r.ownerNum = (*self_).s.number;
    (*bolt).parent = EntIdx::of(self_);
    (*bolt).damage = 100;
    (*bolt).splashDamage = 100;
    (*bolt).splashRadius = 120;
    (*bolt).methodOfDeath = MOD_ROCKET;
    (*bolt).splashMethodOfDeath = MOD_ROCKET_SPLASH;
    (*bolt).clipmask = MASK_SHOT;
    (*bolt).target_ent = EntIdx::NONE;

    (*bolt).s.pos.trType = TR_LINEAR;
    (*bolt).s.pos.trTime = g.level.time.wrapping_sub(MISSILE_PRESTEP_TIME); // move a bit on the very first frame
    VectorCopy(start, (*bolt).s.pos.trBase.as_mut_ptr());
    VectorScale(dir, 900.0, (*bolt).s.pos.trDelta.as_mut_ptr());
    SnapVector((*bolt).s.pos.trDelta.as_mut_ptr()); // save net bandwidth
    VectorCopy(start, (*bolt).r.currentOrigin.as_mut_ptr());

    bolt
}

/*
=================
fire_grapple
=================
*/
pub unsafe fn fire_grapple(self_: *mut gentity_t, start: *mut vec_t, dir: *mut vec_t, g: &mut Game) -> *mut gentity_t {
    let hook: *mut gentity_t;

    VectorNormalize(dir);

    hook = G_Spawn(g);
    (*hook).classname = c!("hook") as *mut c_char;
    (*hook).nextthink = g.level.time.wrapping_add(10000);
    (*hook).think = Some(Weapon_HookFree);
    (*hook).s.eType = ET_MISSILE;
    (*hook).r.svFlags = SVF_USE_CURRENT_ORIGIN;
    (*hook).s.weapon = WP_GRAPPLING_HOOK;
    (*hook).r.ownerNum = (*self_).s.number;
    (*hook).methodOfDeath = MOD_GRAPPLE;
    (*hook).clipmask = MASK_SHOT;
    (*hook).parent = EntIdx::of(self_);
    (*hook).target_ent = EntIdx::NONE;

    (*hook).s.pos.trType = TR_LINEAR;
    (*hook).s.pos.trTime = g.level.time.wrapping_sub(MISSILE_PRESTEP_TIME); // move a bit on the very first frame
    (*hook).s.otherEntityNum = (*self_).s.number; // use to match beam in client
    VectorCopy(start, (*hook).s.pos.trBase.as_mut_ptr());
    VectorScale(dir, 800.0, (*hook).s.pos.trDelta.as_mut_ptr());
    SnapVector((*hook).s.pos.trDelta.as_mut_ptr()); // save net bandwidth
    VectorCopy(start, (*hook).r.currentOrigin.as_mut_ptr());

    (*(*self_).client).hook = EntIdx::of(hook);

    hook
}

/*
=================
fire_nail
=================
*/
#[cfg(missionpack)]
const NAILGUN_SPREAD: c_int = 500;

#[cfg(missionpack)]
pub unsafe fn fire_nail(
    self_: *mut gentity_t,
    start: *mut vec_t,
    forward: *mut vec_t,
    right: *mut vec_t,
    up: *mut vec_t,
    g: &mut Game,
) -> *mut gentity_t {
    let bolt: *mut gentity_t;
    let mut dir: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut r: f32;
    let u: f32;
    let scale: f32;

    bolt = G_Spawn(g);
    (*bolt).classname = c!("nail") as *mut c_char;
    (*bolt).nextthink = g.level.time.wrapping_add(10000);
    (*bolt).think = Some(G_ExplodeMissile);
    (*bolt).s.eType = ET_MISSILE;
    (*bolt).r.svFlags = SVF_USE_CURRENT_ORIGIN;
    (*bolt).s.weapon = WP_NAILGUN;
    (*bolt).r.ownerNum = (*self_).s.number;
    (*bolt).parent = EntIdx::of(self_);
    (*bolt).damage = 20;
    (*bolt).methodOfDeath = MOD_NAIL;
    (*bolt).clipmask = MASK_SHOT;
    (*bolt).target_ent = EntIdx::NONE;

    (*bolt).s.pos.trType = TR_LINEAR;
    (*bolt).s.pos.trTime = g.level.time;
    VectorCopy(start, (*bolt).s.pos.trBase.as_mut_ptr());

    r = (random() as f64 * M_PI * 2.0f32 as f64) as f32;
    u = ((r as f64).sin() * crandom() * NAILGUN_SPREAD as f64 * 16.0) as f32;
    r = ((r as f64).cos() * crandom() * NAILGUN_SPREAD as f64 * 16.0) as f32;
    VectorMA(start, (8192 * 16) as f32, forward, end.as_mut_ptr());
    VectorMA(end.as_ptr(), r, right, end.as_mut_ptr());
    VectorMA(end.as_ptr(), u, up, end.as_mut_ptr());
    VectorSubtract(end.as_ptr(), start, dir.as_mut_ptr());
    VectorNormalize(dir.as_mut_ptr());

    scale = 555.0 + random() * 1800.0;
    VectorScale(dir.as_ptr(), scale, (*bolt).s.pos.trDelta.as_mut_ptr());
    SnapVector((*bolt).s.pos.trDelta.as_mut_ptr());

    VectorCopy(start, (*bolt).r.currentOrigin.as_mut_ptr());

    bolt
}

/*
=================
fire_prox
=================
*/
#[cfg(missionpack)]
pub unsafe fn fire_prox(self_: *mut gentity_t, start: *mut vec_t, dir: *mut vec_t, g: &mut Game) -> *mut gentity_t {
    let bolt: *mut gentity_t;

    VectorNormalize(dir);

    bolt = G_Spawn(g);
    (*bolt).classname = c!("prox mine") as *mut c_char;
    (*bolt).nextthink = g.level.time.wrapping_add(3000);
    (*bolt).think = Some(G_ExplodeMissile);
    (*bolt).s.eType = ET_MISSILE;
    (*bolt).r.svFlags = SVF_USE_CURRENT_ORIGIN;
    (*bolt).s.weapon = WP_PROX_LAUNCHER;
    (*bolt).s.eFlags = 0;
    (*bolt).r.ownerNum = (*self_).s.number;
    (*bolt).parent = EntIdx::of(self_);
    (*bolt).damage = 0;
    (*bolt).splashDamage = 100;
    (*bolt).splashRadius = 150;
    (*bolt).methodOfDeath = MOD_PROXIMITY_MINE;
    (*bolt).splashMethodOfDeath = MOD_PROXIMITY_MINE;
    (*bolt).clipmask = MASK_SHOT;
    (*bolt).target_ent = EntIdx::NONE;
    // count is used to check if the prox mine left the player bbox
    // if count == 1 then the prox mine left the player bbox and can attack to it
    (*bolt).count = 0;

    //FIXME: we prolly wanna abuse another field
    (*bolt).s.generic1 = (*(*self_).client).sess.sessionTeam;

    (*bolt).s.pos.trType = TR_GRAVITY;
    (*bolt).s.pos.trTime = g.level.time.wrapping_sub(MISSILE_PRESTEP_TIME); // move a bit on the very first frame
    VectorCopy(start, (*bolt).s.pos.trBase.as_mut_ptr());
    VectorScale(dir, 700.0, (*bolt).s.pos.trDelta.as_mut_ptr());
    SnapVector((*bolt).s.pos.trDelta.as_mut_ptr()); // save net bandwidth

    VectorCopy(start, (*bolt).r.currentOrigin.as_mut_ptr());

    bolt
}
