//! g_target.c: point entities that act when used. target_give,
//! target_remove_powerups, target_delay, target_score, target_print,
//! target_speaker, target_laser, target_teleporter, target_relay,
//! target_kill, target_position and target_location (linked into
//! level.locationHead for the team overlay).
//!
//! Found in the C: nothing undefined.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/// `&g_entities[0]`
#[inline(always)]
unsafe fn g_entities_base() -> *mut gentity_t {
    addr_of_mut!(g_entities) as *mut gentity_t
}

//==========================================================

/*QUAKED target_give (1 0 0) (-8 -8 -8) (8 8 8)
Gives the activator all the items pointed to.
*/
#[no_mangle]
pub unsafe extern "C" fn Use_Target_Give(ent: *mut gentity_t, _other: *mut gentity_t, activator: *mut gentity_t) {
    let mut t: *mut gentity_t;
    let mut trace: trace_t;

    if (*activator).client.is_null() {
        return;
    }

    if (*ent).target.is_null() {
        return;
    }

    trace = core::mem::zeroed();
    t = null_mut();
    loop {
        t = G_Find(t, core::mem::offset_of!(gentity_t, targetname) as c_int, (*ent).target);
        if t.is_null() {
            break;
        }
        if (*t).item.is_null() {
            continue;
        }
        Touch_Item(t, activator, &mut trace);

        // make sure it isn't going to respawn or show any events
        (*t).nextthink = 0;
        trap_UnlinkEntity(t);
    }
}

#[no_mangle]
pub unsafe extern "C" fn SP_target_give(ent: *mut gentity_t) {
    (*ent).use_ = Some(Use_Target_Give);
}

//==========================================================

/*QUAKED target_remove_powerups (1 0 0) (-8 -8 -8) (8 8 8)
takes away all the activators powerups.
Used to drop flight powerups into death puts.
*/
#[no_mangle]
pub unsafe extern "C" fn Use_target_remove_powerups(
    _ent: *mut gentity_t, _other: *mut gentity_t, activator: *mut gentity_t,
) {
    if (*activator).client.is_null() {
        return;
    }

    if (*(*activator).client).ps.powerups[PW_REDFLAG as usize] != 0 {
        Team_ReturnFlag(TEAM_RED);
    } else if (*(*activator).client).ps.powerups[PW_BLUEFLAG as usize] != 0 {
        Team_ReturnFlag(TEAM_BLUE);
    } else if (*(*activator).client).ps.powerups[PW_NEUTRALFLAG as usize] != 0 {
        Team_ReturnFlag(TEAM_FREE);
    }

    (*(*activator).client).ps.powerups = core::mem::zeroed();
}

#[no_mangle]
pub unsafe extern "C" fn SP_target_remove_powerups(ent: *mut gentity_t) {
    (*ent).use_ = Some(Use_target_remove_powerups);
}

//==========================================================

/*QUAKED target_delay (1 0 0) (-8 -8 -8) (8 8 8)
"wait" seconds to pause before firing targets.
"random" delay variance, total delay = delay +/- random seconds
*/
#[no_mangle]
pub unsafe extern "C" fn Think_Target_Delay(ent: *mut gentity_t) {
    G_UseTargets(ent, (*ent).activator);
}

#[no_mangle]
pub unsafe extern "C" fn Use_Target_Delay(ent: *mut gentity_t, _other: *mut gentity_t, activator: *mut gentity_t) {
    // level.time + ( ent->wait + ent->random * crandom() ) * 1000, in double
    (*ent).nextthink = c_dtoi(level.time as f64 + ((*ent).wait as f64 + (*ent).random as f64 * crandom()) * 1000.0);
    (*ent).think = Some(Think_Target_Delay);
    (*ent).activator = activator;
}

#[no_mangle]
pub unsafe extern "C" fn SP_target_delay(ent: *mut gentity_t) {
    // check delay for backwards compatability
    if G_SpawnFloat(c!("delay"), c!("0"), &mut (*ent).wait) == 0 {
        G_SpawnFloat(c!("wait"), c!("1"), &mut (*ent).wait);
    }

    if (*ent).wait == 0.0 {
        (*ent).wait = 1.0;
    }
    (*ent).use_ = Some(Use_Target_Delay);
}

//==========================================================

/*QUAKED target_score (1 0 0) (-8 -8 -8) (8 8 8)
"count" number of points to add, default 1

The activator is given this many points.
*/
#[no_mangle]
pub unsafe extern "C" fn Use_Target_Score(ent: *mut gentity_t, _other: *mut gentity_t, activator: *mut gentity_t) {
    AddScore(activator, (*ent).r.currentOrigin.as_mut_ptr(), (*ent).count);
}

#[no_mangle]
pub unsafe extern "C" fn SP_target_score(ent: *mut gentity_t) {
    if (*ent).count == 0 {
        (*ent).count = 1;
    }
    (*ent).use_ = Some(Use_Target_Score);
}

//==========================================================

/*QUAKED target_print (1 0 0) (-8 -8 -8) (8 8 8) redteam blueteam private
"message"	text to print
If "private", only the activator gets the message.  If no checks, all clients get the message.
*/
#[no_mangle]
pub unsafe extern "C" fn Use_Target_Print(ent: *mut gentity_t, _other: *mut gentity_t, activator: *mut gentity_t) {
    if !(*activator).client.is_null() && ((*ent).spawnflags & 4) != 0 {
        trap_SendServerCommand(
            activator.offset_from(g_entities_base()) as c_int,
            va(c!("cp \"%s\""), (*ent).message),
        );
        return;
    }

    if ((*ent).spawnflags & 3) != 0 {
        if ((*ent).spawnflags & 1) != 0 {
            G_TeamCommand(TEAM_RED, va(c!("cp \"%s\""), (*ent).message));
        }
        if ((*ent).spawnflags & 2) != 0 {
            G_TeamCommand(TEAM_BLUE, va(c!("cp \"%s\""), (*ent).message));
        }
        return;
    }

    trap_SendServerCommand(-1, va(c!("cp \"%s\""), (*ent).message));
}

#[no_mangle]
pub unsafe extern "C" fn SP_target_print(ent: *mut gentity_t) {
    (*ent).use_ = Some(Use_Target_Print);
}

//==========================================================

/*QUAKED target_speaker (1 0 0) (-8 -8 -8) (8 8 8) looped-on looped-off global activator
"noise"		wav file to play

A global sound will play full volume throughout the level.
Activator sounds will play on the player that activated the target.
Global and activator sounds can't be combined with looping.
Normal sounds play each time the target is used.
Looped sounds will be toggled by use functions.
Multiple identical looping sounds will just increase volume without any speed cost.
"wait" : Seconds between auto triggerings, 0 = don't auto trigger
"random"	wait variance, default is 0
*/
#[no_mangle]
pub unsafe extern "C" fn Use_Target_Speaker(ent: *mut gentity_t, _other: *mut gentity_t, activator: *mut gentity_t) {
    if ((*ent).spawnflags & 3) != 0 {
        // looping sound toggles
        if (*ent).s.loopSound != 0 {
            (*ent).s.loopSound = 0; // turn it off
        } else {
            (*ent).s.loopSound = (*ent).noise_index; // start it
        }
    } else {
        // normal sound
        if ((*ent).spawnflags & 8) != 0 {
            G_AddEvent(activator, EV_GENERAL_SOUND, (*ent).noise_index);
        } else if ((*ent).spawnflags & 4) != 0 {
            G_AddEvent(ent, EV_GLOBAL_SOUND, (*ent).noise_index);
        } else {
            G_AddEvent(ent, EV_GENERAL_SOUND, (*ent).noise_index);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn SP_target_speaker(ent: *mut gentity_t) {
    let mut buffer: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut s: *mut c_char = null_mut();

    G_SpawnFloat(c!("wait"), c!("0"), &mut (*ent).wait);
    G_SpawnFloat(c!("random"), c!("0"), &mut (*ent).random);

    if G_SpawnString(c!("noise"), c!("NOSOUND"), &mut s) == 0 {
        G_Error(c!("target_speaker without a noise key at %s"), vtos((*ent).s.origin.as_ptr()));
    }

    // force all client reletive sounds to be "activator" speakers that
    // play on the entity that activates it
    if *s == b'*' as c_char {
        (*ent).spawnflags |= 8;
    }

    if strstr(s, c!(".wav")).is_null() {
        Com_sprintf(buffer.as_mut_ptr(), core::mem::size_of_val(&buffer) as c_int, c!("%s.wav"), s);
    } else {
        Q_strncpyz(buffer.as_mut_ptr(), s, core::mem::size_of_val(&buffer) as c_int);
    }
    (*ent).noise_index = G_SoundIndex(buffer.as_mut_ptr());

    // a repeating speaker can be done completely client side
    (*ent).s.eType = ET_SPEAKER;
    (*ent).s.eventParm = (*ent).noise_index;
    (*ent).s.frame = c_ftoi((*ent).wait * 10.0);
    (*ent).s.clientNum = c_ftoi((*ent).random * 10.0);

    // check for prestarted looping sound
    if ((*ent).spawnflags & 1) != 0 {
        (*ent).s.loopSound = (*ent).noise_index;
    }

    (*ent).use_ = Some(Use_Target_Speaker);

    if ((*ent).spawnflags & 4) != 0 {
        (*ent).r.svFlags |= SVF_BROADCAST;
    }

    VectorCopy((*ent).s.origin.as_ptr(), (*ent).s.pos.trBase.as_mut_ptr());

    // must link the entity so we get areas and clusters so
    // the server can determine who to send updates to
    trap_LinkEntity(ent);
}

//==========================================================

/*QUAKED target_laser (0 .5 .8) (-8 -8 -8) (8 8 8) START_ON
When triggered, fires a laser.  You can either set a target or a direction.
*/
#[no_mangle]
pub unsafe extern "C" fn target_laser_think(self_: *mut gentity_t) {
    let mut end: vec3_t = [0.0; 3];
    let mut tr: trace_t = core::mem::zeroed();
    let mut point: vec3_t = [0.0; 3];

    // if pointed at another entity, set movedir to point at it
    if !(*self_).enemy.is_null() {
        let enemy = (*self_).enemy;
        // VectorMA with a double 0.5, twice
        for i in 0..3 {
            point[i] = ((*enemy).s.origin[i] as f64 + (*enemy).r.mins[i] as f64 * 0.5) as f32;
        }
        for i in 0..3 {
            point[i] = (point[i] as f64 + (*enemy).r.maxs[i] as f64 * 0.5) as f32;
        }
        VectorSubtract(point.as_ptr(), (*self_).s.origin.as_ptr(), (*self_).movedir.as_mut_ptr());
        VectorNormalize((*self_).movedir.as_mut_ptr());
    }

    // fire forward and see what we hit
    VectorMA((*self_).s.origin.as_ptr(), 2048.0, (*self_).movedir.as_ptr(), end.as_mut_ptr());

    trap_Trace(
        &mut tr,
        (*self_).s.origin.as_ptr(),
        null(),
        null(),
        end.as_ptr(),
        (*self_).s.number,
        CONTENTS_SOLID | CONTENTS_BODY | CONTENTS_CORPSE,
    );

    if tr.entityNum != 0 {
        // hurt it if we can
        G_Damage(
            g_entities_base().offset(tr.entityNum as isize),
            self_,
            (*self_).activator,
            (*self_).movedir.as_mut_ptr(),
            tr.endpos.as_mut_ptr(),
            (*self_).damage,
            DAMAGE_NO_KNOCKBACK,
            MOD_TARGET_LASER,
        );
    }

    VectorCopy(tr.endpos.as_ptr(), (*self_).s.origin2.as_mut_ptr());

    trap_LinkEntity(self_);
    (*self_).nextthink = level.time.wrapping_add(FRAMETIME);
}

#[no_mangle]
pub unsafe extern "C" fn target_laser_on(self_: *mut gentity_t) {
    if (*self_).activator.is_null() {
        (*self_).activator = self_;
    }
    target_laser_think(self_);
}

#[no_mangle]
pub unsafe extern "C" fn target_laser_off(self_: *mut gentity_t) {
    trap_UnlinkEntity(self_);
    (*self_).nextthink = 0;
}

#[no_mangle]
pub unsafe extern "C" fn target_laser_use(self_: *mut gentity_t, _other: *mut gentity_t, activator: *mut gentity_t) {
    (*self_).activator = activator;
    if (*self_).nextthink > 0 {
        target_laser_off(self_);
    } else {
        target_laser_on(self_);
    }
}

#[no_mangle]
pub unsafe extern "C" fn target_laser_start(self_: *mut gentity_t) {
    let ent: *mut gentity_t;

    (*self_).s.eType = ET_BEAM;

    if !(*self_).target.is_null() {
        ent = G_Find(null_mut(), core::mem::offset_of!(gentity_t, targetname) as c_int, (*self_).target);
        if ent.is_null() {
            G_Printf(
                c!("%s at %s: %s is a bad target\n"),
                (*self_).classname,
                vtos((*self_).s.origin.as_ptr()),
                (*self_).target,
            );
        }
        (*self_).enemy = ent;
    } else {
        G_SetMovedir((*self_).s.angles.as_mut_ptr(), (*self_).movedir.as_mut_ptr());
    }

    (*self_).use_ = Some(target_laser_use);
    (*self_).think = Some(target_laser_think);

    if (*self_).damage == 0 {
        (*self_).damage = 1;
    }

    if ((*self_).spawnflags & 1) != 0 {
        target_laser_on(self_);
    } else {
        target_laser_off(self_);
    }
}

#[no_mangle]
pub unsafe extern "C" fn SP_target_laser(self_: *mut gentity_t) {
    // let everything else get spawned before we start firing
    (*self_).think = Some(target_laser_start);
    (*self_).nextthink = level.time.wrapping_add(FRAMETIME);
}

//==========================================================

#[no_mangle]
pub unsafe extern "C" fn target_teleporter_use(
    self_: *mut gentity_t, _other: *mut gentity_t, activator: *mut gentity_t,
) {
    let dest: *mut gentity_t;

    if (*activator).client.is_null() {
        return;
    }
    dest = G_PickTarget((*self_).target);
    if dest.is_null() {
        G_Printf(c!("Couldn't find teleporter destination\n"));
        return;
    }

    TeleportPlayer(activator, (*dest).s.origin.as_mut_ptr(), (*dest).s.angles.as_mut_ptr());
}

/*QUAKED target_teleporter (1 0 0) (-8 -8 -8) (8 8 8)
The activator will be teleported away.
*/
#[no_mangle]
pub unsafe extern "C" fn SP_target_teleporter(self_: *mut gentity_t) {
    if (*self_).targetname.is_null() {
        G_Printf(c!("untargeted %s at %s\n"), (*self_).classname, vtos((*self_).s.origin.as_ptr()));
    }

    (*self_).use_ = Some(target_teleporter_use);
}

//==========================================================

/*QUAKED target_relay (.5 .5 .5) (-8 -8 -8) (8 8 8) RED_ONLY BLUE_ONLY RANDOM
This doesn't perform any actions except fire its targets.
The activator can be forced to be from a certain team.
if RANDOM is checked, only one of the targets will be fired, not all of them
*/
#[no_mangle]
pub unsafe extern "C" fn target_relay_use(self_: *mut gentity_t, _other: *mut gentity_t, activator: *mut gentity_t) {
    if ((*self_).spawnflags & 1) != 0
        && !(*activator).client.is_null()
        && (*(*activator).client).sess.sessionTeam != TEAM_RED
    {
        return;
    }
    if ((*self_).spawnflags & 2) != 0
        && !(*activator).client.is_null()
        && (*(*activator).client).sess.sessionTeam != TEAM_BLUE
    {
        return;
    }
    if ((*self_).spawnflags & 4) != 0 {
        let ent: *mut gentity_t;

        ent = G_PickTarget((*self_).target);
        if !ent.is_null() {
            if let Some(use_) = (*ent).use_ {
                use_(ent, self_, activator);
            }
        }
        return;
    }
    G_UseTargets(self_, activator);
}

#[no_mangle]
pub unsafe extern "C" fn SP_target_relay(self_: *mut gentity_t) {
    (*self_).use_ = Some(target_relay_use);
}

//==========================================================

/*QUAKED target_kill (.5 .5 .5) (-8 -8 -8) (8 8 8)
Kills the activator.
*/
#[no_mangle]
pub unsafe extern "C" fn target_kill_use(_self: *mut gentity_t, _other: *mut gentity_t, activator: *mut gentity_t) {
    G_Damage(activator, null_mut(), null_mut(), null_mut(), null_mut(), 100000, DAMAGE_NO_PROTECTION, MOD_TELEFRAG);
}

#[no_mangle]
pub unsafe extern "C" fn SP_target_kill(self_: *mut gentity_t) {
    (*self_).use_ = Some(target_kill_use);
}

/*QUAKED target_position (0 0.5 0) (-4 -4 -4) (4 4 4)
Used as a positional target for in-game calculation, like jumppad targets.
*/
#[no_mangle]
pub unsafe extern "C" fn SP_target_position(self_: *mut gentity_t) {
    G_SetOrigin(self_, (*self_).s.origin.as_mut_ptr());
}

// the C reuses its parameter as the loop variable
#[allow(unused_assignments)]
unsafe extern "C" fn target_location_linkup(mut ent: *mut gentity_t) {
    let mut i: c_int;
    let mut n: c_int;

    if level.locationLinked != 0 {
        return;
    }

    level.locationLinked = qtrue;

    level.locationHead = null_mut();

    trap_SetConfigstring(CS_LOCATIONS, c!("unknown"));

    i = 0;
    ent = g_entities_base();
    n = 1;
    while i < level.num_entities {
        if !(*ent).classname.is_null() && Q_stricmp((*ent).classname, c!("target_location")) == 0 {
            // lets overload some variables!
            (*ent).health = n; // use for location marking
            trap_SetConfigstring(CS_LOCATIONS + n, (*ent).message);
            n += 1;
            (*ent).nextTrain = level.locationHead;
            level.locationHead = ent;
        }
        i += 1;
        ent = ent.add(1);
    }

    // All linked together now
}

/*QUAKED target_location (0 0.5 0) (-8 -8 -8) (8 8 8)
Set "message" to the name of this location.
Set "count" to 0-7 for color.
0:white 1:red 2:green 3:yellow 4:blue 5:cyan 6:magenta 7:white

Closest target_location in sight used for the location, if none
in site, closest in distance
*/
#[no_mangle]
pub unsafe extern "C" fn SP_target_location(self_: *mut gentity_t) {
    (*self_).think = Some(target_location_linkup);
    (*self_).nextthink = level.time.wrapping_add(200); // Let them all spawn first

    G_SetOrigin(self_, (*self_).s.origin.as_mut_ptr());
}
