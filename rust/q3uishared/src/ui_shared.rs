//! ui_shared.c: the missionpack menu framework (menu scripts parsed into
//! menuDef_t/itemDef_t, painted and driven through the displayContextDef_t
//! callbacks `DC`). Used by both missionpack modules: the cgame
//! (q3cgame-mp) and the ui (q3ui-mp).
//!
//! The host (q3ui-mp's UiState, q3cgame-mp's CgState) owns the state,
//! `UiShared` (the C's statics and *DC's data), and implements `UiHost`
//! (ui_shared_h.rs: the C's `DC` callbacks and the traps ui_shared.c
//! calls). Every function that reaches either takes `dc: &mut dyn UiHost`
//! first and borrows the state through `dc.sh()` (no borrow of it held
//! across a callback, which may re-enter).
//!
//! The C's pointers are indices: a menu is its number in `UiShared::Menus`
//! (`MenuRef`), an item an `ItemRef`, a window a `WinRef`, a pool string a
//! `PStr`; a parse cursor (`char **`) is `&mut Option<&[c_char]>`.
//!
//! Built as both native C modules built ui_shared.c: MISSIONPACK defined,
//! CGAME not, so the cgame's memory pool is
//! the ui's 1 MB too. id's QVM build of the cgame defines CGAME.
//!
//! It computes in float, as both modules' QVMs do (q3lcc's double is a
//! float): ui_shared.h's SCROLLBAR_SIZE and SLIDER_* are float constants,
//! and sin and cos are the engine's traps as the QVMs call them (q3shared's
//! q_math::qvm), atof/atoi bg_lib.c's.
//!
//! The port is written in the parts under ui_shared/ (the C file in four
//! line ranges), included here so that every item is in this one module.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use crate::*;
use q3shared::q_shared::{Q_strcat, Q_stricmp, Q_strncpyz, COM_ParseExt};

/// `PC_SourceError(handle, fmt, ...)`, a C variadic: formatted at the call
/// site into the C's buffer by PC_SourceError_fmt
macro_rules! pc_source_error {
    ($dc:expr, $handle:expr, $($t:tt)*) => {
        PC_SourceError_fmt($dc, $handle, &q3shared::qvm_format!($($t)*))
    };
}

include!("ui_shared/part_a.rs"); // ui_shared.c lines 1-1298
include!("ui_shared/part_b.rs"); // lines 1299-2907
include!("ui_shared/part_c.rs"); // lines 2908-4307
include!("ui_shared/part_d.rs"); // lines 4308-5785
