//! g_misc.c: miscellaneous map entities. Info entities and lights,
//! TeleportPlayer and the teleporter destination, portal surfaces and
//! cameras, the shooters (rocket, plasma, grenade: crandom spread around
//! the aim), and Team Arena's personal portal (DropPortalSource and
//! DropPortalDestination).
//!
//! Found in the C: nothing undefined.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/*QUAKED func_group (0 0 0) ?
Used to group brushes together just for editor convenience.  They are turned into normal brushes by the utilities.
*/

/*QUAKED info_camp (0 0.5 0) (-4 -4 -4) (4 4 4)
Used as a positional target for calculations in the utilities (spotlights, etc), but removed during gameplay.
*/
pub fn SP_info_camp(self_: EntNum, g: &mut Game) {
    let origin = g.ents[self_].s.origin;
    G_SetOrigin(self_, &origin, g);
}

/*QUAKED info_null (0 0.5 0) (-4 -4 -4) (4 4 4)
Used as a positional target for calculations in the utilities (spotlights, etc), but removed during gameplay.
*/
pub fn SP_info_null(self_: EntNum, g: &mut Game) {
    G_FreeEntity(self_, g);
}

/*QUAKED info_notnull (0 0.5 0) (-4 -4 -4) (4 4 4)
Used as a positional target for in-game calculation, like jumppad targets.
target_position does the same thing
*/
pub fn SP_info_notnull(self_: EntNum, g: &mut Game) {
    let origin = g.ents[self_].s.origin;
    G_SetOrigin(self_, &origin, g);
}

/*QUAKED light (0 1 0) (-8 -8 -8) (8 8 8) linear
Non-displayed light.
"light" overrides the default 300 intensity.
Linear checbox gives linear falloff instead of inverse square
Lights pointed at a target will be spotlights.
"radius" overrides the default 64 unit radius of a spotlight at the target point.
*/
pub fn SP_light(self_: EntNum, g: &mut Game) {
    G_FreeEntity(self_, g);
}

/*
=================================================================================

TELEPORTERS

=================================================================================
*/

pub fn TeleportPlayer(player: EntNum, origin: &vec3_t, angles: &vec3_t, g: &mut Game) {
    let client = g.ents[player].client.n();

    // use temp events at source and destination to prevent the effect
    // from getting dropped by a second player event
    if g.clients[client].sess.sessionTeam != TEAM_SPECTATOR {
        let ps_origin = g.clients[client].ps.origin;
        let tent = G_TempEntity(&ps_origin, EV_PLAYER_TELEPORT_OUT, g);
        g.ents[tent].s.clientNum = g.ents[player].s.clientNum;

        let tent = G_TempEntity(origin, EV_PLAYER_TELEPORT_IN, g);
        g.ents[tent].s.clientNum = g.ents[player].s.clientNum;
    }

    // unlink to make sure it can't possibly interfere with G_KillBox
    trap_UnlinkEntity(&mut g.ents[player]);

    {
        let ps = &mut g.clients[client].ps;
        VectorCopy(origin, &mut ps.origin);
        ps.origin[2] += 1.0;

        // spit the player out
        AngleVectors(angles, Some(&mut ps.velocity), None, None);
        let velocity = ps.velocity;
        VectorScale(&velocity, 400.0, &mut ps.velocity);
        ps.pm_time = 160; // hold time
        ps.pm_flags |= PMF_TIME_KNOCKBACK;

        // toggle the teleport bit so the client knows to not lerp
        ps.eFlags ^= EF_TELEPORT_BIT;
    }

    // set angles
    SetClientViewAngle(player, angles, g);

    // kill anything at the destination
    if g.clients[client].sess.sessionTeam != TEAM_SPECTATOR {
        G_KillBox(player, g);
    }

    // save results of pmove
    BG_PlayerStateToEntityState(&mut g.clients[client].ps, &mut g.ents[player].s, true);

    // use the precise origin for linking
    VectorCopy(&g.clients[client].ps.origin, &mut g.ents[player].r.currentOrigin);

    if g.clients[client].sess.sessionTeam != TEAM_SPECTATOR {
        trap_LinkEntity(&mut g.ents[player]);
    }
}

/*QUAKED misc_teleporter_dest (1 0 0) (-32 -32 -24) (32 32 -16)
Point teleporters at these.
Now that we don't have teleport destination pads, this is just
an info_notnull
*/
pub fn SP_misc_teleporter_dest(_ent: EntNum, _g: &mut Game) {}

//===========================================================

/*QUAKED misc_model (1 0 0) (-16 -16 -16) (16 16 16)
"model"		arbitrary .md3 file to display
*/
pub fn SP_misc_model(ent: EntNum, g: &mut Game) {
    // (the C keeps a disabled version under #if 0 that links the model)
    G_FreeEntity(ent, g);
}

//===========================================================

pub fn locateCamera(ent: EntNum, g: &mut Game) {
    let mut dir: vec3_t = [0.0; 3];

    let target_name = g.ents[ent].target;
    let Some(owner) = G_PickTarget(target_name, g) else {
        g_printf!(c"Couldn't find target for misc_partal_surface\n");
        G_FreeEntity(ent, g);
        return;
    };
    g.ents[ent].r.ownerNum = g.ents[owner].s.number;

    // frame holds the rotate speed
    if (g.ents[owner].spawnflags & 1) != 0 {
        g.ents[ent].s.frame = 25;
    } else if (g.ents[owner].spawnflags & 2) != 0 {
        g.ents[ent].s.frame = 75;
    }

    // swing camera ?
    if (g.ents[owner].spawnflags & 4) != 0 {
        // set to 0 for no rotation at all
        g.ents[ent].s.powerups = 0;
    } else {
        g.ents[ent].s.powerups = 1;
    }

    // clientNum holds the rotate offset
    g.ents[ent].s.clientNum = g.ents[owner].s.clientNum;

    let owner_origin = g.ents[owner].s.origin;
    VectorCopy(&owner_origin, &mut g.ents[ent].s.origin2);

    // see if the portal_camera has a target
    let owner_target = g.ents[owner].target;
    if let Some(target) = G_PickTarget(owner_target, g) {
        VectorSubtract(&g.ents[target].s.origin, &owner_origin, &mut dir);
        VectorNormalize(&mut dir);
    } else {
        let o = &mut g.ents[owner];
        G_SetMovedir(&mut o.s.angles, &mut dir);
    }

    g.ents[ent].s.eventParm = DirToByte(&dir);
}

/*QUAKED misc_portal_surface (0 0 1) (-8 -8 -8) (8 8 8)
The portal surface nearest this entity will show a view from the targeted misc_portal_camera, or a mirror view if untargeted.
This must be within 64 world units of the surface!
*/
pub fn SP_misc_portal_surface(ent: EntNum, g: &mut Game) {
    let time = g.level.time;
    let e = &mut g.ents[ent];
    VectorClear(&mut e.r.mins);
    VectorClear(&mut e.r.maxs);
    trap_LinkEntity(e);

    e.r.svFlags = SVF_PORTAL;
    e.s.eType = ET_PORTAL;

    if e.target.is_none() {
        VectorCopy(&e.s.origin, &mut e.s.origin2);
    } else {
        e.think = Some(locateCamera);
        e.nextthink = time.wrapping_add(100);
    }
}

/*QUAKED misc_portal_camera (0 0 1) (-8 -8 -8) (8 8 8) slowrotate fastrotate noswing
The target for a misc_portal_director.  You can set either angles or target another entity to determine the direction of view.
"roll" an angle modifier to orient the camera around the target vector;
*/
pub fn SP_misc_portal_camera(ent: EntNum, g: &mut Game) {
    let mut roll: f32 = 0.0;

    let e = &mut g.ents[ent];
    VectorClear(&mut e.r.mins);
    VectorClear(&mut e.r.maxs);
    trap_LinkEntity(e);

    G_SpawnFloat(c"roll", c"0", &mut roll, g);

    g.ents[ent].s.clientNum = c_ftoi(roll / 360.0 * 256.0);
}

/*
======================================================================

  SHOOTERS

======================================================================
*/

pub fn Use_Shooter(ent: EntNum, _other: EntNum, _activator: Option<EntNum>, g: &mut Game) {
    let mut dir: vec3_t = [0.0; 3];
    let mut deg: f32;
    let mut up: vec3_t = [0.0; 3];
    let mut right: vec3_t = [0.0; 3];

    // see if we have a target
    if let Some(enemy) = g.ents[ent].enemy.get() {
        VectorSubtract(&g.ents[enemy].r.currentOrigin, &g.ents[ent].s.origin, &mut dir);
        VectorNormalize(&mut dir);
    } else {
        VectorCopy(&g.ents[ent].movedir, &mut dir);
    }

    // randomize a bit
    PerpendicularVector(&mut up, &dir);
    CrossProduct(&up, &dir, &mut right);

    deg = crandom() * g.ents[ent].random;
    let d = dir;
    VectorMA(&d, deg, &up, &mut dir);

    deg = crandom() * g.ents[ent].random;
    let d = dir;
    VectorMA(&d, deg, &right, &mut dir);

    VectorNormalize(&mut dir);

    let origin = g.ents[ent].s.origin;
    match g.ents[ent].s.weapon {
        WP_GRENADE_LAUNCHER => {
            fire_grenade(ent, &origin, &dir, g);
        }
        WP_ROCKET_LAUNCHER => {
            fire_rocket(ent, &origin, &dir, g);
        }
        WP_PLASMAGUN => {
            fire_plasma(ent, &origin, &dir, g);
        }
        _ => {}
    }

    G_AddEvent(ent, EV_FIRE_WEAPON, 0, g);
}

fn InitShooter_Finish(ent: EntNum, g: &mut Game) {
    let target = g.ents[ent].target;
    let enemy = G_PickTarget(target, g);
    g.ents[ent].enemy = EntIdx::of(enemy);
    g.ents[ent].think = None;
    g.ents[ent].nextthink = 0;
}

pub fn InitShooter(ent: EntNum, weapon: c_int, g: &mut Game) {
    g.ents[ent].use_ = Some(Use_Shooter);
    g.ents[ent].s.weapon = weapon;

    RegisterItem(BG_FindItemForWeapon(weapon), g);

    let time = g.level.time;
    let e = &mut g.ents[ent];
    G_SetMovedir(&mut e.s.angles, &mut e.movedir);

    if e.random == 0.0 {
        e.random = 1.0;
    }
    e.random = sin(M_PI as f32 * e.random / 180.0);
    // target might be a moving object, so we can't set movedir for it
    if e.target.is_some() {
        e.think = Some(InitShooter_Finish);
        e.nextthink = time.wrapping_add(500);
    }
    trap_LinkEntity(e);
}

/*QUAKED shooter_rocket (1 0 0) (-16 -16 -16) (16 16 16)
Fires at either the target or the current direction.
"random" the number of degrees of deviance from the taget. (1.0 default)
*/
pub fn SP_shooter_rocket(ent: EntNum, g: &mut Game) {
    InitShooter(ent, WP_ROCKET_LAUNCHER, g);
}

/*QUAKED shooter_plasma (1 0 0) (-16 -16 -16) (16 16 16)
Fires at either the target or the current direction.
"random" is the number of degrees of deviance from the taget. (1.0 default)
*/
pub fn SP_shooter_plasma(ent: EntNum, g: &mut Game) {
    InitShooter(ent, WP_PLASMAGUN, g);
}

/*QUAKED shooter_grenade (1 0 0) (-16 -16 -16) (16 16 16)
Fires at either the target or the current direction.
"random" is the number of degrees of deviance from the taget. (1.0 default)
*/
pub fn SP_shooter_grenade(ent: EntNum, g: &mut Game) {
    InitShooter(ent, WP_GRENADE_LAUNCHER, g);
}

#[cfg(missionpack)]
fn PortalDie(self_: EntNum, _inflictor: EntNum, _attacker: EntNum, _damage: c_int, _mod_: c_int, g: &mut Game) {
    G_FreeEntity(self_, g);
    //FIXME do something more interesting
}

#[cfg(missionpack)]
pub fn DropPortalDestination(player: EntNum, g: &mut Game) {
    let mut snapped: vec3_t = [0.0; 3];

    // create the portal destination
    let ent = G_Spawn(g);
    g.ents[ent].s.modelindex = G_ModelIndex(c"models/powerups/teleporter/tele_exit.md3");

    VectorCopy(&g.ents[player].s.pos.trBase, &mut snapped);
    SnapVector(&mut snapped);
    G_SetOrigin(ent, &snapped, g);
    let (mins, maxs) = (g.ents[player].r.mins, g.ents[player].r.maxs);
    VectorCopy(&mins, &mut g.ents[ent].r.mins);
    VectorCopy(&maxs, &mut g.ents[ent].r.maxs);

    g.ents[ent].classname = Some(c"hi_portal destination");
    g.ents[ent].s.pos.trType = TR_STATIONARY;

    g.ents[ent].r.contents = CONTENTS_CORPSE;
    g.ents[ent].takedamage = qtrue;
    g.ents[ent].health = 200;
    g.ents[ent].die = Some(PortalDie);

    let angles = g.ents[player].s.apos.trBase;
    VectorCopy(&angles, &mut g.ents[ent].s.angles);

    g.ents[ent].think = Some(G_FreeEntity);
    g.ents[ent].nextthink = g.level.time.wrapping_add(2 * 60 * 1000);

    trap_LinkEntity(&mut g.ents[ent]);

    let client = g.ents[player].client.n();
    g.level.portalSequence = g.level.portalSequence.wrapping_add(1);
    g.clients[client].portalID = g.level.portalSequence;
    g.ents[ent].count = g.clients[client].portalID;

    // give the item back so they can drop the source now
    g.clients[client].ps.stats[STAT_HOLDABLE_ITEM as usize] = BG_FindItem(c"Portal").unwrap() as c_int;
}

#[cfg(missionpack)]
fn PortalTouch(self_: EntNum, other: EntNum, _trace: Option<&trace_t>, g: &mut Game) {
    // see if we will even let other try to use it
    if g.ents[other].health <= 0 {
        return;
    }
    let Some(client) = g.ents[other].client.get() else {
        return;
    };
    //	if( other->client->ps.persistant[PERS_TEAM] != self->spawnflags ) {
    //		return;
    //	}

    if g.clients[client].ps.powerups[PW_NEUTRALFLAG as usize] != 0 {
        // only happens in One Flag CTF
        Drop_Item(other, BG_FindItemForPowerup(PW_NEUTRALFLAG).unwrap(), 0.0, g);
        g.clients[client].ps.powerups[PW_NEUTRALFLAG as usize] = 0;
    } else if g.clients[client].ps.powerups[PW_REDFLAG as usize] != 0 {
        // only happens in standard CTF
        Drop_Item(other, BG_FindItemForPowerup(PW_REDFLAG).unwrap(), 0.0, g);
        g.clients[client].ps.powerups[PW_REDFLAG as usize] = 0;
    } else if g.clients[client].ps.powerups[PW_BLUEFLAG as usize] != 0 {
        // only happens in standard CTF
        Drop_Item(other, BG_FindItemForPowerup(PW_BLUEFLAG).unwrap(), 0.0, g);
        g.clients[client].ps.powerups[PW_BLUEFLAG as usize] = 0;
    }

    // find the destination
    let mut destination = None;
    loop {
        destination = G_Find(destination, |e| e.classname, c"hi_portal destination", g);
        let Some(d) = destination else {
            break;
        };
        if g.ents[d].count == g.ents[self_].count {
            break;
        }
    }

    // if there is not one, die!
    let Some(destination) = destination else {
        let pos1 = g.ents[self_].pos1;
        if pos1[0] != 0.0 || pos1[1] != 0.0 || pos1[2] != 0.0 {
            let angles = g.ents[self_].s.angles;
            TeleportPlayer(other, &pos1, &angles, g);
        }
        G_Damage(other, Some(other), Some(other), None, None, 100000, DAMAGE_NO_PROTECTION, MOD_TELEFRAG, g);
        return;
    };

    let origin = g.ents[destination].s.pos.trBase;
    let angles = g.ents[destination].s.angles;
    TeleportPlayer(other, &origin, &angles, g);
}

#[cfg(missionpack)]
fn PortalEnable(self_: EntNum, g: &mut Game) {
    g.ents[self_].touch = Some(PortalTouch);
    g.ents[self_].think = Some(G_FreeEntity);
    g.ents[self_].nextthink = g.level.time.wrapping_add(2 * 60 * 1000);
}

#[cfg(missionpack)]
pub fn DropPortalSource(player: EntNum, g: &mut Game) {
    let mut snapped: vec3_t = [0.0; 3];

    // create the portal source
    let ent = G_Spawn(g);
    g.ents[ent].s.modelindex = G_ModelIndex(c"models/powerups/teleporter/tele_enter.md3");

    VectorCopy(&g.ents[player].s.pos.trBase, &mut snapped);
    SnapVector(&mut snapped);
    G_SetOrigin(ent, &snapped, g);
    let (mins, maxs) = (g.ents[player].r.mins, g.ents[player].r.maxs);
    VectorCopy(&mins, &mut g.ents[ent].r.mins);
    VectorCopy(&maxs, &mut g.ents[ent].r.maxs);

    g.ents[ent].classname = Some(c"hi_portal source");
    g.ents[ent].s.pos.trType = TR_STATIONARY;

    g.ents[ent].r.contents = CONTENTS_CORPSE | CONTENTS_TRIGGER;
    g.ents[ent].takedamage = qtrue;
    g.ents[ent].health = 200;
    g.ents[ent].die = Some(PortalDie);

    trap_LinkEntity(&mut g.ents[ent]);

    let client = g.ents[player].client.n();
    g.ents[ent].count = g.clients[client].portalID;
    g.clients[client].portalID = 0;

    //	ent->spawnflags = player->client->ps.persistant[PERS_TEAM];

    g.ents[ent].nextthink = g.level.time.wrapping_add(1000);
    g.ents[ent].think = Some(PortalEnable);

    // find the destination
    let mut destination = None;
    loop {
        destination = G_Find(destination, |e| e.classname, c"hi_portal destination", g);
        let Some(d) = destination else {
            break;
        };
        if g.ents[d].count == g.ents[ent].count {
            let origin = g.ents[d].s.pos.trBase;
            VectorCopy(&origin, &mut g.ents[ent].pos1);
            break;
        }
    }
}
