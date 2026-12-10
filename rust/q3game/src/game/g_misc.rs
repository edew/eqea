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
pub unsafe fn SP_info_camp(self_: *mut gentity_t, _g: &mut Game) {
    G_SetOrigin(self_, (*self_).s.origin.as_mut_ptr());
}

/*QUAKED info_null (0 0.5 0) (-4 -4 -4) (4 4 4)
Used as a positional target for calculations in the utilities (spotlights, etc), but removed during gameplay.
*/
pub unsafe fn SP_info_null(self_: *mut gentity_t, g: &mut Game) {
    G_FreeEntity(self_, g);
}

/*QUAKED info_notnull (0 0.5 0) (-4 -4 -4) (4 4 4)
Used as a positional target for in-game calculation, like jumppad targets.
target_position does the same thing
*/
pub unsafe fn SP_info_notnull(self_: *mut gentity_t, _g: &mut Game) {
    G_SetOrigin(self_, (*self_).s.origin.as_mut_ptr());
}

/*QUAKED light (0 1 0) (-8 -8 -8) (8 8 8) linear
Non-displayed light.
"light" overrides the default 300 intensity.
Linear checbox gives linear falloff instead of inverse square
Lights pointed at a target will be spotlights.
"radius" overrides the default 64 unit radius of a spotlight at the target point.
*/
pub unsafe fn SP_light(self_: *mut gentity_t, g: &mut Game) {
    G_FreeEntity(self_, g);
}

/*
=================================================================================

TELEPORTERS

=================================================================================
*/

pub unsafe fn TeleportPlayer(player: *mut gentity_t, origin: *mut vec_t, angles: *mut vec_t, g: &mut Game) {
    let mut tent: *mut gentity_t;
    let client = (*player).client;

    // use temp events at source and destination to prevent the effect
    // from getting dropped by a second player event
    if (*client).sess.sessionTeam != TEAM_SPECTATOR {
        tent = G_TempEntity((*client).ps.origin.as_mut_ptr(), EV_PLAYER_TELEPORT_OUT, g);
        (*tent).s.clientNum = (*player).s.clientNum;

        tent = G_TempEntity(origin, EV_PLAYER_TELEPORT_IN, g);
        (*tent).s.clientNum = (*player).s.clientNum;
    }

    // unlink to make sure it can't possibly interfere with G_KillBox
    trap_UnlinkEntity(&mut *player);

    VectorCopy(origin, (*client).ps.origin.as_mut_ptr());
    (*client).ps.origin[2] += 1.0;

    // spit the player out
    AngleVectors(angles, (*client).ps.velocity.as_mut_ptr(), null_mut(), null_mut());
    let velocity = (*client).ps.velocity.as_mut_ptr();
    VectorScale(velocity, 400.0, velocity);
    (*client).ps.pm_time = 160; // hold time
    (*client).ps.pm_flags |= PMF_TIME_KNOCKBACK;

    // toggle the teleport bit so the client knows to not lerp
    (*client).ps.eFlags ^= EF_TELEPORT_BIT;

    // set angles
    SetClientViewAngle(player, angles);

    // kill anything at the destination
    if (*client).sess.sessionTeam != TEAM_SPECTATOR {
        G_KillBox(player, g);
    }

    // save results of pmove
    BG_PlayerStateToEntityState(&mut (*client).ps, &mut (*player).s, qtrue);

    // use the precise origin for linking
    VectorCopy((*client).ps.origin.as_ptr(), (*player).r.currentOrigin.as_mut_ptr());

    if (*client).sess.sessionTeam != TEAM_SPECTATOR {
        trap_LinkEntity(&mut *player);
    }
}

/*QUAKED misc_teleporter_dest (1 0 0) (-32 -32 -24) (32 32 -16)
Point teleporters at these.
Now that we don't have teleport destination pads, this is just
an info_notnull
*/
pub unsafe fn SP_misc_teleporter_dest(_ent: *mut gentity_t, _g: &mut Game) {}

//===========================================================

/*QUAKED misc_model (1 0 0) (-16 -16 -16) (16 16 16)
"model"		arbitrary .md3 file to display
*/
pub unsafe fn SP_misc_model(ent: *mut gentity_t, g: &mut Game) {
    // (the C keeps a disabled version under #if 0 that links the model)
    G_FreeEntity(ent, g);
}

//===========================================================

pub unsafe fn locateCamera(ent: *mut gentity_t, g: &mut Game) {
    let mut dir: vec3_t = [0.0; 3];
    let target: *mut gentity_t;
    let owner: *mut gentity_t;

    owner = G_PickTarget((*ent).target, g);
    if owner.is_null() {
        g_printf!(c!("Couldn't find target for misc_partal_surface\n"));
        G_FreeEntity(ent, g);
        return;
    }
    (*ent).r.ownerNum = (*owner).s.number;

    // frame holds the rotate speed
    if ((*owner).spawnflags & 1) != 0 {
        (*ent).s.frame = 25;
    } else if ((*owner).spawnflags & 2) != 0 {
        (*ent).s.frame = 75;
    }

    // swing camera ?
    if ((*owner).spawnflags & 4) != 0 {
        // set to 0 for no rotation at all
        (*ent).s.powerups = 0;
    } else {
        (*ent).s.powerups = 1;
    }

    // clientNum holds the rotate offset
    (*ent).s.clientNum = (*owner).s.clientNum;

    VectorCopy((*owner).s.origin.as_ptr(), (*ent).s.origin2.as_mut_ptr());

    // see if the portal_camera has a target
    target = G_PickTarget((*owner).target, g);
    if !target.is_null() {
        VectorSubtract((*target).s.origin.as_ptr(), (*owner).s.origin.as_ptr(), dir.as_mut_ptr());
        VectorNormalize(dir.as_mut_ptr());
    } else {
        G_SetMovedir((*owner).s.angles.as_mut_ptr(), dir.as_mut_ptr());
    }

    (*ent).s.eventParm = DirToByte(dir.as_mut_ptr());
}

/*QUAKED misc_portal_surface (0 0 1) (-8 -8 -8) (8 8 8)
The portal surface nearest this entity will show a view from the targeted misc_portal_camera, or a mirror view if untargeted.
This must be within 64 world units of the surface!
*/
pub unsafe fn SP_misc_portal_surface(ent: *mut gentity_t, g: &mut Game) {
    VectorClear((*ent).r.mins.as_mut_ptr());
    VectorClear((*ent).r.maxs.as_mut_ptr());
    trap_LinkEntity(&mut *ent);

    (*ent).r.svFlags = SVF_PORTAL;
    (*ent).s.eType = ET_PORTAL;

    if (*ent).target.is_null() {
        VectorCopy((*ent).s.origin.as_ptr(), (*ent).s.origin2.as_mut_ptr());
    } else {
        (*ent).think = Some(locateCamera);
        (*ent).nextthink = g.level.time.wrapping_add(100);
    }
}

/*QUAKED misc_portal_camera (0 0 1) (-8 -8 -8) (8 8 8) slowrotate fastrotate noswing
The target for a misc_portal_director.  You can set either angles or target another entity to determine the direction of view.
"roll" an angle modifier to orient the camera around the target vector;
*/
pub unsafe fn SP_misc_portal_camera(ent: *mut gentity_t, g: &mut Game) {
    let mut roll: f32 = 0.0;

    VectorClear((*ent).r.mins.as_mut_ptr());
    VectorClear((*ent).r.maxs.as_mut_ptr());
    trap_LinkEntity(&mut *ent);

    G_SpawnFloat(c!("roll"), c!("0"), &mut roll, g);

    (*ent).s.clientNum = c_dtoi(roll as f64 / 360.0 * 256.0);
}

/*
======================================================================

  SHOOTERS

======================================================================
*/

pub unsafe fn Use_Shooter(ent: *mut gentity_t, _other: *mut gentity_t, _activator: *mut gentity_t, g: &mut Game) {
    let mut dir: vec3_t = [0.0; 3];
    let mut deg: f32;
    let mut up: vec3_t = [0.0; 3];
    let mut right: vec3_t = [0.0; 3];

    // see if we have a target
    if !(*ent).enemy.ptr().is_null() {
        VectorSubtract((*(*ent).enemy.ptr()).r.currentOrigin.as_ptr(), (*ent).s.origin.as_ptr(), dir.as_mut_ptr());
        VectorNormalize(dir.as_mut_ptr());
    } else {
        VectorCopy((*ent).movedir.as_ptr(), dir.as_mut_ptr());
    }

    // randomize a bit
    PerpendicularVector(up.as_mut_ptr(), dir.as_ptr());
    CrossProduct(up.as_ptr(), dir.as_ptr(), right.as_mut_ptr());

    deg = (crandom() * (*ent).random as f64) as f32;
    VectorMA(dir.as_ptr(), deg, up.as_ptr(), dir.as_mut_ptr());

    deg = (crandom() * (*ent).random as f64) as f32;
    VectorMA(dir.as_ptr(), deg, right.as_ptr(), dir.as_mut_ptr());

    VectorNormalize(dir.as_mut_ptr());

    match (*ent).s.weapon {
        WP_GRENADE_LAUNCHER => {
            fire_grenade(ent, (*ent).s.origin.as_mut_ptr(), dir.as_mut_ptr(), g);
        }
        WP_ROCKET_LAUNCHER => {
            fire_rocket(ent, (*ent).s.origin.as_mut_ptr(), dir.as_mut_ptr(), g);
        }
        WP_PLASMAGUN => {
            fire_plasma(ent, (*ent).s.origin.as_mut_ptr(), dir.as_mut_ptr(), g);
        }
        _ => {}
    }

    G_AddEvent(ent, EV_FIRE_WEAPON, 0, g);
}

unsafe fn InitShooter_Finish(ent: *mut gentity_t, g: &mut Game) {
    (*ent).enemy = EntIdx::of(G_PickTarget((*ent).target, g));
    (*ent).think = None;
    (*ent).nextthink = 0;
}

pub unsafe fn InitShooter(ent: *mut gentity_t, weapon: c_int, g: &mut Game) {
    (*ent).use_ = Some(Use_Shooter);
    (*ent).s.weapon = weapon;

    RegisterItem(BG_FindItemForWeapon(weapon), g);

    G_SetMovedir((*ent).s.angles.as_mut_ptr(), (*ent).movedir.as_mut_ptr());

    if (*ent).random == 0.0 {
        (*ent).random = 1.0;
    }
    (*ent).random = (M_PI * (*ent).random as f64 / 180.0).sin() as f32;
    // target might be a moving object, so we can't set movedir for it
    if !(*ent).target.is_null() {
        (*ent).think = Some(InitShooter_Finish);
        (*ent).nextthink = g.level.time.wrapping_add(500);
    }
    trap_LinkEntity(&mut *ent);
}

/*QUAKED shooter_rocket (1 0 0) (-16 -16 -16) (16 16 16)
Fires at either the target or the current direction.
"random" the number of degrees of deviance from the taget. (1.0 default)
*/
pub unsafe fn SP_shooter_rocket(ent: *mut gentity_t, g: &mut Game) {
    InitShooter(ent, WP_ROCKET_LAUNCHER, g);
}

/*QUAKED shooter_plasma (1 0 0) (-16 -16 -16) (16 16 16)
Fires at either the target or the current direction.
"random" is the number of degrees of deviance from the taget. (1.0 default)
*/
pub unsafe fn SP_shooter_plasma(ent: *mut gentity_t, g: &mut Game) {
    InitShooter(ent, WP_PLASMAGUN, g);
}

/*QUAKED shooter_grenade (1 0 0) (-16 -16 -16) (16 16 16)
Fires at either the target or the current direction.
"random" is the number of degrees of deviance from the taget. (1.0 default)
*/
pub unsafe fn SP_shooter_grenade(ent: *mut gentity_t, g: &mut Game) {
    InitShooter(ent, WP_GRENADE_LAUNCHER, g);
}

#[cfg(missionpack)]
unsafe fn PortalDie(
    self_: *mut gentity_t,
    _inflictor: *mut gentity_t,
    _attacker: *mut gentity_t,
    _damage: c_int,
    _mod_: c_int,
    g: &mut Game,
) {
    G_FreeEntity(self_, g);
    //FIXME do something more interesting
}

#[cfg(missionpack)]
pub unsafe fn DropPortalDestination(player: *mut gentity_t, g: &mut Game) {
    let ent: *mut gentity_t;
    let mut snapped: vec3_t = [0.0; 3];

    // create the portal destination
    ent = G_Spawn(g);
    (*ent).s.modelindex = G_ModelIndex(c!("models/powerups/teleporter/tele_exit.md3") as *mut c_char);

    VectorCopy((*player).s.pos.trBase.as_ptr(), snapped.as_mut_ptr());
    SnapVector(snapped.as_mut_ptr());
    G_SetOrigin(ent, snapped.as_mut_ptr());
    VectorCopy((*player).r.mins.as_ptr(), (*ent).r.mins.as_mut_ptr());
    VectorCopy((*player).r.maxs.as_ptr(), (*ent).r.maxs.as_mut_ptr());

    (*ent).classname = c!("hi_portal destination") as *mut c_char;
    (*ent).s.pos.trType = TR_STATIONARY;

    (*ent).r.contents = CONTENTS_CORPSE;
    (*ent).takedamage = qtrue;
    (*ent).health = 200;
    (*ent).die = Some(PortalDie);

    VectorCopy((*player).s.apos.trBase.as_ptr(), (*ent).s.angles.as_mut_ptr());

    (*ent).think = Some(G_FreeEntity);
    (*ent).nextthink = g.level.time.wrapping_add(2 * 60 * 1000);

    trap_LinkEntity(&mut *ent);

    g.level.portalSequence = g.level.portalSequence.wrapping_add(1);
    (*(*player).client).portalID = g.level.portalSequence;
    (*ent).count = (*(*player).client).portalID;

    // give the item back so they can drop the source now
    (*(*player).client).ps.stats[STAT_HOLDABLE_ITEM as usize] =
        BG_FindItem(c!("Portal")).offset_from(addr_of_mut!(bg_itemlist) as *mut gitem_t) as c_int;
}

#[cfg(missionpack)]
unsafe fn PortalTouch(self_: *mut gentity_t, other: *mut gentity_t, _trace: *mut trace_t, g: &mut Game) {
    let mut destination: *mut gentity_t;

    // see if we will even let other try to use it
    if (*other).health <= 0 {
        return;
    }
    if (*other).client.is_null() {
        return;
    }
    //	if( other->client->ps.persistant[PERS_TEAM] != self->spawnflags ) {
    //		return;
    //	}

    if (*(*other).client).ps.powerups[PW_NEUTRALFLAG as usize] != 0 {
        // only happens in One Flag CTF
        Drop_Item(other, BG_FindItemForPowerup(PW_NEUTRALFLAG), 0.0, g);
        (*(*other).client).ps.powerups[PW_NEUTRALFLAG as usize] = 0;
    } else if (*(*other).client).ps.powerups[PW_REDFLAG as usize] != 0 {
        // only happens in standard CTF
        Drop_Item(other, BG_FindItemForPowerup(PW_REDFLAG), 0.0, g);
        (*(*other).client).ps.powerups[PW_REDFLAG as usize] = 0;
    } else if (*(*other).client).ps.powerups[PW_BLUEFLAG as usize] != 0 {
        // only happens in standard CTF
        Drop_Item(other, BG_FindItemForPowerup(PW_BLUEFLAG), 0.0, g);
        (*(*other).client).ps.powerups[PW_BLUEFLAG as usize] = 0;
    }

    // find the destination
    destination = null_mut();
    loop {
        destination =
            G_Find(destination, core::mem::offset_of!(gentity_t, classname) as c_int, c!("hi_portal destination"), g);
        if destination.is_null() {
            break;
        }
        if (*destination).count == (*self_).count {
            break;
        }
    }

    // if there is not one, die!
    if destination.is_null() {
        if (*self_).pos1[0] != 0.0 || (*self_).pos1[1] != 0.0 || (*self_).pos1[2] != 0.0 {
            TeleportPlayer(other, (*self_).pos1.as_mut_ptr(), (*self_).s.angles.as_mut_ptr(), g);
        }
        G_Damage(other, other, other, null_mut(), null_mut(), 100000, DAMAGE_NO_PROTECTION, MOD_TELEFRAG, g);
        return;
    }

    TeleportPlayer(other, (*destination).s.pos.trBase.as_mut_ptr(), (*destination).s.angles.as_mut_ptr(), g);
}

#[cfg(missionpack)]
unsafe fn PortalEnable(self_: *mut gentity_t, g: &mut Game) {
    (*self_).touch = Some(PortalTouch);
    (*self_).think = Some(G_FreeEntity);
    (*self_).nextthink = g.level.time.wrapping_add(2 * 60 * 1000);
}

#[cfg(missionpack)]
pub unsafe fn DropPortalSource(player: *mut gentity_t, g: &mut Game) {
    let ent: *mut gentity_t;
    let mut destination: *mut gentity_t;
    let mut snapped: vec3_t = [0.0; 3];

    // create the portal source
    ent = G_Spawn(g);
    (*ent).s.modelindex = G_ModelIndex(c!("models/powerups/teleporter/tele_enter.md3") as *mut c_char);

    VectorCopy((*player).s.pos.trBase.as_ptr(), snapped.as_mut_ptr());
    SnapVector(snapped.as_mut_ptr());
    G_SetOrigin(ent, snapped.as_mut_ptr());
    VectorCopy((*player).r.mins.as_ptr(), (*ent).r.mins.as_mut_ptr());
    VectorCopy((*player).r.maxs.as_ptr(), (*ent).r.maxs.as_mut_ptr());

    (*ent).classname = c!("hi_portal source") as *mut c_char;
    (*ent).s.pos.trType = TR_STATIONARY;

    (*ent).r.contents = CONTENTS_CORPSE | CONTENTS_TRIGGER;
    (*ent).takedamage = qtrue;
    (*ent).health = 200;
    (*ent).die = Some(PortalDie);

    trap_LinkEntity(&mut *ent);

    (*ent).count = (*(*player).client).portalID;
    (*(*player).client).portalID = 0;

    //	ent->spawnflags = player->client->ps.persistant[PERS_TEAM];

    (*ent).nextthink = g.level.time.wrapping_add(1000);
    (*ent).think = Some(PortalEnable);

    // find the destination
    destination = null_mut();
    loop {
        destination =
            G_Find(destination, core::mem::offset_of!(gentity_t, classname) as c_int, c!("hi_portal destination"), g);
        if destination.is_null() {
            break;
        }
        if (*destination).count == (*ent).count {
            VectorCopy((*destination).s.pos.trBase.as_ptr(), (*ent).pos1.as_mut_ptr());
            break;
        }
    }
}
