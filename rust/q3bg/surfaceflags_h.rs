//! surfaceflags.h: the content and surface flags, shared with q3map and the engine.
//!
//! Generated from the C header with bindgen 0.73 (once, then kept here as
//! source), so the layouts are the C's; rust/q3ref-game checks them
//! against the C. C enums are `c_int` constants. The functions it declares
//! are `extern "C"` until their C file is ported: a port removes its
//! functions from the extern block. Where baseq3 and missionpack differ,
//! the items carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const CONTENTS_SOLID: i32 = 1;
pub const CONTENTS_LAVA: i32 = 8;
pub const CONTENTS_SLIME: i32 = 16;
pub const CONTENTS_WATER: i32 = 32;
pub const CONTENTS_FOG: i32 = 64;
pub const CONTENTS_NOTTEAM1: i32 = 128;
pub const CONTENTS_NOTTEAM2: i32 = 256;
pub const CONTENTS_NOBOTCLIP: i32 = 512;
pub const CONTENTS_AREAPORTAL: i32 = 32768;
pub const CONTENTS_PLAYERCLIP: i32 = 65536;
pub const CONTENTS_MONSTERCLIP: i32 = 131072;
pub const CONTENTS_TELEPORTER: i32 = 262144;
pub const CONTENTS_JUMPPAD: i32 = 524288;
pub const CONTENTS_CLUSTERPORTAL: i32 = 1048576;
pub const CONTENTS_DONOTENTER: i32 = 2097152;
pub const CONTENTS_BOTCLIP: i32 = 4194304;
pub const CONTENTS_MOVER: i32 = 8388608;
pub const CONTENTS_ORIGIN: i32 = 16777216;
pub const CONTENTS_BODY: i32 = 33554432;
pub const CONTENTS_CORPSE: i32 = 67108864;
pub const CONTENTS_DETAIL: i32 = 134217728;
pub const CONTENTS_STRUCTURAL: i32 = 268435456;
pub const CONTENTS_TRANSLUCENT: i32 = 536870912;
pub const CONTENTS_TRIGGER: i32 = 1073741824;
pub const CONTENTS_NODROP: i64 = 2147483648;
pub const SURF_NODAMAGE: i32 = 1;
pub const SURF_SLICK: i32 = 2;
pub const SURF_SKY: i32 = 4;
pub const SURF_LADDER: i32 = 8;
pub const SURF_NOIMPACT: i32 = 16;
pub const SURF_NOMARKS: i32 = 32;
pub const SURF_FLESH: i32 = 64;
pub const SURF_NODRAW: i32 = 128;
pub const SURF_HINT: i32 = 256;
pub const SURF_SKIP: i32 = 512;
pub const SURF_NOLIGHTMAP: i32 = 1024;
pub const SURF_POINTLIGHT: i32 = 2048;
pub const SURF_METALSTEPS: i32 = 4096;
pub const SURF_NOSTEPS: i32 = 8192;
pub const SURF_NONSOLID: i32 = 16384;
pub const SURF_LIGHTFILTER: i32 = 32768;
pub const SURF_ALPHASHADOW: i32 = 65536;
pub const SURF_NODLIGHT: i32 = 131072;
pub const SURF_DUST: i32 = 262144;
