//! g_trigger.c: brush triggers. trigger_multiple and trigger_always, jump
//! pads (trigger_push, target_push and AimAtTarget, which computes the
//! launch velocity), teleporters, trigger_hurt and func_timer.
//!
//! Found in the C: nothing undefined.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub fn InitTrigger(self_: EntNum, g: &mut Game) {
    let e = &mut g.ents[self_];
    if !VectorCompare(&e.s.angles, &vec3_origin) {
        G_SetMovedir(&mut e.s.angles, &mut e.movedir);
    }

    let model = e.model;
    trap_SetBrushModel(e, model);
    e.r.contents = CONTENTS_TRIGGER; // replaces the -1 from trap_SetBrushModel
    e.r.svFlags = SVF_NOCLIENT;
}

// the wait time has passed, so set back up for another activation
pub fn multi_wait(ent: EntNum, g: &mut Game) {
    g.ents[ent].nextthink = 0;
}

// the trigger was just activated
// ent->activator should be set to the activator so it can be held through a delay
// so wait for the delay time before firing
pub fn multi_trigger(ent: EntNum, activator: EntNum, g: &mut Game) {
    g.ents[ent].activator = EntIdx::some(activator);
    if g.ents[ent].nextthink != 0 {
        return; // can't retrigger until the wait is over
    }

    if let Some(client) = g.ents[activator].client.get() {
        if (g.ents[ent].spawnflags & 1) != 0 && g.clients[client].sess.sessionTeam != TEAM_RED {
            return;
        }
        if (g.ents[ent].spawnflags & 2) != 0 && g.clients[client].sess.sessionTeam != TEAM_BLUE {
            return;
        }
    }

    G_UseTargets(ent, g.ents[ent].activator.get(), g);

    let time = g.level.time;
    let e = &mut g.ents[ent];
    if e.wait > 0.0 {
        e.think = Some(multi_wait);
        e.nextthink = c_ftoi(time as f32 + (e.wait + e.random * crandom()) * 1000.0);
    } else {
        // we can't just remove (self) here, because this is a touch function
        // called while looping through area links...
        e.touch = None;
        e.nextthink = time.wrapping_add(FRAMETIME);
        e.think = Some(G_FreeEntity);
    }
}

pub fn Use_Multi(ent: EntNum, _other: EntNum, activator: Option<EntNum>, g: &mut Game) {
    if let Some(activator) = activator {
        multi_trigger(ent, activator, g);
    }
}

pub fn Touch_Multi(self_: EntNum, other: EntNum, _trace: Option<&trace_t>, g: &mut Game) {
    if g.ents[other].client.is_none() {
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
pub fn SP_trigger_multiple(ent: EntNum, g: &mut Game) {
    let mut wait = g.ents[ent].wait;
    G_SpawnFloat(c"wait", c"0.5", &mut wait, g);
    g.ents[ent].wait = wait;
    let mut random = g.ents[ent].random;
    G_SpawnFloat(c"random", c"0", &mut random, g);
    g.ents[ent].random = random;

    if g.ents[ent].random >= g.ents[ent].wait && g.ents[ent].wait >= 0.0 {
        g.ents[ent].random = g.ents[ent].wait - FRAMETIME as f32;
        g_printf!(c"trigger_multiple has random >= wait\n");
    }

    g.ents[ent].touch = Some(Touch_Multi);
    g.ents[ent].use_ = Some(Use_Multi);

    InitTrigger(ent, g);
    trap_LinkEntity(&mut g.ents[ent]);
}

/*
==============================================================================

trigger_always

==============================================================================
*/

pub fn trigger_always_think(ent: EntNum, g: &mut Game) {
    G_UseTargets(ent, Some(ent), g);
    G_FreeEntity(ent, g);
}

/*QUAKED trigger_always (.5 .5 .5) (-8 -8 -8) (8 8 8)
This trigger will always fire.  It is activated by the world.
*/
pub fn SP_trigger_always(ent: EntNum, g: &mut Game) {
    // we must have some delay to make sure our use targets are present
    g.ents[ent].nextthink = g.level.time.wrapping_add(300);
    g.ents[ent].think = Some(trigger_always_think);
}

/*
==============================================================================

trigger_push

==============================================================================
*/

pub fn trigger_push_touch(self_: EntNum, other: EntNum, _trace: Option<&trace_t>, g: &mut Game) {
    let Some(client) = g.ents[other].client.get() else {
        return;
    };

    BG_TouchJumpPad(&mut g.clients[client].ps, &g.ents[self_].s);
}

/*
=================
AimAtTarget

Calculate origin2 so the target apogee will be hit
=================
*/
pub fn AimAtTarget(self_: EntNum, g: &mut Game) {
    let mut origin: vec3_t = [0.0; 3];
    let height: f32;
    let gravity: f32;
    let time: f32;
    let forward: f32;
    let dist: f32;

    VectorAdd(&g.ents[self_].r.absmin, &g.ents[self_].r.absmax, &mut origin);
    // VectorScale with a double 0.5
    for i in 0..3 {
        origin[i] *= 0.5;
    }

    let target = g.ents[self_].target;
    let Some(ent) = G_PickTarget(target, g) else {
        G_FreeEntity(self_, g);
        return;
    };

    height = g.ents[ent].s.origin[2] - origin[2];
    gravity = g.cv.g_gravity.value;
    time = (height / (0.5 * gravity)).sqrt();
    if time == 0.0 {
        G_FreeEntity(self_, g);
        return;
    }

    // set s.origin2 to the push velocity
    let target_origin = g.ents[ent].s.origin;
    let e = &mut g.ents[self_];
    VectorSubtract(&target_origin, &origin, &mut e.s.origin2);
    e.s.origin2[2] = 0.0;
    dist = VectorNormalize(&mut e.s.origin2);

    forward = dist / time;
    let o2 = e.s.origin2;
    VectorScale(&o2, forward, &mut e.s.origin2);

    e.s.origin2[2] = time * gravity;
}

/*QUAKED trigger_push (.5 .5 .5) ?
Must point at a target_position, which will be the apex of the leap.
This will be client side predicted, unlike target_push
*/
pub fn SP_trigger_push(self_: EntNum, g: &mut Game) {
    InitTrigger(self_, g);

    // unlike other triggers, we need to send this one to the client
    g.ents[self_].r.svFlags &= !SVF_NOCLIENT;

    // make sure the client precaches this sound
    G_SoundIndex(c"sound/world/jumppad.wav");

    let time = g.level.time;
    let e = &mut g.ents[self_];
    e.s.eType = ET_PUSH_TRIGGER;
    e.touch = Some(trigger_push_touch);
    e.think = Some(AimAtTarget);
    e.nextthink = time.wrapping_add(FRAMETIME);
    trap_LinkEntity(e);
}

pub fn Use_target_push(self_: EntNum, _other: EntNum, activator: Option<EntNum>, g: &mut Game) {
    let Some(activator) = activator else {
        return;
    };
    let Some(client) = g.ents[activator].client.get() else {
        return;
    };

    if g.clients[client].ps.pm_type != PM_NORMAL {
        return;
    }
    if g.clients[client].ps.powerups[PW_FLIGHT as usize] != 0 {
        return;
    }

    VectorCopy(&g.ents[self_].s.origin2, &mut g.clients[client].ps.velocity);

    // play fly sound every 1.5 seconds
    if g.ents[activator].fly_sound_debounce_time < g.level.time {
        g.ents[activator].fly_sound_debounce_time = g.level.time.wrapping_add(1500);
        let noise_index = g.ents[self_].noise_index;
        G_Sound(activator, CHAN_AUTO as c_int, noise_index, g);
    }
}

/*QUAKED target_push (.5 .5 .5) (-8 -8 -8) (8 8 8) bouncepad
Pushes the activator in the direction.of angle, or towards a target apex.
"speed"		defaults to 1000
if "bouncepad", play bounce noise instead of windfly
*/
pub fn SP_target_push(self_: EntNum, g: &mut Game) {
    let time = g.level.time;
    {
        let e = &mut g.ents[self_];
        if e.speed == 0.0 {
            e.speed = 1000.0;
        }
        G_SetMovedir(&mut e.s.angles, &mut e.s.origin2);
        let o2 = e.s.origin2;
        VectorScale(&o2, e.speed, &mut e.s.origin2);
    }

    if (g.ents[self_].spawnflags & 1) != 0 {
        g.ents[self_].noise_index = G_SoundIndex(c"sound/world/jumppad.wav");
    } else {
        g.ents[self_].noise_index = G_SoundIndex(c"sound/misc/windfly.wav");
    }
    let e = &mut g.ents[self_];
    if e.target.is_some() {
        VectorCopy(&e.s.origin, &mut e.r.absmin);
        VectorCopy(&e.s.origin, &mut e.r.absmax);
        e.think = Some(AimAtTarget);
        e.nextthink = time.wrapping_add(FRAMETIME);
    }
    e.use_ = Some(Use_target_push);
}

/*
==============================================================================

trigger_teleport

==============================================================================
*/

pub fn trigger_teleporter_touch(self_: EntNum, other: EntNum, _trace: Option<&trace_t>, g: &mut Game) {
    let Some(client) = g.ents[other].client.get() else {
        return;
    };
    if g.clients[client].ps.pm_type == PM_DEAD {
        return;
    }
    // Spectators only?
    if (g.ents[self_].spawnflags & 1) != 0 && g.clients[client].sess.sessionTeam != TEAM_SPECTATOR {
        return;
    }

    let target = g.ents[self_].target;
    let Some(dest) = G_PickTarget(target, g) else {
        g_printf!(c"Couldn't find teleporter destination\n");
        return;
    };

    let origin = g.ents[dest].s.origin;
    let angles = g.ents[dest].s.angles;
    TeleportPlayer(other, &origin, &angles, g);
}

/*QUAKED trigger_teleport (.5 .5 .5) ? SPECTATOR
Allows client side prediction of teleportation events.
Must point at a target_position, which will be the teleport destination.

If spectator is set, only spectators can use this teleport
Spectator teleporters are not normally placed in the editor, but are created
automatically near doors to allow spectators to move through them
*/
pub fn SP_trigger_teleport(self_: EntNum, g: &mut Game) {
    InitTrigger(self_, g);

    // unlike other triggers, we need to send this one to the client
    // unless is a spectator trigger
    if (g.ents[self_].spawnflags & 1) != 0 {
        g.ents[self_].r.svFlags |= SVF_NOCLIENT;
    } else {
        g.ents[self_].r.svFlags &= !SVF_NOCLIENT;
    }

    // make sure the client precaches this sound
    G_SoundIndex(c"sound/world/jumppad.wav");

    g.ents[self_].s.eType = ET_TELEPORT_TRIGGER;
    g.ents[self_].touch = Some(trigger_teleporter_touch);

    trap_LinkEntity(&mut g.ents[self_]);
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
pub fn hurt_use(self_: EntNum, _other: EntNum, _activator: Option<EntNum>, g: &mut Game) {
    if g.ents[self_].r.linked != 0 {
        trap_UnlinkEntity(&mut g.ents[self_]);
    } else {
        trap_LinkEntity(&mut g.ents[self_]);
    }
}

pub fn hurt_touch(self_: EntNum, other: EntNum, _trace: Option<&trace_t>, g: &mut Game) {
    let dflags: c_int;

    if g.ents[other].takedamage == 0 {
        return;
    }

    if g.ents[self_].timestamp > g.level.time {
        return;
    }

    if (g.ents[self_].spawnflags & 16) != 0 {
        g.ents[self_].timestamp = g.level.time.wrapping_add(1000);
    } else {
        g.ents[self_].timestamp = g.level.time.wrapping_add(FRAMETIME);
    }

    // play sound
    if (g.ents[self_].spawnflags & 4) == 0 {
        let noise_index = g.ents[self_].noise_index;
        G_Sound(other, CHAN_AUTO as c_int, noise_index, g);
    }

    if (g.ents[self_].spawnflags & 8) != 0 {
        dflags = DAMAGE_NO_PROTECTION;
    } else {
        dflags = 0;
    }
    let damage = g.ents[self_].damage;
    G_Damage(other, Some(self_), Some(self_), None, None, damage, dflags, MOD_TRIGGER_HURT, g);
}

pub fn SP_trigger_hurt(self_: EntNum, g: &mut Game) {
    InitTrigger(self_, g);

    g.ents[self_].noise_index = G_SoundIndex(c"sound/world/electro.wav");
    let e = &mut g.ents[self_];
    e.touch = Some(hurt_touch);

    if e.damage == 0 {
        e.damage = 5;
    }

    e.r.contents = CONTENTS_TRIGGER;

    if (e.spawnflags & 2) != 0 {
        e.use_ = Some(hurt_use);
    }

    // link in to the world if starting active
    if (e.spawnflags & 1) == 0 {
        trap_LinkEntity(e);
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
pub fn func_timer_think(self_: EntNum, g: &mut Game) {
    G_UseTargets(self_, g.ents[self_].activator.get(), g);
    // set time before next firing
    let time = g.level.time;
    let e = &mut g.ents[self_];
    e.nextthink = c_ftoi(time as f32 + 1000.0 * (e.wait + crandom() * e.random));
}

pub fn func_timer_use(self_: EntNum, _other: EntNum, activator: Option<EntNum>, g: &mut Game) {
    g.ents[self_].activator = EntIdx::of(activator);

    // if on, turn it off
    if g.ents[self_].nextthink != 0 {
        g.ents[self_].nextthink = 0;
        return;
    }

    // turn it on
    func_timer_think(self_, g);
}

pub fn SP_func_timer(self_: EntNum, g: &mut Game) {
    let mut random = g.ents[self_].random;
    G_SpawnFloat(c"random", c"1", &mut random, g);
    g.ents[self_].random = random;
    let mut wait = g.ents[self_].wait;
    G_SpawnFloat(c"wait", c"1", &mut wait, g);
    g.ents[self_].wait = wait;

    g.ents[self_].use_ = Some(func_timer_use);
    g.ents[self_].think = Some(func_timer_think);

    if g.ents[self_].random >= g.ents[self_].wait {
        g.ents[self_].random = g.ents[self_].wait - FRAMETIME as f32;
        g_printf!(c"func_timer at %s has random >= wait\n", vtos(&g.ents[self_].s.origin));
    }

    if (g.ents[self_].spawnflags & 1) != 0 {
        g.ents[self_].nextthink = g.level.time.wrapping_add(FRAMETIME);
        g.ents[self_].activator = EntIdx::some(self_);
    }

    g.ents[self_].r.svFlags = SVF_NOCLIENT;
}
