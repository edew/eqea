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

/// pmove_t, all zero (the C's `memset(&pm, 0, sizeof(pm))`)
fn pmove_zero() -> pmove_t {
    pmove_t {
        cmd: usercmd_t::default(),
        tracemask: 0,
        debugLevel: 0,
        noFootsteps: 0,
        gauntletHit: 0,
        framecount: 0,
        numtouch: 0,
        touchents: [0; 32],
        mins: [0.0; 3],
        maxs: [0.0; 3],
        watertype: 0,
        waterlevel: 0,
        xyspeed: 0.0,
        pmove_fixed: 0,
        pmove_msec: 0,
    }
}

/// Pmove on a client's playerstate: the entity arrays are lent to the server
/// for the traces, so the playerstate is moved out for the call
fn pmove_client(pm: &mut pmove_t, client: usize, g: &mut Game) {
    let mut ps = g.clients[client].ps;
    Pmove(pm, &mut ps, &mut GameEnv(g));
    g.clients[client].ps = ps;
}

/// What pmove tests the world with: the server's traces (trap_Trace_pm and
/// trap_PointContents_pm)
struct GameEnv<'a>(&'a mut Game);

impl PmoveEnv for GameEnv<'_> {
    fn snap_vector(&mut self, v: &mut vec3_t) {
        trap_SnapVector(v);
    }
    fn trace(
        &mut self,
        start: &vec3_t,
        mins: Option<&vec3_t>,
        maxs: Option<&vec3_t>,
        end: &vec3_t,
        passEntityNum: c_int,
        contentMask: c_int,
    ) -> trace_t {
        trap_Trace(start, mins, maxs, end, passEntityNum, contentMask, self.0)
    }
    fn point_contents(&mut self, point: &vec3_t, passEntityNum: c_int) -> c_int {
        trap_PointContents(point, passEntityNum, self.0)
    }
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
pub fn P_DamageFeedback(player: EntNum, g: &mut Game) {
    let mut count: f32;
    let mut angles: vec3_t = [0.0; 3];

    let client = g.ents[player].client.n();
    if g.clients[client].ps.pm_type == PM_DEAD {
        return;
    }

    // total points of damage shot at the player this frame
    count = g.clients[client].damage_blood.wrapping_add(g.clients[client].damage_armor) as f32;
    if count == 0.0 {
        return; // didn't take any damage
    }

    if count > 255.0 {
        count = 255.0;
    }

    // send the information to the client

    // world damage (falling, slime, etc) uses a special code
    // to make the blend blob centered instead of positional
    if g.clients[client].damage_fromWorld != 0 {
        g.clients[client].ps.damagePitch = 255;
        g.clients[client].ps.damageYaw = 255;

        g.clients[client].damage_fromWorld = qfalse;
    } else {
        vectoangles(&g.clients[client].damage_from, &mut angles);
        g.clients[client].ps.damagePitch = c_ftoi(angles[PITCH] / 360.0 * 256.0);
        g.clients[client].ps.damageYaw = c_ftoi(angles[YAW] / 360.0 * 256.0);
    }

    // play an apropriate pain sound
    if (g.level.time > g.ents[player].pain_debounce_time) && (g.ents[player].flags & FL_GODMODE) == 0 {
        g.ents[player].pain_debounce_time = g.level.time.wrapping_add(700);
        G_AddEvent(player, EV_PAIN, g.ents[player].health, g);
        g.clients[client].ps.damageEvent = g.clients[client].ps.damageEvent.wrapping_add(1);
    }

    g.clients[client].ps.damageCount = c_ftoi(count);

    //
    // clear totals
    //
    g.clients[client].damage_blood = 0;
    g.clients[client].damage_armor = 0;
    g.clients[client].damage_knockback = 0;
}

/*
=============
P_WorldEffects

Check for lava / slime contents and drowning
=============
*/
pub fn P_WorldEffects(ent: EntNum, g: &mut Game) {
    let envirosuit: qboolean;
    let waterlevel: c_int;
    let client = g.ents[ent].client.n();

    if g.clients[client].noclip != 0 {
        g.clients[client].airOutTime = g.level.time.wrapping_add(12000); // don't need air
        return;
    }

    waterlevel = g.ents[ent].waterlevel;

    envirosuit = (g.clients[client].ps.powerups[PW_BATTLESUIT as usize] > g.level.time) as qboolean;

    //
    // check for drowning
    //
    if waterlevel == 3 {
        // envirosuit give air
        if envirosuit != 0 {
            g.clients[client].airOutTime = g.level.time.wrapping_add(10000);
        }

        // if out of air, start drowning
        if g.clients[client].airOutTime < g.level.time {
            // drown!
            g.clients[client].airOutTime = g.clients[client].airOutTime.wrapping_add(1000);
            if g.ents[ent].health > 0 {
                // take more damage the longer underwater
                g.ents[ent].damage = g.ents[ent].damage.wrapping_add(2);
                if g.ents[ent].damage > 15 {
                    g.ents[ent].damage = 15;
                }

                // play a gurp sound instead of a normal pain sound
                if g.ents[ent].health <= g.ents[ent].damage {
                    G_Sound(ent, CHAN_VOICE as c_int, G_SoundIndex(c"*drown.wav"), g);
                } else if rand() & 1 != 0 {
                    G_Sound(ent, CHAN_VOICE as c_int, G_SoundIndex(c"sound/player/gurp1.wav"), g);
                } else {
                    G_Sound(ent, CHAN_VOICE as c_int, G_SoundIndex(c"sound/player/gurp2.wav"), g);
                }

                // don't play a normal pain sound
                g.ents[ent].pain_debounce_time = g.level.time.wrapping_add(200);

                let damage = g.ents[ent].damage;
                G_Damage(ent, None, None, None, None, damage, DAMAGE_NO_ARMOR, MOD_WATER, g);
            }
        }
    } else {
        g.clients[client].airOutTime = g.level.time.wrapping_add(12000);
        g.ents[ent].damage = 2;
    }

    //
    // check for sizzle damage (move to pmove?)
    //
    if waterlevel != 0 && (g.ents[ent].watertype & (CONTENTS_LAVA | CONTENTS_SLIME)) != 0 {
        if g.ents[ent].health > 0 && g.ents[ent].pain_debounce_time <= g.level.time {
            if envirosuit != 0 {
                G_AddEvent(ent, EV_POWERUP_BATTLESUIT, 0, g);
            } else {
                if g.ents[ent].watertype & CONTENTS_LAVA != 0 {
                    G_Damage(ent, None, None, None, None, 30i32.wrapping_mul(waterlevel), 0, MOD_LAVA, g);
                }

                if g.ents[ent].watertype & CONTENTS_SLIME != 0 {
                    G_Damage(ent, None, None, None, None, 10i32.wrapping_mul(waterlevel), 0, MOD_SLIME, g);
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
pub fn G_SetClientSound(ent: EntNum, g: &mut Game) {
    let client = g.ents[ent].client.n();
    #[cfg(missionpack)]
    {
        if g.ents[ent].s.eFlags & EF_TICKING != 0 {
            g.clients[client].ps.loopSound = G_SoundIndex(c"sound/weapons/proxmine/wstbtick.wav");
            return;
        }
    }
    if g.ents[ent].waterlevel != 0 && (g.ents[ent].watertype & (CONTENTS_LAVA | CONTENTS_SLIME)) != 0 {
        g.clients[client].ps.loopSound = g.level.snd_fry;
    } else {
        g.clients[client].ps.loopSound = 0;
    }
}

//==============================================================

/*
==============
ClientImpacts
==============
*/
pub fn ClientImpacts(ent: EntNum, pm_: &pmove_t, g: &mut Game) {
    let mut i: c_int;
    let mut j: c_int;
    let trace: trace_t = q3zero::zeroed();

    i = 0;
    while i < pm_.numtouch {
        j = 0;
        while j < i {
            if pm_.touchents[j as usize] == pm_.touchents[i as usize] {
                break;
            }
            j += 1;
        }
        if j != i {
            i += 1;
            continue; // duplicated
        }
        let other = pm_.touchents[i as usize] as usize;

        if (g.ents[ent].r.svFlags & SVF_BOT) != 0 {
            if let Some(touch) = g.ents[ent].touch {
                touch(ent, other, Some(&trace), g);
            }
        }

        let Some(touch) = g.ents[other].touch else {
            i += 1;
            continue;
        };

        touch(other, ent, Some(&trace), g);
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
const range: vec3_t = [40.0, 40.0, 52.0];

pub fn G_TouchTriggers(ent: EntNum, g: &mut Game) {
    let mut i: c_int;
    let num: c_int;
    let mut touch: [c_int; MAX_GENTITIES as usize] = [0; MAX_GENTITIES as usize];
    let trace: trace_t = q3zero::zeroed();
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];

    let Some(client) = g.ents[ent].client.get() else {
        return;
    };

    // dead clients don't activate triggers!
    if g.clients[client].ps.stats[STAT_HEALTH as usize] <= 0 {
        return;
    }

    VectorSubtract(&g.clients[client].ps.origin, &range, &mut mins);
    VectorAdd(&g.clients[client].ps.origin, &range, &mut maxs);

    num = trap_EntitiesInBox(&mins, &maxs, &mut touch, g);

    // can't use ent->absmin, because that has a one unit pad
    VectorAdd(&g.clients[client].ps.origin, &g.ents[ent].r.mins, &mut mins);
    VectorAdd(&g.clients[client].ps.origin, &g.ents[ent].r.maxs, &mut maxs);

    i = 0;
    while i < num {
        let hit = touch[i as usize] as usize;
        i += 1;

        if g.ents[hit].touch.is_none() && g.ents[ent].touch.is_none() {
            continue;
        }
        if (g.ents[hit].r.contents & CONTENTS_TRIGGER) == 0 {
            continue;
        }

        // ignore most entities if a spectator
        if g.clients[client].sess.sessionTeam == TEAM_SPECTATOR {
            if g.ents[hit].s.eType != ET_TELEPORT_TRIGGER &&
                // this is ugly but adding a new ET_? type will
                // most likely cause network incompatibilities
                g.ents[hit].touch.map(|f| f as *const () as usize) != Some(Touch_DoorTrigger as *const () as usize)
            {
                continue;
            }
        }

        // use seperate code for determining if an item is picked up
        // so you don't have to actually contact its bounding box
        if g.ents[hit].s.eType == ET_ITEM {
            if !BG_PlayerTouchesItem(&g.clients[client].ps, &g.ents[hit].s, g.level.time) {
                continue;
            }
        } else if !trap_EntityContact(&mins, &maxs, &g.ents[hit]) {
            continue;
        }

        if let Some(f) = g.ents[hit].touch {
            f(hit, ent, Some(&trace), g);
        }

        if (g.ents[ent].r.svFlags & SVF_BOT) != 0 {
            if let Some(touch) = g.ents[ent].touch {
                touch(ent, hit, Some(&trace), g);
            }
        }
    }

    // if we didn't touch a jump pad this pmove frame
    if g.clients[client].ps.jumppad_frame != g.clients[client].ps.pmove_framecount {
        g.clients[client].ps.jumppad_frame = 0;
        g.clients[client].ps.jumppad_ent = 0;
    }
}

/*
=================
SpectatorThink
=================
*/
/// (the C's `ucmd` is the client's `pers.cmd`, always)
pub fn SpectatorThink(ent: EntNum, g: &mut Game) {
    let client = g.ents[ent].client.n();

    if g.clients[client].sess.spectatorState != SPECTATOR_FOLLOW {
        g.clients[client].ps.pm_type = PM_SPECTATOR;
        g.clients[client].ps.speed = 400; // faster than normal

        // set up for pmove
        let mut pm_ = pmove_zero();
        pm_.cmd = g.clients[client].pers.cmd;
        pm_.tracemask = MASK_PLAYERSOLID & !CONTENTS_BODY; // spectators can fly through bodies

        // perform a pmove
        pmove_client(&mut pm_, client, g);
        // save results of pmove
        let origin = g.clients[client].ps.origin;
        VectorCopy(&origin, &mut g.ents[ent].s.origin);

        G_TouchTriggers(ent, g);
        trap_UnlinkEntity(&mut g.ents[ent]);
    }

    let c = &mut g.clients[client];
    c.oldbuttons = c.buttons;
    c.buttons = c.pers.cmd.buttons;

    // attack button cycles through spectators
    if (c.buttons & BUTTON_ATTACK) != 0 && (c.oldbuttons & BUTTON_ATTACK) == 0 {
        Cmd_FollowCycle_f(ent, 1, g);
    }
}

/*
=================
ClientInactivityTimer

Returns qfalse if the client is dropped
=================
*/
pub fn ClientInactivityTimer(client: usize, g: &mut Game) -> qboolean {
    if g.cv.g_inactivity.integer == 0 {
        // give everyone some time, so if the operator sets g_inactivity during
        // gameplay, everyone isn't kicked
        g.clients[client].inactivityTime = g.level.time.wrapping_add(60 * 1000);
        g.clients[client].inactivityWarning = qfalse;
    } else if g.clients[client].pers.cmd.forwardmove != 0
        || g.clients[client].pers.cmd.rightmove != 0
        || g.clients[client].pers.cmd.upmove != 0
        || (g.clients[client].pers.cmd.buttons & BUTTON_ATTACK) != 0
    {
        g.clients[client].inactivityTime = g.level.time.wrapping_add(g.cv.g_inactivity.integer.wrapping_mul(1000));
        g.clients[client].inactivityWarning = qfalse;
    } else if g.clients[client].pers.localClient == 0 {
        if g.level.time > g.clients[client].inactivityTime {
            trap_DropClient(client as c_int, c"Dropped due to inactivity", g);
            return qfalse;
        }
        if g.level.time > g.clients[client].inactivityTime.wrapping_sub(10000)
            && g.clients[client].inactivityWarning == 0
        {
            g.clients[client].inactivityWarning = qtrue;
            trap_SendServerCommand(client as c_int, c"cp \"Ten seconds until inactivity drop!\n\"");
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
pub fn ClientTimerActions(ent: EntNum, msec: c_int, g: &mut Game) {
    #[cfg(missionpack)]
    let mut maxHealth: c_int;

    let client = g.ents[ent].client.n();
    g.clients[client].timeResidual = g.clients[client].timeResidual.wrapping_add(msec);

    while g.clients[client].timeResidual >= 1000 {
        g.clients[client].timeResidual -= 1000;

        // regenerate
        #[cfg(missionpack)]
        let regen = {
            if bg_itemlist_giTag(g.clients[client].ps.stats[STAT_PERSISTANT_POWERUP as usize]) == PW_GUARD {
                maxHealth = g.clients[client].ps.stats[STAT_MAX_HEALTH as usize] / 2;
            } else if g.clients[client].ps.powerups[PW_REGEN as usize] != 0 {
                maxHealth = g.clients[client].ps.stats[STAT_MAX_HEALTH as usize];
            } else {
                maxHealth = 0;
            }
            if maxHealth != 0 {
                if g.ents[ent].health < maxHealth {
                    g.ents[ent].health = g.ents[ent].health.wrapping_add(15);
                    if g.ents[ent].health as f32 > maxHealth as f32 * 1.1 {
                        g.ents[ent].health = c_ftoi(maxHealth as f32 * 1.1);
                    }
                    G_AddEvent(ent, EV_POWERUP_REGEN, 0, g);
                } else if g.ents[ent].health < maxHealth.wrapping_mul(2) {
                    g.ents[ent].health = g.ents[ent].health.wrapping_add(5);
                    if g.ents[ent].health > maxHealth.wrapping_mul(2) {
                        g.ents[ent].health = maxHealth.wrapping_mul(2);
                    }
                    G_AddEvent(ent, EV_POWERUP_REGEN, 0, g);
                }
                true
            } else {
                false
            }
        };
        #[cfg(not(missionpack))]
        let regen = {
            if g.clients[client].ps.powerups[PW_REGEN as usize] != 0 {
                let max = g.clients[client].ps.stats[STAT_MAX_HEALTH as usize];
                if g.ents[ent].health < max {
                    g.ents[ent].health = g.ents[ent].health.wrapping_add(15);
                    if g.ents[ent].health as f32 > max as f32 * 1.1 {
                        g.ents[ent].health = c_ftoi(max as f32 * 1.1);
                    }
                    G_AddEvent(ent, EV_POWERUP_REGEN, 0, g);
                } else if g.ents[ent].health < max.wrapping_mul(2) {
                    g.ents[ent].health = g.ents[ent].health.wrapping_add(5);
                    if g.ents[ent].health > max.wrapping_mul(2) {
                        g.ents[ent].health = max.wrapping_mul(2);
                    }
                    G_AddEvent(ent, EV_POWERUP_REGEN, 0, g);
                }
                true
            } else {
                false
            }
        };
        if !regen {
            // count down health when over max
            if g.ents[ent].health > g.clients[client].ps.stats[STAT_MAX_HEALTH as usize] {
                g.ents[ent].health = g.ents[ent].health.wrapping_sub(1);
            }
        }

        // count down armor when over max
        if g.clients[client].ps.stats[STAT_ARMOR as usize] > g.clients[client].ps.stats[STAT_MAX_HEALTH as usize] {
            g.clients[client].ps.stats[STAT_ARMOR as usize] =
                g.clients[client].ps.stats[STAT_ARMOR as usize].wrapping_sub(1);
        }
    }
    #[cfg(missionpack)]
    {
        if bg_itemlist_giTag(g.clients[client].ps.stats[STAT_PERSISTANT_POWERUP as usize]) == PW_AMMOREGEN {
            let mut w: c_int;
            let mut max: c_int;
            let mut inc: c_int;
            let mut t: c_int;
            let weapList: [c_int; 11] = [
                WP_MACHINEGUN,
                WP_SHOTGUN,
                WP_GRENADE_LAUNCHER,
                WP_ROCKET_LAUNCHER,
                WP_LIGHTNING,
                WP_RAILGUN,
                WP_PLASMAGUN,
                WP_BFG,
                WP_NAILGUN,
                WP_PROX_LAUNCHER,
                WP_CHAINGUN,
            ];
            let weapCount = weapList.len() as c_int;
            //
            for i in 0..weapCount {
                w = weapList[i as usize];

                match w {
                    WP_MACHINEGUN => {
                        max = 50;
                        inc = 4;
                        t = 1000;
                    }
                    WP_SHOTGUN => {
                        max = 10;
                        inc = 1;
                        t = 1500;
                    }
                    WP_GRENADE_LAUNCHER => {
                        max = 10;
                        inc = 1;
                        t = 2000;
                    }
                    WP_ROCKET_LAUNCHER => {
                        max = 10;
                        inc = 1;
                        t = 1750;
                    }
                    WP_LIGHTNING => {
                        max = 50;
                        inc = 5;
                        t = 1500;
                    }
                    WP_RAILGUN => {
                        max = 10;
                        inc = 1;
                        t = 1750;
                    }
                    WP_PLASMAGUN => {
                        max = 50;
                        inc = 5;
                        t = 1500;
                    }
                    WP_BFG => {
                        max = 10;
                        inc = 1;
                        t = 4000;
                    }
                    WP_NAILGUN => {
                        max = 10;
                        inc = 1;
                        t = 1250;
                    }
                    WP_PROX_LAUNCHER => {
                        max = 5;
                        inc = 1;
                        t = 2000;
                    }
                    WP_CHAINGUN => {
                        max = 100;
                        inc = 5;
                        t = 1000;
                    }
                    _ => {
                        max = 0;
                        inc = 0;
                        t = 1000;
                    }
                }
                let wi = w as usize;
                let c = &mut g.clients[client];
                c.ammoTimes[wi] = c.ammoTimes[wi].wrapping_add(msec);
                if c.ps.ammo[wi] >= max {
                    c.ammoTimes[wi] = 0;
                }
                if c.ammoTimes[wi] >= t {
                    while c.ammoTimes[wi] >= t {
                        c.ammoTimes[wi] -= t;
                    }
                    c.ps.ammo[wi] = c.ps.ammo[wi].wrapping_add(inc);
                    if c.ps.ammo[wi] > max {
                        c.ps.ammo[wi] = max;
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
pub fn ClientIntermissionThink(client: usize, g: &mut Game) {
    let c = &mut g.clients[client];
    c.ps.eFlags &= !EF_TALK;
    c.ps.eFlags &= !EF_FIRING;

    // the level will exit when everyone wants to or after timeouts

    // swap and latch button actions
    c.oldbuttons = c.buttons;
    c.buttons = c.pers.cmd.buttons;
    if c.buttons & (BUTTON_ATTACK | BUTTON_USE_HOLDABLE) & (c.oldbuttons ^ c.buttons) != 0 {
        // this used to be an ^1 but once a player says ready, it should stick
        c.readyToExit = 1;
    }
}

/*
================
ClientEvents

Events will be passed on to the clients for presentation,
but any server game effects are handled here
================
*/
pub fn ClientEvents(ent: EntNum, mut oldEventSequence: c_int, g: &mut Game) {
    let mut i: c_int;
    let mut j: c_int;
    let mut event: c_int;
    let mut damage: c_int;
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    //	qboolean	fired;
    let mut item: Option<usize>;

    let client = g.ents[ent].client.n();

    if oldEventSequence < g.clients[client].ps.eventSequence.wrapping_sub(MAX_PS_EVENTS) {
        oldEventSequence = g.clients[client].ps.eventSequence.wrapping_sub(MAX_PS_EVENTS);
    }
    i = oldEventSequence;
    while i < g.clients[client].ps.eventSequence {
        event = g.clients[client].ps.events[(i & (MAX_PS_EVENTS - 1)) as usize];

        match event {
            EV_FALL_MEDIUM | EV_FALL_FAR => 'fall: {
                if g.ents[ent].s.eType != ET_PLAYER {
                    break 'fall; // not in the player model
                }
                if g.cv.g_dmflags.integer & DF_NO_FALLING != 0 {
                    break 'fall;
                }
                if event == EV_FALL_FAR {
                    damage = 10;
                } else {
                    damage = 5;
                }
                g.ents[ent].pain_debounce_time = g.level.time.wrapping_add(200); // no normal pain sound
                G_Damage(ent, None, None, None, None, damage, 0, MOD_FALLING, g);
            }

            EV_FIRE_WEAPON => {
                FireWeapon(ent, g);
            }

            EV_USE_ITEM1 => {
                // teleporter
                // drop flags in CTF
                item = None;
                j = 0;

                if g.clients[client].ps.powerups[PW_REDFLAG as usize] != 0 {
                    item = BG_FindItemForPowerup(PW_REDFLAG);
                    j = PW_REDFLAG;
                } else if g.clients[client].ps.powerups[PW_BLUEFLAG as usize] != 0 {
                    item = BG_FindItemForPowerup(PW_BLUEFLAG);
                    j = PW_BLUEFLAG;
                } else if g.clients[client].ps.powerups[PW_NEUTRALFLAG as usize] != 0 {
                    item = BG_FindItemForPowerup(PW_NEUTRALFLAG);
                    j = PW_NEUTRALFLAG;
                }

                if let Some(item) = item {
                    let drop = Drop_Item(ent, item, 0.0, g);
                    // decide how many seconds it has left
                    g.ents[drop].count = g.clients[client].ps.powerups[j as usize].wrapping_sub(g.level.time) / 1000;
                    if g.ents[drop].count < 1 {
                        g.ents[drop].count = 1;
                    }

                    g.clients[client].ps.powerups[j as usize] = 0;
                }

                #[cfg(missionpack)]
                {
                    if g.cv.g_gametype.integer == GT_HARVESTER {
                        if g.clients[client].ps.generic1 > 0 {
                            if g.clients[client].sess.sessionTeam == TEAM_RED {
                                item = BG_FindItem(c"Blue Cube");
                            } else {
                                item = BG_FindItem(c"Red Cube");
                            }
                            if let Some(item) = item {
                                j = 0;
                                while j < g.clients[client].ps.generic1 {
                                    let drop = Drop_Item(ent, item, 0.0, g);
                                    if g.clients[client].sess.sessionTeam == TEAM_RED {
                                        g.ents[drop].spawnflags = TEAM_BLUE;
                                    } else {
                                        g.ents[drop].spawnflags = TEAM_RED;
                                    }
                                    j += 1;
                                }
                            }
                            g.clients[client].ps.generic1 = 0;
                        }
                    }
                }
                let porigin = g.clients[client].ps.origin;
                SelectSpawnPoint(&porigin, &mut origin, &mut angles, g);
                TeleportPlayer(ent, &origin, &angles, g);
            }

            EV_USE_ITEM2 => {
                // medkit
                g.ents[ent].health = g.clients[client].ps.stats[STAT_MAX_HEALTH as usize].wrapping_add(25);
            }

            #[cfg(missionpack)]
            EV_USE_ITEM3 => {
                // kamikaze
                // make sure the invulnerability is off
                g.clients[client].invulnerabilityTime = 0;
                // start the kamikze
                G_StartKamikaze(ent, g);
            }

            #[cfg(missionpack)]
            EV_USE_ITEM4 => {
                // portal
                if g.clients[client].portalID != 0 {
                    DropPortalSource(ent, g);
                } else {
                    DropPortalDestination(ent, g);
                }
            }
            #[cfg(missionpack)]
            EV_USE_ITEM5 => {
                // invulnerability
                g.clients[client].invulnerabilityTime = g.level.time.wrapping_add(10000);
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
fn StuckInOtherClient(ent: EntNum, g: &Game) -> c_int {
    let mut i = 0;
    while i < MAX_CLIENTS {
        let e2 = i as usize;
        i += 1;
        if e2 == ent {
            continue;
        }
        if g.ents[e2].inuse == 0 {
            continue;
        }
        if g.ents[e2].client.is_none() {
            continue;
        }
        if g.ents[e2].health <= 0 {
            continue;
        }
        //
        if g.ents[e2].r.absmin[0] > g.ents[ent].r.absmax[0] {
            continue;
        }
        if g.ents[e2].r.absmin[1] > g.ents[ent].r.absmax[1] {
            continue;
        }
        if g.ents[e2].r.absmin[2] > g.ents[ent].r.absmax[2] {
            continue;
        }
        if g.ents[e2].r.absmax[0] < g.ents[ent].r.absmin[0] {
            continue;
        }
        if g.ents[e2].r.absmax[1] < g.ents[ent].r.absmin[1] {
            continue;
        }
        if g.ents[e2].r.absmax[2] < g.ents[ent].r.absmin[2] {
            continue;
        }
        return qtrue as c_int;
    }
    qfalse as c_int
}

// void BotTestSolid(vec3_t origin); (a prototype the C never uses)

/*
==============
SendPendingPredictableEvents
==============
*/
/// `ps` is client `client`'s playerState
pub fn SendPendingPredictableEvents(client: usize, g: &mut Game) {
    let event: c_int;
    let seq: c_int;
    let extEvent: c_int;
    let number: c_int;

    // if there are still events pending
    if g.clients[client].ps.entityEventSequence < g.clients[client].ps.eventSequence {
        // create a temporary entity for this event which is sent to everyone
        // except the client who generated the event
        let ps = &mut g.clients[client].ps;
        seq = ps.entityEventSequence & (MAX_PS_EVENTS - 1);
        event = ps.events[seq as usize] | ((ps.entityEventSequence & 3) << 8);
        // set external event to zero before calling BG_PlayerStateToEntityState
        extEvent = ps.externalEvent;
        ps.externalEvent = 0;
        // create temporary entity for event
        let origin = ps.origin;
        let t = G_TempEntity(&origin, event, g);
        number = g.ents[t].s.number;
        BG_PlayerStateToEntityState(&mut g.clients[client].ps, &mut g.ents[t].s, true);
        let ps = &mut g.clients[client].ps;
        let te = &mut g.ents[t];
        te.s.number = number;
        te.s.eType = ET_EVENTS.wrapping_add(event);
        te.s.eFlags |= EF_PLAYER_EVENT;
        te.s.otherEntityNum = ps.clientNum;
        // send to everyone except the client who generated the event
        te.r.svFlags |= SVF_NOTSINGLECLIENT;
        te.r.singleClient = ps.clientNum;
        // set back external event
        ps.externalEvent = extEvent;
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
pub fn ClientThink_real(ent: EntNum, g: &mut Game) {
    let oldEventSequence: c_int;
    let mut msec: c_int;

    let client = g.ents[ent].client.n();

    // don't think if the client is not yet connected (and thus not yet spawned in)
    if g.clients[client].pers.connected != CON_CONNECTED {
        return;
    }
    // mark the time, so the connection sprite can be removed
    // (the C's ucmd is `&client->pers.cmd`)

    // sanity check the command time to prevent speedup cheating
    if g.clients[client].pers.cmd.serverTime > g.level.time.wrapping_add(200) {
        g.clients[client].pers.cmd.serverTime = g.level.time.wrapping_add(200);
        //		G_Printf("serverTime <<<<<\n" );
    }
    if g.clients[client].pers.cmd.serverTime < g.level.time.wrapping_sub(1000) {
        g.clients[client].pers.cmd.serverTime = g.level.time.wrapping_sub(1000);
        //		G_Printf("serverTime >>>>>\n" );
    }

    msec = g.clients[client].pers.cmd.serverTime.wrapping_sub(g.clients[client].ps.commandTime);
    // following others may result in bad times, but we still want
    // to check for follow toggles
    if msec < 1 && g.clients[client].sess.spectatorState != SPECTATOR_FOLLOW {
        return;
    }
    if msec > 200 {
        msec = 200;
    }

    if g.cv.pmove_msec.integer < 8 {
        trap_Cvar_Set(c"pmove_msec", c"8");
    } else if g.cv.pmove_msec.integer > 33 {
        trap_Cvar_Set(c"pmove_msec", c"33");
    }

    if g.cv.pmove_fixed.integer != 0 || g.clients[client].pers.pmoveFixed != 0 {
        let pm_msec = g.cv.pmove_msec.integer;
        if pm_msec == 0 {
            // the C divides by zero here (see the module comment)
            g_error!(c"ClientThink_real: pmove_msec 0");
            return;
        }
        let c = &mut g.clients[client].pers.cmd;
        c.serverTime = (c.serverTime.wrapping_add(pm_msec).wrapping_sub(1).wrapping_div(pm_msec)).wrapping_mul(pm_msec);
        //if (ucmd->serverTime - client->ps.commandTime <= 0)
        //	return;
    }

    //
    // check for exiting intermission
    //
    if g.level.intermissiontime != 0 {
        ClientIntermissionThink(client, g);
        return;
    }

    // spectators don't do much
    if g.clients[client].sess.sessionTeam == TEAM_SPECTATOR {
        if g.clients[client].sess.spectatorState == SPECTATOR_SCOREBOARD {
            return;
        }
        SpectatorThink(ent, g);
        return;
    }

    // check for inactivity timer, but never drop the local client of a non-dedicated server
    if ClientInactivityTimer(client, g) == 0 {
        return;
    }

    // clear the rewards if time
    if g.level.time > g.clients[client].rewardTime {
        g.clients[client].ps.eFlags &= !(EF_AWARD_IMPRESSIVE
            | EF_AWARD_EXCELLENT
            | EF_AWARD_GAUNTLET
            | EF_AWARD_ASSIST
            | EF_AWARD_DEFEND
            | EF_AWARD_CAP);
    }

    if g.clients[client].noclip != 0 {
        g.clients[client].ps.pm_type = PM_NOCLIP;
    } else if g.clients[client].ps.stats[STAT_HEALTH as usize] <= 0 {
        g.clients[client].ps.pm_type = PM_DEAD;
    } else {
        g.clients[client].ps.pm_type = PM_NORMAL;
    }

    g.clients[client].ps.gravity = c_ftoi(g.cv.g_gravity.value);

    // set speed
    g.clients[client].ps.speed = c_ftoi(g.cv.g_speed.value);

    #[cfg(missionpack)]
    let scout = bg_itemlist_giTag(g.clients[client].ps.stats[STAT_PERSISTANT_POWERUP as usize]) == PW_SCOUT;
    #[cfg(not(missionpack))]
    let scout = false;
    if scout {
        g.clients[client].ps.speed = c_ftoi(g.clients[client].ps.speed as f32 * 1.5);
    } else if g.clients[client].ps.powerups[PW_HASTE as usize] != 0 {
        g.clients[client].ps.speed = c_ftoi(g.clients[client].ps.speed as f32 * 1.3);
    }

    // Let go of the hook if we aren't firing
    if g.clients[client].ps.weapon == WP_GRAPPLING_HOOK && (g.clients[client].pers.cmd.buttons & BUTTON_ATTACK) == 0 {
        if let Some(hook) = g.clients[client].hook.get() {
            Weapon_HookFree(hook, g);
        }
    }

    // set up for pmove
    oldEventSequence = g.clients[client].ps.eventSequence;

    let mut pm_ = pmove_zero();

    // check for the hit-scan gauntlet, don't let the action
    // go through as an attack unless it actually hits something
    if g.clients[client].ps.weapon == WP_GAUNTLET
        && (g.clients[client].pers.cmd.buttons & BUTTON_TALK) == 0
        && (g.clients[client].pers.cmd.buttons & BUTTON_ATTACK) != 0
        && g.clients[client].ps.weaponTime <= 0
    {
        pm_.gauntletHit = CheckGauntletAttack(ent, g);
    }

    if g.ents[ent].flags & FL_FORCE_GESTURE != 0 {
        g.ents[ent].flags &= !FL_FORCE_GESTURE;
        g.clients[client].pers.cmd.buttons |= BUTTON_GESTURE;
    }

    #[cfg(missionpack)]
    {
        // check for invulnerability expansion before doing the Pmove
        if g.clients[client].ps.powerups[PW_INVULNERABILITY as usize] != 0 {
            if (g.clients[client].ps.pm_flags & PMF_INVULEXPAND) == 0 {
                let mins: vec3_t = [-42.0, -42.0, -42.0];
                let maxs: vec3_t = [42.0, 42.0, 42.0];
                let mut oldmins: vec3_t = [0.0; 3];
                let mut oldmaxs: vec3_t = [0.0; 3];

                VectorCopy(&g.ents[ent].r.mins, &mut oldmins);
                VectorCopy(&g.ents[ent].r.maxs, &mut oldmaxs);
                // expand
                VectorCopy(&mins, &mut g.ents[ent].r.mins);
                VectorCopy(&maxs, &mut g.ents[ent].r.maxs);
                trap_LinkEntity(&mut g.ents[ent]);
                // check if this would get anyone stuck in this player
                if StuckInOtherClient(ent, g) == 0 {
                    // set flag so the expanded size will be set in PM_CheckDuck
                    g.clients[client].ps.pm_flags |= PMF_INVULEXPAND;
                }
                // set back
                VectorCopy(&oldmins, &mut g.ents[ent].r.mins);
                VectorCopy(&oldmaxs, &mut g.ents[ent].r.maxs);
                trap_LinkEntity(&mut g.ents[ent]);
            }
        }
    }

    pm_.cmd = g.clients[client].pers.cmd;
    if g.clients[client].ps.pm_type == PM_DEAD {
        pm_.tracemask = MASK_PLAYERSOLID & !CONTENTS_BODY;
    } else if g.ents[ent].r.svFlags & SVF_BOT != 0 {
        pm_.tracemask = MASK_PLAYERSOLID | CONTENTS_BOTCLIP;
    } else {
        pm_.tracemask = MASK_PLAYERSOLID;
    }
    pm_.debugLevel = g.cv.g_debugMove.integer;
    pm_.noFootsteps = ((g.cv.g_dmflags.integer & DF_NO_FOOTSTEPS) > 0) as qboolean;

    pm_.pmove_fixed = g.cv.pmove_fixed.integer | g.clients[client].pers.pmoveFixed as c_int;
    pm_.pmove_msec = g.cv.pmove_msec.integer;

    let porigin = g.clients[client].ps.origin;
    VectorCopy(&porigin, &mut g.clients[client].oldOrigin);

    #[cfg(missionpack)]
    {
        if g.level.intermissionQueued != 0 && g.cv.g_singlePlayer.integer != 0 {
            if g.level.time.wrapping_sub(g.level.intermissionQueued) >= 1000 {
                pm_.cmd.buttons = 0;
                pm_.cmd.forwardmove = 0;
                pm_.cmd.rightmove = 0;
                pm_.cmd.upmove = 0;
                if g.level.time.wrapping_sub(g.level.intermissionQueued) >= 2000
                    && g.level.time.wrapping_sub(g.level.intermissionQueued) <= 2500
                {
                    trap_SendConsoleCommand(EXEC_APPEND as c_int, c"centerview\n");
                }
                g.clients[client].ps.pm_type = PM_SPINTERMISSION;
            }
        }
        pmove_client(&mut pm_, client, g);
    }
    #[cfg(not(missionpack))]
    {
        pmove_client(&mut pm_, client, g);
    }

    // save results of pmove
    if g.clients[client].ps.eventSequence != oldEventSequence {
        g.ents[ent].eventTime = g.level.time;
    }
    if g.cv.g_smoothClients.integer != 0 {
        let commandTime = g.clients[client].ps.commandTime;
        BG_PlayerStateToEntityStateExtraPolate(&mut g.clients[client].ps, &mut g.ents[ent].s, commandTime, true);
    } else {
        BG_PlayerStateToEntityState(&mut g.clients[client].ps, &mut g.ents[ent].s, true);
    }
    SendPendingPredictableEvents(client, g);

    if (g.clients[client].ps.eFlags & EF_FIRING) == 0 {
        g.clients[client].fireHeld = qfalse; // for grapple
    }

    // use the snapped origin for linking so it matches client predicted versions
    let base = g.ents[ent].s.pos.trBase;
    VectorCopy(&base, &mut g.ents[ent].r.currentOrigin);

    VectorCopy(&pm_.mins, &mut g.ents[ent].r.mins);
    VectorCopy(&pm_.maxs, &mut g.ents[ent].r.maxs);

    g.ents[ent].waterlevel = pm_.waterlevel;
    g.ents[ent].watertype = pm_.watertype;

    // execute client events
    ClientEvents(ent, oldEventSequence, g);

    // link entity now, after any personal teleporters have been used
    trap_LinkEntity(&mut g.ents[ent]);
    if g.clients[client].noclip == 0 {
        G_TouchTriggers(ent, g);
    }

    // NOTE: now copy the exact origin over otherwise clients can be snapped into solid
    let porigin = g.clients[client].ps.origin;
    VectorCopy(&porigin, &mut g.ents[ent].r.currentOrigin);

    //test for solid areas in the AAS file
    BotTestAAS(&porigin, g);

    // touch other objects
    ClientImpacts(ent, &pm_, g);

    // save results of triggers and client events
    if g.clients[client].ps.eventSequence != oldEventSequence {
        g.ents[ent].eventTime = g.level.time;
    }

    // swap and latch button actions
    let c = &mut g.clients[client];
    c.oldbuttons = c.buttons;
    c.buttons = c.pers.cmd.buttons;
    c.latched_buttons |= c.buttons & !c.oldbuttons;

    // check for respawning
    if g.clients[client].ps.stats[STAT_HEALTH as usize] <= 0 {
        // wait for the attack button to be pressed
        if g.level.time > g.clients[client].respawnTime {
            // forcerespawn is to prevent users from waiting out powerups
            if g.cv.g_forcerespawn.integer > 0
                && g.level.time.wrapping_sub(g.clients[client].respawnTime)
                    > g.cv.g_forcerespawn.integer.wrapping_mul(1000)
            {
                respawn(ent, g);
                return;
            }

            // pressing attack or use is the normal respawn method
            if g.clients[client].pers.cmd.buttons & (BUTTON_ATTACK | BUTTON_USE_HOLDABLE) != 0 {
                respawn(ent, g);
            }
        }
        return;
    }

    // perform once-a-second actions
    ClientTimerActions(ent, msec, g);
}

/*
==================
ClientThink

A new command has arrived from the client
==================
*/
pub fn ClientThink(clientNum: c_int, g: &mut Game) {
    let ent = clientNum as usize;
    let client = g.ents[ent].client.n();
    g.clients[client].pers.cmd = trap_GetUsercmd(clientNum);

    // mark the time we got info, so we can display the
    // phone jack if they don't get any for a while
    g.clients[client].lastCmdTime = g.level.time;

    if (g.ents[ent].r.svFlags & SVF_BOT) == 0 && g.cv.g_synchronousClients.integer == 0 {
        ClientThink_real(ent, g);
    }
}

pub fn G_RunClient(ent: EntNum, g: &mut Game) {
    if (g.ents[ent].r.svFlags & SVF_BOT) == 0 && g.cv.g_synchronousClients.integer == 0 {
        return;
    }
    let client = g.ents[ent].client.n();
    g.clients[client].pers.cmd.serverTime = g.level.time;
    ClientThink_real(ent, g);
}

/*
==================
SpectatorClientEndFrame

==================
*/
pub fn SpectatorClientEndFrame(ent: EntNum, g: &mut Game) {
    let me = g.ents[ent].client.n();

    // if we are doing a chase cam or a remote view, grab the latest info
    if g.clients[me].sess.spectatorState == SPECTATOR_FOLLOW {
        let mut clientNum: c_int;
        let flags: c_int;

        clientNum = g.clients[me].sess.spectatorClient;

        // team follow1 and team follow2 go to whatever clients are playing
        if clientNum == -1 {
            clientNum = g.level.follow1;
        } else if clientNum == -2 {
            clientNum = g.level.follow2;
        }
        if clientNum >= 0 {
            let cl = clientNum as usize;
            if g.clients[cl].pers.connected == CON_CONNECTED && g.clients[cl].sess.sessionTeam != TEAM_SPECTATOR {
                flags = (g.clients[cl].ps.eFlags & !(EF_VOTED | EF_TEAMVOTED))
                    | (g.clients[me].ps.eFlags & (EF_VOTED | EF_TEAMVOTED));
                g.clients[me].ps = g.clients[cl].ps;
                g.clients[me].ps.pm_flags |= PMF_FOLLOW;
                g.clients[me].ps.eFlags = flags;
                return;
            } else {
                // drop them to free spectators unless they are dedicated camera followers
                if g.clients[me].sess.spectatorClient >= 0 {
                    g.clients[me].sess.spectatorState = SPECTATOR_FREE;
                    ClientBegin(me as c_int, g);
                }
            }
        }
    }

    if g.clients[me].sess.spectatorState == SPECTATOR_SCOREBOARD {
        g.clients[me].ps.pm_flags |= PMF_SCOREBOARD;
    } else {
        g.clients[me].ps.pm_flags &= !PMF_SCOREBOARD;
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
pub fn ClientEndFrame(ent: EntNum, g: &mut Game) {
    let mut i: c_int;

    let client = g.ents[ent].client.n();
    if g.clients[client].sess.sessionTeam == TEAM_SPECTATOR {
        SpectatorClientEndFrame(ent, g);
        return;
    }

    // turn off any expired powerups
    i = 0;
    while i < MAX_POWERUPS {
        if g.clients[client].ps.powerups[i as usize] < g.level.time {
            g.clients[client].ps.powerups[i as usize] = 0;
        }
        i += 1;
    }

    #[cfg(missionpack)]
    {
        let pp = g.clients[client].ps.stats[STAT_PERSISTANT_POWERUP as usize];
        let time = g.level.time;
        let c = &mut g.clients[client];
        // set powerup for player animation
        if bg_itemlist_giTag(pp) == PW_GUARD {
            c.ps.powerups[PW_GUARD as usize] = time;
        }
        if bg_itemlist_giTag(pp) == PW_SCOUT {
            c.ps.powerups[PW_SCOUT as usize] = time;
        }
        if bg_itemlist_giTag(pp) == PW_DOUBLER {
            c.ps.powerups[PW_DOUBLER as usize] = time;
        }
        if bg_itemlist_giTag(pp) == PW_AMMOREGEN {
            c.ps.powerups[PW_AMMOREGEN as usize] = time;
        }
        if c.invulnerabilityTime > time {
            c.ps.powerups[PW_INVULNERABILITY as usize] = time;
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
    if g.level.intermissiontime != 0 {
        return;
    }

    // burn from lava, etc
    P_WorldEffects(ent, g);

    // apply all the damage taken this frame
    P_DamageFeedback(ent, g);

    // add the EF_CONNECTION flag if we haven't gotten commands recently
    if g.level.time.wrapping_sub(g.clients[client].lastCmdTime) > 1000 {
        g.ents[ent].s.eFlags |= EF_CONNECTION;
    } else {
        g.ents[ent].s.eFlags &= !EF_CONNECTION;
    }

    g.clients[client].ps.stats[STAT_HEALTH as usize] = g.ents[ent].health; // FIXME: get rid of ent->health...

    G_SetClientSound(ent, g);

    // set the latest infor
    if g.cv.g_smoothClients.integer != 0 {
        let commandTime = g.clients[client].ps.commandTime;
        BG_PlayerStateToEntityStateExtraPolate(&mut g.clients[client].ps, &mut g.ents[ent].s, commandTime, true);
    } else {
        BG_PlayerStateToEntityState(&mut g.clients[client].ps, &mut g.ents[ent].s, true);
    }
    SendPendingPredictableEvents(client, g);

    // set the bit for the reachability area the client is currently in
    //	i = trap_AAS_PointReachabilityAreaIndex( ent->client->ps.origin );
    //	ent->client->areabits[i >> 3] |= 1 << (i & 7);
}
