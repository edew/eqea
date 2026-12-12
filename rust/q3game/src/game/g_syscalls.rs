//! g_syscalls.c: the game module's side of the engine interface. id's
//! module passed each call to the engine's variadic `syscall` as a number
//! and intptr_t arguments; here the engine hands the module its imports,
//! q3shared's GameImports trait (VM_Create, through ENTRY), and every
//! trap_ function calls its method. An import's error is raised (the
//! server's call into the module catches it).
//!
//! The trap_ functions are the module's typed, safe interface to the
//! engine: strings in are `&CStr`, out-buffers are slices (their length is
//! the size the C passes), vectors are `&vec3_t`, botlib structures are
//! typed references, qboolean is `bool`, and trap_Trace and
//! trap_GetUsercmd return their result. They are written from the table
//! of q3shared's `game_table` (as the trait and the server's decoding of a
//! QVM's calls are), but for the few below that take the module's entity:
//! it is passed as the `&mut gentity_t` (the server's sharedEntity_t is a
//! copy of its `s` and `r`). The ones that take `g` last lend the
//! entities to the server around the call, or (trap_DropClient and
//! trap_BotUserCommand, which re-enter the module) park it for the nested
//! entry (g_main's `park`).
//!
//! Found in the C: trap_BotMutateGoalFuzzyLogic passes its float `range`
//! to the variadic syscall without PASSFLOAT, so the engine read garbage
//! from an integer register (the botlib does not use the value). Here it
//! is the float.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use q3shared::error::OrRaise;

/// The server's imports, from VM_Create on
static IMPORTS: Slot<dyn GameImports> = Slot::new();

/// The engine gives the module its imports (VM_Create, through ENTRY)
pub(crate) fn set_imports(imports: &'static &'static dyn GameImports) {
    IMPORTS.set(imports);
}

#[inline(always)]
fn imports() -> &'static dyn GameImports {
    IMPORTS.get()
}

/// Runs `f` on the server's part of an entity (its `s` and `r`, which
/// the server's sharedEntity_t is): a copy of them, written back after.
fn with_shared<R>(ent: &mut gentity_t, f: impl FnOnce(&mut sharedEntity_t) -> R) -> R {
    let mut sh = sharedEntity_t { s: ent.s, r: ent.r };
    let out = f(&mut sh);
    ent.s = sh.s;
    ent.r = sh.r;
    out
}


q3shared::game_imports! { q3shared::gen_traps; imports = imports, game = Game, lent = lent, park = park; }

pub fn trap_SetConfigstring<'a>(num: c_int, string: impl Into<Option<&'a CStr>>) {
    imports().trap_SetConfigstring(num, string.into()).or_raise()
}

/// Tells the server how many entities are in use (level.num_entities);
/// g.ents and g.clients are lent to it for the call.
pub fn trap_LocateGameData(g: &mut Game) {
    let num = g.level.num_entities;
    lent(g, || imports().trap_LocateGameData(num)).or_raise()
}

/// NULL (None) is an error (SV_SetBrushModel)
pub fn trap_SetBrushModel<'a>(ent: &mut gentity_t, name: impl Into<Option<&'a CStr>>) {
    let name = name.into();
    with_shared(ent, |sh| imports().trap_SetBrushModel(sh, name)).or_raise()
}

pub fn trap_AdjustAreaPortalState(ent: &gentity_t, open: bool) {
    imports().trap_AdjustAreaPortalState(&sharedEntity_t { s: ent.s, r: ent.r }, open).or_raise()
}

pub fn trap_LinkEntity(ent: &mut gentity_t) {
    with_shared(ent, |sh| imports().trap_LinkEntity(sh)).or_raise()
}

pub fn trap_UnlinkEntity(ent: &mut gentity_t) {
    with_shared(ent, |sh| imports().trap_UnlinkEntity(sh)).or_raise()
}

pub fn trap_EntityContact(mins: &vec3_t, maxs: &vec3_t, ent: &gentity_t) -> bool {
    imports().trap_EntityContact(mins, maxs, &sharedEntity_t { s: ent.s, r: ent.r }).or_raise()
}

/// The botlib rewrites the string in place, up to MAX_MESSAGE_SIZE from where
/// it starts: it works in a buffer of that size, and the result is copied
/// back as far as `string` reaches (the C wrote past the end of a message
/// there)
pub fn trap_BotReplaceSynonyms(string: &mut [c_char], context: c_ulong) {
    assert!(string.contains(&0), "trap_BotReplaceSynonyms: unterminated");
    let mut buf = [0 as c_char; MAX_MESSAGE_SIZE as usize];
    let n = string.len().min(buf.len());
    buf[..n].copy_from_slice(&string[..n]);
    buf[n - 1] = 0;
    imports().trap_BotReplaceSynonyms(&mut buf, context).or_raise();
    string[..n].copy_from_slice(&buf[..n]);
}
