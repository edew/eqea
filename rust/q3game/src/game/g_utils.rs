//! g_utils.c: misc utility functions for game module: the shader remaps,
//! the model and sound configstring indexes, finding and picking entities
//! by a string field, firing targets, allocating and freeing entities,
//! temporary and event entities, the kill box, events, G_SetOrigin and
//! DebugLine.
//!
//! Found in the C:
//! - AddRemap copies the shader names with strcpy into 64-byte fields, so
//!   a name of 64 characters or more (an entity's targetShaderName /
//!   targetShaderNewName is only bounded by the entity token size) runs
//!   over the field. Here the names are cut to 63 characters.
//! - G_Spawn, when level.num_entities is already MAX_GENTITIES (never, as
//!   G_Spawn stops at ENTITYNUM_MAX_NORMAL), would hand out the entity
//!   past the end of g_entities. Here that is the same G_Error as at
//!   ENTITYNUM_MAX_NORMAL.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct shaderRemap_t {
    pub oldShader: [c_char; MAX_QPATH as usize],
    pub newShader: [c_char; MAX_QPATH as usize],
    pub timeOffset: f32,
}

pub const MAX_SHADER_REMAPS: usize = 128;

/// strcpy into a MAX_QPATH field, cut at MAX_QPATH-1 characters (the C
/// runs over the field; see the module doc).
fn remap_strcpy(dest: &mut [c_char; MAX_QPATH as usize], src: &CStr) {
    Q_strncpyz(dest, src);
}

pub fn AddRemap(oldShader: &CStr, newShader: &CStr, timeOffset: f32, g: &mut Game) {
    for r in g.remappedShaders.iter_mut() {
        if Q_stricmp(oldShader, &cstr(&r.oldShader)) == 0 {
            // found it, just update this one
            remap_strcpy(&mut r.newShader, newShader);
            r.timeOffset = timeOffset;
            return;
        }
    }
    if g.remappedShaders.len() < MAX_SHADER_REMAPS {
        let mut r =
            shaderRemap_t { oldShader: [0; MAX_QPATH as usize], newShader: [0; MAX_QPATH as usize], timeOffset };
        remap_strcpy(&mut r.newShader, newShader);
        remap_strcpy(&mut r.oldShader, oldShader);
        g.remappedShaders.push(r);
    }
}

/// The configstring (the C's static buffer: a CString)
pub fn BuildShaderStateConfig(g: &mut Game) -> CString {
    let mut buff = [0 as c_char; MAX_STRING_CHARS as usize * 4];
    let mut out = [0 as c_char; (MAX_QPATH as usize * 2) + 5];

    for r in g.remappedShaders.iter() {
        com_sprintf!(&mut out, c"%s=%s:%5.2f@", r.oldShader, r.newShader, r.timeOffset as f64);
        Q_strcat(&mut buff, &cstr(&out));
    }
    cstr(&buff).to_owned()
}

/*
=========================================================================

model / sound configstring indexes

=========================================================================
*/

/*
================
G_FindConfigstringIndex

================
*/
/// `name` NULL (None) or "" is index 0
pub fn G_FindConfigstringIndex(name: Option<&CStr>, start: c_int, max: c_int, create: qboolean) -> c_int {
    let mut s = [0 as c_char; MAX_STRING_CHARS as usize];

    let name = match name {
        Some(n) if !n.to_bytes().is_empty() => n,
        _ => return 0,
    };

    let mut i: c_int = 1;
    while i < max {
        trap_GetConfigstring(start + i, &mut s);
        if s[0] == 0 {
            break;
        }
        if cstr(&s) == name {
            return i;
        }
        i += 1;
    }

    if create == 0 {
        return 0;
    }

    if i == max {
        g_error!(c"G_FindConfigstringIndex: overflow");
    }

    trap_SetConfigstring(start + i, name);

    i
}

/// A `&CStr`, or an entity's `Option<&CStr>` field (NULL is 0)
pub fn G_ModelIndex<'a>(name: impl Into<Option<&'a CStr>>) -> c_int {
    G_FindConfigstringIndex(name.into(), CS_MODELS as c_int, MAX_MODELS as c_int, qtrue)
}

pub fn G_SoundIndex<'a>(name: impl Into<Option<&'a CStr>>) -> c_int {
    G_FindConfigstringIndex(name.into(), CS_SOUNDS as c_int, MAX_SOUNDS as c_int, qtrue)
}

//=====================================================================

/*
================
G_TeamCommand

Broadcasts a command to only a specific team
================
*/
pub fn G_TeamCommand(team: team_t, cmd: &CStr, g: &mut Game) {
    let mut i: c_int = 0;
    while i < g.level.maxclients {
        let cl = &g.clients[i as usize];
        if cl.pers.connected == CON_CONNECTED {
            if cl.sess.sessionTeam == team {
                trap_SendServerCommand(i, &va!(c"%s", cmd));
            }
        }
        i += 1;
    }
}

/*
=============
G_Find

Searches all active entities for the next one that holds
the matching string at fieldofs (use the FOFS() macro) in the structure.

Searches beginning at the entity after from, or the beginning if NULL
NULL will be returned if the end of the list is reached.

=============
*/
/// FOFS(field): which string field of the entity G_Find compares
pub type Fofs = fn(&gentity_t) -> Option<&'static CStr>;

/// `from` NULL (None) starts at the first entity; the next match, or None.
/// Callers loop `while let Some(e) = G_Find(from, |e| e.classname, c"...", g)`.
pub fn G_Find(from: Option<EntNum>, field: Fofs, match_: &CStr, g: &Game) -> Option<EntNum> {
    let mut from = match from {
        None => 0,
        Some(f) => f + 1,
    };

    let end = g.level.num_entities as usize;
    while from < end {
        if g.ents[from].inuse == 0 {
            from += 1;
            continue;
        }
        let Some(s) = field(&g.ents[from]) else {
            from += 1;
            continue;
        };
        if Q_stricmp(s, match_) == 0 {
            return Some(from);
        }
        from += 1;
    }

    None
}

/*
=============
G_PickTarget

Selects a random entity from among the targets
=============
*/
const MAXCHOICES: usize = 32;

pub fn G_PickTarget(targetname: Option<&CStr>, g: &mut Game) -> Option<EntNum> {
    let mut ent: Option<EntNum> = None;
    let mut num_choices: c_int = 0;
    let mut choice: [EntNum; MAXCHOICES] = [0; MAXCHOICES];

    let Some(targetname) = targetname else {
        g_printf!(c"G_PickTarget called with NULL targetname\n");
        return None;
    };

    loop {
        ent = G_Find(ent, |e| e.targetname, targetname, g);
        let Some(e) = ent else {
            break;
        };
        choice[num_choices as usize] = e;
        num_choices += 1;
        if num_choices == MAXCHOICES as c_int {
            break;
        }
    }

    if num_choices == 0 {
        g_printf!(c"G_PickTarget: target %s not found\n", targetname);
        return None;
    }

    Some(choice[(rand() % num_choices) as usize])
}

/*
==============================
G_UseTargets

"activator" should be set to the entity that initiated the firing.

Search for (string)targetname in all entities that
match (string)self.target and call their .use function

==============================
*/
pub fn G_UseTargets(ent: EntNum, activator: Option<EntNum>, g: &mut Game) {
    if let (Some(name), Some(new_name)) = (g.ents[ent].targetShaderName, g.ents[ent].targetShaderNewName) {
        let f: f32 = g.level.time as f32 * 0.001;
        AddRemap(name, new_name, f, g);
        trap_SetConfigstring(CS_SHADERSTATE as c_int, BuildShaderStateConfig(g).as_c_str());
    }

    let Some(target) = g.ents[ent].target else {
        return;
    };

    let mut t: Option<EntNum> = None;
    loop {
        t = G_Find(t, |e| e.targetname, target, g);
        let Some(tn) = t else {
            break;
        };
        if tn == ent {
            g_printf!(c"WARNING: Entity used itself.\n");
        } else if let Some(use_) = g.ents[tn].use_ {
            use_(tn, ent, activator, g);
        }
        if g.ents[ent].inuse == 0 {
            g_printf!(c"entity was removed while using targets\n");
            return;
        }
    }
}

/*
=============
VectorToString

This is just a convenience function
for printing vectors
=============
*/

/// "(x y z)" (the C's ring of 8 static buffers: a CString)
pub fn vtos(v: &vec3_t) -> CString {
    va!(c"(%i %i %i)", c_ftoi(v[0]), c_ftoi(v[1]), c_ftoi(v[2]))
}

/*
===============
G_SetMovedir

The editor only specifies a single value for angles (yaw),
but we have special constants to generate an up or down direction.
Angles will be cleared, because it is being used to represent a direction
instead of an orientation.
===============
*/
pub fn G_SetMovedir(angles: &mut vec3_t, movedir: &mut vec3_t) {
    static VEC_UP: vec3_t = [0.0, -1.0, 0.0];
    static MOVEDIR_UP: vec3_t = [0.0, 0.0, 1.0];
    static VEC_DOWN: vec3_t = [0.0, -2.0, 0.0];
    static MOVEDIR_DOWN: vec3_t = [0.0, 0.0, -1.0];

    if VectorCompare(angles, &VEC_UP) {
        VectorCopy(&MOVEDIR_UP, movedir);
    } else if VectorCompare(angles, &VEC_DOWN) {
        VectorCopy(&MOVEDIR_DOWN, movedir);
    } else {
        AngleVectors(angles, Some(movedir), None, None);
    }
    VectorClear(angles);
}

pub fn vectoyaw(vec: &vec3_t) -> f32 {
    let mut yaw: f32;

    if vec[YAW] == 0.0 && vec[PITCH] == 0.0 {
        yaw = 0.0;
    } else {
        if vec[PITCH] != 0.0 {
            yaw = atan2(vec[YAW], vec[PITCH]) * 180.0 / M_PI as f32;
        } else if vec[YAW] > 0.0 {
            yaw = 90.0;
        } else {
            yaw = 270.0;
        }
        if yaw < 0.0 {
            yaw += 360.0;
        }
    }

    yaw
}

pub fn G_InitGentity(e: EntNum, g: &mut Game) {
    let ent = &mut g.ents[e];
    ent.inuse = qtrue;
    ent.classname = Some(c"noclass");
    ent.s.number = e as c_int;
    ent.r.ownerNum = ENTITYNUM_NONE;
}

/*
=================
G_Spawn

Either finds a free entity, or allocates a new one.

  The slots from 0 to MAX_CLIENTS-1 are always reserved for clients, and will
never be used by anything else.

Try to avoid reusing an entity that was recently freed, because it
can cause the client to think the entity morphed into something else
instead of being removed and recreated, which can cause interpolated
angles and bad trails.
=================
*/
/// The new entity's number (never NULL: G_Error when out of entities)
pub fn G_Spawn(g: &mut Game) -> EntNum {
    let mut i: c_int;
    let mut e: EntNum;

    e = 0; // shut up warning
    i = 0; // shut up warning
    let mut force: c_int = 0;
    while force < 2 {
        // if we go through all entities and can't find one to free,
        // override the normal minimum times before use
        e = MAX_CLIENTS as usize;
        i = MAX_CLIENTS as c_int;
        while i < g.level.num_entities {
            if g.ents[e].inuse != 0 {
                i += 1;
                e += 1;
                continue;
            }

            // the first couple seconds of server time can involve a lot of
            // freeing and allocating, so relax the replacement policy
            if force == 0
                && g.ents[e].freetime > g.level.startTime.wrapping_add(2000)
                && g.level.time.wrapping_sub(g.ents[e].freetime) < 1000
            {
                i += 1;
                e += 1;
                continue;
            }

            // reuse this slot
            G_InitGentity(e, g);
            return e;
        }
        if i != MAX_GENTITIES as c_int {
            break;
        }
        force += 1;
    }
    // the C goes on past the end of g_entities here when num_entities was
    // MAX_GENTITIES (see the module doc)
    if i == ENTITYNUM_MAX_NORMAL as c_int || i >= MAX_GENTITIES as c_int {
        i = 0;
        while i < MAX_GENTITIES as c_int {
            g_printf!(c"%4i: %s\n", i, g.ents[i as usize].classname.unwrap_or(c"(null)"));
            i += 1;
        }
        g_error!(c"G_Spawn: no free entities");
    }

    // open up a new slot
    g.level.num_entities += 1;

    // let the server system know that there are more entities
    trap_LocateGameData(g);

    G_InitGentity(e, g);
    e
}

/*
=================
G_EntitiesFree
=================
*/
#[cfg_attr(not(missionpack), allow(dead_code))] // MISSIONPACK code uses it
pub fn G_EntitiesFree(g: &Game) -> qboolean {
    let mut e = MAX_CLIENTS as usize;
    let mut i: c_int = MAX_CLIENTS as c_int;
    while i < g.level.num_entities {
        if g.ents[e].inuse != 0 {
            i += 1;
            e += 1;
            continue;
        }
        // slot available
        return qtrue;
    }
    qfalse
}

/*
=================
G_FreeEntity

Marks the entity as free
=================
*/
pub fn G_FreeEntity(ed: EntNum, g: &mut Game) {
    trap_UnlinkEntity(&mut g.ents[ed]); // unlink from world

    if g.ents[ed].neverFree != 0 {
        return;
    }

    let time = g.level.time;
    let e = &mut g.ents[ed];
    *e = q3zero::zeroed();
    e.classname = Some(c"freed");
    e.freetime = time;
    e.inuse = qfalse;
}

/*
=================
G_TempEntity

Spawns an event entity that will be auto-removed
The origin will be snapped to save net bandwidth, so care
must be taken if the origin is right on a surface (snap towards start vector first)
=================
*/
pub fn G_TempEntity(origin: &vec3_t, event: c_int, g: &mut Game) -> EntNum {
    let mut snapped: vec3_t = [0.0; 3];

    let e = G_Spawn(g);
    let time = g.level.time;
    let ent = &mut g.ents[e];
    ent.s.eType = (ET_EVENTS as c_int).wrapping_add(event);

    ent.classname = Some(c"tempEntity");
    ent.eventTime = time;
    ent.freeAfterEvent = qtrue;

    VectorCopy(origin, &mut snapped);
    SnapVector(&mut snapped); // save network bandwidth
    G_SetOrigin(e, &snapped, g);

    // find cluster for PVS
    trap_LinkEntity(&mut g.ents[e]);

    e
}

/*
==============================================================================

Kill box

==============================================================================
*/

/*
=================
G_KillBox

Kills all entities that would touch the proposed new positioning
of ent.  Ent should be unlinked before calling this!
=================
*/
pub fn G_KillBox(ent: EntNum, g: &mut Game) {
    let mut touch = [0 as c_int; MAX_GENTITIES as usize];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];

    let client = g.ents[ent].client.n();
    VectorAdd(&g.clients[client].ps.origin, &g.ents[ent].r.mins, &mut mins);
    VectorAdd(&g.clients[client].ps.origin, &g.ents[ent].r.maxs, &mut maxs);
    let num = trap_EntitiesInBox(&mins, &maxs, &mut touch, g);

    let mut i: c_int = 0;
    while i < num {
        let hit = touch[i as usize] as usize;
        i += 1;
        if g.ents[hit].client.is_none() {
            continue;
        }

        // nail it
        G_Damage(hit, Some(ent), Some(ent), None, None, 100000, DAMAGE_NO_PROTECTION, MOD_TELEFRAG as c_int, g);
    }
}

//==============================================================================

/*
===============
G_AddPredictableEvent

Use for non-pmove events that would also be predicted on the
client side: jumppads and item pickups
Adds an event+parm and twiddles the event counter
===============
*/
pub fn G_AddPredictableEvent(ent: EntNum, event: c_int, eventParm: c_int, g: &mut Game) {
    let Some(client) = g.ents[ent].client.get() else {
        return;
    };
    BG_AddPredictableEventToPlayerstate(event, eventParm, &mut g.clients[client].ps);
}

/*
===============
G_AddEvent

Adds an event+parm and twiddles the event counter
===============
*/
pub fn G_AddEvent(ent: EntNum, event: c_int, eventParm: c_int, g: &mut Game) {
    let mut bits: c_int;

    if event == 0 {
        g_printf!(c"G_AddEvent: zero event added for entity %i\n", g.ents[ent].s.number);
        return;
    }

    // clients need to add the event in playerState_t instead of entityState_t
    if let Some(cl) = g.ents[ent].client.get() {
        let cl = &mut g.clients[cl];
        bits = cl.ps.externalEvent & EV_EVENT_BITS;
        bits = (bits + EV_EVENT_BIT1) & EV_EVENT_BITS;
        cl.ps.externalEvent = event | bits;
        cl.ps.externalEventParm = eventParm;
        cl.ps.externalEventTime = g.level.time;
    } else {
        let e = &mut g.ents[ent];
        bits = e.s.event & EV_EVENT_BITS;
        bits = (bits + EV_EVENT_BIT1) & EV_EVENT_BITS;
        e.s.event = event | bits;
        e.s.eventParm = eventParm;
    }
    g.ents[ent].eventTime = g.level.time;
}

/*
=============
G_Sound
=============
*/
pub fn G_Sound(ent: EntNum, _channel: c_int, soundIndex: c_int, g: &mut Game) {
    let origin = g.ents[ent].r.currentOrigin;
    let te = G_TempEntity(&origin, EV_GENERAL_SOUND as c_int, g);
    g.ents[te].s.eventParm = soundIndex;
}

//==============================================================================

/*
================
G_SetOrigin

Sets the pos trajectory for a fixed position
================
*/
/// `origin` is a copy where the C passed one of the entity's own vectors
pub fn G_SetOrigin(ent: EntNum, origin: &vec3_t, g: &mut Game) {
    let e = &mut g.ents[ent];
    VectorCopy(origin, &mut e.s.pos.trBase);
    e.s.pos.trType = TR_STATIONARY;
    e.s.pos.trTime = 0;
    e.s.pos.trDuration = 0;
    VectorClear(&mut e.s.pos.trDelta);

    VectorCopy(origin, &mut e.r.currentOrigin);
}
