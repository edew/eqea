//! cg_playerstate.c: this file acts on changes in a new playerState_t.
//! With normal play, this will be done after local prediction, but when
//! following another player or playing back a demo, it will be checked
//! when the snapshot transitions like all the other entities: low ammo,
//! damage feedback, respawns, the playerstate's events, hit, reward, lead
//! and limit sounds, and the ducking view height.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const PS_EVENT_MASK: c_int = MAX_PS_EVENTS - 1;
const PREDICTED_EVENT_MASK: c_int = MAX_PREDICTED_EVENTS - 1;

/// CG_CheckAmmo: if the ammo has gone low enough to generate the warning,
/// play a sound
pub unsafe extern "C-unwind" fn CG_CheckAmmo(mut cx: Cx) {
    // see about how many seconds of ammo we have remaining
    let weapons = (*cx.cg.snap).ps.stats[STAT_WEAPONS as usize];
    let mut total: c_int = 0;
    for i in WP_MACHINEGUN..WP_NUM_WEAPONS {
        if weapons & (1 << i) == 0 {
            continue;
        }
        let ammo = (*cx.cg.snap).ps.ammo[i as usize];
        match i {
            WP_ROCKET_LAUNCHER | WP_GRENADE_LAUNCHER | WP_RAILGUN | WP_SHOTGUN => {
                total = total.wrapping_add(ammo.wrapping_mul(1000));
            }
            #[cfg(missionpack)]
            WP_PROX_LAUNCHER => {
                total = total.wrapping_add(ammo.wrapping_mul(1000));
            }
            _ => {
                total = total.wrapping_add(ammo.wrapping_mul(200));
            }
        }
        if total >= 5000 {
            cx.cg.lowAmmoWarning = 0;
            return;
        }
    }

    let previous = cx.cg.lowAmmoWarning;

    if total == 0 {
        cx.cg.lowAmmoWarning = 2;
    } else {
        cx.cg.lowAmmoWarning = 1;
    }

    // play a sound on transitions
    if cx.cg.lowAmmoWarning != previous {
        trap_S_StartLocalSound(cx.cgs.media.noAmmoSound, CHAN_LOCAL_SOUND as c_int);
    }
}

pub unsafe extern "C-unwind" fn CG_DamageFeedback(mut cx: Cx, yawByte: c_int, pitchByte: c_int, damage: c_int) {
    let mut dir: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];

    // show the attacking player's head and name in corner
    cx.cg.attackerTime = cx.cg.time;

    // the lower on health you are, the greater the view kick will be
    let health = (*cx.cg.snap).ps.stats[STAT_HEALTH as usize];
    let scale: f32 = if health < 40 { 1.0 } else { (40.0 / health as f64) as f32 };
    let mut kick: f32 = damage as f32 * scale;

    if kick < 5.0 {
        kick = 5.0;
    }
    if kick > 10.0 {
        kick = 10.0;
    }

    // if yaw and pitch are both 255, make the damage always centered (falling, etc)
    if yawByte == 255 && pitchByte == 255 {
        cx.cg.damageX = 0.0;
        cx.cg.damageY = 0.0;
        cx.cg.v_dmg_roll = 0.0;
        cx.cg.v_dmg_pitch = -kick;
    } else {
        // positional
        let pitch = (pitchByte as f64 / 255.0 * 360.0) as f32;
        let yaw = (yawByte as f64 / 255.0 * 360.0) as f32;

        angles[PITCH] = pitch;
        angles[YAW] = yaw;
        angles[ROLL] = 0.0;

        AngleVectors(angles.as_ptr(), dir.as_mut_ptr(), null_mut(), null_mut());
        VectorSubtract(addr_of!(vec3_origin) as *const f32, dir.as_ptr(), dir.as_mut_ptr());

        let mut front = DotProduct(dir.as_ptr(), cx.cg.refdef.viewaxis[0].as_ptr());
        let left = DotProduct(dir.as_ptr(), cx.cg.refdef.viewaxis[1].as_ptr());
        let up = DotProduct(dir.as_ptr(), cx.cg.refdef.viewaxis[2].as_ptr());

        dir[0] = front;
        dir[1] = left;
        dir[2] = 0.0;
        let mut dist = VectorLength(dir.as_ptr());
        if (dist as f64) < 0.1 {
            dist = 0.1f32;
        }

        cx.cg.v_dmg_roll = kick * left;

        cx.cg.v_dmg_pitch = -kick * front;

        if front as f64 <= 0.1 {
            front = 0.1f32;
        }
        cx.cg.damageX = -left / front;
        cx.cg.damageY = up / dist;
    }

    // clamp the position
    if cx.cg.damageX > 1.0 {
        cx.cg.damageX = 1.0;
    }
    if cx.cg.damageX < -1.0 {
        cx.cg.damageX = -1.0;
    }

    if cx.cg.damageY > 1.0 {
        cx.cg.damageY = 1.0;
    }
    if cx.cg.damageY < -1.0 {
        cx.cg.damageY = -1.0;
    }

    // don't let the screen flashes vary as much
    if kick > 10.0 {
        kick = 10.0;
    }
    cx.cg.damageValue = kick;
    cx.cg.v_dmg_time = cx.cg.time.wrapping_add(DAMAGE_TIME) as f32;
    cx.cg.damageTime = (*cx.cg.snap).serverTime as f32;
}

/// CG_Respawn: a respawn happened this snapshot
pub unsafe extern "C-unwind" fn CG_Respawn(mut cx: Cx) {
    // no error decay on player movement
    cx.cg.thisFrameTeleport = qtrue;

    // display weapons available
    cx.cg.weaponSelectTime = cx.cg.time;

    // select the weapon the server says we are using
    cx.cg.weaponSelect = (*cx.cg.snap).ps.weapon;
}

pub unsafe extern "C-unwind" fn CG_CheckPlayerstateEvents(mut cx: Cx, ps: *mut playerState_t, ops: *mut playerState_t) {
    let ps = &*ps;
    let ops = &*ops;

    if ps.externalEvent != 0 && ps.externalEvent != ops.externalEvent {
        let cent = (addr_of_mut!(cx.cg_entities) as *mut centity_t).offset(ps.clientNum as isize);
        (*cent).currentState.event = ps.externalEvent;
        (*cent).currentState.eventParm = ps.externalEventParm;
        CG_EntityEvent(cx, cent, (*cent).lerpOrigin.as_mut_ptr());
    }

    let cent = addr_of_mut!(cx.cg.predictedPlayerEntity); // cg_entities[ ps->clientNum ];
                                                          // go through the predictable events buffer
    let mut i = ps.eventSequence.wrapping_sub(MAX_PS_EVENTS);
    while i < ps.eventSequence {
        let k = (i & PS_EVENT_MASK) as usize;
        // if we have a new predictable event
        if i >= ops.eventSequence
            // or the server told us to play another event instead of a predicted event we already issued
            // or something the server told us changed our prediction causing a different event
            || (i > ops.eventSequence.wrapping_sub(MAX_PS_EVENTS) && ps.events[k] != ops.events[k])
        {
            let event = ps.events[k];
            (*cent).currentState.event = event;
            (*cent).currentState.eventParm = ps.eventParms[k];
            CG_EntityEvent(cx, cent, (*cent).lerpOrigin.as_mut_ptr());

            cx.cg.predictableEvents[(i & PREDICTED_EVENT_MASK) as usize] = event;

            cx.cg.eventSequence = cx.cg.eventSequence.wrapping_add(1);
        }
        i += 1;
    }
}

unsafe fn pushReward(mut cx: Cx, sfx: sfxHandle_t, shader: qhandle_t, rewardCount: c_int) {
    if cx.cg.rewardStack < (MAX_REWARDSTACK - 1) {
        cx.cg.rewardStack += 1;
        let slot = cx.cg.rewardStack as usize;
        cx.cg.rewardSound[slot] = sfx;
        let slot = cx.cg.rewardStack as usize;
        cx.cg.rewardShader[slot] = shader;
        let slot = cx.cg.rewardStack as usize;
        cx.cg.rewardCount[slot] = rewardCount;
    }
}

pub unsafe extern "C-unwind" fn CG_CheckLocalSounds(mut cx: Cx, ps: *mut playerState_t, ops: *mut playerState_t) {
    let ps = &*ps;
    let ops = &*ops;
    let pers = |p: &playerState_t, k: persEnum_t| p.persistant[k as usize];
    let local = |sfx: sfxHandle_t| trap_S_StartLocalSound(sfx, CHAN_LOCAL_SOUND as c_int);
    let announce = |sfx: sfxHandle_t| trap_S_StartLocalSound(sfx, CHAN_ANNOUNCER as c_int);

    // don't play the sounds if the player just changed teams
    if pers(ps, PERS_TEAM) != pers(ops, PERS_TEAM) {
        return;
    }

    // hit changes
    if pers(ps, PERS_HITS) > pers(ops, PERS_HITS) {
        let armor = pers(ps, PERS_ATTACKEE_ARMOR) & 0xff;
        let health = pers(ps, PERS_ATTACKEE_ARMOR) >> 8;
        #[cfg(missionpack)]
        {
            if armor > 50 {
                local(cx.cgs.media.hitSoundHighArmor);
            } else if armor != 0 || health > 100 {
                local(cx.cgs.media.hitSoundLowArmor);
            } else {
                local(cx.cgs.media.hitSound);
            }
        }
        #[cfg(not(missionpack))]
        {
            let _ = (armor, health);
            local(cx.cgs.media.hitSound);
        }
    } else if pers(ps, PERS_HITS) < pers(ops, PERS_HITS) {
        local(cx.cgs.media.hitTeamSound);
    }

    // health changes of more than -1 should make pain sounds
    if ps.stats[STAT_HEALTH as usize] < ops.stats[STAT_HEALTH as usize].wrapping_sub(1) {
        if ps.stats[STAT_HEALTH as usize] > 0 {
            CG_PainEvent(cx, addr_of_mut!(cx.cg.predictedPlayerEntity), ps.stats[STAT_HEALTH as usize]);
        }
    }

    // if we are going into the intermission, don't start any voices
    if cx.cg.intermissionStarted != 0 {
        return;
    }

    // reward sounds
    let mut reward = false;
    let mut sfx: sfxHandle_t;
    if pers(ps, PERS_CAPTURES) != pers(ops, PERS_CAPTURES) {
        pushReward(cx, cx.cgs.media.captureAwardSound, cx.cgs.media.medalCapture, pers(ps, PERS_CAPTURES));
        reward = true;
        //Com_Printf("capture\n");
    }
    if pers(ps, PERS_IMPRESSIVE_COUNT) != pers(ops, PERS_IMPRESSIVE_COUNT) {
        sfx = cx.cgs.media.impressiveSound;
        #[cfg(missionpack)]
        if pers(ps, PERS_IMPRESSIVE_COUNT) == 1 {
            sfx = cx.cgs.media.firstImpressiveSound;
        }
        pushReward(cx, sfx, cx.cgs.media.medalImpressive, pers(ps, PERS_IMPRESSIVE_COUNT));
        reward = true;
        //Com_Printf("impressive\n");
    }
    if pers(ps, PERS_EXCELLENT_COUNT) != pers(ops, PERS_EXCELLENT_COUNT) {
        sfx = cx.cgs.media.excellentSound;
        #[cfg(missionpack)]
        if pers(ps, PERS_EXCELLENT_COUNT) == 1 {
            sfx = cx.cgs.media.firstExcellentSound;
        }
        pushReward(cx, sfx, cx.cgs.media.medalExcellent, pers(ps, PERS_EXCELLENT_COUNT));
        reward = true;
        //Com_Printf("excellent\n");
    }
    if pers(ps, PERS_GAUNTLET_FRAG_COUNT) != pers(ops, PERS_GAUNTLET_FRAG_COUNT) {
        sfx = cx.cgs.media.humiliationSound;
        #[cfg(missionpack)]
        if pers(ops, PERS_GAUNTLET_FRAG_COUNT) == 1 {
            sfx = cx.cgs.media.firstHumiliationSound;
        }
        pushReward(cx, sfx, cx.cgs.media.medalGauntlet, pers(ps, PERS_GAUNTLET_FRAG_COUNT));
        reward = true;
        //Com_Printf("guantlet frag\n");
    }
    if pers(ps, PERS_DEFEND_COUNT) != pers(ops, PERS_DEFEND_COUNT) {
        pushReward(cx, cx.cgs.media.defendSound, cx.cgs.media.medalDefend, pers(ps, PERS_DEFEND_COUNT));
        reward = true;
        //Com_Printf("defend\n");
    }
    if pers(ps, PERS_ASSIST_COUNT) != pers(ops, PERS_ASSIST_COUNT) {
        pushReward(cx, cx.cgs.media.assistSound, cx.cgs.media.medalAssist, pers(ps, PERS_ASSIST_COUNT));
        reward = true;
        //Com_Printf("assist\n");
    }
    // if any of the player event bits changed
    let (pe, ope) = (pers(ps, PERS_PLAYEREVENTS), pers(ops, PERS_PLAYEREVENTS));
    if pe != ope {
        if (pe & PLAYEREVENT_DENIEDREWARD) != (ope & PLAYEREVENT_DENIEDREWARD) {
            announce(cx.cgs.media.deniedSound);
        } else if (pe & PLAYEREVENT_GAUNTLETREWARD) != (ope & PLAYEREVENT_GAUNTLETREWARD) {
            announce(cx.cgs.media.humiliationSound);
        } else if (pe & PLAYEREVENT_HOLYSHIT) != (ope & PLAYEREVENT_HOLYSHIT) {
            announce(cx.cgs.media.holyShitSound);
        }
        reward = true;
    }

    // check for flag pickup
    if cx.cgs.gametype >= GT_TEAM {
        let got =
            |pw: powerup_t| ps.powerups[pw as usize] != ops.powerups[pw as usize] && ps.powerups[pw as usize] != 0;
        if got(PW_REDFLAG) || got(PW_BLUEFLAG) || got(PW_NEUTRALFLAG) {
            announce(cx.cgs.media.youHaveFlagSound);
        }
    }

    // lead changes
    if !reward {
        //
        if cx.cg.warmup == 0 {
            // never play lead changes during warmup
            if pers(ps, PERS_RANK) != pers(ops, PERS_RANK) {
                if cx.cgs.gametype < GT_TEAM {
                    if pers(ps, PERS_RANK) == 0 {
                        CG_AddBufferedSound(cx, cx.cgs.media.takenLeadSound);
                    } else if pers(ps, PERS_RANK) == RANK_TIED_FLAG {
                        CG_AddBufferedSound(cx, cx.cgs.media.tiedLeadSound);
                    } else if (pers(ops, PERS_RANK) & !RANK_TIED_FLAG) == 0 {
                        CG_AddBufferedSound(cx, cx.cgs.media.lostLeadSound);
                    }
                }
            }
        }
    }

    // timelimit warnings
    if cx.cgs.timelimit > 0 {
        let msec = cx.cg.time.wrapping_sub(cx.cgs.levelStartTime);
        let tl = cx.cgs.timelimit;
        if cx.cg.timelimitWarnings & 4 == 0 && msec > tl.wrapping_mul(60).wrapping_add(2).wrapping_mul(1000) {
            cx.cg.timelimitWarnings |= 1 | 2 | 4;
            announce(cx.cgs.media.suddenDeathSound);
        } else if cx.cg.timelimitWarnings & 2 == 0 && msec > (tl - 1).wrapping_mul(60).wrapping_mul(1000) {
            cx.cg.timelimitWarnings |= 1 | 2;
            announce(cx.cgs.media.oneMinuteSound);
        } else if tl > 5 && cx.cg.timelimitWarnings & 1 == 0 && msec > (tl - 5).wrapping_mul(60).wrapping_mul(1000) {
            cx.cg.timelimitWarnings |= 1;
            announce(cx.cgs.media.fiveMinuteSound);
        }
    }

    // fraglimit warnings
    if cx.cgs.fraglimit > 0 && cx.cgs.gametype < GT_CTF {
        let highScore = cx.cgs.scores1;
        if cx.cg.fraglimitWarnings & 4 == 0 && highScore == (cx.cgs.fraglimit - 1) {
            cx.cg.fraglimitWarnings |= 1 | 2 | 4;
            CG_AddBufferedSound(cx, cx.cgs.media.oneFragSound);
        } else if cx.cgs.fraglimit > 2 && cx.cg.fraglimitWarnings & 2 == 0 && highScore == (cx.cgs.fraglimit - 2) {
            cx.cg.fraglimitWarnings |= 1 | 2;
            CG_AddBufferedSound(cx, cx.cgs.media.twoFragSound);
        } else if cx.cgs.fraglimit > 3 && cx.cg.fraglimitWarnings & 1 == 0 && highScore == (cx.cgs.fraglimit - 3) {
            cx.cg.fraglimitWarnings |= 1;
            CG_AddBufferedSound(cx, cx.cgs.media.threeFragSound);
        }
    }
}

pub unsafe extern "C-unwind" fn CG_TransitionPlayerState(mut cx: Cx, ps: *mut playerState_t, ops: *mut playerState_t) {
    // check for changing follow mode
    if (*ps).clientNum != (*ops).clientNum {
        cx.cg.thisFrameTeleport = qtrue;
        // make sure we don't get any unwanted transition effects
        *ops = *ps;
    }

    // damage events (player is getting wounded)
    if (*ps).damageEvent != (*ops).damageEvent && (*ps).damageCount != 0 {
        CG_DamageFeedback(cx, (*ps).damageYaw, (*ps).damagePitch, (*ps).damageCount);
    }

    // respawning
    if (*ps).persistant[PERS_SPAWN_COUNT as usize] != (*ops).persistant[PERS_SPAWN_COUNT as usize] {
        CG_Respawn(cx);
    }

    if cx.cg.mapRestart != 0 {
        CG_Respawn(cx);
        cx.cg.mapRestart = qfalse;
    }

    if (*cx.cg.snap).ps.pm_type != PM_INTERMISSION as c_int && (*ps).persistant[PERS_TEAM as usize] != TEAM_SPECTATOR {
        CG_CheckLocalSounds(cx, ps, ops);
    }

    // check for going low on ammo
    CG_CheckAmmo(cx);

    // run events
    CG_CheckPlayerstateEvents(cx, ps, ops);

    // smooth the ducking viewheight change
    if (*ps).viewheight != (*ops).viewheight {
        cx.cg.duckChange = (*ps).viewheight.wrapping_sub((*ops).viewheight) as f32;
        cx.cg.duckTime = cx.cg.time;
    }
}
