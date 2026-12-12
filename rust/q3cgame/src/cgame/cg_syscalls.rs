//! cg_syscalls.c: the cgame module's side of the engine interface. id's
//! module passed each call to the engine's variadic `syscall` as a number
//! and intptr_t arguments; here the engine hands the module its imports,
//! q3shared's CgameImports trait (VM_Create, through ENTRY), and every
//! trap_ function calls its method. An import's error is raised (the
//! client's call into the module catches it).
//!
//! The functions the headers do not declare (trap_RemoveCommand,
//! trap_CM_TempCapsuleModel, trap_CM_CapsuleTrace,
//! trap_CM_TransformedCapsuleTrace, trap_R_AddAdditiveLightToScene,
//! trap_RealTime, trap_R_inPVS) are exported all the same, as the C
//! defines them with external linkage.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use q3shared::error::OrRaise;
use q3shared::modules::{CgameImports, Slot};

/// The client's imports, from VM_Create on
static IMPORTS: Slot<dyn CgameImports> = Slot::new();

/// The engine gives the module its imports (VM_Create, through ENTRY)
pub(crate) fn set_imports(imports: &'static &'static dyn CgameImports) {
    IMPORTS.set(imports);
}

#[inline(always)]
fn imports() -> &'static dyn CgameImports {
    IMPORTS.get()
}

pub use std::ffi::CStr;

q3shared::cgame_imports! { q3shared::gen_traps; imports = imports, game = (), lent = lent, park = park; }
