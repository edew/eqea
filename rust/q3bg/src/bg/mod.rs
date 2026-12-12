//! The bg_*.c ports, as one crate: the module files re-exported below.
//! What the including module used to supply (`use super::*`) is imported
//! here.

pub use q3shared::index::Idx;
pub use q3shared::q_math::*;
pub use q3shared::q_shared::*;
pub use q3shared::{c_dtoi, c_ftoi};
pub use std::ffi::{c_char, c_int, c_long, c_short, c_uint, c_void, CStr, CString};

// Com_Error and Com_Printf, formatted as the QVM does, and raised or printed
// through the engine's Console: what the modules' own macros reach through
// their traps (trap_Error raises ERR_DROP, trap_Print prints).
macro_rules! com_error {
    ($level:expr, $($t:tt)*) => {
        q3shared::q_shared::com_error($level, q3shared::qvm_format!($($t)*).to_bytes())
    };
}
macro_rules! com_printf {
    ($($t:tt)*) => {
        q3shared::q_shared::com_printf(&q3shared::qvm_format!($($t)*))
    };
}

pub mod bg_lib;
pub mod bg_local_h;
pub mod bg_misc;
pub mod bg_pmove;
pub mod bg_public_h;
pub mod bg_slidemove;
pub mod q_shared_h;

pub use bg_local_h::*;
pub use bg_misc::*;
pub use bg_pmove::*;
pub use bg_public_h::*;
pub use bg_slidemove::*;
pub use q_shared_h::*;

// Names both q3shared and q_shared.h define: the header's, except the
// vector indexes, which are q3shared's usize.
pub use q3shared::q_math::{vec3_origin, M_PI, PITCH, ROLL, YAW};
pub use q_shared_h::{
    Q_COLOR_ESCAPE,
    BIG_INFO_KEY, BIG_INFO_STRING, BIG_INFO_VALUE, ERR_DROP, ERR_FATAL, MAX_INFO_KEY, MAX_INFO_STRING, MAX_INFO_VALUE,
    MAX_QPATH, MAX_TOKEN_CHARS, NUMVERTEXNORMALS,
};
// the QVM's arithmetic, as the modules compute with it (the engine's traps)
pub use q3shared::q_math::qvm::{
    atan2, cos, sin, vectoangles, AngleDelta, AngleMod, AngleNormalize180, AngleNormalize360, AngleVectors,
    AnglesToAxis, Q_crandom, RotateAroundDirection, RotatePointAroundVector,
};
pub use q3types::surfaceflags_h::*;
