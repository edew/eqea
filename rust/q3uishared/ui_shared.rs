//! ui_shared.c: the missionpack menu framework (menu scripts parsed into
//! menuDef_t/itemDef_t, painted and driven through the displayContextDef_t
//! callbacks `DC`). Compiled into both missionpack modules: the cgame
//! (q3cgame-mp, as `cgame::ui_shared`) and the ui (q3ui-mp, as
//! `ui_shared` at the crate root), which include this file with #[path].
//! The includer provides, through `use super::*`: q_shared.h and
//! ui_shared.h/menudef.h/keycodes.h (the bindgen modules next to this
//! file), the q_shared.c functions (Q_stricmp, Q_strncpyz, Com_sprintf, va,
//! COM_ParseExt, ...), Com_Printf, and the trap_* syscalls ui_shared.c
//! calls (trap_PC_ReadToken, trap_PC_SourceFileAndLine, trap_Cvar_SetValue,
//! trap_Cvar_VariableValue, trap_Cvar_VariableStringBuffer, trap_Key_IsDown,
//! trap_Cmd_ExecuteText, trap_Print).
//!
//! Built as both native C modules built ui_shared.c: MISSIONPACK defined,
//! CGAME not, so the cgame's memory pool is
//! the ui's 1 MB too. id's QVM build of the cgame defines CGAME.
//!
//! It computes in float, as both modules' QVMs do (q3lcc's double is a
//! float): ui_shared.h's SCROLLBAR_SIZE and SLIDER_* are float constants,
//! and sin and cos are the includer's, the engine's traps as the QVMs call
//! them (q3shared's q_math::qvm).
//!
//! The port is written in the parts under ui_shared/ (the C file in four
//! line ranges), included here so that every item is in this one module.
//! The C's statics are one owned state, `UiShared` (part_a), one per
//! includer.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use q3shared::global::Global;
use std::ffi::CStr;

/// `PC_SourceError(handle, fmt, ...)`, a C variadic: formatted at the call
/// site into the C's buffer by PC_SourceError_fmt
macro_rules! pc_source_error {
    ($handle:expr, $($t:tt)*) => {
        PC_SourceError_fmt($handle, q3shared::qvm_cfmt!($($t)*))
    };
}

include!("ui_shared/part_a.rs"); // ui_shared.c lines 1-1298
include!("ui_shared/part_b.rs"); // lines 1299-2907
include!("ui_shared/part_c.rs"); // lines 2908-4307
include!("ui_shared/part_d.rs"); // lines 4308-5785
