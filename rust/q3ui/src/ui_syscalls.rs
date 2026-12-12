//! code/ui/ui_syscalls.c (the q3_ui module is built with the new ui's
//! syscalls file, as id's builds are): the ui module's side of the engine
//! interface. id's module passed each call to the engine's variadic
//! `syscall` as a number and intptr_t arguments; here the engine hands the
//! module its imports, q3shared's UiImports trait (VM_Create, through
//! ENTRY), and every trap_ function calls its method. An import's error is
//! raised (the client's call into the module catches it).
//!
//! Every trap_ function of the C file is here, also those q3_ui does not
//! call (they are in the C module too).
//!
//! The trap_ functions are a typed, safe layer: strings in as `&CStr`,
//! out-buffers as `&mut [c_char]` (their length is the size the engine
//! gets), structs by reference, `bool` for qboolean. The display context (ui_shared_h.rs) takes C-ABI callbacks: those
//! are in `dc`, under the C's trap_ names, which the lockstep test compares.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use std::ffi::CStr;

use q3shared::error::OrRaise;
use q3shared::modules::{Slot, UiImports};

/// The client's imports, from VM_Create on
static IMPORTS: Slot<dyn UiImports> = Slot::new();

/// The engine gives the module its imports (VM_Create, through ENTRY)
pub(crate) fn set_imports(imports: &'static &'static dyn UiImports) {
    IMPORTS.set(imports);
}

#[inline(always)]
fn imports() -> &'static dyn UiImports {
    IMPORTS.get()
}

// ---- turning the module's C-style data into the trap layer's types ----

/// A char array's bytes (for trap_FS_Read/trap_FS_Write)
pub use q3shared::q_shared::with_bytes_mut as cwith_bytes_mut;

q3shared::ui_imports! { q3shared::gen_traps; imports = imports, game = (), lent = lent, park = park; }
