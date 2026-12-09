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

/// `&g_entities[n]`
#[inline(always)]
pub(crate) unsafe fn g_ent(n: c_int) -> *mut gentity_t {
    (addr_of_mut!(g_entities) as *mut gentity_t).offset(n as isize)
}

/// `ent - g_entities`
#[inline(always)]
pub(crate) unsafe fn ent_num(e: *const gentity_t) -> c_int {
    e.offset_from(addr_of!(g_entities) as *const gentity_t) as c_int
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct shaderRemap_t {
    pub oldShader: [c_char; MAX_QPATH as usize],
    pub newShader: [c_char; MAX_QPATH as usize],
    pub timeOffset: f32,
}

pub const MAX_SHADER_REMAPS: usize = 128;

#[no_mangle]
pub static mut remapCount: c_int = 0;
#[no_mangle]
pub static mut remappedShaders: [shaderRemap_t; MAX_SHADER_REMAPS] = unsafe { core::mem::zeroed() };

/// strcpy into a MAX_QPATH field, cut at MAX_QPATH-1 characters (the C
/// runs over the field; see the module doc).
unsafe fn remap_strcpy(dest: *mut c_char, src: *const c_char) {
    Q_strncpyz(dest, src, MAX_QPATH as c_int);
}

#[no_mangle]
pub unsafe extern "C" fn AddRemap(oldShader: *const c_char, newShader: *const c_char, timeOffset: f32) {
    let shaders = addr_of_mut!(remappedShaders) as *mut shaderRemap_t;
    let mut i: c_int = 0;

    while i < remapCount {
        let r = shaders.add(i as usize);
        if Q_stricmp(oldShader, (*r).oldShader.as_ptr()) == 0 {
            // found it, just update this one
            remap_strcpy((*r).newShader.as_mut_ptr(), newShader);
            (*r).timeOffset = timeOffset;
            return;
        }
        i += 1;
    }
    if remapCount < MAX_SHADER_REMAPS as c_int {
        let r = shaders.add(remapCount as usize);
        remap_strcpy((*r).newShader.as_mut_ptr(), newShader);
        remap_strcpy((*r).oldShader.as_mut_ptr(), oldShader);
        (*r).timeOffset = timeOffset;
        remapCount += 1;
    }
}

static mut BuildShaderStateConfig_buff: [c_char; MAX_STRING_CHARS as usize * 4] = [0; MAX_STRING_CHARS as usize * 4];

#[no_mangle]
pub unsafe extern "C" fn BuildShaderStateConfig() -> *const c_char {
    let buff = addr_of_mut!(BuildShaderStateConfig_buff) as *mut c_char;
    let mut out = [0 as c_char; (MAX_QPATH as usize * 2) + 5];
    let shaders = addr_of_mut!(remappedShaders) as *mut shaderRemap_t;

    memset(buff as *mut c_void, 0, MAX_STRING_CHARS as usize);
    let mut i: c_int = 0;
    while i < remapCount {
        let r = shaders.add(i as usize);
        Com_sprintf(
            out.as_mut_ptr(),
            (MAX_QPATH * 2) + 5,
            c!("%s=%s:%5.2f@"),
            (*r).oldShader.as_ptr(),
            (*r).newShader.as_ptr(),
            (*r).timeOffset as f64,
        );
        Q_strcat(buff, (MAX_STRING_CHARS * 4) as c_int, out.as_ptr());
        i += 1;
    }
    buff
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
#[no_mangle]
pub unsafe extern "C" fn G_FindConfigstringIndex(name: *mut c_char, start: c_int, max: c_int, create: qboolean) -> c_int {
    let mut s = [0 as c_char; MAX_STRING_CHARS as usize];

    if name.is_null() || *name == 0 {
        return 0;
    }

    let mut i: c_int = 1;
    while i < max {
        trap_GetConfigstring(start + i, s.as_mut_ptr(), size_of_val(&s) as c_int);
        if s[0] == 0 {
            break;
        }
        if strcmp(s.as_ptr(), name) == 0 {
            return i;
        }
        i += 1;
    }

    if create == 0 {
        return 0;
    }

    if i == max {
        G_Error(c!("G_FindConfigstringIndex: overflow"));
    }

    trap_SetConfigstring(start + i, name);

    i
}

#[no_mangle]
pub unsafe extern "C" fn G_ModelIndex(name: *mut c_char) -> c_int {
    G_FindConfigstringIndex(name, CS_MODELS as c_int, MAX_MODELS as c_int, qtrue)
}

#[no_mangle]
pub unsafe extern "C" fn G_SoundIndex(name: *mut c_char) -> c_int {
    G_FindConfigstringIndex(name, CS_SOUNDS as c_int, MAX_SOUNDS as c_int, qtrue)
}

//=====================================================================

/*
================
G_TeamCommand

Broadcasts a command to only a specific team
================
*/
#[no_mangle]
pub unsafe extern "C" fn G_TeamCommand(team: team_t, cmd: *mut c_char) {
    let mut i: c_int = 0;
    while i < level.maxclients {
        let cl = level.clients.add(i as usize);
        if (*cl).pers.connected == CON_CONNECTED {
            if (*cl).sess.sessionTeam == team {
                trap_SendServerCommand(i, va(c!("%s"), cmd));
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
#[no_mangle]
pub unsafe extern "C" fn G_Find(mut from: *mut gentity_t, fieldofs: c_int, match_: *const c_char) -> *mut gentity_t {
    let ents = addr_of_mut!(g_entities) as *mut gentity_t;

    if from.is_null() {
        from = ents;
    } else {
        from = from.wrapping_add(1);
    }

    let end = ents.wrapping_offset(level.num_entities as isize);
    while from < end {
        if (*from).inuse == 0 {
            from = from.add(1);
            continue;
        }
        let s = *((from as *mut u8).offset(fieldofs as isize) as *mut *mut c_char);
        if s.is_null() {
            from = from.add(1);
            continue;
        }
        if Q_stricmp(s, match_) == 0 {
            return from;
        }
        from = from.add(1);
    }

    null_mut()
}

/*
=============
G_PickTarget

Selects a random entity from among the targets
=============
*/
const MAXCHOICES: usize = 32;

#[no_mangle]
pub unsafe extern "C" fn G_PickTarget(targetname: *mut c_char) -> *mut gentity_t {
    let mut ent: *mut gentity_t = null_mut();
    let mut num_choices: c_int = 0;
    let mut choice: [*mut gentity_t; MAXCHOICES] = [null_mut(); MAXCHOICES];

    if targetname.is_null() {
        G_Printf(c!("G_PickTarget called with NULL targetname\n"));
        return null_mut();
    }

    loop {
        ent = G_Find(ent, core::mem::offset_of!(gentity_t, targetname) as c_int, targetname);
        if ent.is_null() {
            break;
        }
        choice[num_choices as usize] = ent;
        num_choices += 1;
        if num_choices == MAXCHOICES as c_int {
            break;
        }
    }

    if num_choices == 0 {
        G_Printf(c!("G_PickTarget: target %s not found\n"), targetname);
        return null_mut();
    }

    choice[(rand() % num_choices) as usize]
}

/*
==============================
G_UseTargets

"activator" should be set to the entity that initiated the firing.

Search for (string)targetname in all entities that
match (string)self.target and call their .use function

==============================
*/
#[no_mangle]
pub unsafe extern "C" fn G_UseTargets(ent: *mut gentity_t, activator: *mut gentity_t) {
    if ent.is_null() {
        return;
    }

    if !(*ent).targetShaderName.is_null() && !(*ent).targetShaderNewName.is_null() {
        let f: f32 = (level.time as f64 * 0.001) as f32;
        AddRemap((*ent).targetShaderName, (*ent).targetShaderNewName, f);
        trap_SetConfigstring(CS_SHADERSTATE as c_int, BuildShaderStateConfig());
    }

    if (*ent).target.is_null() {
        return;
    }

    let mut t: *mut gentity_t = null_mut();
    loop {
        t = G_Find(t, core::mem::offset_of!(gentity_t, targetname) as c_int, (*ent).target);
        if t.is_null() {
            break;
        }
        if t == ent {
            G_Printf(c!("WARNING: Entity used itself.\n"));
        } else if let Some(use_) = (*t).use_ {
            use_(t, ent, activator);
        }
        if (*ent).inuse == 0 {
            G_Printf(c!("entity was removed while using targets\n"));
            return;
        }
    }
}

/*
=============
TempVector

This is just a convenience function
for making temporary vectors for function calls
=============
*/
static mut tv_index: c_int = 0;
static mut tv_vecs: [vec3_t; 8] = [[0.0; 3]; 8];

#[no_mangle]
pub unsafe extern "C" fn tv(x: f32, y: f32, z: f32) -> *mut f32 {
    // use an array so that multiple tempvectors won't collide
    // for a while
    let v = (addr_of_mut!(tv_vecs) as *mut vec3_t).add(tv_index as usize) as *mut f32;
    tv_index = (tv_index + 1) & 7;

    *v = x;
    *v.add(1) = y;
    *v.add(2) = z;

    v
}

/*
=============
VectorToString

This is just a convenience function
for printing vectors
=============
*/
static mut vtos_index: c_int = 0;
static mut vtos_str: [[c_char; 32]; 8] = [[0; 32]; 8];

#[no_mangle]
pub unsafe extern "C" fn vtos(v: *const vec_t) -> *mut c_char {
    // use an array so that multiple vtos won't collide
    let s = (addr_of_mut!(vtos_str) as *mut [c_char; 32]).add(vtos_index as usize) as *mut c_char;
    vtos_index = (vtos_index + 1) & 7;

    Com_sprintf(s, 32, c!("(%i %i %i)"), c_ftoi(*v), c_ftoi(*v.add(1)), c_ftoi(*v.add(2)));

    s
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
#[no_mangle]
pub unsafe extern "C" fn G_SetMovedir(angles: *mut vec_t, movedir: *mut vec_t) {
    static VEC_UP: vec3_t = [0.0, -1.0, 0.0];
    static MOVEDIR_UP: vec3_t = [0.0, 0.0, 1.0];
    static VEC_DOWN: vec3_t = [0.0, -2.0, 0.0];
    static MOVEDIR_DOWN: vec3_t = [0.0, 0.0, -1.0];

    if VectorCompare(angles, VEC_UP.as_ptr()) != 0 {
        VectorCopy(MOVEDIR_UP.as_ptr(), movedir);
    } else if VectorCompare(angles, VEC_DOWN.as_ptr()) != 0 {
        VectorCopy(MOVEDIR_DOWN.as_ptr(), movedir);
    } else {
        AngleVectors(angles, movedir, null_mut(), null_mut());
    }
    VectorClear(angles);
}

#[no_mangle]
pub unsafe extern "C" fn vectoyaw(vec: *const vec_t) -> f32 {
    let mut yaw: f32;

    if *vec.add(YAW) == 0.0 && *vec.add(PITCH) == 0.0 {
        yaw = 0.0;
    } else {
        if *vec.add(PITCH) != 0.0 {
            yaw = ((*vec.add(YAW) as f64).atan2(*vec.add(PITCH) as f64) * 180.0 / M_PI) as f32;
        } else if *vec.add(YAW) > 0.0 {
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

#[no_mangle]
pub unsafe extern "C" fn G_InitGentity(e: *mut gentity_t) {
    (*e).inuse = qtrue;
    (*e).classname = c!("noclass") as *mut c_char;
    (*e).s.number = e.offset_from(addr_of_mut!(g_entities) as *mut gentity_t) as c_int;
    (*e).r.ownerNum = ENTITYNUM_NONE;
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
#[no_mangle]
pub unsafe extern "C" fn G_Spawn() -> *mut gentity_t {
    let ents = addr_of_mut!(g_entities) as *mut gentity_t;
    let mut i: c_int;
    let mut e: *mut gentity_t;

    e = null_mut(); // shut up warning
    i = 0; // shut up warning
    let mut force: c_int = 0;
    while force < 2 {
        // if we go through all entities and can't find one to free,
        // override the normal minimum times before use
        e = ents.add(MAX_CLIENTS as usize);
        i = MAX_CLIENTS as c_int;
        while i < level.num_entities {
            if (*e).inuse != 0 {
                i += 1;
                e = e.wrapping_add(1);
                continue;
            }

            // the first couple seconds of server time can involve a lot of
            // freeing and allocating, so relax the replacement policy
            if force == 0
                && (*e).freetime > level.startTime.wrapping_add(2000)
                && level.time.wrapping_sub((*e).freetime) < 1000
            {
                i += 1;
                e = e.wrapping_add(1);
                continue;
            }

            // reuse this slot
            G_InitGentity(e);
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
            G_Printf(c!("%4i: %s\n"), i, (*ents.add(i as usize)).classname);
            i += 1;
        }
        G_Error(c!("G_Spawn: no free entities"));
    }

    // open up a new slot
    level.num_entities += 1;

    // let the server system know that there are more entities
    trap_LocateGameData(
        level.gentities,
        level.num_entities,
        size_of::<gentity_t>() as c_int,
        addr_of_mut!((*level.clients).ps),
        size_of::<gclient_t>() as c_int,
    );

    G_InitGentity(e);
    e
}

/*
=================
G_EntitiesFree
=================
*/
#[no_mangle]
pub unsafe extern "C" fn G_EntitiesFree() -> qboolean {
    let ents = addr_of_mut!(g_entities) as *mut gentity_t;
    let mut e = ents.add(MAX_CLIENTS as usize);
    let mut i: c_int = MAX_CLIENTS as c_int;
    while i < level.num_entities {
        if (*e).inuse != 0 {
            i += 1;
            e = e.add(1);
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
#[no_mangle]
pub unsafe extern "C" fn G_FreeEntity(ed: *mut gentity_t) {
    trap_UnlinkEntity(ed); // unlink from world

    if (*ed).neverFree != 0 {
        return;
    }

    memset(ed as *mut c_void, 0, size_of::<gentity_t>());
    (*ed).classname = c!("freed") as *mut c_char;
    (*ed).freetime = level.time;
    (*ed).inuse = qfalse;
}

/*
=================
G_TempEntity

Spawns an event entity that will be auto-removed
The origin will be snapped to save net bandwidth, so care
must be taken if the origin is right on a surface (snap towards start vector first)
=================
*/
#[no_mangle]
pub unsafe extern "C" fn G_TempEntity(origin: *mut vec_t, event: c_int) -> *mut gentity_t {
    let mut snapped: vec3_t = [0.0; 3];

    let e = G_Spawn();
    (*e).s.eType = (ET_EVENTS as c_int).wrapping_add(event);

    (*e).classname = c!("tempEntity") as *mut c_char;
    (*e).eventTime = level.time;
    (*e).freeAfterEvent = qtrue;

    VectorCopy(origin, snapped.as_mut_ptr());
    SnapVector(snapped.as_mut_ptr()); // save network bandwidth
    G_SetOrigin(e, snapped.as_mut_ptr());

    // find cluster for PVS
    trap_LinkEntity(e);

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
#[no_mangle]
pub unsafe extern "C" fn G_KillBox(ent: *mut gentity_t) {
    let mut touch = [0 as c_int; MAX_GENTITIES as usize];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let ents = addr_of_mut!(g_entities) as *mut gentity_t;

    VectorAdd((*(*ent).client).ps.origin.as_ptr(), (*ent).r.mins.as_ptr(), mins.as_mut_ptr());
    VectorAdd((*(*ent).client).ps.origin.as_ptr(), (*ent).r.maxs.as_ptr(), maxs.as_mut_ptr());
    let num = trap_EntitiesInBox(mins.as_ptr(), maxs.as_ptr(), touch.as_mut_ptr(), MAX_GENTITIES as c_int);

    let mut i: c_int = 0;
    while i < num {
        let hit = ents.offset(touch[i as usize] as isize);
        i += 1;
        if (*hit).client.is_null() {
            continue;
        }

        // nail it
        G_Damage(hit, ent, ent, null_mut(), null_mut(), 100000, DAMAGE_NO_PROTECTION, MOD_TELEFRAG as c_int);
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
#[no_mangle]
pub unsafe extern "C" fn G_AddPredictableEvent(ent: *mut gentity_t, event: c_int, eventParm: c_int) {
    if (*ent).client.is_null() {
        return;
    }
    BG_AddPredictableEventToPlayerstate(event, eventParm, addr_of_mut!((*(*ent).client).ps));
}

/*
===============
G_AddEvent

Adds an event+parm and twiddles the event counter
===============
*/
#[no_mangle]
pub unsafe extern "C" fn G_AddEvent(ent: *mut gentity_t, event: c_int, eventParm: c_int) {
    let mut bits: c_int;

    if event == 0 {
        G_Printf(c!("G_AddEvent: zero event added for entity %i\n"), (*ent).s.number);
        return;
    }

    // clients need to add the event in playerState_t instead of entityState_t
    if !(*ent).client.is_null() {
        let cl = (*ent).client;
        bits = (*cl).ps.externalEvent & EV_EVENT_BITS;
        bits = (bits + EV_EVENT_BIT1) & EV_EVENT_BITS;
        (*cl).ps.externalEvent = event | bits;
        (*cl).ps.externalEventParm = eventParm;
        (*cl).ps.externalEventTime = level.time;
    } else {
        bits = (*ent).s.event & EV_EVENT_BITS;
        bits = (bits + EV_EVENT_BIT1) & EV_EVENT_BITS;
        (*ent).s.event = event | bits;
        (*ent).s.eventParm = eventParm;
    }
    (*ent).eventTime = level.time;
}

/*
=============
G_Sound
=============
*/
#[no_mangle]
pub unsafe extern "C" fn G_Sound(ent: *mut gentity_t, _channel: c_int, soundIndex: c_int) {
    let te = G_TempEntity((*ent).r.currentOrigin.as_mut_ptr(), EV_GENERAL_SOUND as c_int);
    (*te).s.eventParm = soundIndex;
}

//==============================================================================

/*
================
G_SetOrigin

Sets the pos trajectory for a fixed position
================
*/
#[no_mangle]
pub unsafe extern "C" fn G_SetOrigin(ent: *mut gentity_t, origin: *mut vec_t) {
    VectorCopy(origin, (*ent).s.pos.trBase.as_mut_ptr());
    (*ent).s.pos.trType = TR_STATIONARY;
    (*ent).s.pos.trTime = 0;
    (*ent).s.pos.trDuration = 0;
    VectorClear((*ent).s.pos.trDelta.as_mut_ptr());

    VectorCopy(origin, (*ent).r.currentOrigin.as_mut_ptr());
}

/*
================
DebugLine

  debug polygons only work when running a local game
  with r_debugSurface set to 2
================
*/
#[no_mangle]
pub unsafe extern "C" fn DebugLine(start: *mut vec_t, end: *mut vec_t, color: c_int) -> c_int {
    let mut points: [vec3_t; 4] = [[0.0; 3]; 4];
    let mut dir: vec3_t = [0.0; 3];
    let mut cross: vec3_t = [0.0; 3];
    let up: vec3_t = [0.0, 0.0, 1.0];

    VectorCopy(start, points[0].as_mut_ptr());
    VectorCopy(start, points[1].as_mut_ptr());
    //points[1][2] -= 2;
    VectorCopy(end, points[2].as_mut_ptr());
    //points[2][2] -= 2;
    VectorCopy(end, points[3].as_mut_ptr());

    VectorSubtract(end, start, dir.as_mut_ptr());
    VectorNormalize(dir.as_mut_ptr());
    let dot: f32 = DotProduct(dir.as_ptr(), up.as_ptr());
    if dot as f64 > 0.99 || (dot as f64) < -0.99 {
        VectorSet(cross.as_mut_ptr(), 1.0, 0.0, 0.0);
    } else {
        CrossProduct(dir.as_ptr(), up.as_ptr(), cross.as_mut_ptr());
    }

    VectorNormalize(cross.as_mut_ptr());

    let p = points.as_mut_ptr() as *mut f32;
    VectorMA(p, 2.0, cross.as_ptr(), p);
    VectorMA(p.add(3), -2.0, cross.as_ptr(), p.add(3));
    VectorMA(p.add(6), -2.0, cross.as_ptr(), p.add(6));
    VectorMA(p.add(9), 2.0, cross.as_ptr(), p.add(9));

    trap_DebugPolygonCreate(color, 4, points.as_mut_ptr())
}
