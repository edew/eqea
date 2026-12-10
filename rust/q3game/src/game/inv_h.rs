//! inv.h: generated from code/game/inv.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's. C enums are `c_int` constants. The functions it declares are defined by
//! the module's own ports of the C files. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
// A C header's vocabulary (numbers the data files and protocol use):
// kept whole, used or not.
#![allow(dead_code)]

use super::*;

pub const INVENTORY_NONE: i32 = 0;
pub const INVENTORY_ARMOR: i32 = 1;
pub const INVENTORY_GAUNTLET: i32 = 4;
pub const INVENTORY_SHOTGUN: i32 = 5;
pub const INVENTORY_MACHINEGUN: i32 = 6;
pub const INVENTORY_GRENADELAUNCHER: i32 = 7;
pub const INVENTORY_ROCKETLAUNCHER: i32 = 8;
pub const INVENTORY_LIGHTNING: i32 = 9;
pub const INVENTORY_RAILGUN: i32 = 10;
pub const INVENTORY_PLASMAGUN: i32 = 11;
pub const INVENTORY_BFG10K: i32 = 13;
pub const INVENTORY_GRAPPLINGHOOK: i32 = 14;
pub const INVENTORY_NAILGUN: i32 = 15;
pub const INVENTORY_PROXLAUNCHER: i32 = 16;
pub const INVENTORY_CHAINGUN: i32 = 17;
pub const INVENTORY_SHELLS: i32 = 18;
pub const INVENTORY_BULLETS: i32 = 19;
pub const INVENTORY_GRENADES: i32 = 20;
pub const INVENTORY_CELLS: i32 = 21;
pub const INVENTORY_LIGHTNINGAMMO: i32 = 22;
pub const INVENTORY_ROCKETS: i32 = 23;
pub const INVENTORY_SLUGS: i32 = 24;
pub const INVENTORY_BFGAMMO: i32 = 25;
pub const INVENTORY_NAILS: i32 = 26;
pub const INVENTORY_MINES: i32 = 27;
pub const INVENTORY_BELT: i32 = 28;
pub const INVENTORY_HEALTH: i32 = 29;
pub const INVENTORY_TELEPORTER: i32 = 30;
pub const INVENTORY_MEDKIT: i32 = 31;
pub const INVENTORY_KAMIKAZE: i32 = 32;
pub const INVENTORY_PORTAL: i32 = 33;
pub const INVENTORY_INVULNERABILITY: i32 = 34;
pub const INVENTORY_QUAD: i32 = 35;
pub const INVENTORY_ENVIRONMENTSUIT: i32 = 36;
pub const INVENTORY_HASTE: i32 = 37;
pub const INVENTORY_INVISIBILITY: i32 = 38;
pub const INVENTORY_REGEN: i32 = 39;
pub const INVENTORY_FLIGHT: i32 = 40;
pub const INVENTORY_SCOUT: i32 = 41;
pub const INVENTORY_GUARD: i32 = 42;
pub const INVENTORY_DOUBLER: i32 = 43;
pub const INVENTORY_AMMOREGEN: i32 = 44;
pub const INVENTORY_REDFLAG: i32 = 45;
pub const INVENTORY_BLUEFLAG: i32 = 46;
pub const INVENTORY_NEUTRALFLAG: i32 = 47;
pub const INVENTORY_REDCUBE: i32 = 48;
pub const INVENTORY_BLUECUBE: i32 = 49;
pub const ENEMY_HORIZONTAL_DIST: i32 = 200;
pub const ENEMY_HEIGHT: i32 = 201;
pub const NUM_VISIBLE_ENEMIES: i32 = 202;
pub const NUM_VISIBLE_TEAMMATES: i32 = 203;
pub const MODELINDEX_ARMORSHARD: i32 = 1;
pub const MODELINDEX_ARMORCOMBAT: i32 = 2;
pub const MODELINDEX_ARMORBODY: i32 = 3;
pub const MODELINDEX_HEALTHSMALL: i32 = 4;
pub const MODELINDEX_HEALTH: i32 = 5;
pub const MODELINDEX_HEALTHLARGE: i32 = 6;
pub const MODELINDEX_HEALTHMEGA: i32 = 7;
pub const MODELINDEX_GAUNTLET: i32 = 8;
pub const MODELINDEX_SHOTGUN: i32 = 9;
pub const MODELINDEX_MACHINEGUN: i32 = 10;
pub const MODELINDEX_GRENADELAUNCHER: i32 = 11;
pub const MODELINDEX_ROCKETLAUNCHER: i32 = 12;
pub const MODELINDEX_LIGHTNING: i32 = 13;
pub const MODELINDEX_RAILGUN: i32 = 14;
pub const MODELINDEX_PLASMAGUN: i32 = 15;
pub const MODELINDEX_BFG10K: i32 = 16;
pub const MODELINDEX_GRAPPLINGHOOK: i32 = 17;
pub const MODELINDEX_SHELLS: i32 = 18;
pub const MODELINDEX_BULLETS: i32 = 19;
pub const MODELINDEX_GRENADES: i32 = 20;
pub const MODELINDEX_CELLS: i32 = 21;
pub const MODELINDEX_LIGHTNINGAMMO: i32 = 22;
pub const MODELINDEX_ROCKETS: i32 = 23;
pub const MODELINDEX_SLUGS: i32 = 24;
pub const MODELINDEX_BFGAMMO: i32 = 25;
pub const MODELINDEX_TELEPORTER: i32 = 26;
pub const MODELINDEX_MEDKIT: i32 = 27;
pub const MODELINDEX_QUAD: i32 = 28;
pub const MODELINDEX_ENVIRONMENTSUIT: i32 = 29;
pub const MODELINDEX_HASTE: i32 = 30;
pub const MODELINDEX_INVISIBILITY: i32 = 31;
pub const MODELINDEX_REGEN: i32 = 32;
pub const MODELINDEX_FLIGHT: i32 = 33;
pub const MODELINDEX_REDFLAG: i32 = 34;
pub const MODELINDEX_BLUEFLAG: i32 = 35;
pub const MODELINDEX_KAMIKAZE: i32 = 36;
pub const MODELINDEX_PORTAL: i32 = 37;
pub const MODELINDEX_INVULNERABILITY: i32 = 38;
pub const MODELINDEX_NAILS: i32 = 39;
pub const MODELINDEX_MINES: i32 = 40;
pub const MODELINDEX_BELT: i32 = 41;
pub const MODELINDEX_SCOUT: i32 = 42;
pub const MODELINDEX_GUARD: i32 = 43;
pub const MODELINDEX_DOUBLER: i32 = 44;
pub const MODELINDEX_AMMOREGEN: i32 = 45;
pub const MODELINDEX_NEUTRALFLAG: i32 = 46;
pub const MODELINDEX_REDCUBE: i32 = 47;
pub const MODELINDEX_BLUECUBE: i32 = 48;
pub const MODELINDEX_NAILGUN: i32 = 49;
pub const MODELINDEX_PROXLAUNCHER: i32 = 50;
pub const MODELINDEX_CHAINGUN: i32 = 51;
pub const WEAPONINDEX_GAUNTLET: i32 = 1;
pub const WEAPONINDEX_MACHINEGUN: i32 = 2;
pub const WEAPONINDEX_SHOTGUN: i32 = 3;
pub const WEAPONINDEX_GRENADE_LAUNCHER: i32 = 4;
pub const WEAPONINDEX_ROCKET_LAUNCHER: i32 = 5;
pub const WEAPONINDEX_LIGHTNING: i32 = 6;
pub const WEAPONINDEX_RAILGUN: i32 = 7;
pub const WEAPONINDEX_PLASMAGUN: i32 = 8;
pub const WEAPONINDEX_BFG: i32 = 9;
pub const WEAPONINDEX_GRAPPLING_HOOK: i32 = 10;
pub const WEAPONINDEX_NAILGUN: i32 = 11;
pub const WEAPONINDEX_PROXLAUNCHER: i32 = 12;
pub const WEAPONINDEX_CHAINGUN: i32 = 13;
