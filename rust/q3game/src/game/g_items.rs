//! g_items.c: items on the map. Spawning them (dropped to the floor on the
//! third frame), picking them up (weapons, ammo, armor, health, powerups,
//! holdables; missionpack's persistant powerups), respawning them, the
//! registered-items config string, and items thrown or dropped by players
//! bouncing until they rest.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
//!
//! Found in the C: nothing undefined.

// The C's #ifdef MISSIONPACK leaves some variables unused or never
// reassigned in baseq3.
#![cfg_attr(not(missionpack), allow(unused_mut, unused_variables))]

use super::*;

/*

  Items are any object that a player can touch to gain some effect.

  Pickup will return the number of seconds until they should respawn.

  all items should pop when dropped in lava or slime

  Respawnable items don't actually go away when picked up, they are
  just made invisible and untouchable.  This allows them to ride
  movers and respawn apropriately.
*/

const RESPAWN_ARMOR: c_int = 25;
const RESPAWN_HEALTH: c_int = 35;
const RESPAWN_AMMO: c_int = 40;
const RESPAWN_HOLDABLE: c_int = 60;
const RESPAWN_MEGAHEALTH: c_int = 35; //120
const RESPAWN_POWERUP: c_int = 120;

/// `item - bg_itemlist`: the item's index in bg_itemlist
#[inline(always)]
pub(crate) unsafe fn item_index(item: *const gitem_t) -> c_int {
    item.offset_from(bg_itemlist.as_ptr()) as c_int
}

/// `&bg_itemlist[i]`
#[cfg_attr(not(missionpack), allow(dead_code))] // used by MISSIONPACK code only
#[inline(always)]
pub(crate) unsafe fn bg_item(i: c_int) -> *const gitem_t {
    bg_itemlist.as_ptr().offset(i as isize)
}

//======================================================================

pub unsafe fn Pickup_Powerup(ent: *mut gentity_t, other: *mut gentity_t, g: &mut Game) -> c_int {
    let quantity: c_int;
    let mut i: c_int;
    let mut client: *mut gclient_t;
    let oc = (*other).client;
    let tag = (*(*ent).item).giTag as usize;

    if (*oc).ps.powerups[tag] == 0 {
        // round timing to seconds to make multiple powerup timers
        // count in sync
        (*oc).ps.powerups[tag] = g.level.time.wrapping_sub(g.level.time % 1000);
    }

    if (*ent).count != 0 {
        quantity = (*ent).count;
    } else {
        quantity = (*(*ent).item).quantity;
    }

    (*oc).ps.powerups[tag] = (*oc).ps.powerups[tag].wrapping_add(quantity.wrapping_mul(1000));

    // give any nearby players a "denied" anti-reward
    i = 0;
    while i < g.level.maxclients {
        let mut delta: vec3_t = [0.0; 3];
        let len: f32;
        let mut forward: vec3_t = [0.0; 3];
        let tr: trace_t;

        client = g.level.clients.add(i as usize);
        i += 1;
        if client == (*other).client {
            continue;
        }
        if (*client).pers.connected == CON_DISCONNECTED {
            continue;
        }
        if (*client).ps.stats[STAT_HEALTH as usize] <= 0 {
            continue;
        }

        // if same team in team game, no sound
        // cannot use OnSameTeam as it expects to g_entities, not clients
        if g.cv.g_gametype.integer >= GT_TEAM && (*oc).sess.sessionTeam == (*client).sess.sessionTeam {
            continue;
        }

        // if too far away, no sound
        VectorSubtract((*ent).s.pos.trBase.as_ptr(), (*client).ps.origin.as_ptr(), delta.as_mut_ptr());
        len = VectorNormalize(delta.as_mut_ptr());
        if len > 192.0 {
            continue;
        }

        // if not facing, no sound
        AngleVectors((*client).ps.viewangles.as_ptr(), forward.as_mut_ptr(), null_mut(), null_mut());
        if (DotProduct(delta.as_ptr(), forward.as_ptr()) as f64) < 0.4 {
            continue;
        }

        // if not line of sight, no sound
        tr = trap_Trace(&(*client).ps.origin, None, None, &(*ent).s.pos.trBase, ENTITYNUM_NONE, CONTENTS_SOLID);
        if tr.fraction != 1.0 {
            continue;
        }

        // anti-reward
        (*client).ps.persistant[PERS_PLAYEREVENTS as usize] ^= PLAYEREVENT_DENIEDREWARD;
    }
    RESPAWN_POWERUP
}

//======================================================================

/// The handicap from the client's userinfo, 100 when out of (0, 100].
#[cfg(missionpack)]
unsafe fn persistant_handicap(other: *mut gentity_t) -> f32 {
    let clientNum: c_int;
    let mut userinfo: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];
    let mut handicap: f32;

    clientNum = (*(*other).client).ps.clientNum;
    trap_GetUserinfo(clientNum, &mut userinfo);
    handicap = atof(Info_ValueForKey(userinfo.as_ptr(), c!("handicap"))) as f32;
    if handicap <= 0.0f32 || handicap > 100.0f32 {
        handicap = 100.0f32;
    }
    handicap
}

#[cfg(missionpack)]
pub unsafe extern "C-unwind" fn Pickup_PersistantPowerup(ent: *mut gentity_t, other: *mut gentity_t) -> c_int {
    let handicap: f32;
    let max: c_int;
    let oc = (*other).client;

    (*oc).ps.stats[STAT_PERSISTANT_POWERUP as usize] = item_index((*ent).item);
    (*oc).persistantPowerup = EntIdx::of(ent);

    // each case of the C reads the userinfo the same way: persistant_handicap
    match (*(*ent).item).giTag {
        PW_GUARD => {
            handicap = persistant_handicap(other);
            max = c_ftoi(2.0 * handicap);

            (*other).health = max;
            (*oc).ps.stats[STAT_HEALTH as usize] = max;
            (*oc).ps.stats[STAT_MAX_HEALTH as usize] = max;
            (*oc).ps.stats[STAT_ARMOR as usize] = max;
            (*oc).pers.maxHealth = max;
        }

        PW_SCOUT => {
            handicap = persistant_handicap(other);
            (*oc).pers.maxHealth = c_ftoi(handicap);
            (*oc).ps.stats[STAT_ARMOR as usize] = 0;
        }

        PW_DOUBLER => {
            handicap = persistant_handicap(other);
            (*oc).pers.maxHealth = c_ftoi(handicap);
        }
        PW_AMMOREGEN => {
            handicap = persistant_handicap(other);
            (*oc).pers.maxHealth = c_ftoi(handicap);
            (*oc).ammoTimes = [0; 14];
        }
        _ => {
            handicap = persistant_handicap(other);
            (*oc).pers.maxHealth = c_ftoi(handicap);
        }
    }

    -1
}

//======================================================================

pub unsafe extern "C-unwind" fn Pickup_Holdable(ent: *mut gentity_t, other: *mut gentity_t) -> c_int {
    (*(*other).client).ps.stats[STAT_HOLDABLE_ITEM as usize] = item_index((*ent).item);

    if (*(*ent).item).giTag == HI_KAMIKAZE {
        (*(*other).client).ps.eFlags |= EF_KAMIKAZE;
    }

    RESPAWN_HOLDABLE
}

//======================================================================

pub unsafe extern "C-unwind" fn Add_Ammo(ent: *mut gentity_t, weapon: c_int, count: c_int) {
    let c = (*ent).client;
    (*c).ps.ammo[weapon as usize] = (*c).ps.ammo[weapon as usize].wrapping_add(count);
    if (*c).ps.ammo[weapon as usize] > 200 {
        (*c).ps.ammo[weapon as usize] = 200;
    }
}

pub unsafe extern "C-unwind" fn Pickup_Ammo(ent: *mut gentity_t, other: *mut gentity_t) -> c_int {
    let quantity: c_int;

    if (*ent).count != 0 {
        quantity = (*ent).count;
    } else {
        quantity = (*(*ent).item).quantity;
    }

    Add_Ammo(other, (*(*ent).item).giTag, quantity);

    RESPAWN_AMMO
}

//======================================================================

pub unsafe extern "C-unwind" fn Pickup_Weapon(ent: *mut gentity_t, other: *mut gentity_t, g: &mut Game) -> c_int {
    let mut quantity: c_int;
    let oc = (*other).client;
    let tag = (*(*ent).item).giTag;

    if (*ent).count < 0 {
        quantity = 0; // None for you, sir!
    } else {
        if (*ent).count != 0 {
            quantity = (*ent).count;
        } else {
            quantity = (*(*ent).item).quantity;
        }

        // dropped items and teamplay weapons always have full ammo
        if (*ent).flags & FL_DROPPED_ITEM == 0 && g.cv.g_gametype.integer != GT_TEAM {
            // respawning rules
            // drop the quantity if the already have over the minimum
            if (*oc).ps.ammo[tag as usize] < quantity {
                quantity = quantity.wrapping_sub((*oc).ps.ammo[tag as usize]);
            } else {
                quantity = 1; // only add a single shot
            }
        }
    }

    // add the weapon
    (*oc).ps.stats[STAT_WEAPONS as usize] |= 1i32.wrapping_shl(tag as u32);

    Add_Ammo(other, tag, quantity);

    if tag == WP_GRAPPLING_HOOK {
        (*oc).ps.ammo[tag as usize] = -1; // unlimited ammo
    }

    // team deathmatch has slow weapon respawns
    if g.cv.g_gametype.integer == GT_TEAM {
        return g.cv.g_weaponTeamRespawn.integer;
    }

    g.cv.g_weaponRespawn.integer
}

//======================================================================

pub unsafe extern "C-unwind" fn Pickup_Health(ent: *mut gentity_t, other: *mut gentity_t) -> c_int {
    let max: c_int;
    let quantity: c_int;
    let oc = (*other).client;

    // small and mega healths will go over the max
    #[cfg(missionpack)]
    let guard = !oc.is_null() && (*bg_item((*oc).ps.stats[STAT_PERSISTANT_POWERUP as usize])).giTag == PW_GUARD;
    #[cfg(not(missionpack))]
    let guard = false;
    if guard {
        max = (*oc).ps.stats[STAT_MAX_HEALTH as usize];
    } else if (*(*ent).item).quantity != 5 && (*(*ent).item).quantity != 100 {
        max = (*oc).ps.stats[STAT_MAX_HEALTH as usize];
    } else {
        max = (*oc).ps.stats[STAT_MAX_HEALTH as usize].wrapping_mul(2);
    }

    if (*ent).count != 0 {
        quantity = (*ent).count;
    } else {
        quantity = (*(*ent).item).quantity;
    }

    (*other).health = (*other).health.wrapping_add(quantity);

    if (*other).health > max {
        (*other).health = max;
    }
    (*oc).ps.stats[STAT_HEALTH as usize] = (*other).health;

    if (*(*ent).item).quantity == 100 {
        // mega health respawns slow
        return RESPAWN_MEGAHEALTH;
    }

    RESPAWN_HEALTH
}

//======================================================================

pub unsafe extern "C-unwind" fn Pickup_Armor(ent: *mut gentity_t, other: *mut gentity_t) -> c_int {
    let oc = (*other).client;
    #[cfg(missionpack)]
    {
        let upperBound: c_int;

        (*oc).ps.stats[STAT_ARMOR as usize] = (*oc).ps.stats[STAT_ARMOR as usize].wrapping_add((*(*ent).item).quantity);

        if !oc.is_null() && (*bg_item((*oc).ps.stats[STAT_PERSISTANT_POWERUP as usize])).giTag == PW_GUARD {
            upperBound = (*oc).ps.stats[STAT_MAX_HEALTH as usize];
        } else {
            upperBound = (*oc).ps.stats[STAT_MAX_HEALTH as usize].wrapping_mul(2);
        }

        if (*oc).ps.stats[STAT_ARMOR as usize] > upperBound {
            (*oc).ps.stats[STAT_ARMOR as usize] = upperBound;
        }
    }
    #[cfg(not(missionpack))]
    {
        (*oc).ps.stats[STAT_ARMOR as usize] = (*oc).ps.stats[STAT_ARMOR as usize].wrapping_add((*(*ent).item).quantity);
        if (*oc).ps.stats[STAT_ARMOR as usize] > (*oc).ps.stats[STAT_MAX_HEALTH as usize].wrapping_mul(2) {
            (*oc).ps.stats[STAT_ARMOR as usize] = (*oc).ps.stats[STAT_MAX_HEALTH as usize].wrapping_mul(2);
        }
    }

    RESPAWN_ARMOR
}

//======================================================================

/*
===============
RespawnItem
===============
*/
pub unsafe fn RespawnItem(mut ent: *mut gentity_t, g: &mut Game) {
    // randomly select from teamed entities
    if !(*ent).team.is_null() {
        let master: *mut gentity_t;
        let mut count: c_int;
        let choice: c_int;

        if (*ent).teammaster.ptr().is_null() {
            g_error!(c!("RespawnItem: bad teammaster"));
        }
        master = (*ent).teammaster.ptr();

        count = 0;
        ent = master;
        while !ent.is_null() {
            ent = (*ent).teamchain.ptr();
            count += 1;
        }

        choice = rand() % count;

        count = 0;
        ent = master;
        while count < choice {
            ent = (*ent).teamchain.ptr();
            count += 1;
        }
    }

    (*ent).r.contents = CONTENTS_TRIGGER;
    (*ent).s.eFlags &= !EF_NODRAW;
    (*ent).r.svFlags &= !SVF_NOCLIENT;
    trap_LinkEntity(&mut *ent);

    if (*(*ent).item).giType == IT_POWERUP {
        // play powerup spawn sound to all clients
        let te: *mut gentity_t;

        // if the powerup respawn sound should Not be global
        if (*ent).speed != 0.0 {
            te = G_TempEntity((*ent).s.pos.trBase.as_mut_ptr(), EV_GENERAL_SOUND, g);
        } else {
            te = G_TempEntity((*ent).s.pos.trBase.as_mut_ptr(), EV_GLOBAL_SOUND, g);
        }
        (*te).s.eventParm = G_SoundIndex(c!("sound/items/poweruprespawn.wav") as *mut c_char);
        (*te).r.svFlags |= SVF_BROADCAST;
    }

    if (*(*ent).item).giType == IT_HOLDABLE && (*(*ent).item).giTag == HI_KAMIKAZE {
        // play powerup spawn sound to all clients
        let te: *mut gentity_t;

        // if the powerup respawn sound should Not be global
        if (*ent).speed != 0.0 {
            te = G_TempEntity((*ent).s.pos.trBase.as_mut_ptr(), EV_GENERAL_SOUND, g);
        } else {
            te = G_TempEntity((*ent).s.pos.trBase.as_mut_ptr(), EV_GLOBAL_SOUND, g);
        }
        (*te).s.eventParm = G_SoundIndex(c!("sound/items/kamikazerespawn.wav") as *mut c_char);
        (*te).r.svFlags |= SVF_BROADCAST;
    }

    // play the normal respawn sound only to nearby clients
    G_AddEvent(ent, EV_ITEM_RESPAWN, 0, g);

    (*ent).nextthink = 0;
}

/*
===============
Touch_Item
===============
*/
pub unsafe fn Touch_Item(ent: *mut gentity_t, other: *mut gentity_t, _trace: *mut trace_t, g: &mut Game) {
    let mut respawn: c_int;
    let mut predict: qboolean;

    if (*other).client.is_null() {
        return;
    }
    if (*other).health < 1 {
        return; // dead people can't pickup
    }

    // the same pickup rules are used for client side and server side
    if BG_CanItemBeGrabbed(g.cv.g_gametype.integer, &(*ent).s, &(*(*other).client).ps) == 0 {
        return;
    }

    g_logprintf!(g, c!("Item: %i %s\n"), (*other).s.number, (*(*ent).item).classname as *const c_char);

    predict = (*(*other).client).pers.predictItemPickup;

    // call the item-specific pickup function
    match (*(*ent).item).giType {
        IT_WEAPON => {
            respawn = Pickup_Weapon(ent, other, g);
            //		predict = qfalse;
        }
        IT_AMMO => {
            respawn = Pickup_Ammo(ent, other);
            //		predict = qfalse;
        }
        IT_ARMOR => {
            respawn = Pickup_Armor(ent, other);
        }
        IT_HEALTH => {
            respawn = Pickup_Health(ent, other);
        }
        IT_POWERUP => {
            respawn = Pickup_Powerup(ent, other, g);
            predict = qfalse;
        }
        #[cfg(missionpack)]
        IT_PERSISTANT_POWERUP => {
            respawn = Pickup_PersistantPowerup(ent, other);
        }
        IT_TEAM => {
            respawn = Pickup_Team(ent, other, g);
        }
        IT_HOLDABLE => {
            respawn = Pickup_Holdable(ent, other);
        }
        _ => {
            return;
        }
    }

    if respawn == 0 {
        return;
    }

    // play the normal pickup sound
    if predict != 0 {
        G_AddPredictableEvent(other, EV_ITEM_PICKUP, (*ent).s.modelindex);
    } else {
        G_AddEvent(other, EV_ITEM_PICKUP, (*ent).s.modelindex, g);
    }

    // powerup pickups are global broadcasts
    if (*(*ent).item).giType == IT_POWERUP || (*(*ent).item).giType == IT_TEAM {
        // if we want the global sound to play
        if (*ent).speed == 0.0 {
            let te: *mut gentity_t;

            te = G_TempEntity((*ent).s.pos.trBase.as_mut_ptr(), EV_GLOBAL_ITEM_PICKUP, g);
            (*te).s.eventParm = (*ent).s.modelindex;
            (*te).r.svFlags |= SVF_BROADCAST;
        } else {
            let te: *mut gentity_t;

            te = G_TempEntity((*ent).s.pos.trBase.as_mut_ptr(), EV_GLOBAL_ITEM_PICKUP, g);
            (*te).s.eventParm = (*ent).s.modelindex;
            // only send this temp entity to a single client
            (*te).r.svFlags |= SVF_SINGLECLIENT;
            (*te).r.singleClient = (*other).s.number;
        }
    }

    // fire item targets
    G_UseTargets(ent, other, g);

    // wait of -1 will not respawn
    if (*ent).wait == -1.0 {
        (*ent).r.svFlags |= SVF_NOCLIENT;
        (*ent).s.eFlags |= EF_NODRAW;
        (*ent).r.contents = 0;
        (*ent).unlinkAfterEvent = qtrue;
        return;
    }

    // non zero wait overrides respawn time
    if (*ent).wait != 0.0 {
        respawn = c_ftoi((*ent).wait);
    }

    // random can be used to vary the respawn time
    if (*ent).random != 0.0 {
        respawn = c_dtoi(respawn as f64 + crandom() * (*ent).random as f64);
        if respawn < 1 {
            respawn = 1;
        }
    }

    // dropped items will not respawn
    if (*ent).flags & FL_DROPPED_ITEM != 0 {
        (*ent).freeAfterEvent = qtrue;
    }

    // picked up items still stay around, they just don't
    // draw anything.  This allows respawnable items
    // to be placed on movers.
    (*ent).r.svFlags |= SVF_NOCLIENT;
    (*ent).s.eFlags |= EF_NODRAW;
    (*ent).r.contents = 0;

    // ZOID
    // A negative respawn times means to never respawn this item (but don't
    // delete it).  This is used by items that are respawned by third party
    // events such as ctf flags
    if respawn <= 0 {
        (*ent).nextthink = 0;
        (*ent).think = None;
    } else {
        (*ent).nextthink = g.level.time.wrapping_add(respawn.wrapping_mul(1000));
        (*ent).think = Some(RespawnItem);
    }
    trap_LinkEntity(&mut *ent);
}

//======================================================================

/*
================
LaunchItem

Spawns an item and tosses it forward
================
*/
pub unsafe fn LaunchItem(
    item: *const gitem_t,
    origin: *mut vec_t,
    velocity: *mut vec_t,
    g: &mut Game,
) -> *mut gentity_t {
    let dropped: *mut gentity_t;

    dropped = G_Spawn(g);

    (*dropped).s.eType = ET_ITEM;
    (*dropped).s.modelindex = item_index(item); // store item number in modelindex
    (*dropped).s.modelindex2 = 1; // This is non-zero is it's a dropped item

    (*dropped).classname = (*item).classname;
    (*dropped).item = item;
    let r = ITEM_RADIUS as f32;
    VectorSet((*dropped).r.mins.as_mut_ptr(), -r, -r, -r);
    VectorSet((*dropped).r.maxs.as_mut_ptr(), r, r, r);
    (*dropped).r.contents = CONTENTS_TRIGGER;

    (*dropped).touch = Some(Touch_Item);

    G_SetOrigin(dropped, origin);
    (*dropped).s.pos.trType = TR_GRAVITY;
    (*dropped).s.pos.trTime = g.level.time;
    VectorCopy(velocity, (*dropped).s.pos.trDelta.as_mut_ptr());

    (*dropped).s.eFlags |= EF_BOUNCE_HALF;
    #[cfg(missionpack)]
    let flag = (g.cv.g_gametype.integer == GT_CTF || g.cv.g_gametype.integer == GT_1FCTF) && (*item).giType == IT_TEAM;
    #[cfg(not(missionpack))]
    let flag = g.cv.g_gametype.integer == GT_CTF && (*item).giType == IT_TEAM;
    if flag {
        // Special case for CTF flags
        (*dropped).think = Some(Team_DroppedFlagThink);
        (*dropped).nextthink = g.level.time.wrapping_add(30000);
        Team_CheckDroppedItem(dropped, g);
    } else {
        // auto-remove after 30 seconds
        (*dropped).think = Some(G_FreeEntity);
        (*dropped).nextthink = g.level.time.wrapping_add(30000);
    }

    (*dropped).flags = FL_DROPPED_ITEM;

    trap_LinkEntity(&mut *dropped);

    dropped
}

/*
================
Drop_Item

Spawns an item and tosses it forward
================
*/
pub unsafe fn Drop_Item(ent: *mut gentity_t, item: *const gitem_t, angle: f32, g: &mut Game) -> *mut gentity_t {
    let mut velocity: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];

    VectorCopy((*ent).s.apos.trBase.as_ptr(), angles.as_mut_ptr());
    angles[YAW] += angle;
    angles[PITCH] = 0.0; // always forward

    AngleVectors(angles.as_ptr(), velocity.as_mut_ptr(), null_mut(), null_mut());
    VectorScale(velocity.as_ptr(), 150.0, velocity.as_mut_ptr());
    velocity[2] = (velocity[2] as f64 + (200.0 + crandom() * 50.0)) as f32;

    LaunchItem(item, (*ent).s.pos.trBase.as_mut_ptr(), velocity.as_mut_ptr(), g)
}

/*
================
Use_Item

Respawn the item
================
*/
pub unsafe fn Use_Item(ent: *mut gentity_t, _other: *mut gentity_t, _activator: *mut gentity_t, g: &mut Game) {
    RespawnItem(ent, g);
}

//======================================================================

/*
================
FinishSpawningItem

Traces down to find where an item should rest, instead of letting them
free fall from their spawn points
================
*/
pub unsafe fn FinishSpawningItem(ent: *mut gentity_t, g: &mut Game) {
    let mut tr: trace_t;
    let mut dest: vec3_t = [0.0; 3];

    let r = ITEM_RADIUS as f32;
    VectorSet((*ent).r.mins.as_mut_ptr(), -r, -r, -r);
    VectorSet((*ent).r.maxs.as_mut_ptr(), r, r, r);

    (*ent).s.eType = ET_ITEM;
    (*ent).s.modelindex = item_index((*ent).item); // store item number in modelindex
    (*ent).s.modelindex2 = 0; // zero indicates this isn't a dropped item

    (*ent).r.contents = CONTENTS_TRIGGER;
    (*ent).touch = Some(Touch_Item);
    // useing an item causes it to respawn
    (*ent).use_ = Some(Use_Item);

    if (*ent).spawnflags & 1 != 0 {
        // suspended
        G_SetOrigin(ent, (*ent).s.origin.as_mut_ptr());
    } else {
        // drop to floor
        VectorSet(dest.as_mut_ptr(), (*ent).s.origin[0], (*ent).s.origin[1], (*ent).s.origin[2] - 4096.0);
        tr = trap_Trace(
            &(*ent).s.origin,
            Some(&(*ent).r.mins),
            Some(&(*ent).r.maxs),
            &dest,
            (*ent).s.number,
            MASK_SOLID,
        );
        if tr.startsolid != 0 {
            g_printf!(
                c!("FinishSpawningItem: %s startsolid at %s\n"),
                (*ent).classname as *const c_char,
                vtos((*ent).s.origin.as_ptr(), g) as *const c_char,
            );
            G_FreeEntity(ent, g);
            return;
        }

        // allow to ride movers
        (*ent).s.groundEntityNum = tr.entityNum;

        G_SetOrigin(ent, tr.endpos.as_mut_ptr());
    }

    // team slaves and targeted items aren't present at start
    if ((*ent).flags & FL_TEAMSLAVE) != 0 || !(*ent).targetname.is_null() {
        (*ent).s.eFlags |= EF_NODRAW;
        (*ent).r.contents = 0;
        return;
    }

    // powerups don't spawn in for a while
    if (*(*ent).item).giType == IT_POWERUP {
        let respawn: f32;

        respawn = (45.0 + crandom() * 15.0) as f32;
        (*ent).s.eFlags |= EF_NODRAW;
        (*ent).r.contents = 0;
        (*ent).nextthink = c_ftoi(g.level.time as f32 + respawn * 1000.0);
        (*ent).think = Some(RespawnItem);
        return;
    }

    trap_LinkEntity(&mut *ent);
}

/*
==================
G_CheckTeamItems
==================
*/
pub unsafe fn G_CheckTeamItems(g: &mut Game) {
    // Set up team stuff
    Team_InitGame(g);

    if g.cv.g_gametype.integer == GT_CTF {
        let mut item: *const gitem_t;

        // check for the two flags
        item = BG_FindItem(c!("Red Flag"));
        if item.is_null() || g.itemRegistered[item_index(item) as usize] == 0 {
            g_printf!(c!("^3WARNING: No team_CTF_redflag in map"));
        }
        item = BG_FindItem(c!("Blue Flag"));
        if item.is_null() || g.itemRegistered[item_index(item) as usize] == 0 {
            g_printf!(c!("^3WARNING: No team_CTF_blueflag in map"));
        }
    }
    #[cfg(missionpack)]
    {
        if g.cv.g_gametype.integer == GT_1FCTF {
            let mut item: *const gitem_t;

            // check for all three flags
            item = BG_FindItem(c!("Red Flag"));
            if item.is_null() || g.itemRegistered[item_index(item) as usize] == 0 {
                g_printf!(c!("^3WARNING: No team_CTF_redflag in map"));
            }
            item = BG_FindItem(c!("Blue Flag"));
            if item.is_null() || g.itemRegistered[item_index(item) as usize] == 0 {
                g_printf!(c!("^3WARNING: No team_CTF_blueflag in map"));
            }
            item = BG_FindItem(c!("Neutral Flag"));
            if item.is_null() || g.itemRegistered[item_index(item) as usize] == 0 {
                g_printf!(c!("^3WARNING: No team_CTF_neutralflag in map"));
            }
        }

        let fofs = core::mem::offset_of!(gentity_t, classname) as c_int;
        if g.cv.g_gametype.integer == GT_OBELISK {
            let mut ent: *mut gentity_t;

            // check for the two obelisks
            ent = null_mut();
            ent = G_Find(ent, fofs, c!("team_redobelisk"), g);
            if ent.is_null() {
                g_printf!(c!("^3WARNING: No team_redobelisk in map"));
            }

            ent = null_mut();
            ent = G_Find(ent, fofs, c!("team_blueobelisk"), g);
            if ent.is_null() {
                g_printf!(c!("^3WARNING: No team_blueobelisk in map"));
            }
        }

        if g.cv.g_gametype.integer == GT_HARVESTER {
            let mut ent: *mut gentity_t;

            // check for all three obelisks
            ent = null_mut();
            ent = G_Find(ent, fofs, c!("team_redobelisk"), g);
            if ent.is_null() {
                g_printf!(c!("^3WARNING: No team_redobelisk in map"));
            }

            ent = null_mut();
            ent = G_Find(ent, fofs, c!("team_blueobelisk"), g);
            if ent.is_null() {
                g_printf!(c!("^3WARNING: No team_blueobelisk in map"));
            }

            ent = null_mut();
            ent = G_Find(ent, fofs, c!("team_neutralobelisk"), g);
            if ent.is_null() {
                g_printf!(c!("^3WARNING: No team_neutralobelisk in map"));
            }
        }
    }
}

/*
==============
ClearRegisteredItems
==============
*/
pub unsafe fn ClearRegisteredItems(g: &mut Game) {
    g.itemRegistered = [0; MAX_ITEMS as usize];

    // players always start with the base weapon
    RegisterItem(BG_FindItemForWeapon(WP_MACHINEGUN), g);
    RegisterItem(BG_FindItemForWeapon(WP_GAUNTLET), g);
    #[cfg(missionpack)]
    {
        if g.cv.g_gametype.integer == GT_HARVESTER {
            RegisterItem(BG_FindItem(c!("Red Cube")), g);
            RegisterItem(BG_FindItem(c!("Blue Cube")), g);
        }
    }
}

/*
===============
RegisterItem

The item will be added to the precache list
===============
*/
pub unsafe fn RegisterItem(item: *const gitem_t, g: &mut Game) {
    if item.is_null() {
        g_error!(c!("RegisterItem: NULL"));
    }
    g.itemRegistered[item_index(item) as usize] = qtrue;
}

/*
===============
SaveRegisteredItems

Write the needed items to a config string
so the client will know which ones to precache
===============
*/
pub unsafe fn SaveRegisteredItems(g: &mut Game) {
    let mut string: [c_char; MAX_ITEMS as usize + 1] = [0; MAX_ITEMS as usize + 1];
    let mut i: c_int;
    let mut count: c_int;

    count = 0;
    i = 0;
    while i < bg_numItems {
        if g.itemRegistered[i as usize] != 0 {
            count += 1;
            string[i as usize] = b'1' as c_char;
        } else {
            string[i as usize] = b'0' as c_char;
        }
        i += 1;
    }
    string[bg_numItems as usize] = 0;

    g_printf!(c!("%i items registered\n"), count);
    trap_SetConfigstring(CS_ITEMS, cs(string.as_ptr()));
}

/*
============
G_ItemDisabled
============
*/
pub unsafe extern "C-unwind" fn G_ItemDisabled(item: *const gitem_t) -> c_int {
    let mut name: [c_char; 128] = [0; 128];

    com_sprintf!(name.as_mut_ptr(), 128, c!("disable_%s"), (*item).classname as *const c_char);
    trap_Cvar_VariableIntegerValue(cs(name.as_ptr()))
}

/*
============
G_SpawnItem

Sets the clipping size and plants the object on the floor.

Items can't be immediately dropped to floor, because they might
be on an entity that hasn't spawned yet.
============
*/
pub unsafe fn G_SpawnItem(ent: *mut gentity_t, item: *const gitem_t, g: &mut Game) {
    G_SpawnFloat(c!("random"), c!("0"), &mut (*ent).random, g);
    G_SpawnFloat(c!("wait"), c!("0"), &mut (*ent).wait, g);

    RegisterItem(item, g);
    if G_ItemDisabled(item) != 0 {
        return;
    }

    (*ent).item = item;
    // some movers spawn on the second frame, so delay item
    // spawns until the third frame so they can ride trains
    (*ent).nextthink = g.level.time.wrapping_add(FRAMETIME * 2);
    (*ent).think = Some(FinishSpawningItem);

    (*ent).physicsBounce = 0.50; // items are bouncy

    if (*item).giType == IT_POWERUP {
        G_SoundIndex(c!("sound/items/poweruprespawn.wav") as *mut c_char);
        G_SpawnFloat(c!("noglobalsound"), c!("0"), &mut (*ent).speed, g);
    }

    #[cfg(missionpack)]
    {
        if (*item).giType == IT_PERSISTANT_POWERUP {
            (*ent).s.generic1 = (*ent).spawnflags;
        }
    }
}

/*
================
G_BounceItem

================
*/
pub unsafe fn G_BounceItem(ent: *mut gentity_t, trace: *mut trace_t, g: &mut Game) {
    let mut velocity: vec3_t = [0.0; 3];
    let dot: f32;
    let hitTime: c_int;

    // reflect the velocity on the trace plane
    hitTime = c_ftoi(
        g.level.previousTime as f32 + g.level.time.wrapping_sub(g.level.previousTime) as f32 * (*trace).fraction,
    );
    BG_EvaluateTrajectoryDelta(&(*ent).s.pos, hitTime, velocity.as_mut_ptr());
    dot = DotProduct(velocity.as_ptr(), (*trace).plane.normal.as_ptr());
    VectorMA(velocity.as_ptr(), -2.0 * dot, (*trace).plane.normal.as_ptr(), (*ent).s.pos.trDelta.as_mut_ptr());

    // cut the velocity to keep from bouncing forever
    VectorScale((*ent).s.pos.trDelta.as_ptr(), (*ent).physicsBounce, (*ent).s.pos.trDelta.as_mut_ptr());

    // check for stop
    if (*trace).plane.normal[2] > 0.0 && (*ent).s.pos.trDelta[2] < 40.0 {
        (*trace).endpos[2] = ((*trace).endpos[2] as f64 + 1.0) as f32; // make sure it is off ground
        SnapVector((*trace).endpos.as_mut_ptr());
        G_SetOrigin(ent, (*trace).endpos.as_mut_ptr());
        (*ent).s.groundEntityNum = (*trace).entityNum;
        return;
    }

    VectorAdd((*ent).r.currentOrigin.as_ptr(), (*trace).plane.normal.as_ptr(), (*ent).r.currentOrigin.as_mut_ptr());
    VectorCopy((*ent).r.currentOrigin.as_ptr(), (*ent).s.pos.trBase.as_mut_ptr());
    (*ent).s.pos.trTime = g.level.time;
}

/*
================
G_RunItem

================
*/
pub unsafe fn G_RunItem(ent: *mut gentity_t, g: &mut Game) {
    let mut origin: vec3_t = [0.0; 3];
    let mut tr: trace_t;
    let contents: c_int;
    let mask: c_int;

    // if groundentity has been set to -1, it may have been pushed off an edge
    if (*ent).s.groundEntityNum == -1 {
        if (*ent).s.pos.trType != TR_GRAVITY {
            (*ent).s.pos.trType = TR_GRAVITY;
            (*ent).s.pos.trTime = g.level.time;
        }
    }

    if (*ent).s.pos.trType == TR_STATIONARY {
        // check think function
        G_RunThink(ent, g);
        return;
    }

    // get current position
    BG_EvaluateTrajectory(&(*ent).s.pos, g.level.time, origin.as_mut_ptr());

    // trace a line from the previous position to the current position
    if (*ent).clipmask != 0 {
        mask = (*ent).clipmask;
    } else {
        mask = MASK_PLAYERSOLID & !CONTENTS_BODY; //MASK_SOLID;
    }
    tr = trap_Trace(
        &(*ent).r.currentOrigin,
        Some(&(*ent).r.mins),
        Some(&(*ent).r.maxs),
        &origin,
        (*ent).r.ownerNum,
        mask,
    );

    VectorCopy(tr.endpos.as_ptr(), (*ent).r.currentOrigin.as_mut_ptr());

    if tr.startsolid != 0 {
        tr.fraction = 0.0;
    }

    trap_LinkEntity(&mut *ent); // FIXME: avoid this for stationary?

    // check think function
    G_RunThink(ent, g);

    if tr.fraction == 1.0 {
        return;
    }

    // if it is in a nodrop volume, remove it
    contents = trap_PointContents(&(*ent).r.currentOrigin, -1);
    if contents & CONTENTS_NODROP as c_int != 0 {
        if !(*ent).item.is_null() && (*(*ent).item).giType == IT_TEAM {
            Team_FreeEntity(ent, g);
        } else {
            G_FreeEntity(ent, g);
        }
        return;
    }

    G_BounceItem(ent, &mut tr, g);
}
