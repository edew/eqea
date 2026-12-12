//! be_aas_bspq3.c: what the AAS asks of the BSP world, through the import
//! table (traces, contents, PVS, model bounds), and the BSP entities parsed
//! from the entity string, with their key/value pairs.
//!
//! Found in the C, and what the port does instead:
//! - `AAS_ValueForBSPEpairKey` copies with `strncpy(value, .., size - 1)`
//!   and writes `value[size - 1]`; a size of 0 or less writes out of
//!   bounds. The port copies nothing then (every caller passes
//!   MAX_EPAIRKEY).
//! - `AAS_VectorForBSPEpairKey` reads the vector with `sscanf("%lf %lf
//!   %lf")`; the port scans decimal numbers (sign, digits, point, exponent)
//!   and converts them with `atof`, so `inf`, `nan` and hex floats in a
//!   value read as 0.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, CStr};

use crate::be_aas_main::AasWorld;
use crate::l_script::*;
use crate::shared::*;

const MAX_BSPENTITIES: c_int = 2048;
const MAX_EPAIRKEY_U: usize = MAX_EPAIRKEY as usize;

//global bsp

/// traces axial boxes of any size through the world
pub(crate) fn AAS_Trace(
    start: &vec3_t,
    mins: &vec3_t,
    maxs: &vec3_t,
    end: &vec3_t,
    passent: c_int,
    contentmask: c_int,
) -> bsp_trace_t {
    let mut bsptrace = bsp_trace_t::default();
    botimport().Trace(&mut bsptrace, start, mins, maxs, end, passent, contentmask);
    bsptrace
}

/// returns the contents at the given point
pub(crate) fn AAS_PointContents(point: &vec3_t, _aasworld: &mut AasWorld) -> c_int {
    botimport().PointContents(point)
}

pub(crate) fn AAS_EntityCollision(
    entnum: c_int,
    start: &vec3_t,
    boxmins: &vec3_t,
    boxmaxs: &vec3_t,
    end: &vec3_t,
    contentmask: c_int,
    trace: &mut bsp_trace_t,
) -> qboolean {
    let mut enttrace = bsp_trace_t::default();

    botimport().EntityTrace(&mut enttrace, start, boxmins, boxmaxs, end, entnum, contentmask);
    if enttrace.fraction < trace.fraction {
        *trace = enttrace;
        return qtrue as qboolean;
    }
    qfalse as qboolean
}

pub(crate) fn AAS_BSPModelMinsMaxsOrigin(
    modelnum: c_int,
    angles: &vec3_t,
    mins: &mut vec3_t,
    maxs: &mut vec3_t,
    origin: Option<&mut vec3_t>,
) {
    botimport().BSPModelMinsMaxsOrigin(modelnum, angles, mins, maxs, origin);
}

pub(crate) fn AAS_NextBSPEntity(mut ent: c_int, aasworld: &mut AasWorld) -> c_int {
    ent = ent.wrapping_add(1);
    if ent >= 1 && ent < aasworld.bspworld.numentities {
        return ent;
    }
    0
}

pub(crate) fn AAS_BSPEntityInRange(ent: c_int, aasworld: &mut AasWorld) -> c_int {
    if ent <= 0 || ent >= aasworld.bspworld.numentities {
        bprint!(PRT_MESSAGE, c"bsp entity out of range\n");
        return qfalse;
    }
    qtrue
}

/// `size` is `value.len()`
pub(crate) fn AAS_ValueForBSPEpairKey(ent: c_int, key: &CStr, value: &mut [c_char], aasworld: &mut AasWorld) -> c_int {
    if let Some(v) = value.first_mut() {
        *v = 0;
    }
    if AAS_BSPEntityInRange(ent, aasworld) == 0 {
        return qfalse;
    }
    for epair in &aasworld.bspworld.entities[ent as usize].epairs {
        if epair.key.as_c_str() == key {
            if let Some(n) = value.len().checked_sub(1) {
                //strncpy(value, epair->value, size - 1): zero padded
                let src = chars(&epair.value);
                let m = src.len().min(n);
                value[..m].copy_from_slice(&src[..m]);
                value[m..n].fill(0);
                value[n] = 0;
            }
            return qtrue;
        }
    }
    qfalse
}

/// The length of the decimal number at the start of `s` (sign, digits,
/// point, digits, exponent), after any leading white space: what strtod
/// takes of it (0 when there is none).
fn scan_decimal(s: &[u8]) -> usize {
    let mut i = 0;
    if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        i += 1;
    }
    let digits_from = i;
    while i < s.len() && s[i].is_ascii_digit() {
        i += 1;
    }
    let mut ndigits = i - digits_from;
    if i < s.len() && s[i] == b'.' {
        i += 1;
        let frac_from = i;
        while i < s.len() && s[i].is_ascii_digit() {
            i += 1;
        }
        ndigits += i - frac_from;
    }
    if ndigits == 0 {
        return 0;
    }
    if i < s.len() && (s[i] == b'e' || s[i] == b'E') {
        let mut j = i + 1;
        if j < s.len() && (s[j] == b'+' || s[j] == b'-') {
            j += 1;
        }
        let exp_from = j;
        while j < s.len() && s[j].is_ascii_digit() {
            j += 1;
        }
        if j > exp_from {
            i = j;
        }
    }
    i
}

pub(crate) fn AAS_VectorForBSPEpairKey(ent: c_int, key: &CStr, v: &mut vec3_t, aasworld: &mut AasWorld) -> c_int {
    let mut buf = [0 as c_char; MAX_EPAIRKEY_U];

    VectorClear(v);
    if AAS_ValueForBSPEpairKey(ent, key, &mut buf, aasworld) == 0 {
        return qfalse;
    }
    //scanf into doubles, then assign, so it is vec_t size independent
    let mut vals = [0.0f64; 3];
    let restc = cstr(&buf);
    let mut rest = restc.to_bytes();
    for val in vals.iter_mut() {
        //white space before the number
        let skip = rest.iter().take_while(|c| c.is_ascii_whitespace() || **c == 0x0b).count();
        rest = &rest[skip..];
        let n = scan_decimal(rest);
        if n == 0 {
            break;
        }
        //the number is plain ASCII without a NUL
        *val = c_atof(&std::ffi::CString::new(&rest[..n]).unwrap_or_default());
        rest = &rest[n..];
    }
    v[0] = vals[0] as f32;
    v[1] = vals[1] as f32;
    v[2] = vals[2] as f32;
    qtrue
}

pub(crate) fn AAS_FloatForBSPEpairKey(ent: c_int, key: &CStr, value: &mut f32, aasworld: &mut AasWorld) -> c_int {
    let mut buf = [0 as c_char; MAX_EPAIRKEY_U];

    *value = 0.0;
    if AAS_ValueForBSPEpairKey(ent, key, &mut buf, aasworld) == 0 {
        return qfalse;
    }
    *value = c_atof(&cstr(&buf)) as f32;
    qtrue
}

pub(crate) fn AAS_IntForBSPEpairKey(ent: c_int, key: &CStr, value: &mut c_int, aasworld: &mut AasWorld) -> c_int {
    let mut buf = [0 as c_char; MAX_EPAIRKEY_U];

    *value = 0;
    if AAS_ValueForBSPEpairKey(ent, key, &mut buf, aasworld) == 0 {
        return qfalse;
    }
    *value = c_atoi(&cstr(&buf));
    qtrue
}

pub(crate) fn AAS_FreeBSPEntities(aasworld: &mut AasWorld) {
    aasworld.bspworld.entities = Vec::new();
    aasworld.bspworld.numentities = 0;
}

pub(crate) fn AAS_ParseBSPEntities(aasworld: &mut AasWorld) {
    let mut token = token_t::default();

    let mut script = LoadScriptMemory(&aasworld.bspworld.dentdata, c"entdata");
    SetScriptFlags(&mut script, SCFL_NOSTRINGWHITESPACES | SCFL_NOSTRINGESCAPECHARS); //SCFL_PRIMITIVE);

    aasworld.bspworld.numentities = 1;
    //entity 0 is not used
    aasworld.bspworld.entities = vec![bsp_entity_t::default()];

    while PS_ReadToken(&mut script, &mut token) != 0 {
        if cstr(&token.string) != c"{" {
            ScriptError!(&script, c"invalid %s\n", cstr(&token.string));
            AAS_FreeBSPEntities(aasworld);
            return;
        }
        if aasworld.bspworld.numentities >= MAX_BSPENTITIES {
            bprint!(PRT_MESSAGE, c"too many entities in BSP file\n");
            break;
        }
        let mut ent = bsp_entity_t::default();
        aasworld.bspworld.numentities += 1;
        while PS_ReadToken(&mut script, &mut token) != 0 {
            if cstr(&token.string) == c"}" {
                break;
            }
            if token.type_ != TT_STRING {
                ScriptError!(&script, c"invalid %s\n", cstr(&token.string));
                AAS_FreeBSPEntities(aasworld);
                return;
            }
            StripDoubleQuotes(&mut token.string);
            let key = cstr(&token.string).to_owned();
            if PS_ExpectTokenType(&mut script, TT_STRING, 0, &mut token) == 0 {
                AAS_FreeBSPEntities(aasworld);
                return;
            }
            StripDoubleQuotes(&mut token.string);
            let value = cstr(&token.string).to_owned();
            //the newest epair is the head of the list
            ent.epairs.insert(0, bsp_epair_t { key, value });
        }
        aasworld.bspworld.entities.push(ent);
        if cstr(&token.string) != c"}" {
            ScriptError!(&script, c"missing }\n");
            AAS_FreeBSPEntities(aasworld);
            return;
        }
    }
}

pub(crate) fn AAS_DumpBSPData(aasworld: &mut AasWorld) {
    AAS_FreeBSPEntities(aasworld);
    aasworld.bspworld = bsp_t::default();
}

/// load an bsp file
pub(crate) fn AAS_LoadBSPFile(aasworld: &mut AasWorld) -> c_int {
    AAS_DumpBSPData(aasworld);
    let data = botimport().BSPEntityData();
    let data = data.to_bytes_with_nul();
    aasworld.bspworld.entdatasize = data.len() as c_int;
    aasworld.bspworld.dentdata = data.iter().map(|&b| b as c_char).collect();
    AAS_ParseBSPEntities(aasworld);
    aasworld.bspworld.loaded = qtrue;
    BLERR_NOERROR
}
