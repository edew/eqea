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

use crate::l_memory::{FreeMemory, GetClearedHunkMemory, GetHunkMemory};
use crate::l_script::*;
use crate::shared::*;

const MAX_BSPENTITIES: c_int = 2048;
const MAX_EPAIRKEY_U: usize = MAX_EPAIRKEY as usize;

//global bsp
#[no_mangle]
pub static mut bspworld: bsp_t = unsafe { std::mem::zeroed() };

/// traces axial boxes of any size through the world
#[no_mangle]
pub unsafe extern "C" fn AAS_Trace(
    start: *mut f32,
    mins: *mut f32,
    maxs: *mut f32,
    end: *mut f32,
    passent: c_int,
    contentmask: c_int,
) -> bsp_trace_t {
    let mut bsptrace: bsp_trace_t = std::mem::zeroed();
    (botimport.Trace.unwrap())(&mut bsptrace, start, mins, maxs, end, passent, contentmask);
    bsptrace
}

/// returns the contents at the given point
#[no_mangle]
pub unsafe extern "C" fn AAS_PointContents(point: *mut f32) -> c_int {
    (botimport.PointContents.unwrap())(point)
}

#[no_mangle]
pub unsafe extern "C" fn AAS_EntityCollision(
    entnum: c_int,
    start: *mut f32,
    boxmins: *mut f32,
    boxmaxs: *mut f32,
    end: *mut f32,
    contentmask: c_int,
    trace: *mut bsp_trace_t,
) -> qboolean {
    let mut enttrace: bsp_trace_t = std::mem::zeroed();

    (botimport.EntityTrace.unwrap())(&mut enttrace, start, boxmins, boxmaxs, end, entnum, contentmask);
    if enttrace.fraction < (*trace).fraction {
        *trace = enttrace;
        return qtrue as qboolean;
    }
    qfalse as qboolean
}

/// returns true if in Potentially Hearable Set
#[no_mangle]
pub unsafe extern "C" fn AAS_inPVS(p1: *mut f32, p2: *mut f32) -> qboolean {
    (botimport.inPVS.unwrap())(p1, p2) as qboolean
}

/// returns true if in Potentially Visible Set
#[no_mangle]
pub extern "C" fn AAS_inPHS(_p1: *mut f32, _p2: *mut f32) -> qboolean {
    qtrue as qboolean
}

#[no_mangle]
pub unsafe extern "C" fn AAS_BSPModelMinsMaxsOrigin(
    modelnum: c_int,
    angles: *mut f32,
    mins: *mut f32,
    maxs: *mut f32,
    origin: *mut f32,
) {
    (botimport.BSPModelMinsMaxsOrigin.unwrap())(modelnum, angles, mins, maxs, origin);
}

/// unlinks the entity from all leaves
#[no_mangle]
pub extern "C" fn AAS_UnlinkFromBSPLeaves(_leaves: *mut bsp_link_t) {}

#[no_mangle]
pub extern "C" fn AAS_BSPLinkEntity(
    _absmins: *mut f32,
    _absmaxs: *mut f32,
    _entnum: c_int,
    _modelnum: c_int,
) -> *mut bsp_link_t {
    null_mut()
}

#[no_mangle]
pub extern "C" fn AAS_BoxEntities(_absmins: *mut f32, _absmaxs: *mut f32, _list: *mut c_int, _maxcount: c_int) -> c_int {
    0
}

#[no_mangle]
pub unsafe extern "C" fn AAS_NextBSPEntity(mut ent: c_int) -> c_int {
    ent = ent.wrapping_add(1);
    if ent >= 1 && ent < bspworld.numentities {
        return ent;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn AAS_BSPEntityInRange(ent: c_int) -> c_int {
    if ent <= 0 || ent >= bspworld.numentities {
        bprint!(PRT_MESSAGE, "bsp entity out of range\n");
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn AAS_ValueForBSPEpairKey(ent: c_int, key: *mut c_char, value: *mut c_char, size: c_int) -> c_int {
    *value = 0;
    if AAS_BSPEntityInRange(ent) == 0 {
        return qfalse;
    }
    let mut epair = bspworld.entities[ent as usize].epairs;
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

#[no_mangle]
pub unsafe extern "C" fn AAS_VectorForBSPEpairKey(ent: c_int, key: *mut c_char, v: *mut f32) -> c_int {
    let mut buf = [0 as c_char; MAX_EPAIRKEY_U];

    VectorClear(v);
    if AAS_ValueForBSPEpairKey(ent, key, buf.as_mut_ptr(), MAX_EPAIRKEY) == 0 {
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

#[no_mangle]
pub unsafe extern "C" fn AAS_FloatForBSPEpairKey(ent: c_int, key: *mut c_char, value: *mut f32) -> c_int {
    let mut buf = [0 as c_char; MAX_EPAIRKEY_U];

    *value = 0.0;
    if AAS_ValueForBSPEpairKey(ent, key, buf.as_mut_ptr(), MAX_EPAIRKEY) == 0 {
        return qfalse;
    }
    *value = atof(buf.as_ptr()) as f32;
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn AAS_IntForBSPEpairKey(ent: c_int, key: *mut c_char, value: *mut c_int) -> c_int {
    let mut buf = [0 as c_char; MAX_EPAIRKEY_U];

    *value = 0;
    if AAS_ValueForBSPEpairKey(ent, key, buf.as_mut_ptr(), MAX_EPAIRKEY) == 0 {
        return qfalse;
    }
    *value = atoi(buf.as_ptr());
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn AAS_FreeBSPEntities() {
    for i in 1..bspworld.numentities.max(1) {
        let ent = &mut bspworld.entities[i as usize];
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
    bspworld.numentities = 0;
}

#[no_mangle]
pub unsafe extern "C" fn AAS_ParseBSPEntities() {
    let mut token: token_t = std::mem::zeroed();

    let script = LoadScriptMemory(bspworld.dentdata, bspworld.entdatasize, cs!("entdata"));
    SetScriptFlags(script, SCFL_NOSTRINGWHITESPACES | SCFL_NOSTRINGESCAPECHARS); //SCFL_PRIMITIVE);

    bspworld.numentities = 1;

    while PS_ReadToken(script, &mut token) != 0 {
        if strcmp(token.string.as_ptr(), c"{".as_ptr()) != 0 {
            script_error(script, c"invalid %s\n".as_ptr(), token.string.as_ptr());
            AAS_FreeBSPEntities();
            FreeScript(script);
            return;
        }
        if bspworld.numentities >= MAX_BSPENTITIES {
            bprint!(PRT_MESSAGE, "too many entities in BSP file\n");
            break;
        }
        let ent = addr_of_mut!(bspworld.entities[bspworld.numentities as usize]);
        bspworld.numentities += 1;
        (*ent).epairs = null_mut();
        while PS_ReadToken(script, &mut token) != 0 {
            if strcmp(token.string.as_ptr(), c"}".as_ptr()) == 0 {
                break;
            }
            let epair = GetClearedHunkMemory(size_of::<bsp_epair_t>() as _) as *mut bsp_epair_t;
            (*epair).next = (*ent).epairs;
            (*ent).epairs = epair;
            if token.type_ != TT_STRING {
                script_error(script, c"invalid %s\n".as_ptr(), token.string.as_ptr());
                AAS_FreeBSPEntities();
                FreeScript(script);
                return;
            }
            StripDoubleQuotes(token.string.as_mut_ptr());
            (*epair).key = GetHunkMemory((strlen(token.string.as_ptr()) + 1) as _) as *mut c_char;
            strcpy((*epair).key, token.string.as_ptr());
            if PS_ExpectTokenType(script, TT_STRING, 0, &mut token) == 0 {
                AAS_FreeBSPEntities();
                FreeScript(script);
                return;
            }
            StripDoubleQuotes(token.string.as_mut_ptr());
            (*epair).value = GetHunkMemory((strlen(token.string.as_ptr()) + 1) as _) as *mut c_char;
            strcpy((*epair).value, token.string.as_ptr());
        }
        if strcmp(token.string.as_ptr(), c"}".as_ptr()) != 0 {
            script_error(script, c"missing }\n".as_ptr());
            AAS_FreeBSPEntities();
            FreeScript(script);
            return;
        }
    }
    FreeScript(script);
}

#[no_mangle]
pub extern "C" fn AAS_BSPTraceLight(
    _start: *mut f32,
    _end: *mut f32,
    _endpos: *mut f32,
    _red: *mut c_int,
    _green: *mut c_int,
    _blue: *mut c_int,
) -> c_int {
    0
}

#[no_mangle]
pub unsafe extern "C" fn AAS_DumpBSPData() {
    AAS_FreeBSPEntities();

    if !bspworld.dentdata.is_null() {
        FreeMemory(bspworld.dentdata as *mut c_void);
    }
    bspworld.dentdata = null_mut();
    bspworld.entdatasize = 0;
    //
    bspworld.loaded = qfalse;
    memzero(addr_of_mut!(bspworld));
}

/// load an bsp file
#[no_mangle]
pub unsafe extern "C" fn AAS_LoadBSPFile() -> c_int {
    AAS_DumpBSPData();
    bspworld.entdatasize = (strlen((botimport.BSPEntityData.unwrap())()) + 1) as c_int;
    bspworld.dentdata = GetClearedHunkMemory(bspworld.entdatasize as i64 as _) as *mut c_char;
    std::ptr::copy_nonoverlapping(
        (botimport.BSPEntityData.unwrap())(),
        bspworld.dentdata,
        bspworld.entdatasize as usize,
    );
    AAS_ParseBSPEntities();
    bspworld.loaded = qtrue;
    BLERR_NOERROR
}
