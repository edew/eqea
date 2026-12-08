//! g_active.c: what happens to a client every frame. ClientThink runs a
//! client's usercmd through Pmove and handles the events, triggers and
//! touches that result; ClientEndFrame (once per server frame) applies the
//! world effects (drowning, lava), the damage feedback and the timers, and
//! builds the entity state sent to the other clients.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
//!
//! Found in the C:
//! - ClientThink_real: with pmove_fixed (or a client's pmoveFixed) set and
//!   pmove_msec 0 (the cvar is clamped to 8..33 only through
//!   trap_Cvar_Set, so the vmCvar keeps 0 until the next G_UpdateCvars),
//!   the C divides by zero (SIGFPE; and Pmove would loop forever with a
//!   0 msec step). Here that is a G_Error.

use super::*;

// (the C's local `pm` is `pm_` here: bg_local.h's global `pm` is in scope)

#[inline(always)]
unsafe fn g_ent(n: c_int) -> *mut gentity_t {
    (addr_of_mut!(g_entities) as *mut gentity_t).offset(n as isize)
}

#[inline(always)]
unsafe fn bg_item(n: c_int) -> *mut gitem_t {
    (addr_of_mut!(bg_itemlist) as *mut gitem_t).offset(n as isize)
}

/*
===============
G_DamageFeedback

Called just before a snapshot is sent to the given player.
Totals up all damage and generates both the player_state_t
damage values to that client for pain blends and kicks, and
global pain sound events for all clients.
===============
*/
#[no_mangle]
pub unsafe extern "C" fn P_DamageFeedback(player: *mut gentity_t) {
    let client: *mut gclient_t;
    let mut count: f32;
    let mut angles: vec3_t = [0.0; 3];

    client = (*player).client;
    if (*client).ps.pm_type == PM_DEAD {
        return;
    }

    // total points of damage shot at the player this frame
    count = (*client).damage_blood.wrapping_add((*client).damage_armor) as f32;
    if count == 0.0 {
        return; // didn't take any damage
    }

    if count > 255.0 {
        count = 255.0;
    }

    // send the information to the client

    // world damage (falling, slime, etc) uses a special code
    // to make the blend blob centered instead of positional
    if (*client).damage_fromWorld != 0 {
        (*client).ps.damagePitch = 255;
        (*client).ps.damageYaw = 255;

        (*client).damage_fromWorld = qfalse;
    } else {
        vectoangles((*client).damage_from.as_ptr(), angles.as_mut_ptr());
        (*client).ps.damagePitch = c_dtoi(angles[PITCH] as f64 / 360.0 * 256.0);
        (*client).ps.damageYaw = c_dtoi(angles[YAW] as f64 / 360.0 * 256.0);
    }

    // play an apropriate pain sound
    if (level.time > (*player).pain_debounce_time) && ((*player).flags & FL_GODMODE) == 0 {
        (*player).pain_debounce_time = level.time.wrapping_add(700);
        G_AddEvent(player, EV_PAIN, (*player).health);
        (*client).ps.damageEvent = (*client).ps.damageEvent.wrapping_add(1);
    }

    (*client).ps.damageCount = c_ftoi(count);

    //
    // clear totals
    //
    (*client).damage_blood = 0;
    (*client).damage_armor = 0;
    (*client).damage_knockback = 0;
}

/*
=============
P_WorldEffects

Check for lava / slime contents and drowning
=============
*/
#[no_mangle]
pub unsafe extern "C" fn P_WorldEffects(ent: *mut gentity_t) {
    let envirosuit: qboolean;
    let waterlevel: c_int;
    let client = (*ent).client;

    if (*client).noclip != 0 {
        (*client).airOutTime = level.time.wrapping_add(12000); // don't need air
        return;
    }

    waterlevel = (*ent).waterlevel;

    envirosuit = ((*client).ps.powerups[PW_BATTLESUIT as usize] > level.time) as qboolean;

    //
    // check for drowning
    //
    if waterlevel == 3 {
        // envirosuit give air
        if envirosuit != 0 {
            (*client).airOutTime = level.time.wrapping_add(10000);
        }

        // if out of air, start drowning
        if (*client).airOutTime < level.time {
            // drown!
            (*client).airOutTime = (*client).airOutTime.wrapping_add(1000);
            if (*ent).health > 0 {
                // take more damage the longer underwater
                (*ent).damage = (*ent).damage.wrapping_add(2);
                if (*ent).damage > 15 {
                    (*ent).damage = 15;
                }

                // play a gurp sound instead of a normal pain sound
                if (*ent).health <= (*ent).damage {
                    G_Sound(ent, CHAN_VOICE, G_SoundIndex(c!("*drown.wav") as *mut c_char));
                } else if rand() & 1 != 0 {
                    G_Sound(ent, CHAN_VOICE, G_SoundIndex(c!("sound/player/gurp1.wav") as *mut c_char));
                } else {
                    G_Sound(ent, CHAN_VOICE, G_SoundIndex(c!("sound/player/gurp2.wav") as *mut c_char));
                }

                // don't play a normal pain sound
                (*ent).pain_debounce_time = level.time.wrapping_add(200);

                G_Damage(ent, null_mut(), null_mut(), null_mut(), null_mut(), (*ent).damage, DAMAGE_NO_ARMOR, MOD_WATER);
            }
        }
    } else {
        (*client).airOutTime = level.time.wrapping_add(12000);
        (*ent).damage = 2;
    }

    //
    // check for sizzle damage (move to pmove?)
    //
    if waterlevel != 0 && ((*ent).watertype & (CONTENTS_LAVA | CONTENTS_SLIME)) != 0 {
        if (*ent).health > 0 && (*ent).pain_debounce_time <= level.time {
            if envirosuit != 0 {
                G_AddEvent(ent, EV_POWERUP_BATTLESUIT, 0);
            } else {
                if (*ent).watertype & CONTENTS_LAVA != 0 {
                    G_Damage(ent, null_mut(), null_mut(), null_mut(), null_mut(), 30i32.wrapping_mul(waterlevel), 0, MOD_LAVA);
                }

                if (*ent).watertype & CONTENTS_SLIME != 0 {
                    G_Damage(ent, null_mut(), null_mut(), null_mut(), null_mut(), 10i32.wrapping_mul(waterlevel), 0, MOD_SLIME);
                }
            }
        }
    }
}

/*
===============
G_SetClientSound
===============
*/
#[no_mangle]
pub unsafe extern "C" fn G_SetClientSound(ent: *mut gentity_t) {
    #[cfg(missionpack)]
    {
        if (*ent).s.eFlags & EF_TICKING != 0 {
            (*(*ent).client).ps.loopSound = G_SoundIndex(c!("sound/weapons/proxmine/wstbtick.wav") as *mut c_char);
            return;
        }
    }
    if (*ent).waterlevel != 0 && ((*ent).watertype & (CONTENTS_LAVA | CONTENTS_SLIME)) != 0 {
        (*(*ent).client).ps.loopSound = level.snd_fry;
    } else {
        (*(*ent).client).ps.loopSound = 0;
    }
}

//==============================================================

/*
==============
ClientImpacts
==============
*/
#[no_mangle]
pub unsafe extern "C" fn ClientImpacts(ent: *mut gentity_t, pm_: *mut pmove_t) {
    let mut i: c_int;
    let mut j: c_int;
    let mut trace: trace_t = core::mem::zeroed();
    let mut other: *mut gentity_t;

    memset(addr_of_mut!(trace) as *mut c_void, 0, size_of::<trace_t>());
    i = 0;
    while i < (*pm_).numtouch {
        j = 0;
        while j < i {
            if (*pm_).touchents[j as usize] == (*pm_).touchents[i as usize] {
                break;
            }
            j += 1;
        }
        if j != i {
            i += 1;
            continue; // duplicated
        }
        other = g_ent((*pm_).touchents[i as usize]);

        if ((*ent).r.svFlags & SVF_BOT) != 0 && (*ent).touch.is_some() {
            ((*ent).touch.unwrap())(ent, other, &mut trace);
        }

        if (*other).touch.is_none() {
            i += 1;
            continue;
        }

        ((*other).touch.unwrap())(other, ent, &mut trace);
        i += 1;
    }
}

/*
============
G_TouchTriggers

Find all trigger entities that ent's current position touches.
Spectators will only interact with teleporters.
============
*/
static mut range: vec3_t = [40.0, 40.0, 52.0];

#[no_mangle]
pub unsafe extern "C" fn G_TouchTriggers(ent: *mut gentity_t) {
    let mut i: c_int;
    let num: c_int;
    let mut touch: [c_int; MAX_GENTITIES as usize] = [0; MAX_GENTITIES as usize];
    let mut hit: *mut gentity_t;
    let mut trace: trace_t = core::mem::zeroed();
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];

    if (*ent).client.is_null() {
        return;
    }
    let client = (*ent).client;

    // dead clients don't activate triggers!
    if (*client).ps.stats[STAT_HEALTH as usize] <= 0 {
        return;
    }

    VectorSubtract((*client).ps.origin.as_ptr(), addr_of!(range) as *const vec_t, mins.as_mut_ptr());
    VectorAdd((*client).ps.origin.as_ptr(), addr_of!(range) as *const vec_t, maxs.as_mut_ptr());

    num = trap_EntitiesInBox(mins.as_ptr(), maxs.as_ptr(), touch.as_mut_ptr(), MAX_GENTITIES);

    // can't use ent->absmin, because that has a one unit pad
    VectorAdd((*client).ps.origin.as_ptr(), (*ent).r.mins.as_ptr(), mins.as_mut_ptr());
    VectorAdd((*client).ps.origin.as_ptr(), (*ent).r.maxs.as_ptr(), maxs.as_mut_ptr());

    i = 0;
    while i < num {
        hit = g_ent(touch[i as usize]);
        i += 1;

        if (*hit).touch.is_none() && (*ent).touch.is_none() {
            continue;
        }
        if ((*hit).r.contents & CONTENTS_TRIGGER) == 0 {
            continue;
        }

        // ignore most entities if a spectator
        if (*client).sess.sessionTeam == TEAM_SPECTATOR {
            if (*hit).s.eType != ET_TELEPORT_TRIGGER &&
                // this is ugly but adding a new ET_? type will
                // most likely cause network incompatibilities
                (*hit).touch.map(|f| f as *const ()) != Some(Touch_DoorTrigger as *const ())
            {
                continue;
            }
        }

        // use seperate code for determining if an item is picked up
        // so you don't have to actually contact its bounding box
        if (*hit).s.eType == ET_ITEM {
            if BG_PlayerTouchesItem(&mut (*client).ps, &mut (*hit).s, level.time) == 0 {
                continue;
            }
        } else if trap_EntityContact(mins.as_ptr(), maxs.as_ptr(), hit) == 0 {
            continue;
        }

        memset(addr_of_mut!(trace) as *mut c_void, 0, size_of::<trace_t>());

        if let Some(f) = (*hit).touch {
            f(hit, ent, &mut trace);
        }

        if ((*ent).r.svFlags & SVF_BOT) != 0 && (*ent).touch.is_some() {
            ((*ent).touch.unwrap())(ent, hit, &mut trace);
        }
    }

    // if we didn't touch a jump pad this pmove frame
    if (*client).ps.jumppad_frame != (*client).ps.pmove_framecount {
        (*client).ps.jumppad_frame = 0;
        (*client).ps.jumppad_ent = 0;
    }
}

/*
=================
SpectatorThink
=================
*/
#[no_mangle]
pub unsafe extern "C" fn SpectatorThink(ent: *mut gentity_t, ucmd: *mut usercmd_t) {
    let mut pm_: pmove_t;
    let client: *mut gclient_t;

    client = (*ent).client;

    if (*client).sess.spectatorState != SPECTATOR_FOLLOW {
        (*client).ps.pm_type = PM_SPECTATOR;
        (*client).ps.speed = 400; // faster than normal

        // set up for pmove
        pm_ = core::mem::zeroed();
        memset(addr_of_mut!(pm_) as *mut c_void, 0, size_of::<pmove_t>());
        pm_.ps = &mut (*client).ps;
        pm_.cmd = *ucmd;
        pm_.tracemask = MASK_PLAYERSOLID & !CONTENTS_BODY; // spectators can fly through bodies
        pm_.trace = Some(trap_Trace);
        pm_.pointcontents = Some(trap_PointContents);

        // perform a pmove
        Pmove(&mut pm_);
        // save results of pmove
        VectorCopy((*client).ps.origin.as_ptr(), (*ent).s.origin.as_mut_ptr());

        G_TouchTriggers(ent);
        trap_UnlinkEntity(ent);
    }

    (*client).oldbuttons = (*client).buttons;
    (*client).buttons = (*ucmd).buttons;

    // attack button cycles through spectators
    if ((*client).buttons & BUTTON_ATTACK) != 0 && ((*client).oldbuttons & BUTTON_ATTACK) == 0 {
        Cmd_FollowCycle_f(ent, 1);
    }
}

/*
=================
ClientInactivityTimer

Returns qfalse if the client is dropped
=================
*/
#[no_mangle]
pub unsafe extern "C" fn ClientInactivityTimer(client: *mut gclient_t) -> qboolean {
    if g_inactivity.integer == 0 {
        // give everyone some time, so if the operator sets g_inactivity during
        // gameplay, everyone isn't kicked
        (*client).inactivityTime = level.time.wrapping_add(60 * 1000);
        (*client).inactivityWarning = qfalse;
    } else if (*client).pers.cmd.forwardmove != 0
        || (*client).pers.cmd.rightmove != 0
        || (*client).pers.cmd.upmove != 0
        || ((*client).pers.cmd.buttons & BUTTON_ATTACK) != 0
    {
        (*client).inactivityTime = level.time.wrapping_add(g_inactivity.integer.wrapping_mul(1000));
        (*client).inactivityWarning = qfalse;
    } else if (*client).pers.localClient == 0 {
        if level.time > (*client).inactivityTime {
            trap_DropClient(client.offset_from(level.clients) as c_int, c!("Dropped due to inactivity"));
            return qfalse;
        }
        if level.time > (*client).inactivityTime.wrapping_sub(10000) && (*client).inactivityWarning == 0 {
            (*client).inactivityWarning = qtrue;
            trap_SendServerCommand(
                client.offset_from(level.clients) as c_int,
                c!("cp \"Ten seconds until inactivity drop!\n\""),
            );
        }
    }
    qtrue
}

/*
==================
ClientTimerActions

Actions that happen once a second
==================
*/
#[no_mangle]
pub unsafe extern "C" fn ClientTimerActions(ent: *mut gentity_t, msec: c_int) {
    let client: *mut gclient_t;
    #[cfg(missionpack)]
    let mut maxHealth: c_int;

    client = (*ent).client;
    (*client).timeResidual = (*client).timeResidual.wrapping_add(msec);

    while (*client).timeResidual >= 1000 {
        (*client).timeResidual -= 1000;

        // regenerate
        #[cfg(missionpack)]
        let regen = {
            if (*bg_item((*client).ps.stats[STAT_PERSISTANT_POWERUP as usize])).giTag == PW_GUARD {
                maxHealth = (*client).ps.stats[STAT_MAX_HEALTH as usize] / 2;
            } else if (*client).ps.powerups[PW_REGEN as usize] != 0 {
                maxHealth = (*client).ps.stats[STAT_MAX_HEALTH as usize];
            } else {
                maxHealth = 0;
            }
            if maxHealth != 0 {
                if (*ent).health < maxHealth {
                    (*ent).health = (*ent).health.wrapping_add(15);
                    if (*ent).health as f64 > maxHealth as f64 * 1.1 {
                        (*ent).health = c_dtoi(maxHealth as f64 * 1.1);
                    }
                    G_AddEvent(ent, EV_POWERUP_REGEN, 0);
                } else if (*ent).health < maxHealth.wrapping_mul(2) {
                    (*ent).health = (*ent).health.wrapping_add(5);
                    if (*ent).health > maxHealth.wrapping_mul(2) {
                        (*ent).health = maxHealth.wrapping_mul(2);
                    }
                    G_AddEvent(ent, EV_POWERUP_REGEN, 0);
                }
                true
            } else {
                false
            }
        };
        #[cfg(not(missionpack))]
        let regen = {
            if (*client).ps.powerups[PW_REGEN as usize] != 0 {
                let max = (*client).ps.stats[STAT_MAX_HEALTH as usize];
                if (*ent).health < max {
                    (*ent).health = (*ent).health.wrapping_add(15);
                    if (*ent).health as f64 > max as f64 * 1.1 {
                        (*ent).health = c_dtoi(max as f64 * 1.1);
                    }
                    G_AddEvent(ent, EV_POWERUP_REGEN, 0);
                } else if (*ent).health < max.wrapping_mul(2) {
                    (*ent).health = (*ent).health.wrapping_add(5);
                    if (*ent).health > max.wrapping_mul(2) {
                        (*ent).health = max.wrapping_mul(2);
                    }
                    G_AddEvent(ent, EV_POWERUP_REGEN, 0);
                }
                true
            } else {
                false
            }
        };
        if !regen {
            // count down health when over max
            if (*ent).health > (*client).ps.stats[STAT_MAX_HEALTH as usize] {
                (*ent).health = (*ent).health.wrapping_sub(1);
            }
        }

        // count down armor when over max
        if (*client).ps.stats[STAT_ARMOR as usize] > (*client).ps.stats[STAT_MAX_HEALTH as usize] {
            (*client).ps.stats[STAT_ARMOR as usize] = (*client).ps.stats[STAT_ARMOR as usize].wrapping_sub(1);
        }
    }
    #[cfg(missionpack)]
    {
        if (*bg_item((*client).ps.stats[STAT_PERSISTANT_POWERUP as usize])).giTag == PW_AMMOREGEN {
            let mut w: c_int;
            let mut max: c_int;
            let mut inc: c_int;
            let mut t: c_int;
            let weapList: [c_int; 11] = [
                WP_MACHINEGUN, WP_SHOTGUN, WP_GRENADE_LAUNCHER, WP_ROCKET_LAUNCHER, WP_LIGHTNING, WP_RAILGUN,
                WP_PLASMAGUN, WP_BFG, WP_NAILGUN, WP_PROX_LAUNCHER, WP_CHAINGUN,
            ];
            let weapCount = weapList.len() as c_int;
            //
            for i in 0..weapCount {
                w = weapList[i as usize];

                match w {
                    WP_MACHINEGUN => { max = 50; inc = 4; t = 1000; }
                    WP_SHOTGUN => { max = 10; inc = 1; t = 1500; }
                    WP_GRENADE_LAUNCHER => { max = 10; inc = 1; t = 2000; }
                    WP_ROCKET_LAUNCHER => { max = 10; inc = 1; t = 1750; }
                    WP_LIGHTNING => { max = 50; inc = 5; t = 1500; }
                    WP_RAILGUN => { max = 10; inc = 1; t = 1750; }
                    WP_PLASMAGUN => { max = 50; inc = 5; t = 1500; }
                    WP_BFG => { max = 10; inc = 1; t = 4000; }
                    WP_NAILGUN => { max = 10; inc = 1; t = 1250; }
                    WP_PROX_LAUNCHER => { max = 5; inc = 1; t = 2000; }
                    WP_CHAINGUN => { max = 100; inc = 5; t = 1000; }
                    _ => { max = 0; inc = 0; t = 1000; }
                }
                let wi = w as usize;
                (*client).ammoTimes[wi] = (*client).ammoTimes[wi].wrapping_add(msec);
                if (*client).ps.ammo[wi] >= max {
                    (*client).ammoTimes[wi] = 0;
                }
                if (*client).ammoTimes[wi] >= t {
                    while (*client).ammoTimes[wi] >= t {
                        (*client).ammoTimes[wi] -= t;
                    }
                    (*client).ps.ammo[wi] = (*client).ps.ammo[wi].wrapping_add(inc);
                    if (*client).ps.ammo[wi] > max {
                        (*client).ps.ammo[wi] = max;
                    }
                }
            }
        }
    }
}

/*
====================
ClientIntermissionThink
====================
*/
#[no_mangle]
pub unsafe extern "C" fn ClientIntermissionThink(client: *mut gclient_t) {
    (*client).ps.eFlags &= !EF_TALK;
    (*client).ps.eFlags &= !EF_FIRING;

    // the level will exit when everyone wants to or after timeouts

    // swap and latch button actions
    (*client).oldbuttons = (*client).buttons;
    (*client).buttons = (*client).pers.cmd.buttons;
    if (*client).buttons & (BUTTON_ATTACK | BUTTON_USE_HOLDABLE) & ((*client).oldbuttons ^ (*client).buttons) != 0 {
        // this used to be an ^1 but once a player says ready, it should stick
        (*client).readyToExit = 1;
    }
}

/*
================
ClientEvents

Events will be passed on to the clients for presentation,
but any server game effects are handled here
================
*/
#[no_mangle]
pub unsafe extern "C" fn ClientEvents(ent: *mut gentity_t, mut oldEventSequence: c_int) {
    let mut i: c_int;
    let mut j: c_int;
    let mut event: c_int;
    let client: *mut gclient_t;
    let mut damage: c_int;
    let mut dir: vec3_t = [0.0; 3];
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    //	qboolean	fired;
    let mut item: *mut gitem_t;
    let mut drop: *mut gentity_t;

    client = (*ent).client;

    if oldEventSequence < (*client).ps.eventSequence.wrapping_sub(MAX_PS_EVENTS) {
        oldEventSequence = (*client).ps.eventSequence.wrapping_sub(MAX_PS_EVENTS);
    }
    i = oldEventSequence;
    while i < (*client).ps.eventSequence {
        event = (*client).ps.events[(i & (MAX_PS_EVENTS - 1)) as usize];

        match event {
            EV_FALL_MEDIUM | EV_FALL_FAR => 'fall: {
                if (*ent).s.eType != ET_PLAYER {
                    break 'fall; // not in the player model
                }
                if g_dmflags.integer & DF_NO_FALLING != 0 {
                    break 'fall;
                }
                if event == EV_FALL_FAR {
                    damage = 10;
                } else {
                    damage = 5;
                }
                VectorSet(dir.as_mut_ptr(), 0.0, 0.0, 1.0);
                (*ent).pain_debounce_time = level.time.wrapping_add(200); // no normal pain sound
                G_Damage(ent, null_mut(), null_mut(), null_mut(), null_mut(), damage, 0, MOD_FALLING);
            }

            EV_FIRE_WEAPON => {
                FireWeapon(ent);
            }

            EV_USE_ITEM1 => {
                // teleporter
                // drop flags in CTF
                item = null_mut();
                j = 0;

                if (*(*ent).client).ps.powerups[PW_REDFLAG as usize] != 0 {
                    item = BG_FindItemForPowerup(PW_REDFLAG);
                    j = PW_REDFLAG;
                } else if (*(*ent).client).ps.powerups[PW_BLUEFLAG as usize] != 0 {
                    item = BG_FindItemForPowerup(PW_BLUEFLAG);
                    j = PW_BLUEFLAG;
                } else if (*(*ent).client).ps.powerups[PW_NEUTRALFLAG as usize] != 0 {
                    item = BG_FindItemForPowerup(PW_NEUTRALFLAG);
                    j = PW_NEUTRALFLAG;
                }

                if !item.is_null() {
                    drop = Drop_Item(ent, item, 0.0);
                    // decide how many seconds it has left
                    (*drop).count = (*(*ent).client).ps.powerups[j as usize].wrapping_sub(level.time) / 1000;
                    if (*drop).count < 1 {
                        (*drop).count = 1;
                    }

                    (*(*ent).client).ps.powerups[j as usize] = 0;
                }

                #[cfg(missionpack)]
                {
                    if g_gametype.integer == GT_HARVESTER {
                        if (*(*ent).client).ps.generic1 > 0 {
                            if (*(*ent).client).sess.sessionTeam == TEAM_RED {
                                item = BG_FindItem(c!("Blue Cube"));
                            } else {
                                item = BG_FindItem(c!("Red Cube"));
                            }
                            if !item.is_null() {
                                j = 0;
                                while j < (*(*ent).client).ps.generic1 {
                                    drop = Drop_Item(ent, item, 0.0);
                                    if (*(*ent).client).sess.sessionTeam == TEAM_RED {
                                        (*drop).spawnflags = TEAM_BLUE;
                                    } else {
                                        (*drop).spawnflags = TEAM_RED;
                                    }
                                    j += 1;
                                }
                            }
                            (*(*ent).client).ps.generic1 = 0;
                        }
                    }
                }
                SelectSpawnPoint((*(*ent).client).ps.origin.as_mut_ptr(), origin.as_mut_ptr(), angles.as_mut_ptr());
                TeleportPlayer(ent, origin.as_mut_ptr(), angles.as_mut_ptr());
            }

            EV_USE_ITEM2 => {
                // medkit
                (*ent).health = (*(*ent).client).ps.stats[STAT_MAX_HEALTH as usize].wrapping_add(25);
            }

            #[cfg(missionpack)]
            EV_USE_ITEM3 => {
                // kamikaze
                // make sure the invulnerability is off
                (*(*ent).client).invulnerabilityTime = 0;
                // start the kamikze
                G_StartKamikaze(ent);
            }

            #[cfg(missionpack)]
            EV_USE_ITEM4 => {
                // portal
                if (*(*ent).client).portalID != 0 {
                    DropPortalSource(ent);
                } else {
                    DropPortalDestination(ent);
                }
            }
            #[cfg(missionpack)]
            EV_USE_ITEM5 => {
                // invulnerability
                (*(*ent).client).invulnerabilityTime = level.time.wrapping_add(10000);
            }

            _ => {}
        }
        i += 1;
    }
}

/*
==============
StuckInOtherClient
==============
*/
#[cfg(missionpack)]
unsafe fn StuckInOtherClient(ent: *mut gentity_t) -> c_int {
    let mut ent2: *mut gentity_t;

    ent2 = g_ent(0);
    let mut i = 0;
    while i < MAX_CLIENTS {
        let e2 = ent2;
        i += 1;
        ent2 = ent2.add(1);
        if e2 == ent {
            continue;
        }
        if (*e2).inuse == 0 {
            continue;
        }
        if (*e2).client.is_null() {
            continue;
        }
        if (*e2).health <= 0 {
            continue;
        }
        //
        if (*e2).r.absmin[0] > (*ent).r.absmax[0] {
            continue;
        }
        if (*e2).r.absmin[1] > (*ent).r.absmax[1] {
            continue;
        }
        if (*e2).r.absmin[2] > (*ent).r.absmax[2] {
            continue;
        }
        if (*e2).r.absmax[0] < (*ent).r.absmin[0] {
            continue;
        }
        if (*e2).r.absmax[1] < (*ent).r.absmin[1] {
            continue;
        }
        if (*e2).r.absmax[2] < (*ent).r.absmin[2] {
            continue;
        }
        return qtrue;
    }
    qfalse
}

// void BotTestSolid(vec3_t origin); (a prototype the C never uses)

/*
==============
SendPendingPredictableEvents
==============
*/
#[no_mangle]
pub unsafe extern "C" fn SendPendingPredictableEvents(ps: *mut playerState_t) {
    let t: *mut gentity_t;
    let event: c_int;
    let seq: c_int;
    let extEvent: c_int;
    let number: c_int;

    // if there are still events pending
    if (*ps).entityEventSequence < (*ps).eventSequence {
        // create a temporary entity for this event which is sent to everyone
        // except the client who generated the event
        seq = (*ps).entityEventSequence & (MAX_PS_EVENTS - 1);
        event = (*ps).events[seq as usize] | (((*ps).entityEventSequence & 3) << 8);
        // set external event to zero before calling BG_PlayerStateToEntityState
        extEvent = (*ps).externalEvent;
        (*ps).externalEvent = 0;
        // create temporary entity for event
        t = G_TempEntity((*ps).origin.as_mut_ptr(), event);
        number = (*t).s.number;
        BG_PlayerStateToEntityState(ps, &mut (*t).s, qtrue);
        (*t).s.number = number;
        (*t).s.eType = ET_EVENTS.wrapping_add(event);
        (*t).s.eFlags |= EF_PLAYER_EVENT;
        (*t).s.otherEntityNum = (*ps).clientNum;
        // send to everyone except the client who generated the event
        (*t).r.svFlags |= SVF_NOTSINGLECLIENT;
        (*t).r.singleClient = (*ps).clientNum;
        // set back external event
        (*ps).externalEvent = extEvent;
    }
}

/*
==============
ClientThink

This will be called once for each client frame, which will
usually be a couple times for each server frame on fast clients.

If "g_synchronousClients 1" is set, this will be called exactly
once for each server frame, which makes for smooth demo recording.
==============
*/
#[no_mangle]
pub unsafe extern "C" fn ClientThink_real(ent: *mut gentity_t) {
    let client: *mut gclient_t;
    let mut pm_: pmove_t;
    let oldEventSequence: c_int;
    let mut msec: c_int;
    let ucmd: *mut usercmd_t;

    client = (*ent).client;

    // don't think if the client is not yet connected (and thus not yet spawned in)
    if (*client).pers.connected != CON_CONNECTED {
        return;
    }
    // mark the time, so the connection sprite can be removed
    ucmd = &mut (*(*ent).client).pers.cmd;

    // sanity check the command time to prevent speedup cheating
    if (*ucmd).serverTime > level.time.wrapping_add(200) {
        (*ucmd).serverTime = level.time.wrapping_add(200);
        //		G_Printf("serverTime <<<<<\n" );
    }
    if (*ucmd).serverTime < level.time.wrapping_sub(1000) {
        (*ucmd).serverTime = level.time.wrapping_sub(1000);
        //		G_Printf("serverTime >>>>>\n" );
    }

    msec = (*ucmd).serverTime.wrapping_sub((*client).ps.commandTime);
    // following others may result in bad times, but we still want
    // to check for follow toggles
    if msec < 1 && (*client).sess.spectatorState != SPECTATOR_FOLLOW {
        return;
    }
    if msec > 200 {
        msec = 200;
    }

    if pmove_msec.integer < 8 {
        trap_Cvar_Set(c!("pmove_msec"), c!("8"));
    } else if pmove_msec.integer > 33 {
        trap_Cvar_Set(c!("pmove_msec"), c!("33"));
    }

    if pmove_fixed.integer != 0 || (*client).pers.pmoveFixed != 0 {
        let pm_msec = pmove_msec.integer;
        if pm_msec == 0 {
            // the C divides by zero here (see the module comment)
            G_Error(c!("ClientThink_real: pmove_msec 0"));
            return;
        }
        (*ucmd).serverTime =
            ((*ucmd).serverTime.wrapping_add(pm_msec).wrapping_sub(1).wrapping_div(pm_msec)).wrapping_mul(pm_msec);
        //if (ucmd->serverTime - client->ps.commandTime <= 0)
        //	return;
    }

    //
    // check for exiting intermission
    //
    if level.intermissiontime != 0 {
        ClientIntermissionThink(client);
        return;
    }

    // spectators don't do much
    if (*client).sess.sessionTeam == TEAM_SPECTATOR {
        if (*client).sess.spectatorState == SPECTATOR_SCOREBOARD {
            return;
        }
        SpectatorThink(ent, ucmd);
        return;
    }

    // check for inactivity timer, but never drop the local client of a non-dedicated server
    if ClientInactivityTimer(client) == 0 {
        return;
    }

    // clear the rewards if time
    if level.time > (*client).rewardTime {
        (*client).ps.eFlags &= !(EF_AWARD_IMPRESSIVE
            | EF_AWARD_EXCELLENT
            | EF_AWARD_GAUNTLET
            | EF_AWARD_ASSIST
            | EF_AWARD_DEFEND
            | EF_AWARD_CAP);
    }

    if (*client).noclip != 0 {
        (*client).ps.pm_type = PM_NOCLIP;
    } else if (*client).ps.stats[STAT_HEALTH as usize] <= 0 {
        (*client).ps.pm_type = PM_DEAD;
    } else {
        (*client).ps.pm_type = PM_NORMAL;
    }

    (*client).ps.gravity = c_ftoi(g_gravity.value);

    // set speed
    (*client).ps.speed = c_ftoi(g_speed.value);

    #[cfg(missionpack)]
    let scout = (*bg_item((*client).ps.stats[STAT_PERSISTANT_POWERUP as usize])).giTag == PW_SCOUT;
    #[cfg(not(missionpack))]
    let scout = false;
    if scout {
        (*client).ps.speed = c_dtoi((*client).ps.speed as f64 * 1.5);
    } else if (*client).ps.powerups[PW_HASTE as usize] != 0 {
        (*client).ps.speed = c_dtoi((*client).ps.speed as f64 * 1.3);
    }

    // Let go of the hook if we aren't firing
    if (*client).ps.weapon == WP_GRAPPLING_HOOK && !(*client).hook.is_null() && ((*ucmd).buttons & BUTTON_ATTACK) == 0 {
        Weapon_HookFree((*client).hook);
    }

    // set up for pmove
    oldEventSequence = (*client).ps.eventSequence;

    pm_ = core::mem::zeroed();
    memset(addr_of_mut!(pm_) as *mut c_void, 0, size_of::<pmove_t>());

    // check for the hit-scan gauntlet, don't let the action
    // go through as an attack unless it actually hits something
    if (*client).ps.weapon == WP_GAUNTLET
        && ((*ucmd).buttons & BUTTON_TALK) == 0
        && ((*ucmd).buttons & BUTTON_ATTACK) != 0
        && (*client).ps.weaponTime <= 0
    {
        pm_.gauntletHit = CheckGauntletAttack(ent);
    }

    if (*ent).flags & FL_FORCE_GESTURE != 0 {
        (*ent).flags &= !FL_FORCE_GESTURE;
        (*(*ent).client).pers.cmd.buttons |= BUTTON_GESTURE;
    }

    #[cfg(missionpack)]
    {
        // check for invulnerability expansion before doing the Pmove
        if (*client).ps.powerups[PW_INVULNERABILITY as usize] != 0 {
            if ((*client).ps.pm_flags & PMF_INVULEXPAND) == 0 {
                let mins: vec3_t = [-42.0, -42.0, -42.0];
                let maxs: vec3_t = [42.0, 42.0, 42.0];
                let mut oldmins: vec3_t = [0.0; 3];
                let mut oldmaxs: vec3_t = [0.0; 3];

                VectorCopy((*ent).r.mins.as_ptr(), oldmins.as_mut_ptr());
                VectorCopy((*ent).r.maxs.as_ptr(), oldmaxs.as_mut_ptr());
                // expand
                VectorCopy(mins.as_ptr(), (*ent).r.mins.as_mut_ptr());
                VectorCopy(maxs.as_ptr(), (*ent).r.maxs.as_mut_ptr());
                trap_LinkEntity(ent);
                // check if this would get anyone stuck in this player
                if StuckInOtherClient(ent) == 0 {
                    // set flag so the expanded size will be set in PM_CheckDuck
                    (*client).ps.pm_flags |= PMF_INVULEXPAND;
                }
                // set back
                VectorCopy(oldmins.as_ptr(), (*ent).r.mins.as_mut_ptr());
                VectorCopy(oldmaxs.as_ptr(), (*ent).r.maxs.as_mut_ptr());
                trap_LinkEntity(ent);
            }
        }
    }

    pm_.ps = &mut (*client).ps;
    pm_.cmd = *ucmd;
    if (*pm_.ps).pm_type == PM_DEAD {
        pm_.tracemask = MASK_PLAYERSOLID & !CONTENTS_BODY;
    } else if (*ent).r.svFlags & SVF_BOT != 0 {
        pm_.tracemask = MASK_PLAYERSOLID | CONTENTS_BOTCLIP;
    } else {
        pm_.tracemask = MASK_PLAYERSOLID;
    }
    pm_.trace = Some(trap_Trace);
    pm_.pointcontents = Some(trap_PointContents);
    pm_.debugLevel = g_debugMove.integer;
    pm_.noFootsteps = ((g_dmflags.integer & DF_NO_FOOTSTEPS) > 0) as qboolean;

    pm_.pmove_fixed = pmove_fixed.integer | (*client).pers.pmoveFixed;
    pm_.pmove_msec = pmove_msec.integer;

    VectorCopy((*client).ps.origin.as_ptr(), (*client).oldOrigin.as_mut_ptr());

    #[cfg(missionpack)]
    {
        if level.intermissionQueued != 0 && g_singlePlayer.integer != 0 {
            if level.time.wrapping_sub(level.intermissionQueued) >= 1000 {
                pm_.cmd.buttons = 0;
                pm_.cmd.forwardmove = 0;
                pm_.cmd.rightmove = 0;
                pm_.cmd.upmove = 0;
                if level.time.wrapping_sub(level.intermissionQueued) >= 2000
                    && level.time.wrapping_sub(level.intermissionQueued) <= 2500
                {
                    trap_SendConsoleCommand(EXEC_APPEND, c!("centerview\n"));
                }
                (*(*ent).client).ps.pm_type = PM_SPINTERMISSION;
            }
        }
        Pmove(&mut pm_);
    }
    #[cfg(not(missionpack))]
    {
        Pmove(&mut pm_);
    }

    // save results of pmove
    if (*(*ent).client).ps.eventSequence != oldEventSequence {
        (*ent).eventTime = level.time;
    }
    if g_smoothClients.integer != 0 {
        BG_PlayerStateToEntityStateExtraPolate(&mut (*(*ent).client).ps, &mut (*ent).s, (*(*ent).client).ps.commandTime, qtrue);
    } else {
        BG_PlayerStateToEntityState(&mut (*(*ent).client).ps, &mut (*ent).s, qtrue);
    }
    SendPendingPredictableEvents(&mut (*(*ent).client).ps);

    if ((*(*ent).client).ps.eFlags & EF_FIRING) == 0 {
        (*client).fireHeld = qfalse; // for grapple
    }

    // use the snapped origin for linking so it matches client predicted versions
    VectorCopy((*ent).s.pos.trBase.as_ptr(), (*ent).r.currentOrigin.as_mut_ptr());

    VectorCopy(pm_.mins.as_ptr(), (*ent).r.mins.as_mut_ptr());
    VectorCopy(pm_.maxs.as_ptr(), (*ent).r.maxs.as_mut_ptr());

    (*ent).waterlevel = pm_.waterlevel;
    (*ent).watertype = pm_.watertype;

    // execute client events
    ClientEvents(ent, oldEventSequence);

    // link entity now, after any personal teleporters have been used
    trap_LinkEntity(ent);
    if (*(*ent).client).noclip == 0 {
        G_TouchTriggers(ent);
    }

    // NOTE: now copy the exact origin over otherwise clients can be snapped into solid
    VectorCopy((*(*ent).client).ps.origin.as_ptr(), (*ent).r.currentOrigin.as_mut_ptr());

    //test for solid areas in the AAS file
    BotTestAAS((*ent).r.currentOrigin.as_mut_ptr());

    // touch other objects
    ClientImpacts(ent, &mut pm_);

    // save results of triggers and client events
    if (*(*ent).client).ps.eventSequence != oldEventSequence {
        (*ent).eventTime = level.time;
    }

    // swap and latch button actions
    (*client).oldbuttons = (*client).buttons;
    (*client).buttons = (*ucmd).buttons;
    (*client).latched_buttons |= (*client).buttons & !(*client).oldbuttons;

    // check for respawning
    if (*client).ps.stats[STAT_HEALTH as usize] <= 0 {
        // wait for the attack button to be pressed
        if level.time > (*client).respawnTime {
            // forcerespawn is to prevent users from waiting out powerups
            if g_forcerespawn.integer > 0
                && level.time.wrapping_sub((*client).respawnTime) > g_forcerespawn.integer.wrapping_mul(1000)
            {
                respawn(ent);
                return;
            }

            // pressing attack or use is the normal respawn method
            if (*ucmd).buttons & (BUTTON_ATTACK | BUTTON_USE_HOLDABLE) != 0 {
                respawn(ent);
            }
        }
        return;
    }

    // perform once-a-second actions
    ClientTimerActions(ent, msec);
}

/*
==================
ClientThink

A new command has arrived from the client
==================
*/
#[no_mangle]
pub unsafe extern "C" fn ClientThink(clientNum: c_int) {
    let ent: *mut gentity_t;

    ent = g_ent(clientNum);
    trap_GetUsercmd(clientNum, &mut (*(*ent).client).pers.cmd);

    // mark the time we got info, so we can display the
    // phone jack if they don't get any for a while
    (*(*ent).client).lastCmdTime = level.time;

    if ((*ent).r.svFlags & SVF_BOT) == 0 && g_synchronousClients.integer == 0 {
        ClientThink_real(ent);
    }
}

#[no_mangle]
pub unsafe extern "C" fn G_RunClient(ent: *mut gentity_t) {
    if ((*ent).r.svFlags & SVF_BOT) == 0 && g_synchronousClients.integer == 0 {
        return;
    }
    (*(*ent).client).pers.cmd.serverTime = level.time;
    ClientThink_real(ent);
}

/*
==================
SpectatorClientEndFrame

==================
*/
#[no_mangle]
pub unsafe extern "C" fn SpectatorClientEndFrame(ent: *mut gentity_t) {
    let cl: *mut gclient_t;

    // if we are doing a chase cam or a remote view, grab the latest info
    if (*(*ent).client).sess.spectatorState == SPECTATOR_FOLLOW {
        let mut clientNum: c_int;
        let flags: c_int;

        clientNum = (*(*ent).client).sess.spectatorClient;

        // team follow1 and team follow2 go to whatever clients are playing
        if clientNum == -1 {
            clientNum = level.follow1;
        } else if clientNum == -2 {
            clientNum = level.follow2;
        }
        if clientNum >= 0 {
            cl = level.clients.offset(clientNum as isize);
            if (*cl).pers.connected == CON_CONNECTED && (*cl).sess.sessionTeam != TEAM_SPECTATOR {
                flags = ((*cl).ps.eFlags & !(EF_VOTED | EF_TEAMVOTED))
                    | ((*(*ent).client).ps.eFlags & (EF_VOTED | EF_TEAMVOTED));
                (*(*ent).client).ps = (*cl).ps;
                (*(*ent).client).ps.pm_flags |= PMF_FOLLOW;
                (*(*ent).client).ps.eFlags = flags;
                return;
            } else {
                // drop them to free spectators unless they are dedicated camera followers
                if (*(*ent).client).sess.spectatorClient >= 0 {
                    (*(*ent).client).sess.spectatorState = SPECTATOR_FREE;
                    ClientBegin((*ent).client.offset_from(level.clients) as c_int);
                }
            }
        }
    }

    if (*(*ent).client).sess.spectatorState == SPECTATOR_SCOREBOARD {
        (*(*ent).client).ps.pm_flags |= PMF_SCOREBOARD;
    } else {
        (*(*ent).client).ps.pm_flags &= !PMF_SCOREBOARD;
    }
}

/*
==============
ClientEndFrame

Called at the end of each server frame for each connected client
A fast client will have multiple ClientThink for each ClientEdFrame,
while a slow client may have multiple ClientEndFrame between ClientThink.
==============
*/
#[no_mangle]
pub unsafe extern "C" fn ClientEndFrame(ent: *mut gentity_t) {
    let mut i: c_int;
    let _pers: *mut clientPersistant_t;

    if (*(*ent).client).sess.sessionTeam == TEAM_SPECTATOR {
        SpectatorClientEndFrame(ent);
        return;
    }

    _pers = &mut (*(*ent).client).pers;

    // turn off any expired powerups
    i = 0;
    while i < MAX_POWERUPS {
        if (*(*ent).client).ps.powerups[i as usize] < level.time {
            (*(*ent).client).ps.powerups[i as usize] = 0;
        }
        i += 1;
    }

    #[cfg(missionpack)]
    {
        let client = (*ent).client;
        // set powerup for player animation
        if (*bg_item((*client).ps.stats[STAT_PERSISTANT_POWERUP as usize])).giTag == PW_GUARD {
            (*client).ps.powerups[PW_GUARD as usize] = level.time;
        }
        if (*bg_item((*client).ps.stats[STAT_PERSISTANT_POWERUP as usize])).giTag == PW_SCOUT {
            (*client).ps.powerups[PW_SCOUT as usize] = level.time;
        }
        if (*bg_item((*client).ps.stats[STAT_PERSISTANT_POWERUP as usize])).giTag == PW_DOUBLER {
            (*client).ps.powerups[PW_DOUBLER as usize] = level.time;
        }
        if (*bg_item((*client).ps.stats[STAT_PERSISTANT_POWERUP as usize])).giTag == PW_AMMOREGEN {
            (*client).ps.powerups[PW_AMMOREGEN as usize] = level.time;
        }
        if (*client).invulnerabilityTime > level.time {
            (*client).ps.powerups[PW_INVULNERABILITY as usize] = level.time;
        }
    }

    // save network bandwidth
    // #if 0
    //	if ( !g_synchronousClients->integer && ent->client->ps.pm_type == PM_NORMAL ) {
    //		// FIXME: this must change eventually for non-sync demo recording
    //		VectorClear( ent->client->ps.viewangles );
    //	}
    // #endif

    //
    // If the end of unit layout is displayed, don't give
    // the player any normal movement attributes
    //
    if level.intermissiontime != 0 {
        return;
    }

    // burn from lava, etc
    P_WorldEffects(ent);

    // apply all the damage taken this frame
    P_DamageFeedback(ent);

    // add the EF_CONNECTION flag if we haven't gotten commands recently
    if level.time.wrapping_sub((*(*ent).client).lastCmdTime) > 1000 {
        (*ent).s.eFlags |= EF_CONNECTION;
    } else {
        (*ent).s.eFlags &= !EF_CONNECTION;
    }

    (*(*ent).client).ps.stats[STAT_HEALTH as usize] = (*ent).health; // FIXME: get rid of ent->health...

    G_SetClientSound(ent);

    // set the latest infor
    if g_smoothClients.integer != 0 {
        BG_PlayerStateToEntityStateExtraPolate(&mut (*(*ent).client).ps, &mut (*ent).s, (*(*ent).client).ps.commandTime, qtrue);
    } else {
        BG_PlayerStateToEntityState(&mut (*(*ent).client).ps, &mut (*ent).s, qtrue);
    }
    SendPendingPredictableEvents(&mut (*(*ent).client).ps);

    // set the bit for the reachability area the client is currently in
    //	i = trap_AAS_PointReachabilityAreaIndex( ent->client->ps.origin );
    //	ent->client->areabits[i >> 3] |= 1 << (i & 7);
}
