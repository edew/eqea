//! be_aas_bspq3.c: what the AAS asks of the BSP world, through the import
//! table (traces, contents, PVS, model bounds), and the BSP entities parsed
//! from the entity string, with their key/value pairs.
//!
//! Found in the C, and what the port does instead:
//! - `AAS_ValueForBSPEpairKey` copies with `strncpy(value, .., size - 1)`
//!   and writes `value[size - 1]`; a size of 0 or less writes out of
//!   bounds. The port copies nothing then (every caller passes
//!   MAX_EPAIRKEY).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_double, c_int, c_void};
use std::mem::size_of;

use crate::be_aas_main::AasWorld;
use crate::l_memory::{FreeMemory, GetClearedHunkMemory, GetHunkMemory};
use crate::l_script::*;
use crate::shared::*;

const MAX_BSPENTITIES: c_int = 2048;
const MAX_EPAIRKEY_U: usize = MAX_EPAIRKEY as usize;

//global bsp

/// traces axial boxes of any size through the world
pub(crate) unsafe fn AAS_Trace(
    start: *mut f32,
    mins: *mut f32,
    maxs: *mut f32,
    end: *mut f32,
    passent: c_int,
    contentmask: c_int,
) -> bsp_trace_t {
    let mut bsptrace: bsp_trace_t = std::mem::zeroed();
    botimport().Trace(&mut bsptrace, start, mins, maxs, end, passent, contentmask);
    bsptrace
}

/// returns the contents at the given point
pub(crate) unsafe fn AAS_PointContents(point: *mut f32) -> c_int {
    botimport().PointContents(point)
}

pub(crate) unsafe fn AAS_EntityCollision(
    entnum: c_int,
    start: *mut f32,
    boxmins: *mut f32,
    boxmaxs: *mut f32,
    end: *mut f32,
    contentmask: c_int,
    trace: *mut bsp_trace_t,
) -> qboolean {
    let mut enttrace: bsp_trace_t = std::mem::zeroed();

    botimport().EntityTrace(&mut enttrace, start, boxmins, boxmaxs, end, entnum, contentmask);
    if enttrace.fraction < (*trace).fraction {
        *trace = enttrace;
        return qtrue as qboolean;
    }
    qfalse as qboolean
}

pub(crate) unsafe fn AAS_BSPModelMinsMaxsOrigin(
    modelnum: c_int,
    angles: *mut f32,
    mins: *mut f32,
    maxs: *mut f32,
    origin: *mut f32,
) {
    botimport().BSPModelMinsMaxsOrigin(modelnum, angles, mins, maxs, origin);
}

/// unlinks the entity from all leaves
pub(crate) fn AAS_UnlinkFromBSPLeaves(_leaves: *mut bsp_link_t) {}

pub(crate) fn AAS_BSPLinkEntity(
    _absmins: *mut f32,
    _absmaxs: *mut f32,
    _entnum: c_int,
    _modelnum: c_int,
) -> *mut bsp_link_t {
    null_mut()
}

pub(crate) fn aas_next_bsp_entity(mut ent: c_int, aasworld: &mut AasWorld) -> c_int {
    ent = ent.wrapping_add(1);
    if ent >= 1 && ent < aasworld.bspworld.numentities {
        return ent;
    }
    0
}

/// `aas_next_bsp_entity` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_NextBSPEntity(ent: c_int) -> c_int {
    aas_next_bsp_entity(ent, crate::be_aas_main::AASWORLD.get())
}

pub(crate) unsafe fn AAS_BSPEntityInRange(ent: c_int, aasworld: &mut AasWorld) -> c_int {
    if ent <= 0 || ent >= aasworld.bspworld.numentities {
        bprint!(PRT_MESSAGE, "bsp entity out of range\n");
        return qfalse;
    }
    qtrue
}

pub(crate) unsafe fn aas_value_for_bsp_epair_key(
    ent: c_int,
    key: *mut c_char,
    value: *mut c_char,
    size: c_int,
    aasworld: &mut AasWorld,
) -> c_int {
    *value = 0;
    if AAS_BSPEntityInRange(ent, aasworld) == 0 {
        return qfalse;
    }
    let mut epair = aasworld.bspworld.entities[ent as usize].epairs;
    while !epair.is_null() {
        if strcmp((*epair).key, key) == 0 {
            if size > 0 {
                strncpy(value, (*epair).value, (size - 1) as usize);
                *value.add((size - 1) as usize) = 0;
            }
            return qtrue;
        }
        epair = (*epair).next;
    }
    qfalse
}

/// `aas_value_for_bsp_epair_key` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_ValueForBSPEpairKey(ent: c_int, key: *mut c_char, value: *mut c_char, size: c_int) -> c_int {
    aas_value_for_bsp_epair_key(ent, key, value, size, crate::be_aas_main::AASWORLD.get())
}

pub(crate) unsafe fn aas_vector_for_bsp_epair_key(
    ent: c_int,
    key: *mut c_char,
    v: *mut f32,
    aasworld: &mut AasWorld,
) -> c_int {
    let mut buf = [0 as c_char; MAX_EPAIRKEY_U];

    VectorClear(v);
    if aas_value_for_bsp_epair_key(ent, key, buf.as_mut_ptr(), MAX_EPAIRKEY, aasworld) == 0 {
        return qfalse;
    }
    //scanf into doubles, then assign, so it is vec_t size independent
    let (mut v1, mut v2, mut v3): (c_double, c_double, c_double) = (0.0, 0.0, 0.0);
    sscanf(buf.as_ptr(), c"%lf %lf %lf".as_ptr(), &mut v1, &mut v2, &mut v3);
    *v = v1 as f32;
    *v.add(1) = v2 as f32;
    *v.add(2) = v3 as f32;
    qtrue
}

/// `aas_vector_for_bsp_epair_key` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_VectorForBSPEpairKey(ent: c_int, key: *mut c_char, v: *mut f32) -> c_int {
    aas_vector_for_bsp_epair_key(ent, key, v, crate::be_aas_main::AASWORLD.get())
}

pub(crate) unsafe fn aas_float_for_bsp_epair_key(
    ent: c_int,
    key: *mut c_char,
    value: *mut f32,
    aasworld: &mut AasWorld,
) -> c_int {
    let mut buf = [0 as c_char; MAX_EPAIRKEY_U];

    *value = 0.0;
    if aas_value_for_bsp_epair_key(ent, key, buf.as_mut_ptr(), MAX_EPAIRKEY, aasworld) == 0 {
        return qfalse;
    }
    *value = atof(buf.as_ptr()) as f32;
    qtrue
}

/// `aas_float_for_bsp_epair_key` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_FloatForBSPEpairKey(ent: c_int, key: *mut c_char, value: *mut f32) -> c_int {
    aas_float_for_bsp_epair_key(ent, key, value, crate::be_aas_main::AASWORLD.get())
}

pub(crate) unsafe fn aas_int_for_bsp_epair_key(
    ent: c_int,
    key: *mut c_char,
    value: *mut c_int,
    aasworld: &mut AasWorld,
) -> c_int {
    let mut buf = [0 as c_char; MAX_EPAIRKEY_U];

    *value = 0;
    if aas_value_for_bsp_epair_key(ent, key, buf.as_mut_ptr(), MAX_EPAIRKEY, aasworld) == 0 {
        return qfalse;
    }
    *value = atoi(buf.as_ptr());
    qtrue
}

/// `aas_int_for_bsp_epair_key` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_IntForBSPEpairKey(ent: c_int, key: *mut c_char, value: *mut c_int) -> c_int {
    aas_int_for_bsp_epair_key(ent, key, value, crate::be_aas_main::AASWORLD.get())
}

pub(crate) unsafe fn AAS_FreeBSPEntities(aasworld: &mut AasWorld) {
    for i in 1..aasworld.bspworld.numentities.max(1) {
        let ent = &mut aasworld.bspworld.entities[i as usize];
        let mut epair = ent.epairs;
        while !epair.is_null() {
            let nextepair = (*epair).next;
            //
            if !(*epair).key.is_null() {
                FreeMemory((*epair).key as *mut c_void);
            }
            if !(*epair).value.is_null() {
                FreeMemory((*epair).value as *mut c_void);
            }
            FreeMemory(epair as *mut c_void);
            epair = nextepair;
        }
    }
    aasworld.bspworld.numentities = 0;
}

pub(crate) unsafe fn AAS_ParseBSPEntities(aasworld: &mut AasWorld) {
    let mut token: token_t = std::mem::zeroed();

    let script = LoadScriptMemory(aasworld.bspworld.dentdata, aasworld.bspworld.entdatasize, cs!("entdata"));
    SetScriptFlags(script, SCFL_NOSTRINGWHITESPACES | SCFL_NOSTRINGESCAPECHARS); //SCFL_PRIMITIVE);

    aasworld.bspworld.numentities = 1;

    while PS_ReadToken(script, &mut token) != 0 {
        if strcmp(token.string.as_ptr(), c"{".as_ptr()) != 0 {
            ScriptError!(script, c"invalid %s\n".as_ptr(), token.string.as_ptr());
            AAS_FreeBSPEntities(aasworld);
            FreeScript(script);
            return;
        }
        if aasworld.bspworld.numentities >= MAX_BSPENTITIES {
            bprint!(PRT_MESSAGE, "too many entities in BSP file\n");
            break;
        }
        let ent = addr_of_mut!(aasworld.bspworld.entities[aasworld.bspworld.numentities as usize]);
        aasworld.bspworld.numentities += 1;
        (*ent).epairs = null_mut();
        while PS_ReadToken(script, &mut token) != 0 {
            if strcmp(token.string.as_ptr(), c"}".as_ptr()) == 0 {
                break;
            }
            let epair = GetClearedHunkMemory(size_of::<bsp_epair_t>() as _) as *mut bsp_epair_t;
            (*epair).next = (*ent).epairs;
            (*ent).epairs = epair;
            if token.type_ != TT_STRING {
                ScriptError!(script, c"invalid %s\n".as_ptr(), token.string.as_ptr());
                AAS_FreeBSPEntities(aasworld);
                FreeScript(script);
                return;
            }
            StripDoubleQuotes(token.string.as_mut_ptr());
            (*epair).key = GetHunkMemory((strlen(token.string.as_ptr()) + 1) as _) as *mut c_char;
            strcpy((*epair).key, token.string.as_ptr());
            if PS_ExpectTokenType(script, TT_STRING, 0, &mut token) == 0 {
                AAS_FreeBSPEntities(aasworld);
                FreeScript(script);
                return;
            }
            StripDoubleQuotes(token.string.as_mut_ptr());
            (*epair).value = GetHunkMemory((strlen(token.string.as_ptr()) + 1) as _) as *mut c_char;
            strcpy((*epair).value, token.string.as_ptr());
        }
        if strcmp(token.string.as_ptr(), c"}".as_ptr()) != 0 {
            ScriptError!(script, c"missing }\n".as_ptr());
            AAS_FreeBSPEntities(aasworld);
            FreeScript(script);
            return;
        }
    }
    FreeScript(script);
}

pub(crate) unsafe fn AAS_DumpBSPData(aasworld: &mut AasWorld) {
    AAS_FreeBSPEntities(aasworld);

    if !aasworld.bspworld.dentdata.is_null() {
        FreeMemory(aasworld.bspworld.dentdata as *mut c_void);
    }
    aasworld.bspworld.dentdata = null_mut();
    aasworld.bspworld.entdatasize = 0;
    //
    aasworld.bspworld.loaded = qfalse;
    memzero(addr_of_mut!(aasworld.bspworld));
}

/// load an bsp file
pub(crate) unsafe fn AAS_LoadBSPFile(aasworld: &mut AasWorld) -> c_int {
    AAS_DumpBSPData(aasworld);
    aasworld.bspworld.entdatasize = (strlen(botimport().BSPEntityData()) + 1) as c_int;
    aasworld.bspworld.dentdata = GetClearedHunkMemory(aasworld.bspworld.entdatasize as i64 as _) as *mut c_char;
    std::ptr::copy_nonoverlapping(
        botimport().BSPEntityData(),
        aasworld.bspworld.dentdata,
        aasworld.bspworld.entdatasize as usize,
    );
    AAS_ParseBSPEntities(aasworld);
    aasworld.bspworld.loaded = qtrue;
    BLERR_NOERROR
}
