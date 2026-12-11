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
use q3core::cstr_raw::cstr;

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

/// `&bg_itemlist[i]`
#[cfg_attr(not(missionpack), allow(dead_code))] // used by MISSIONPACK code only
#[inline(always)]
pub(crate) fn bg_item(i: c_int) -> &'static gitem_t {
    &bg_itemlist[i as usize]
}

/// The item of the entity `ent` (its `item` link)
#[inline(always)]
fn item_of(g: &Game, ent: EntNum) -> &'static gitem_t {
    &bg_itemlist[g.ents[ent].item.n()]
}

//======================================================================

pub fn Pickup_Powerup(ent: EntNum, other: EntNum, g: &mut Game) -> c_int {
    let quantity: c_int;
    let mut i: c_int;
    let oc = g.ents[other].client.n();
    let tag = item_of(g, ent).giTag as usize;

    if g.clients[oc].ps.powerups[tag] == 0 {
        // round timing to seconds to make multiple powerup timers
        // count in sync
        g.clients[oc].ps.powerups[tag] = g.level.time.wrapping_sub(g.level.time % 1000);
    }

    if g.ents[ent].count != 0 {
        quantity = g.ents[ent].count;
    } else {
        quantity = item_of(g, ent).quantity;
    }

    g.clients[oc].ps.powerups[tag] = g.clients[oc].ps.powerups[tag].wrapping_add(quantity.wrapping_mul(1000));

    // give any nearby players a "denied" anti-reward
    i = 0;
    while i < g.level.maxclients {
        let mut delta: vec3_t = [0.0; 3];
        let len: f32;
        let mut forward: vec3_t = [0.0; 3];
        let tr: trace_t;

        let client = i as usize;
        i += 1;
        if client == oc {
            continue;
        }
        if g.clients[client].pers.connected == CON_DISCONNECTED {
            continue;
        }
        if g.clients[client].ps.stats[STAT_HEALTH as usize] <= 0 {
            continue;
        }

        // if same team in team game, no sound
        // cannot use OnSameTeam as it expects to g_entities, not clients
        if g.cv.g_gametype.integer >= GT_TEAM && g.clients[oc].sess.sessionTeam == g.clients[client].sess.sessionTeam {
            continue;
        }

        // if too far away, no sound
        VectorSubtract(&g.ents[ent].s.pos.trBase, &g.clients[client].ps.origin, &mut delta);
        len = VectorNormalize(&mut delta);
        if len > 192.0 {
            continue;
        }

        // if not facing, no sound
        AngleVectors(&g.clients[client].ps.viewangles, Some(&mut forward), None, None);
        if DotProduct(&delta, &forward) < 0.4 {
            continue;
        }

        // if not line of sight, no sound
        tr = trap_Trace(
            &g.clients[client].ps.origin,
            None,
            None,
            &g.ents[ent].s.pos.trBase,
            ENTITYNUM_NONE,
            CONTENTS_SOLID,
        );
        if tr.fraction != 1.0 {
            continue;
        }

        // anti-reward
        g.clients[client].ps.persistant[PERS_PLAYEREVENTS as usize] ^= PLAYEREVENT_DENIEDREWARD;
    }
    RESPAWN_POWERUP
}

//======================================================================

/// The handicap from the client's userinfo, 100 when out of (0, 100].
#[cfg(missionpack)]
fn persistant_handicap(other: EntNum, g: &Game) -> f32 {
    let clientNum: c_int;
    let mut userinfo: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];
    let mut handicap: f32;

    clientNum = g.clients[g.ents[other].client.n()].ps.clientNum;
    trap_GetUserinfo(clientNum, &mut userinfo);
    handicap = atof(&Info_ValueForKey(cstr(&userinfo), c"handicap"));
    if handicap <= 0.0f32 || handicap > 100.0f32 {
        handicap = 100.0f32;
    }
    handicap
}

#[cfg(missionpack)]
pub fn Pickup_PersistantPowerup(ent: EntNum, other: EntNum, g: &mut Game) -> c_int {
    let handicap: f32;
    let max: c_int;
    let oc = g.ents[other].client.n();

    g.clients[oc].ps.stats[STAT_PERSISTANT_POWERUP as usize] = g.ents[ent].item.n() as c_int;
    g.clients[oc].persistantPowerup = EntIdx::some(ent);

    // each case of the C reads the userinfo the same way: persistant_handicap
    match item_of(g, ent).giTag {
        PW_GUARD => {
            handicap = persistant_handicap(other, g);
            max = c_ftoi(2.0 * handicap);

            g.ents[other].health = max;
            g.clients[oc].ps.stats[STAT_HEALTH as usize] = max;
            g.clients[oc].ps.stats[STAT_MAX_HEALTH as usize] = max;
            g.clients[oc].ps.stats[STAT_ARMOR as usize] = max;
            g.clients[oc].pers.maxHealth = max;
        }

        PW_SCOUT => {
            handicap = persistant_handicap(other, g);
            g.clients[oc].pers.maxHealth = c_ftoi(handicap);
            g.clients[oc].ps.stats[STAT_ARMOR as usize] = 0;
        }

        PW_DOUBLER => {
            handicap = persistant_handicap(other, g);
            g.clients[oc].pers.maxHealth = c_ftoi(handicap);
        }
        PW_AMMOREGEN => {
            handicap = persistant_handicap(other, g);
            g.clients[oc].pers.maxHealth = c_ftoi(handicap);
            g.clients[oc].ammoTimes = [0; 14];
        }
        _ => {
            handicap = persistant_handicap(other, g);
            g.clients[oc].pers.maxHealth = c_ftoi(handicap);
        }
    }

    -1
}

//======================================================================

pub fn Pickup_Holdable(ent: EntNum, other: EntNum, g: &mut Game) -> c_int {
    g.clients[g.ents[other].client.n()].ps.stats[STAT_HOLDABLE_ITEM as usize] = g.ents[ent].item.n() as c_int;

    if item_of(g, ent).giTag == HI_KAMIKAZE {
        g.clients[g.ents[other].client.n()].ps.eFlags |= EF_KAMIKAZE;
    }

    RESPAWN_HOLDABLE
}

//======================================================================

pub fn Add_Ammo(ent: EntNum, weapon: c_int, count: c_int, g: &mut Game) {
    let c = g.ents[ent].client.n();
    g.clients[c].ps.ammo[weapon as usize] = g.clients[c].ps.ammo[weapon as usize].wrapping_add(count);
    if g.clients[c].ps.ammo[weapon as usize] > 200 {
        g.clients[c].ps.ammo[weapon as usize] = 200;
    }
}

pub fn Pickup_Ammo(ent: EntNum, other: EntNum, g: &mut Game) -> c_int {
    let quantity: c_int;

    if g.ents[ent].count != 0 {
        quantity = g.ents[ent].count;
    } else {
        quantity = item_of(g, ent).quantity;
    }

    Add_Ammo(other, item_of(g, ent).giTag, quantity, g);

    RESPAWN_AMMO
}

//======================================================================

pub fn Pickup_Weapon(ent: EntNum, other: EntNum, g: &mut Game) -> c_int {
    let mut quantity: c_int;
    let oc = g.ents[other].client.n();
    let tag = item_of(g, ent).giTag;

    if g.ents[ent].count < 0 {
        quantity = 0; // None for you, sir!
    } else {
        if g.ents[ent].count != 0 {
            quantity = g.ents[ent].count;
        } else {
            quantity = item_of(g, ent).quantity;
        }

        // dropped items and teamplay weapons always have full ammo
        if g.ents[ent].flags & FL_DROPPED_ITEM == 0 && g.cv.g_gametype.integer != GT_TEAM {
            // respawning rules
            // drop the quantity if the already have over the minimum
            if g.clients[oc].ps.ammo[tag as usize] < quantity {
                quantity = quantity.wrapping_sub(g.clients[oc].ps.ammo[tag as usize]);
            } else {
                quantity = 1; // only add a single shot
            }
        }
    }

    // add the weapon
    g.clients[oc].ps.stats[STAT_WEAPONS as usize] |= 1i32.wrapping_shl(tag as u32);

    Add_Ammo(other, tag, quantity, g);

    if tag == WP_GRAPPLING_HOOK {
        g.clients[oc].ps.ammo[tag as usize] = -1; // unlimited ammo
    }

    // team deathmatch has slow weapon respawns
    if g.cv.g_gametype.integer == GT_TEAM {
        return g.cv.g_weaponTeamRespawn.integer;
    }

    g.cv.g_weaponRespawn.integer
}

//======================================================================

pub fn Pickup_Health(ent: EntNum, other: EntNum, g: &mut Game) -> c_int {
    let max: c_int;
    let quantity: c_int;
    let oc = g.ents[other].client.n();

    // small and mega healths will go over the max
    #[cfg(missionpack)]
    let guard = bg_item(g.clients[oc].ps.stats[STAT_PERSISTANT_POWERUP as usize]).giTag == PW_GUARD;
    #[cfg(not(missionpack))]
    let guard = false;
    if guard {
        max = g.clients[oc].ps.stats[STAT_MAX_HEALTH as usize];
    } else if item_of(g, ent).quantity != 5 && item_of(g, ent).quantity != 100 {
        max = g.clients[oc].ps.stats[STAT_MAX_HEALTH as usize];
    } else {
        max = g.clients[oc].ps.stats[STAT_MAX_HEALTH as usize].wrapping_mul(2);
    }

    if g.ents[ent].count != 0 {
        quantity = g.ents[ent].count;
    } else {
        quantity = item_of(g, ent).quantity;
    }

    g.ents[other].health = g.ents[other].health.wrapping_add(quantity);

    if g.ents[other].health > max {
        g.ents[other].health = max;
    }
    g.clients[oc].ps.stats[STAT_HEALTH as usize] = g.ents[other].health;

    if item_of(g, ent).quantity == 100 {
        // mega health respawns slow
        return RESPAWN_MEGAHEALTH;
    }

    RESPAWN_HEALTH
}

//======================================================================

pub fn Pickup_Armor(ent: EntNum, other: EntNum, g: &mut Game) -> c_int {
    let oc = g.ents[other].client.n();
    #[cfg(missionpack)]
    {
        let upperBound: c_int;

        g.clients[oc].ps.stats[STAT_ARMOR as usize] =
            g.clients[oc].ps.stats[STAT_ARMOR as usize].wrapping_add(item_of(g, ent).quantity);

        if bg_item(g.clients[oc].ps.stats[STAT_PERSISTANT_POWERUP as usize]).giTag == PW_GUARD {
            upperBound = g.clients[oc].ps.stats[STAT_MAX_HEALTH as usize];
        } else {
            upperBound = g.clients[oc].ps.stats[STAT_MAX_HEALTH as usize].wrapping_mul(2);
        }

        if g.clients[oc].ps.stats[STAT_ARMOR as usize] > upperBound {
            g.clients[oc].ps.stats[STAT_ARMOR as usize] = upperBound;
        }
    }
    #[cfg(not(missionpack))]
    {
        g.clients[oc].ps.stats[STAT_ARMOR as usize] =
            g.clients[oc].ps.stats[STAT_ARMOR as usize].wrapping_add(item_of(g, ent).quantity);
        if g.clients[oc].ps.stats[STAT_ARMOR as usize]
            > g.clients[oc].ps.stats[STAT_MAX_HEALTH as usize].wrapping_mul(2)
        {
            g.clients[oc].ps.stats[STAT_ARMOR as usize] =
                g.clients[oc].ps.stats[STAT_MAX_HEALTH as usize].wrapping_mul(2);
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
pub fn RespawnItem(mut ent: EntNum, g: &mut Game) {
    // randomly select from teamed entities
    if g.ents[ent].team.is_some() {
        let master: EntNum;
        let mut count: c_int;
        let choice: c_int;

        if g.ents[ent].teammaster.is_none() {
            g_error!(c"RespawnItem: bad teammaster");
        }
        master = g.ents[ent].teammaster.n();

        count = 0;
        let mut walk = Some(master);
        while let Some(e) = walk {
            walk = g.ents[e].teamchain.get();
            count += 1;
        }

        choice = rand() % count;

        count = 0;
        ent = master;
        while count < choice {
            ent = g.ents[ent].teamchain.n();
            count += 1;
        }
    }

    g.ents[ent].r.contents = CONTENTS_TRIGGER;
    g.ents[ent].s.eFlags &= !EF_NODRAW;
    g.ents[ent].r.svFlags &= !SVF_NOCLIENT;
    trap_LinkEntity(&mut g.ents[ent]);

    if item_of(g, ent).giType == IT_POWERUP {
        // play powerup spawn sound to all clients
        let te: EntNum;

        // if the powerup respawn sound should Not be global
        if g.ents[ent].speed != 0.0 {
            te = G_TempEntity(&{ g.ents[ent].s.pos.trBase }, EV_GENERAL_SOUND, g);
        } else {
            te = G_TempEntity(&{ g.ents[ent].s.pos.trBase }, EV_GLOBAL_SOUND, g);
        }
        g.ents[te].s.eventParm = G_SoundIndex(c"sound/items/poweruprespawn.wav");
        g.ents[te].r.svFlags |= SVF_BROADCAST;
    }

    if item_of(g, ent).giType == IT_HOLDABLE && item_of(g, ent).giTag == HI_KAMIKAZE {
        // play powerup spawn sound to all clients
        let te: EntNum;

        // if the powerup respawn sound should Not be global
        if g.ents[ent].speed != 0.0 {
            te = G_TempEntity(&{ g.ents[ent].s.pos.trBase }, EV_GENERAL_SOUND, g);
        } else {
            te = G_TempEntity(&{ g.ents[ent].s.pos.trBase }, EV_GLOBAL_SOUND, g);
        }
        g.ents[te].s.eventParm = G_SoundIndex(c"sound/items/kamikazerespawn.wav");
        g.ents[te].r.svFlags |= SVF_BROADCAST;
    }

    // play the normal respawn sound only to nearby clients
    G_AddEvent(ent, EV_ITEM_RESPAWN, 0, g);

    g.ents[ent].nextthink = 0;
}

/*
===============
Touch_Item
===============
*/
pub fn Touch_Item(ent: EntNum, other: EntNum, _trace: Option<&trace_t>, g: &mut Game) {
    let mut respawn: c_int;
    let mut predict: qboolean;

    if g.ents[other].client.is_none() {
        return;
    }
    if g.ents[other].health < 1 {
        return; // dead people can't pickup
    }

    // the same pickup rules are used for client side and server side
    if !BG_CanItemBeGrabbed(g.cv.g_gametype.integer, &g.ents[ent].s, &g.clients[g.ents[other].client.n()].ps) {
        return;
    }

    g_logprintf!(g, c"Item: %i %s\n", g.ents[other].s.number, item_of(g, ent).classname.unwrap_or(c"(null)"));

    predict = g.clients[g.ents[other].client.n()].pers.predictItemPickup;

    // call the item-specific pickup function
    match item_of(g, ent).giType {
        IT_WEAPON => {
            respawn = Pickup_Weapon(ent, other, g);
            //		predict = qfalse;
        }
        IT_AMMO => {
            respawn = Pickup_Ammo(ent, other, g);
            //		predict = qfalse;
        }
        IT_ARMOR => {
            respawn = Pickup_Armor(ent, other, g);
        }
        IT_HEALTH => {
            respawn = Pickup_Health(ent, other, g);
        }
        IT_POWERUP => {
            respawn = Pickup_Powerup(ent, other, g);
            predict = qfalse;
        }
        #[cfg(missionpack)]
        IT_PERSISTANT_POWERUP => {
            respawn = Pickup_PersistantPowerup(ent, other, g);
        }
        IT_TEAM => {
            respawn = Pickup_Team(ent, other, g);
        }
        IT_HOLDABLE => {
            respawn = Pickup_Holdable(ent, other, g);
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
        G_AddPredictableEvent(other, EV_ITEM_PICKUP, g.ents[ent].s.modelindex, g);
    } else {
        G_AddEvent(other, EV_ITEM_PICKUP, g.ents[ent].s.modelindex, g);
    }

    // powerup pickups are global broadcasts
    if item_of(g, ent).giType == IT_POWERUP || item_of(g, ent).giType == IT_TEAM {
        // if we want the global sound to play
        if g.ents[ent].speed == 0.0 {
            let te: EntNum;

            te = G_TempEntity(&{ g.ents[ent].s.pos.trBase }, EV_GLOBAL_ITEM_PICKUP, g);
            g.ents[te].s.eventParm = g.ents[ent].s.modelindex;
            g.ents[te].r.svFlags |= SVF_BROADCAST;
        } else {
            let te: EntNum;

            te = G_TempEntity(&{ g.ents[ent].s.pos.trBase }, EV_GLOBAL_ITEM_PICKUP, g);
            g.ents[te].s.eventParm = g.ents[ent].s.modelindex;
            // only send this temp entity to a single client
            g.ents[te].r.svFlags |= SVF_SINGLECLIENT;
            g.ents[te].r.singleClient = g.ents[other].s.number;
        }
    }

    // fire item targets
    G_UseTargets(ent, Some(other), g);

    // wait of -1 will not respawn
    if g.ents[ent].wait == -1.0 {
        g.ents[ent].r.svFlags |= SVF_NOCLIENT;
        g.ents[ent].s.eFlags |= EF_NODRAW;
        g.ents[ent].r.contents = 0;
        g.ents[ent].unlinkAfterEvent = qtrue;
        return;
    }

    // non zero wait overrides respawn time
    if g.ents[ent].wait != 0.0 {
        respawn = c_ftoi(g.ents[ent].wait);
    }

    // random can be used to vary the respawn time
    if g.ents[ent].random != 0.0 {
        respawn = c_ftoi(respawn as f32 + crandom() * g.ents[ent].random);
        if respawn < 1 {
            respawn = 1;
        }
    }

    // dropped items will not respawn
    if g.ents[ent].flags & FL_DROPPED_ITEM != 0 {
        g.ents[ent].freeAfterEvent = qtrue;
    }

    // picked up items still stay around, they just don't
    // draw anything.  This allows respawnable items
    // to be placed on movers.
    g.ents[ent].r.svFlags |= SVF_NOCLIENT;
    g.ents[ent].s.eFlags |= EF_NODRAW;
    g.ents[ent].r.contents = 0;

    // ZOID
    // A negative respawn times means to never respawn this item (but don't
    // delete it).  This is used by items that are respawned by third party
    // events such as ctf flags
    if respawn <= 0 {
        g.ents[ent].nextthink = 0;
        g.ents[ent].think = None;
    } else {
        g.ents[ent].nextthink = g.level.time.wrapping_add(respawn.wrapping_mul(1000));
        g.ents[ent].think = Some(RespawnItem);
    }
    trap_LinkEntity(&mut g.ents[ent]);
}

//======================================================================

/*
================
LaunchItem

Spawns an item and tosses it forward
================
*/
pub fn LaunchItem(item: usize, origin: &vec3_t, velocity: &vec3_t, g: &mut Game) -> EntNum {
    let dropped: EntNum;

    dropped = G_Spawn(g);

    g.ents[dropped].s.eType = ET_ITEM;
    g.ents[dropped].s.modelindex = item as c_int; // store item number in modelindex
    g.ents[dropped].s.modelindex2 = 1; // This is non-zero is it's a dropped item

    g.ents[dropped].classname = bg_itemlist[item].classname;
    g.ents[dropped].item = EntIdx::some(item);
    let r = ITEM_RADIUS as f32;
    VectorSet(&mut g.ents[dropped].r.mins, -r, -r, -r);
    VectorSet(&mut g.ents[dropped].r.maxs, r, r, r);
    g.ents[dropped].r.contents = CONTENTS_TRIGGER;

    g.ents[dropped].touch = Some(Touch_Item);

    G_SetOrigin(dropped, origin, g);
    g.ents[dropped].s.pos.trType = TR_GRAVITY;
    g.ents[dropped].s.pos.trTime = g.level.time;
    g.ents[dropped].s.pos.trDelta = *velocity;

    g.ents[dropped].s.eFlags |= EF_BOUNCE_HALF;
    #[cfg(missionpack)]
    let flag = (g.cv.g_gametype.integer == GT_CTF || g.cv.g_gametype.integer == GT_1FCTF)
        && bg_itemlist[item].giType == IT_TEAM;
    #[cfg(not(missionpack))]
    let flag = g.cv.g_gametype.integer == GT_CTF && bg_itemlist[item].giType == IT_TEAM;
    if flag {
        // Special case for CTF flags
        g.ents[dropped].think = Some(Team_DroppedFlagThink);
        g.ents[dropped].nextthink = g.level.time.wrapping_add(30000);
        Team_CheckDroppedItem(dropped, g);
    } else {
        // auto-remove after 30 seconds
        g.ents[dropped].think = Some(G_FreeEntity);
        g.ents[dropped].nextthink = g.level.time.wrapping_add(30000);
    }

    g.ents[dropped].flags = FL_DROPPED_ITEM;

    trap_LinkEntity(&mut g.ents[dropped]);

    dropped
}

/*
================
Drop_Item

Spawns an item and tosses it forward
================
*/
pub fn Drop_Item(ent: EntNum, item: usize, angle: f32, g: &mut Game) -> EntNum {
    let mut velocity: vec3_t = [0.0; 3];
    let mut angles: vec3_t = g.ents[ent].s.apos.trBase;

    angles[YAW] += angle;
    angles[PITCH] = 0.0; // always forward

    AngleVectors(&angles, Some(&mut velocity), None, None);
    let v = velocity;
    VectorScale(&v, 150.0, &mut velocity);
    velocity[2] += 200.0 + crandom() * 50.0;

    let origin = g.ents[ent].s.pos.trBase;
    LaunchItem(item, &origin, &velocity, g)
}

/*
================
Use_Item

Respawn the item
================
*/
pub fn Use_Item(ent: EntNum, _other: EntNum, _activator: Option<EntNum>, g: &mut Game) {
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
pub fn FinishSpawningItem(ent: EntNum, g: &mut Game) {
    let tr: trace_t;
    let mut dest: vec3_t = [0.0; 3];

    let r = ITEM_RADIUS as f32;
    VectorSet(&mut g.ents[ent].r.mins, -r, -r, -r);
    VectorSet(&mut g.ents[ent].r.maxs, r, r, r);

    g.ents[ent].s.eType = ET_ITEM;
    g.ents[ent].s.modelindex = g.ents[ent].item.n() as c_int; // store item number in modelindex
    g.ents[ent].s.modelindex2 = 0; // zero indicates this isn't a dropped item

    g.ents[ent].r.contents = CONTENTS_TRIGGER;
    g.ents[ent].touch = Some(Touch_Item);
    // useing an item causes it to respawn
    g.ents[ent].use_ = Some(Use_Item);

    if g.ents[ent].spawnflags & 1 != 0 {
        // suspended
        let origin = g.ents[ent].s.origin;
        G_SetOrigin(ent, &origin, g);
    } else {
        // drop to floor
        VectorSet(&mut dest, g.ents[ent].s.origin[0], g.ents[ent].s.origin[1], g.ents[ent].s.origin[2] - 4096.0);
        tr = trap_Trace(
            &g.ents[ent].s.origin,
            Some(&g.ents[ent].r.mins),
            Some(&g.ents[ent].r.maxs),
            &dest,
            g.ents[ent].s.number,
            MASK_SOLID,
        );
        if tr.startsolid != 0 {
            g_printf!(
                c"FinishSpawningItem: %s startsolid at %s\n",
                g.ents[ent].classname.unwrap_or(c"(null)"),
                vtos(&g.ents[ent].s.origin),
            );
            G_FreeEntity(ent, g);
            return;
        }

        // allow to ride movers
        g.ents[ent].s.groundEntityNum = tr.entityNum;

        G_SetOrigin(ent, &tr.endpos, g);
    }

    // team slaves and targeted items aren't present at start
    if (g.ents[ent].flags & FL_TEAMSLAVE) != 0 || g.ents[ent].targetname.is_some() {
        g.ents[ent].s.eFlags |= EF_NODRAW;
        g.ents[ent].r.contents = 0;
        return;
    }

    // powerups don't spawn in for a while
    if item_of(g, ent).giType == IT_POWERUP {
        let respawn: f32;

        respawn = 45.0 + crandom() * 15.0;
        g.ents[ent].s.eFlags |= EF_NODRAW;
        g.ents[ent].r.contents = 0;
        g.ents[ent].nextthink = c_ftoi(g.level.time as f32 + respawn * 1000.0);
        g.ents[ent].think = Some(RespawnItem);
        return;
    }

    trap_LinkEntity(&mut g.ents[ent]);
}

/*
==================
G_CheckTeamItems
==================
*/
/// BG_FindItem(name) is NULL or the item is not registered
fn item_unregistered(name: &CStr, g: &Game) -> bool {
    match BG_FindItem(name) {
        None => true,
        Some(item) => g.itemRegistered[item] == 0,
    }
}

pub fn G_CheckTeamItems(g: &mut Game) {
    // Set up team stuff
    Team_InitGame(g);

    if g.cv.g_gametype.integer == GT_CTF {
        // check for the two flags
        if item_unregistered(c"Red Flag", g) {
            g_printf!(c"^3WARNING: No team_CTF_redflag in map");
        }
        if item_unregistered(c"Blue Flag", g) {
            g_printf!(c"^3WARNING: No team_CTF_blueflag in map");
        }
    }
    #[cfg(missionpack)]
    {
        if g.cv.g_gametype.integer == GT_1FCTF {
            // check for all three flags
            if item_unregistered(c"Red Flag", g) {
                g_printf!(c"^3WARNING: No team_CTF_redflag in map");
            }
            if item_unregistered(c"Blue Flag", g) {
                g_printf!(c"^3WARNING: No team_CTF_blueflag in map");
            }
            if item_unregistered(c"Neutral Flag", g) {
                g_printf!(c"^3WARNING: No team_CTF_neutralflag in map");
            }
        }

        let fofs: Fofs = |e| e.classname;
        if g.cv.g_gametype.integer == GT_OBELISK {
            // check for the two obelisks
            if G_Find(None, fofs, c"team_redobelisk", g).is_none() {
                g_printf!(c"^3WARNING: No team_redobelisk in map");
            }

            if G_Find(None, fofs, c"team_blueobelisk", g).is_none() {
                g_printf!(c"^3WARNING: No team_blueobelisk in map");
            }
        }

        if g.cv.g_gametype.integer == GT_HARVESTER {
            // check for all three obelisks
            if G_Find(None, fofs, c"team_redobelisk", g).is_none() {
                g_printf!(c"^3WARNING: No team_redobelisk in map");
            }

            if G_Find(None, fofs, c"team_blueobelisk", g).is_none() {
                g_printf!(c"^3WARNING: No team_blueobelisk in map");
            }

            if G_Find(None, fofs, c"team_neutralobelisk", g).is_none() {
                g_printf!(c"^3WARNING: No team_neutralobelisk in map");
            }
        }
    }
}

/*
==============
ClearRegisteredItems
==============
*/
pub fn ClearRegisteredItems(g: &mut Game) {
    g.itemRegistered = [0; MAX_ITEMS as usize];

    // players always start with the base weapon
    RegisterItem(BG_FindItemForWeapon(WP_MACHINEGUN), g);
    RegisterItem(BG_FindItemForWeapon(WP_GAUNTLET), g);
    #[cfg(missionpack)]
    {
        if g.cv.g_gametype.integer == GT_HARVESTER {
            RegisterItem(BG_FindItem(c"Red Cube"), g);
            RegisterItem(BG_FindItem(c"Blue Cube"), g);
        }
    }
}

/*
===============
RegisterItem

The item will be added to the precache list
===============
*/
/// `item`: an index in bg_itemlist, or None (the C's NULL, an error)
pub fn RegisterItem(item: impl Into<Option<usize>>, g: &mut Game) {
    let Some(item) = item.into() else {
        g_error!(c"RegisterItem: NULL");
        return;
    };
    g.itemRegistered[item] = qtrue;
}

/*
===============
SaveRegisteredItems

Write the needed items to a config string
so the client will know which ones to precache
===============
*/
pub fn SaveRegisteredItems(g: &mut Game) {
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

    g_printf!(c"%i items registered\n", count);
    trap_SetConfigstring(CS_ITEMS, cstr(&string));
}

/*
============
G_ItemDisabled
============
*/
pub fn G_ItemDisabled(item: usize) -> c_int {
    let mut name: [c_char; 128] = [0; 128];

    com_sprintf!(&mut name, c"disable_%s", bg_itemlist[item].classname.unwrap_or(c"(null)"));
    trap_Cvar_VariableIntegerValue(cstr(&name))
}

/*
============
G_SpawnItem

Sets the clipping size and plants the object on the floor.

Items can't be immediately dropped to floor, because they might
be on an entity that hasn't spawned yet.
============
*/
pub fn G_SpawnItem(ent: EntNum, item: usize, g: &mut Game) {
    let mut random = g.ents[ent].random;
    G_SpawnFloat(c"random", c"0", &mut random, g);
    g.ents[ent].random = random;
    let mut wait = g.ents[ent].wait;
    G_SpawnFloat(c"wait", c"0", &mut wait, g);
    g.ents[ent].wait = wait;

    RegisterItem(item, g);
    if G_ItemDisabled(item) != 0 {
        return;
    }

    g.ents[ent].item = EntIdx::some(item);
    // some movers spawn on the second frame, so delay item
    // spawns until the third frame so they can ride trains
    g.ents[ent].nextthink = g.level.time.wrapping_add(FRAMETIME * 2);
    g.ents[ent].think = Some(FinishSpawningItem);

    g.ents[ent].physicsBounce = 0.50; // items are bouncy

    if bg_itemlist[item].giType == IT_POWERUP {
        G_SoundIndex(c"sound/items/poweruprespawn.wav");
        let mut speed = g.ents[ent].speed;
        G_SpawnFloat(c"noglobalsound", c"0", &mut speed, g);
        g.ents[ent].speed = speed;
    }

    #[cfg(missionpack)]
    {
        if bg_itemlist[item].giType == IT_PERSISTANT_POWERUP {
            g.ents[ent].s.generic1 = g.ents[ent].spawnflags;
        }
    }
}

/*
================
G_BounceItem

================
*/
pub fn G_BounceItem(ent: EntNum, trace: &mut trace_t, g: &mut Game) {
    let mut velocity: vec3_t = [0.0; 3];
    let dot: f32;
    let hitTime: c_int;

    // reflect the velocity on the trace plane
    hitTime =
        c_ftoi(g.level.previousTime as f32 + g.level.time.wrapping_sub(g.level.previousTime) as f32 * trace.fraction);
    BG_EvaluateTrajectoryDelta(&g.ents[ent].s.pos, hitTime, &mut velocity);
    dot = DotProduct(&velocity, &trace.plane.normal);
    VectorMA(&velocity, -2.0 * dot, &trace.plane.normal, &mut g.ents[ent].s.pos.trDelta);

    // cut the velocity to keep from bouncing forever
    let delta = g.ents[ent].s.pos.trDelta;
    VectorScale(&delta, g.ents[ent].physicsBounce, &mut g.ents[ent].s.pos.trDelta);

    // check for stop
    if trace.plane.normal[2] > 0.0 && g.ents[ent].s.pos.trDelta[2] < 40.0 {
        trace.endpos[2] += 1.0; // make sure it is off ground
        SnapVector(&mut trace.endpos);
        G_SetOrigin(ent, &trace.endpos, g);
        g.ents[ent].s.groundEntityNum = trace.entityNum;
        return;
    }

    let current = g.ents[ent].r.currentOrigin;
    VectorAdd(&current, &trace.plane.normal, &mut g.ents[ent].r.currentOrigin);
    g.ents[ent].s.pos.trBase = g.ents[ent].r.currentOrigin;
    g.ents[ent].s.pos.trTime = g.level.time;
}

/*
================
G_RunItem

================
*/
pub fn G_RunItem(ent: EntNum, g: &mut Game) {
    let mut origin: vec3_t = [0.0; 3];
    let mut tr: trace_t;
    let contents: c_int;
    let mask: c_int;

    // if groundentity has been set to -1, it may have been pushed off an edge
    if g.ents[ent].s.groundEntityNum == -1 {
        if g.ents[ent].s.pos.trType != TR_GRAVITY {
            g.ents[ent].s.pos.trType = TR_GRAVITY;
            g.ents[ent].s.pos.trTime = g.level.time;
        }
    }

    if g.ents[ent].s.pos.trType == TR_STATIONARY {
        // check think function
        G_RunThink(ent, g);
        return;
    }

    // get current position
    BG_EvaluateTrajectory(&g.ents[ent].s.pos, g.level.time, &mut origin);

    // trace a line from the previous position to the current position
    if g.ents[ent].clipmask != 0 {
        mask = g.ents[ent].clipmask;
    } else {
        mask = MASK_PLAYERSOLID & !CONTENTS_BODY; //MASK_SOLID;
    }
    tr = trap_Trace(
        &g.ents[ent].r.currentOrigin,
        Some(&g.ents[ent].r.mins),
        Some(&g.ents[ent].r.maxs),
        &origin,
        g.ents[ent].r.ownerNum,
        mask,
    );

    g.ents[ent].r.currentOrigin = tr.endpos;

    if tr.startsolid != 0 {
        tr.fraction = 0.0;
    }

    trap_LinkEntity(&mut g.ents[ent]); // FIXME: avoid this for stationary?

    // check think function
    G_RunThink(ent, g);

    if tr.fraction == 1.0 {
        return;
    }

    // if it is in a nodrop volume, remove it
    contents = trap_PointContents(&g.ents[ent].r.currentOrigin, -1);
    if contents & CONTENTS_NODROP as c_int != 0 {
        if g.ents[ent].item.is_some() && item_of(g, ent).giType == IT_TEAM {
            Team_FreeEntity(ent, g);
        } else {
            G_FreeEntity(ent, g);
        }
        return;
    }

    G_BounceItem(ent, &mut tr, g);
}
