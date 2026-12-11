//! g_trigger.c: brush triggers. trigger_multiple and trigger_always, jump
//! pads (trigger_push, target_push and AimAtTarget, which computes the
//! launch velocity), teleporters, trigger_hurt and func_timer.
//!
//! Found in the C: nothing undefined.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub unsafe extern "C-unwind" fn InitTrigger(self_: *mut gentity_t) {
    if VectorCompare((*self_).s.angles.as_ptr(), addr_of!(vec3_origin) as *const vec_t) == 0 {
        G_SetMovedir((*self_).s.angles.as_mut_ptr(), (*self_).movedir.as_mut_ptr());
    }

    trap_SetBrushModel(&mut *self_, ocs((*self_).model));
    (*self_).r.contents = CONTENTS_TRIGGER; // replaces the -1 from trap_SetBrushModel
    (*self_).r.svFlags = SVF_NOCLIENT;
}

// the wait time has passed, so set back up for another activation
pub unsafe fn multi_wait(ent: *mut gentity_t, _g: &mut Game) {
    (*ent).nextthink = 0;
}

// the trigger was just activated
// ent->activator should be set to the activator so it can be held through a delay
// so wait for the delay time before firing
pub unsafe fn multi_trigger(ent: *mut gentity_t, activator: *mut gentity_t, g: &mut Game) {
    (*ent).activator = EntIdx::of(activator);
    if (*ent).nextthink != 0 {
        return; // can't retrigger until the wait is over
    }

    if !(*activator).client.is_null() {
        if ((*ent).spawnflags & 1) != 0 && (*(*activator).client).sess.sessionTeam != TEAM_RED {
            return;
        }
        if ((*ent).spawnflags & 2) != 0 && (*(*activator).client).sess.sessionTeam != TEAM_BLUE {
            return;
        }
    }

    G_UseTargets(ent, (*ent).activator.ptr(), g);

    if (*ent).wait > 0.0 {
        (*ent).think = Some(multi_wait);
        // level.time + ( ent->wait + ent->random * crandom() ) * 1000, in double
        (*ent).nextthink =
            c_dtoi(g.level.time as f64 + ((*ent).wait as f64 + (*ent).random as f64 * crandom()) * 1000.0);
    } else {
        // we can't just remove (self) here, because this is a touch function
        // called while looping through area links...
        (*ent).touch = None;
        (*ent).nextthink = g.level.time.wrapping_add(FRAMETIME);
        (*ent).think = Some(G_FreeEntity);
    }
}

pub unsafe fn Use_Multi(ent: *mut gentity_t, _other: *mut gentity_t, activator: *mut gentity_t, g: &mut Game) {
    multi_trigger(ent, activator, g);
}

pub unsafe fn Touch_Multi(self_: *mut gentity_t, other: *mut gentity_t, _trace: *mut trace_t, g: &mut Game) {
    if (*other).client.is_null() {
        return;
    }
    multi_trigger(self_, other, g);
}

/*QUAKED trigger_multiple (.5 .5 .5) ?
"wait" : Seconds between triggerings, 0.5 default, -1 = one time only.
"random"	wait variance, default is 0
Variable sized repeatable trigger.  Must be targeted at one or more entities.
so, the basic time between firing is a random time between
(wait - random) and (wait + random)
*/
pub unsafe fn SP_trigger_multiple(ent: *mut gentity_t, g: &mut Game) {
    G_SpawnFloat(c!("wait"), c!("0.5"), &mut (*ent).wait, g);
    G_SpawnFloat(c!("random"), c!("0"), &mut (*ent).random, g);

    if (*ent).random >= (*ent).wait && (*ent).wait >= 0.0 {
        (*ent).random = (*ent).wait - FRAMETIME as f32;
        g_printf!(c!("trigger_multiple has random >= wait\n"));
    }

    (*ent).touch = Some(Touch_Multi);
    (*ent).use_ = Some(Use_Multi);

    InitTrigger(ent);
    trap_LinkEntity(&mut *ent);
}

/*
==============================================================================

trigger_always

==============================================================================
*/

pub unsafe fn trigger_always_think(ent: *mut gentity_t, g: &mut Game) {
    G_UseTargets(ent, ent, g);
    G_FreeEntity(ent, g);
}

/*QUAKED trigger_always (.5 .5 .5) (-8 -8 -8) (8 8 8)
This trigger will always fire.  It is activated by the world.
*/
pub unsafe fn SP_trigger_always(ent: *mut gentity_t, g: &mut Game) {
    // we must have some delay to make sure our use targets are present
    (*ent).nextthink = g.level.time.wrapping_add(300);
    (*ent).think = Some(trigger_always_think);
}

/*
==============================================================================

trigger_push

==============================================================================
*/

pub unsafe fn trigger_push_touch(self_: *mut gentity_t, other: *mut gentity_t, _trace: *mut trace_t, _g: &mut Game) {
    if (*other).client.is_null() {
        return;
    }

    BG_TouchJumpPad(&mut (*(*other).client).ps, &mut (*self_).s);
}

/*
=================
AimAtTarget

Calculate origin2 so the target apogee will be hit
=================
*/
pub unsafe fn AimAtTarget(self_: *mut gentity_t, g: &mut Game) {
    let ent: *mut gentity_t;
    let mut origin: vec3_t = [0.0; 3];
    let height: f32;
    let gravity: f32;
    let time: f32;
    let forward: f32;
    let dist: f32;

    VectorAdd((*self_).r.absmin.as_ptr(), (*self_).r.absmax.as_ptr(), origin.as_mut_ptr());
    // VectorScale with a double 0.5
    for i in 0..3 {
        origin[i] = (origin[i] as f64 * 0.5) as f32;
    }

    ent = G_PickTarget((*self_).target, g);
    if ent.is_null() {
        G_FreeEntity(self_, g);
        return;
    }

    height = (*ent).s.origin[2] - origin[2];
    gravity = g.cv.g_gravity.value;
    time = (height as f64 / (0.5 * gravity as f64)).sqrt() as f32;
    if time == 0.0 {
        G_FreeEntity(self_, g);
        return;
    }

    // set s.origin2 to the push velocity
    VectorSubtract((*ent).s.origin.as_ptr(), origin.as_ptr(), (*self_).s.origin2.as_mut_ptr());
    (*self_).s.origin2[2] = 0.0;
    dist = VectorNormalize((*self_).s.origin2.as_mut_ptr());

    forward = dist / time;
    let origin2 = (*self_).s.origin2.as_mut_ptr();
    VectorScale(origin2, forward, origin2);

    (*self_).s.origin2[2] = time * gravity;
}

/*QUAKED trigger_push (.5 .5 .5) ?
Must point at a target_position, which will be the apex of the leap.
This will be client side predicted, unlike target_push
*/
pub unsafe fn SP_trigger_push(self_: *mut gentity_t, g: &mut Game) {
    InitTrigger(self_);

    // unlike other triggers, we need to send this one to the client
    (*self_).r.svFlags &= !SVF_NOCLIENT;

    // make sure the client precaches this sound
    G_SoundIndex(c!("sound/world/jumppad.wav") as *mut c_char);

    (*self_).s.eType = ET_PUSH_TRIGGER;
    (*self_).touch = Some(trigger_push_touch);
    (*self_).think = Some(AimAtTarget);
    (*self_).nextthink = g.level.time.wrapping_add(FRAMETIME);
    trap_LinkEntity(&mut *self_);
}

pub unsafe fn Use_target_push(self_: *mut gentity_t, _other: *mut gentity_t, activator: *mut gentity_t, g: &mut Game) {
    if (*activator).client.is_null() {
        return;
    }

    if (*(*activator).client).ps.pm_type != PM_NORMAL {
        return;
    }
    if (*(*activator).client).ps.powerups[PW_FLIGHT as usize] != 0 {
        return;
    }

    VectorCopy((*self_).s.origin2.as_ptr(), (*(*activator).client).ps.velocity.as_mut_ptr());

    // play fly sound every 1.5 seconds
    if (*activator).fly_sound_debounce_time < g.level.time {
        (*activator).fly_sound_debounce_time = g.level.time.wrapping_add(1500);
        G_Sound(activator, CHAN_AUTO as c_int, (*self_).noise_index, g);
    }
}

/*QUAKED target_push (.5 .5 .5) (-8 -8 -8) (8 8 8) bouncepad
Pushes the activator in the direction.of angle, or towards a target apex.
"speed"		defaults to 1000
if "bouncepad", play bounce noise instead of windfly
*/
pub unsafe fn SP_target_push(self_: *mut gentity_t, g: &mut Game) {
    if (*self_).speed == 0.0 {
        (*self_).speed = 1000.0;
    }
    G_SetMovedir((*self_).s.angles.as_mut_ptr(), (*self_).s.origin2.as_mut_ptr());
    let origin2 = (*self_).s.origin2.as_mut_ptr();
    VectorScale(origin2, (*self_).speed, origin2);

    if ((*self_).spawnflags & 1) != 0 {
        (*self_).noise_index = G_SoundIndex(c!("sound/world/jumppad.wav") as *mut c_char);
    } else {
        (*self_).noise_index = G_SoundIndex(c!("sound/misc/windfly.wav") as *mut c_char);
    }
    if !(*self_).target.is_null() {
        VectorCopy((*self_).s.origin.as_ptr(), (*self_).r.absmin.as_mut_ptr());
        VectorCopy((*self_).s.origin.as_ptr(), (*self_).r.absmax.as_mut_ptr());
        (*self_).think = Some(AimAtTarget);
        (*self_).nextthink = g.level.time.wrapping_add(FRAMETIME);
    }
    (*self_).use_ = Some(Use_target_push);
}

/*
==============================================================================

trigger_teleport

==============================================================================
*/

pub unsafe fn trigger_teleporter_touch(
    self_: *mut gentity_t,
    other: *mut gentity_t,
    _trace: *mut trace_t,
    g: &mut Game,
) {
    let dest: *mut gentity_t;

    if (*other).client.is_null() {
        return;
    }
    if (*(*other).client).ps.pm_type == PM_DEAD {
        return;
    }
    // Spectators only?
    if ((*self_).spawnflags & 1) != 0 && (*(*other).client).sess.sessionTeam != TEAM_SPECTATOR {
        return;
    }

    dest = G_PickTarget((*self_).target, g);
    if dest.is_null() {
        g_printf!(c!("Couldn't find teleporter destination\n"));
        return;
    }

    TeleportPlayer(other, (*dest).s.origin.as_mut_ptr(), (*dest).s.angles.as_mut_ptr(), g);
}

/*QUAKED trigger_teleport (.5 .5 .5) ? SPECTATOR
Allows client side prediction of teleportation events.
Must point at a target_position, which will be the teleport destination.

If spectator is set, only spectators can use this teleport
Spectator teleporters are not normally placed in the editor, but are created
automatically near doors to allow spectators to move through them
*/
pub unsafe fn SP_trigger_teleport(self_: *mut gentity_t, _g: &mut Game) {
    InitTrigger(self_);

    // unlike other triggers, we need to send this one to the client
    // unless is a spectator trigger
    if ((*self_).spawnflags & 1) != 0 {
        (*self_).r.svFlags |= SVF_NOCLIENT;
    } else {
        (*self_).r.svFlags &= !SVF_NOCLIENT;
    }

    // make sure the client precaches this sound
    G_SoundIndex(c!("sound/world/jumppad.wav") as *mut c_char);

    (*self_).s.eType = ET_TELEPORT_TRIGGER;
    (*self_).touch = Some(trigger_teleporter_touch);

    trap_LinkEntity(&mut *self_);
}

/*
==============================================================================

trigger_hurt

==============================================================================
*/

/*QUAKED trigger_hurt (.5 .5 .5) ? START_OFF - SILENT NO_PROTECTION SLOW
Any entity that touches this will be hurt.
It does dmg points of damage each server frame
Targeting the trigger will toggle its on / off state.

SILENT			supresses playing the sound
SLOW			changes the damage rate to once per second
NO_PROTECTION	*nothing* stops the damage

"dmg"			default 5 (whole numbers only)

*/
pub unsafe fn hurt_use(self_: *mut gentity_t, _other: *mut gentity_t, _activator: *mut gentity_t, _g: &mut Game) {
    if (*self_).r.linked != 0 {
        trap_UnlinkEntity(&mut *self_);
    } else {
        trap_LinkEntity(&mut *self_);
    }
}

pub unsafe fn hurt_touch(self_: *mut gentity_t, other: *mut gentity_t, _trace: *mut trace_t, g: &mut Game) {
    let dflags: c_int;

    if (*other).takedamage == 0 {
        return;
    }

    if (*self_).timestamp > g.level.time {
        return;
    }

    if ((*self_).spawnflags & 16) != 0 {
        (*self_).timestamp = g.level.time.wrapping_add(1000);
    } else {
        (*self_).timestamp = g.level.time.wrapping_add(FRAMETIME);
    }

    // play sound
    if ((*self_).spawnflags & 4) == 0 {
        G_Sound(other, CHAN_AUTO as c_int, (*self_).noise_index, g);
    }

    if ((*self_).spawnflags & 8) != 0 {
        dflags = DAMAGE_NO_PROTECTION;
    } else {
        dflags = 0;
    }
    G_Damage(other, self_, self_, null_mut(), null_mut(), (*self_).damage, dflags, MOD_TRIGGER_HURT, g);
}

pub unsafe fn SP_trigger_hurt(self_: *mut gentity_t, _g: &mut Game) {
    InitTrigger(self_);

    (*self_).noise_index = G_SoundIndex(c!("sound/world/electro.wav") as *mut c_char);
    (*self_).touch = Some(hurt_touch);

    if (*self_).damage == 0 {
        (*self_).damage = 5;
    }

    (*self_).r.contents = CONTENTS_TRIGGER;

    if ((*self_).spawnflags & 2) != 0 {
        (*self_).use_ = Some(hurt_use);
    }

    // link in to the world if starting active
    if ((*self_).spawnflags & 1) == 0 {
        trap_LinkEntity(&mut *self_);
    }
}

/*
==============================================================================

timer

==============================================================================
*/

/*QUAKED func_timer (0.3 0.1 0.6) (-8 -8 -8) (8 8 8) START_ON
This should be renamed trigger_timer...
Repeatedly fires its targets.
Can be turned on or off by using.

"wait"			base time between triggering all targets, default is 1
"random"		wait variance, default is 0
so, the basic time between firing is a random time between
(wait - random) and (wait + random)

*/
pub unsafe fn func_timer_think(self_: *mut gentity_t, g: &mut Game) {
    G_UseTargets(self_, (*self_).activator.ptr(), g);
    // set time before next firing
    // level.time + 1000 * ( self->wait + crandom() * self->random ), in double
    (*self_).nextthink =
        c_dtoi(g.level.time as f64 + 1000.0 * ((*self_).wait as f64 + crandom() * (*self_).random as f64));
}

pub unsafe fn func_timer_use(self_: *mut gentity_t, _other: *mut gentity_t, activator: *mut gentity_t, g: &mut Game) {
    (*self_).activator = EntIdx::of(activator);

    // if on, turn it off
    if (*self_).nextthink != 0 {
        (*self_).nextthink = 0;
        return;
    }

    // turn it on
    func_timer_think(self_, g);
}

pub unsafe fn SP_func_timer(self_: *mut gentity_t, g: &mut Game) {
    G_SpawnFloat(c!("random"), c!("1"), &mut (*self_).random, g);
    G_SpawnFloat(c!("wait"), c!("1"), &mut (*self_).wait, g);

    (*self_).use_ = Some(func_timer_use);
    (*self_).think = Some(func_timer_think);

    if (*self_).random >= (*self_).wait {
        (*self_).random = (*self_).wait - FRAMETIME as f32;
        g_printf!(c!("func_timer at %s has random >= wait\n"), vtos((*self_).s.origin.as_ptr(), g));
    }

    if ((*self_).spawnflags & 1) != 0 {
        (*self_).nextthink = g.level.time.wrapping_add(FRAMETIME);
        (*self_).activator = EntIdx::of(self_);
    }

    (*self_).r.svFlags = SVF_NOCLIENT;
}
