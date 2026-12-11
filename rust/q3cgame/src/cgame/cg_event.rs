//! cg_event.c: handle entity events at snapshot or playerstate
//! transitions: place strings, obituaries, item use and pickup, pain
//! sounds, and CG_EntityEvent's dispatch of every event (footsteps, falls,
//! steps, jump pads, water, weapons, teleports, missile and bullet
//! impacts, sounds, team announcements, deaths, powerups, gibs).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
//!
//! Found in the C: EV_BULLET_HIT_FLESH hands CG_Bullet the uninitialised
//! `dir`, which CG_Bullet does not read when `flesh` is set; here it is
//! zeroes. CG_UseItem lets `itemNum == HI_NUM_HOLDABLE` through, for which
//! BG_FindItemForHoldable errors (Com_Error, as in the C).

use super::*;
use std::ffi::{CStr, CString};

//==========================================================================

/*
===================
CG_PlaceString

Also called by scoreboard drawing
===================
*/

pub fn CG_PlaceString(_cx: Cx, mut rank: c_int) -> CString {
    let s: CString;
    let t: &CStr;

    if rank & RANK_TIED_FLAG != 0 {
        rank &= !RANK_TIED_FLAG;
        t = c"Tied for ";
    } else {
        t = c"";
    }

    if rank == 1 {
        s = CString::from(c"^41st^7"); // draw in blue
    } else if rank == 2 {
        s = CString::from(c"^12nd^7"); // draw in red
    } else if rank == 3 {
        s = CString::from(c"^33rd^7"); // draw in yellow
    } else if rank == 11 {
        s = CString::from(c"11th");
    } else if rank == 12 {
        s = CString::from(c"12th");
    } else if rank == 13 {
        s = CString::from(c"13th");
    } else if rank % 10 == 1 {
        s = va!(c"%ist", rank);
    } else if rank % 10 == 2 {
        s = va!(c"%ind", rank);
    } else if rank % 10 == 3 {
        s = va!(c"%ird", rank);
    } else {
        s = va!(c"%ith", rank);
    }

    // (the C's 64-character static buffer is a CString here)
    va!(c"%s%s", t, &s)
}

/*
=============
CG_Obituary
=============
*/
fn CG_Obituary(mut cx: Cx, ent: &entityState_t) {
    let mod_: c_int;
    let target: c_int;
    let mut attacker: c_int;
    let mut message: Option<&CStr>;
    let mut message2: &CStr;
    let targetInfo: CString;
    let attackerInfo: Option<CString>;
    let mut targetName: [c_char; 32] = [0; 32];
    let mut attackerName: [c_char; 32] = [0; 32];
    let gender: gender_t;
    let ci: usize;

    target = ent.otherEntityNum;
    attacker = ent.otherEntityNum2;
    mod_ = ent.eventParm;

    if target < 0 || target >= MAX_CLIENTS {
        cg_error!(c"CG_Obituary: target out of range");
    }
    ci = target as usize;

    if attacker < 0 || attacker >= MAX_CLIENTS {
        attacker = ENTITYNUM_WORLD;
        attackerInfo = None;
    } else {
        attackerInfo = Some(CG_ConfigString(cx, CS_PLAYERS + attacker));
    }

    targetInfo = CG_ConfigString(cx, CS_PLAYERS + target);
    Q_strncpyz(&mut targetName[..32 - 2], &Info_ValueForKey(&targetInfo, c"n"));
    Q_strcat(&mut targetName, c"^7");

    message2 = c"";

    // check for single client messages

    message = match mod_ {
        MOD_SUICIDE => Some(c"suicides"),
        MOD_FALLING => Some(c"cratered"),
        MOD_CRUSH => Some(c"was squished"),
        MOD_WATER => Some(c"sank like a rock"),
        MOD_SLIME => Some(c"melted"),
        MOD_LAVA => Some(c"does a back flip into the lava"),
        MOD_TARGET_LASER => Some(c"saw the light"),
        MOD_TRIGGER_HURT => Some(c"was in the wrong place"),
        _ => None,
    };

    if attacker == target {
        gender = cx.cgs.clientinfo[ci].gender;
        message = match mod_ {
            #[cfg(missionpack)]
            MOD_KAMIKAZE => Some(c"goes out with a bang"),
            MOD_GRENADE_SPLASH => {
                if gender == GENDER_FEMALE {
                    Some(c"tripped on her own grenade")
                } else if gender == GENDER_NEUTER {
                    Some(c"tripped on its own grenade")
                } else {
                    Some(c"tripped on his own grenade")
                }
            }
            MOD_ROCKET_SPLASH => {
                if gender == GENDER_FEMALE {
                    Some(c"blew herself up")
                } else if gender == GENDER_NEUTER {
                    Some(c"blew itself up")
                } else {
                    Some(c"blew himself up")
                }
            }
            MOD_PLASMA_SPLASH => {
                if gender == GENDER_FEMALE {
                    Some(c"melted herself")
                } else if gender == GENDER_NEUTER {
                    Some(c"melted itself")
                } else {
                    Some(c"melted himself")
                }
            }
            MOD_BFG_SPLASH => Some(c"should have used a smaller gun"),
            #[cfg(missionpack)]
            MOD_PROXIMITY_MINE => {
                if gender == GENDER_FEMALE {
                    Some(c"found her prox mine")
                } else if gender == GENDER_NEUTER {
                    Some(c"found it's prox mine")
                } else {
                    Some(c"found his prox mine")
                }
            }
            _ => {
                if gender == GENDER_FEMALE {
                    Some(c"killed herself")
                } else if gender == GENDER_NEUTER {
                    Some(c"killed itself")
                } else {
                    Some(c"killed himself")
                }
            }
        };
    }

    if let Some(message) = message {
        cg_printf!(c"%s %s.\n", &targetName, message);
        return;
    }

    // check for kill messages from the current clientNum
    if attacker == cx.cg.snap().ps.clientNum {
        let s: CString;

        if cx.cgs.gametype < GT_TEAM {
            s = va!(
                c"You fragged %s\n%s place with %i",
                &targetName,
                &CG_PlaceString(cx, cx.cg.snap().ps.persistant[PERS_RANK as usize].wrapping_add(1)),
                cx.cg.snap().ps.persistant[PERS_SCORE as usize],
            );
        } else {
            s = va!(c"You fragged %s", &targetName);
        }
        #[cfg(missionpack)]
        if !(cx.cv.cg_singlePlayerActive.integer != 0 && cx.cv.cg_cameraOrbit.integer != 0) {
            CG_CenterPrint(cx, &s, CENTERPRINT_Y, BIGCHAR_WIDTH);
        }
        #[cfg(not(missionpack))]
        CG_CenterPrint(cx, &s, CENTERPRINT_Y, BIGCHAR_WIDTH);

        // print the text message as well
    }

    // check for double client messages
    if let Some(attackerInfo) = attackerInfo {
        Q_strncpyz(&mut attackerName[..32 - 2], &Info_ValueForKey(&attackerInfo, c"n"));
        Q_strcat(&mut attackerName, c"^7");
        // check for kill messages about the current clientNum
        if target == cx.cg.snap().ps.clientNum {
            Q_strncpyz(&mut cx.cg.killerName, cstr(&attackerName));
        }
    } else {
        attacker = ENTITYNUM_WORLD;
        Q_strncpyz(&mut attackerName, c"noname");
    }

    if attacker != ENTITYNUM_WORLD {
        match mod_ {
            MOD_GRAPPLE => message = Some(c"was caught by"),
            MOD_GAUNTLET => message = Some(c"was pummeled by"),
            MOD_MACHINEGUN => message = Some(c"was machinegunned by"),
            MOD_SHOTGUN => message = Some(c"was gunned down by"),
            MOD_GRENADE => {
                message = Some(c"ate");
                message2 = c"'s grenade";
            }
            MOD_GRENADE_SPLASH => {
                message = Some(c"was shredded by");
                message2 = c"'s shrapnel";
            }
            MOD_ROCKET => {
                message = Some(c"ate");
                message2 = c"'s rocket";
            }
            MOD_ROCKET_SPLASH => {
                message = Some(c"almost dodged");
                message2 = c"'s rocket";
            }
            MOD_PLASMA => {
                message = Some(c"was melted by");
                message2 = c"'s plasmagun";
            }
            MOD_PLASMA_SPLASH => {
                message = Some(c"was melted by");
                message2 = c"'s plasmagun";
            }
            MOD_RAILGUN => message = Some(c"was railed by"),
            MOD_LIGHTNING => message = Some(c"was electrocuted by"),
            MOD_BFG | MOD_BFG_SPLASH => {
                message = Some(c"was blasted by");
                message2 = c"'s BFG";
            }
            #[cfg(missionpack)]
            MOD_NAIL => message = Some(c"was nailed by"),
            #[cfg(missionpack)]
            MOD_CHAINGUN => {
                message = Some(c"got lead poisoning from");
                message2 = c"'s Chaingun";
            }
            #[cfg(missionpack)]
            MOD_PROXIMITY_MINE => {
                message = Some(c"was too close to");
                message2 = c"'s Prox Mine";
            }
            #[cfg(missionpack)]
            MOD_KAMIKAZE => {
                message = Some(c"falls to");
                message2 = c"'s Kamikaze blast";
            }
            #[cfg(missionpack)]
            MOD_JUICED => message = Some(c"was juiced by"),
            MOD_TELEFRAG => {
                message = Some(c"tried to invade");
                message2 = c"'s personal space";
            }
            _ => message = Some(c"was killed by"),
        }

        if let Some(message) = message {
            cg_printf!(c"%s %s %s%s\n", &targetName, message, &attackerName, message2);
            return;
        }
    }

    // we don't know what it was
    cg_printf!(c"%s died.\n", &targetName);
}

//==========================================================================

/*
===============
CG_UseItem
===============
*/
fn CG_UseItem(mut cx: Cx, cent: EntRef) {
    let mut itemNum: c_int;
    let clientNum: c_int;
    let item: usize;
    let es: entityState_t;

    es = cx.cent(cent).currentState;

    itemNum = (es.event & !EV_EVENT_BITS) - EV_USE_ITEM0;
    if itemNum < 0 || itemNum > HI_NUM_HOLDABLE {
        itemNum = 0;
    }

    // print a message if the local player
    if es.number == cx.cg.snap().ps.clientNum {
        if itemNum == 0 {
            CG_CenterPrint(cx, c"No item to use", CENTERPRINT_Y, BIGCHAR_WIDTH);
        } else {
            item = BG_FindItemForHoldable(itemNum);
            CG_CenterPrint(cx, &va!(c"Use %s", bg_itemlist[item].pickup_name.unwrap_or(c"")), CENTERPRINT_Y, BIGCHAR_WIDTH);
        }
    }

    match itemNum {
        HI_TELEPORTER => {}

        HI_MEDKIT => {
            clientNum = cx.cent(cent).currentState.clientNum;
            if clientNum >= 0 && clientNum < MAX_CLIENTS {
                cx.cgs.clientinfo[clientNum as usize].medkitUsageTime = cx.cg.time;
            }
            trap_S_StartSound(None, es.number, CHAN_BODY as c_int, cx.cgs.media.medkitSound);
        }

        #[cfg(missionpack)]
        HI_KAMIKAZE => {}

        #[cfg(missionpack)]
        HI_PORTAL => {}
        #[cfg(missionpack)]
        HI_INVULNERABILITY => {
            trap_S_StartSound(None, es.number, CHAN_BODY as c_int, cx.cgs.media.useInvulnerabilitySound);
        }

        // default: and HI_NONE
        _ => {
            trap_S_StartSound(None, es.number, CHAN_BODY as c_int, cx.cgs.media.useNothingSound);
        }
    }
}

/*
================
CG_ItemPickup

A new item was picked up this frame
================
*/
fn CG_ItemPickup(mut cx: Cx, itemNum: c_int) {
    cx.cg.itemPickup = itemNum;
    cx.cg.itemPickupTime = cx.cg.time;
    cx.cg.itemPickupBlendTime = cx.cg.time;
    // see if it should be the grabbed weapon
    if bg_itemlist[itemNum as usize].giType == IT_WEAPON {
        // select it immediately
        if cx.cv.cg_autoswitch.integer != 0 && bg_itemlist[itemNum as usize].giTag != WP_MACHINEGUN {
            cx.cg.weaponSelectTime = cx.cg.time;
            cx.cg.weaponSelect = bg_itemlist[itemNum as usize].giTag;
        }
    }
}

/*
================
CG_PainEvent

Also called by playerstate transition
================
*/
pub fn CG_PainEvent(mut cx: Cx, cent: EntRef, health: c_int) {
    let snd: &CStr;

    // don't do more than two pain sounds a second
    if cx.cg.time.wrapping_sub(cx.cent(cent).pe.painTime) < 500 {
        return;
    }

    if health < 25 {
        snd = c"*pain25_1.wav";
    } else if health < 50 {
        snd = c"*pain50_1.wav";
    } else if health < 75 {
        snd = c"*pain75_1.wav";
    } else {
        snd = c"*pain100_1.wav";
    }
    trap_S_StartSound(
        None,
        cx.cent(cent).currentState.number,
        CHAN_VOICE as c_int,
        CG_CustomSound(cx, cx.cent(cent).currentState.number, snd),
    );

    // save pain time for programitic twitch animation
    let time = cx.cg.time;
    let pe = &mut cx.cent_mut(cent).pe;
    pe.painTime = time;
    pe.painDirection ^= 1;
}

/*
==============
CG_EntityEvent

An entity has an event value
also called by CG_CheckPlayerstateEvents
==============
*/
macro_rules! DEBUGNAME {
    ($cx:ident, $x:literal) => {
        if $cx.cv.cg_debugEvents.integer != 0 {
            cg_printf!(c"%s\n", $x);
        }
    };
}

/// The voice chat of a missionpack taunt event.
#[cfg(missionpack)]
fn taunt(cx: Cx, number: c_int, cmd: &[u8]) {
    CG_VoiceChatLocal(
        cx,
        SAY_TEAM,
        qfalse,
        number,
        COLOR_CYAN as c_int,
        CStr::from_bytes_with_nul(cmd).unwrap(),
    );
}

pub fn CG_EntityEvent(mut cx: Cx, cent: EntRef, position: &vec3_t) {
    let mut es: entityState_t;
    let event: c_int;
    let mut dir: vec3_t = [0.0; 3];
    let s: CString;
    let mut clientNum: c_int;
    let ci: usize;
    let lerp: vec3_t;

    // (the C's `es` points at cent's currentState: es is a copy, and the
    // two writes through it below go to both)
    es = cx.cent(cent).currentState;
    lerp = cx.cent(cent).lerpOrigin;
    event = es.event & !EV_EVENT_BITS;

    if cx.cv.cg_debugEvents.integer != 0 {
        cg_printf!(c"ent:%3i  event:%3i ", es.number, event);
    }

    if event == 0 {
        DEBUGNAME!(cx, "ZEROEVENT");
        return;
    }

    clientNum = es.clientNum;
    if clientNum < 0 || clientNum >= MAX_CLIENTS {
        clientNum = 0;
    }
    ci = clientNum as usize;

    match event {
        //
        // movement generated events
        //
        EV_FOOTSTEP => {
            DEBUGNAME!(cx, "EV_FOOTSTEP");
            if cx.cv.cg_footsteps.integer != 0 {
                trap_S_StartSound(
                    None,
                    es.number,
                    CHAN_BODY as c_int,
                    cx.cgs.media.footsteps[cx.cgs.clientinfo[ci].footsteps as usize][(rand() & 3) as usize],
                );
            }
        }
        EV_FOOTSTEP_METAL => {
            DEBUGNAME!(cx, "EV_FOOTSTEP_METAL");
            if cx.cv.cg_footsteps.integer != 0 {
                trap_S_StartSound(
                    None,
                    es.number,
                    CHAN_BODY as c_int,
                    cx.cgs.media.footsteps[FOOTSTEP_METAL as usize][(rand() & 3) as usize],
                );
            }
        }
        EV_FOOTSPLASH => {
            DEBUGNAME!(cx, "EV_FOOTSPLASH");
            if cx.cv.cg_footsteps.integer != 0 {
                trap_S_StartSound(
                    None,
                    es.number,
                    CHAN_BODY as c_int,
                    cx.cgs.media.footsteps[FOOTSTEP_SPLASH as usize][(rand() & 3) as usize],
                );
            }
        }
        EV_FOOTWADE => {
            DEBUGNAME!(cx, "EV_FOOTWADE");
            if cx.cv.cg_footsteps.integer != 0 {
                trap_S_StartSound(
                    None,
                    es.number,
                    CHAN_BODY as c_int,
                    cx.cgs.media.footsteps[FOOTSTEP_SPLASH as usize][(rand() & 3) as usize],
                );
            }
        }
        EV_SWIM => {
            DEBUGNAME!(cx, "EV_SWIM");
            if cx.cv.cg_footsteps.integer != 0 {
                trap_S_StartSound(
                    None,
                    es.number,
                    CHAN_BODY as c_int,
                    cx.cgs.media.footsteps[FOOTSTEP_SPLASH as usize][(rand() & 3) as usize],
                );
            }
        }

        EV_FALL_SHORT => {
            DEBUGNAME!(cx, "EV_FALL_SHORT");
            trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.landSound);
            if clientNum == cx.cg.predictedPlayerState.clientNum {
                // smooth landing z changes
                cx.cg.landChange = -8.0;
                cx.cg.landTime = cx.cg.time;
            }
        }
        EV_FALL_MEDIUM => {
            DEBUGNAME!(cx, "EV_FALL_MEDIUM");
            // use normal pain sound
            trap_S_StartSound(
                None,
                es.number,
                CHAN_VOICE as c_int,
                CG_CustomSound(cx, es.number, c"*pain100_1.wav"),
            );
            if clientNum == cx.cg.predictedPlayerState.clientNum {
                // smooth landing z changes
                cx.cg.landChange = -16.0;
                cx.cg.landTime = cx.cg.time;
            }
        }
        EV_FALL_FAR => {
            DEBUGNAME!(cx, "EV_FALL_FAR");
            trap_S_StartSound(
                None,
                es.number,
                CHAN_AUTO as c_int,
                CG_CustomSound(cx, es.number, c"*fall1.wav"),
            );
            cx.cent_mut(cent).pe.painTime = cx.cg.time; // don't play a pain sound right after this
            if clientNum == cx.cg.predictedPlayerState.clientNum {
                // smooth landing z changes
                cx.cg.landChange = -24.0;
                cx.cg.landTime = cx.cg.time;
            }
        }

        // smooth out step up transitions
        EV_STEP_4 | EV_STEP_8 | EV_STEP_12 | EV_STEP_16 => {
            DEBUGNAME!(cx, "EV_STEP");
            'step: {
                let oldStep: f32;
                let delta: c_int;
                let step: c_int;

                if clientNum != cx.cg.predictedPlayerState.clientNum {
                    break 'step;
                }
                // if we are interpolating, we don't need to smooth steps
                if cx.cg.demoPlayback != 0
                    || (cx.cg.snap().ps.pm_flags & PMF_FOLLOW) != 0
                    || cx.cv.cg_nopredict.integer != 0
                    || cx.cv.cg_synchronousClients.integer != 0
                {
                    break 'step;
                }
                // check for stepping up before a previous step is completed
                delta = cx.cg.time.wrapping_sub(cx.cg.stepTime);
                if delta < STEP_TIME {
                    oldStep = cx.cg.stepChange * (STEP_TIME - delta) as f32 / STEP_TIME as f32;
                } else {
                    oldStep = 0.0;
                }

                // add this amount
                step = 4 * (event - EV_STEP_4 + 1);
                cx.cg.stepChange = oldStep + step as f32;
                if cx.cg.stepChange > MAX_STEP_CHANGE as f32 {
                    cx.cg.stepChange = MAX_STEP_CHANGE as f32;
                }
                cx.cg.stepTime = cx.cg.time;
            }
        }

        EV_JUMP_PAD => {
            DEBUGNAME!(cx, "EV_JUMP_PAD");
            //		CG_Printf( "EV_JUMP_PAD w/effect #%i\n", es->eventParm );
            {
                let up: vec3_t = [0.0, 0.0, 1.0];

                CG_SmokePuff(
                    cx,
                    &lerp,
                    &up,
                    32.0,
                    1.0,
                    1.0,
                    1.0,
                    0.33f32,
                    1000.0,
                    cx.cg.time,
                    0,
                    LEF_PUFF_DONT_SCALE,
                    cx.cgs.media.smokePuffShader,
                );
            }

            // boing sound at origin, jump sound on player
            trap_S_StartSound(Some(&lerp), -1, CHAN_VOICE as c_int, cx.cgs.media.jumpPadSound);
            trap_S_StartSound(
                None,
                es.number,
                CHAN_VOICE as c_int,
                CG_CustomSound(cx, es.number, c"*jump1.wav"),
            );
        }

        EV_JUMP => {
            DEBUGNAME!(cx, "EV_JUMP");
            trap_S_StartSound(
                None,
                es.number,
                CHAN_VOICE as c_int,
                CG_CustomSound(cx, es.number, c"*jump1.wav"),
            );
        }
        EV_TAUNT => {
            DEBUGNAME!(cx, "EV_TAUNT");
            trap_S_StartSound(
                None,
                es.number,
                CHAN_VOICE as c_int,
                CG_CustomSound(cx, es.number, c"*taunt.wav"),
            );
        }
        #[cfg(missionpack)]
        EV_TAUNT_YES => {
            DEBUGNAME!(cx, "EV_TAUNT_YES");
            taunt(cx, es.number, VOICECHAT_YES);
        }
        #[cfg(missionpack)]
        EV_TAUNT_NO => {
            DEBUGNAME!(cx, "EV_TAUNT_NO");
            taunt(cx, es.number, VOICECHAT_NO);
        }
        #[cfg(missionpack)]
        EV_TAUNT_FOLLOWME => {
            DEBUGNAME!(cx, "EV_TAUNT_FOLLOWME");
            taunt(cx, es.number, VOICECHAT_FOLLOWME);
        }
        #[cfg(missionpack)]
        EV_TAUNT_GETFLAG => {
            DEBUGNAME!(cx, "EV_TAUNT_GETFLAG");
            taunt(cx, es.number, VOICECHAT_ONGETFLAG);
        }
        #[cfg(missionpack)]
        EV_TAUNT_GUARDBASE => {
            DEBUGNAME!(cx, "EV_TAUNT_GUARDBASE");
            taunt(cx, es.number, VOICECHAT_ONDEFENSE);
        }
        #[cfg(missionpack)]
        EV_TAUNT_PATROL => {
            DEBUGNAME!(cx, "EV_TAUNT_PATROL");
            taunt(cx, es.number, VOICECHAT_ONPATROL);
        }
        EV_WATER_TOUCH => {
            DEBUGNAME!(cx, "EV_WATER_TOUCH");
            trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.watrInSound);
        }
        EV_WATER_LEAVE => {
            DEBUGNAME!(cx, "EV_WATER_LEAVE");
            trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.watrOutSound);
        }
        EV_WATER_UNDER => {
            DEBUGNAME!(cx, "EV_WATER_UNDER");
            trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.watrUnSound);
        }
        EV_WATER_CLEAR => {
            DEBUGNAME!(cx, "EV_WATER_CLEAR");
            trap_S_StartSound(
                None,
                es.number,
                CHAN_AUTO as c_int,
                CG_CustomSound(cx, es.number, c"*gasp.wav"),
            );
        }

        EV_ITEM_PICKUP => {
            DEBUGNAME!(cx, "EV_ITEM_PICKUP");
            'pickup: {
                let item: &gitem_t;
                let index: c_int;

                index = es.eventParm; // player predicted

                if index < 1 || index >= bg_numItems {
                    break 'pickup;
                }
                item = &bg_itemlist[index as usize];

                // powerups and team items will have a separate global sound, this one
                // will be played at prediction time
                if item.giType == IT_POWERUP || item.giType == IT_TEAM {
                    trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.n_healthSound);
                } else if item.giType == IT_PERSISTANT_POWERUP {
                    #[cfg(missionpack)]
                    match item.giTag {
                        PW_SCOUT => trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.scoutSound),
                        PW_GUARD => trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.guardSound),
                        PW_DOUBLER => {
                            trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.doublerSound)
                        }
                        PW_AMMOREGEN => {
                            trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.ammoregenSound)
                        }
                        _ => {}
                    }
                } else {
                    trap_S_StartSound(
                        None,
                        es.number,
                        CHAN_AUTO as c_int,
                        trap_S_RegisterSound(item.pickup_sound.unwrap_or(c""), false),
                    );
                }

                // show icon and name on status bar
                if es.number == cx.cg.snap().ps.clientNum {
                    CG_ItemPickup(cx, index);
                }
            }
        }

        EV_GLOBAL_ITEM_PICKUP => {
            DEBUGNAME!(cx, "EV_GLOBAL_ITEM_PICKUP");
            'pickup: {
                let item: &gitem_t;
                let index: c_int;

                index = es.eventParm; // player predicted

                if index < 1 || index >= bg_numItems {
                    break 'pickup;
                }
                item = &bg_itemlist[index as usize];
                // powerup pickups are global
                if item.pickup_sound.is_some() {
                    trap_S_StartSound(
                        None,
                        cx.cg.snap().ps.clientNum,
                        CHAN_AUTO as c_int,
                        trap_S_RegisterSound(item.pickup_sound.unwrap_or(c""), false),
                    );
                }

                // show icon and name on status bar
                if es.number == cx.cg.snap().ps.clientNum {
                    CG_ItemPickup(cx, index);
                }
            }
        }

        //
        // weapon events
        //
        EV_NOAMMO => {
            DEBUGNAME!(cx, "EV_NOAMMO");
            //		trap_S_StartSound (NULL, es->number, CHAN_AUTO, cgs.media.noAmmoSound );
            if es.number == cx.cg.snap().ps.clientNum {
                CG_OutOfAmmoChange(cx);
            }
        }
        EV_CHANGE_WEAPON => {
            DEBUGNAME!(cx, "EV_CHANGE_WEAPON");
            trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.selectSound);
        }
        EV_FIRE_WEAPON => {
            DEBUGNAME!(cx, "EV_FIRE_WEAPON");
            CG_FireWeapon(cx, cent);
        }

        EV_USE_ITEM0 => {
            DEBUGNAME!(cx, "EV_USE_ITEM0");
            CG_UseItem(cx, cent);
        }
        EV_USE_ITEM1 => {
            DEBUGNAME!(cx, "EV_USE_ITEM1");
            CG_UseItem(cx, cent);
        }
        EV_USE_ITEM2 => {
            DEBUGNAME!(cx, "EV_USE_ITEM2");
            CG_UseItem(cx, cent);
        }
        EV_USE_ITEM3 => {
            DEBUGNAME!(cx, "EV_USE_ITEM3");
            CG_UseItem(cx, cent);
        }
        EV_USE_ITEM4 => {
            DEBUGNAME!(cx, "EV_USE_ITEM4");
            CG_UseItem(cx, cent);
        }
        EV_USE_ITEM5 => {
            DEBUGNAME!(cx, "EV_USE_ITEM5");
            CG_UseItem(cx, cent);
        }
        EV_USE_ITEM6 => {
            DEBUGNAME!(cx, "EV_USE_ITEM6");
            CG_UseItem(cx, cent);
        }
        EV_USE_ITEM7 => {
            DEBUGNAME!(cx, "EV_USE_ITEM7");
            CG_UseItem(cx, cent);
        }
        EV_USE_ITEM8 => {
            DEBUGNAME!(cx, "EV_USE_ITEM8");
            CG_UseItem(cx, cent);
        }
        EV_USE_ITEM9 => {
            DEBUGNAME!(cx, "EV_USE_ITEM9");
            CG_UseItem(cx, cent);
        }
        EV_USE_ITEM10 => {
            DEBUGNAME!(cx, "EV_USE_ITEM10");
            CG_UseItem(cx, cent);
        }
        EV_USE_ITEM11 => {
            DEBUGNAME!(cx, "EV_USE_ITEM11");
            CG_UseItem(cx, cent);
        }
        EV_USE_ITEM12 => {
            DEBUGNAME!(cx, "EV_USE_ITEM12");
            CG_UseItem(cx, cent);
        }
        EV_USE_ITEM13 => {
            DEBUGNAME!(cx, "EV_USE_ITEM13");
            CG_UseItem(cx, cent);
        }
        EV_USE_ITEM14 => {
            DEBUGNAME!(cx, "EV_USE_ITEM14");
            CG_UseItem(cx, cent);
        }

        //=================================================================

        //
        // other events
        //
        EV_PLAYER_TELEPORT_IN => {
            DEBUGNAME!(cx, "EV_PLAYER_TELEPORT_IN");
            trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.teleInSound);
            CG_SpawnEffect(cx, position);
        }

        EV_PLAYER_TELEPORT_OUT => {
            DEBUGNAME!(cx, "EV_PLAYER_TELEPORT_OUT");
            trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.teleOutSound);
            CG_SpawnEffect(cx, position);
        }

        EV_ITEM_POP => {
            DEBUGNAME!(cx, "EV_ITEM_POP");
            trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.respawnSound);
        }
        EV_ITEM_RESPAWN => {
            DEBUGNAME!(cx, "EV_ITEM_RESPAWN");
            cx.cent_mut(cent).miscTime = cx.cg.time; // scale up from this
            trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.respawnSound);
        }

        EV_GRENADE_BOUNCE => {
            DEBUGNAME!(cx, "EV_GRENADE_BOUNCE");
            if rand() & 1 != 0 {
                trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.hgrenb1aSound);
            } else {
                trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.hgrenb2aSound);
            }
        }

        #[cfg(missionpack)]
        EV_PROXIMITY_MINE_STICK => {
            DEBUGNAME!(cx, "EV_PROXIMITY_MINE_STICK");
            if es.eventParm & SURF_FLESH != 0 {
                trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.wstbimplSound);
            } else if es.eventParm & SURF_METALSTEPS != 0 {
                trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.wstbimpmSound);
            } else {
                trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.wstbimpdSound);
            }
        }

        #[cfg(missionpack)]
        EV_PROXIMITY_MINE_TRIGGER => {
            DEBUGNAME!(cx, "EV_PROXIMITY_MINE_TRIGGER");
            trap_S_StartSound(None, es.number, CHAN_AUTO as c_int, cx.cgs.media.wstbactvSound);
        }
        #[cfg(missionpack)]
        EV_KAMIKAZE => {
            DEBUGNAME!(cx, "EV_KAMIKAZE");
            CG_KamikazeEffect(cx, &lerp);
        }
        #[cfg(missionpack)]
        EV_OBELISKEXPLODE => {
            DEBUGNAME!(cx, "EV_OBELISKEXPLODE");
            CG_ObeliskExplode(cx, &lerp, es.eventParm);
        }
        #[cfg(missionpack)]
        EV_OBELISKPAIN => {
            DEBUGNAME!(cx, "EV_OBELISKPAIN");
            CG_ObeliskPain(cx, &lerp);
        }
        #[cfg(missionpack)]
        EV_INVUL_IMPACT => {
            DEBUGNAME!(cx, "EV_INVUL_IMPACT");
            CG_InvulnerabilityImpact(cx, &lerp, &es.angles);
        }
        #[cfg(missionpack)]
        EV_JUICED => {
            DEBUGNAME!(cx, "EV_JUICED");
            CG_InvulnerabilityJuiced(cx, &lerp);
        }
        #[cfg(missionpack)]
        EV_LIGHTNINGBOLT => {
            DEBUGNAME!(cx, "EV_LIGHTNINGBOLT");
            CG_LightningBoltBeam(cx, &es.origin2, &es.pos.trBase);
        }
        EV_SCOREPLUM => {
            DEBUGNAME!(cx, "EV_SCOREPLUM");
            CG_ScorePlum(
                cx,
                es.otherEntityNum,
                &lerp,
                es.time,
            );
        }

        //
        // missile impacts
        //
        EV_MISSILE_HIT => {
            DEBUGNAME!(cx, "EV_MISSILE_HIT");
            ByteToDir(es.eventParm, &mut dir);
            CG_MissileHitPlayer(cx, es.weapon, position, &dir, es.otherEntityNum);
        }

        EV_MISSILE_MISS => {
            DEBUGNAME!(cx, "EV_MISSILE_MISS");
            ByteToDir(es.eventParm, &mut dir);
            CG_MissileHitWall(cx, es.weapon, 0, position, &dir, IMPACTSOUND_DEFAULT);
        }

        EV_MISSILE_MISS_METAL => {
            DEBUGNAME!(cx, "EV_MISSILE_MISS_METAL");
            ByteToDir(es.eventParm, &mut dir);
            CG_MissileHitWall(cx, es.weapon, 0, position, &dir, IMPACTSOUND_METAL);
        }

        EV_RAILTRAIL => {
            DEBUGNAME!(cx, "EV_RAILTRAIL");
            es.weapon = WP_RAILGUN;
            cx.cent_mut(cent).currentState.weapon = WP_RAILGUN;
            // if the end was on a nomark surface, don't make an explosion
            // (CG_RailTrail moves start, which is the entity's origin2 in the C)
            let mut start = es.origin2;
            CG_RailTrail(cx, ci, &mut start, &es.pos.trBase);
            es.origin2 = start;
            cx.cent_mut(cent).currentState.origin2 = start;
            if es.eventParm != 255 {
                ByteToDir(es.eventParm, &mut dir);
                CG_MissileHitWall(cx, es.weapon, es.clientNum, position, &dir, IMPACTSOUND_DEFAULT);
            }
        }

        EV_BULLET_HIT_WALL => {
            DEBUGNAME!(cx, "EV_BULLET_HIT_WALL");
            ByteToDir(es.eventParm, &mut dir);
            CG_Bullet(
                cx,
                &es.pos.trBase,
                es.otherEntityNum,
                &dir,
                qfalse,
                ENTITYNUM_WORLD,
            );
        }

        EV_BULLET_HIT_FLESH => {
            DEBUGNAME!(cx, "EV_BULLET_HIT_FLESH");
            // dir is uninitialised in the C (see the module doc)
            CG_Bullet(
                cx,
                &es.pos.trBase,
                es.otherEntityNum,
                &dir,
                qtrue,
                es.eventParm,
            );
        }

        EV_SHOTGUN => {
            DEBUGNAME!(cx, "EV_SHOTGUN");
            CG_ShotgunFire(cx, &es);
        }

        EV_GENERAL_SOUND => {
            DEBUGNAME!(cx, "EV_GENERAL_SOUND");
            if cx.cgs.gameSounds[es.eventParm as usize] != 0 {
                trap_S_StartSound(None, es.number, CHAN_VOICE as c_int, cx.cgs.gameSounds[es.eventParm as usize]);
            } else {
                s = CG_ConfigString(cx, CS_SOUNDS + es.eventParm);
                trap_S_StartSound(None, es.number, CHAN_VOICE as c_int, CG_CustomSound(cx, es.number, &s));
            }
        }

        // play from the player's head so it never diminishes
        EV_GLOBAL_SOUND => {
            DEBUGNAME!(cx, "EV_GLOBAL_SOUND");
            if cx.cgs.gameSounds[es.eventParm as usize] != 0 {
                trap_S_StartSound(
                    None,
                    cx.cg.snap().ps.clientNum,
                    CHAN_AUTO as c_int,
                    cx.cgs.gameSounds[es.eventParm as usize],
                );
            } else {
                s = CG_ConfigString(cx, CS_SOUNDS + es.eventParm);
                trap_S_StartSound(
                    None,
                    cx.cg.snap().ps.clientNum,
                    CHAN_AUTO as c_int,
                    CG_CustomSound(cx, es.number, &s),
                );
            }
        }

        // play from the player's head so it never diminishes
        EV_GLOBAL_TEAM_SOUND => {
            DEBUGNAME!(cx, "EV_GLOBAL_TEAM_SOUND");
            CG_GlobalTeamSound(cx, es.eventParm);
        }

        EV_PAIN => {
            // local player sounds are triggered in CG_CheckLocalSounds,
            // so ignore events on the player
            DEBUGNAME!(cx, "EV_PAIN");
            if es.number != cx.cg.snap().ps.clientNum {
                CG_PainEvent(cx, cent, es.eventParm);
            }
        }

        EV_DEATH1 | EV_DEATH2 | EV_DEATH3 => {
            DEBUGNAME!(cx, "EV_DEATHx");
            trap_S_StartSound(
                None,
                es.number,
                CHAN_VOICE as c_int,
                CG_CustomSound(cx, es.number, &va!(c"*death%i.wav", event - EV_DEATH1 + 1)),
            );
        }

        EV_OBITUARY => {
            DEBUGNAME!(cx, "EV_OBITUARY");
            CG_Obituary(cx, &es);
        }

        //
        // powerup events
        //
        EV_POWERUP_QUAD => {
            DEBUGNAME!(cx, "EV_POWERUP_QUAD");
            if es.number == cx.cg.snap().ps.clientNum {
                cx.cg.powerupActive = PW_QUAD;
                cx.cg.powerupTime = cx.cg.time;
            }
            trap_S_StartSound(None, es.number, CHAN_ITEM as c_int, cx.cgs.media.quadSound);
        }
        EV_POWERUP_BATTLESUIT => {
            DEBUGNAME!(cx, "EV_POWERUP_BATTLESUIT");
            if es.number == cx.cg.snap().ps.clientNum {
                cx.cg.powerupActive = PW_BATTLESUIT;
                cx.cg.powerupTime = cx.cg.time;
            }
            trap_S_StartSound(None, es.number, CHAN_ITEM as c_int, cx.cgs.media.protectSound);
        }
        EV_POWERUP_REGEN => {
            DEBUGNAME!(cx, "EV_POWERUP_REGEN");
            if es.number == cx.cg.snap().ps.clientNum {
                cx.cg.powerupActive = PW_REGEN;
                cx.cg.powerupTime = cx.cg.time;
            }
            trap_S_StartSound(None, es.number, CHAN_ITEM as c_int, cx.cgs.media.regenSound);
        }

        EV_GIB_PLAYER => {
            DEBUGNAME!(cx, "EV_GIB_PLAYER");
            // don't play gib sound when using the kamikaze because it interferes
            // with the kamikaze sound, downside is that the gib sound will also
            // not be played when someone is gibbed while just carrying the kamikaze
            if es.eFlags & EF_KAMIKAZE == 0 {
                trap_S_StartSound(None, es.number, CHAN_BODY as c_int, cx.cgs.media.gibSound);
            }
            CG_GibPlayer(cx, &lerp);
        }

        EV_STOPLOOPINGSOUND => {
            DEBUGNAME!(cx, "EV_STOPLOOPINGSOUND");
            trap_S_StopLoopingSound(es.number);
            es.loopSound = 0;
            cx.cent_mut(cent).currentState.loopSound = 0;
        }

        EV_DEBUG_LINE => {
            DEBUGNAME!(cx, "EV_DEBUG_LINE");
            CG_Beam(cx, cent);
        }

        _ => {
            DEBUGNAME!(cx, "UNKNOWN");
            cg_error!(c"Unknown event: %i", event);
        }
    }
}

/// EV_GLOBAL_TEAM_SOUND of CG_EntityEvent: the team announcements, by
/// the event's parameter.
fn CG_GlobalTeamSound(mut cx: Cx, parm: c_int) {
    let team = cx.cgs.clientinfo[cx.cg.clientNum as usize].team;
    #[cfg(missionpack)]
    let onefctf = cx.cgs.gametype == GT_1FCTF;
    #[cfg(not(missionpack))]
    let onefctf = false;
    match parm {
        // CTF: red team captured the blue flag, 1FCTF: red team captured the neutral flag
        GTS_RED_CAPTURE => {
            if team == TEAM_RED {
                CG_AddBufferedSound(cx, cx.cgs.media.captureYourTeamSound);
            } else {
                CG_AddBufferedSound(cx, cx.cgs.media.captureOpponentSound);
            }
        }
        // CTF: blue team captured the red flag, 1FCTF: blue team captured the neutral flag
        GTS_BLUE_CAPTURE => {
            if team == TEAM_BLUE {
                CG_AddBufferedSound(cx, cx.cgs.media.captureYourTeamSound);
            } else {
                CG_AddBufferedSound(cx, cx.cgs.media.captureOpponentSound);
            }
        }
        // CTF: blue flag returned, 1FCTF: never used
        GTS_RED_RETURN => {
            if team == TEAM_RED {
                CG_AddBufferedSound(cx, cx.cgs.media.returnYourTeamSound);
            } else {
                CG_AddBufferedSound(cx, cx.cgs.media.returnOpponentSound);
            }
            //
            CG_AddBufferedSound(cx, cx.cgs.media.blueFlagReturnedSound);
        }
        // CTF red flag returned, 1FCTF: neutral flag returned
        GTS_BLUE_RETURN => {
            if team == TEAM_BLUE {
                CG_AddBufferedSound(cx, cx.cgs.media.returnYourTeamSound);
            } else {
                CG_AddBufferedSound(cx, cx.cgs.media.returnOpponentSound);
            }
            //
            CG_AddBufferedSound(cx, cx.cgs.media.redFlagReturnedSound);
        }

        // CTF: red team took blue flag, 1FCTF: blue team took the neutral flag
        GTS_RED_TAKEN => {
            // if this player picked up the flag then a sound is played in CG_CheckLocalSounds
            if cx.cg.snap().ps.powerups[PW_BLUEFLAG as usize] != 0
                || cx.cg.snap().ps.powerups[PW_NEUTRALFLAG as usize] != 0
            {
            } else if team == TEAM_BLUE {
                if onefctf {
                    CG_AddBufferedSound(cx, cx.cgs.media.yourTeamTookTheFlagSound);
                } else {
                    CG_AddBufferedSound(cx, cx.cgs.media.enemyTookYourFlagSound);
                }
            } else if team == TEAM_RED {
                if onefctf {
                    CG_AddBufferedSound(cx, cx.cgs.media.enemyTookTheFlagSound);
                } else {
                    CG_AddBufferedSound(cx, cx.cgs.media.yourTeamTookEnemyFlagSound);
                }
            }
        }
        // CTF: blue team took the red flag, 1FCTF red team took the neutral flag
        GTS_BLUE_TAKEN => {
            // if this player picked up the flag then a sound is played in CG_CheckLocalSounds
            if cx.cg.snap().ps.powerups[PW_REDFLAG as usize] != 0
                || cx.cg.snap().ps.powerups[PW_NEUTRALFLAG as usize] != 0
            {
            } else if team == TEAM_RED {
                if onefctf {
                    CG_AddBufferedSound(cx, cx.cgs.media.yourTeamTookTheFlagSound);
                } else {
                    CG_AddBufferedSound(cx, cx.cgs.media.enemyTookYourFlagSound);
                }
            } else if team == TEAM_BLUE {
                if onefctf {
                    CG_AddBufferedSound(cx, cx.cgs.media.enemyTookTheFlagSound);
                } else {
                    CG_AddBufferedSound(cx, cx.cgs.media.yourTeamTookEnemyFlagSound);
                }
            }
        }
        // Overload: red obelisk is being attacked
        GTS_REDOBELISK_ATTACKED => {
            if team == TEAM_RED {
                CG_AddBufferedSound(cx, cx.cgs.media.yourBaseIsUnderAttackSound);
            }
        }
        // Overload: blue obelisk is being attacked
        GTS_BLUEOBELISK_ATTACKED => {
            if team == TEAM_BLUE {
                CG_AddBufferedSound(cx, cx.cgs.media.yourBaseIsUnderAttackSound);
            }
        }

        GTS_REDTEAM_SCORED => CG_AddBufferedSound(cx, cx.cgs.media.redScoredSound),
        GTS_BLUETEAM_SCORED => CG_AddBufferedSound(cx, cx.cgs.media.blueScoredSound),
        GTS_REDTEAM_TOOK_LEAD => CG_AddBufferedSound(cx, cx.cgs.media.redLeadsSound),
        GTS_BLUETEAM_TOOK_LEAD => CG_AddBufferedSound(cx, cx.cgs.media.blueLeadsSound),
        GTS_TEAMS_ARE_TIED => CG_AddBufferedSound(cx, cx.cgs.media.teamsTiedSound),
        #[cfg(missionpack)]
        GTS_KAMIKAZE => trap_S_StartLocalSound(cx.cgs.media.kamikazeFarSound, CHAN_ANNOUNCER as c_int),
        _ => {}
    }
}

/*
==============
CG_CheckEvents

==============
*/
pub fn CG_CheckEvents(mut cx: Cx, cent: EntRef) {
    // check for event-only entities
    if cx.cent(cent).currentState.eType > ET_EVENTS {
        if cx.cent(cent).previousEvent != 0 {
            return; // already fired
        }
        // if this is a player event set the entity number of the client entity number
        if cx.cent(cent).currentState.eFlags & EF_PLAYER_EVENT != 0 {
            let c = cx.cent_mut(cent);
            c.currentState.number = c.currentState.otherEntityNum;
        }

        let c = cx.cent_mut(cent);
        c.previousEvent = 1;

        c.currentState.event = c.currentState.eType - ET_EVENTS;
    } else {
        // check for events riding with another entity
        let c = cx.cent_mut(cent);
        if c.currentState.event == c.previousEvent {
            return;
        }
        c.previousEvent = c.currentState.event;
        if (c.currentState.event & !EV_EVENT_BITS) == 0 {
            return;
        }
    }

    // calculate the position at exactly the frame time
    let serverTime = cx.cg.snap().serverTime;
    let c = cx.cent_mut(cent);
    BG_EvaluateTrajectory(&c.currentState.pos, serverTime, &mut c.lerpOrigin);
    CG_SetEntitySoundPosition(cx, cent);

    let lerp = cx.cent(cent).lerpOrigin;
    CG_EntityEvent(cx, cent, &lerp);
}
