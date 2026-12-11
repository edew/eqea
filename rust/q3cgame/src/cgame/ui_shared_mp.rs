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

#![allow(unsafe_code)]

use super::*;
use q3shared::global::Global;
use q3shared::libc::{memcpy, memset, strchr, strcmp, strcpy, strlen, strncpy, tolower};
use std::ffi::CStr;

// The C's pointer-shaped string functions over q3shared's safe ones (this
// file stays pointer-based, as the C is).

/// the NUL-terminated string at `p`
unsafe fn cs<'a>(p: *const c_char) -> &'a CStr {
    // SAFETY: the callers pass the C's valid NUL-terminated strings
    CStr::from_ptr(p)
}

/// q_shared.c's Q_stricmp, NULL-tolerant as the C is
unsafe fn Q_stricmp(s1: *const c_char, s2: *const c_char) -> c_int {
    if s1.is_null() {
        return if s2.is_null() { 0 } else { -1 };
    } else if s2.is_null() {
        return 1;
    }
    q3shared::q_str::Q_stricmp(cs(s1), cs(s2))
}

/// q_shared.c's Q_strcat(dest, size, src)
unsafe fn Q_strcat(dest: *mut c_char, size: c_int, src: *const c_char) {
    // SAFETY: `dest` is a buffer of `size` chars
    q3shared::q_str::Q_strcat(std::slice::from_raw_parts_mut(dest, size as usize), cs(src))
}

/// q_shared.c's COM_ParseExt(data_p, allowLineBreaks): the token is in the
/// state's comToken; *data_p moves on, to NULL at the end of the text
unsafe fn COM_ParseExt(data_p: *mut *mut c_char, allow_line_breaks: qboolean) -> *mut c_char {
    let mut cursor: Option<&[c_char]> = if (*data_p).is_null() {
        None
    } else {
        // SAFETY: *data_p is a NUL-terminated string
        Some(std::slice::from_raw_parts(*data_p, strlen(*data_p) + 1))
    };
    let token = q3shared::q_str::COM_ParseExt(&mut cursor, allow_line_breaks != qfalse);
    *data_p = match cursor {
        Some(rest) => rest.as_ptr() as *mut c_char,
        None => null_mut(),
    };
    Q_strncpyz(&mut sh().comToken, &token);
    sh().comToken.as_mut_ptr()
}

/// `PC_SourceError(handle, fmt, ...)`, a C variadic: formatted at the call
/// site into the C's buffer by PC_SourceError_fmt
macro_rules! pc_source_error {
    ($handle:expr, $($t:tt)*) => {
        PC_SourceError_fmt($handle, &q3shared::qvm_format!($($t)*))
    };
}

include!("ui_shared_mp/part_a.rs"); // ui_shared.c lines 1-1298
include!("ui_shared_mp/part_b.rs"); // lines 1299-2907
include!("ui_shared_mp/part_c.rs"); // lines 2908-4307
include!("ui_shared_mp/part_d.rs"); // lines 4308-5785
