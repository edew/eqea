//! g_weapon.c: perform the server side effects of a weapon firing. The
//! hitscan weapons (machinegun, shotgun, railgun, lightning, gauntlet) trace
//! and damage here; the projectile weapons call g_missile.c's fire_*. The
//! quad factor, the aiming vectors and the wp_muzzle point of the shot being
//! fired are file statics, set by FireWeapon. Missionpack adds the nailgun,
//! the prox launcher, the chaingun, shots bouncing off invulnerability
//! spheres, and the kamikaze explosion.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
//!
//! Found in the C: nothing undefined. The parameters and locals that the
//! C names wp_forward, wp_right and wp_up (shadowing the file statics) are
//! forward_, right_ and up_ here: Rust cannot shadow a static.

// The C's #ifdef MISSIONPACK leaves some variables unused or never
// reassigned in baseq3.
#![cfg_attr(not(missionpack), allow(unused_mut, unused_variables))]

use super::*;

#[cfg(missionpack)]
const NUM_NAILSHOTS: c_int = 15;

/*
================
G_BounceProjectile
================
*/
#[cfg_attr(not(missionpack), allow(dead_code))] // MISSIONPACK code uses it
pub unsafe extern "C-unwind" fn G_BounceProjectile(
    start: *mut vec_t,
    impact: *mut vec_t,
    dir: *mut vec_t,
    endout: *mut vec_t,
) {
    let mut v: vec3_t = [0.0; 3];
    let mut newv: vec3_t = [0.0; 3];
    let dot: f32;

    VectorSubtract(impact, start, v.as_mut_ptr());
    dot = DotProduct(v.as_ptr(), dir);
    VectorMA(v.as_ptr(), -2.0 * dot, dir, newv.as_mut_ptr());

    VectorNormalize(newv.as_mut_ptr());
    VectorMA(impact, 8192.0, newv.as_ptr(), endout);
}

/*
======================================================================

GAUNTLET

======================================================================
*/

pub unsafe extern "C-unwind" fn Weapon_Gauntlet(_ent: *mut gentity_t) {}

/*
===============
CheckGauntletAttack
===============
*/
pub unsafe fn CheckGauntletAttack(ent: *mut gentity_t, g: &mut Game) -> qboolean {
    let mut tr: trace_t;
    let mut end: vec3_t = [0.0; 3];
    let tent: *mut gentity_t;
    let traceEnt: *mut gentity_t;
    let damage: c_int;

    // set aiming directions
    AngleVectors(
        (*(*ent).client).ps.viewangles.as_ptr(),
        g.wp_forward.as_mut_ptr(),
        g.wp_right.as_mut_ptr(),
        g.wp_up.as_mut_ptr(),
    );

    CalcMuzzlePoint(
        ent,
        g.wp_forward.as_mut_ptr(),
        g.wp_right.as_mut_ptr(),
        g.wp_up.as_mut_ptr(),
        g.wp_muzzle.as_mut_ptr(),
    );

    VectorMA(g.wp_muzzle.as_ptr(), 32.0, g.wp_forward.as_ptr(), end.as_mut_ptr());

    tr = trap_Trace(&g.wp_muzzle, None, None, &end, (*ent).s.number, MASK_SHOT);
    if tr.surfaceFlags & SURF_NOIMPACT != 0 {
        return qfalse;
    }

    traceEnt = addr_of_mut!(g_entities[tr.entityNum as usize]);

    // send blood impact
    if (*traceEnt).takedamage != 0 && !(*traceEnt).client.is_null() {
        tent = G_TempEntity(tr.endpos.as_mut_ptr(), EV_MISSILE_HIT, g);
        (*tent).s.otherEntityNum = (*traceEnt).s.number;
        (*tent).s.eventParm = DirToByte(tr.plane.normal.as_mut_ptr());
        (*tent).s.weapon = (*ent).s.weapon;
    }

    if (*traceEnt).takedamage == 0 {
        return qfalse;
    }

    if (*(*ent).client).ps.powerups[PW_QUAD as usize] != 0 {
        G_AddEvent(ent, EV_POWERUP_QUAD, 0, g);
        g.s_quadFactor = g_quadfactor.value;
    } else {
        g.s_quadFactor = 1.0;
    }
    #[cfg(missionpack)]
    {
        let pp = (*(*ent).client).persistantPowerup.ptr();
        if !pp.is_null() && !(*pp).item.is_null() && (*(*pp).item).giTag == PW_DOUBLER {
            g.s_quadFactor *= 2.0;
        }
    }

    damage = c_ftoi(50.0 * g.s_quadFactor);
    G_Damage(traceEnt, ent, ent, g.wp_forward.as_mut_ptr(), tr.endpos.as_mut_ptr(), damage, 0, MOD_GAUNTLET, g);

    qtrue
}

/*
======================================================================

MACHINEGUN

======================================================================
*/

/*
======================
SnapVectorTowards

Round a vector to integers for more efficient network
transmission, but make sure that it rounds towards a given point
rather than blindly truncating.  This prevents it from truncating
into a wall.
======================
*/
pub unsafe extern "C-unwind" fn SnapVectorTowards(v: *mut vec_t, to: *mut vec_t) {
    for i in 0..3 {
        if *to.add(i) <= *v.add(i) {
            *v.add(i) = c_ftoi(*v.add(i)) as f32;
        } else {
            *v.add(i) = c_ftoi(*v.add(i)).wrapping_add(1) as f32;
        }
    }
}

#[cfg(missionpack)]
const CHAINGUN_SPREAD: c_int = 600;
const MACHINEGUN_SPREAD: c_int = 200;
const MACHINEGUN_DAMAGE: c_int = 7;
const MACHINEGUN_TEAM_DAMAGE: c_int = 5; // wimpier MG in teamplay

pub unsafe fn Bullet_Fire(ent: *mut gentity_t, spread: f32, mut damage: c_int, g: &mut Game) {
    let mut tr: trace_t;
    let mut end: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut impactpoint: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut bouncedir: vec3_t = [0.0; 3];
    let mut r: f32;
    let u: f32;
    let mut traceEnt: *mut gentity_t;
    let mut passent: c_int;

    damage = c_ftoi(damage as f32 * g.s_quadFactor);

    r = (random() as f64 * M_PI * 2.0f32 as f64) as f32;
    u = ((r as f64).sin() * crandom() * spread as f64 * 16.0) as f32;
    r = ((r as f64).cos() * crandom() * spread as f64 * 16.0) as f32;
    VectorMA(g.wp_muzzle.as_ptr(), (8192 * 16) as f32, g.wp_forward.as_ptr(), end.as_mut_ptr());
    VectorMA(end.as_ptr(), r, g.wp_right.as_ptr(), end.as_mut_ptr());
    VectorMA(end.as_ptr(), u, g.wp_up.as_ptr(), end.as_mut_ptr());

    passent = (*ent).s.number;
    for _i in 0..10 {
        tr = trap_Trace(&g.wp_muzzle, None, None, &end, passent, MASK_SHOT);
        if tr.surfaceFlags & SURF_NOIMPACT != 0 {
            return;
        }

        traceEnt = addr_of_mut!(g_entities[tr.entityNum as usize]);

        // snap the endpos to integers, but nudged towards the line
        SnapVectorTowards(tr.endpos.as_mut_ptr(), g.wp_muzzle.as_mut_ptr());

        // send bullet impact
        let tent: *mut gentity_t;
        if (*traceEnt).takedamage != 0 && !(*traceEnt).client.is_null() {
            tent = G_TempEntity(tr.endpos.as_mut_ptr(), EV_BULLET_HIT_FLESH, g);
            (*tent).s.eventParm = (*traceEnt).s.number;
            if LogAccuracyHit(traceEnt, ent) != 0 {
                (*(*ent).client).accuracy_hits = (*(*ent).client).accuracy_hits.wrapping_add(1);
            }
        } else {
            tent = G_TempEntity(tr.endpos.as_mut_ptr(), EV_BULLET_HIT_WALL, g);
            (*tent).s.eventParm = DirToByte(tr.plane.normal.as_mut_ptr());
        }
        (*tent).s.otherEntityNum = (*ent).s.number;

        if (*traceEnt).takedamage != 0 {
            #[cfg(missionpack)]
            {
                if !(*traceEnt).client.is_null() && (*(*traceEnt).client).invulnerabilityTime > g.level.time {
                    if G_InvulnerabilityEffect(
                        traceEnt,
                        g.wp_forward.as_mut_ptr(),
                        tr.endpos.as_mut_ptr(),
                        impactpoint.as_mut_ptr(),
                        bouncedir.as_mut_ptr(),
                        g,
                    ) != 0
                    {
                        G_BounceProjectile(
                            g.wp_muzzle.as_mut_ptr(),
                            impactpoint.as_mut_ptr(),
                            bouncedir.as_mut_ptr(),
                            end.as_mut_ptr(),
                        );
                        VectorCopy(impactpoint.as_ptr(), g.wp_muzzle.as_mut_ptr());
                        // the player can hit him/herself with the bounced rail
                        passent = ENTITYNUM_NONE;
                    } else {
                        VectorCopy(tr.endpos.as_ptr(), g.wp_muzzle.as_mut_ptr());
                        passent = (*traceEnt).s.number;
                    }
                    continue;
                } else {
                    G_Damage(
                        traceEnt,
                        ent,
                        ent,
                        g.wp_forward.as_mut_ptr(),
                        tr.endpos.as_mut_ptr(),
                        damage,
                        0,
                        MOD_MACHINEGUN,
                        g,
                    );
                }
            }
            #[cfg(not(missionpack))]
            {
                G_Damage(
                    traceEnt,
                    ent,
                    ent,
                    g.wp_forward.as_mut_ptr(),
                    tr.endpos.as_mut_ptr(),
                    damage,
                    0,
                    MOD_MACHINEGUN,
                    g,
                );
            }
        }
        break;
    }
}

/*
======================================================================

BFG

======================================================================
*/

pub unsafe fn BFG_Fire(ent: *mut gentity_t, g: &mut Game) {
    let m: *mut gentity_t;

    m = fire_bfg(ent, g.wp_muzzle.as_mut_ptr(), g.wp_forward.as_mut_ptr(), g);
    (*m).damage = c_ftoi((*m).damage as f32 * g.s_quadFactor);
    (*m).splashDamage = c_ftoi((*m).splashDamage as f32 * g.s_quadFactor);

    //	VectorAdd( m->s.pos.trDelta, ent->client->ps.velocity, m->s.pos.trDelta );	// "real" physics
}

/*
======================================================================

SHOTGUN

======================================================================
*/

// DEFAULT_SHOTGUN_SPREAD and DEFAULT_SHOTGUN_COUNT	are in bg_public.h, because
// client predicts same spreads
const DEFAULT_SHOTGUN_DAMAGE: c_int = 10;

pub unsafe fn ShotgunPellet(start: *mut vec_t, end: *mut vec_t, ent: *mut gentity_t, g: &mut Game) -> qboolean {
    let mut tr: trace_t;
    let mut damage: c_int;
    let mut passent: c_int;
    let mut traceEnt: *mut gentity_t;
    #[cfg(missionpack)]
    let mut impactpoint: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut bouncedir: vec3_t = [0.0; 3];
    let mut tr_start: vec3_t = [0.0; 3];
    let mut tr_end: vec3_t = [0.0; 3];

    passent = (*ent).s.number;
    VectorCopy(start, tr_start.as_mut_ptr());
    VectorCopy(end, tr_end.as_mut_ptr());
    for _i in 0..10 {
        tr = trap_Trace(&tr_start, None, None, &tr_end, passent, MASK_SHOT);
        traceEnt = addr_of_mut!(g_entities[tr.entityNum as usize]);

        // send bullet impact
        if tr.surfaceFlags & SURF_NOIMPACT != 0 {
            return qfalse;
        }

        if (*traceEnt).takedamage != 0 {
            damage = c_ftoi(DEFAULT_SHOTGUN_DAMAGE as f32 * g.s_quadFactor);
            #[cfg(missionpack)]
            {
                if !(*traceEnt).client.is_null() && (*(*traceEnt).client).invulnerabilityTime > g.level.time {
                    if G_InvulnerabilityEffect(
                        traceEnt,
                        g.wp_forward.as_mut_ptr(),
                        tr.endpos.as_mut_ptr(),
                        impactpoint.as_mut_ptr(),
                        bouncedir.as_mut_ptr(),
                        g,
                    ) != 0
                    {
                        G_BounceProjectile(
                            tr_start.as_mut_ptr(),
                            impactpoint.as_mut_ptr(),
                            bouncedir.as_mut_ptr(),
                            tr_end.as_mut_ptr(),
                        );
                        VectorCopy(impactpoint.as_ptr(), tr_start.as_mut_ptr());
                        // the player can hit him/herself with the bounced rail
                        passent = ENTITYNUM_NONE;
                    } else {
                        VectorCopy(tr.endpos.as_ptr(), tr_start.as_mut_ptr());
                        passent = (*traceEnt).s.number;
                    }
                    continue;
                } else {
                    G_Damage(
                        traceEnt,
                        ent,
                        ent,
                        g.wp_forward.as_mut_ptr(),
                        tr.endpos.as_mut_ptr(),
                        damage,
                        0,
                        MOD_SHOTGUN,
                        g,
                    );
                    if LogAccuracyHit(traceEnt, ent) != 0 {
                        return qtrue;
                    }
                }
            }
            #[cfg(not(missionpack))]
            {
                G_Damage(
                    traceEnt,
                    ent,
                    ent,
                    g.wp_forward.as_mut_ptr(),
                    tr.endpos.as_mut_ptr(),
                    damage,
                    0,
                    MOD_SHOTGUN,
                    g,
                );
                if LogAccuracyHit(traceEnt, ent) != 0 {
                    return qtrue;
                }
            }
        }
        return qfalse;
    }
    qfalse
}

// this should match CG_ShotgunPattern
pub unsafe fn ShotgunPattern(
    origin: *mut vec_t,
    origin2: *mut vec_t,
    mut seed: c_int,
    ent: *mut gentity_t,
    g: &mut Game,
) {
    let mut r: f32;
    let mut u: f32;
    let mut end: vec3_t = [0.0; 3];
    let mut forward_: vec3_t = [0.0; 3];
    let mut right_: vec3_t = [0.0; 3];
    let mut up_: vec3_t = [0.0; 3];
    let oldScore: c_int;
    let mut hitClient: qboolean = qfalse;

    // derive the wp_right and wp_up vectors from the wp_forward vector, because
    // the client won't have any other information
    VectorNormalize2(origin2, forward_.as_mut_ptr());
    PerpendicularVector(right_.as_mut_ptr(), forward_.as_ptr());
    CrossProduct(forward_.as_ptr(), right_.as_ptr(), up_.as_mut_ptr());

    oldScore = (*(*ent).client).ps.persistant[PERS_SCORE as usize];
    let _ = oldScore; // unused in the C too

    // generate the "random" spread pattern
    for _i in 0..DEFAULT_SHOTGUN_COUNT {
        r = Q_crandom(&mut seed) * DEFAULT_SHOTGUN_SPREAD as f32 * 16.0;
        u = Q_crandom(&mut seed) * DEFAULT_SHOTGUN_SPREAD as f32 * 16.0;
        VectorMA(origin, (8192 * 16) as f32, forward_.as_ptr(), end.as_mut_ptr());
        VectorMA(end.as_ptr(), r, right_.as_ptr(), end.as_mut_ptr());
        VectorMA(end.as_ptr(), u, up_.as_ptr(), end.as_mut_ptr());
        if ShotgunPellet(origin, end.as_mut_ptr(), ent, g) != 0 && hitClient == 0 {
            hitClient = qtrue;
            (*(*ent).client).accuracy_hits = (*(*ent).client).accuracy_hits.wrapping_add(1);
        }
    }
}

pub unsafe fn weapon_supershotgun_fire(ent: *mut gentity_t, g: &mut Game) {
    let tent: *mut gentity_t;

    // send shotgun blast
    tent = G_TempEntity(g.wp_muzzle.as_mut_ptr(), EV_SHOTGUN, g);
    VectorScale(g.wp_forward.as_ptr(), 4096.0, (*tent).s.origin2.as_mut_ptr());
    SnapVector((*tent).s.origin2.as_mut_ptr());
    (*tent).s.eventParm = rand() & 255; // seed for spread pattern
    (*tent).s.otherEntityNum = (*ent).s.number;

    ShotgunPattern((*tent).s.pos.trBase.as_mut_ptr(), (*tent).s.origin2.as_mut_ptr(), (*tent).s.eventParm, ent, g);
}

/*
======================================================================

GRENADE LAUNCHER

======================================================================
*/

pub unsafe fn weapon_grenadelauncher_fire(ent: *mut gentity_t, g: &mut Game) {
    let m: *mut gentity_t;

    // extra vertical velocity
    g.wp_forward[2] += 0.2f32;
    VectorNormalize(g.wp_forward.as_mut_ptr());

    m = fire_grenade(ent, g.wp_muzzle.as_mut_ptr(), g.wp_forward.as_mut_ptr(), g);
    (*m).damage = c_ftoi((*m).damage as f32 * g.s_quadFactor);
    (*m).splashDamage = c_ftoi((*m).splashDamage as f32 * g.s_quadFactor);

    //	VectorAdd( m->s.pos.trDelta, ent->client->ps.velocity, m->s.pos.trDelta );	// "real" physics
}

/*
======================================================================

ROCKET

======================================================================
*/

pub unsafe fn Weapon_RocketLauncher_Fire(ent: *mut gentity_t, g: &mut Game) {
    let m: *mut gentity_t;

    m = fire_rocket(ent, g.wp_muzzle.as_mut_ptr(), g.wp_forward.as_mut_ptr(), g);
    (*m).damage = c_ftoi((*m).damage as f32 * g.s_quadFactor);
    (*m).splashDamage = c_ftoi((*m).splashDamage as f32 * g.s_quadFactor);

    //	VectorAdd( m->s.pos.trDelta, ent->client->ps.velocity, m->s.pos.trDelta );	// "real" physics
}

/*
======================================================================

PLASMA GUN

======================================================================
*/

pub unsafe fn Weapon_Plasmagun_Fire(ent: *mut gentity_t, g: &mut Game) {
    let m: *mut gentity_t;

    m = fire_plasma(ent, g.wp_muzzle.as_mut_ptr(), g.wp_forward.as_mut_ptr(), g);
    (*m).damage = c_ftoi((*m).damage as f32 * g.s_quadFactor);
    (*m).splashDamage = c_ftoi((*m).splashDamage as f32 * g.s_quadFactor);

    //	VectorAdd( m->s.pos.trDelta, ent->client->ps.velocity, m->s.pos.trDelta );	// "real" physics
}

/*
======================================================================

RAILGUN

======================================================================
*/

/*
=================
weapon_railgun_fire
=================
*/
const MAX_RAIL_HITS: usize = 4;
pub unsafe fn weapon_railgun_fire(ent: *mut gentity_t, g: &mut Game) {
    let mut end: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut impactpoint: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut bouncedir: vec3_t = [0.0; 3];
    let mut trace: trace_t;
    let mut tent: *mut gentity_t;
    let mut traceEnt: *mut gentity_t;
    let damage: c_int;
    let mut hits: c_int;
    let mut unlinked: usize;
    let mut passent: c_int;
    let mut unlinkedEntities: [*mut gentity_t; MAX_RAIL_HITS] = [null_mut(); MAX_RAIL_HITS];
    let client = (*ent).client;

    damage = c_ftoi(100.0 * g.s_quadFactor);

    VectorMA(g.wp_muzzle.as_ptr(), 8192.0, g.wp_forward.as_ptr(), end.as_mut_ptr());

    // trace only against the solids, so the railgun will go through people
    unlinked = 0;
    hits = 0;
    passent = (*ent).s.number;
    loop {
        trace = trap_Trace(&g.wp_muzzle, None, None, &end, passent, MASK_SHOT);
        if trace.entityNum >= ENTITYNUM_MAX_NORMAL {
            break;
        }
        traceEnt = addr_of_mut!(g_entities[trace.entityNum as usize]);
        if (*traceEnt).takedamage != 0 {
            #[cfg(missionpack)]
            {
                if !(*traceEnt).client.is_null() && (*(*traceEnt).client).invulnerabilityTime > g.level.time {
                    if G_InvulnerabilityEffect(
                        traceEnt,
                        g.wp_forward.as_mut_ptr(),
                        trace.endpos.as_mut_ptr(),
                        impactpoint.as_mut_ptr(),
                        bouncedir.as_mut_ptr(),
                        g,
                    ) != 0
                    {
                        G_BounceProjectile(
                            g.wp_muzzle.as_mut_ptr(),
                            impactpoint.as_mut_ptr(),
                            bouncedir.as_mut_ptr(),
                            end.as_mut_ptr(),
                        );
                        // snap the endpos to integers to save net bandwidth, but nudged towards the line
                        SnapVectorTowards(trace.endpos.as_mut_ptr(), g.wp_muzzle.as_mut_ptr());
                        // send railgun beam effect
                        tent = G_TempEntity(trace.endpos.as_mut_ptr(), EV_RAILTRAIL, g);
                        // set player number for custom colors on the railtrail
                        (*tent).s.clientNum = (*ent).s.clientNum;
                        VectorCopy(g.wp_muzzle.as_ptr(), (*tent).s.origin2.as_mut_ptr());
                        // move origin a bit to come closer to the drawn gun wp_muzzle
                        VectorMA((*tent).s.origin2.as_ptr(), 4.0, g.wp_right.as_ptr(), (*tent).s.origin2.as_mut_ptr());
                        VectorMA((*tent).s.origin2.as_ptr(), -1.0, g.wp_up.as_ptr(), (*tent).s.origin2.as_mut_ptr());
                        (*tent).s.eventParm = 255; // don't make the explosion at the end
                                                   //
                        VectorCopy(impactpoint.as_ptr(), g.wp_muzzle.as_mut_ptr());
                        // the player can hit him/herself with the bounced rail
                        passent = ENTITYNUM_NONE;
                    }
                } else {
                    if LogAccuracyHit(traceEnt, ent) != 0 {
                        hits += 1;
                    }
                    G_Damage(
                        traceEnt,
                        ent,
                        ent,
                        g.wp_forward.as_mut_ptr(),
                        trace.endpos.as_mut_ptr(),
                        damage,
                        0,
                        MOD_RAILGUN,
                        g,
                    );
                }
            }
            #[cfg(not(missionpack))]
            {
                if LogAccuracyHit(traceEnt, ent) != 0 {
                    hits += 1;
                }
                G_Damage(
                    traceEnt,
                    ent,
                    ent,
                    g.wp_forward.as_mut_ptr(),
                    trace.endpos.as_mut_ptr(),
                    damage,
                    0,
                    MOD_RAILGUN,
                    g,
                );
            }
        }
        if trace.contents & CONTENTS_SOLID != 0 {
            break; // we hit something solid enough to stop the beam
        }
        // unlink this entity, so the next trace will go past it
        trap_UnlinkEntity(&mut *traceEnt);
        unlinkedEntities[unlinked] = traceEnt;
        unlinked += 1;
        if !(unlinked < MAX_RAIL_HITS) {
            break;
        }
    }

    // link back in any entities we unlinked
    for i in 0..unlinked {
        trap_LinkEntity(&mut *unlinkedEntities[i]);
    }

    // the final trace endpos will be the terminal point of the rail trail

    // snap the endpos to integers to save net bandwidth, but nudged towards the line
    SnapVectorTowards(trace.endpos.as_mut_ptr(), g.wp_muzzle.as_mut_ptr());

    // send railgun beam effect
    tent = G_TempEntity(trace.endpos.as_mut_ptr(), EV_RAILTRAIL, g);

    // set player number for custom colors on the railtrail
    (*tent).s.clientNum = (*ent).s.clientNum;

    VectorCopy(g.wp_muzzle.as_ptr(), (*tent).s.origin2.as_mut_ptr());
    // move origin a bit to come closer to the drawn gun wp_muzzle
    VectorMA((*tent).s.origin2.as_ptr(), 4.0, g.wp_right.as_ptr(), (*tent).s.origin2.as_mut_ptr());
    VectorMA((*tent).s.origin2.as_ptr(), -1.0, g.wp_up.as_ptr(), (*tent).s.origin2.as_mut_ptr());

    // no explosion at end if SURF_NOIMPACT, but still make the trail
    if trace.surfaceFlags & SURF_NOIMPACT != 0 {
        (*tent).s.eventParm = 255; // don't make the explosion at the end
    } else {
        (*tent).s.eventParm = DirToByte(trace.plane.normal.as_mut_ptr());
    }
    (*tent).s.clientNum = (*ent).s.clientNum;

    // give the shooter a reward sound if they have made two railgun hits in a row
    if hits == 0 {
        // complete miss
        (*client).accurateCount = 0;
    } else {
        // check for "impressive" reward sound
        (*client).accurateCount = (*client).accurateCount.wrapping_add(hits);
        if (*client).accurateCount >= 2 {
            (*client).accurateCount -= 2;
            (*client).ps.persistant[PERS_IMPRESSIVE_COUNT as usize] =
                (*client).ps.persistant[PERS_IMPRESSIVE_COUNT as usize].wrapping_add(1);
            // add the sprite over the player's head
            (*client).ps.eFlags &= !(EF_AWARD_IMPRESSIVE
                | EF_AWARD_EXCELLENT
                | EF_AWARD_GAUNTLET
                | EF_AWARD_ASSIST
                | EF_AWARD_DEFEND
                | EF_AWARD_CAP);
            (*client).ps.eFlags |= EF_AWARD_IMPRESSIVE;
            (*client).rewardTime = g.level.time.wrapping_add(REWARD_SPRITE_TIME);
        }
        (*client).accuracy_hits = (*client).accuracy_hits.wrapping_add(1);
    }
}

/*
======================================================================

GRAPPLING HOOK

======================================================================
*/

pub unsafe fn Weapon_GrapplingHook_Fire(ent: *mut gentity_t, g: &mut Game) {
    if (*(*ent).client).fireHeld == 0 && (*(*ent).client).hook.ptr().is_null() {
        fire_grapple(ent, g.wp_muzzle.as_mut_ptr(), g.wp_forward.as_mut_ptr(), g);
    }

    (*(*ent).client).fireHeld = qtrue;
}

pub unsafe fn Weapon_HookFree(ent: *mut gentity_t, g: &mut Game) {
    (*(*(*ent).parent.ptr()).client).hook = EntIdx::NONE;
    (*(*(*ent).parent.ptr()).client).ps.pm_flags &= !PMF_GRAPPLE_PULL;
    G_FreeEntity(ent, g);
}

#[cfg_attr(missionpack, allow(unused_variables))]
pub unsafe fn Weapon_HookThink(ent: *mut gentity_t, g: &mut Game) {
    if !(*ent).enemy.ptr().is_null() {
        let mut v: vec3_t = [0.0; 3];
        let mut oldorigin: vec3_t = [0.0; 3];
        let enemy = (*ent).enemy.ptr();

        VectorCopy((*ent).r.currentOrigin.as_ptr(), oldorigin.as_mut_ptr());
        for k in 0..3 {
            v[k] = ((*enemy).r.currentOrigin[k] as f64 + ((*enemy).r.mins[k] + (*enemy).r.maxs[k]) as f64 * 0.5) as f32;
        }
        SnapVectorTowards(v.as_mut_ptr(), oldorigin.as_mut_ptr()); // save net bandwidth

        G_SetOrigin(ent, v.as_mut_ptr());
    }

    VectorCopy((*ent).r.currentOrigin.as_ptr(), (*(*(*ent).parent.ptr()).client).ps.grapplePoint.as_mut_ptr());
}

/*
======================================================================

LIGHTNING GUN

======================================================================
*/

#[cfg_attr(not(missionpack), allow(unused_variables))]
pub unsafe fn Weapon_LightningFire(ent: *mut gentity_t, g: &mut Game) {
    let mut tr: trace_t;
    let mut end: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut impactpoint: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut bouncedir: vec3_t = [0.0; 3];
    let mut traceEnt: *mut gentity_t;
    let mut tent: *mut gentity_t;
    let damage: c_int;
    let mut passent: c_int;

    damage = c_ftoi(8.0 * g.s_quadFactor);

    passent = (*ent).s.number;
    for i in 0..10 {
        VectorMA(g.wp_muzzle.as_ptr(), LIGHTNING_RANGE as f32, g.wp_forward.as_ptr(), end.as_mut_ptr());

        tr = trap_Trace(&g.wp_muzzle, None, None, &end, passent, MASK_SHOT);

        #[cfg(missionpack)]
        {
            // if not the first trace (the lightning bounced of an invulnerability sphere)
            if i != 0 {
                // add bounced off lightning bolt temp entity
                // the first lightning bolt is a cgame only visual
                //
                tent = G_TempEntity(g.wp_muzzle.as_mut_ptr(), EV_LIGHTNINGBOLT, g);
                VectorCopy(tr.endpos.as_ptr(), end.as_mut_ptr());
                SnapVector(end.as_mut_ptr());
                VectorCopy(end.as_ptr(), (*tent).s.origin2.as_mut_ptr());
            }
        }
        if tr.entityNum == ENTITYNUM_NONE {
            return;
        }

        traceEnt = addr_of_mut!(g_entities[tr.entityNum as usize]);

        if (*traceEnt).takedamage != 0 {
            #[cfg(missionpack)]
            {
                if !(*traceEnt).client.is_null() && (*(*traceEnt).client).invulnerabilityTime > g.level.time {
                    if G_InvulnerabilityEffect(
                        traceEnt,
                        g.wp_forward.as_mut_ptr(),
                        tr.endpos.as_mut_ptr(),
                        impactpoint.as_mut_ptr(),
                        bouncedir.as_mut_ptr(),
                        g,
                    ) != 0
                    {
                        G_BounceProjectile(
                            g.wp_muzzle.as_mut_ptr(),
                            impactpoint.as_mut_ptr(),
                            bouncedir.as_mut_ptr(),
                            end.as_mut_ptr(),
                        );
                        VectorCopy(impactpoint.as_ptr(), g.wp_muzzle.as_mut_ptr());
                        VectorSubtract(end.as_ptr(), impactpoint.as_ptr(), g.wp_forward.as_mut_ptr());
                        VectorNormalize(g.wp_forward.as_mut_ptr());
                        // the player can hit him/herself with the bounced lightning
                        passent = ENTITYNUM_NONE;
                    } else {
                        VectorCopy(tr.endpos.as_ptr(), g.wp_muzzle.as_mut_ptr());
                        passent = (*traceEnt).s.number;
                    }
                    continue;
                } else {
                    G_Damage(
                        traceEnt,
                        ent,
                        ent,
                        g.wp_forward.as_mut_ptr(),
                        tr.endpos.as_mut_ptr(),
                        damage,
                        0,
                        MOD_LIGHTNING,
                        g,
                    );
                }
            }
            #[cfg(not(missionpack))]
            {
                G_Damage(
                    traceEnt,
                    ent,
                    ent,
                    g.wp_forward.as_mut_ptr(),
                    tr.endpos.as_mut_ptr(),
                    damage,
                    0,
                    MOD_LIGHTNING,
                    g,
                );
            }
        }

        if (*traceEnt).takedamage != 0 && !(*traceEnt).client.is_null() {
            tent = G_TempEntity(tr.endpos.as_mut_ptr(), EV_MISSILE_HIT, g);
            (*tent).s.otherEntityNum = (*traceEnt).s.number;
            (*tent).s.eventParm = DirToByte(tr.plane.normal.as_mut_ptr());
            (*tent).s.weapon = (*ent).s.weapon;
            if LogAccuracyHit(traceEnt, ent) != 0 {
                (*(*ent).client).accuracy_hits = (*(*ent).client).accuracy_hits.wrapping_add(1);
            }
        } else if tr.surfaceFlags & SURF_NOIMPACT == 0 {
            tent = G_TempEntity(tr.endpos.as_mut_ptr(), EV_MISSILE_MISS, g);
            (*tent).s.eventParm = DirToByte(tr.plane.normal.as_mut_ptr());
        }

        break;
    }
}

/*
======================================================================

NAILGUN

======================================================================
*/

#[cfg(missionpack)]
pub unsafe fn Weapon_Nailgun_Fire(ent: *mut gentity_t, g: &mut Game) {
    let mut m: *mut gentity_t;

    for _count in 0..NUM_NAILSHOTS {
        m = fire_nail(
            ent,
            g.wp_muzzle.as_mut_ptr(),
            g.wp_forward.as_mut_ptr(),
            g.wp_right.as_mut_ptr(),
            g.wp_up.as_mut_ptr(),
            g,
        );
        (*m).damage = c_ftoi((*m).damage as f32 * g.s_quadFactor);
        (*m).splashDamage = c_ftoi((*m).splashDamage as f32 * g.s_quadFactor);
    }

    //	VectorAdd( m->s.pos.trDelta, ent->client->ps.velocity, m->s.pos.trDelta );	// "real" physics
}

/*
======================================================================

PROXIMITY MINE LAUNCHER

======================================================================
*/

#[cfg(missionpack)]
pub unsafe fn weapon_proxlauncher_fire(ent: *mut gentity_t, g: &mut Game) {
    let m: *mut gentity_t;

    // extra vertical velocity
    g.wp_forward[2] += 0.2f32;
    VectorNormalize(g.wp_forward.as_mut_ptr());

    m = fire_prox(ent, g.wp_muzzle.as_mut_ptr(), g.wp_forward.as_mut_ptr(), g);
    (*m).damage = c_ftoi((*m).damage as f32 * g.s_quadFactor);
    (*m).splashDamage = c_ftoi((*m).splashDamage as f32 * g.s_quadFactor);

    //	VectorAdd( m->s.pos.trDelta, ent->client->ps.velocity, m->s.pos.trDelta );	// "real" physics
}

//======================================================================

/*
===============
LogAccuracyHit
===============
*/
pub unsafe extern "C-unwind" fn LogAccuracyHit(target: *mut gentity_t, attacker: *mut gentity_t) -> qboolean {
    if (*target).takedamage == 0 {
        return qfalse;
    }

    if target == attacker {
        return qfalse;
    }

    if (*target).client.is_null() {
        return qfalse;
    }

    if (*attacker).client.is_null() {
        return qfalse;
    }

    if (*(*target).client).ps.stats[STAT_HEALTH as usize] <= 0 {
        return qfalse;
    }

    if OnSameTeam(target, attacker) != 0 {
        return qfalse;
    }

    qtrue
}

/*
===============
CalcMuzzlePoint

set wp_muzzle location relative to pivoting eye
===============
*/
pub unsafe extern "C-unwind" fn CalcMuzzlePoint(
    ent: *mut gentity_t,
    forward_: *mut vec_t,
    _right: *mut vec_t,
    _up: *mut vec_t,
    muzzlePoint: *mut vec_t,
) {
    VectorCopy((*ent).s.pos.trBase.as_ptr(), muzzlePoint);
    *muzzlePoint.add(2) += (*(*ent).client).ps.viewheight as f32;
    VectorMA(muzzlePoint, 14.0, forward_, muzzlePoint);
    // snap to integer coordinates for more efficient network bandwidth usage
    SnapVector(muzzlePoint);
}

/*
===============
CalcMuzzlePointOrigin

set wp_muzzle location relative to pivoting eye
===============
*/
pub unsafe extern "C-unwind" fn CalcMuzzlePointOrigin(
    ent: *mut gentity_t,
    _origin: *mut vec_t,
    forward_: *mut vec_t,
    _right: *mut vec_t,
    _up: *mut vec_t,
    muzzlePoint: *mut vec_t,
) {
    VectorCopy((*ent).s.pos.trBase.as_ptr(), muzzlePoint);
    *muzzlePoint.add(2) += (*(*ent).client).ps.viewheight as f32;
    VectorMA(muzzlePoint, 14.0, forward_, muzzlePoint);
    // snap to integer coordinates for more efficient network bandwidth usage
    SnapVector(muzzlePoint);
}

/*
===============
FireWeapon
===============
*/
pub unsafe fn FireWeapon(ent: *mut gentity_t, g: &mut Game) {
    let client = (*ent).client;
    if (*client).ps.powerups[PW_QUAD as usize] != 0 {
        g.s_quadFactor = g_quadfactor.value;
    } else {
        g.s_quadFactor = 1.0;
    }
    #[cfg(missionpack)]
    {
        let pp = (*client).persistantPowerup.ptr();
        if !pp.is_null() && !(*pp).item.is_null() && (*(*pp).item).giTag == PW_DOUBLER {
            g.s_quadFactor *= 2.0;
        }
    }

    // track shots taken for accuracy tracking.  Grapple is not a weapon and gauntet is just not tracked
    if (*ent).s.weapon != WP_GRAPPLING_HOOK && (*ent).s.weapon != WP_GAUNTLET {
        #[cfg(missionpack)]
        {
            if (*ent).s.weapon == WP_NAILGUN {
                (*client).accuracy_shots = (*client).accuracy_shots.wrapping_add(NUM_NAILSHOTS);
            } else {
                (*client).accuracy_shots = (*client).accuracy_shots.wrapping_add(1);
            }
        }
        #[cfg(not(missionpack))]
        {
            (*client).accuracy_shots = (*client).accuracy_shots.wrapping_add(1);
        }
    }

    // set aiming directions
    AngleVectors(
        (*client).ps.viewangles.as_ptr(),
        g.wp_forward.as_mut_ptr(),
        g.wp_right.as_mut_ptr(),
        g.wp_up.as_mut_ptr(),
    );

    CalcMuzzlePointOrigin(
        ent,
        (*client).oldOrigin.as_mut_ptr(),
        g.wp_forward.as_mut_ptr(),
        g.wp_right.as_mut_ptr(),
        g.wp_up.as_mut_ptr(),
        g.wp_muzzle.as_mut_ptr(),
    );

    // fire the specific weapon
    match (*ent).s.weapon {
        WP_GAUNTLET => {
            Weapon_Gauntlet(ent);
        }
        WP_LIGHTNING => {
            Weapon_LightningFire(ent, g);
        }
        WP_SHOTGUN => {
            weapon_supershotgun_fire(ent, g);
        }
        WP_MACHINEGUN => {
            if g_gametype.integer != GT_TEAM {
                Bullet_Fire(ent, MACHINEGUN_SPREAD as f32, MACHINEGUN_DAMAGE, g);
            } else {
                Bullet_Fire(ent, MACHINEGUN_SPREAD as f32, MACHINEGUN_TEAM_DAMAGE, g);
            }
        }
        WP_GRENADE_LAUNCHER => {
            weapon_grenadelauncher_fire(ent, g);
        }
        WP_ROCKET_LAUNCHER => {
            Weapon_RocketLauncher_Fire(ent, g);
        }
        WP_PLASMAGUN => {
            Weapon_Plasmagun_Fire(ent, g);
        }
        WP_RAILGUN => {
            weapon_railgun_fire(ent, g);
        }
        WP_BFG => {
            BFG_Fire(ent, g);
        }
        WP_GRAPPLING_HOOK => {
            Weapon_GrapplingHook_Fire(ent, g);
        }
        #[cfg(missionpack)]
        WP_NAILGUN => {
            Weapon_Nailgun_Fire(ent, g);
        }
        #[cfg(missionpack)]
        WP_PROX_LAUNCHER => {
            weapon_proxlauncher_fire(ent, g);
        }
        #[cfg(missionpack)]
        WP_CHAINGUN => {
            Bullet_Fire(ent, CHAINGUN_SPREAD as f32, MACHINEGUN_DAMAGE, g);
        }
        _ => {
            // FIXME		G_Error( "Bad ent->s.weapon" );
        }
    }
}

/*
===============
KamikazeRadiusDamage
===============
*/
#[cfg(missionpack)]
unsafe fn KamikazeRadiusDamage(
    origin: *mut vec_t,
    attacker: *mut gentity_t,
    damage: f32,
    mut radius: f32,
    g: &mut Game,
) {
    let mut dist: f32;
    let mut ent: *mut gentity_t;
    let mut entityList: [c_int; MAX_GENTITIES as usize] = [0; MAX_GENTITIES as usize];
    let numListedEntities: c_int;
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut v: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];

    if radius < 1.0 {
        radius = 1.0;
    }

    for i in 0..3 {
        mins[i] = *origin.add(i) - radius;
        maxs[i] = *origin.add(i) + radius;
    }

    numListedEntities = trap_EntitiesInBox(&mins, &maxs, &mut entityList);

    for e in 0..numListedEntities {
        ent = addr_of_mut!(g_entities[entityList[e as usize] as usize]);

        if (*ent).takedamage == 0 {
            continue;
        }

        // dont hit things we have already hit
        if (*ent).kamikazeTime > g.level.time {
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

        //		if( CanDamage (ent, origin) ) {
        VectorSubtract((*ent).r.currentOrigin.as_ptr(), origin, dir.as_mut_ptr());
        // push the center of mass higher than the origin so players
        // get knocked into the air more
        dir[2] += 24.0;
        G_Damage(
            ent,
            null_mut(),
            attacker,
            dir.as_mut_ptr(),
            origin,
            c_ftoi(damage),
            DAMAGE_RADIUS | DAMAGE_NO_TEAM_PROTECTION,
            MOD_KAMIKAZE,
            g,
        );
        (*ent).kamikazeTime = g.level.time.wrapping_add(3000);
        //		}
    }
}

/*
===============
KamikazeShockWave
===============
*/
#[cfg(missionpack)]
unsafe fn KamikazeShockWave(
    origin: *mut vec_t,
    attacker: *mut gentity_t,
    damage: f32,
    push: f32,
    mut radius: f32,
    g: &mut Game,
) {
    let mut dist: f32;
    let mut ent: *mut gentity_t;
    let mut entityList: [c_int; MAX_GENTITIES as usize] = [0; MAX_GENTITIES as usize];
    let numListedEntities: c_int;
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut v: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];

    if radius < 1.0 {
        radius = 1.0;
    }

    for i in 0..3 {
        mins[i] = *origin.add(i) - radius;
        maxs[i] = *origin.add(i) + radius;
    }

    numListedEntities = trap_EntitiesInBox(&mins, &maxs, &mut entityList);

    for e in 0..numListedEntities {
        ent = addr_of_mut!(g_entities[entityList[e as usize] as usize]);

        // dont hit things we have already hit
        if (*ent).kamikazeShockTime > g.level.time {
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

        //		if( CanDamage (ent, origin) ) {
        VectorSubtract((*ent).r.currentOrigin.as_ptr(), origin, dir.as_mut_ptr());
        dir[2] += 24.0;
        G_Damage(
            ent,
            null_mut(),
            attacker,
            dir.as_mut_ptr(),
            origin,
            c_ftoi(damage),
            DAMAGE_RADIUS | DAMAGE_NO_TEAM_PROTECTION,
            MOD_KAMIKAZE,
            g,
        );
        //
        dir[2] = 0.0;
        VectorNormalize(dir.as_mut_ptr());
        if !(*ent).client.is_null() {
            (*(*ent).client).ps.velocity[0] = dir[0] * push;
            (*(*ent).client).ps.velocity[1] = dir[1] * push;
            (*(*ent).client).ps.velocity[2] = 100.0;
        }
        (*ent).kamikazeShockTime = g.level.time.wrapping_add(3000);
        //		}
    }
}

/*
===============
KamikazeDamage
===============
*/
#[cfg(missionpack)]
unsafe fn KamikazeDamage(self_: *mut gentity_t, g: &mut Game) {
    let mut t: f32;
    let mut ent: *mut gentity_t;
    let mut newangles: vec3_t = [0.0; 3];

    (*self_).count = (*self_).count.wrapping_add(100);

    if (*self_).count >= KAMI_SHOCKWAVE_STARTTIME {
        // shockwave push back
        t = (*self_).count.wrapping_sub(KAMI_SHOCKWAVE_STARTTIME) as f32;
        KamikazeShockWave(
            (*self_).s.pos.trBase.as_mut_ptr(),
            (*self_).activator.ptr(),
            25.0,
            400.0,
            (c_ftoi(t).wrapping_mul(KAMI_SHOCKWAVE_MAXRADIUS) / (KAMI_SHOCKWAVE_ENDTIME - KAMI_SHOCKWAVE_STARTTIME))
                as f32,
            g,
        );
    }
    //
    if (*self_).count >= KAMI_EXPLODE_STARTTIME {
        // do our damage
        t = (*self_).count.wrapping_sub(KAMI_EXPLODE_STARTTIME) as f32;
        KamikazeRadiusDamage(
            (*self_).s.pos.trBase.as_mut_ptr(),
            (*self_).activator.ptr(),
            400.0,
            (c_ftoi(t).wrapping_mul(KAMI_BOOMSPHERE_MAXRADIUS) / (KAMI_IMPLODE_STARTTIME - KAMI_EXPLODE_STARTTIME))
                as f32,
            g,
        );
    }

    // either cycle or kill self
    if (*self_).count >= KAMI_SHOCKWAVE_ENDTIME {
        G_FreeEntity(self_, g);
        return;
    }
    (*self_).nextthink = g.level.time.wrapping_add(100);

    // add earth quake effect
    newangles[0] = (crandom() * 2.0) as f32;
    newangles[1] = (crandom() * 2.0) as f32;
    newangles[2] = 0.0;
    for i in 0..MAX_CLIENTS {
        ent = addr_of_mut!(g_entities[i as usize]);
        if (*ent).inuse == 0 {
            continue;
        }
        if (*ent).client.is_null() {
            continue;
        }
        let c = (*ent).client;

        if (*c).ps.groundEntityNum != ENTITYNUM_NONE {
            (*c).ps.velocity[0] = ((*c).ps.velocity[0] as f64 + crandom() * 120.0) as f32;
            (*c).ps.velocity[1] = ((*c).ps.velocity[1] as f64 + crandom() * 120.0) as f32;
            (*c).ps.velocity[2] = 30.0 + random() * 25.0;
        }

        (*c).ps.delta_angles[0] = (*c).ps.delta_angles[0].wrapping_add(ANGLE2SHORT(newangles[0] - (*self_).movedir[0]));
        (*c).ps.delta_angles[1] = (*c).ps.delta_angles[1].wrapping_add(ANGLE2SHORT(newangles[1] - (*self_).movedir[1]));
        (*c).ps.delta_angles[2] = (*c).ps.delta_angles[2].wrapping_add(ANGLE2SHORT(newangles[2] - (*self_).movedir[2]));
    }
    VectorCopy(newangles.as_ptr(), (*self_).movedir.as_mut_ptr());
}

/*
===============
G_StartKamikaze
===============
*/
#[cfg(missionpack)]
pub unsafe fn G_StartKamikaze(ent: *mut gentity_t, g: &mut Game) {
    let explosion: *mut gentity_t;
    let te: *mut gentity_t;
    let mut snapped: vec3_t = [0.0; 3];

    // start wp_up the explosion logic
    explosion = G_Spawn(g);

    (*explosion).s.eType = ET_EVENTS + EV_KAMIKAZE;
    (*explosion).eventTime = g.level.time;

    if !(*ent).client.is_null() {
        VectorCopy((*ent).s.pos.trBase.as_ptr(), snapped.as_mut_ptr());
    } else {
        VectorCopy((*(*ent).activator.ptr()).s.pos.trBase.as_ptr(), snapped.as_mut_ptr());
    }
    SnapVector(snapped.as_mut_ptr()); // save network bandwidth
    G_SetOrigin(explosion, snapped.as_mut_ptr());

    (*explosion).classname = c!("kamikaze") as *mut c_char;
    (*explosion).s.pos.trType = TR_STATIONARY;

    (*explosion).kamikazeTime = g.level.time;

    (*explosion).think = Some(KamikazeDamage);
    (*explosion).nextthink = g.level.time.wrapping_add(100);
    (*explosion).count = 0;
    VectorClear((*explosion).movedir.as_mut_ptr());

    trap_LinkEntity(&mut *explosion);

    if !(*ent).client.is_null() {
        //
        (*explosion).activator = EntIdx::of(ent);
        //
        (*ent).s.eFlags &= !EF_KAMIKAZE;
        // nuke the guy that used it
        G_Damage(ent, ent, ent, null_mut(), null_mut(), 100000, DAMAGE_NO_PROTECTION, MOD_KAMIKAZE, g);
    } else {
        if strcmp((*(*ent).activator.ptr()).classname, c!("bodyque")) == 0 {
            (*explosion).activator =
                EntIdx::of(addr_of_mut!(g_entities[(*(*ent).activator.ptr()).r.ownerNum as usize]));
        } else {
            (*explosion).activator = (*ent).activator;
        }
    }

    // play global sound at all clients
    te = G_TempEntity(snapped.as_mut_ptr(), EV_GLOBAL_TEAM_SOUND, g);
    (*te).r.svFlags |= SVF_BROADCAST;
    (*te).s.eventParm = GTS_KAMIKAZE;
}
