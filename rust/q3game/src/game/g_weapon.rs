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
pub fn G_BounceProjectile(start: &vec3_t, impact: &vec3_t, dir: &vec3_t, endout: &mut vec3_t) {
    let mut v: vec3_t = [0.0; 3];
    let mut newv: vec3_t = [0.0; 3];

    VectorSubtract(impact, start, &mut v);
    let dot: f32 = DotProduct(&v, dir);
    VectorMA(&v, -2.0 * dot, dir, &mut newv);

    VectorNormalize(&mut newv);
    VectorMA(impact, 8192.0, &newv, endout);
}

/*
======================================================================

GAUNTLET

======================================================================
*/

pub fn Weapon_Gauntlet(_ent: EntNum) {}

/*
===============
CheckGauntletAttack
===============
*/
pub fn CheckGauntletAttack(ent: EntNum, g: &mut Game) -> qboolean {
    let mut end: vec3_t = [0.0; 3];
    let tent: EntNum;

    // set aiming directions
    AngleVectors(
        &g.clients[g.ents[ent].client.n()].ps.viewangles,
        Some(&mut g.wp_forward),
        Some(&mut g.wp_right),
        Some(&mut g.wp_up),
    );

    let mut muzzle = g.wp_muzzle;
    CalcMuzzlePoint(ent, &g.wp_forward, &g.wp_right, &g.wp_up, &mut muzzle, g);
    g.wp_muzzle = muzzle;

    VectorMA(&g.wp_muzzle, 32.0, &g.wp_forward, &mut end);

    let tr: trace_t = { let a0 = g.wp_muzzle; let a4 = g.ents[ent].s.number; trap_Trace(&a0, None, None, &end, a4, MASK_SHOT, g) };
    if tr.surfaceFlags & SURF_NOIMPACT != 0 {
        return qfalse;
    }

    let traceEnt: EntNum = tr.entityNum as usize;

    // send blood impact
    if g.ents[traceEnt].takedamage != 0 && g.ents[traceEnt].client.is_some() {
        tent = G_TempEntity(&tr.endpos, EV_MISSILE_HIT, g);
        g.ents[tent].s.otherEntityNum = g.ents[traceEnt].s.number;
        g.ents[tent].s.eventParm = DirToByte(&tr.plane.normal);
        g.ents[tent].s.weapon = g.ents[ent].s.weapon;
    }

    if g.ents[traceEnt].takedamage == 0 {
        return qfalse;
    }

    if g.clients[g.ents[ent].client.n()].ps.powerups[PW_QUAD as usize] != 0 {
        G_AddEvent(ent, EV_POWERUP_QUAD, 0, g);
        g.s_quadFactor = g.cv.g_quadfactor.value;
    } else {
        g.s_quadFactor = 1.0;
    }
    #[cfg(missionpack)]
    {
        let pp = g.clients[g.ents[ent].client.n()].persistantPowerup.get();
        if pp.is_some_and(|pp| g.ents[pp].item.get().is_some_and(|item| bg_itemlist[item].giTag == PW_DOUBLER)) {
            g.s_quadFactor *= 2.0;
        }
    }

    let damage: c_int = c_ftoi(50.0 * g.s_quadFactor);
    {
        let mut fwd = g.wp_forward;
        G_Damage(traceEnt, Some(ent), Some(ent), Some(&mut fwd), Some(&tr.endpos), damage, 0, MOD_GAUNTLET, g); g.wp_forward = fwd;
    }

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
pub fn SnapVectorTowards(v: &mut vec3_t, to: &vec3_t) {
    for i in 0..3 {
        if to[i] <= v[i] {
            v[i] = c_ftoi(v[i]) as f32;
        } else {
            v[i] = c_ftoi(v[i]).wrapping_add(1) as f32;
        }
    }
}

#[cfg(missionpack)]
const CHAINGUN_SPREAD: c_int = 600;
const MACHINEGUN_SPREAD: c_int = 200;
const MACHINEGUN_DAMAGE: c_int = 7;
const MACHINEGUN_TEAM_DAMAGE: c_int = 5; // wimpier MG in teamplay

pub fn Bullet_Fire(ent: EntNum, spread: f32, mut damage: c_int, g: &mut Game) {
    let mut tr: trace_t;
    let mut end: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut impactpoint: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut bouncedir: vec3_t = [0.0; 3];
    let mut r: f32;
    let mut traceEnt: EntNum;
    let mut passent: c_int;

    damage = c_ftoi(damage as f32 * g.s_quadFactor);

    r = random() * M_PI as f32 * 2.0;
    let u: f32 = sin(r) * crandom() * spread * 16.0;
    r = cos(r) * crandom() * spread * 16.0;
    VectorMA(&g.wp_muzzle, (8192 * 16) as f32, &g.wp_forward, &mut end);
    VectorMA(&{ end }, r, &g.wp_right, &mut end);
    VectorMA(&{ end }, u, &g.wp_up, &mut end);

    passent = g.ents[ent].s.number;
    for _i in 0..10 {
        tr = { let a0 = g.wp_muzzle; trap_Trace(&a0, None, None, &end, passent, MASK_SHOT, g) };
        if tr.surfaceFlags & SURF_NOIMPACT != 0 {
            return;
        }

        traceEnt = tr.entityNum as usize;

        // snap the endpos to integers, but nudged towards the line
        SnapVectorTowards(&mut tr.endpos, &g.wp_muzzle);

        // send bullet impact
        let tent: EntNum;
        if g.ents[traceEnt].takedamage != 0 && g.ents[traceEnt].client.is_some() {
            tent = G_TempEntity(&tr.endpos, EV_BULLET_HIT_FLESH, g);
            g.ents[tent].s.eventParm = g.ents[traceEnt].s.number;
            if LogAccuracyHit(traceEnt, ent, g) != 0 {
                g.clients[g.ents[ent].client.n()].accuracy_hits =
                    g.clients[g.ents[ent].client.n()].accuracy_hits.wrapping_add(1);
            }
        } else {
            tent = G_TempEntity(&tr.endpos, EV_BULLET_HIT_WALL, g);
            g.ents[tent].s.eventParm = DirToByte(&tr.plane.normal);
        }
        g.ents[tent].s.otherEntityNum = g.ents[ent].s.number;

        if g.ents[traceEnt].takedamage != 0 {
            #[cfg(missionpack)]
            {
                if g.ents[traceEnt].client.is_some()
                    && g.clients[g.ents[traceEnt].client.n()].invulnerabilityTime > g.level.time
                {
                    let mut fwd = g.wp_forward;
                    if G_InvulnerabilityEffect(
                        traceEnt,
                        &fwd,
                        &tr.endpos,
                        Some(&mut impactpoint),
                        Some(&mut bouncedir),
                        g,
                    ) != 0
                    {
                        G_BounceProjectile(&g.wp_muzzle, &impactpoint, &bouncedir, &mut end);
                        g.wp_muzzle = impactpoint;
                        // the player can hit him/herself with the bounced rail
                        passent = ENTITYNUM_NONE;
                    } else {
                        g.wp_muzzle = tr.endpos;
                        passent = g.ents[traceEnt].s.number;
                    }
                    continue;
                } else {
                    {
                        let mut fwd = g.wp_forward;
                        G_Damage(
                            traceEnt,
                            Some(ent),
                            Some(ent),
                            Some(&mut fwd),
                            Some(&tr.endpos),
                            damage,
                            0,
                            MOD_MACHINEGUN,
                            g,
                        ); g.wp_forward = fwd;
                    }
                }
            }
            #[cfg(not(missionpack))]
            {
                {
                    let mut fwd = g.wp_forward;
                    G_Damage(
                        traceEnt,
                        Some(ent),
                        Some(ent),
                        Some(&mut fwd),
                        Some(&tr.endpos),
                        damage,
                        0,
                        MOD_MACHINEGUN,
                        g,
                    ); g.wp_forward = fwd;
                }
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

pub fn BFG_Fire(ent: EntNum, g: &mut Game) {

    let m: EntNum = fire_bfg(ent, &{ g.wp_muzzle }, &{ g.wp_forward }, g);
    g.ents[m].damage = c_ftoi(g.ents[m].damage as f32 * g.s_quadFactor);
    g.ents[m].splashDamage = c_ftoi(g.ents[m].splashDamage as f32 * g.s_quadFactor);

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

pub fn ShotgunPellet(start: &vec3_t, end: &vec3_t, ent: EntNum, g: &mut Game) -> qboolean {
    let mut tr: trace_t;
    let mut damage: c_int;
    let mut passent: c_int;
    let mut traceEnt: EntNum;
    #[cfg(missionpack)]
    let mut impactpoint: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut bouncedir: vec3_t = [0.0; 3];
    let mut tr_start: vec3_t;
    let mut tr_end: vec3_t;

    passent = g.ents[ent].s.number;
    tr_start = *start;
    tr_end = *end;
    for _i in 0..10 {
        tr = trap_Trace(&tr_start, None, None, &tr_end, passent, MASK_SHOT, g);
        traceEnt = tr.entityNum as usize;

        // send bullet impact
        if tr.surfaceFlags & SURF_NOIMPACT != 0 {
            return qfalse;
        }

        if g.ents[traceEnt].takedamage != 0 {
            damage = c_ftoi(DEFAULT_SHOTGUN_DAMAGE as f32 * g.s_quadFactor);
            #[cfg(missionpack)]
            {
                if g.ents[traceEnt].client.is_some()
                    && g.clients[g.ents[traceEnt].client.n()].invulnerabilityTime > g.level.time
                {
                    let mut fwd = g.wp_forward;
                    if G_InvulnerabilityEffect(
                        traceEnt,
                        &fwd,
                        &tr.endpos,
                        Some(&mut impactpoint),
                        Some(&mut bouncedir),
                        g,
                    ) != 0
                    {
                        G_BounceProjectile(&tr_start, &impactpoint, &bouncedir, &mut tr_end);
                        tr_start = impactpoint;
                        // the player can hit him/herself with the bounced rail
                        passent = ENTITYNUM_NONE;
                    } else {
                        tr_start = tr.endpos;
                        passent = g.ents[traceEnt].s.number;
                    }
                    continue;
                } else {
                    {
                        let mut fwd = g.wp_forward;
                        G_Damage(
                            traceEnt,
                            Some(ent),
                            Some(ent),
                            Some(&mut fwd),
                            Some(&tr.endpos),
                            damage,
                            0,
                            MOD_SHOTGUN,
                            g,
                        ); g.wp_forward = fwd;
                    }
                    if LogAccuracyHit(traceEnt, ent, g) != 0 {
                        return qtrue;
                    }
                }
            }
            #[cfg(not(missionpack))]
            {
                {
                    let mut fwd = g.wp_forward;
                    G_Damage(traceEnt, Some(ent), Some(ent), Some(&mut fwd), Some(&tr.endpos), damage, 0, MOD_SHOTGUN, g); g.wp_forward = fwd;
                }
                if LogAccuracyHit(traceEnt, ent, g) != 0 {
                    return qtrue;
                }
            }
        }
        return qfalse;
    }
    qfalse
}

// this should match CG_ShotgunPattern
pub fn ShotgunPattern(origin: &vec3_t, origin2: &vec3_t, mut seed: c_int, ent: EntNum, g: &mut Game) {
    let mut r: f32;
    let mut u: f32;
    let mut end: vec3_t = [0.0; 3];
    let mut forward_: vec3_t = [0.0; 3];
    let mut right_: vec3_t = [0.0; 3];
    let mut up_: vec3_t = [0.0; 3];
    let mut hitClient: qboolean = qfalse;

    // derive the wp_right and wp_up vectors from the wp_forward vector, because
    // the client won't have any other information
    VectorNormalize2(origin2, &mut forward_);
    PerpendicularVector(&mut right_, &forward_);
    CrossProduct(&forward_, &right_, &mut up_);

    let oldScore: c_int = g.clients[g.ents[ent].client.n()].ps.persistant[PERS_SCORE as usize];
    let _ = oldScore; // unused in the C too

    // generate the "random" spread pattern
    for _i in 0..DEFAULT_SHOTGUN_COUNT {
        r = Q_crandom(&mut seed) * DEFAULT_SHOTGUN_SPREAD as f32 * 16.0;
        u = Q_crandom(&mut seed) * DEFAULT_SHOTGUN_SPREAD as f32 * 16.0;
        VectorMA(origin, (8192 * 16) as f32, &forward_, &mut end);
        VectorMA(&{ end }, r, &right_, &mut end);
        VectorMA(&{ end }, u, &up_, &mut end);
        if ShotgunPellet(origin, &end, ent, g) != 0 && hitClient == 0 {
            hitClient = qtrue;
            g.clients[g.ents[ent].client.n()].accuracy_hits =
                g.clients[g.ents[ent].client.n()].accuracy_hits.wrapping_add(1);
        }
    }
}

pub fn weapon_supershotgun_fire(ent: EntNum, g: &mut Game) {

    // send shotgun blast
    let tent: EntNum = G_TempEntity(&{ g.wp_muzzle }, EV_SHOTGUN, g);
    let mut fwd = g.wp_forward;
    VectorScale(&fwd, 4096.0, &mut g.ents[tent].s.origin2);
    SnapVector(&mut g.ents[tent].s.origin2);
    g.ents[tent].s.eventParm = rand() & 255; // seed for spread pattern
    g.ents[tent].s.otherEntityNum = g.ents[ent].s.number;

    let (origin, origin2) = (g.ents[tent].s.pos.trBase, g.ents[tent].s.origin2);
    let seed = g.ents[tent].s.eventParm;
    ShotgunPattern(&origin, &origin2, seed, ent, g);
}

/*
======================================================================

GRENADE LAUNCHER

======================================================================
*/

pub fn weapon_grenadelauncher_fire(ent: EntNum, g: &mut Game) {

    // extra vertical velocity
    g.wp_forward[2] += 0.2f32;
    VectorNormalize(&mut g.wp_forward);

    let m: EntNum = fire_grenade(ent, &{ g.wp_muzzle }, &{ g.wp_forward }, g);
    g.ents[m].damage = c_ftoi(g.ents[m].damage as f32 * g.s_quadFactor);
    g.ents[m].splashDamage = c_ftoi(g.ents[m].splashDamage as f32 * g.s_quadFactor);

    //	VectorAdd( m->s.pos.trDelta, ent->client->ps.velocity, m->s.pos.trDelta );	// "real" physics
}

/*
======================================================================

ROCKET

======================================================================
*/

pub fn Weapon_RocketLauncher_Fire(ent: EntNum, g: &mut Game) {

    let m: EntNum = fire_rocket(ent, &{ g.wp_muzzle }, &{ g.wp_forward }, g);
    g.ents[m].damage = c_ftoi(g.ents[m].damage as f32 * g.s_quadFactor);
    g.ents[m].splashDamage = c_ftoi(g.ents[m].splashDamage as f32 * g.s_quadFactor);

    //	VectorAdd( m->s.pos.trDelta, ent->client->ps.velocity, m->s.pos.trDelta );	// "real" physics
}

/*
======================================================================

PLASMA GUN

======================================================================
*/

pub fn Weapon_Plasmagun_Fire(ent: EntNum, g: &mut Game) {

    let m: EntNum = fire_plasma(ent, &{ g.wp_muzzle }, &{ g.wp_forward }, g);
    g.ents[m].damage = c_ftoi(g.ents[m].damage as f32 * g.s_quadFactor);
    g.ents[m].splashDamage = c_ftoi(g.ents[m].splashDamage as f32 * g.s_quadFactor);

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
pub fn weapon_railgun_fire(ent: EntNum, g: &mut Game) {
    let mut end: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut impactpoint: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut bouncedir: vec3_t = [0.0; 3];
    let mut trace: trace_t;
    let mut tent: EntNum;
    let mut traceEnt: EntNum;
    let mut hits: c_int;
    let mut unlinked: usize;
    let mut passent: c_int;
    let mut unlinkedEntities: [EntNum; MAX_RAIL_HITS] = [0; MAX_RAIL_HITS];
    let client = g.ents[ent].client.n();

    let damage: c_int = c_ftoi(100.0 * g.s_quadFactor);

    VectorMA(&g.wp_muzzle, 8192.0, &g.wp_forward, &mut end);

    // trace only against the solids, so the railgun will go through people
    unlinked = 0;
    hits = 0;
    passent = g.ents[ent].s.number;
    loop {
        trace = { let a0 = g.wp_muzzle; trap_Trace(&a0, None, None, &end, passent, MASK_SHOT, g) };
        if trace.entityNum >= ENTITYNUM_MAX_NORMAL {
            break;
        }
        traceEnt = trace.entityNum as usize;
        if g.ents[traceEnt].takedamage != 0 {
            #[cfg(missionpack)]
            {
                if g.ents[traceEnt].client.is_some()
                    && g.clients[g.ents[traceEnt].client.n()].invulnerabilityTime > g.level.time
                {
                    let mut fwd = g.wp_forward;
                    if G_InvulnerabilityEffect(
                        traceEnt,
                        &fwd,
                        &trace.endpos,
                        Some(&mut impactpoint),
                        Some(&mut bouncedir),
                        g,
                    ) != 0
                    {
                        G_BounceProjectile(&g.wp_muzzle, &impactpoint, &bouncedir, &mut end);
                        // snap the endpos to integers to save net bandwidth, but nudged towards the line
                        SnapVectorTowards(&mut trace.endpos, &g.wp_muzzle);
                        // send railgun beam effect
                        tent = G_TempEntity(&trace.endpos, EV_RAILTRAIL, g);
                        // set player number for custom colors on the railtrail
                        g.ents[tent].s.clientNum = g.ents[ent].s.clientNum;
                        g.ents[tent].s.origin2 = g.wp_muzzle;
                        // move origin a bit to come closer to the drawn gun wp_muzzle
                        VectorMA(&{ g.ents[tent].s.origin2 }, 4.0, &g.wp_right, &mut g.ents[tent].s.origin2);
                        VectorMA(&{ g.ents[tent].s.origin2 }, -1.0, &g.wp_up, &mut g.ents[tent].s.origin2);
                        g.ents[tent].s.eventParm = 255; // don't make the explosion at the end
                                                        //
                        g.wp_muzzle = impactpoint;
                        // the player can hit him/herself with the bounced rail
                        passent = ENTITYNUM_NONE;
                    }
                } else {
                    if LogAccuracyHit(traceEnt, ent, g) != 0 {
                        hits += 1;
                    }
                    {
                        let mut fwd = g.wp_forward;
                        G_Damage(
                            traceEnt,
                            Some(ent),
                            Some(ent),
                            Some(&mut fwd),
                            Some(&trace.endpos),
                            damage,
                            0,
                            MOD_RAILGUN,
                            g,
                        ); g.wp_forward = fwd;
                    }
                }
            }
            #[cfg(not(missionpack))]
            {
                if LogAccuracyHit(traceEnt, ent, g) != 0 {
                    hits += 1;
                }
                {
                    let mut fwd = g.wp_forward;
                    G_Damage(
                        traceEnt,
                        Some(ent),
                        Some(ent),
                        Some(&mut fwd),
                        Some(&trace.endpos),
                        damage,
                        0,
                        MOD_RAILGUN,
                        g,
                    ); g.wp_forward = fwd;
                }
            }
        }
        if trace.contents & CONTENTS_SOLID != 0 {
            break; // we hit something solid enough to stop the beam
        }
        // unlink this entity, so the next trace will go past it
        trap_UnlinkEntity(&mut g.ents[traceEnt]);
        unlinkedEntities[unlinked] = traceEnt;
        unlinked += 1;
        if !(unlinked < MAX_RAIL_HITS) {
            break;
        }
    }

    // link back in any entities we unlinked
    for i in 0..unlinked {
        trap_LinkEntity(&mut g.ents[unlinkedEntities[i]]);
    }

    // the final trace endpos will be the terminal point of the rail trail

    // snap the endpos to integers to save net bandwidth, but nudged towards the line
    SnapVectorTowards(&mut trace.endpos, &g.wp_muzzle);

    // send railgun beam effect
    tent = G_TempEntity(&trace.endpos, EV_RAILTRAIL, g);

    // set player number for custom colors on the railtrail
    g.ents[tent].s.clientNum = g.ents[ent].s.clientNum;

    g.ents[tent].s.origin2 = g.wp_muzzle;
    // move origin a bit to come closer to the drawn gun wp_muzzle
    VectorMA(&{ g.ents[tent].s.origin2 }, 4.0, &g.wp_right, &mut g.ents[tent].s.origin2);
    VectorMA(&{ g.ents[tent].s.origin2 }, -1.0, &g.wp_up, &mut g.ents[tent].s.origin2);

    // no explosion at end if SURF_NOIMPACT, but still make the trail
    if trace.surfaceFlags & SURF_NOIMPACT != 0 {
        g.ents[tent].s.eventParm = 255; // don't make the explosion at the end
    } else {
        g.ents[tent].s.eventParm = DirToByte(&trace.plane.normal);
    }
    g.ents[tent].s.clientNum = g.ents[ent].s.clientNum;

    // give the shooter a reward sound if they have made two railgun hits in a row
    if hits == 0 {
        // complete miss
        g.clients[client].accurateCount = 0;
    } else {
        // check for "impressive" reward sound
        g.clients[client].accurateCount = g.clients[client].accurateCount.wrapping_add(hits);
        if g.clients[client].accurateCount >= 2 {
            g.clients[client].accurateCount -= 2;
            g.clients[client].ps.persistant[PERS_IMPRESSIVE_COUNT as usize] =
                g.clients[client].ps.persistant[PERS_IMPRESSIVE_COUNT as usize].wrapping_add(1);
            // add the sprite over the player's head
            g.clients[client].ps.eFlags &= !(EF_AWARD_IMPRESSIVE
                | EF_AWARD_EXCELLENT
                | EF_AWARD_GAUNTLET
                | EF_AWARD_ASSIST
                | EF_AWARD_DEFEND
                | EF_AWARD_CAP);
            g.clients[client].ps.eFlags |= EF_AWARD_IMPRESSIVE;
            g.clients[client].rewardTime = g.level.time.wrapping_add(REWARD_SPRITE_TIME);
        }
        g.clients[client].accuracy_hits = g.clients[client].accuracy_hits.wrapping_add(1);
    }
}

/*
======================================================================

GRAPPLING HOOK

======================================================================
*/

pub fn Weapon_GrapplingHook_Fire(ent: EntNum, g: &mut Game) {
    if g.clients[g.ents[ent].client.n()].fireHeld == 0 && g.clients[g.ents[ent].client.n()].hook.is_none() {
        fire_grapple(ent, &{ g.wp_muzzle }, &{ g.wp_forward }, g);
    }

    g.clients[g.ents[ent].client.n()].fireHeld = qtrue;
}

pub fn Weapon_HookFree(ent: EntNum, g: &mut Game) {
    g.clients[g.ents[g.ents[ent].parent.n()].client.n()].hook = EntIdx::NONE;
    g.clients[g.ents[g.ents[ent].parent.n()].client.n()].ps.pm_flags &= !PMF_GRAPPLE_PULL;
    G_FreeEntity(ent, g);
}

#[cfg_attr(missionpack, allow(unused_variables))]
pub fn Weapon_HookThink(ent: EntNum, g: &mut Game) {
    if g.ents[ent].enemy.is_some() {
        let mut v: vec3_t = [0.0; 3];
        let enemy = g.ents[ent].enemy.n();

        let oldorigin: vec3_t = g.ents[ent].r.currentOrigin;
        for k in 0..3 {
            v[k] = g.ents[enemy].r.currentOrigin[k] + (g.ents[enemy].r.mins[k] + g.ents[enemy].r.maxs[k]) * 0.5;
        }
        SnapVectorTowards(&mut v, &oldorigin); // save net bandwidth

        G_SetOrigin(ent, &v, g);
    }

    g.clients[g.ents[g.ents[ent].parent.n()].client.n()].ps.grapplePoint = g.ents[ent].r.currentOrigin;
}

/*
======================================================================

LIGHTNING GUN

======================================================================
*/

#[cfg_attr(not(missionpack), allow(unused_variables))]
pub fn Weapon_LightningFire(ent: EntNum, g: &mut Game) {
    let mut tr: trace_t;
    let mut end: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut impactpoint: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut bouncedir: vec3_t = [0.0; 3];
    let mut traceEnt: EntNum;
    let mut tent: EntNum;
    let mut passent: c_int;

    let damage: c_int = c_ftoi(8.0 * g.s_quadFactor);

    passent = g.ents[ent].s.number;
    for i in 0..10 {
        VectorMA(&g.wp_muzzle, LIGHTNING_RANGE as f32, &g.wp_forward, &mut end);

        tr = { let a0 = g.wp_muzzle; trap_Trace(&a0, None, None, &end, passent, MASK_SHOT, g) };

        #[cfg(missionpack)]
        {
            // if not the first trace (the lightning bounced of an invulnerability sphere)
            if i != 0 {
                // add bounced off lightning bolt temp entity
                // the first lightning bolt is a cgame only visual
                //
                tent = G_TempEntity(&{ g.wp_muzzle }, EV_LIGHTNINGBOLT, g);
                end = tr.endpos;
                SnapVector(&mut end);
                g.ents[tent].s.origin2 = end;
            }
        }
        if tr.entityNum == ENTITYNUM_NONE {
            return;
        }

        traceEnt = tr.entityNum as usize;

        if g.ents[traceEnt].takedamage != 0 {
            #[cfg(missionpack)]
            {
                if g.ents[traceEnt].client.is_some()
                    && g.clients[g.ents[traceEnt].client.n()].invulnerabilityTime > g.level.time
                {
                    let mut fwd = g.wp_forward;
                    if G_InvulnerabilityEffect(
                        traceEnt,
                        &fwd,
                        &tr.endpos,
                        Some(&mut impactpoint),
                        Some(&mut bouncedir),
                        g,
                    ) != 0
                    {
                        G_BounceProjectile(&g.wp_muzzle, &impactpoint, &bouncedir, &mut end);
                        g.wp_muzzle = impactpoint;
                        VectorSubtract(&end, &impactpoint, &mut g.wp_forward);
                        VectorNormalize(&mut g.wp_forward);
                        // the player can hit him/herself with the bounced lightning
                        passent = ENTITYNUM_NONE;
                    } else {
                        g.wp_muzzle = tr.endpos;
                        passent = g.ents[traceEnt].s.number;
                    }
                    continue;
                } else {
                    {
                        let mut fwd = g.wp_forward;
                        G_Damage(
                            traceEnt,
                            Some(ent),
                            Some(ent),
                            Some(&mut fwd),
                            Some(&tr.endpos),
                            damage,
                            0,
                            MOD_LIGHTNING,
                            g,
                        ); g.wp_forward = fwd;
                    }
                }
            }
            #[cfg(not(missionpack))]
            {
                {
                    let mut fwd = g.wp_forward;
                    G_Damage(traceEnt, Some(ent), Some(ent), Some(&mut fwd), Some(&tr.endpos), damage, 0, MOD_LIGHTNING, g); g.wp_forward = fwd;
                }
            }
        }

        if g.ents[traceEnt].takedamage != 0 && g.ents[traceEnt].client.is_some() {
            tent = G_TempEntity(&tr.endpos, EV_MISSILE_HIT, g);
            g.ents[tent].s.otherEntityNum = g.ents[traceEnt].s.number;
            g.ents[tent].s.eventParm = DirToByte(&tr.plane.normal);
            g.ents[tent].s.weapon = g.ents[ent].s.weapon;
            if LogAccuracyHit(traceEnt, ent, g) != 0 {
                g.clients[g.ents[ent].client.n()].accuracy_hits =
                    g.clients[g.ents[ent].client.n()].accuracy_hits.wrapping_add(1);
            }
        } else if tr.surfaceFlags & SURF_NOIMPACT == 0 {
            tent = G_TempEntity(&tr.endpos, EV_MISSILE_MISS, g);
            g.ents[tent].s.eventParm = DirToByte(&tr.plane.normal);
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
pub fn Weapon_Nailgun_Fire(ent: EntNum, g: &mut Game) {
    let mut m: EntNum;

    for _count in 0..NUM_NAILSHOTS {
        m = fire_nail(ent, &{ g.wp_muzzle }, &{ g.wp_forward }, &{ g.wp_right }, &{ g.wp_up }, g);
        g.ents[m].damage = c_ftoi(g.ents[m].damage as f32 * g.s_quadFactor);
        g.ents[m].splashDamage = c_ftoi(g.ents[m].splashDamage as f32 * g.s_quadFactor);
    }

    //	VectorAdd( m->s.pos.trDelta, ent->client->ps.velocity, m->s.pos.trDelta );	// "real" physics
}

/*
======================================================================

PROXIMITY MINE LAUNCHER

======================================================================
*/

#[cfg(missionpack)]
pub fn weapon_proxlauncher_fire(ent: EntNum, g: &mut Game) {

    // extra vertical velocity
    g.wp_forward[2] += 0.2f32;
    VectorNormalize(&mut g.wp_forward);

    let m: EntNum = fire_prox(ent, &{ g.wp_muzzle }, &{ g.wp_forward }, g);
    g.ents[m].damage = c_ftoi(g.ents[m].damage as f32 * g.s_quadFactor);
    g.ents[m].splashDamage = c_ftoi(g.ents[m].splashDamage as f32 * g.s_quadFactor);

    //	VectorAdd( m->s.pos.trDelta, ent->client->ps.velocity, m->s.pos.trDelta );	// "real" physics
}

//======================================================================

/*
===============
LogAccuracyHit
===============
*/
pub fn LogAccuracyHit(target: EntNum, attacker: EntNum, g: &mut Game) -> qboolean {
    if g.ents[target].takedamage == 0 {
        return qfalse;
    }

    if target == attacker {
        return qfalse;
    }

    if g.ents[target].client.is_none() {
        return qfalse;
    }

    if g.ents[attacker].client.is_none() {
        return qfalse;
    }

    if g.clients[g.ents[target].client.n()].ps.stats[STAT_HEALTH as usize] <= 0 {
        return qfalse;
    }

    if OnSameTeam(target, attacker, g) != 0 {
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
pub fn CalcMuzzlePoint(
    ent: EntNum,
    forward_: &vec3_t,
    _right: &vec3_t,
    _up: &vec3_t,
    muzzlePoint: &mut vec3_t,
    g: &Game,
) {
    *muzzlePoint = g.ents[ent].s.pos.trBase;
    muzzlePoint[2] += g.clients[g.ents[ent].client.n()].ps.viewheight as f32;
    let m = *muzzlePoint;
    VectorMA(&m, 14.0, forward_, muzzlePoint);
    // snap to integer coordinates for more efficient network bandwidth usage
    SnapVector(muzzlePoint);
}

/*
===============
CalcMuzzlePointOrigin

set wp_muzzle location relative to pivoting eye
===============
*/
pub fn CalcMuzzlePointOrigin(
    ent: EntNum,
    _origin: &vec3_t,
    forward_: &vec3_t,
    _right: &vec3_t,
    _up: &vec3_t,
    muzzlePoint: &mut vec3_t,
    g: &Game,
) {
    *muzzlePoint = g.ents[ent].s.pos.trBase;
    muzzlePoint[2] += g.clients[g.ents[ent].client.n()].ps.viewheight as f32;
    let m = *muzzlePoint;
    VectorMA(&m, 14.0, forward_, muzzlePoint);
    // snap to integer coordinates for more efficient network bandwidth usage
    SnapVector(muzzlePoint);
}

/*
===============
FireWeapon
===============
*/
pub fn FireWeapon(ent: EntNum, g: &mut Game) {
    let client = g.ents[ent].client.n();
    if g.clients[client].ps.powerups[PW_QUAD as usize] != 0 {
        g.s_quadFactor = g.cv.g_quadfactor.value;
    } else {
        g.s_quadFactor = 1.0;
    }
    #[cfg(missionpack)]
    {
        let pp = g.clients[client].persistantPowerup.get();
        if pp.is_some_and(|pp| g.ents[pp].item.get().is_some_and(|item| bg_itemlist[item].giTag == PW_DOUBLER)) {
            g.s_quadFactor *= 2.0;
        }
    }

    // track shots taken for accuracy tracking.  Grapple is not a weapon and gauntet is just not tracked
    if g.ents[ent].s.weapon != WP_GRAPPLING_HOOK && g.ents[ent].s.weapon != WP_GAUNTLET {
        #[cfg(missionpack)]
        {
            if g.ents[ent].s.weapon == WP_NAILGUN {
                g.clients[client].accuracy_shots = g.clients[client].accuracy_shots.wrapping_add(NUM_NAILSHOTS);
            } else {
                g.clients[client].accuracy_shots = g.clients[client].accuracy_shots.wrapping_add(1);
            }
        }
        #[cfg(not(missionpack))]
        {
            g.clients[client].accuracy_shots = g.clients[client].accuracy_shots.wrapping_add(1);
        }
    }

    // set aiming directions
    AngleVectors(&g.clients[client].ps.viewangles, Some(&mut g.wp_forward), Some(&mut g.wp_right), Some(&mut g.wp_up));

    let mut muzzle = g.wp_muzzle;
    CalcMuzzlePointOrigin(ent, &g.clients[client].oldOrigin, &g.wp_forward, &g.wp_right, &g.wp_up, &mut muzzle, g);
    g.wp_muzzle = muzzle;

    // fire the specific weapon
    match g.ents[ent].s.weapon {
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
            if g.cv.g_gametype.integer != GT_TEAM {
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
fn KamikazeRadiusDamage(origin: &vec3_t, attacker: EntNum, damage: f32, mut radius: f32, g: &mut Game) {
    let mut dist: f32;
    let mut ent: EntNum;
    let mut entityList: [c_int; MAX_GENTITIES as usize] = [0; MAX_GENTITIES as usize];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut v: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];

    if radius < 1.0 {
        radius = 1.0;
    }

    for i in 0..3 {
        mins[i] = origin[i] - radius;
        maxs[i] = origin[i] + radius;
    }

    let numListedEntities: c_int = trap_EntitiesInBox(&mins, &maxs, &mut entityList, g);

    for e in 0..numListedEntities {
        ent = entityList[e as usize] as usize;

        if g.ents[ent].takedamage == 0 {
            continue;
        }

        // dont hit things we have already hit
        if g.ents[ent].kamikazeTime > g.level.time {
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

        //		if( CanDamage (ent, origin) ) {
        VectorSubtract(&g.ents[ent].r.currentOrigin, origin, &mut dir);
        // push the center of mass higher than the origin so players
        // get knocked into the air more
        dir[2] += 24.0;
        G_Damage(
            ent,
            None,
            Some(attacker),
            Some(&mut dir),
            Some(origin),
            c_ftoi(damage),
            DAMAGE_RADIUS | DAMAGE_NO_TEAM_PROTECTION,
            MOD_KAMIKAZE,
            g,
        );
        g.ents[ent].kamikazeTime = g.level.time.wrapping_add(3000);
        //		}
    }
}

/*
===============
KamikazeShockWave
===============
*/
#[cfg(missionpack)]
fn KamikazeShockWave(origin: &vec3_t, attacker: EntNum, damage: f32, push: f32, mut radius: f32, g: &mut Game) {
    let mut dist: f32;
    let mut ent: EntNum;
    let mut entityList: [c_int; MAX_GENTITIES as usize] = [0; MAX_GENTITIES as usize];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut v: vec3_t = [0.0; 3];
    let mut dir: vec3_t = [0.0; 3];

    if radius < 1.0 {
        radius = 1.0;
    }

    for i in 0..3 {
        mins[i] = origin[i] - radius;
        maxs[i] = origin[i] + radius;
    }

    let numListedEntities: c_int = trap_EntitiesInBox(&mins, &maxs, &mut entityList, g);

    for e in 0..numListedEntities {
        ent = entityList[e as usize] as usize;

        // dont hit things we have already hit
        if g.ents[ent].kamikazeShockTime > g.level.time {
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

        //		if( CanDamage (ent, origin) ) {
        VectorSubtract(&g.ents[ent].r.currentOrigin, origin, &mut dir);
        dir[2] += 24.0;
        G_Damage(
            ent,
            None,
            Some(attacker),
            Some(&mut dir),
            Some(origin),
            c_ftoi(damage),
            DAMAGE_RADIUS | DAMAGE_NO_TEAM_PROTECTION,
            MOD_KAMIKAZE,
            g,
        );
        //
        dir[2] = 0.0;
        VectorNormalize(&mut dir);
        if g.ents[ent].client.is_some() {
            g.clients[g.ents[ent].client.n()].ps.velocity[0] = dir[0] * push;
            g.clients[g.ents[ent].client.n()].ps.velocity[1] = dir[1] * push;
            g.clients[g.ents[ent].client.n()].ps.velocity[2] = 100.0;
        }
        g.ents[ent].kamikazeShockTime = g.level.time.wrapping_add(3000);
        //		}
    }
}

/*
===============
KamikazeDamage
===============
*/
#[cfg(missionpack)]
fn KamikazeDamage(self_: EntNum, g: &mut Game) {
    let mut t: f32;
    let mut ent: EntNum;
    let mut newangles: vec3_t = [0.0; 3];

    g.ents[self_].count = g.ents[self_].count.wrapping_add(100);

    if g.ents[self_].count >= KAMI_SHOCKWAVE_STARTTIME {
        // shockwave push back
        t = g.ents[self_].count.wrapping_sub(KAMI_SHOCKWAVE_STARTTIME) as f32;
        let origin = g.ents[self_].s.pos.trBase;
        KamikazeShockWave(
            &origin,
            g.ents[self_].activator.n(),
            25.0,
            400.0,
            (c_ftoi(t).wrapping_mul(KAMI_SHOCKWAVE_MAXRADIUS) / (KAMI_SHOCKWAVE_ENDTIME - KAMI_SHOCKWAVE_STARTTIME))
                as f32,
            g,
        );
    }
    //
    if g.ents[self_].count >= KAMI_EXPLODE_STARTTIME {
        // do our damage
        t = g.ents[self_].count.wrapping_sub(KAMI_EXPLODE_STARTTIME) as f32;
        let origin = g.ents[self_].s.pos.trBase;
        KamikazeRadiusDamage(
            &origin,
            g.ents[self_].activator.n(),
            400.0,
            (c_ftoi(t).wrapping_mul(KAMI_BOOMSPHERE_MAXRADIUS) / (KAMI_IMPLODE_STARTTIME - KAMI_EXPLODE_STARTTIME))
                as f32,
            g,
        );
    }

    // either cycle or kill self
    if g.ents[self_].count >= KAMI_SHOCKWAVE_ENDTIME {
        G_FreeEntity(self_, g);
        return;
    }
    g.ents[self_].nextthink = g.level.time.wrapping_add(100);

    // add earth quake effect
    newangles[0] = crandom() * 2.0;
    newangles[1] = crandom() * 2.0;
    newangles[2] = 0.0;
    for i in 0..MAX_CLIENTS {
        ent = i as usize;
        if g.ents[ent].inuse == 0 {
            continue;
        }
        if g.ents[ent].client.is_none() {
            continue;
        }
        let c = g.ents[ent].client.n();

        if g.clients[c].ps.groundEntityNum != ENTITYNUM_NONE {
            g.clients[c].ps.velocity[0] += crandom() * 120.0;
            g.clients[c].ps.velocity[1] += crandom() * 120.0;
            g.clients[c].ps.velocity[2] = 30.0 + random() * 25.0;
        }

        g.clients[c].ps.delta_angles[0] =
            g.clients[c].ps.delta_angles[0].wrapping_add(ANGLE2SHORT(newangles[0] - g.ents[self_].movedir[0]));
        g.clients[c].ps.delta_angles[1] =
            g.clients[c].ps.delta_angles[1].wrapping_add(ANGLE2SHORT(newangles[1] - g.ents[self_].movedir[1]));
        g.clients[c].ps.delta_angles[2] =
            g.clients[c].ps.delta_angles[2].wrapping_add(ANGLE2SHORT(newangles[2] - g.ents[self_].movedir[2]));
    }
    g.ents[self_].movedir = newangles;
}

/*
===============
G_StartKamikaze
===============
*/
#[cfg(missionpack)]
pub fn G_StartKamikaze(ent: EntNum, g: &mut Game) {
    let mut snapped: vec3_t;

    // start wp_up the explosion logic
    let explosion: EntNum = G_Spawn(g);

    g.ents[explosion].s.eType = ET_EVENTS + EV_KAMIKAZE;
    g.ents[explosion].eventTime = g.level.time;

    if g.ents[ent].client.is_some() {
        snapped = g.ents[ent].s.pos.trBase;
    } else {
        snapped = g.ents[g.ents[ent].activator.n()].s.pos.trBase;
    }
    SnapVector(&mut snapped); // save network bandwidth
    G_SetOrigin(explosion, &snapped, g);

    g.ents[explosion].classname = Some(c"kamikaze");
    g.ents[explosion].s.pos.trType = TR_STATIONARY;

    g.ents[explosion].kamikazeTime = g.level.time;

    g.ents[explosion].think = Some(KamikazeDamage);
    g.ents[explosion].nextthink = g.level.time.wrapping_add(100);
    g.ents[explosion].count = 0;
    VectorClear(&mut g.ents[explosion].movedir);

    trap_LinkEntity(&mut g.ents[explosion]);

    if g.ents[ent].client.is_some() {
        //
        g.ents[explosion].activator = EntIdx::some(ent);
        //
        g.ents[ent].s.eFlags &= !EF_KAMIKAZE;
        // nuke the guy that used it
        G_Damage(ent, Some(ent), Some(ent), None, None, 100000, DAMAGE_NO_PROTECTION, MOD_KAMIKAZE, g);
    } else {
        if g.ents[g.ents[ent].activator.n()].classname == Some(c"bodyque") {
            g.ents[explosion].activator = EntIdx::some(g.ents[g.ents[ent].activator.n()].r.ownerNum as usize);
        } else {
            g.ents[explosion].activator = g.ents[ent].activator;
        }
    }

    // play global sound at all clients
    let te: EntNum = G_TempEntity(&snapped, EV_GLOBAL_TEAM_SOUND, g);
    g.ents[te].r.svFlags |= SVF_BROADCAST;
    g.ents[te].s.eventParm = GTS_KAMIKAZE;
}
