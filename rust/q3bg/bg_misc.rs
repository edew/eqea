//! bg_misc.c: both games' misc functions, all completely stateless: the
//! item list (bg_itemlist) and its lookups, trajectory evaluation, the
//! predictable events and the playerState_t to entityState_t conversion.
//!
//! Shared with cgame: it uses only the q_shared.h and bg_public.h modules,
//! q3shared, and Com_Error / Com_Printf, which whichever module includes
//! this file provides.
//!
//! Found in the C:
//! - BG_EvaluateTrajectory and BG_EvaluateTrajectoryDelta print trTime, not
//!   trType, in their "unknown trType" errors (kept).
//! - BG_CanItemBeGrabbed (missionpack) indexes bg_itemlist with
//!   ps->stats[STAT_PERSISTANT_POWERUP] unchecked, reading outside the
//!   array for a value outside 0..=bg_numItems: here that is a Com_Error
//!   (`bg_itemlist_giTag`, which bg_pmove.rs uses for the same reads).
//! - BG_CanItemBeGrabbed's IT_BAD case falls through to default after a
//!   Com_Error that does not return; with NDEBUG (as the module is built)
//!   the default case prints nothing.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use std::ffi::CStr;

/// NULL in the item table
const N: *mut c_char = null_mut();

/// A string literal in the item table
const fn S(s: &'static CStr) -> *mut c_char {
    s.as_ptr() as *mut c_char
}

/// `{NULL}`: the end of list marker
const EMPTY: gitem_t = gitem_t {
    classname: N,
    pickup_sound: N,
    world_model: [N, N, N, N],
    icon: N,
    pickup_name: N,
    quantity: 0,
    giType: 0,
    giTag: 0,
    precaches: N,
    sounds: N,
};

// QUAKED item_***** ( 0 0 0 ) (-16 -16 -16) (16 16 16) suspended
// DO NOT USE THIS CLASS, IT JUST HOLDS GENERAL INFORMATION.
// The suspended flag will allow items to hang in the air, otherwise they are dropped to the next surface.
//
// If an item is the target of another entity, it will not spawn in until fired.
//
// An item fires all of its targets when it is picked up.  If the toucher can't carry it, the targets won't be fired.
//
// "notfree" if set to 1, don't spawn in free for all games
// "notteam" if set to 1, don't spawn in team games
// "notsingle" if set to 1, don't spawn in single player games
// "wait"	override the default wait before respawning.  -1 = never respawn automatically, which can be used with targeted spawning.
// "random" random number of plus or minus seconds varied from the respawn time
// "count" override quantity or duration on most items.

/// The entries of bg_itemlist, the end of list marker included.
#[cfg(not(missionpack))]
const BG_ITEMLIST_LEN: usize = 37;
#[cfg(missionpack)]
const BG_ITEMLIST_LEN: usize = 53;

#[cfg_attr(not(feature = "test-api"), no_mangle)]
pub static mut bg_itemlist: [gitem_t; BG_ITEMLIST_LEN] = [
    gitem_t {
        classname: N,
        pickup_sound: N,
        world_model: [N, N, N, N],
        icon: N,
        pickup_name: N,
        quantity: 0,
        giType: 0,
        giTag: 0,
        precaches: S(c""),
        sounds: S(c""),
    }, // leave index 0 alone
    //
    // ARMOR
    //
    // QUAKED item_armor_shard (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"item_armor_shard"),
        pickup_sound: S(c"sound/misc/ar1_pkup.wav"),
        world_model: [S(c"models/powerups/armor/shard.md3"), S(c"models/powerups/armor/shard_sphere.md3"), N, N],
        icon: S(c"icons/iconr_shard"),
        pickup_name: S(c"Armor Shard"),
        quantity: 5,
        giType: IT_ARMOR,
        giTag: 0,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED item_armor_combat (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"item_armor_combat"),
        pickup_sound: S(c"sound/misc/ar2_pkup.wav"),
        world_model: [S(c"models/powerups/armor/armor_yel.md3"), N, N, N],
        icon: S(c"icons/iconr_yellow"),
        pickup_name: S(c"Armor"),
        quantity: 50,
        giType: IT_ARMOR,
        giTag: 0,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED item_armor_body (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"item_armor_body"),
        pickup_sound: S(c"sound/misc/ar2_pkup.wav"),
        world_model: [S(c"models/powerups/armor/armor_red.md3"), N, N, N],
        icon: S(c"icons/iconr_red"),
        pickup_name: S(c"Heavy Armor"),
        quantity: 100,
        giType: IT_ARMOR,
        giTag: 0,
        precaches: S(c""),
        sounds: S(c""),
    },
    // health
    // QUAKED item_health_small (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"item_health_small"),
        pickup_sound: S(c"sound/items/s_health.wav"),
        world_model: [S(c"models/powerups/health/small_cross.md3"), S(c"models/powerups/health/small_sphere.md3"), N, N],
        icon: S(c"icons/iconh_green"),
        pickup_name: S(c"5 Health"),
        quantity: 5,
        giType: IT_HEALTH,
        giTag: 0,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED item_health (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"item_health"),
        pickup_sound: S(c"sound/items/n_health.wav"),
        world_model: [S(c"models/powerups/health/medium_cross.md3"), S(c"models/powerups/health/medium_sphere.md3"), N, N],
        icon: S(c"icons/iconh_yellow"),
        pickup_name: S(c"25 Health"),
        quantity: 25,
        giType: IT_HEALTH,
        giTag: 0,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED item_health_large (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"item_health_large"),
        pickup_sound: S(c"sound/items/l_health.wav"),
        world_model: [S(c"models/powerups/health/large_cross.md3"), S(c"models/powerups/health/large_sphere.md3"), N, N],
        icon: S(c"icons/iconh_red"),
        pickup_name: S(c"50 Health"),
        quantity: 50,
        giType: IT_HEALTH,
        giTag: 0,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED item_health_mega (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"item_health_mega"),
        pickup_sound: S(c"sound/items/m_health.wav"),
        world_model: [S(c"models/powerups/health/mega_cross.md3"), S(c"models/powerups/health/mega_sphere.md3"), N, N],
        icon: S(c"icons/iconh_mega"),
        pickup_name: S(c"Mega Health"),
        quantity: 100,
        giType: IT_HEALTH,
        giTag: 0,
        precaches: S(c""),
        sounds: S(c""),
    },
    // WEAPONS
    // QUAKED weapon_gauntlet (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"weapon_gauntlet"),
        pickup_sound: S(c"sound/misc/w_pkup.wav"),
        world_model: [S(c"models/weapons2/gauntlet/gauntlet.md3"), N, N, N],
        icon: S(c"icons/iconw_gauntlet"),
        pickup_name: S(c"Gauntlet"),
        quantity: 0,
        giType: IT_WEAPON,
        giTag: WP_GAUNTLET,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED weapon_shotgun (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"weapon_shotgun"),
        pickup_sound: S(c"sound/misc/w_pkup.wav"),
        world_model: [S(c"models/weapons2/shotgun/shotgun.md3"), N, N, N],
        icon: S(c"icons/iconw_shotgun"),
        pickup_name: S(c"Shotgun"),
        quantity: 10,
        giType: IT_WEAPON,
        giTag: WP_SHOTGUN,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED weapon_machinegun (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"weapon_machinegun"),
        pickup_sound: S(c"sound/misc/w_pkup.wav"),
        world_model: [S(c"models/weapons2/machinegun/machinegun.md3"), N, N, N],
        icon: S(c"icons/iconw_machinegun"),
        pickup_name: S(c"Machinegun"),
        quantity: 40,
        giType: IT_WEAPON,
        giTag: WP_MACHINEGUN,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED weapon_grenadelauncher (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"weapon_grenadelauncher"),
        pickup_sound: S(c"sound/misc/w_pkup.wav"),
        world_model: [S(c"models/weapons2/grenadel/grenadel.md3"), N, N, N],
        icon: S(c"icons/iconw_grenade"),
        pickup_name: S(c"Grenade Launcher"),
        quantity: 10,
        giType: IT_WEAPON,
        giTag: WP_GRENADE_LAUNCHER,
        precaches: S(c""),
        sounds: S(c"sound/weapons/grenade/hgrenb1a.wav sound/weapons/grenade/hgrenb2a.wav"),
    },
    // QUAKED weapon_rocketlauncher (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"weapon_rocketlauncher"),
        pickup_sound: S(c"sound/misc/w_pkup.wav"),
        world_model: [S(c"models/weapons2/rocketl/rocketl.md3"), N, N, N],
        icon: S(c"icons/iconw_rocket"),
        pickup_name: S(c"Rocket Launcher"),
        quantity: 10,
        giType: IT_WEAPON,
        giTag: WP_ROCKET_LAUNCHER,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED weapon_lightning (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"weapon_lightning"),
        pickup_sound: S(c"sound/misc/w_pkup.wav"),
        world_model: [S(c"models/weapons2/lightning/lightning.md3"), N, N, N],
        icon: S(c"icons/iconw_lightning"),
        pickup_name: S(c"Lightning Gun"),
        quantity: 100,
        giType: IT_WEAPON,
        giTag: WP_LIGHTNING,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED weapon_railgun (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"weapon_railgun"),
        pickup_sound: S(c"sound/misc/w_pkup.wav"),
        world_model: [S(c"models/weapons2/railgun/railgun.md3"), N, N, N],
        icon: S(c"icons/iconw_railgun"),
        pickup_name: S(c"Railgun"),
        quantity: 10,
        giType: IT_WEAPON,
        giTag: WP_RAILGUN,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED weapon_plasmagun (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"weapon_plasmagun"),
        pickup_sound: S(c"sound/misc/w_pkup.wav"),
        world_model: [S(c"models/weapons2/plasma/plasma.md3"), N, N, N],
        icon: S(c"icons/iconw_plasma"),
        pickup_name: S(c"Plasma Gun"),
        quantity: 50,
        giType: IT_WEAPON,
        giTag: WP_PLASMAGUN,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED weapon_bfg (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"weapon_bfg"),
        pickup_sound: S(c"sound/misc/w_pkup.wav"),
        world_model: [S(c"models/weapons2/bfg/bfg.md3"), N, N, N],
        icon: S(c"icons/iconw_bfg"),
        pickup_name: S(c"BFG10K"),
        quantity: 20,
        giType: IT_WEAPON,
        giTag: WP_BFG,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED weapon_grapplinghook (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"weapon_grapplinghook"),
        pickup_sound: S(c"sound/misc/w_pkup.wav"),
        world_model: [S(c"models/weapons2/grapple/grapple.md3"), N, N, N],
        icon: S(c"icons/iconw_grapple"),
        pickup_name: S(c"Grappling Hook"),
        quantity: 0,
        giType: IT_WEAPON,
        giTag: WP_GRAPPLING_HOOK,
        precaches: S(c""),
        sounds: S(c""),
    },
    // AMMO ITEMS
    // QUAKED ammo_shells (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"ammo_shells"),
        pickup_sound: S(c"sound/misc/am_pkup.wav"),
        world_model: [S(c"models/powerups/ammo/shotgunam.md3"), N, N, N],
        icon: S(c"icons/icona_shotgun"),
        pickup_name: S(c"Shells"),
        quantity: 10,
        giType: IT_AMMO,
        giTag: WP_SHOTGUN,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED ammo_bullets (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"ammo_bullets"),
        pickup_sound: S(c"sound/misc/am_pkup.wav"),
        world_model: [S(c"models/powerups/ammo/machinegunam.md3"), N, N, N],
        icon: S(c"icons/icona_machinegun"),
        pickup_name: S(c"Bullets"),
        quantity: 50,
        giType: IT_AMMO,
        giTag: WP_MACHINEGUN,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED ammo_grenades (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"ammo_grenades"),
        pickup_sound: S(c"sound/misc/am_pkup.wav"),
        world_model: [S(c"models/powerups/ammo/grenadeam.md3"), N, N, N],
        icon: S(c"icons/icona_grenade"),
        pickup_name: S(c"Grenades"),
        quantity: 5,
        giType: IT_AMMO,
        giTag: WP_GRENADE_LAUNCHER,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED ammo_cells (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"ammo_cells"),
        pickup_sound: S(c"sound/misc/am_pkup.wav"),
        world_model: [S(c"models/powerups/ammo/plasmaam.md3"), N, N, N],
        icon: S(c"icons/icona_plasma"),
        pickup_name: S(c"Cells"),
        quantity: 30,
        giType: IT_AMMO,
        giTag: WP_PLASMAGUN,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED ammo_lightning (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"ammo_lightning"),
        pickup_sound: S(c"sound/misc/am_pkup.wav"),
        world_model: [S(c"models/powerups/ammo/lightningam.md3"), N, N, N],
        icon: S(c"icons/icona_lightning"),
        pickup_name: S(c"Lightning"),
        quantity: 60,
        giType: IT_AMMO,
        giTag: WP_LIGHTNING,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED ammo_rockets (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"ammo_rockets"),
        pickup_sound: S(c"sound/misc/am_pkup.wav"),
        world_model: [S(c"models/powerups/ammo/rocketam.md3"), N, N, N],
        icon: S(c"icons/icona_rocket"),
        pickup_name: S(c"Rockets"),
        quantity: 5,
        giType: IT_AMMO,
        giTag: WP_ROCKET_LAUNCHER,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED ammo_slugs (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"ammo_slugs"),
        pickup_sound: S(c"sound/misc/am_pkup.wav"),
        world_model: [S(c"models/powerups/ammo/railgunam.md3"), N, N, N],
        icon: S(c"icons/icona_railgun"),
        pickup_name: S(c"Slugs"),
        quantity: 10,
        giType: IT_AMMO,
        giTag: WP_RAILGUN,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED ammo_bfg (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"ammo_bfg"),
        pickup_sound: S(c"sound/misc/am_pkup.wav"),
        world_model: [S(c"models/powerups/ammo/bfgam.md3"), N, N, N],
        icon: S(c"icons/icona_bfg"),
        pickup_name: S(c"Bfg Ammo"),
        quantity: 15,
        giType: IT_AMMO,
        giTag: WP_BFG,
        precaches: S(c""),
        sounds: S(c""),
    },
    // HOLDABLE ITEMS
    // QUAKED holdable_teleporter (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"holdable_teleporter"),
        pickup_sound: S(c"sound/items/holdable.wav"),
        world_model: [S(c"models/powerups/holdable/teleporter.md3"), N, N, N],
        icon: S(c"icons/teleporter"),
        pickup_name: S(c"Personal Teleporter"),
        quantity: 60,
        giType: IT_HOLDABLE,
        giTag: HI_TELEPORTER,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED holdable_medkit (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"holdable_medkit"),
        pickup_sound: S(c"sound/items/holdable.wav"),
        world_model: [S(c"models/powerups/holdable/medkit.md3"), S(c"models/powerups/holdable/medkit_sphere.md3"), N, N],
        icon: S(c"icons/medkit"),
        pickup_name: S(c"Medkit"),
        quantity: 60,
        giType: IT_HOLDABLE,
        giTag: HI_MEDKIT,
        precaches: S(c""),
        sounds: S(c"sound/items/use_medkit.wav"),
    },
    // POWERUP ITEMS
    // QUAKED item_quad (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"item_quad"),
        pickup_sound: S(c"sound/items/quaddamage.wav"),
        world_model: [S(c"models/powerups/instant/quad.md3"), S(c"models/powerups/instant/quad_ring.md3"), N, N],
        icon: S(c"icons/quad"),
        pickup_name: S(c"Quad Damage"),
        quantity: 30,
        giType: IT_POWERUP,
        giTag: PW_QUAD,
        precaches: S(c""),
        sounds: S(c"sound/items/damage2.wav sound/items/damage3.wav"),
    },
    // QUAKED item_enviro (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"item_enviro"),
        pickup_sound: S(c"sound/items/protect.wav"),
        world_model: [S(c"models/powerups/instant/enviro.md3"), S(c"models/powerups/instant/enviro_ring.md3"), N, N],
        icon: S(c"icons/envirosuit"),
        pickup_name: S(c"Battle Suit"),
        quantity: 30,
        giType: IT_POWERUP,
        giTag: PW_BATTLESUIT,
        precaches: S(c""),
        sounds: S(c"sound/items/airout.wav sound/items/protect3.wav"),
    },
    // QUAKED item_haste (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"item_haste"),
        pickup_sound: S(c"sound/items/haste.wav"),
        world_model: [S(c"models/powerups/instant/haste.md3"), S(c"models/powerups/instant/haste_ring.md3"), N, N],
        icon: S(c"icons/haste"),
        pickup_name: S(c"Speed"),
        quantity: 30,
        giType: IT_POWERUP,
        giTag: PW_HASTE,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED item_invis (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"item_invis"),
        pickup_sound: S(c"sound/items/invisibility.wav"),
        world_model: [S(c"models/powerups/instant/invis.md3"), S(c"models/powerups/instant/invis_ring.md3"), N, N],
        icon: S(c"icons/invis"),
        pickup_name: S(c"Invisibility"),
        quantity: 30,
        giType: IT_POWERUP,
        giTag: PW_INVIS,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED item_regen (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"item_regen"),
        pickup_sound: S(c"sound/items/regeneration.wav"),
        world_model: [S(c"models/powerups/instant/regen.md3"), S(c"models/powerups/instant/regen_ring.md3"), N, N],
        icon: S(c"icons/regen"),
        pickup_name: S(c"Regeneration"),
        quantity: 30,
        giType: IT_POWERUP,
        giTag: PW_REGEN,
        precaches: S(c""),
        sounds: S(c"sound/items/regen.wav"),
    },
    // QUAKED item_flight (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    gitem_t {
        classname: S(c"item_flight"),
        pickup_sound: S(c"sound/items/flight.wav"),
        world_model: [S(c"models/powerups/instant/flight.md3"), S(c"models/powerups/instant/flight_ring.md3"), N, N],
        icon: S(c"icons/flight"),
        pickup_name: S(c"Flight"),
        quantity: 60,
        giType: IT_POWERUP,
        giTag: PW_FLIGHT,
        precaches: S(c""),
        sounds: S(c"sound/items/flight.wav"),
    },
    // QUAKED team_CTF_redflag (1 0 0) (-16 -16 -16) (16 16 16)
    // Only in CTF games
    gitem_t {
        classname: S(c"team_CTF_redflag"),
        pickup_sound: N,
        world_model: [S(c"models/flags/r_flag.md3"), N, N, N],
        icon: S(c"icons/iconf_red1"),
        pickup_name: S(c"Red Flag"),
        quantity: 0,
        giType: IT_TEAM,
        giTag: PW_REDFLAG,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED team_CTF_blueflag (0 0 1) (-16 -16 -16) (16 16 16)
    // Only in CTF games
    gitem_t {
        classname: S(c"team_CTF_blueflag"),
        pickup_sound: N,
        world_model: [S(c"models/flags/b_flag.md3"), N, N, N],
        icon: S(c"icons/iconf_blu1"),
        pickup_name: S(c"Blue Flag"),
        quantity: 0,
        giType: IT_TEAM,
        giTag: PW_BLUEFLAG,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED holdable_kamikaze (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    //#ifdef MISSIONPACK
    #[cfg(missionpack)]
    gitem_t {
        classname: S(c"holdable_kamikaze"),
        pickup_sound: S(c"sound/items/holdable.wav"),
        world_model: [S(c"models/powerups/kamikazi.md3"), N, N, N],
        icon: S(c"icons/kamikaze"),
        pickup_name: S(c"Kamikaze"),
        quantity: 60,
        giType: IT_HOLDABLE,
        giTag: HI_KAMIKAZE,
        precaches: S(c""),
        sounds: S(c"sound/items/kamikazerespawn.wav"),
    },
    // QUAKED holdable_portal (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    #[cfg(missionpack)]
    gitem_t {
        classname: S(c"holdable_portal"),
        pickup_sound: S(c"sound/items/holdable.wav"),
        world_model: [S(c"models/powerups/holdable/porter.md3"), N, N, N],
        icon: S(c"icons/portal"),
        pickup_name: S(c"Portal"),
        quantity: 60,
        giType: IT_HOLDABLE,
        giTag: HI_PORTAL,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED holdable_invulnerability (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    #[cfg(missionpack)]
    gitem_t {
        classname: S(c"holdable_invulnerability"),
        pickup_sound: S(c"sound/items/holdable.wav"),
        world_model: [S(c"models/powerups/holdable/invulnerability.md3"), N, N, N],
        icon: S(c"icons/invulnerability"),
        pickup_name: S(c"Invulnerability"),
        quantity: 60,
        giType: IT_HOLDABLE,
        giTag: HI_INVULNERABILITY,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED ammo_nails (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    #[cfg(missionpack)]
    gitem_t {
        classname: S(c"ammo_nails"),
        pickup_sound: S(c"sound/misc/am_pkup.wav"),
        world_model: [S(c"models/powerups/ammo/nailgunam.md3"), N, N, N],
        icon: S(c"icons/icona_nailgun"),
        pickup_name: S(c"Nails"),
        quantity: 20,
        giType: IT_AMMO,
        giTag: WP_NAILGUN,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED ammo_mines (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    #[cfg(missionpack)]
    gitem_t {
        classname: S(c"ammo_mines"),
        pickup_sound: S(c"sound/misc/am_pkup.wav"),
        world_model: [S(c"models/powerups/ammo/proxmineam.md3"), N, N, N],
        icon: S(c"icons/icona_proxlauncher"),
        pickup_name: S(c"Proximity Mines"),
        quantity: 10,
        giType: IT_AMMO,
        giTag: WP_PROX_LAUNCHER,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED ammo_belt (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    #[cfg(missionpack)]
    gitem_t {
        classname: S(c"ammo_belt"),
        pickup_sound: S(c"sound/misc/am_pkup.wav"),
        world_model: [S(c"models/powerups/ammo/chaingunam.md3"), N, N, N],
        icon: S(c"icons/icona_chaingun"),
        pickup_name: S(c"Chaingun Belt"),
        quantity: 100,
        giType: IT_AMMO,
        giTag: WP_CHAINGUN,
        precaches: S(c""),
        sounds: S(c""),
    },
    // PERSISTANT POWERUP ITEMS
    // QUAKED item_scout (.3 .3 1) (-16 -16 -16) (16 16 16) suspended redTeam blueTeam
    #[cfg(missionpack)]
    gitem_t {
        classname: S(c"item_scout"),
        pickup_sound: S(c"sound/items/scout.wav"),
        world_model: [S(c"models/powerups/scout.md3"), N, N, N],
        icon: S(c"icons/scout"),
        pickup_name: S(c"Scout"),
        quantity: 30,
        giType: IT_PERSISTANT_POWERUP,
        giTag: PW_SCOUT,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED item_guard (.3 .3 1) (-16 -16 -16) (16 16 16) suspended redTeam blueTeam
    #[cfg(missionpack)]
    gitem_t {
        classname: S(c"item_guard"),
        pickup_sound: S(c"sound/items/guard.wav"),
        world_model: [S(c"models/powerups/guard.md3"), N, N, N],
        icon: S(c"icons/guard"),
        pickup_name: S(c"Guard"),
        quantity: 30,
        giType: IT_PERSISTANT_POWERUP,
        giTag: PW_GUARD,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED item_doubler (.3 .3 1) (-16 -16 -16) (16 16 16) suspended redTeam blueTeam
    #[cfg(missionpack)]
    gitem_t {
        classname: S(c"item_doubler"),
        pickup_sound: S(c"sound/items/doubler.wav"),
        world_model: [S(c"models/powerups/doubler.md3"), N, N, N],
        icon: S(c"icons/doubler"),
        pickup_name: S(c"Doubler"),
        quantity: 30,
        giType: IT_PERSISTANT_POWERUP,
        giTag: PW_DOUBLER,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED item_doubler (.3 .3 1) (-16 -16 -16) (16 16 16) suspended redTeam blueTeam
    #[cfg(missionpack)]
    gitem_t {
        classname: S(c"item_ammoregen"),
        pickup_sound: S(c"sound/items/ammoregen.wav"),
        world_model: [S(c"models/powerups/ammo.md3"), N, N, N],
        icon: S(c"icons/ammo_regen"),
        pickup_name: S(c"Ammo Regen"),
        quantity: 30,
        giType: IT_PERSISTANT_POWERUP,
        giTag: PW_AMMOREGEN,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED team_CTF_neutralflag (0 0 1) (-16 -16 -16) (16 16 16)
    // Only in One Flag CTF games
    #[cfg(missionpack)]
    gitem_t {
        classname: S(c"team_CTF_neutralflag"),
        pickup_sound: N,
        world_model: [S(c"models/flags/n_flag.md3"), N, N, N],
        icon: S(c"icons/iconf_neutral1"),
        pickup_name: S(c"Neutral Flag"),
        quantity: 0,
        giType: IT_TEAM,
        giTag: PW_NEUTRALFLAG,
        precaches: S(c""),
        sounds: S(c""),
    },
    #[cfg(missionpack)]
    gitem_t {
        classname: S(c"item_redcube"),
        pickup_sound: S(c"sound/misc/am_pkup.wav"),
        world_model: [S(c"models/powerups/orb/r_orb.md3"), N, N, N],
        icon: S(c"icons/iconh_rorb"),
        pickup_name: S(c"Red Cube"),
        quantity: 0,
        giType: IT_TEAM,
        giTag: 0,
        precaches: S(c""),
        sounds: S(c""),
    },
    #[cfg(missionpack)]
    gitem_t {
        classname: S(c"item_bluecube"),
        pickup_sound: S(c"sound/misc/am_pkup.wav"),
        world_model: [S(c"models/powerups/orb/b_orb.md3"), N, N, N],
        icon: S(c"icons/iconh_borb"),
        pickup_name: S(c"Blue Cube"),
        quantity: 0,
        giType: IT_TEAM,
        giTag: 0,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED weapon_nailgun (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    #[cfg(missionpack)]
    gitem_t {
        classname: S(c"weapon_nailgun"),
        pickup_sound: S(c"sound/misc/w_pkup.wav"),
        world_model: [S(c"models/weapons/nailgun/nailgun.md3"), N, N, N],
        icon: S(c"icons/iconw_nailgun"),
        pickup_name: S(c"Nailgun"),
        quantity: 10,
        giType: IT_WEAPON,
        giTag: WP_NAILGUN,
        precaches: S(c""),
        sounds: S(c""),
    },
    // QUAKED weapon_prox_launcher (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    #[cfg(missionpack)]
    gitem_t {
        classname: S(c"weapon_prox_launcher"),
        pickup_sound: S(c"sound/misc/w_pkup.wav"),
        world_model: [S(c"models/weapons/proxmine/proxmine.md3"), N, N, N],
        icon: S(c"icons/iconw_proxlauncher"),
        pickup_name: S(c"Prox Launcher"),
        quantity: 5,
        giType: IT_WEAPON,
        giTag: WP_PROX_LAUNCHER,
        precaches: S(c""),
        sounds: S(c"sound/weapons/proxmine/wstbtick.wav sound/weapons/proxmine/wstbactv.wav sound/weapons/proxmine/wstbimpl.wav sound/weapons/proxmine/wstbimpm.wav sound/weapons/proxmine/wstbimpd.wav sound/weapons/proxmine/wstbactv.wav"),
    },
    // QUAKED weapon_chaingun (.3 .3 1) (-16 -16 -16) (16 16 16) suspended
    #[cfg(missionpack)]
    gitem_t {
        classname: S(c"weapon_chaingun"),
        pickup_sound: S(c"sound/misc/w_pkup.wav"),
        world_model: [S(c"models/weapons/vulcan/vulcan.md3"), N, N, N],
        icon: S(c"icons/iconw_chaingun"),
        pickup_name: S(c"Chaingun"),
        quantity: 80,
        giType: IT_WEAPON,
        giTag: WP_CHAINGUN,
        precaches: S(c""),
        sounds: S(c"sound/weapons/vulcan/wvulwind.wav"),
    },
    // end of list marker
    EMPTY,
];

#[cfg_attr(not(feature = "test-api"), no_mangle)]
pub static bg_numItems: c_int = BG_ITEMLIST_LEN as c_int - 1;

/// `bg_itemlist[index].giTag` for an index the C reads unchecked (a stat):
/// outside the array, where the C reads past it, a Com_Error.
pub unsafe fn bg_itemlist_giTag(index: c_int) -> c_int {
    if index < 0 || index as usize >= BG_ITEMLIST_LEN {
        Com_Error(ERR_DROP as c_int, c"bg_itemlist index %i out of range".as_ptr(), index);
    }
    (*addr_of!(bg_itemlist))[index as usize].giTag
}

/*
==============
BG_FindItemForPowerup
==============
*/
#[cfg_attr(not(feature = "test-api"), no_mangle)]
pub unsafe extern "C" fn BG_FindItemForPowerup(pw: powerup_t) -> *mut gitem_t {
    let mut i: c_int = 0;

    while i < bg_numItems {
        let it = addr_of_mut!(bg_itemlist[i as usize]);
        if ((*it).giType == IT_POWERUP || (*it).giType == IT_TEAM || (*it).giType == IT_PERSISTANT_POWERUP)
            && (*it).giTag == pw
        {
            return it;
        }
        i += 1;
    }

    null_mut()
}

/*
==============
BG_FindItemForHoldable
==============
*/
#[cfg_attr(not(feature = "test-api"), no_mangle)]
pub unsafe extern "C" fn BG_FindItemForHoldable(pw: holdable_t) -> *mut gitem_t {
    let mut i: c_int = 0;

    while i < bg_numItems {
        let it = addr_of_mut!(bg_itemlist[i as usize]);
        if (*it).giType == IT_HOLDABLE && (*it).giTag == pw {
            return it;
        }
        i += 1;
    }

    Com_Error(ERR_DROP as c_int, c"HoldableItem not found".as_ptr());
}

/*
===============
BG_FindItemForWeapon

===============
*/
#[cfg_attr(not(feature = "test-api"), no_mangle)]
pub unsafe extern "C" fn BG_FindItemForWeapon(weapon: weapon_t) -> *mut gitem_t {
    let mut it: *mut gitem_t = (addr_of_mut!(bg_itemlist) as *mut gitem_t).add(1);

    while !(*it).classname.is_null() {
        if (*it).giType == IT_WEAPON && (*it).giTag == weapon {
            return it;
        }
        it = it.add(1);
    }

    Com_Error(ERR_DROP as c_int, c"Couldn't find item for weapon %i".as_ptr(), weapon);
}

/*
===============
BG_FindItem

===============
*/
#[cfg_attr(not(feature = "test-api"), no_mangle)]
pub unsafe extern "C" fn BG_FindItem(pickupName: *const c_char) -> *mut gitem_t {
    let mut it: *mut gitem_t = (addr_of_mut!(bg_itemlist) as *mut gitem_t).add(1);

    while !(*it).classname.is_null() {
        if Q_stricmp((*it).pickup_name, pickupName) == 0 {
            return it;
        }
        it = it.add(1);
    }

    null_mut()
}

/*
============
BG_PlayerTouchesItem

Items can be picked up without actually touching their physical bounds to make
grabbing them easier
============
*/
#[cfg_attr(not(feature = "test-api"), no_mangle)]
pub unsafe extern "C" fn BG_PlayerTouchesItem(ps: *mut playerState_t, item: *mut entityState_t, atTime: c_int) -> qboolean {
    let mut origin: vec3_t = [0.0; 3];

    BG_EvaluateTrajectory(addr_of!((*item).pos), atTime, origin.as_mut_ptr());

    // we are ignoring ducked differences here
    if (*ps).origin[0] - origin[0] > 44.0
        || (*ps).origin[0] - origin[0] < -50.0
        || (*ps).origin[1] - origin[1] > 36.0
        || (*ps).origin[1] - origin[1] < -36.0
        || (*ps).origin[2] - origin[2] > 36.0
        || (*ps).origin[2] - origin[2] < -36.0
    {
        return qfalse;
    }

    qtrue
}

/*
================
BG_CanItemBeGrabbed

Returns false if the item should not be picked up.
This needs to be the same for client side prediction and server use.
================
*/
#[cfg_attr(not(feature = "test-api"), no_mangle)]
#[allow(unused_assignments)] // the C sets upperBound for health and never reads it
pub unsafe extern "C" fn BG_CanItemBeGrabbed(gametype_: c_int, ent: *const entityState_t, ps: *const playerState_t) -> qboolean {
    let item: *mut gitem_t;
    #[cfg(missionpack)]
    let upperBound: c_int;

    if (*ent).modelindex < 1 || (*ent).modelindex >= bg_numItems {
        Com_Error(ERR_DROP as c_int, c"BG_CanItemBeGrabbed: index out of range".as_ptr());
    }

    item = addr_of_mut!(bg_itemlist[(*ent).modelindex as usize]);

    match (*item).giType {
        IT_WEAPON => {
            return qtrue; // weapons are always picked up
        }

        IT_AMMO => {
            if (*ps).ammo[(*item).giTag as usize] >= 200 {
                return qfalse; // can't hold any more
            }
            return qtrue;
        }

        IT_ARMOR => {
            #[cfg(missionpack)]
            {
                if bg_itemlist_giTag((*ps).stats[STAT_PERSISTANT_POWERUP as usize]) == PW_SCOUT {
                    return qfalse;
                }

                // we also clamp armor to the maxhealth for handicapping
                if bg_itemlist_giTag((*ps).stats[STAT_PERSISTANT_POWERUP as usize]) == PW_GUARD {
                    upperBound = (*ps).stats[STAT_MAX_HEALTH as usize];
                } else {
                    upperBound = (*ps).stats[STAT_MAX_HEALTH as usize].wrapping_mul(2);
                }

                if (*ps).stats[STAT_ARMOR as usize] >= upperBound {
                    return qfalse;
                }
            }
            #[cfg(not(missionpack))]
            {
                if (*ps).stats[STAT_ARMOR as usize] >= (*ps).stats[STAT_MAX_HEALTH as usize].wrapping_mul(2) {
                    return qfalse;
                }
            }
            return qtrue;
        }

        IT_HEALTH => {
            // small and mega healths will go over the max, otherwise
            // don't pick up if already at max
            #[cfg(missionpack)]
            if bg_itemlist_giTag((*ps).stats[STAT_PERSISTANT_POWERUP as usize]) == PW_GUARD {
                upperBound = (*ps).stats[STAT_MAX_HEALTH as usize];
            } else if (*item).quantity == 5 || (*item).quantity == 100 {
                if (*ps).stats[STAT_HEALTH as usize] >= (*ps).stats[STAT_MAX_HEALTH as usize].wrapping_mul(2) {
                    return qfalse;
                }
                return qtrue;
            }
            #[cfg(not(missionpack))]
            if (*item).quantity == 5 || (*item).quantity == 100 {
                if (*ps).stats[STAT_HEALTH as usize] >= (*ps).stats[STAT_MAX_HEALTH as usize].wrapping_mul(2) {
                    return qfalse;
                }
                return qtrue;
            }

            if (*ps).stats[STAT_HEALTH as usize] >= (*ps).stats[STAT_MAX_HEALTH as usize] {
                return qfalse;
            }
            return qtrue;
        }

        IT_POWERUP => {
            return qtrue; // powerups are always picked up
        }

        #[cfg(missionpack)]
        IT_PERSISTANT_POWERUP => {
            // can only hold one item at a time
            if (*ps).stats[STAT_PERSISTANT_POWERUP as usize] != 0 {
                return qfalse;
            }

            // check team only
            if ((*ent).generic1 & 2) != 0 && (*ps).persistant[PERS_TEAM as usize] != TEAM_RED {
                return qfalse;
            }
            if ((*ent).generic1 & 4) != 0 && (*ps).persistant[PERS_TEAM as usize] != TEAM_BLUE {
                return qfalse;
            }

            return qtrue;
        }

        IT_TEAM => {
            // team items, such as flags
            #[cfg(missionpack)]
            if gametype_ == GT_1FCTF {
                // neutral flag can always be picked up
                if (*item).giTag == PW_NEUTRALFLAG {
                    return qtrue;
                }
                if (*ps).persistant[PERS_TEAM as usize] == TEAM_RED {
                    if (*item).giTag == PW_BLUEFLAG && (*ps).powerups[PW_NEUTRALFLAG as usize] != 0 {
                        return qtrue;
                    }
                } else if (*ps).persistant[PERS_TEAM as usize] == TEAM_BLUE {
                    if (*item).giTag == PW_REDFLAG && (*ps).powerups[PW_NEUTRALFLAG as usize] != 0 {
                        return qtrue;
                    }
                }
            }
            if gametype_ == GT_CTF {
                // ent->modelindex2 is non-zero on items if they are dropped
                // we need to know this because we can pick up our dropped flag (and return it)
                // but we can't pick up our flag at base
                if (*ps).persistant[PERS_TEAM as usize] == TEAM_RED {
                    if (*item).giTag == PW_BLUEFLAG
                        || ((*item).giTag == PW_REDFLAG && (*ent).modelindex2 != 0)
                        || ((*item).giTag == PW_REDFLAG && (*ps).powerups[PW_BLUEFLAG as usize] != 0)
                    {
                        return qtrue;
                    }
                } else if (*ps).persistant[PERS_TEAM as usize] == TEAM_BLUE {
                    if (*item).giTag == PW_REDFLAG
                        || ((*item).giTag == PW_BLUEFLAG && (*ent).modelindex2 != 0)
                        || ((*item).giTag == PW_BLUEFLAG && (*ps).powerups[PW_REDFLAG as usize] != 0)
                    {
                        return qtrue;
                    }
                }
            }

            #[cfg(missionpack)]
            if gametype_ == GT_HARVESTER {
                return qtrue;
            }
            return qfalse;
        }

        IT_HOLDABLE => {
            // can only hold one item at a time
            if (*ps).stats[STAT_HOLDABLE_ITEM as usize] != 0 {
                return qfalse;
            }
            return qtrue;
        }

        IT_BAD => {
            Com_Error(ERR_DROP as c_int, c"BG_CanItemBeGrabbed: IT_BAD".as_ptr());
        }
        _ => {
            // (Com_Printf "unknown enum" #ifndef NDEBUG: not built)
        }
    }

    qfalse
}

//======================================================================

/*
================
BG_EvaluateTrajectory

================
*/
#[cfg_attr(not(feature = "test-api"), no_mangle)]
pub unsafe extern "C" fn BG_EvaluateTrajectory(tr: *const trajectory_t, mut atTime: c_int, result: *mut vec_t) {
    let deltaTime: f32;
    let phase: f32;

    match (*tr).trType {
        TR_STATIONARY | TR_INTERPOLATE => {
            VectorCopy((*tr).trBase.as_ptr(), result);
        }
        TR_LINEAR => {
            deltaTime = (atTime.wrapping_sub((*tr).trTime) as f64 * 0.001) as f32; // milliseconds to seconds
            VectorMA((*tr).trBase.as_ptr(), deltaTime, (*tr).trDelta.as_ptr(), result);
        }
        TR_SINE => {
            deltaTime = atTime.wrapping_sub((*tr).trTime) as f32 / (*tr).trDuration as f32;
            phase = (deltaTime as f64 * M_PI * 2.0).sin() as f32;
            VectorMA((*tr).trBase.as_ptr(), phase, (*tr).trDelta.as_ptr(), result);
        }
        TR_LINEAR_STOP => {
            if atTime > (*tr).trTime.wrapping_add((*tr).trDuration) {
                atTime = (*tr).trTime.wrapping_add((*tr).trDuration);
            }
            let mut deltaTime = (atTime.wrapping_sub((*tr).trTime) as f64 * 0.001) as f32; // milliseconds to seconds
            if deltaTime < 0.0 {
                deltaTime = 0.0;
            }
            VectorMA((*tr).trBase.as_ptr(), deltaTime, (*tr).trDelta.as_ptr(), result);
        }
        TR_GRAVITY => {
            deltaTime = (atTime.wrapping_sub((*tr).trTime) as f64 * 0.001) as f32; // milliseconds to seconds
            VectorMA((*tr).trBase.as_ptr(), deltaTime, (*tr).trDelta.as_ptr(), result);
            // FIXME: local gravity...
            *result.add(2) = (*result.add(2) as f64 - 0.5 * DEFAULT_GRAVITY as f64 * deltaTime as f64 * deltaTime as f64) as f32;
        }
        _ => {
            Com_Error(ERR_DROP as c_int, c"BG_EvaluateTrajectory: unknown trType: %i".as_ptr(), (*tr).trTime);
        }
    }
}

/*
================
BG_EvaluateTrajectoryDelta

For determining velocity at a given time
================
*/
#[cfg_attr(not(feature = "test-api"), no_mangle)]
pub unsafe extern "C" fn BG_EvaluateTrajectoryDelta(tr: *const trajectory_t, atTime: c_int, result: *mut vec_t) {
    let deltaTime: f32;
    let mut phase: f32;

    match (*tr).trType {
        TR_STATIONARY | TR_INTERPOLATE => {
            VectorClear(result);
        }
        TR_LINEAR => {
            VectorCopy((*tr).trDelta.as_ptr(), result);
        }
        TR_SINE => {
            deltaTime = atTime.wrapping_sub((*tr).trTime) as f32 / (*tr).trDuration as f32;
            phase = (deltaTime as f64 * M_PI * 2.0).cos() as f32; // derivative of sin = cos
            phase = (phase as f64 * 0.5) as f32;
            VectorScale((*tr).trDelta.as_ptr(), phase, result);
        }
        TR_LINEAR_STOP => {
            if atTime > (*tr).trTime.wrapping_add((*tr).trDuration) {
                VectorClear(result);
                return;
            }
            VectorCopy((*tr).trDelta.as_ptr(), result);
        }
        TR_GRAVITY => {
            deltaTime = (atTime.wrapping_sub((*tr).trTime) as f64 * 0.001) as f32; // milliseconds to seconds
            VectorCopy((*tr).trDelta.as_ptr(), result);
            *result.add(2) -= DEFAULT_GRAVITY as f32 * deltaTime; // FIXME: local gravity...
        }
        _ => {
            Com_Error(ERR_DROP as c_int, c"BG_EvaluateTrajectoryDelta: unknown trType: %i".as_ptr(), (*tr).trTime);
        }
    }
}

/// The C's `char *eventnames[]`, indexed by entity_event_t
const EVENTNAMES_LEN: usize = 76;

#[cfg_attr(not(feature = "test-api"), no_mangle)]
pub static mut eventnames: [*mut c_char; EVENTNAMES_LEN] = [
    S(c"EV_NONE"),
    S(c"EV_FOOTSTEP"),
    S(c"EV_FOOTSTEP_METAL"),
    S(c"EV_FOOTSPLASH"),
    S(c"EV_FOOTWADE"),
    S(c"EV_SWIM"),
    S(c"EV_STEP_4"),
    S(c"EV_STEP_8"),
    S(c"EV_STEP_12"),
    S(c"EV_STEP_16"),
    S(c"EV_FALL_SHORT"),
    S(c"EV_FALL_MEDIUM"),
    S(c"EV_FALL_FAR"),
    S(c"EV_JUMP_PAD"), // boing sound at origin", jump sound on player
    S(c"EV_JUMP"),
    S(c"EV_WATER_TOUCH"), // foot touches
    S(c"EV_WATER_LEAVE"), // foot leaves
    S(c"EV_WATER_UNDER"), // head touches
    S(c"EV_WATER_CLEAR"), // head leaves
    S(c"EV_ITEM_PICKUP"),        // normal item pickups are predictable
    S(c"EV_GLOBAL_ITEM_PICKUP"), // powerup / team sounds are broadcast to everyone
    S(c"EV_NOAMMO"),
    S(c"EV_CHANGE_WEAPON"),
    S(c"EV_FIRE_WEAPON"),
    S(c"EV_USE_ITEM0"),
    S(c"EV_USE_ITEM1"),
    S(c"EV_USE_ITEM2"),
    S(c"EV_USE_ITEM3"),
    S(c"EV_USE_ITEM4"),
    S(c"EV_USE_ITEM5"),
    S(c"EV_USE_ITEM6"),
    S(c"EV_USE_ITEM7"),
    S(c"EV_USE_ITEM8"),
    S(c"EV_USE_ITEM9"),
    S(c"EV_USE_ITEM10"),
    S(c"EV_USE_ITEM11"),
    S(c"EV_USE_ITEM12"),
    S(c"EV_USE_ITEM13"),
    S(c"EV_USE_ITEM14"),
    S(c"EV_USE_ITEM15"),
    S(c"EV_ITEM_RESPAWN"),
    S(c"EV_ITEM_POP"),
    S(c"EV_PLAYER_TELEPORT_IN"),
    S(c"EV_PLAYER_TELEPORT_OUT"),
    S(c"EV_GRENADE_BOUNCE"), // eventParm will be the soundindex
    S(c"EV_GENERAL_SOUND"),
    S(c"EV_GLOBAL_SOUND"), // no attenuation
    S(c"EV_GLOBAL_TEAM_SOUND"),
    S(c"EV_BULLET_HIT_FLESH"),
    S(c"EV_BULLET_HIT_WALL"),
    S(c"EV_MISSILE_HIT"),
    S(c"EV_MISSILE_MISS"),
    S(c"EV_MISSILE_MISS_METAL"),
    S(c"EV_RAILTRAIL"),
    S(c"EV_SHOTGUN"),
    S(c"EV_BULLET"), // otherEntity is the shooter
    S(c"EV_PAIN"),
    S(c"EV_DEATH1"),
    S(c"EV_DEATH2"),
    S(c"EV_DEATH3"),
    S(c"EV_OBITUARY"),
    S(c"EV_POWERUP_QUAD"),
    S(c"EV_POWERUP_BATTLESUIT"),
    S(c"EV_POWERUP_REGEN"),
    S(c"EV_GIB_PLAYER"), // gib a previously living player
    S(c"EV_SCOREPLUM"),  // score plum
    //#ifdef MISSIONPACK
    S(c"EV_PROXIMITY_MINE_STICK"),
    S(c"EV_PROXIMITY_MINE_TRIGGER"),
    S(c"EV_KAMIKAZE"),       // kamikaze explodes
    S(c"EV_OBELISKEXPLODE"), // obelisk explodes
    S(c"EV_INVUL_IMPACT"),   // invulnerability sphere impact
    S(c"EV_JUICED"),         // invulnerability juiced effect
    S(c"EV_LIGHTNINGBOLT"),  // lightning bolt bounced of invulnerability sphere
    //#endif
    S(c"EV_DEBUG_LINE"),
    S(c"EV_STOPLOOPINGSOUND"),
    S(c"EV_TAUNT"),
];

/*
===============
BG_AddPredictableEventToPlayerstate

Handles the sequence numbers
===============
*/

#[cfg_attr(not(feature = "test-api"), no_mangle)]
pub unsafe extern "C" fn BG_AddPredictableEventToPlayerstate(newEvent: c_int, eventParm: c_int, ps: *mut playerState_t) {
    // (#ifdef _DEBUG: the "showevents" printout, not built)
    (*ps).events[((*ps).eventSequence & (MAX_PS_EVENTS - 1)) as usize] = newEvent;
    (*ps).eventParms[((*ps).eventSequence & (MAX_PS_EVENTS - 1)) as usize] = eventParm;
    (*ps).eventSequence = (*ps).eventSequence.wrapping_add(1);
}

/*
========================
BG_TouchJumpPad
========================
*/
#[cfg_attr(not(feature = "test-api"), no_mangle)]
pub unsafe extern "C" fn BG_TouchJumpPad(ps: *mut playerState_t, jumppad: *mut entityState_t) {
    let mut angles: vec3_t = [0.0; 3];
    let p: f32;
    let effectNum: c_int;

    // spectators don't use jump pads
    if (*ps).pm_type != PM_NORMAL {
        return;
    }

    // flying characters don't hit bounce pads
    if (*ps).powerups[PW_FLIGHT as usize] != 0 {
        return;
    }

    // if we didn't hit this same jumppad the previous frame
    // then don't play the event sound again if we are in a fat trigger
    if (*ps).jumppad_ent != (*jumppad).number {
        vectoangles((*jumppad).origin2.as_ptr(), angles.as_mut_ptr());
        p = (AngleNormalize180(angles[PITCH]) as f64).abs() as f32;
        if p < 45.0 {
            effectNum = 0;
        } else {
            effectNum = 1;
        }
        BG_AddPredictableEventToPlayerstate(EV_JUMP_PAD, effectNum, ps);
    }
    // remember hitting this jumppad this frame
    (*ps).jumppad_ent = (*jumppad).number;
    (*ps).jumppad_frame = (*ps).pmove_framecount;
    // give the player the velocity from the jumppad
    VectorCopy((*jumppad).origin2.as_ptr(), (*ps).velocity.as_mut_ptr());
}

/*
========================
BG_PlayerStateToEntityState

This is done after each set of usercmd_t on the server,
and after local prediction on the client
========================
*/
#[cfg_attr(not(feature = "test-api"), no_mangle)]
pub unsafe extern "C" fn BG_PlayerStateToEntityState(ps: *mut playerState_t, s: *mut entityState_t, snap: qboolean) {
    let mut i: c_int;

    if (*ps).pm_type == PM_INTERMISSION || (*ps).pm_type == PM_SPECTATOR {
        (*s).eType = ET_INVISIBLE;
    } else if (*ps).stats[STAT_HEALTH as usize] <= GIB_HEALTH {
        (*s).eType = ET_INVISIBLE;
    } else {
        (*s).eType = ET_PLAYER;
    }

    (*s).number = (*ps).clientNum;

    (*s).pos.trType = TR_INTERPOLATE;
    VectorCopy((*ps).origin.as_ptr(), (*s).pos.trBase.as_mut_ptr());
    if snap != 0 {
        SnapVector((*s).pos.trBase.as_mut_ptr());
    }
    // set the trDelta for flag direction
    VectorCopy((*ps).velocity.as_ptr(), (*s).pos.trDelta.as_mut_ptr());

    (*s).apos.trType = TR_INTERPOLATE;
    VectorCopy((*ps).viewangles.as_ptr(), (*s).apos.trBase.as_mut_ptr());
    if snap != 0 {
        SnapVector((*s).apos.trBase.as_mut_ptr());
    }

    (*s).angles2[YAW] = (*ps).movementDir as f32;
    (*s).legsAnim = (*ps).legsAnim;
    (*s).torsoAnim = (*ps).torsoAnim;
    (*s).clientNum = (*ps).clientNum; // ET_PLAYER looks here instead of at number
                                      // so corpses can also reference the proper config
    (*s).eFlags = (*ps).eFlags;
    if (*ps).stats[STAT_HEALTH as usize] <= 0 {
        (*s).eFlags |= EF_DEAD;
    } else {
        (*s).eFlags &= !EF_DEAD;
    }

    if (*ps).externalEvent != 0 {
        (*s).event = (*ps).externalEvent;
        (*s).eventParm = (*ps).externalEventParm;
    } else if (*ps).entityEventSequence < (*ps).eventSequence {
        let seq: c_int;

        if (*ps).entityEventSequence < (*ps).eventSequence.wrapping_sub(MAX_PS_EVENTS) {
            (*ps).entityEventSequence = (*ps).eventSequence.wrapping_sub(MAX_PS_EVENTS);
        }
        seq = (*ps).entityEventSequence & (MAX_PS_EVENTS - 1);
        (*s).event = (*ps).events[seq as usize] | (((*ps).entityEventSequence & 3) << 8);
        (*s).eventParm = (*ps).eventParms[seq as usize];
        (*ps).entityEventSequence = (*ps).entityEventSequence.wrapping_add(1);
    }

    (*s).weapon = (*ps).weapon;
    (*s).groundEntityNum = (*ps).groundEntityNum;

    (*s).powerups = 0;
    i = 0;
    while i < MAX_POWERUPS {
        if (*ps).powerups[i as usize] != 0 {
            (*s).powerups |= 1 << i;
        }
        i += 1;
    }

    (*s).loopSound = (*ps).loopSound;
    (*s).generic1 = (*ps).generic1;
}

/*
========================
BG_PlayerStateToEntityStateExtraPolate

This is done after each set of usercmd_t on the server,
and after local prediction on the client
========================
*/
#[cfg_attr(not(feature = "test-api"), no_mangle)]
pub unsafe extern "C" fn BG_PlayerStateToEntityStateExtraPolate(ps: *mut playerState_t, s: *mut entityState_t, time: c_int, snap: qboolean) {
    let mut i: c_int;

    if (*ps).pm_type == PM_INTERMISSION || (*ps).pm_type == PM_SPECTATOR {
        (*s).eType = ET_INVISIBLE;
    } else if (*ps).stats[STAT_HEALTH as usize] <= GIB_HEALTH {
        (*s).eType = ET_INVISIBLE;
    } else {
        (*s).eType = ET_PLAYER;
    }

    (*s).number = (*ps).clientNum;

    (*s).pos.trType = TR_LINEAR_STOP;
    VectorCopy((*ps).origin.as_ptr(), (*s).pos.trBase.as_mut_ptr());
    if snap != 0 {
        SnapVector((*s).pos.trBase.as_mut_ptr());
    }
    // set the trDelta for flag direction and linear prediction
    VectorCopy((*ps).velocity.as_ptr(), (*s).pos.trDelta.as_mut_ptr());
    // set the time for linear prediction
    (*s).pos.trTime = time;
    // set maximum extra polation time
    (*s).pos.trDuration = 50; // 1000 / sv_fps (default = 20)

    (*s).apos.trType = TR_INTERPOLATE;
    VectorCopy((*ps).viewangles.as_ptr(), (*s).apos.trBase.as_mut_ptr());
    if snap != 0 {
        SnapVector((*s).apos.trBase.as_mut_ptr());
    }

    (*s).angles2[YAW] = (*ps).movementDir as f32;
    (*s).legsAnim = (*ps).legsAnim;
    (*s).torsoAnim = (*ps).torsoAnim;
    (*s).clientNum = (*ps).clientNum; // ET_PLAYER looks here instead of at number
                                      // so corpses can also reference the proper config
    (*s).eFlags = (*ps).eFlags;
    if (*ps).stats[STAT_HEALTH as usize] <= 0 {
        (*s).eFlags |= EF_DEAD;
    } else {
        (*s).eFlags &= !EF_DEAD;
    }

    if (*ps).externalEvent != 0 {
        (*s).event = (*ps).externalEvent;
        (*s).eventParm = (*ps).externalEventParm;
    } else if (*ps).entityEventSequence < (*ps).eventSequence {
        let seq: c_int;

        if (*ps).entityEventSequence < (*ps).eventSequence.wrapping_sub(MAX_PS_EVENTS) {
            (*ps).entityEventSequence = (*ps).eventSequence.wrapping_sub(MAX_PS_EVENTS);
        }
        seq = (*ps).entityEventSequence & (MAX_PS_EVENTS - 1);
        (*s).event = (*ps).events[seq as usize] | (((*ps).entityEventSequence & 3) << 8);
        (*s).eventParm = (*ps).eventParms[seq as usize];
        (*ps).entityEventSequence = (*ps).entityEventSequence.wrapping_add(1);
    }

    (*s).weapon = (*ps).weapon;
    (*s).groundEntityNum = (*ps).groundEntityNum;

    (*s).powerups = 0;
    i = 0;
    while i < MAX_POWERUPS {
        if (*ps).powerups[i as usize] != 0 {
            (*s).powerups |= 1 << i;
        }
        i += 1;
    }

    (*s).loopSound = (*ps).loopSound;
    (*s).generic1 = (*ps).generic1;
}
