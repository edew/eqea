//! g_mem.c: the game's allocator, a 256 KB pool handed out front to back
//! in 32-byte steps and reset (G_InitMemory) at every level start. Nothing
//! is ever freed.
//!
//! Found in the C:
//! - The pool is a char array, so its alignment is whatever the compiler
//!   gives it (GCC gives a large static array 32 bytes on x86-64); here
//!   it is 32 bytes by declaration, so every block (a multiple of 32 bytes
//!   from the start) is aligned for any game struct.
//! - A negative size passes the bound check and moves allocPoint backwards,
//!   and the next block then starts before the pool (undefined). The
//!   pointer is computed the same way (wrapping), so the defined cases are
//!   unchanged; nothing in the game passes a negative size.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const POOLSIZE: c_int = 256 * 1024;

#[repr(C, align(32))]
struct Pool([c_char; POOLSIZE as usize]);

/// The pool's memory: outside Game, as what it hands out (entity strings,
/// bot states) is pointed to from everywhere; used through its address
/// only. Its fill mark is Game's allocPoint.
static memoryPool: Global<Pool> = Global::new(Pool([0; POOLSIZE as usize]));

pub unsafe fn G_Alloc(size: c_int, g: &mut Game) -> *mut c_void {
    let p: *mut c_char;

    if g.cv.g_debugAlloc.integer != 0 {
        g_printf!(
            c!("G_Alloc of %i bytes (%i left)\n"),
            size,
            POOLSIZE.wrapping_sub(g.allocPoint).wrapping_sub(size.wrapping_add(31) & !31),
        );
    }

    if g.allocPoint.wrapping_add(size) > POOLSIZE {
        g_error!(c!("G_Alloc: failed on allocation of %i bytes\n"), size); // bk010103 - was %u, but is signed
        return null_mut();
    }

    p = (memoryPool.as_ptr() as *mut c_char).wrapping_offset(g.allocPoint as isize);

    g.allocPoint = g.allocPoint.wrapping_add(size.wrapping_add(31) & !31);

    p as *mut c_void
}

pub unsafe fn G_InitMemory(g: &mut Game) {
    g.allocPoint = 0;
}

pub unsafe fn Svcmd_GameMem_f(g: &mut Game) {
    g_printf!(c!("Game memory status: %i out of %i bytes allocated\n"), g.allocPoint, POOLSIZE);
}
