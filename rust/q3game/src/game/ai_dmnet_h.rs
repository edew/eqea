//! ai_dmnet.h: generated from code/game/ai_dmnet.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's; rust/q3ref-game checks
//! them against the C. C enums are `c_int` constants. The functions it declares are defined by
//! the module's own ports of the C files. Where baseq3 and missionpack differ, the items
//! carry `#[cfg(missionpack)]`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const MAX_NODESWITCHES: i32 = 50;
// AIEnter_*, AINode_*, BotResetNodeSwitches and BotDumpNodeSwitches: ported
// (ai_dmnet.rs).
