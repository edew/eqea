//! g_mem.c: the game's allocator, a 256 KB pool handed out front to back
//! in 32-byte steps and reset (G_InitMemory) at every level start. Nothing
//! is ever freed.
//!
//! The pool is its accounting (allocPoint): G_Alloc prints, fails and
//! advances as the C's, and the caller keeps what it allocated itself
//! (G_NewString's strings: [`intern`]; the bot states: a Box; g_bot's info
//! strings: CStrings).
//!
//! Found in the C:
//! - A negative size passes the bound check and moves allocPoint backwards,
//!   and the next block then starts before the pool (undefined). Here only
//!   the count moves; nothing in the game passes a negative size.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const POOLSIZE: c_int = 256 * 1024;

/// G_Alloc's accounting of `size` bytes (g_debugAlloc's print, the
/// G_Error when the pool is full, 32-byte steps); the caller allocates the
/// memory itself (see the module doc).
pub fn G_Alloc(size: c_int, g: &mut Game) {
    if g.cv.g_debugAlloc.integer != 0 {
        g_printf!(
            c"G_Alloc of %i bytes (%i left)\n",
            size,
            POOLSIZE.wrapping_sub(g.allocPoint).wrapping_sub(size.wrapping_add(31) & !31),
        );
    }

    if g.allocPoint.wrapping_add(size) > POOLSIZE {
        g_error!(c"G_Alloc: failed on allocation of %i bytes\n", size); // bk010103 - was %u, but is signed
        return;
    }

    g.allocPoint = g.allocPoint.wrapping_add(size.wrapping_add(31) & !31);
}

/// The strings G_NewString made, each kept once for the life of the
/// process (an entity's `Option<&'static CStr>` fields point at them):
/// bounded by the distinct strings of the maps played.
static INTERNED: std::sync::Mutex<std::collections::BTreeSet<&'static CStr>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// Forgets the strings made so far (the module's globals start over)
pub fn reset() {
    INTERNED.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// `s`, as a string that lives as long as the process
pub fn intern(s: &CStr) -> &'static CStr {
    let mut set = INTERNED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&k) = set.get(s) {
        return k;
    }
    let k: &'static CStr = Box::leak(s.to_owned().into_boxed_c_str());
    set.insert(k);
    k
}

pub fn G_InitMemory(g: &mut Game) {
    g.allocPoint = 0;
}

pub fn Svcmd_GameMem_f(g: &mut Game) {
    g_printf!(c"Game memory status: %i out of %i bytes allocated\n", g.allocPoint, POOLSIZE);
}
