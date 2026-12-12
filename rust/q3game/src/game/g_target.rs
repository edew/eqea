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

//==========================================================

/*QUAKED target_give (1 0 0) (-8 -8 -8) (8 8 8)
Gives the activator all the items pointed to.
*/
pub fn Use_Target_Give(ent: EntNum, _other: EntNum, activator: Option<EntNum>, g: &mut Game) {
    let Some(activator) = activator else {
        return;
    };
    if g.ents[activator].client.is_none() {
        return;
    }

    let Some(target) = g.ents[ent].target else {
        return;
    };

    let trace: trace_t = q3zero::zeroed();
    let mut t = None;
    loop {
        t = G_Find(t, |e| e.targetname, target, g);
        let Some(tn) = t else {
            break;
        };
        if g.ents[tn].item.is_none() {
            continue;
        }
        Touch_Item(tn, activator, Some(&trace), g);

        // make sure it isn't going to respawn or show any events
        g.ents[tn].nextthink = 0;
        trap_UnlinkEntity(&mut g.ents[tn]);
    }
}

pub fn SP_target_give(ent: EntNum, g: &mut Game) {
    g.ents[ent].use_ = Some(Use_Target_Give);
}

//==========================================================

/*QUAKED target_remove_powerups (1 0 0) (-8 -8 -8) (8 8 8)
takes away all the activators powerups.
Used to drop flight powerups into death puts.
*/
pub fn Use_target_remove_powerups(_ent: EntNum, _other: EntNum, activator: Option<EntNum>, g: &mut Game) {
    let Some(activator) = activator else {
        return;
    };
    let Some(client) = g.ents[activator].client.get() else {
        return;
    };

    if g.clients[client].ps.powerups[PW_REDFLAG as usize] != 0 {
        Team_ReturnFlag(TEAM_RED, g);
    } else if g.clients[client].ps.powerups[PW_BLUEFLAG as usize] != 0 {
        Team_ReturnFlag(TEAM_BLUE, g);
    } else if g.clients[client].ps.powerups[PW_NEUTRALFLAG as usize] != 0 {
        Team_ReturnFlag(TEAM_FREE, g);
    }

    g.clients[client].ps.powerups.fill(0);
}

pub fn SP_target_remove_powerups(ent: EntNum, g: &mut Game) {
    g.ents[ent].use_ = Some(Use_target_remove_powerups);
}

//==========================================================

/*QUAKED target_delay (1 0 0) (-8 -8 -8) (8 8 8)
"wait" seconds to pause before firing targets.
"random" delay variance, total delay = delay +/- random seconds
*/
pub fn Think_Target_Delay(ent: EntNum, g: &mut Game) {
    G_UseTargets(ent, g.ents[ent].activator.get(), g);
}

pub fn Use_Target_Delay(ent: EntNum, _other: EntNum, activator: Option<EntNum>, g: &mut Game) {
    let time = g.level.time;
    let e = &mut g.ents[ent];
    e.nextthink = c_ftoi(time as f32 + (e.wait + e.random * crandom()) * 1000.0);
    e.think = Some(Think_Target_Delay);
    e.activator = EntIdx::of(activator);
}

pub fn SP_target_delay(ent: EntNum, g: &mut Game) {
    // check delay for backwards compatability
    let mut wait = g.ents[ent].wait;
    if G_SpawnFloat(c"delay", c"0", &mut wait, g) == 0 {
        G_SpawnFloat(c"wait", c"1", &mut wait, g);
    }
    g.ents[ent].wait = wait;

    if g.ents[ent].wait == 0.0 {
        g.ents[ent].wait = 1.0;
    }
    g.ents[ent].use_ = Some(Use_Target_Delay);
}

//==========================================================

/*QUAKED target_score (1 0 0) (-8 -8 -8) (8 8 8)
"count" number of points to add, default 1

The activator is given this many points.
*/
pub fn Use_Target_Score(ent: EntNum, _other: EntNum, activator: Option<EntNum>, g: &mut Game) {
    let Some(activator) = activator else {
        return;
    };
    let origin = g.ents[ent].r.currentOrigin;
    let count = g.ents[ent].count;
    AddScore(activator, &origin, count, g);
}

pub fn SP_target_score(ent: EntNum, g: &mut Game) {
    if g.ents[ent].count == 0 {
        g.ents[ent].count = 1;
    }
    g.ents[ent].use_ = Some(Use_Target_Score);
}

//==========================================================

/*QUAKED target_print (1 0 0) (-8 -8 -8) (8 8 8) redteam blueteam private
"message"	text to print
If "private", only the activator gets the message.  If no checks, all clients get the message.
*/
pub fn Use_Target_Print(ent: EntNum, _other: EntNum, activator: Option<EntNum>, g: &mut Game) {
    let spawnflags = g.ents[ent].spawnflags;
    // the C prints a NULL message as "(null)"
    let message = g.ents[ent].message.unwrap_or(c"(null)");
    if let Some(activator) = activator {
        if g.ents[activator].client.is_some() && (spawnflags & 4) != 0 {
            trap_SendServerCommand(activator as c_int, &va!(c"cp \"%s\"", message));
            return;
        }
    }

    if (spawnflags & 3) != 0 {
        if (spawnflags & 1) != 0 {
            G_TeamCommand(TEAM_RED, &va!(c"cp \"%s\"", message), g);
        }
        if (spawnflags & 2) != 0 {
            G_TeamCommand(TEAM_BLUE, &va!(c"cp \"%s\"", message), g);
        }
        return;
    }

    trap_SendServerCommand(-1, &va!(c"cp \"%s\"", message));
}

pub fn SP_target_print(ent: EntNum, g: &mut Game) {
    g.ents[ent].use_ = Some(Use_Target_Print);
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
pub fn Use_Target_Speaker(ent: EntNum, _other: EntNum, activator: Option<EntNum>, g: &mut Game) {
    let spawnflags = g.ents[ent].spawnflags;
    let noise_index = g.ents[ent].noise_index;
    if (spawnflags & 3) != 0 {
        // looping sound toggles
        if g.ents[ent].s.loopSound != 0 {
            g.ents[ent].s.loopSound = 0; // turn it off
        } else {
            g.ents[ent].s.loopSound = noise_index; // start it
        }
    } else {
        // normal sound
        if (spawnflags & 8) != 0 {
            if let Some(activator) = activator {
                G_AddEvent(activator, EV_GENERAL_SOUND, noise_index, g);
            }
        } else if (spawnflags & 4) != 0 {
            G_AddEvent(ent, EV_GLOBAL_SOUND, noise_index, g);
        } else {
            G_AddEvent(ent, EV_GENERAL_SOUND, noise_index, g);
        }
    }
}

pub fn SP_target_speaker(ent: EntNum, g: &mut Game) {
    let mut buffer: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];
    let mut s = CString::default();

    let mut wait = g.ents[ent].wait;
    G_SpawnFloat(c"wait", c"0", &mut wait, g);
    g.ents[ent].wait = wait;
    let mut random = g.ents[ent].random;
    G_SpawnFloat(c"random", c"0", &mut random, g);
    g.ents[ent].random = random;

    if G_SpawnString(c"noise", c"NOSOUND", &mut s, g) == 0 {
        g_error!(c"target_speaker without a noise key at %s", vtos(&g.ents[ent].s.origin));
    }

    // force all client reletive sounds to be "activator" speakers that
    // play on the entity that activates it
    if s.to_bytes().first() == Some(&b'*') {
        g.ents[ent].spawnflags |= 8;
    }

    if !s.to_bytes().windows(4).any(|w| w == b".wav") {
        com_sprintf!(&mut buffer, c"%s.wav", s);
    } else {
        Q_strncpyz(&mut buffer, &s);
    }
    g.ents[ent].noise_index = G_SoundIndex(cstr(&buffer).as_c_str());

    let e = &mut g.ents[ent];
    // a repeating speaker can be done completely client side
    e.s.eType = ET_SPEAKER;
    e.s.eventParm = e.noise_index;
    e.s.frame = c_ftoi(e.wait * 10.0);
    e.s.clientNum = c_ftoi(e.random * 10.0);

    // check for prestarted looping sound
    if (e.spawnflags & 1) != 0 {
        e.s.loopSound = e.noise_index;
    }

    e.use_ = Some(Use_Target_Speaker);

    if (e.spawnflags & 4) != 0 {
        e.r.svFlags |= SVF_BROADCAST;
    }

    VectorCopy(&e.s.origin, &mut e.s.pos.trBase);

    // must link the entity so we get areas and clusters so
    // the server can determine who to send updates to
    trap_LinkEntity(e);
}

//==========================================================

/*QUAKED target_laser (0 .5 .8) (-8 -8 -8) (8 8 8) START_ON
When triggered, fires a laser.  You can either set a target or a direction.
*/
pub fn target_laser_think(self_: EntNum, g: &mut Game) {
    let mut end: vec3_t = [0.0; 3];
    let mut point: vec3_t = [0.0; 3];

    // if pointed at another entity, set movedir to point at it
    if let Some(enemy) = g.ents[self_].enemy.get() {
        let en = &g.ents[enemy];
        // VectorMA with a double 0.5, twice
        for i in 0..3 {
            point[i] = en.s.origin[i] + en.r.mins[i] * 0.5;
        }
        for i in 0..3 {
            point[i] += en.r.maxs[i] * 0.5;
        }
        let e = &mut g.ents[self_];
        VectorSubtract(&point, &e.s.origin, &mut e.movedir);
        VectorNormalize(&mut e.movedir);
    }

    // fire forward and see what we hit
    let e = &g.ents[self_];
    VectorMA(&e.s.origin, 2048.0, &e.movedir, &mut end);
    let (origin, number) = (e.s.origin, e.s.number);

    let tr: trace_t = trap_Trace(&origin, None, None, &end, number, CONTENTS_SOLID | CONTENTS_BODY | CONTENTS_CORPSE, g);
    let e = &g.ents[self_];

    if tr.entityNum != 0 {
        // hurt it if we can
        let mut movedir = e.movedir;
        let activator = e.activator.get();
        let damage = e.damage;
        G_Damage(
            tr.entityNum as usize,
            Some(self_),
            activator,
            Some(&mut movedir),
            Some(&tr.endpos),
            damage,
            DAMAGE_NO_KNOCKBACK,
            MOD_TARGET_LASER,
            g,
        );
        g.ents[self_].movedir = movedir;
    }

    let time = g.level.time;
    let e = &mut g.ents[self_];
    VectorCopy(&tr.endpos, &mut e.s.origin2);

    trap_LinkEntity(e);
    e.nextthink = time.wrapping_add(FRAMETIME);
}

pub fn target_laser_on(self_: EntNum, g: &mut Game) {
    if g.ents[self_].activator.is_none() {
        g.ents[self_].activator = EntIdx::some(self_);
    }
    target_laser_think(self_, g);
}

pub fn target_laser_off(self_: EntNum, g: &mut Game) {
    trap_UnlinkEntity(&mut g.ents[self_]);
    g.ents[self_].nextthink = 0;
}

pub fn target_laser_use(self_: EntNum, _other: EntNum, activator: Option<EntNum>, g: &mut Game) {
    g.ents[self_].activator = EntIdx::of(activator);
    if g.ents[self_].nextthink > 0 {
        target_laser_off(self_, g);
    } else {
        target_laser_on(self_, g);
    }
}

pub fn target_laser_start(self_: EntNum, g: &mut Game) {
    g.ents[self_].s.eType = ET_BEAM;

    if let Some(target) = g.ents[self_].target {
        let ent = G_Find(None, |e| e.targetname, target, g);
        if ent.is_none() {
            let e = &g.ents[self_];
            g_printf!(
                c"%s at %s: %s is a bad target\n",
                e.classname.unwrap_or(c"(null)"),
                vtos(&e.s.origin),
                target,
            );
        }
        g.ents[self_].enemy = EntIdx::of(ent);
    } else {
        let e = &mut g.ents[self_];
        G_SetMovedir(&mut e.s.angles, &mut e.movedir);
    }

    g.ents[self_].use_ = Some(target_laser_use);
    g.ents[self_].think = Some(target_laser_think);

    if g.ents[self_].damage == 0 {
        g.ents[self_].damage = 1;
    }

    if (g.ents[self_].spawnflags & 1) != 0 {
        target_laser_on(self_, g);
    } else {
        target_laser_off(self_, g);
    }
}

pub fn SP_target_laser(self_: EntNum, g: &mut Game) {
    // let everything else get spawned before we start firing
    g.ents[self_].think = Some(target_laser_start);
    g.ents[self_].nextthink = g.level.time.wrapping_add(FRAMETIME);
}

//==========================================================

pub fn target_teleporter_use(self_: EntNum, _other: EntNum, activator: Option<EntNum>, g: &mut Game) {
    let Some(activator) = activator else {
        return;
    };
    if g.ents[activator].client.is_none() {
        return;
    }
    let target = g.ents[self_].target;
    let Some(dest) = G_PickTarget(target, g) else {
        g_printf!(c"Couldn't find teleporter destination\n");
        return;
    };

    let origin = g.ents[dest].s.origin;
    let angles = g.ents[dest].s.angles;
    TeleportPlayer(activator, &origin, &angles, g);
}

/*QUAKED target_teleporter (1 0 0) (-8 -8 -8) (8 8 8)
The activator will be teleported away.
*/
pub fn SP_target_teleporter(self_: EntNum, g: &mut Game) {
    if g.ents[self_].targetname.is_none() {
        let e = &g.ents[self_];
        g_printf!(c"untargeted %s at %s\n", e.classname.unwrap_or(c"(null)"), vtos(&e.s.origin));
    }

    g.ents[self_].use_ = Some(target_teleporter_use);
}

//==========================================================

/*QUAKED target_relay (.5 .5 .5) (-8 -8 -8) (8 8 8) RED_ONLY BLUE_ONLY RANDOM
This doesn't perform any actions except fire its targets.
The activator can be forced to be from a certain team.
if RANDOM is checked, only one of the targets will be fired, not all of them
*/
pub fn target_relay_use(self_: EntNum, _other: EntNum, activator: Option<EntNum>, g: &mut Game) {
    let spawnflags = g.ents[self_].spawnflags;
    let activator_client = activator.and_then(|a| g.ents[a].client.get());
    if (spawnflags & 1) != 0 {
        if let Some(c) = activator_client {
            if g.clients[c].sess.sessionTeam != TEAM_RED {
                return;
            }
        }
    }
    if (spawnflags & 2) != 0 {
        if let Some(c) = activator_client {
            if g.clients[c].sess.sessionTeam != TEAM_BLUE {
                return;
            }
        }
    }
    if (spawnflags & 4) != 0 {
        let target = g.ents[self_].target;
        if let Some(ent) = G_PickTarget(target, g) {
            if let Some(use_) = g.ents[ent].use_ {
                use_(ent, self_, activator, g);
            }
        }
        return;
    }
    G_UseTargets(self_, activator, g);
}

pub fn SP_target_relay(self_: EntNum, g: &mut Game) {
    g.ents[self_].use_ = Some(target_relay_use);
}

//==========================================================

/*QUAKED target_kill (.5 .5 .5) (-8 -8 -8) (8 8 8)
Kills the activator.
*/
pub fn target_kill_use(_self: EntNum, _other: EntNum, activator: Option<EntNum>, g: &mut Game) {
    let Some(activator) = activator else {
        return;
    };
    G_Damage(activator, None, None, None, None, 100000, DAMAGE_NO_PROTECTION, MOD_TELEFRAG, g);
}

pub fn SP_target_kill(self_: EntNum, g: &mut Game) {
    g.ents[self_].use_ = Some(target_kill_use);
}

/*QUAKED target_position (0 0.5 0) (-4 -4 -4) (4 4 4)
Used as a positional target for in-game calculation, like jumppad targets.
*/
pub fn SP_target_position(self_: EntNum, g: &mut Game) {
    let origin = g.ents[self_].s.origin;
    G_SetOrigin(self_, &origin, g);
}

fn target_location_linkup(_ent: EntNum, g: &mut Game) {
    let mut i: c_int;
    let mut n: c_int;

    if g.level.locationLinked != 0 {
        return;
    }

    g.level.locationLinked = qtrue;

    g.level.locationHead = EntIdx::NONE;

    trap_SetConfigstring(CS_LOCATIONS, c"unknown");

    i = 0;
    n = 1;
    while i < g.level.num_entities {
        let ent = i as usize;
        if let Some(classname) = g.ents[ent].classname {
            if Q_stricmp(classname, c"target_location") == 0 {
                // lets overload some variables!
                g.ents[ent].health = n; // use for location marking
                trap_SetConfigstring(CS_LOCATIONS + n, g.ents[ent].message);
                n += 1;
                g.ents[ent].nextTrain = g.level.locationHead;
                g.level.locationHead = EntIdx::some(ent);
            }
        }
        i += 1;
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
pub fn SP_target_location(self_: EntNum, g: &mut Game) {
    g.ents[self_].think = Some(target_location_linkup);
    g.ents[self_].nextthink = g.level.time.wrapping_add(200); // Let them all spawn first

    let origin = g.ents[self_].s.origin;
    G_SetOrigin(self_, &origin, g);
}
