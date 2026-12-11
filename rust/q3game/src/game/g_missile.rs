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
pub fn G_BounceMissile(ent: EntNum, trace: &trace_t, g: &mut Game) {
    let mut velocity: vec3_t = [0.0; 3];
    let dot: f32;
    let hitTime: c_int;

    // reflect the velocity on the trace plane
    hitTime =
        c_ftoi(g.level.previousTime as f32 + g.level.time.wrapping_sub(g.level.previousTime) as f32 * trace.fraction);
    BG_EvaluateTrajectoryDelta(&g.ents[ent].s.pos, hitTime, &mut velocity);
    dot = DotProduct(&velocity, &trace.plane.normal);
    VectorMA(&velocity, -2.0 * dot, &trace.plane.normal, &mut g.ents[ent].s.pos.trDelta);

    if g.ents[ent].s.eFlags & EF_BOUNCE_HALF != 0 {
        VectorScale(&{ g.ents[ent].s.pos.trDelta }, 0.65, &mut g.ents[ent].s.pos.trDelta);
        // check for stop
        if trace.plane.normal[2] > 0.2 && VectorLength(&g.ents[ent].s.pos.trDelta) < 40.0 {
            G_SetOrigin(ent, &trace.endpos, g);
            return;
        }
    }

    VectorAdd(&{ g.ents[ent].r.currentOrigin }, &trace.plane.normal, &mut g.ents[ent].r.currentOrigin);
    g.ents[ent].s.pos.trBase = g.ents[ent].r.currentOrigin;
    g.ents[ent].s.pos.trTime = g.level.time;
}

/*
================
G_ExplodeMissile

Explode a missile without an impact
================
*/
pub fn G_ExplodeMissile(ent: EntNum, g: &mut Game) {
    let mut dir: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];

    BG_EvaluateTrajectory(&g.ents[ent].s.pos, g.level.time, &mut origin);
    SnapVector(&mut origin);
    G_SetOrigin(ent, &origin, g);

    // we don't have a valid direction, so just point straight up
    dir[1] = 0.0;
    dir[0] = 0.0;
    dir[2] = 1.0;

    g.ents[ent].s.eType = ET_GENERAL;
    G_AddEvent(ent, EV_MISSILE_MISS, DirToByte(&dir), g);

    g.ents[ent].freeAfterEvent = qtrue;

    // splash damage
    if g.ents[ent].splashDamage != 0 {
        let origin = g.ents[ent].r.currentOrigin;
        if G_RadiusDamage(
            &origin,
            g.ents[ent].parent.n(),
            g.ents[ent].splashDamage as f32,
            g.ents[ent].splashRadius as f32,
            Some(ent),
            g.ents[ent].splashMethodOfDeath,
            g,
        ) != 0
        {
            let c = g.ents[g.ents[ent].r.ownerNum as usize].client.n();
            g.clients[c].accuracy_hits = g.clients[c].accuracy_hits.wrapping_add(1);
        }
    }

    trap_LinkEntity(&mut g.ents[ent]);
}

/*
================
ProximityMine_Explode
================
*/
#[cfg(missionpack)]
fn ProximityMine_Explode(mine: EntNum, g: &mut Game) {
    G_ExplodeMissile(mine, g);
    // if the prox mine has a trigger free it
    if let Some(activator) = g.ents[mine].activator.get() {
        G_FreeEntity(activator, g);
        g.ents[mine].activator = EntIdx::NONE;
    }
}

/*
================
ProximityMine_Die
================
*/
#[cfg(missionpack)]
fn ProximityMine_Die(ent: EntNum, _inflictor: EntNum, _attacker: EntNum, _damage: c_int, _mod: c_int, g: &mut Game) {
    g.ents[ent].think = Some(ProximityMine_Explode);
    g.ents[ent].nextthink = g.level.time.wrapping_add(1);
}

/*
================
ProximityMine_Trigger
================
*/
#[cfg(missionpack)]
pub fn ProximityMine_Trigger(trigger: EntNum, other: EntNum, _trace: Option<&trace_t>, g: &mut Game) {
    let mut v: vec3_t = [0.0; 3];
    let mine: EntNum;

    if g.ents[other].client.is_none() {
        return;
    }

    // trigger is a cube, do a distance test now to act as if it's a sphere
    VectorSubtract(&g.ents[trigger].s.pos.trBase, &g.ents[other].s.pos.trBase, &mut v);
    if VectorLength(&v) > g.ents[g.ents[trigger].parent.n()].splashRadius as f32 {
        return;
    }

    if g.cv.g_gametype.integer >= GT_TEAM {
        // don't trigger same team mines
        if g.ents[g.ents[trigger].parent.n()].s.generic1 == g.clients[g.ents[other].client.n()].sess.sessionTeam {
            return;
        }
    }

    // ok, now check for ability to damage so we don't get triggered thru walls, closed doors, etc...
    if CanDamage(other, &{ g.ents[trigger].s.pos.trBase }, g) == 0 {
        return;
    }

    // trigger the mine!
    mine = g.ents[trigger].parent.n();
    g.ents[mine].s.loopSound = 0;
    G_AddEvent(mine, EV_PROXIMITY_MINE_TRIGGER, 0, g);
    g.ents[mine].nextthink = g.level.time.wrapping_add(500);

    G_FreeEntity(trigger, g);
}

/*
================
ProximityMine_Activate
================
*/
#[cfg(missionpack)]
fn ProximityMine_Activate(ent: EntNum, g: &mut Game) {
    let trigger: EntNum;
    let r: f32;

    g.ents[ent].think = Some(ProximityMine_Explode);
    g.ents[ent].nextthink = g.level.time.wrapping_add(g.cv.g_proxMineTimeout.integer);

    g.ents[ent].takedamage = qtrue;
    g.ents[ent].health = 1;
    g.ents[ent].die = Some(ProximityMine_Die);

    g.ents[ent].s.loopSound = G_SoundIndex(c"sound/weapons/proxmine/wstbtick.wav");

    // build the proximity trigger
    trigger = G_Spawn(g);

    g.ents[trigger].classname = Some(c"proxmine_trigger");

    r = g.ents[ent].splashRadius as f32;
    VectorSet(&mut g.ents[trigger].r.mins, -r, -r, -r);
    VectorSet(&mut g.ents[trigger].r.maxs, r, r, r);

    G_SetOrigin(trigger, &{ g.ents[ent].s.pos.trBase }, g);

    g.ents[trigger].parent = EntIdx::some(ent);
    g.ents[trigger].r.contents = CONTENTS_TRIGGER;
    g.ents[trigger].touch = Some(ProximityMine_Trigger);

    trap_LinkEntity(&mut g.ents[trigger]);

    // set pointer to trigger so the entity can be freed when the mine explodes
    g.ents[ent].activator = EntIdx::some(trigger);
}

/*
================
ProximityMine_ExplodeOnPlayer
================
*/
#[cfg(missionpack)]
fn ProximityMine_ExplodeOnPlayer(mine: EntNum, g: &mut Game) {
    let player: EntNum;

    player = g.ents[mine].enemy.n();
    g.clients[g.ents[player].client.n()].ps.eFlags &= !EF_TICKING;

    if g.clients[g.ents[player].client.n()].invulnerabilityTime > g.level.time {
        let origin = g.ents[mine].s.origin;
        G_Damage(
            player,
            g.ents[mine].parent.get(),
            g.ents[mine].parent.get(),
            Some(&vec3_origin),
            Some(&origin),
            1000,
            DAMAGE_NO_KNOCKBACK,
            MOD_JUICED,
            g,
        );
        g.clients[g.ents[player].client.n()].invulnerabilityTime = 0;
        let origin = g.clients[g.ents[player].client.n()].ps.origin;
        G_TempEntity(&origin, EV_JUICED, g);
    } else {
        G_SetOrigin(mine, &{ g.ents[player].s.pos.trBase }, g);
        // make sure the explosion gets to the client
        g.ents[mine].r.svFlags &= !SVF_NOCLIENT;
        g.ents[mine].splashMethodOfDeath = MOD_PROXIMITY_MINE;
        G_ExplodeMissile(mine, g);
    }
}

/*
================
ProximityMine_Player
================
*/
#[cfg(missionpack)]
fn ProximityMine_Player(mine: EntNum, player: EntNum, g: &mut Game) {
    if g.ents[mine].s.eFlags & EF_NODRAW != 0 {
        return;
    }

    G_AddEvent(mine, EV_PROXIMITY_MINE_STICK, 0, g);

    if g.ents[player].s.eFlags & EF_TICKING != 0 {
        let act = g.ents[player].activator.n();
        g.ents[act].splashDamage = g.ents[act].splashDamage.wrapping_add(g.ents[mine].splashDamage);
        g.ents[act].splashRadius = c_ftoi(g.ents[act].splashRadius as f32 * 1.50);
        g.ents[mine].think = Some(G_FreeEntity);
        g.ents[mine].nextthink = g.level.time;
        return;
    }

    g.clients[g.ents[player].client.n()].ps.eFlags |= EF_TICKING;
    g.ents[player].activator = EntIdx::some(mine);

    g.ents[mine].s.eFlags |= EF_NODRAW;
    g.ents[mine].r.svFlags |= SVF_NOCLIENT;
    g.ents[mine].s.pos.trType = TR_LINEAR;
    VectorClear(&mut g.ents[mine].s.pos.trDelta);

    g.ents[mine].enemy = EntIdx::some(player);
    g.ents[mine].think = Some(ProximityMine_ExplodeOnPlayer);
    if g.clients[g.ents[player].client.n()].invulnerabilityTime > g.level.time {
        g.ents[mine].nextthink = g.level.time.wrapping_add(2 * 1000);
    } else {
        g.ents[mine].nextthink = g.level.time.wrapping_add(10 * 1000);
    }
}

/*
================
G_MissileImpact
================
*/
pub fn G_MissileImpact(ent: EntNum, trace: &mut trace_t, g: &mut Game) {
    let other: EntNum;
    let mut hitClient: qboolean = qfalse;
    #[cfg(missionpack)]
    let mut forward: vec3_t;
    #[cfg(missionpack)]
    let mut impactpoint: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let mut bouncedir: vec3_t = [0.0; 3];
    #[cfg(missionpack)]
    let eFlags: c_int;
    other = trace.entityNum as usize;

    // check for bounce
    if g.ents[other].takedamage == 0 && (g.ents[ent].s.eFlags & (EF_BOUNCE | EF_BOUNCE_HALF)) != 0 {
        G_BounceMissile(ent, trace, g);
        G_AddEvent(ent, EV_GRENADE_BOUNCE, 0, g);
        return;
    }

    #[cfg(missionpack)]
    {
        if g.ents[other].takedamage != 0 {
            if g.ents[ent].s.weapon != WP_PROX_LAUNCHER {
                if g.ents[other].client.is_some()
                    && g.clients[g.ents[other].client.n()].invulnerabilityTime > g.level.time
                {
                    //
                    forward = g.ents[ent].s.pos.trDelta;
                    VectorNormalize(&mut forward);
                    let trBase = g.ents[ent].s.pos.trBase;
                    if G_InvulnerabilityEffect(
                        other,
                        &forward,
                        &trBase,
                        Some(&mut impactpoint),
                        Some(&mut bouncedir),
                        g,
                    ) != 0
                    {
                        trace.plane.normal = bouncedir;
                        eFlags = g.ents[ent].s.eFlags & EF_BOUNCE_HALF;
                        g.ents[ent].s.eFlags &= !EF_BOUNCE_HALF;
                        G_BounceMissile(ent, trace, g);
                        g.ents[ent].s.eFlags |= eFlags;
                    }
                    g.ents[ent].target_ent = EntIdx::some(other);
                    return;
                }
            }
        }
    }
    // impact damage
    if g.ents[other].takedamage != 0 {
        // FIXME: wrong damage direction?
        if g.ents[ent].damage != 0 {
            let mut velocity: vec3_t = [0.0; 3];
            let owner = g.ents[ent].r.ownerNum as usize;

            if LogAccuracyHit(other, owner, g) != 0 {
                g.clients[g.ents[owner].client.n()].accuracy_hits =
                    g.clients[g.ents[owner].client.n()].accuracy_hits.wrapping_add(1);
                hitClient = qtrue;
            }
            BG_EvaluateTrajectoryDelta(&g.ents[ent].s.pos, g.level.time, &mut velocity);
            if VectorLength(&velocity) == 0.0 {
                velocity[2] = 1.0; // stepped on a grenade
            }
            let origin = g.ents[ent].s.origin;
            G_Damage(
                other,
                Some(ent),
                Some(owner),
                Some(&velocity),
                Some(&origin),
                g.ents[ent].damage,
                0,
                g.ents[ent].methodOfDeath,
                g,
            );
        }
    }

    #[cfg(missionpack)]
    {
        if g.ents[ent].s.weapon == WP_PROX_LAUNCHER {
            if g.ents[ent].s.pos.trType != TR_GRAVITY {
                return;
            }

            // if it's a player, stick it on to them (flag them and remove this entity)
            if g.ents[other].s.eType == ET_PLAYER && g.ents[other].health > 0 {
                ProximityMine_Player(ent, other, g);
                return;
            }

            SnapVectorTowards(&mut trace.endpos, &g.ents[ent].s.pos.trBase);
            G_SetOrigin(ent, &trace.endpos, g);
            g.ents[ent].s.pos.trType = TR_STATIONARY;
            VectorClear(&mut g.ents[ent].s.pos.trDelta);

            G_AddEvent(ent, EV_PROXIMITY_MINE_STICK, trace.surfaceFlags, g);

            g.ents[ent].think = Some(ProximityMine_Activate);
            g.ents[ent].nextthink = g.level.time.wrapping_add(2000);

            vectoangles(&trace.plane.normal, &mut g.ents[ent].s.angles);
            g.ents[ent].s.angles[0] += 90.0;

            // link the prox mine to the other entity
            g.ents[ent].enemy = EntIdx::some(other);
            g.ents[ent].die = Some(ProximityMine_Die);
            g.ents[ent].movedir = trace.plane.normal;
            VectorSet(&mut g.ents[ent].r.mins, -4.0, -4.0, -4.0);
            VectorSet(&mut g.ents[ent].r.maxs, 4.0, 4.0, 4.0);
            trap_LinkEntity(&mut g.ents[ent]);

            return;
        }
    }

    if g.ents[ent].classname == Some(c"hook") {
        let nent: EntNum;
        let mut v: vec3_t = [0.0; 3];

        nent = G_Spawn(g);
        if g.ents[other].takedamage != 0 && g.ents[other].client.is_some() {
            G_AddEvent(nent, EV_MISSILE_HIT, DirToByte(&trace.plane.normal), g);
            g.ents[nent].s.otherEntityNum = g.ents[other].s.number;

            g.ents[ent].enemy = EntIdx::some(other);

            for k in 0..3 {
                v[k] = g.ents[other].r.currentOrigin[k] + (g.ents[other].r.mins[k] + g.ents[other].r.maxs[k]) * 0.5;
            }

            SnapVectorTowards(&mut v, &g.ents[ent].s.pos.trBase);
        // save net bandwidth
        } else {
            v = trace.endpos;
            G_AddEvent(nent, EV_MISSILE_MISS, DirToByte(&trace.plane.normal), g);
            g.ents[ent].enemy = EntIdx::NONE;
        }

        SnapVectorTowards(&mut v, &g.ents[ent].s.pos.trBase); // save net bandwidth

        g.ents[nent].freeAfterEvent = qtrue;
        // change over to a normal entity right at the point of impact
        g.ents[nent].s.eType = ET_GENERAL;
        g.ents[ent].s.eType = ET_GRAPPLE;

        G_SetOrigin(ent, &v, g);
        G_SetOrigin(nent, &v, g);

        g.ents[ent].think = Some(Weapon_HookThink);
        g.ents[ent].nextthink = g.level.time.wrapping_add(FRAMETIME);

        g.clients[g.ents[g.ents[ent].parent.n()].client.n()].ps.pm_flags |= PMF_GRAPPLE_PULL;
        g.clients[g.ents[g.ents[ent].parent.n()].client.n()].ps.grapplePoint = g.ents[ent].r.currentOrigin;

        trap_LinkEntity(&mut g.ents[ent]);
        trap_LinkEntity(&mut g.ents[nent]);

        return;
    }

    // is it cheaper in bandwidth to just remove this ent and create a new
    // one, rather than changing the missile into the explosion?

    if g.ents[other].takedamage != 0 && g.ents[other].client.is_some() {
        G_AddEvent(ent, EV_MISSILE_HIT, DirToByte(&trace.plane.normal), g);
        g.ents[ent].s.otherEntityNum = g.ents[other].s.number;
    } else if trace.surfaceFlags & SURF_METALSTEPS != 0 {
        G_AddEvent(ent, EV_MISSILE_MISS_METAL, DirToByte(&trace.plane.normal), g);
    } else {
        G_AddEvent(ent, EV_MISSILE_MISS, DirToByte(&trace.plane.normal), g);
    }

    g.ents[ent].freeAfterEvent = qtrue;

    // change over to a normal entity right at the point of impact
    g.ents[ent].s.eType = ET_GENERAL;

    SnapVectorTowards(&mut trace.endpos, &g.ents[ent].s.pos.trBase); // save net bandwidth

    G_SetOrigin(ent, &trace.endpos, g);

    // splash damage (doesn't apply to person directly hit)
    if g.ents[ent].splashDamage != 0 {
        if G_RadiusDamage(
            &trace.endpos,
            g.ents[ent].parent.n(),
            g.ents[ent].splashDamage as f32,
            g.ents[ent].splashRadius as f32,
            Some(other),
            g.ents[ent].splashMethodOfDeath,
            g,
        ) != 0
        {
            if hitClient == 0 {
                let c = g.ents[g.ents[ent].r.ownerNum as usize].client.n();
                g.clients[c].accuracy_hits = g.clients[c].accuracy_hits.wrapping_add(1);
            }
        }
    }

    trap_LinkEntity(&mut g.ents[ent]);
}

/*
================
G_RunMissile
================
*/
pub fn G_RunMissile(ent: EntNum, g: &mut Game) {
    let mut origin: vec3_t = [0.0; 3];
    let mut tr: trace_t;
    let passent: c_int;

    // get current position
    BG_EvaluateTrajectory(&g.ents[ent].s.pos, g.level.time, &mut origin);

    // if this missile bounced off an invulnerability sphere
    #[cfg(missionpack)]
    let prox_out = g.ents[ent].s.weapon == WP_PROX_LAUNCHER && g.ents[ent].count != 0;
    #[cfg(not(missionpack))]
    let prox_out = false;
    if let Some(target) = g.ents[ent].target_ent.get() {
        passent = g.ents[target].s.number;
    }
    // prox mines that left the owner bbox will attach to anything, even the owner
    else if prox_out {
        passent = ENTITYNUM_NONE;
    } else {
        // ignore interactions with the missile owner
        passent = g.ents[ent].r.ownerNum;
    }
    // trace a line from the previous position to the current position
    tr = trap_Trace(
        &g.ents[ent].r.currentOrigin,
        Some(&g.ents[ent].r.mins),
        Some(&g.ents[ent].r.maxs),
        &origin,
        passent,
        g.ents[ent].clipmask,
    );

    if tr.startsolid != 0 || tr.allsolid != 0 {
        // make sure the tr.entityNum is set to the entity we're stuck in
        tr = trap_Trace(
            &g.ents[ent].r.currentOrigin,
            Some(&g.ents[ent].r.mins),
            Some(&g.ents[ent].r.maxs),
            &g.ents[ent].r.currentOrigin,
            passent,
            g.ents[ent].clipmask,
        );
        tr.fraction = 0.0;
    } else {
        g.ents[ent].r.currentOrigin = tr.endpos;
    }

    trap_LinkEntity(&mut g.ents[ent]);

    if tr.fraction != 1.0 {
        // never explode or bounce on sky
        if tr.surfaceFlags & SURF_NOIMPACT != 0 {
            // If grapple, reset owner
            if g.ents[ent].parent.is_some()
                && g.ents[g.ents[ent].parent.n()].client.is_some()
                && g.clients[g.ents[g.ents[ent].parent.n()].client.n()].hook.get() == Some(ent)
            {
                g.clients[g.ents[g.ents[ent].parent.n()].client.n()].hook = EntIdx::NONE;
            }
            G_FreeEntity(ent, g);
            return;
        }
        G_MissileImpact(ent, &mut tr, g);
        if g.ents[ent].s.eType != ET_MISSILE {
            return; // exploded
        }
    }
    #[cfg(missionpack)]
    {
        // if the prox mine wasn't yet outside the player body
        if g.ents[ent].s.weapon == WP_PROX_LAUNCHER && g.ents[ent].count == 0 {
            // check if the prox mine is outside the owner bbox
            tr = trap_Trace(
                &g.ents[ent].r.currentOrigin,
                Some(&g.ents[ent].r.mins),
                Some(&g.ents[ent].r.maxs),
                &g.ents[ent].r.currentOrigin,
                ENTITYNUM_NONE,
                g.ents[ent].clipmask,
            );
            if tr.startsolid == 0 || tr.entityNum != g.ents[ent].r.ownerNum {
                g.ents[ent].count = 1;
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
pub fn fire_plasma(self_: EntNum, start: &vec3_t, dir: &vec3_t, g: &mut Game) -> EntNum {
    let bolt: EntNum;
    // the C normalizes the caller's dir in place; its callers use it no more
    let mut dir = *dir;

    VectorNormalize(&mut dir);

    bolt = G_Spawn(g);
    g.ents[bolt].classname = Some(c"plasma");
    g.ents[bolt].nextthink = g.level.time.wrapping_add(10000);
    g.ents[bolt].think = Some(G_ExplodeMissile);
    g.ents[bolt].s.eType = ET_MISSILE;
    g.ents[bolt].r.svFlags = SVF_USE_CURRENT_ORIGIN;
    g.ents[bolt].s.weapon = WP_PLASMAGUN;
    g.ents[bolt].r.ownerNum = g.ents[self_].s.number;
    g.ents[bolt].parent = EntIdx::some(self_);
    g.ents[bolt].damage = 20;
    g.ents[bolt].splashDamage = 15;
    g.ents[bolt].splashRadius = 20;
    g.ents[bolt].methodOfDeath = MOD_PLASMA;
    g.ents[bolt].splashMethodOfDeath = MOD_PLASMA_SPLASH;
    g.ents[bolt].clipmask = MASK_SHOT;
    g.ents[bolt].target_ent = EntIdx::NONE;

    g.ents[bolt].s.pos.trType = TR_LINEAR;
    g.ents[bolt].s.pos.trTime = g.level.time.wrapping_sub(MISSILE_PRESTEP_TIME); // move a bit on the very first frame
    g.ents[bolt].s.pos.trBase = *start;
    VectorScale(&dir, 2000.0, &mut g.ents[bolt].s.pos.trDelta);
    SnapVector(&mut g.ents[bolt].s.pos.trDelta); // save net bandwidth

    g.ents[bolt].r.currentOrigin = *start;

    bolt
}

//=============================================================================

/*
=================
fire_grenade
=================
*/
pub fn fire_grenade(self_: EntNum, start: &vec3_t, dir: &vec3_t, g: &mut Game) -> EntNum {
    let bolt: EntNum;
    // the C normalizes the caller's dir in place; its callers use it no more
    let mut dir = *dir;

    VectorNormalize(&mut dir);

    bolt = G_Spawn(g);
    g.ents[bolt].classname = Some(c"grenade");
    g.ents[bolt].nextthink = g.level.time.wrapping_add(2500);
    g.ents[bolt].think = Some(G_ExplodeMissile);
    g.ents[bolt].s.eType = ET_MISSILE;
    g.ents[bolt].r.svFlags = SVF_USE_CURRENT_ORIGIN;
    g.ents[bolt].s.weapon = WP_GRENADE_LAUNCHER;
    g.ents[bolt].s.eFlags = EF_BOUNCE_HALF;
    g.ents[bolt].r.ownerNum = g.ents[self_].s.number;
    g.ents[bolt].parent = EntIdx::some(self_);
    g.ents[bolt].damage = 100;
    g.ents[bolt].splashDamage = 100;
    g.ents[bolt].splashRadius = 150;
    g.ents[bolt].methodOfDeath = MOD_GRENADE;
    g.ents[bolt].splashMethodOfDeath = MOD_GRENADE_SPLASH;
    g.ents[bolt].clipmask = MASK_SHOT;
    g.ents[bolt].target_ent = EntIdx::NONE;

    g.ents[bolt].s.pos.trType = TR_GRAVITY;
    g.ents[bolt].s.pos.trTime = g.level.time.wrapping_sub(MISSILE_PRESTEP_TIME); // move a bit on the very first frame
    g.ents[bolt].s.pos.trBase = *start;
    VectorScale(&dir, 700.0, &mut g.ents[bolt].s.pos.trDelta);
    SnapVector(&mut g.ents[bolt].s.pos.trDelta); // save net bandwidth

    g.ents[bolt].r.currentOrigin = *start;

    bolt
}

//=============================================================================

/*
=================
fire_bfg
=================
*/
pub fn fire_bfg(self_: EntNum, start: &vec3_t, dir: &vec3_t, g: &mut Game) -> EntNum {
    let bolt: EntNum;
    // the C normalizes the caller's dir in place; its callers use it no more
    let mut dir = *dir;

    VectorNormalize(&mut dir);

    bolt = G_Spawn(g);
    g.ents[bolt].classname = Some(c"bfg");
    g.ents[bolt].nextthink = g.level.time.wrapping_add(10000);
    g.ents[bolt].think = Some(G_ExplodeMissile);
    g.ents[bolt].s.eType = ET_MISSILE;
    g.ents[bolt].r.svFlags = SVF_USE_CURRENT_ORIGIN;
    g.ents[bolt].s.weapon = WP_BFG;
    g.ents[bolt].r.ownerNum = g.ents[self_].s.number;
    g.ents[bolt].parent = EntIdx::some(self_);
    g.ents[bolt].damage = 100;
    g.ents[bolt].splashDamage = 100;
    g.ents[bolt].splashRadius = 120;
    g.ents[bolt].methodOfDeath = MOD_BFG;
    g.ents[bolt].splashMethodOfDeath = MOD_BFG_SPLASH;
    g.ents[bolt].clipmask = MASK_SHOT;
    g.ents[bolt].target_ent = EntIdx::NONE;

    g.ents[bolt].s.pos.trType = TR_LINEAR;
    g.ents[bolt].s.pos.trTime = g.level.time.wrapping_sub(MISSILE_PRESTEP_TIME); // move a bit on the very first frame
    g.ents[bolt].s.pos.trBase = *start;
    VectorScale(&dir, 2000.0, &mut g.ents[bolt].s.pos.trDelta);
    SnapVector(&mut g.ents[bolt].s.pos.trDelta); // save net bandwidth
    g.ents[bolt].r.currentOrigin = *start;

    bolt
}

//=============================================================================

/*
=================
fire_rocket
=================
*/
pub fn fire_rocket(self_: EntNum, start: &vec3_t, dir: &vec3_t, g: &mut Game) -> EntNum {
    let bolt: EntNum;
    // the C normalizes the caller's dir in place; its callers use it no more
    let mut dir = *dir;

    VectorNormalize(&mut dir);

    bolt = G_Spawn(g);
    g.ents[bolt].classname = Some(c"rocket");
    g.ents[bolt].nextthink = g.level.time.wrapping_add(15000);
    g.ents[bolt].think = Some(G_ExplodeMissile);
    g.ents[bolt].s.eType = ET_MISSILE;
    g.ents[bolt].r.svFlags = SVF_USE_CURRENT_ORIGIN;
    g.ents[bolt].s.weapon = WP_ROCKET_LAUNCHER;
    g.ents[bolt].r.ownerNum = g.ents[self_].s.number;
    g.ents[bolt].parent = EntIdx::some(self_);
    g.ents[bolt].damage = 100;
    g.ents[bolt].splashDamage = 100;
    g.ents[bolt].splashRadius = 120;
    g.ents[bolt].methodOfDeath = MOD_ROCKET;
    g.ents[bolt].splashMethodOfDeath = MOD_ROCKET_SPLASH;
    g.ents[bolt].clipmask = MASK_SHOT;
    g.ents[bolt].target_ent = EntIdx::NONE;

    g.ents[bolt].s.pos.trType = TR_LINEAR;
    g.ents[bolt].s.pos.trTime = g.level.time.wrapping_sub(MISSILE_PRESTEP_TIME); // move a bit on the very first frame
    g.ents[bolt].s.pos.trBase = *start;
    VectorScale(&dir, 900.0, &mut g.ents[bolt].s.pos.trDelta);
    SnapVector(&mut g.ents[bolt].s.pos.trDelta); // save net bandwidth
    g.ents[bolt].r.currentOrigin = *start;

    bolt
}

/*
=================
fire_grapple
=================
*/
pub fn fire_grapple(self_: EntNum, start: &vec3_t, dir: &vec3_t, g: &mut Game) -> EntNum {
    let hook: EntNum;
    // the C normalizes the caller's dir in place; its callers use it no more
    let mut dir = *dir;

    VectorNormalize(&mut dir);

    hook = G_Spawn(g);
    g.ents[hook].classname = Some(c"hook");
    g.ents[hook].nextthink = g.level.time.wrapping_add(10000);
    g.ents[hook].think = Some(Weapon_HookFree);
    g.ents[hook].s.eType = ET_MISSILE;
    g.ents[hook].r.svFlags = SVF_USE_CURRENT_ORIGIN;
    g.ents[hook].s.weapon = WP_GRAPPLING_HOOK;
    g.ents[hook].r.ownerNum = g.ents[self_].s.number;
    g.ents[hook].methodOfDeath = MOD_GRAPPLE;
    g.ents[hook].clipmask = MASK_SHOT;
    g.ents[hook].parent = EntIdx::some(self_);
    g.ents[hook].target_ent = EntIdx::NONE;

    g.ents[hook].s.pos.trType = TR_LINEAR;
    g.ents[hook].s.pos.trTime = g.level.time.wrapping_sub(MISSILE_PRESTEP_TIME); // move a bit on the very first frame
    g.ents[hook].s.otherEntityNum = g.ents[self_].s.number; // use to match beam in client
    g.ents[hook].s.pos.trBase = *start;
    VectorScale(&dir, 800.0, &mut g.ents[hook].s.pos.trDelta);
    SnapVector(&mut g.ents[hook].s.pos.trDelta); // save net bandwidth
    g.ents[hook].r.currentOrigin = *start;

    g.clients[g.ents[self_].client.n()].hook = EntIdx::some(hook);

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
pub fn fire_nail(self_: EntNum, start: &vec3_t, forward: &vec3_t, right: &vec3_t, up: &vec3_t, g: &mut Game) -> EntNum {
    let bolt: EntNum;
    let mut dir: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut r: f32;
    let u: f32;
    let scale: f32;

    bolt = G_Spawn(g);
    g.ents[bolt].classname = Some(c"nail");
    g.ents[bolt].nextthink = g.level.time.wrapping_add(10000);
    g.ents[bolt].think = Some(G_ExplodeMissile);
    g.ents[bolt].s.eType = ET_MISSILE;
    g.ents[bolt].r.svFlags = SVF_USE_CURRENT_ORIGIN;
    g.ents[bolt].s.weapon = WP_NAILGUN;
    g.ents[bolt].r.ownerNum = g.ents[self_].s.number;
    g.ents[bolt].parent = EntIdx::some(self_);
    g.ents[bolt].damage = 20;
    g.ents[bolt].methodOfDeath = MOD_NAIL;
    g.ents[bolt].clipmask = MASK_SHOT;
    g.ents[bolt].target_ent = EntIdx::NONE;

    g.ents[bolt].s.pos.trType = TR_LINEAR;
    g.ents[bolt].s.pos.trTime = g.level.time;
    g.ents[bolt].s.pos.trBase = *start;

    r = random() * M_PI as f32 * 2.0;
    u = sin(r) * crandom() * NAILGUN_SPREAD as f32 * 16.0;
    r = cos(r) * crandom() * NAILGUN_SPREAD as f32 * 16.0;
    VectorMA(start, (8192 * 16) as f32, forward, &mut end);
    VectorMA(&{ end }, r, right, &mut end);
    VectorMA(&{ end }, u, up, &mut end);
    VectorSubtract(&end, start, &mut dir);
    VectorNormalize(&mut dir);

    scale = 555.0 + random() * 1800.0;
    VectorScale(&dir, scale, &mut g.ents[bolt].s.pos.trDelta);
    SnapVector(&mut g.ents[bolt].s.pos.trDelta);

    g.ents[bolt].r.currentOrigin = *start;

    bolt
}

/*
=================
fire_prox
=================
*/
#[cfg(missionpack)]
pub fn fire_prox(self_: EntNum, start: &vec3_t, dir: &vec3_t, g: &mut Game) -> EntNum {
    let bolt: EntNum;
    // the C normalizes the caller's dir in place; its callers use it no more
    let mut dir = *dir;

    VectorNormalize(&mut dir);

    bolt = G_Spawn(g);
    g.ents[bolt].classname = Some(c"prox mine");
    g.ents[bolt].nextthink = g.level.time.wrapping_add(3000);
    g.ents[bolt].think = Some(G_ExplodeMissile);
    g.ents[bolt].s.eType = ET_MISSILE;
    g.ents[bolt].r.svFlags = SVF_USE_CURRENT_ORIGIN;
    g.ents[bolt].s.weapon = WP_PROX_LAUNCHER;
    g.ents[bolt].s.eFlags = 0;
    g.ents[bolt].r.ownerNum = g.ents[self_].s.number;
    g.ents[bolt].parent = EntIdx::some(self_);
    g.ents[bolt].damage = 0;
    g.ents[bolt].splashDamage = 100;
    g.ents[bolt].splashRadius = 150;
    g.ents[bolt].methodOfDeath = MOD_PROXIMITY_MINE;
    g.ents[bolt].splashMethodOfDeath = MOD_PROXIMITY_MINE;
    g.ents[bolt].clipmask = MASK_SHOT;
    g.ents[bolt].target_ent = EntIdx::NONE;
    // count is used to check if the prox mine left the player bbox
    // if count == 1 then the prox mine left the player bbox and can attack to it
    g.ents[bolt].count = 0;

    //FIXME: we prolly wanna abuse another field
    g.ents[bolt].s.generic1 = g.clients[g.ents[self_].client.n()].sess.sessionTeam;

    g.ents[bolt].s.pos.trType = TR_GRAVITY;
    g.ents[bolt].s.pos.trTime = g.level.time.wrapping_sub(MISSILE_PRESTEP_TIME); // move a bit on the very first frame
    g.ents[bolt].s.pos.trBase = *start;
    VectorScale(&dir, 700.0, &mut g.ents[bolt].s.pos.trDelta);
    SnapVector(&mut g.ents[bolt].s.pos.trDelta); // save net bandwidth

    g.ents[bolt].r.currentOrigin = *start;

    bolt
}
