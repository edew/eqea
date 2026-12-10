//! be_aas_reach.c: calculates the reachabilities between the AAS areas
//! (walk, step, barrier jump, water jump, walk off ledge, jump, ladder,
//! swim, teleport, elevator, func_bobbing, jump pad, grapple, rocket jump)
//! when a map has none stored (or "forcereachability" is set), spread over
//! frames by `AAS_ContinueInitReachability`.
//!
//! Found in the C, and what the port does instead:
//! - `AAS_Reachability_Ladder` takes `abs()` (the int function) of a float
//!   dot product, so `abs(DotProduct(n, up)) < 0.1` holds for any |dot| < 1
//!   (the float is truncated to int first). The port keeps that: it
//!   truncates as the C does (`c_ftoi`), then compares.
//! - `AAS_Reachability_FuncBobbing` uses the link `AAS_AllocReachability`
//!   returns without checking it for NULL (a full reachability heap). The
//!   port stops creating func_bobbing reachabilities for that pair instead
//!   of writing through NULL.
//! - `abs()` of an edge or face number of INT_MIN would overflow; the port
//!   wraps (`wrapping_abs`), as the machine does.
//! - Several locals are read uninitialised on paths the data does not
//!   reach in practice (the best start/end points when no ground faces are
//!   found, `lowestpoint` when a ladder face has no edge below 99999); the
//!   port zeroes them.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_ushort};
use std::ptr::null_mut;

use crate::l_libvar::{LibVarGetValue, LibVarValue};
use crate::l_memory::{FreeMemory, GetClearedMemory};
use crate::shared::*;
use q3shared::{c_dtoi, c_ftoi};

// defined in other botlib files
use crate::be_aas_bspq3::{
    aas_float_for_bsp_epair_key, aas_int_for_bsp_epair_key, aas_next_bsp_entity, aas_value_for_bsp_epair_key,
    aas_vector_for_bsp_epair_key, AAS_BSPModelMinsMaxsOrigin, AAS_PointContents, AAS_Trace,
};
use crate::be_aas_debug::AAS_PermanentLine;
use crate::be_aas_main::{zeroed_vec, AasWorld};
use crate::be_aas_move::{
    aas_horizontal_velocity_for_jump, aas_predict_client_movement, AAS_BFGJumpZVelocity, AAS_ClientMovementHitBBox,
    AAS_DropToFloor, AAS_RocketJumpZVelocity,
};
use crate::be_aas_sample::{
    aas_area_presence_type, aas_point_area_num, aas_trace_areas, aas_trace_client_b_box, AAS_LinkEntityClientBBox,
    AAS_PointInsideFace, AAS_UnlinkFromAreas,
};
use crate::be_interface::Sys_MilliSeconds;

// surfaceflags.h
const CONTENTS_SOLID: c_int = 1;
const CONTENTS_LAVA: c_int = 8;
const CONTENTS_SLIME: c_int = 16;
const CONTENTS_WATER: c_int = 32;
const SURF_SKY: c_int = 0x4;

//NOTE: all travel times are in hundreth of a second
//maximum number of reachability links
const AAS_MAX_REACHABILITYSIZE: usize = 65536;
//number of units reachability points are placed inside the areas
const INSIDEUNITS: c_int = 2;
const INSIDEUNITS_WALKEND: c_int = 5;
const INSIDEUNITS_WALKSTART: f64 = 0.1;
const INSIDEUNITS_WATERJUMP: c_int = 15;
//area flag used for weapon jumping
const AREA_WEAPONJUMP: c_int = 8192; //valid area to weapon jump to

const MAX_EPAIRKEY_U: usize = MAX_EPAIRKEY as usize;

//number of reachabilities of each type
//if true grapple reachabilities are skipped
//temporary reachabilities

// AAS_ContinueInitReachability's statics

// ---------------------------------------------------------------------------
// aasworld's arrays, indexed as the C indexes them

#[inline]
unsafe fn vert(i: c_int, aasworld: &mut AasWorld) -> *mut f32 {
    (*aasworld.vertexes.as_mut_ptr().offset(i as isize)).as_mut_ptr()
}
#[inline]
unsafe fn edge_at(i: c_int, aasworld: &mut AasWorld) -> *mut aas_edge_t {
    aasworld.edges.as_mut_ptr().offset(i as isize)
}
#[inline]
unsafe fn face_at(i: c_int, aasworld: &mut AasWorld) -> *mut aas_face_t {
    aasworld.faces.as_mut_ptr().offset(i as isize)
}
#[inline]
unsafe fn area_at(i: c_int, aasworld: &mut AasWorld) -> *mut aas_area_t {
    aasworld.areas.as_mut_ptr().offset(i as isize)
}
#[inline]
unsafe fn plane_at(i: c_int, aasworld: &mut AasWorld) -> *mut aas_plane_t {
    aasworld.planes.as_mut_ptr().offset(i as isize)
}
#[inline]
unsafe fn settings_at(i: c_int, aasworld: &mut AasWorld) -> *mut aas_areasettings_t {
    aasworld.areasettings.as_mut_ptr().offset(i as isize)
}
#[inline]
unsafe fn faceindex(i: c_int, aasworld: &mut AasWorld) -> c_int {
    *aasworld.faceindex.as_mut_ptr().offset(i as isize)
}
#[inline]
unsafe fn edgeindex(i: c_int, aasworld: &mut AasWorld) -> c_int {
    *aasworld.edgeindex.as_mut_ptr().offset(i as isize)
}
/// `areareachability[i]`
#[inline]
unsafe fn areach(i: c_int, aasworld: &mut AasWorld) -> *mut *mut aas_lreachability_t {
    aasworld.areareachability.offset(i as isize)
}
/// `(unsigned short)` of a float, as gcc converts it (through int)
#[inline]
fn ftous(f: f32) -> c_ushort {
    c_ftoi(f) as c_ushort
}
/// `(unsigned short)` of a double, as gcc converts it (through int)
#[inline]
fn dtous(d: f64) -> c_ushort {
    c_dtoi(d) as c_ushort
}
/// `ushort += float`: the sum is a float, converted back
#[inline]
fn us_add_f(t: c_ushort, f: f32) -> c_ushort {
    ftous(t as f32 + f)
}

// ---------------------------------------------------------------------------

// returns the surface area of the given face
pub(crate) unsafe fn AAS_FaceArea(face: *mut aas_face_t, aasworld: &mut AasWorld) -> f32 {
    let mut d1 = [0f32; 3];
    let mut d2 = [0f32; 3];
    let mut cross = [0f32; 3];

    let mut edgenum = edgeindex((*face).firstedge, aasworld);
    let mut side = (edgenum < 0) as usize;
    let mut edge = edge_at(edgenum.wrapping_abs(), aasworld);
    let v = vert((*edge).v[side], aasworld);

    let mut total: f32 = 0.0;
    let mut i = 1;
    while i < (*face).numedges - 1 {
        edgenum = edgeindex((*face).firstedge + i, aasworld);
        side = (edgenum < 0) as usize;
        edge = edge_at(edgenum.wrapping_abs(), aasworld);
        VectorSubtract(vert((*edge).v[side], aasworld), v, d1.as_mut_ptr());
        VectorSubtract(vert((*edge).v[1 - side], aasworld), v, d2.as_mut_ptr());
        CrossProduct(d1.as_ptr(), d2.as_ptr(), cross.as_mut_ptr());
        total = (total as f64 + 0.5 * VectorLength(cross.as_ptr()) as f64) as f32;
        i += 1;
    }
    total
}

// returns the volume of an area
pub(crate) unsafe fn AAS_AreaVolume(areanum: c_int, aasworld: &mut AasWorld) -> f32 {
    let mut corner = [0f32; 3];

    let area = area_at(areanum, aasworld);
    let mut facenum = faceindex((*area).firstface, aasworld);
    let mut face = face_at(facenum.wrapping_abs(), aasworld);
    let edgenum = edgeindex((*face).firstedge, aasworld);
    let edge = edge_at(edgenum.wrapping_abs(), aasworld);
    //
    VectorCopy(vert((*edge).v[0], aasworld), corner.as_mut_ptr());

    //make tetrahedrons to all other faces
    let mut volume: f32 = 0.0;
    for i in 0..(*area).numfaces {
        facenum = faceindex((*area).firstface + i, aasworld).wrapping_abs();
        face = face_at(facenum, aasworld);
        let side = ((*face).backarea != areanum) as c_int;
        let plane = plane_at((*face).planenum ^ side, aasworld);
        let d = -(DotProduct(corner.as_ptr(), (*plane).normal.as_ptr()) - (*plane).dist);
        let a = AAS_FaceArea(face, aasworld);
        volume += d * a;
    }

    volume /= 3.0;
    volume
}

pub(crate) unsafe fn AAS_BestReachableLinkArea(areas: *mut aas_link_t, aasworld: &mut AasWorld) -> c_int {
    let mut link = areas;
    while !link.is_null() {
        if AAS_AreaGrounded((*link).areanum, aasworld) != 0 || AAS_AreaSwim((*link).areanum, aasworld) != 0 {
            return (*link).areanum;
        }
        link = (*link).next_area;
    }
    //
    link = areas;
    while !link.is_null() {
        if (*link).areanum != 0 {
            return (*link).areanum;
        }
        //FIXME: this is a bad idea when the reachability is not yet
        // calculated when the level items are loaded
        if aas_area_reachability((*link).areanum, aasworld) != 0 {
            return (*link).areanum;
        }
        link = (*link).next_area;
    }
    0
}

pub(crate) unsafe fn AAS_GetJumpPadInfo(
    ent: c_int,
    areastart: *mut f32,
    absmins: *mut f32,
    absmaxs: *mut f32,
    velocity: *mut f32,
    aasworld: &mut AasWorld,
) -> c_int {
    let modelnum;
    let mut ent2;
    let mut speed: f32 = 0.0;
    let mut origin = [0f32; 3];
    let mut angles = [0f32; 3];
    let mut teststart = [0f32; 3];
    let mut ent2origin = [0f32; 3];
    let mut model = [0 as c_char; MAX_EPAIRKEY_U];
    let mut target = [0 as c_char; MAX_EPAIRKEY_U];
    let mut targetname = [0 as c_char; MAX_EPAIRKEY_U];

    //
    aas_float_for_bsp_epair_key(ent, cs!("speed"), &mut speed, aasworld);
    if speed == 0.0 {
        speed = 1000.0;
    }
    let _ = speed;
    VectorClear(angles.as_mut_ptr());
    //get the mins, maxs and origin of the model
    aas_value_for_bsp_epair_key(ent, cs!("model"), model.as_mut_ptr(), MAX_EPAIRKEY, aasworld);
    if model[0] != 0 {
        modelnum = atoi(model.as_ptr().add(1));
    } else {
        modelnum = 0;
    }
    AAS_BSPModelMinsMaxsOrigin(modelnum, angles.as_mut_ptr(), absmins, absmaxs, origin.as_mut_ptr());
    VectorAdd(origin.as_ptr(), absmins, absmins);
    VectorAdd(origin.as_ptr(), absmaxs, absmaxs);
    VectorAdd(absmins, absmaxs, origin.as_mut_ptr());
    VectorScale_d(origin.as_ptr(), 0.5, origin.as_mut_ptr());

    //get the start areas
    VectorCopy(origin.as_ptr(), teststart.as_mut_ptr());
    teststart[2] += 64.0;
    let trace = aas_trace_client_b_box(teststart.as_mut_ptr(), origin.as_mut_ptr(), PRESENCE_CROUCH, -1, aasworld);
    if trace.startsolid != 0 {
        bprint!(PRT_MESSAGE, "trigger_push start solid\n");
        VectorCopy(origin.as_ptr(), areastart);
    } else {
        VectorCopy(trace.endpos.as_ptr(), areastart);
    }
    *areastart.add(2) = (*areastart.add(2) as f64 + 0.125) as f32;
    //
    //get the target entity
    aas_value_for_bsp_epair_key(ent, cs!("target"), target.as_mut_ptr(), MAX_EPAIRKEY, aasworld);
    ent2 = aas_next_bsp_entity(0, aasworld);
    while ent2 != 0 {
        if aas_value_for_bsp_epair_key(ent2, cs!("targetname"), targetname.as_mut_ptr(), MAX_EPAIRKEY, aasworld) != 0
            && strcmp(targetname.as_ptr(), target.as_ptr()) == 0
        {
            break;
        }
        ent2 = aas_next_bsp_entity(ent2, aasworld);
    }
    if ent2 == 0 {
        bprint!(PRT_MESSAGE, "trigger_push without target entity %s\n", target.as_ptr());
        return qfalse;
    }
    aas_vector_for_bsp_epair_key(ent2, cs!("origin"), ent2origin.as_mut_ptr(), aasworld);
    //
    let height = ent2origin[2] - origin[2];
    let gravity = aasworld.aassettings.phys_gravity;
    let time = (height as f64 / (0.5 * gravity as f64)).sqrt() as f32;
    if time == 0.0 {
        bprint!(PRT_MESSAGE, "trigger_push without time\n");
        return qfalse;
    }
    // set s.origin2 to the push velocity
    VectorSubtract(ent2origin.as_ptr(), origin.as_ptr(), velocity);
    let dist = VectorNormalize(velocity);
    let mut forward = dist / time;
    //FIXME: why multiply by 1.1
    forward *= 1.1f32;
    VectorScale(velocity, forward, velocity);
    *velocity.add(2) = time * gravity;
    qtrue
}

pub(crate) unsafe fn aas_best_reachable_from_jump_pad_area(
    origin: *mut f32,
    mins: *mut f32,
    maxs: *mut f32,
    aasworld: &mut AasWorld,
) -> c_int {
    let mut areastart = [0f32; 3];
    let mut cmdmove = [0f32; 3];
    let mut bboxmins = [0f32; 3];
    let mut bboxmaxs = [0f32; 3];
    let mut absmins = [0f32; 3];
    let mut absmaxs = [0f32; 3];
    let mut velocity = [0f32; 3];
    let mut move_: aas_clientmove_t = std::mem::zeroed();
    let mut classname = [0 as c_char; MAX_EPAIRKEY_U];

    let bot_visualizejumppads = c_ftoi(LibVarValue(cs!("bot_visualizejumppads"), cs!("0")));
    VectorAdd(origin, mins, bboxmins.as_mut_ptr());
    VectorAdd(origin, maxs, bboxmaxs.as_mut_ptr());
    let mut ent = aas_next_bsp_entity(0, aasworld);
    while ent != 0 {
        'body: {
            if aas_value_for_bsp_epair_key(ent, cs!("classname"), classname.as_mut_ptr(), MAX_EPAIRKEY, aasworld) == 0 {
                break 'body;
            }
            if strcmp(classname.as_ptr(), c"trigger_push".as_ptr()) != 0 {
                break 'body;
            }
            //
            if AAS_GetJumpPadInfo(
                ent,
                areastart.as_mut_ptr(),
                absmins.as_mut_ptr(),
                absmaxs.as_mut_ptr(),
                velocity.as_mut_ptr(),
                aasworld,
            ) == 0
            {
                break 'body;
            }
            //get the areas the jump pad brush is in
            let areas =
                AAS_LinkEntityClientBBox(absmins.as_mut_ptr(), absmaxs.as_mut_ptr(), -1, PRESENCE_CROUCH, aasworld);
            let mut link = areas;
            while !link.is_null() {
                if aas_area_jump_pad((*link).areanum, aasworld) != 0 {
                    break;
                }
                link = (*link).next_area;
            }
            if link.is_null() {
                bprint!(PRT_MESSAGE, "trigger_push not in any jump pad area\n");
                AAS_UnlinkFromAreas(areas, aasworld);
                break 'body;
            }
            //
            VectorSet(cmdmove.as_mut_ptr(), 0.0, 0.0, 0.0);
            memzero(&mut move_);
            AAS_ClientMovementHitBBox(
                &mut move_,
                -1,
                areastart.as_mut_ptr(),
                PRESENCE_NORMAL,
                qfalse,
                velocity.as_mut_ptr(),
                cmdmove.as_mut_ptr(),
                0,
                30,
                0.1f32,
                bboxmins.as_mut_ptr(),
                bboxmaxs.as_mut_ptr(),
                bot_visualizejumppads,
                aasworld,
            );
            if move_.frames < 30 {
                let mut bestareanum = 0;
                let mut bestareavolume: f32 = 0.0;
                link = areas;
                while !link.is_null() {
                    if aas_area_jump_pad((*link).areanum, aasworld) != 0 {
                        let volume = AAS_AreaVolume((*link).areanum, aasworld);
                        if volume >= bestareavolume {
                            bestareanum = (*link).areanum;
                            bestareavolume = volume;
                        }
                    }
                    link = (*link).next_area;
                }
                AAS_UnlinkFromAreas(areas, aasworld);
                return bestareanum;
            }
            AAS_UnlinkFromAreas(areas, aasworld);
        }
        ent = aas_next_bsp_entity(ent, aasworld);
    }
    0
}

/// `aas_best_reachable_from_jump_pad_area` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_BestReachableFromJumpPadArea(origin: *mut f32, mins: *mut f32, maxs: *mut f32) -> c_int {
    aas_best_reachable_from_jump_pad_area(origin, mins, maxs, crate::be_aas_main::AASWORLD.get())
}

pub(crate) unsafe fn aas_best_reachable_area(
    origin: *mut f32,
    mins: *mut f32,
    maxs: *mut f32,
    goalorigin: *mut f32,
    aasworld: &mut AasWorld,
) -> c_int {
    let mut absmins = [0f32; 3];
    let mut absmaxs = [0f32; 3];
    let mut start = [0f32; 3];
    let mut end = [0f32; 3];

    if aasworld.loaded == 0 {
        bprint!(PRT_ERROR, "AAS_BestReachableArea: aas not loaded\n");
        return 0;
    }
    //find a point in an area
    VectorCopy(origin, start.as_mut_ptr());
    let mut areanum = aas_point_area_num(start.as_mut_ptr(), aasworld);
    //while no area found fudge around a little
    let mut i = 0;
    while i < 5 && areanum == 0 {
        let mut j = 0;
        while j < 5 && areanum == 0 {
            let mut k = -1;
            while k <= 1 && areanum == 0 {
                let mut l = -1;
                while l <= 1 && areanum == 0 {
                    VectorCopy(origin, start.as_mut_ptr());
                    start[0] += j as f32 * 4.0 * k as f32;
                    start[1] += j as f32 * 4.0 * l as f32;
                    start[2] += i as f32 * 4.0;
                    areanum = aas_point_area_num(start.as_mut_ptr(), aasworld);
                    l += 1;
                }
                k += 1;
            }
            j += 1;
        }
        i += 1;
    }
    //if an area was found
    if areanum != 0 {
        //drop client bbox down and try again
        VectorCopy(start.as_ptr(), end.as_mut_ptr());
        start[2] = (start[2] as f64 + 0.25) as f32;
        end[2] -= 50.0;
        let mut trace = aas_trace_client_b_box(start.as_mut_ptr(), end.as_mut_ptr(), PRESENCE_CROUCH, -1, aasworld);
        if trace.startsolid == 0 {
            areanum = aas_point_area_num(trace.endpos.as_mut_ptr(), aasworld);
            VectorCopy(trace.endpos.as_ptr(), goalorigin);
            //FIXME: cannot enable next line right now because the reachability
            // does not have to be calculated when the level items are loaded
            //if the origin is in an area with reachability
            //if (AAS_AreaReachability(areanum)) return areanum;
            if areanum != 0 {
                return areanum;
            }
        } else {
            //it can very well happen that the AAS_PointAreaNum function tells that
            //a point is in an area and that starting a AAS_TraceClientBBox from that
            //point will return trace.startsolid qtrue
            VectorCopy(start.as_ptr(), goalorigin);
            return areanum;
        }
    }
    //
    //NOTE: the goal origin does not have to be in the goal area
    // because the bot will have to move towards the item origin anyway
    VectorCopy(origin, goalorigin);
    //
    VectorAdd(origin, mins, absmins.as_mut_ptr());
    VectorAdd(origin, maxs, absmaxs.as_mut_ptr());
    //link an invalid (-1) entity
    let areas = AAS_LinkEntityClientBBox(absmins.as_mut_ptr(), absmaxs.as_mut_ptr(), -1, PRESENCE_CROUCH, aasworld);
    //get the reachable link arae
    areanum = AAS_BestReachableLinkArea(areas, aasworld);
    //unlink the invalid entity
    AAS_UnlinkFromAreas(areas, aasworld);
    //
    areanum
}

/// `aas_best_reachable_area` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_BestReachableArea(
    origin: *mut f32,
    mins: *mut f32,
    maxs: *mut f32,
    goalorigin: *mut f32,
) -> c_int {
    aas_best_reachable_area(origin, mins, maxs, goalorigin, crate::be_aas_main::AASWORLD.get())
}

pub(crate) unsafe fn AAS_SetupReachabilityHeap(aasworld: &mut AasWorld) {
    aasworld.reachabilityheap =
        GetClearedMemory((AAS_MAX_REACHABILITYSIZE * std::mem::size_of::<aas_lreachability_t>()) as _)
            as *mut aas_lreachability_t;
    for i in 0..AAS_MAX_REACHABILITYSIZE - 1 {
        (*aasworld.reachabilityheap.add(i)).next = aasworld.reachabilityheap.add(i + 1);
    }
    (*aasworld.reachabilityheap.add(AAS_MAX_REACHABILITYSIZE - 1)).next = null_mut();
    aasworld.nextreachability = aasworld.reachabilityheap;
    aasworld.numlreachabilities = 0;
}

pub(crate) unsafe fn AAS_ShutDownReachabilityHeap(aasworld: &mut AasWorld) {
    FreeMemory(aasworld.reachabilityheap as _);
    aasworld.numlreachabilities = 0;
}

// returns a reachability link
pub(crate) unsafe fn AAS_AllocReachability(aasworld: &mut AasWorld) -> *mut aas_lreachability_t {
    if aasworld.nextreachability.is_null() {
        return null_mut();
    }
    //make sure the error message only shows up once
    if (*aasworld.nextreachability).next.is_null() {
        AAS_Error!(c"AAS_MAX_REACHABILITYSIZE".as_ptr());
    }
    //
    let r = aasworld.nextreachability;
    aasworld.nextreachability = (*aasworld.nextreachability).next;
    aasworld.numlreachabilities = aasworld.numlreachabilities.wrapping_add(1);
    r
}

// frees a reachability link
pub(crate) unsafe fn AAS_FreeReachability(lreach: *mut aas_lreachability_t, aasworld: &mut AasWorld) {
    memzero(lreach);

    (*lreach).next = aasworld.nextreachability;
    aasworld.nextreachability = lreach;
    aasworld.numlreachabilities = aasworld.numlreachabilities.wrapping_sub(1);
}

// returns qtrue if the area has reachability links
pub(crate) unsafe fn aas_area_reachability(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    if areanum < 0 || areanum >= aasworld.numareas {
        AAS_Error!(c"AAS_AreaReachability: areanum %d out of range".as_ptr(), areanum);
        return 0;
    }
    (*settings_at(areanum, aasworld)).numreachableareas
}

/// `aas_area_reachability` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_AreaReachability(areanum: c_int) -> c_int {
    aas_area_reachability(areanum, crate::be_aas_main::AASWORLD.get())
}

// returns the center of a face
pub(crate) unsafe fn AAS_FaceCenter(facenum: c_int, center: *mut f32, aasworld: &mut AasWorld) {
    let face = face_at(facenum, aasworld);

    VectorClear(center);
    for i in 0..(*face).numedges {
        let edge = edge_at(edgeindex((*face).firstedge + i, aasworld).wrapping_abs(), aasworld);
        VectorAdd(center, vert((*edge).v[0], aasworld), center);
        VectorAdd(center, vert((*edge).v[1], aasworld), center);
    }
    let scale = (0.5 / (*face).numedges as f64) as f32;
    VectorScale(center, scale, center);
}

// returns the maximum distance a player can fall before being damaged
// damage = deltavelocity*deltavelocity  * 0.0001
pub(crate) fn AAS_FallDamageDistance(aasworld: &mut AasWorld) -> c_int {
    let maxzvelocity = (30.0f64 * 10000.0).sqrt() as f32;
    let gravity = aasworld.aassettings.phys_gravity;
    let t = maxzvelocity / gravity;
    c_dtoi(0.5 * gravity as f64 * t as f64 * t as f64)
}

// distance = 0.5 * gravity * t * t
// vel = t * gravity
// damage = vel * vel * 0.0001
pub(crate) fn AAS_FallDelta(distance: f32, aasworld: &mut AasWorld) -> f32 {
    let gravity = aasworld.aassettings.phys_gravity;
    let t = ((distance as f64).abs() * 2.0 / gravity as f64).sqrt() as f32;
    let delta = t * gravity;
    ((delta * delta) as f64 * 0.0001) as f32
}

pub(crate) fn AAS_MaxJumpHeight(phys_jumpvel: f32, aasworld: &mut AasWorld) -> f32 {
    let phys_gravity = aasworld.aassettings.phys_gravity;
    //maximum height a player can jump with the given initial z velocity
    (0.5 * phys_gravity as f64 * (phys_jumpvel / phys_gravity) as f64 * (phys_jumpvel / phys_gravity) as f64) as f32
}

// returns true if a player can only crouch in the area
pub(crate) fn AAS_MaxJumpDistance(phys_jumpvel: f32, aasworld: &mut AasWorld) -> f32 {
    let phys_gravity = aasworld.aassettings.phys_gravity;
    let phys_maxvelocity = aasworld.aassettings.phys_maxvelocity;
    //time a player takes to fall the height
    let t = (aasworld.aassettings.rs_maxjumpfallheight as f64 / (0.5 * phys_gravity as f64)).sqrt() as f32;
    //maximum distance
    phys_maxvelocity * (t + phys_jumpvel / phys_gravity)
}

// returns true if a player can only crouch in the area
pub(crate) unsafe fn AAS_AreaCrouch(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    if (*settings_at(areanum, aasworld)).presencetype & PRESENCE_NORMAL == 0 {
        qtrue
    } else {
        qfalse
    }
}

// returns qtrue if it is possible to swim in the area
pub(crate) unsafe fn AAS_AreaSwim(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    if (*settings_at(areanum, aasworld)).areaflags & AREA_LIQUID != 0 {
        qtrue
    } else {
        qfalse
    }
}

// returns qtrue if the area contains ground faces
pub(crate) unsafe fn AAS_AreaGrounded(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    (*settings_at(areanum, aasworld)).areaflags & AREA_GROUNDED
}

// returns true if the area contains ladder faces
pub(crate) unsafe fn AAS_AreaLadder(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    (*settings_at(areanum, aasworld)).areaflags & AREA_LADDER
}

pub(crate) unsafe fn aas_area_jump_pad(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    (*settings_at(areanum, aasworld)).contents & AREACONTENTS_JUMPPAD
}

/// `aas_area_jump_pad` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_AreaJumpPad(areanum: c_int) -> c_int {
    aas_area_jump_pad(areanum, crate::be_aas_main::AASWORLD.get())
}

pub(crate) unsafe fn AAS_AreaTeleporter(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    (*settings_at(areanum, aasworld)).contents & AREACONTENTS_TELEPORTER
}

pub(crate) unsafe fn AAS_AreaClusterPortal(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    (*settings_at(areanum, aasworld)).contents & AREACONTENTS_CLUSTERPORTAL
}

pub(crate) unsafe fn aas_area_do_not_enter(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    (*settings_at(areanum, aasworld)).contents & AREACONTENTS_DONOTENTER
}

/// `aas_area_do_not_enter` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_AreaDoNotEnter(areanum: c_int) -> c_int {
    aas_area_do_not_enter(areanum, crate::be_aas_main::AASWORLD.get())
}

// returns true if there already exists a reachability from area1 to area2
pub(crate) unsafe fn AAS_ReachabilityExists(area1num: c_int, area2num: c_int, aasworld: &mut AasWorld) -> qboolean {
    let mut r = *areach(area1num, aasworld);
    while !r.is_null() {
        if (*r).areanum == area2num {
            return qtrue as qboolean;
        }
        r = (*r).next;
    }
    qfalse as qboolean
}

/// `lreach->next = areareachability[areanum]; areareachability[areanum] = lreach;`
#[inline]
unsafe fn link_reach(areanum: c_int, lreach: *mut aas_lreachability_t, aasworld: &mut AasWorld) {
    (*lreach).next = *areach(areanum, aasworld);
    *areach(areanum, aasworld) = lreach;
}

// searches for swim reachabilities between adjacent areas
pub(crate) unsafe fn AAS_Reachability_Swim(area1num: c_int, area2num: c_int, aasworld: &mut AasWorld) -> c_int {
    let mut start = [0f32; 3];

    if AAS_AreaSwim(area1num, aasworld) == 0 || AAS_AreaSwim(area2num, aasworld) == 0 {
        return qfalse;
    }
    //if the second area is crouch only
    if (*settings_at(area2num, aasworld)).presencetype & PRESENCE_NORMAL == 0 {
        return qfalse;
    }

    let area1 = area_at(area1num, aasworld);
    let area2 = area_at(area2num, aasworld);

    //if the areas are not near anough
    for i in 0..3 {
        if (*area1).mins[i] > (*area2).maxs[i] + 10.0 {
            return qfalse;
        }
        if (*area1).maxs[i] < (*area2).mins[i] - 10.0 {
            return qfalse;
        }
    }
    //find a shared face and create a reachability link
    for i in 0..(*area1).numfaces {
        let mut face1num = faceindex((*area1).firstface + i, aasworld);
        let side1 = (face1num < 0) as c_int;
        face1num = face1num.wrapping_abs();
        //
        for j in 0..(*area2).numfaces {
            let face2num = faceindex((*area2).firstface + j, aasworld).wrapping_abs();
            //
            if face1num == face2num {
                AAS_FaceCenter(face1num, start.as_mut_ptr(), aasworld);
                //
                if AAS_PointContents(start.as_mut_ptr()) & (CONTENTS_LAVA | CONTENTS_SLIME | CONTENTS_WATER) != 0 {
                    //
                    let face1 = face_at(face1num, aasworld);
                    //create a new reachability link
                    let lreach = AAS_AllocReachability(aasworld);
                    if lreach.is_null() {
                        return qfalse;
                    }
                    (*lreach).areanum = area2num;
                    (*lreach).facenum = face1num;
                    (*lreach).edgenum = 0;
                    VectorCopy(start.as_ptr(), (*lreach).start.as_mut_ptr());
                    let plane = plane_at((*face1).planenum ^ side1, aasworld);
                    VectorMA(
                        (*lreach).start.as_ptr(),
                        -INSIDEUNITS as f32,
                        (*plane).normal.as_ptr(),
                        (*lreach).end.as_mut_ptr(),
                    );
                    (*lreach).traveltype = TRAVEL_SWIM;
                    (*lreach).traveltime = 1;
                    //if the volume of the area is rather small
                    if AAS_AreaVolume(area2num, aasworld) < 800.0 {
                        (*lreach).traveltime = (*lreach).traveltime.wrapping_add(200);
                    }
                    //link the reachability
                    link_reach(area1num, lreach, aasworld);
                    aasworld.reach_swim = aasworld.reach_swim.wrapping_add(1);
                    return qtrue;
                }
            }
        }
    }
    qfalse
}

// searches for reachabilities between adjacent areas with equal floor
// heights
pub(crate) unsafe fn AAS_Reachability_EqualFloorHeight(
    area1num: c_int,
    area2num: c_int,
    aasworld: &mut AasWorld,
) -> c_int {
    let mut dir = [0f32; 3];
    let mut start = [0f32; 3];
    let mut end = [0f32; 3];
    let mut normal = [0f32; 3];
    let mut invgravity = [0f32; 3];
    let gravitydirection: [f32; 3] = [0.0, 0.0, -1.0];
    let mut edgevec = [0f32; 3];
    let mut lr: aas_lreachability_t = std::mem::zeroed();

    if AAS_AreaGrounded(area1num, aasworld) == 0 || AAS_AreaGrounded(area2num, aasworld) == 0 {
        return qfalse;
    }

    let area1 = area_at(area1num, aasworld);
    let area2 = area_at(area2num, aasworld);
    //if the areas are not near anough in the x-y direction
    for i in 0..2 {
        if (*area1).mins[i] > (*area2).maxs[i] + 10.0 {
            return qfalse;
        }
        if (*area1).maxs[i] < (*area2).mins[i] - 10.0 {
            return qfalse;
        }
    }
    //if area 2 is too high above area 1
    if (*area2).mins[2] > (*area1).maxs[2] {
        return qfalse;
    }
    //
    VectorCopy(gravitydirection.as_ptr(), invgravity.as_mut_ptr());
    VectorInverse(invgravity.as_mut_ptr());
    //
    let mut bestheight: f32 = 99999.0;
    let mut bestlength: f32 = 0.0;
    let mut foundreach = qfalse;
    memzero(&mut lr); //make the compiler happy
                      //
                      //check if the areas have ground faces with a common edge
                      //if existing use the lowest common edge for a reachability link
    for i in 0..(*area1).numfaces {
        let face1 = face_at(faceindex((*area1).firstface + i, aasworld).wrapping_abs(), aasworld);
        if (*face1).faceflags & FACE_GROUND == 0 {
            continue;
        }
        //
        for j in 0..(*area2).numfaces {
            let face2 = face_at(faceindex((*area2).firstface + j, aasworld).wrapping_abs(), aasworld);
            if (*face2).faceflags & FACE_GROUND == 0 {
                continue;
            }
            //if there is a common edge
            for edgenum1 in 0..(*face1).numedges {
                for edgenum2 in 0..(*face2).numedges {
                    if edgeindex((*face1).firstedge + edgenum1, aasworld).wrapping_abs()
                        != edgeindex((*face2).firstedge + edgenum2, aasworld).wrapping_abs()
                    {
                        continue;
                    }
                    let edgenum = edgeindex((*face1).firstedge + edgenum1, aasworld);
                    let side = (edgenum < 0) as usize;
                    let edge = edge_at(edgenum.wrapping_abs(), aasworld);
                    //get the length of the edge
                    VectorSubtract(vert((*edge).v[1], aasworld), vert((*edge).v[0], aasworld), dir.as_mut_ptr());
                    let length = VectorLength(dir.as_ptr());
                    //get the start point
                    VectorAdd(vert((*edge).v[0], aasworld), vert((*edge).v[1], aasworld), start.as_mut_ptr());
                    VectorScale_d(start.as_ptr(), 0.5, start.as_mut_ptr());
                    VectorCopy(start.as_ptr(), end.as_mut_ptr());
                    //get the end point several units inside area2
                    //and the start point several units inside area1
                    //NOTE: normal is pointing into area2 because the
                    //face edges are stored counter clockwise
                    VectorSubtract(
                        vert((*edge).v[side], aasworld),
                        vert((*edge).v[1 - side], aasworld),
                        edgevec.as_mut_ptr(),
                    );
                    let plane2 = plane_at((*face2).planenum, aasworld);
                    CrossProduct(edgevec.as_ptr(), (*plane2).normal.as_ptr(), normal.as_mut_ptr());
                    VectorNormalize(normal.as_mut_ptr());
                    //
                    VectorMA(end.as_ptr(), INSIDEUNITS_WALKEND as f32, normal.as_ptr(), end.as_mut_ptr());
                    VectorMA_d(start.as_ptr(), INSIDEUNITS_WALKSTART, normal.as_ptr(), start.as_mut_ptr());
                    end[2] = (end[2] as f64 + 0.125) as f32;
                    //
                    let height = DotProduct(invgravity.as_ptr(), start.as_ptr());
                    //get the longest lowest edge
                    if height < bestheight || (height < bestheight + 1.0 && length > bestlength) {
                        bestheight = height;
                        bestlength = length;
                        //create a new reachability link
                        lr.areanum = area2num;
                        lr.facenum = 0;
                        lr.edgenum = edgenum;
                        VectorCopy(start.as_ptr(), lr.start.as_mut_ptr());
                        VectorCopy(end.as_ptr(), lr.end.as_mut_ptr());
                        lr.traveltype = TRAVEL_WALK;
                        lr.traveltime = 1;
                        foundreach = qtrue;
                    }
                }
            }
        }
    }
    if foundreach != 0 {
        //create a new reachability link
        let lreach = AAS_AllocReachability(aasworld);
        if lreach.is_null() {
            return qfalse;
        }
        (*lreach).areanum = lr.areanum;
        (*lreach).facenum = lr.facenum;
        (*lreach).edgenum = lr.edgenum;
        VectorCopy(lr.start.as_ptr(), (*lreach).start.as_mut_ptr());
        VectorCopy(lr.end.as_ptr(), (*lreach).end.as_mut_ptr());
        (*lreach).traveltype = lr.traveltype;
        (*lreach).traveltime = lr.traveltime;
        link_reach(area1num, lreach, aasworld);
        //if going into a crouch area
        if AAS_AreaCrouch(area1num, aasworld) == 0 && AAS_AreaCrouch(area2num, aasworld) != 0 {
            (*lreach).traveltime = us_add_f((*lreach).traveltime, aasworld.aassettings.rs_startcrouch);
        }
        //
        aasworld.reach_equalfloor = aasworld.reach_equalfloor.wrapping_add(1);
        return qtrue;
    }
    qfalse
}

// searches step, barrier, waterjump and walk off ledge reachabilities
pub(crate) unsafe fn AAS_Reachability_Step_Barrier_WaterJump_WalkOffLedge(
    area1num: c_int,
    area2num: c_int,
    aasworld: &mut AasWorld,
) -> c_int {
    let mut areas = [0 as c_int; 10];
    let mut dist: f32;
    let mut dist1: f32;
    let mut dist2: f32;
    let mut diff: f32;
    let mut x1: f32;
    let mut x2: f32;
    let mut x3: f32;
    let mut x4: f32;
    let mut y1: f32;
    let mut y2: f32;
    let mut y3: f32;
    let mut y4: f32;
    let mut tmp: f32;
    let mut y: f32;
    let mut v1 = [0f32; 3];
    let mut v2 = [0f32; 3];
    let mut v3 = [0f32; 3];
    let mut v4 = [0f32; 3];
    let mut tmpv = [0f32; 3];
    let mut p1area1 = [0f32; 3];
    let mut p1area2 = [0f32; 3];
    let mut p2area1 = [0f32; 3];
    let mut p2area2 = [0f32; 3];
    let mut normal = [0f32; 3];
    let mut ort = [0f32; 3];
    let mut edgevec = [0f32; 3];
    let mut start = [0f32; 3];
    let mut end = [0f32; 3];
    let mut dir = [0f32; 3];
    let mut ground_beststart = [0f32; 3];
    let mut ground_bestend = [0f32; 3];
    let mut ground_bestnormal = [0f32; 3];
    let mut water_beststart = [0f32; 3];
    let mut water_bestend = [0f32; 3];
    let mut water_bestnormal = [0f32; 3];
    let invgravity: [f32; 3] = [0.0, 0.0, 1.0];
    let mut testpoint = [0f32; 3];

    //must be able to walk or swim in the first area
    if AAS_AreaGrounded(area1num, aasworld) == 0 && AAS_AreaSwim(area1num, aasworld) == 0 {
        return qfalse;
    }
    //
    if AAS_AreaGrounded(area2num, aasworld) == 0 && AAS_AreaSwim(area2num, aasworld) == 0 {
        return qfalse;
    }
    //
    let area1 = area_at(area1num, aasworld);
    let area2 = area_at(area2num, aasworld);
    //if the first area contains a liquid
    let area1swim = AAS_AreaSwim(area1num, aasworld);
    //if the areas are not near anough in the x-y direction
    for i in 0..2 {
        if (*area1).mins[i] > (*area2).maxs[i] + 10.0 {
            return qfalse;
        }
        if (*area1).maxs[i] < (*area2).mins[i] - 10.0 {
            return qfalse;
        }
    }
    //
    let mut ground_foundreach = qfalse;
    let mut ground_bestdist: f32 = 99999.0;
    let mut ground_bestlength: f32 = 0.0;
    let mut ground_bestarea2groundedgenum = 0;
    //
    let mut water_foundreach = qfalse;
    let mut water_bestdist: f32 = 99999.0;
    let mut water_bestlength: f32 = 0.0;
    let mut water_bestarea2groundedgenum = 0;
    //
    for i in 0..(*area1).numfaces {
        let groundface1num = faceindex((*area1).firstface + i, aasworld);
        let faceside1 = (groundface1num < 0) as c_int;
        let groundface1 = face_at(groundface1num.wrapping_abs(), aasworld);
        //if this isn't a ground face
        if (*groundface1).faceflags & FACE_GROUND == 0 {
            //if we can swim in the first area
            if area1swim != 0 {
                //face plane must be more or less horizontal
                let plane = plane_at((*groundface1).planenum ^ (faceside1 == 0) as c_int, aasworld);
                if (DotProduct((*plane).normal.as_ptr(), invgravity.as_ptr()) as f64) < 0.7 {
                    continue;
                }
            } else {
                //if we can't swim in the area it must be a ground face
                continue;
            }
        }
        //
        for k in 0..(*groundface1).numedges {
            let mut edge1num = edgeindex((*groundface1).firstedge + k, aasworld);
            let mut side1 = (edge1num < 0) as c_int;
            //NOTE: for water faces we must take the side area 1 is
            // on into account because the face is shared and doesn't
            // have to be oriented correctly
            if (*groundface1).faceflags & FACE_GROUND == 0 {
                side1 = (side1 == faceside1) as c_int;
            }
            edge1num = edge1num.wrapping_abs();
            let edge1 = edge_at(edge1num, aasworld);
            //vertexes of the edge
            VectorCopy(vert((*edge1).v[(side1 == 0) as usize], aasworld), v1.as_mut_ptr());
            VectorCopy(vert((*edge1).v[side1 as usize], aasworld), v2.as_mut_ptr());
            //get a vertical plane through the edge
            //NOTE: normal is pointing into area 2 because the
            //face edges are stored counter clockwise
            VectorSubtract(v2.as_ptr(), v1.as_ptr(), edgevec.as_mut_ptr());
            CrossProduct(edgevec.as_ptr(), invgravity.as_ptr(), normal.as_mut_ptr());
            VectorNormalize(normal.as_mut_ptr());
            dist = DotProduct(normal.as_ptr(), v1.as_ptr());
            //check the faces from the second area
            for j in 0..(*area2).numfaces {
                let groundface2 = face_at(faceindex((*area2).firstface + j, aasworld).wrapping_abs(), aasworld);
                //must be a ground face
                if (*groundface2).faceflags & FACE_GROUND == 0 {
                    continue;
                }
                //check the edges of this ground face
                for l in 0..(*groundface2).numedges {
                    let edge2num = edgeindex((*groundface2).firstedge + l, aasworld).wrapping_abs();
                    let edge2 = edge_at(edge2num, aasworld);
                    //vertexes of the edge
                    VectorCopy(vert((*edge2).v[0], aasworld), v3.as_mut_ptr());
                    VectorCopy(vert((*edge2).v[1], aasworld), v4.as_mut_ptr());
                    //check the distance between the two points and the vertical plane
                    //through the edge of area1
                    diff = DotProduct(normal.as_ptr(), v3.as_ptr()) - dist;
                    if (diff as f64) < -0.1 || diff as f64 > 0.1 {
                        continue;
                    }
                    diff = DotProduct(normal.as_ptr(), v4.as_ptr()) - dist;
                    if (diff as f64) < -0.1 || diff as f64 > 0.1 {
                        continue;
                    }
                    //
                    //project the two ground edges into the step side plane
                    //and calculate the shortest distance between the two
                    //edges if they overlap in the direction orthogonal to
                    //the gravity direction
                    CrossProduct(invgravity.as_ptr(), normal.as_ptr(), ort.as_mut_ptr());
                    let _invgravitydot = DotProduct(invgravity.as_ptr(), invgravity.as_ptr());
                    let ortdot = DotProduct(ort.as_ptr(), ort.as_ptr());
                    //projection into the step plane
                    //NOTE: since gravity is vertical this is just the z coordinate
                    y1 = v1[2];
                    y2 = v2[2];
                    y3 = v3[2];
                    y4 = v4[2];
                    //
                    x1 = DotProduct(v1.as_ptr(), ort.as_ptr()) / ortdot;
                    x2 = DotProduct(v2.as_ptr(), ort.as_ptr()) / ortdot;
                    x3 = DotProduct(v3.as_ptr(), ort.as_ptr()) / ortdot;
                    x4 = DotProduct(v4.as_ptr(), ort.as_ptr()) / ortdot;
                    //
                    if x1 > x2 {
                        tmp = x1;
                        x1 = x2;
                        x2 = tmp;
                        tmp = y1;
                        y1 = y2;
                        y2 = tmp;
                        VectorCopy(v1.as_ptr(), tmpv.as_mut_ptr());
                        VectorCopy(v2.as_ptr(), v1.as_mut_ptr());
                        VectorCopy(tmpv.as_ptr(), v2.as_mut_ptr());
                    }
                    if x3 > x4 {
                        tmp = x3;
                        x3 = x4;
                        x4 = tmp;
                        tmp = y3;
                        y3 = y4;
                        y4 = tmp;
                        VectorCopy(v3.as_ptr(), tmpv.as_mut_ptr());
                        VectorCopy(v4.as_ptr(), v3.as_mut_ptr());
                        VectorCopy(tmpv.as_ptr(), v4.as_mut_ptr());
                    }
                    //if the two projected edge lines have no overlap
                    if x2 <= x3 || x4 <= x1 {
                        continue;
                    }
                    //if the two lines fully overlap
                    if (x1 as f64 - 0.5 < x3 as f64 && (x4 as f64) < x2 as f64 + 0.5)
                        && (x3 as f64 - 0.5 < x1 as f64 && (x2 as f64) < x4 as f64 + 0.5)
                    {
                        dist1 = y3 - y1;
                        dist2 = y4 - y2;
                        VectorCopy(v1.as_ptr(), p1area1.as_mut_ptr());
                        VectorCopy(v2.as_ptr(), p2area1.as_mut_ptr());
                        VectorCopy(v3.as_ptr(), p1area2.as_mut_ptr());
                        VectorCopy(v4.as_ptr(), p2area2.as_mut_ptr());
                    } else {
                        //if the points are equal
                        if x1 as f64 > x3 as f64 - 0.1 && (x1 as f64) < x3 as f64 + 0.1 {
                            dist1 = y3 - y1;
                            VectorCopy(v1.as_ptr(), p1area1.as_mut_ptr());
                            VectorCopy(v3.as_ptr(), p1area2.as_mut_ptr());
                        } else if x1 < x3 {
                            y = y1 + (x3 - x1) * (y2 - y1) / (x2 - x1);
                            dist1 = y3 - y;
                            VectorCopy(v3.as_ptr(), p1area1.as_mut_ptr());
                            p1area1[2] = y;
                            VectorCopy(v3.as_ptr(), p1area2.as_mut_ptr());
                        } else {
                            y = y3 + (x1 - x3) * (y4 - y3) / (x4 - x3);
                            dist1 = y - y1;
                            VectorCopy(v1.as_ptr(), p1area1.as_mut_ptr());
                            VectorCopy(v1.as_ptr(), p1area2.as_mut_ptr());
                            p1area2[2] = y;
                        }
                        //if the points are equal
                        if x2 as f64 > x4 as f64 - 0.1 && (x2 as f64) < x4 as f64 + 0.1 {
                            dist2 = y4 - y2;
                            VectorCopy(v2.as_ptr(), p2area1.as_mut_ptr());
                            VectorCopy(v4.as_ptr(), p2area2.as_mut_ptr());
                        } else if x2 < x4 {
                            y = y3 + (x2 - x3) * (y4 - y3) / (x4 - x3);
                            dist2 = y - y2;
                            VectorCopy(v2.as_ptr(), p2area1.as_mut_ptr());
                            VectorCopy(v2.as_ptr(), p2area2.as_mut_ptr());
                            p2area2[2] = y;
                        } else {
                            y = y1 + (x4 - x1) * (y2 - y1) / (x2 - x1);
                            dist2 = y4 - y;
                            VectorCopy(v4.as_ptr(), p2area1.as_mut_ptr());
                            p2area1[2] = y;
                            VectorCopy(v4.as_ptr(), p2area2.as_mut_ptr());
                        }
                    }
                    //if both distances are pretty much equal
                    //then we take the middle of the points
                    if dist1 > dist2 - 1.0 && dist1 < dist2 + 1.0 {
                        dist = dist1;
                        VectorAdd(p1area1.as_ptr(), p2area1.as_ptr(), start.as_mut_ptr());
                        VectorScale_d(start.as_ptr(), 0.5, start.as_mut_ptr());
                        VectorAdd(p1area2.as_ptr(), p2area2.as_ptr(), end.as_mut_ptr());
                        VectorScale_d(end.as_ptr(), 0.5, end.as_mut_ptr());
                    } else if dist1 < dist2 {
                        dist = dist1;
                        VectorCopy(p1area1.as_ptr(), start.as_mut_ptr());
                        VectorCopy(p1area2.as_ptr(), end.as_mut_ptr());
                    } else {
                        dist = dist2;
                        VectorCopy(p2area1.as_ptr(), start.as_mut_ptr());
                        VectorCopy(p2area2.as_ptr(), end.as_mut_ptr());
                    }
                    //get the length of the overlapping part of the edges of the two areas
                    VectorSubtract(p2area2.as_ptr(), p1area2.as_ptr(), dir.as_mut_ptr());
                    let length = VectorLength(dir.as_ptr());
                    //
                    if (*groundface1).faceflags & FACE_GROUND != 0 {
                        //if the vertical distance is smaller
                        if dist < ground_bestdist
                            //or the vertical distance is pretty much the same
                            //but the overlapping part of the edges is longer
                            || (dist < ground_bestdist + 1.0 && length > ground_bestlength)
                        {
                            ground_bestdist = dist;
                            ground_bestlength = length;
                            ground_foundreach = qtrue;
                            ground_bestarea2groundedgenum = edge1num;
                            //best point towards area1
                            VectorCopy(start.as_ptr(), ground_beststart.as_mut_ptr());
                            //normal is pointing into area2
                            VectorCopy(normal.as_ptr(), ground_bestnormal.as_mut_ptr());
                            //best point towards area2
                            VectorCopy(end.as_ptr(), ground_bestend.as_mut_ptr());
                        }
                    } else {
                        //if the vertical distance is smaller
                        if dist < water_bestdist
                            //or the vertical distance is pretty much the same
                            //but the overlapping part of the edges is longer
                            || (dist < water_bestdist + 1.0 && length > water_bestlength)
                        {
                            water_bestdist = dist;
                            water_bestlength = length;
                            water_foundreach = qtrue;
                            water_bestarea2groundedgenum = edge1num;
                            //best point towards area1
                            VectorCopy(start.as_ptr(), water_beststart.as_mut_ptr());
                            //normal is pointing into area2
                            VectorCopy(normal.as_ptr(), water_bestnormal.as_mut_ptr());
                            //best point towards area2
                            VectorCopy(end.as_ptr(), water_bestend.as_mut_ptr());
                        }
                    }
                }
            }
        }
    }
    //
    // NOTE: swim reachabilities are already filtered out
    //
    // Steps
    //
    //check for a step reachability
    if ground_foundreach != 0 {
        //if area2 is higher but lower than the maximum step height
        //NOTE: ground_bestdist >= 0 also catches equal floor reachabilities
        if ground_bestdist >= 0.0 && ground_bestdist < aasworld.aassettings.phys_maxstep {
            //create walk reachability from area1 to area2
            let lreach = AAS_AllocReachability(aasworld);
            if lreach.is_null() {
                return qfalse;
            }
            (*lreach).areanum = area2num;
            (*lreach).facenum = 0;
            (*lreach).edgenum = ground_bestarea2groundedgenum;
            VectorMA_d(
                ground_beststart.as_ptr(),
                INSIDEUNITS_WALKSTART,
                ground_bestnormal.as_ptr(),
                (*lreach).start.as_mut_ptr(),
            );
            VectorMA(
                ground_bestend.as_ptr(),
                INSIDEUNITS_WALKEND as f32,
                ground_bestnormal.as_ptr(),
                (*lreach).end.as_mut_ptr(),
            );
            (*lreach).traveltype = TRAVEL_WALK;
            (*lreach).traveltime = 0; //1;
                                      //if going into a crouch area
            if AAS_AreaCrouch(area1num, aasworld) == 0 && AAS_AreaCrouch(area2num, aasworld) != 0 {
                (*lreach).traveltime = us_add_f((*lreach).traveltime, aasworld.aassettings.rs_startcrouch);
            }
            link_reach(area1num, lreach, aasworld);
            //
            aasworld.reach_step = aasworld.reach_step.wrapping_add(1);
            return qtrue;
        }
    }
    //
    // Water Jumps
    //
    //check for a waterjump reachability
    if water_foundreach != 0 {
        //get a test point a little bit towards area1
        VectorMA(water_bestend.as_ptr(), -INSIDEUNITS as f32, water_bestnormal.as_ptr(), testpoint.as_mut_ptr());
        //go down the maximum waterjump height
        testpoint[2] -= aasworld.aassettings.phys_maxwaterjump;
        //if there IS water the sv_maxwaterjump height below the bestend point
        if (*settings_at(aas_point_area_num(testpoint.as_mut_ptr(), aasworld), aasworld)).areaflags & AREA_LIQUID != 0 {
            //don't create rediculous water jump reachabilities from areas very far below
            //the water surface
            if water_bestdist < aasworld.aassettings.phys_maxwaterjump + 24.0 {
                //waterjumping from or towards a crouch only area is not possible in Quake2
                if ((*settings_at(area1num, aasworld)).presencetype & PRESENCE_NORMAL) != 0
                    && ((*settings_at(area2num, aasworld)).presencetype & PRESENCE_NORMAL) != 0
                {
                    //create water jump reachability from area1 to area2
                    let lreach = AAS_AllocReachability(aasworld);
                    if lreach.is_null() {
                        return qfalse;
                    }
                    (*lreach).areanum = area2num;
                    (*lreach).facenum = 0;
                    (*lreach).edgenum = water_bestarea2groundedgenum;
                    VectorCopy(water_beststart.as_ptr(), (*lreach).start.as_mut_ptr());
                    VectorMA(
                        water_bestend.as_ptr(),
                        INSIDEUNITS_WATERJUMP as f32,
                        water_bestnormal.as_ptr(),
                        (*lreach).end.as_mut_ptr(),
                    );
                    (*lreach).traveltype = TRAVEL_WATERJUMP;
                    (*lreach).traveltime = ftous(aasworld.aassettings.rs_waterjump);
                    link_reach(area1num, lreach, aasworld);
                    //we've got another waterjump reachability
                    aasworld.reach_waterjump = aasworld.reach_waterjump.wrapping_add(1);
                    return qtrue;
                }
            }
        }
    }
    //
    // Barrier Jumps
    //
    //check for a barrier jump reachability
    if ground_foundreach != 0 {
        //if area2 is higher but lower than the maximum barrier jump height
        if ground_bestdist > 0.0 && ground_bestdist < aasworld.aassettings.phys_maxbarrier {
            //if no water in area1 or a very thin layer of water on the ground
            if water_foundreach == 0 || (ground_bestdist - water_bestdist < 16.0) {
                //cannot perform a barrier jump towards or from a crouch area in Quake2
                if AAS_AreaCrouch(area1num, aasworld) == 0 && AAS_AreaCrouch(area2num, aasworld) == 0 {
                    //create barrier jump reachability from area1 to area2
                    let lreach = AAS_AllocReachability(aasworld);
                    if lreach.is_null() {
                        return qfalse;
                    }
                    (*lreach).areanum = area2num;
                    (*lreach).facenum = 0;
                    (*lreach).edgenum = ground_bestarea2groundedgenum;
                    VectorMA_d(
                        ground_beststart.as_ptr(),
                        INSIDEUNITS_WALKSTART,
                        ground_bestnormal.as_ptr(),
                        (*lreach).start.as_mut_ptr(),
                    );
                    VectorMA(
                        ground_bestend.as_ptr(),
                        INSIDEUNITS_WALKEND as f32,
                        ground_bestnormal.as_ptr(),
                        (*lreach).end.as_mut_ptr(),
                    );
                    (*lreach).traveltype = TRAVEL_BARRIERJUMP;
                    (*lreach).traveltime = ftous(aasworld.aassettings.rs_barrierjump); //AAS_BarrierJumpTravelTime();
                    link_reach(area1num, lreach, aasworld);
                    //we've got another barrierjump reachability
                    aasworld.reach_barrier = aasworld.reach_barrier.wrapping_add(1);
                    return qtrue;
                }
            }
        }
    }
    //
    // Walk and Walk Off Ledge
    //
    //check for a walk or walk off ledge reachability
    if ground_foundreach != 0 && ground_bestdist < 0.0 {
        if ground_bestdist > -aasworld.aassettings.phys_maxstep {
            //create walk reachability from area1 to area2
            let lreach = AAS_AllocReachability(aasworld);
            if lreach.is_null() {
                return qfalse;
            }
            (*lreach).areanum = area2num;
            (*lreach).facenum = 0;
            (*lreach).edgenum = ground_bestarea2groundedgenum;
            VectorMA_d(
                ground_beststart.as_ptr(),
                INSIDEUNITS_WALKSTART,
                ground_bestnormal.as_ptr(),
                (*lreach).start.as_mut_ptr(),
            );
            VectorMA(
                ground_bestend.as_ptr(),
                INSIDEUNITS_WALKEND as f32,
                ground_bestnormal.as_ptr(),
                (*lreach).end.as_mut_ptr(),
            );
            (*lreach).traveltype = TRAVEL_WALK;
            (*lreach).traveltime = 1;
            link_reach(area1num, lreach, aasworld);
            //we've got another walk reachability
            aasworld.reach_walk = aasworld.reach_walk.wrapping_add(1);
            return qtrue;
        }
        // if no maximum fall height set or less than the max
        if aasworld.aassettings.rs_maxfallheight == 0.0
            || (ground_bestdist as f64).abs() < aasworld.aassettings.rs_maxfallheight as f64
        {
            //trace a bounding box vertically to check for solids
            VectorMA(
                ground_bestend.as_ptr(),
                INSIDEUNITS as f32,
                ground_bestnormal.as_ptr(),
                ground_bestend.as_mut_ptr(),
            );
            VectorCopy(ground_bestend.as_ptr(), start.as_mut_ptr());
            start[2] = ground_beststart[2];
            VectorCopy(ground_bestend.as_ptr(), end.as_mut_ptr());
            end[2] += 4.0;
            let mut trace = aas_trace_client_b_box(start.as_mut_ptr(), end.as_mut_ptr(), PRESENCE_NORMAL, -1, aasworld);
            //if no solids were found
            if trace.startsolid == 0 && trace.fraction as f64 >= 1.0 {
                //the trace end point must be in the goal area
                trace.endpos[2] += 1.0;
                if aas_point_area_num(trace.endpos.as_mut_ptr(), aasworld) == area2num {
                    //if not going through a cluster portal
                    let numareas = aas_trace_areas(
                        start.as_mut_ptr(),
                        end.as_mut_ptr(),
                        areas.as_mut_ptr(),
                        null_mut(),
                        areas.len() as c_int,
                        aasworld,
                    );
                    let mut i = 0;
                    while i < numareas {
                        if AAS_AreaClusterPortal(areas[i as usize], aasworld) != 0 {
                            break;
                        }
                        i += 1;
                    }
                    if i >= numareas {
                        //create a walk off ledge reachability from area1 to area2
                        let lreach = AAS_AllocReachability(aasworld);
                        if lreach.is_null() {
                            return qfalse;
                        }
                        (*lreach).areanum = area2num;
                        (*lreach).facenum = 0;
                        (*lreach).edgenum = ground_bestarea2groundedgenum;
                        VectorCopy(ground_beststart.as_ptr(), (*lreach).start.as_mut_ptr());
                        VectorCopy(ground_bestend.as_ptr(), (*lreach).end.as_mut_ptr());
                        (*lreach).traveltype = TRAVEL_WALKOFFLEDGE;
                        (*lreach).traveltime = dtous(
                            aasworld.aassettings.rs_startwalkoffledge as f64
                                + (ground_bestdist as f64).abs() * 50.0 / aasworld.aassettings.phys_gravity as f64,
                        );
                        //if falling from too high and not falling into water
                        if AAS_AreaSwim(area2num, aasworld) == 0 && aas_area_jump_pad(area2num, aasworld) == 0 {
                            if AAS_FallDelta(ground_bestdist, aasworld) > aasworld.aassettings.phys_falldelta5 {
                                (*lreach).traveltime =
                                    us_add_f((*lreach).traveltime, aasworld.aassettings.rs_falldamage5);
                            }
                            if AAS_FallDelta(ground_bestdist, aasworld) > aasworld.aassettings.phys_falldelta10 {
                                (*lreach).traveltime =
                                    us_add_f((*lreach).traveltime, aasworld.aassettings.rs_falldamage10);
                            }
                        }
                        link_reach(area1num, lreach, aasworld);
                        //
                        aasworld.reach_walkoffledge = aasworld.reach_walkoffledge.wrapping_add(1);
                        //NOTE: don't create a weapon (rl, bfg) jump reachability here
                        //because it interferes with other reachabilities
                        //like the ladder reachability
                        return qtrue;
                    }
                }
            }
        }
    }
    qfalse
}

// returns the distance between the two vectors
pub(crate) unsafe fn VectorDistance(v1: *mut f32, v2: *mut f32) -> f32 {
    let mut dir = [0f32; 3];
    VectorSubtract(v2, v1, dir.as_mut_ptr());
    VectorLength(dir.as_ptr())
}

// returns true if the first vector is between the last two vectors
pub(crate) unsafe fn VectorBetweenVectors(v: *mut f32, v1: *mut f32, v2: *mut f32) -> c_int {
    let mut dir1 = [0f32; 3];
    let mut dir2 = [0f32; 3];
    VectorSubtract(v, v1, dir1.as_mut_ptr());
    VectorSubtract(v, v2, dir2.as_mut_ptr());
    (DotProduct(dir1.as_ptr(), dir2.as_ptr()) <= 0.0) as c_int
}

// returns the mid point between the two vectors
pub(crate) unsafe fn VectorMiddle(v1: *mut f32, v2: *mut f32, middle: *mut f32) {
    VectorAdd(v1, v2, middle);
    VectorScale_d(middle, 0.5, middle);
}

/// One of AAS_ClosestEdgePoints' four cases: `s` the point on edge v1-v2,
/// `e` the point on edge v3-v4, `dist` their distance.
#[allow(clippy::too_many_arguments)]
unsafe fn closest_edge_case(
    s: *mut f32,
    e: *mut f32,
    dist: f32,
    bestdist: &mut f32,
    beststart1: *mut f32,
    bestend1: *mut f32,
    beststart2: *mut f32,
    bestend2: *mut f32,
) {
    if dist as f64 > *bestdist as f64 - 0.5 && (dist as f64) < *bestdist as f64 + 0.5 {
        let mut dist1 = VectorDistance(beststart1, s);
        let mut dist2 = VectorDistance(beststart2, s);
        if dist1 > dist2 {
            if dist1 > VectorDistance(beststart1, beststart2) {
                VectorCopy(s, beststart2);
            }
        } else if dist2 > VectorDistance(beststart1, beststart2) {
            VectorCopy(s, beststart1);
        }
        dist1 = VectorDistance(bestend1, e);
        dist2 = VectorDistance(bestend2, e);
        if dist1 > dist2 {
            if dist1 > VectorDistance(bestend1, bestend2) {
                VectorCopy(e, bestend2);
            }
        } else if dist2 > VectorDistance(bestend1, bestend2) {
            VectorCopy(e, bestend1);
        }
    } else if dist < *bestdist {
        *bestdist = dist;
        VectorCopy(s, beststart1);
        VectorCopy(s, beststart2);
        VectorCopy(e, bestend1);
        VectorCopy(e, bestend2);
    }
}

/// The vertex case of AAS_ClosestEdgePoints
unsafe fn closest_vertex_case(
    s: *mut f32,
    e: *mut f32,
    bestdist: &mut f32,
    beststart1: *mut f32,
    bestend1: *mut f32,
    beststart2: *mut f32,
    bestend2: *mut f32,
) {
    let dist = VectorDistance(s, e);
    if dist < *bestdist {
        *bestdist = dist;
        VectorCopy(s, beststart1);
        VectorCopy(s, beststart2);
        VectorCopy(e, bestend1);
        VectorCopy(e, bestend2);
    }
}

// calculate a range of points closest to each other on both edges
pub(crate) unsafe fn AAS_ClosestEdgePoints(
    v1: *mut f32,
    v2: *mut f32,
    v3: *mut f32,
    v4: *mut f32,
    plane1: *mut aas_plane_t,
    plane2: *mut aas_plane_t,
    beststart1: *mut f32,
    bestend1: *mut f32,
    beststart2: *mut f32,
    bestend2: *mut f32,
    mut bestdist: f32,
) -> f32 {
    let mut dir1 = [0f32; 3];
    let mut dir2 = [0f32; 3];
    let mut p1 = [0f32; 3];
    let mut p2 = [0f32; 3];
    let mut p3 = [0f32; 3];
    let mut p4 = [0f32; 3];

    //edge vectors
    VectorSubtract(v2, v1, dir1.as_mut_ptr());
    VectorSubtract(v4, v3, dir2.as_mut_ptr());
    //get the horizontal directions
    dir1[2] = 0.0;
    dir2[2] = 0.0;
    //
    // p1 = point on an edge vector of area2 closest to v1
    // p2 = point on an edge vector of area2 closest to v2
    // p3 = point on an edge vector of area1 closest to v3
    // p4 = point on an edge vector of area1 closest to v4
    //
    if dir2[0] != 0.0 {
        let a2 = dir2[1] / dir2[0];
        let b2 = *v3.add(1) - a2 * *v3;
        //point on the edge vector of area2 closest to v1
        p1[0] = (DotProduct(v1, dir2.as_ptr()) - (a2 * dir2[0] + b2 * dir2[1])) / dir2[0];
        p1[1] = a2 * p1[0] + b2;
        //point on the edge vector of area2 closest to v2
        p2[0] = (DotProduct(v2, dir2.as_ptr()) - (a2 * dir2[0] + b2 * dir2[1])) / dir2[0];
        p2[1] = a2 * p2[0] + b2;
    } else {
        //point on the edge vector of area2 closest to v1
        p1[0] = *v3;
        p1[1] = *v1.add(1);
        //point on the edge vector of area2 closest to v2
        p2[0] = *v3;
        p2[1] = *v2.add(1);
    }
    //
    if dir1[0] != 0.0 {
        //
        let a1 = dir1[1] / dir1[0];
        let b1 = *v1.add(1) - a1 * *v1;
        //point on the edge vector of area1 closest to v3
        p3[0] = (DotProduct(v3, dir1.as_ptr()) - (a1 * dir1[0] + b1 * dir1[1])) / dir1[0];
        p3[1] = a1 * p3[0] + b1;
        //point on the edge vector of area1 closest to v4
        p4[0] = (DotProduct(v4, dir1.as_ptr()) - (a1 * dir1[0] + b1 * dir1[1])) / dir1[0];
        p4[1] = a1 * p4[0] + b1;
    } else {
        //point on the edge vector of area1 closest to v3
        p3[0] = *v1;
        p3[1] = *v3.add(1);
        //point on the edge vector of area1 closest to v4
        p4[0] = *v1;
        p4[1] = *v4.add(1);
    }
    //start with zero z-coordinates
    p1[2] = 0.0;
    p2[2] = 0.0;
    p3[2] = 0.0;
    p4[2] = 0.0;
    //calculate the z-coordinates from the ground planes
    p1[2] = ((*plane2).dist - DotProduct((*plane2).normal.as_ptr(), p1.as_ptr())) / (*plane2).normal[2];
    p2[2] = ((*plane2).dist - DotProduct((*plane2).normal.as_ptr(), p2.as_ptr())) / (*plane2).normal[2];
    p3[2] = ((*plane1).dist - DotProduct((*plane1).normal.as_ptr(), p3.as_ptr())) / (*plane1).normal[2];
    p4[2] = ((*plane1).dist - DotProduct((*plane1).normal.as_ptr(), p4.as_ptr())) / (*plane1).normal[2];
    //
    let mut founddist = qfalse;
    //
    if VectorBetweenVectors(p1.as_mut_ptr(), v3, v4) != 0 {
        let dist = VectorDistance(v1, p1.as_mut_ptr());
        closest_edge_case(v1, p1.as_mut_ptr(), dist, &mut bestdist, beststart1, bestend1, beststart2, bestend2);
        founddist = qtrue;
    }
    if VectorBetweenVectors(p2.as_mut_ptr(), v3, v4) != 0 {
        let dist = VectorDistance(v2, p2.as_mut_ptr());
        closest_edge_case(v2, p2.as_mut_ptr(), dist, &mut bestdist, beststart1, bestend1, beststart2, bestend2);
        founddist = qtrue;
    }
    if VectorBetweenVectors(p3.as_mut_ptr(), v1, v2) != 0 {
        let dist = VectorDistance(v3, p3.as_mut_ptr());
        closest_edge_case(p3.as_mut_ptr(), v3, dist, &mut bestdist, beststart1, bestend1, beststart2, bestend2);
        founddist = qtrue;
    }
    if VectorBetweenVectors(p4.as_mut_ptr(), v1, v2) != 0 {
        let dist = VectorDistance(v4, p4.as_mut_ptr());
        closest_edge_case(p4.as_mut_ptr(), v4, dist, &mut bestdist, beststart1, bestend1, beststart2, bestend2);
        founddist = qtrue;
    }
    //if no shortest distance was found the shortest distance
    //is between one of the vertexes of edge1 and one of edge2
    if founddist == 0 {
        closest_vertex_case(v1, v3, &mut bestdist, beststart1, bestend1, beststart2, bestend2);
        closest_vertex_case(v1, v4, &mut bestdist, beststart1, bestend1, beststart2, bestend2);
        closest_vertex_case(v2, v3, &mut bestdist, beststart1, bestend1, beststart2, bestend2);
        closest_vertex_case(v2, v4, &mut bestdist, beststart1, bestend1, beststart2, bestend2);
    }
    bestdist
}

// creates possible jump reachabilities between the areas
// The two closest points on the ground of the areas are calculated
// One of the points will be on an edge of a ground face of area1 and
// one on an edge of a ground face of area2.
// If there is a range of closest points the point in the middle of this range
// is selected.
// Between these two points there must be one or more gaps.
// If the gaps exist a potential jump is predicted.
pub(crate) unsafe fn AAS_Reachability_Jump(area1num: c_int, area2num: c_int, aasworld: &mut AasWorld) -> c_int {
    let traveltype;
    let mut areas = [0 as c_int; 10];
    let mut speed: f32 = 0.0;
    let mut beststart = [0f32; 3];
    let mut beststart2 = [0f32; 3];
    let mut bestend = [0f32; 3];
    let mut bestend2 = [0f32; 3];
    let mut teststart = [0f32; 3];
    let mut testend = [0f32; 3];
    let mut dir = [0f32; 3];
    let mut velocity = [0f32; 3];
    let mut cmdmove = [0f32; 3];
    let up: [f32; 3] = [0.0, 0.0, 1.0];
    let mut sidewards = [0f32; 3];
    let mut move_: aas_clientmove_t = std::mem::zeroed();

    if AAS_AreaGrounded(area1num, aasworld) == 0 || AAS_AreaGrounded(area2num, aasworld) == 0 {
        return qfalse;
    }
    //cannot jump from or to a crouch area
    if AAS_AreaCrouch(area1num, aasworld) != 0 || AAS_AreaCrouch(area2num, aasworld) != 0 {
        return qfalse;
    }
    //
    let area1 = area_at(area1num, aasworld);
    let area2 = area_at(area2num, aasworld);
    //
    let phys_jumpvel = aasworld.aassettings.phys_jumpvel;
    //maximum distance a player can jump
    let maxjumpdistance = 2.0 * AAS_MaxJumpDistance(phys_jumpvel, aasworld);
    //maximum height a player can jump with the given initial z velocity
    let maxjumpheight = AAS_MaxJumpHeight(phys_jumpvel, aasworld);

    //if the areas are not near anough in the x-y direction
    for i in 0..2 {
        if (*area1).mins[i] > (*area2).maxs[i] + maxjumpdistance {
            return qfalse;
        }
        if (*area1).maxs[i] < (*area2).mins[i] - maxjumpdistance {
            return qfalse;
        }
    }
    //if area2 is way to high to jump up to
    if (*area2).mins[2] > (*area1).maxs[2] + maxjumpheight {
        return qfalse;
    }
    //
    let mut bestdist: f32 = 999999.0;
    //
    for i in 0..(*area1).numfaces {
        let face1num = faceindex((*area1).firstface + i, aasworld);
        let face1 = face_at(face1num.wrapping_abs(), aasworld);
        //if not a ground face
        if (*face1).faceflags & FACE_GROUND == 0 {
            continue;
        }
        //
        for j in 0..(*area2).numfaces {
            let face2num = faceindex((*area2).firstface + j, aasworld);
            let face2 = face_at(face2num.wrapping_abs(), aasworld);
            //if not a ground face
            if (*face2).faceflags & FACE_GROUND == 0 {
                continue;
            }
            //
            for k in 0..(*face1).numedges {
                let edge1num = edgeindex((*face1).firstedge + k, aasworld).wrapping_abs();
                let edge1 = edge_at(edge1num, aasworld);
                for l in 0..(*face2).numedges {
                    let edge2num = edgeindex((*face2).firstedge + l, aasworld).wrapping_abs();
                    let edge2 = edge_at(edge2num, aasworld);
                    //calculate the minimum distance between the two edges
                    let v1 = vert((*edge1).v[0], aasworld);
                    let v2 = vert((*edge1).v[1], aasworld);
                    let v3 = vert((*edge2).v[0], aasworld);
                    let v4 = vert((*edge2).v[1], aasworld);
                    //get the ground planes
                    let plane1 = plane_at((*face1).planenum, aasworld);
                    let plane2 = plane_at((*face2).planenum, aasworld);
                    //
                    bestdist = AAS_ClosestEdgePoints(
                        v1,
                        v2,
                        v3,
                        v4,
                        plane1,
                        plane2,
                        beststart.as_mut_ptr(),
                        bestend.as_mut_ptr(),
                        beststart2.as_mut_ptr(),
                        bestend2.as_mut_ptr(),
                        bestdist,
                    );
                }
            }
        }
    }
    VectorMiddle(beststart.as_mut_ptr(), beststart2.as_mut_ptr(), beststart.as_mut_ptr());
    VectorMiddle(bestend.as_mut_ptr(), bestend2.as_mut_ptr(), bestend.as_mut_ptr());
    if bestdist > 4.0 && bestdist < maxjumpdistance {
        // if very close and almost no height difference then the bot can walk
        if bestdist <= 48.0 && ((beststart[2] - bestend[2]) as f64).abs() < 8.0 {
            speed = 400.0;
            traveltype = TRAVEL_WALKOFFLEDGE;
        } else if aas_horizontal_velocity_for_jump(
            0.0,
            beststart.as_mut_ptr(),
            bestend.as_mut_ptr(),
            &mut speed,
            aasworld,
        ) != 0
        {
            //FIXME: why multiply with 1.2???
            speed *= 1.2f32;
            traveltype = TRAVEL_WALKOFFLEDGE;
        } else {
            //get the horizontal speed for the jump, if it isn't possible to calculate this
            //speed (the jump is not possible) then there's no jump reachability created
            if aas_horizontal_velocity_for_jump(
                phys_jumpvel,
                beststart.as_mut_ptr(),
                bestend.as_mut_ptr(),
                &mut speed,
                aasworld,
            ) == 0
            {
                return qfalse;
            }
            speed *= 1.05f32;
            traveltype = TRAVEL_JUMP;
            //
            //NOTE: test if the horizontal distance isn't too small
            VectorSubtract(bestend.as_ptr(), beststart.as_ptr(), dir.as_mut_ptr());
            dir[2] = 0.0;
            if VectorLength(dir.as_ptr()) < 10.0 {
                return qfalse;
            }
        }
        //
        VectorSubtract(bestend.as_ptr(), beststart.as_ptr(), dir.as_mut_ptr());
        VectorNormalize(dir.as_mut_ptr());
        VectorMA(beststart.as_ptr(), 1.0, dir.as_ptr(), teststart.as_mut_ptr());
        //
        VectorCopy(teststart.as_ptr(), testend.as_mut_ptr());
        testend[2] -= 100.0;
        let mut trace =
            aas_trace_client_b_box(teststart.as_mut_ptr(), testend.as_mut_ptr(), PRESENCE_NORMAL, -1, aasworld);
        //
        if trace.startsolid != 0 {
            return qfalse;
        }
        if trace.fraction < 1.0 {
            let plane = plane_at(trace.planenum, aasworld);
            // if the bot can stand on the surface
            if DotProduct((*plane).normal.as_ptr(), up.as_ptr()) as f64 >= 0.7 {
                // if no lava or slime below
                if AAS_PointContents(trace.endpos.as_mut_ptr()) & (CONTENTS_LAVA | CONTENTS_SLIME) == 0
                    && teststart[2] - trace.endpos[2] <= aasworld.aassettings.phys_maxbarrier
                {
                    return qfalse;
                }
            }
        }
        //
        VectorMA(bestend.as_ptr(), -1.0, dir.as_ptr(), teststart.as_mut_ptr());
        //
        VectorCopy(teststart.as_ptr(), testend.as_mut_ptr());
        testend[2] -= 100.0;
        trace = aas_trace_client_b_box(teststart.as_mut_ptr(), testend.as_mut_ptr(), PRESENCE_NORMAL, -1, aasworld);
        //
        if trace.startsolid != 0 {
            return qfalse;
        }
        if trace.fraction < 1.0 {
            let plane = plane_at(trace.planenum, aasworld);
            // if the bot can stand on the surface
            if DotProduct((*plane).normal.as_ptr(), up.as_ptr()) as f64 >= 0.7 {
                // if no lava or slime below
                if AAS_PointContents(trace.endpos.as_mut_ptr()) & (CONTENTS_LAVA | CONTENTS_SLIME) == 0
                    && teststart[2] - trace.endpos[2] <= aasworld.aassettings.phys_maxbarrier
                {
                    return qfalse;
                }
            }
        }
        //
        // get command movement
        VectorClear(cmdmove.as_mut_ptr());
        if (traveltype & TRAVELTYPE_MASK) == TRAVEL_JUMP {
            cmdmove[2] = aasworld.aassettings.phys_jumpvel;
        } else {
            cmdmove[2] = 0.0;
        }
        //
        VectorSubtract(bestend.as_ptr(), beststart.as_ptr(), dir.as_mut_ptr());
        dir[2] = 0.0;
        VectorNormalize(dir.as_mut_ptr());
        CrossProduct(dir.as_ptr(), up.as_ptr(), sidewards.as_mut_ptr());
        //
        let mut stopevent = SE_HITGROUND | SE_ENTERWATER | SE_ENTERSLIME | SE_ENTERLAVA | SE_HITGROUNDDAMAGE;
        if AAS_AreaClusterPortal(area1num, aasworld) == 0 && AAS_AreaClusterPortal(area2num, aasworld) == 0 {
            stopevent |= SE_TOUCHCLUSTERPORTAL;
        }
        //
        let mut i = 0;
        while i < 3 {
            //
            if i == 1 {
                VectorAdd(testend.as_ptr(), sidewards.as_ptr(), testend.as_mut_ptr());
            } else if i == 2 {
                VectorSubtract(bestend.as_ptr(), sidewards.as_ptr(), testend.as_mut_ptr());
            } else {
                VectorCopy(bestend.as_ptr(), testend.as_mut_ptr());
            }
            VectorSubtract(testend.as_ptr(), beststart.as_ptr(), dir.as_mut_ptr());
            dir[2] = 0.0;
            VectorNormalize(dir.as_mut_ptr());
            VectorScale(dir.as_ptr(), speed, velocity.as_mut_ptr());
            //
            aas_predict_client_movement(
                &mut move_,
                -1,
                beststart.as_mut_ptr(),
                PRESENCE_NORMAL,
                qtrue,
                velocity.as_mut_ptr(),
                cmdmove.as_mut_ptr(),
                3,
                30,
                0.1f32,
                stopevent,
                0,
                qfalse,
                aasworld,
            );
            // if prediction time wasn't enough to fully predict the movement
            if move_.frames >= 30 {
                return qfalse;
            }
            // don't enter slime or lava and don't fall from too high
            if move_.stopevent & (SE_ENTERSLIME | SE_ENTERLAVA) != 0 {
                return qfalse;
            }
            // never jump or fall through a cluster portal
            if move_.stopevent & SE_TOUCHCLUSTERPORTAL != 0 {
                return qfalse;
            }
            //the end position should be in area2, also test a little bit back
            //because the predicted jump could have rushed through the area
            VectorMA(move_.endpos.as_ptr(), -64.0, dir.as_ptr(), teststart.as_mut_ptr());
            teststart[2] += 1.0;
            let numareas = aas_trace_areas(
                move_.endpos.as_mut_ptr(),
                teststart.as_mut_ptr(),
                areas.as_mut_ptr(),
                null_mut(),
                areas.len() as c_int,
                aasworld,
            );
            let mut j = 0;
            while j < numareas {
                if areas[j as usize] == area2num {
                    break;
                }
                j += 1;
            }
            if j < numareas {
                break;
            }
            i += 1;
        }
        if i >= 3 {
            return qfalse;
        }
        //
        //create a new reachability link
        let lreach = AAS_AllocReachability(aasworld);
        if lreach.is_null() {
            return qfalse;
        }
        (*lreach).areanum = area2num;
        (*lreach).facenum = 0;
        (*lreach).edgenum = 0;
        VectorCopy(beststart.as_ptr(), (*lreach).start.as_mut_ptr());
        VectorCopy(bestend.as_ptr(), (*lreach).end.as_mut_ptr());
        (*lreach).traveltype = traveltype;

        VectorSubtract(bestend.as_ptr(), beststart.as_ptr(), dir.as_mut_ptr());
        let height = dir[2];
        dir[2] = 0.0;
        if (traveltype & TRAVELTYPE_MASK) == TRAVEL_WALKOFFLEDGE && height > VectorLength(dir.as_ptr()) {
            (*lreach).traveltime =
                ftous(aasworld.aassettings.rs_startwalkoffledge + height * 50.0 / aasworld.aassettings.phys_gravity);
        } else {
            (*lreach).traveltime = ftous(
                aasworld.aassettings.rs_startjump
                    + VectorDistance(bestend.as_mut_ptr(), beststart.as_mut_ptr()) * 240.0
                        / aasworld.aassettings.phys_maxwalkvelocity,
            );
        }
        //
        if aas_area_jump_pad(area2num, aasworld) == 0 {
            if AAS_FallDelta(beststart[2] - bestend[2], aasworld) > aasworld.aassettings.phys_falldelta5 {
                (*lreach).traveltime = us_add_f((*lreach).traveltime, aasworld.aassettings.rs_falldamage5);
            } else if AAS_FallDelta(beststart[2] - bestend[2], aasworld) > aasworld.aassettings.phys_falldelta10 {
                (*lreach).traveltime = us_add_f((*lreach).traveltime, aasworld.aassettings.rs_falldamage10);
            }
        }
        link_reach(area1num, lreach, aasworld);
        //
        if (traveltype & TRAVELTYPE_MASK) == TRAVEL_JUMP {
            aasworld.reach_jump = aasworld.reach_jump.wrapping_add(1);
        } else {
            aasworld.reach_walkoffledge = aasworld.reach_walkoffledge.wrapping_add(1);
        }
    }
    qfalse
}

/// `abs(float) < limit`: the C calls the int `abs`, so the float is
/// truncated to int first (see the module doc)
#[inline]
fn int_abs_lt(f: f32, limit: f64) -> bool {
    (c_ftoi(f).wrapping_abs() as f64) < limit
}

// create a possible ladder reachability from area1 to area2
pub(crate) unsafe fn AAS_Reachability_Ladder(area1num: c_int, mut area2num: c_int, aasworld: &mut AasWorld) -> c_int {
    let mut area1point = [0f32; 3];
    let mut area2point = [0f32; 3];
    let mut v1 = [0f32; 3];
    let mut v2 = [0f32; 3];
    let up: [f32; 3] = [0.0, 0.0, 1.0];
    let mut mid = [0f32; 3];
    let mut lowestpoint = [0f32; 3];
    let mut start = [0f32; 3];
    let mut end = [0f32; 3];
    let mut sharededgevec = [0f32; 3];
    let mut dir = [0f32; 3];

    if AAS_AreaLadder(area1num, aasworld) == 0 || AAS_AreaLadder(area2num, aasworld) == 0 {
        return qfalse;
    }
    //
    let phys_jumpvel = aasworld.aassettings.phys_jumpvel;
    //maximum height a player can jump with the given initial z velocity
    let maxjumpheight = AAS_MaxJumpHeight(phys_jumpvel, aasworld);

    let area1 = area_at(area1num, aasworld);
    let mut area2 = area_at(area2num, aasworld);
    //
    let mut ladderface1: *mut aas_face_t = null_mut();
    let mut ladderface2: *mut aas_face_t = null_mut();
    let mut ladderface1num = 0; //make compiler happy
    let mut ladderface2num = 0; //make compiler happy
    let mut bestface1area: f32 = -9999.0;
    let mut bestface2area: f32 = -9999.0;
    let mut sharededgenum = 0; //make compiler happy
    let mut lowestedgenum = 0; //make compiler happy
                               //
    for i in 0..(*area1).numfaces {
        let face1num = faceindex((*area1).firstface + i, aasworld);
        let face1 = face_at(face1num.wrapping_abs(), aasworld);
        //if not a ladder face
        if (*face1).faceflags & FACE_LADDER == 0 {
            continue;
        }
        //
        for j in 0..(*area2).numfaces {
            let face2num = faceindex((*area2).firstface + j, aasworld);
            let face2 = face_at(face2num.wrapping_abs(), aasworld);
            //if not a ladder face
            if (*face2).faceflags & FACE_LADDER == 0 {
                continue;
            }
            //check if the faces share an edge
            for k in 0..(*face1).numedges {
                let edge1num = edgeindex((*face1).firstedge + k, aasworld);
                let mut l = 0;
                while l < (*face2).numedges {
                    let edge2num = edgeindex((*face2).firstedge + l, aasworld);
                    if edge1num.wrapping_abs() == edge2num.wrapping_abs() {
                        //get the face with the largest area
                        let face1area = AAS_FaceArea(face1, aasworld);
                        let face2area = AAS_FaceArea(face2, aasworld);
                        if face1area > bestface1area && face2area > bestface2area {
                            bestface1area = face1area;
                            bestface2area = face2area;
                            ladderface1 = face1;
                            ladderface2 = face2;
                            ladderface1num = face1num;
                            ladderface2num = face2num;
                            sharededgenum = edge1num;
                        }
                        break;
                    }
                    l += 1;
                }
                if l != (*face2).numedges {
                    break;
                }
            }
        }
    }
    //
    if !ladderface1.is_null() && !ladderface2.is_null() {
        //get the middle of the shared edge
        let sharededge = edge_at(sharededgenum.wrapping_abs(), aasworld);
        let firstv = (sharededgenum < 0) as usize;
        //
        VectorCopy(vert((*sharededge).v[firstv], aasworld), v1.as_mut_ptr());
        VectorCopy(vert((*sharededge).v[1 - firstv], aasworld), v2.as_mut_ptr());
        VectorAdd(v1.as_ptr(), v2.as_ptr(), area1point.as_mut_ptr());
        VectorScale_d(area1point.as_ptr(), 0.5, area1point.as_mut_ptr());
        VectorCopy(area1point.as_ptr(), area2point.as_mut_ptr());
        //
        //if the face plane in area 1 is pretty much vertical
        let mut plane1 = plane_at((*ladderface1).planenum ^ (ladderface1num < 0) as c_int, aasworld);
        let mut plane2 = plane_at((*ladderface2).planenum ^ (ladderface2num < 0) as c_int, aasworld);
        //
        //get the points really into the areas
        VectorSubtract(v2.as_ptr(), v1.as_ptr(), sharededgevec.as_mut_ptr());
        CrossProduct((*plane1).normal.as_ptr(), sharededgevec.as_ptr(), dir.as_mut_ptr());
        VectorNormalize(dir.as_mut_ptr());
        //NOTE: 32 because that's larger than 16 (bot bbox x,y)
        VectorMA(area1point.as_ptr(), -32.0, dir.as_ptr(), area1point.as_mut_ptr());
        VectorMA(area2point.as_ptr(), 32.0, dir.as_ptr(), area2point.as_mut_ptr());
        //
        let ladderface1vertical = int_abs_lt(DotProduct((*plane1).normal.as_ptr(), up.as_ptr()), 0.1);
        let ladderface2vertical = int_abs_lt(DotProduct((*plane2).normal.as_ptr(), up.as_ptr()), 0.1);
        //there's only reachability between vertical ladder faces
        if !ladderface1vertical && !ladderface2vertical {
            return qfalse;
        }
        //if both vertical ladder faces
        if ladderface1vertical && ladderface2vertical
            //and the ladder faces do not make a sharp corner
            && DotProduct((*plane1).normal.as_ptr(), (*plane2).normal.as_ptr()) as f64 > 0.7
            //and the shared edge is not too vertical
            && int_abs_lt(DotProduct(sharededgevec.as_ptr(), up.as_ptr()), 0.7)
        {
            //create a new reachability link
            let mut lreach = AAS_AllocReachability(aasworld);
            if lreach.is_null() {
                return qfalse;
            }
            (*lreach).areanum = area2num;
            (*lreach).facenum = ladderface1num;
            (*lreach).edgenum = sharededgenum.wrapping_abs();
            VectorCopy(area1point.as_ptr(), (*lreach).start.as_mut_ptr());
            VectorMA(area2point.as_ptr(), -3.0, (*plane1).normal.as_ptr(), (*lreach).end.as_mut_ptr());
            (*lreach).traveltype = TRAVEL_LADDER;
            (*lreach).traveltime = 10;
            link_reach(area1num, lreach, aasworld);
            //
            aasworld.reach_ladder = aasworld.reach_ladder.wrapping_add(1);
            //create a new reachability link
            lreach = AAS_AllocReachability(aasworld);
            if lreach.is_null() {
                return qfalse;
            }
            (*lreach).areanum = area1num;
            (*lreach).facenum = ladderface2num;
            (*lreach).edgenum = sharededgenum.wrapping_abs();
            VectorCopy(area2point.as_ptr(), (*lreach).start.as_mut_ptr());
            VectorMA(area1point.as_ptr(), -3.0, (*plane1).normal.as_ptr(), (*lreach).end.as_mut_ptr());
            (*lreach).traveltype = TRAVEL_LADDER;
            (*lreach).traveltime = 10;
            link_reach(area2num, lreach, aasworld);
            //
            aasworld.reach_ladder = aasworld.reach_ladder.wrapping_add(1);
            //
            return qtrue;
        }
        //if the second ladder face is also a ground face
        //create ladder end (just ladder) reachability and
        //walk off a ladder (ledge) reachability
        if ladderface1vertical && ((*ladderface2).faceflags & FACE_GROUND) != 0 {
            //create a new reachability link
            let mut lreach = AAS_AllocReachability(aasworld);
            if lreach.is_null() {
                return qfalse;
            }
            (*lreach).areanum = area2num;
            (*lreach).facenum = ladderface1num;
            (*lreach).edgenum = sharededgenum.wrapping_abs();
            VectorCopy(area1point.as_ptr(), (*lreach).start.as_mut_ptr());
            VectorCopy(area2point.as_ptr(), (*lreach).end.as_mut_ptr());
            (*lreach).end[2] += 16.0;
            VectorMA((*lreach).end.as_ptr(), -15.0, (*plane1).normal.as_ptr(), (*lreach).end.as_mut_ptr());
            (*lreach).traveltype = TRAVEL_LADDER;
            (*lreach).traveltime = 10;
            link_reach(area1num, lreach, aasworld);
            //
            aasworld.reach_ladder = aasworld.reach_ladder.wrapping_add(1);
            //create a new reachability link
            lreach = AAS_AllocReachability(aasworld);
            if lreach.is_null() {
                return qfalse;
            }
            (*lreach).areanum = area1num;
            (*lreach).facenum = ladderface2num;
            (*lreach).edgenum = sharededgenum.wrapping_abs();
            VectorCopy(area2point.as_ptr(), (*lreach).start.as_mut_ptr());
            VectorCopy(area1point.as_ptr(), (*lreach).end.as_mut_ptr());
            (*lreach).traveltype = TRAVEL_WALKOFFLEDGE;
            (*lreach).traveltime = 10;
            link_reach(area2num, lreach, aasworld);
            //
            aasworld.reach_walkoffledge = aasworld.reach_walkoffledge.wrapping_add(1);
            //
            return qtrue;
        }
        //
        if ladderface1vertical {
            //find lowest edge of the ladder face
            lowestpoint[2] = 99999.0;
            for i in 0..(*ladderface1).numedges {
                let edge1num = edgeindex((*ladderface1).firstedge + i, aasworld).wrapping_abs();
                let edge1 = edge_at(edge1num, aasworld);
                //
                VectorCopy(vert((*edge1).v[0], aasworld), v1.as_mut_ptr());
                VectorCopy(vert((*edge1).v[1], aasworld), v2.as_mut_ptr());
                //
                VectorAdd(v1.as_ptr(), v2.as_ptr(), mid.as_mut_ptr());
                VectorScale_d(mid.as_ptr(), 0.5, mid.as_mut_ptr());
                //
                if mid[2] < lowestpoint[2] {
                    VectorCopy(mid.as_ptr(), lowestpoint.as_mut_ptr());
                    lowestedgenum = edge1num;
                }
            }
            //
            plane1 = plane_at((*ladderface1).planenum, aasworld);
            //trace down in the middle of this edge
            VectorMA(lowestpoint.as_ptr(), 5.0, (*plane1).normal.as_ptr(), start.as_mut_ptr());
            VectorCopy(start.as_ptr(), end.as_mut_ptr());
            start[2] += 5.0;
            end[2] -= 100.0;
            //trace without entity collision
            let mut trace = aas_trace_client_b_box(start.as_mut_ptr(), end.as_mut_ptr(), PRESENCE_NORMAL, -1, aasworld);
            //
            trace.endpos[2] += 1.0;
            area2num = aas_point_area_num(trace.endpos.as_mut_ptr(), aasworld);
            //
            area2 = area_at(area2num, aasworld);
            let mut i = 0;
            while i < (*area2).numfaces {
                let face2num = faceindex((*area2).firstface + i, aasworld);
                let face2 = face_at(face2num.wrapping_abs(), aasworld);
                //
                if (*face2).faceflags & FACE_LADDER != 0 {
                    plane2 = plane_at((*face2).planenum, aasworld);
                    if int_abs_lt(DotProduct((*plane2).normal.as_ptr(), up.as_ptr()), 0.1) {
                        break;
                    }
                }
                i += 1;
            }
            //if from another area without vertical ladder faces
            if i >= (*area2).numfaces
                && area2num != area1num
                //the reachabilities shouldn't exist already
                && AAS_ReachabilityExists(area1num, area2num, aasworld) == 0
                && AAS_ReachabilityExists(area2num, area1num, aasworld) == 0
            {
                //if the height is jumpable
                if start[2] - trace.endpos[2] < maxjumpheight {
                    //create a new reachability link
                    let mut lreach = AAS_AllocReachability(aasworld);
                    if lreach.is_null() {
                        return qfalse;
                    }
                    (*lreach).areanum = area2num;
                    (*lreach).facenum = ladderface1num;
                    (*lreach).edgenum = lowestedgenum;
                    VectorCopy(lowestpoint.as_ptr(), (*lreach).start.as_mut_ptr());
                    VectorCopy(trace.endpos.as_ptr(), (*lreach).end.as_mut_ptr());
                    (*lreach).traveltype = TRAVEL_LADDER;
                    (*lreach).traveltime = 10;
                    link_reach(area1num, lreach, aasworld);
                    //
                    aasworld.reach_ladder = aasworld.reach_ladder.wrapping_add(1);
                    //create a new reachability link
                    lreach = AAS_AllocReachability(aasworld);
                    if lreach.is_null() {
                        return qfalse;
                    }
                    (*lreach).areanum = area1num;
                    (*lreach).facenum = ladderface1num;
                    (*lreach).edgenum = lowestedgenum;
                    VectorCopy(trace.endpos.as_ptr(), (*lreach).start.as_mut_ptr());
                    //get the end point a little bit into the ladder
                    VectorMA(lowestpoint.as_ptr(), -5.0, (*plane1).normal.as_ptr(), (*lreach).end.as_mut_ptr());
                    //get the end point a little higher
                    (*lreach).end[2] += 10.0;
                    (*lreach).traveltype = TRAVEL_JUMP;
                    (*lreach).traveltime = 10;
                    link_reach(area2num, lreach, aasworld);
                    //
                    aasworld.reach_jump = aasworld.reach_jump.wrapping_add(1);
                    //
                    return qtrue;
                }
            }
        }
    }
    qfalse
}

pub(crate) unsafe fn AAS_TravelFlagsForTeam(ent: c_int, aasworld: &mut AasWorld) -> c_int {
    let mut notteam: c_int = 0;

    if aas_int_for_bsp_epair_key(ent, cs!("bot_notteam"), &mut notteam, aasworld) == 0 {
        return 0;
    }
    if notteam == 1 {
        return TRAVELFLAG_NOTTEAM1;
    }
    if notteam == 2 {
        return TRAVELFLAG_NOTTEAM2;
    }
    0
}

// create possible teleporter reachabilities
// this is very game dependent.... :(
// classname = trigger_multiple or trigger_teleport
// target = "t1"
// classname = target_teleporter
// targetname = "t1"
// target = "t2"
// classname = misc_teleporter_dest
// targetname = "t2"
pub(crate) unsafe fn AAS_Reachability_Teleport(aasworld: &mut AasWorld) {
    let mut area2num;
    let mut target = [0 as c_char; MAX_EPAIRKEY_U];
    let mut targetname = [0 as c_char; MAX_EPAIRKEY_U];
    let mut classname = [0 as c_char; MAX_EPAIRKEY_U];
    let mut model = [0 as c_char; MAX_EPAIRKEY_U];
    let mut dest;
    let mut angle: f32 = 0.0;
    let mut origin = [0f32; 3];
    let mut destorigin = [0f32; 3];
    let mut mins = [0f32; 3];
    let mut maxs = [0f32; 3];
    let mut end = [0f32; 3];
    let mut angles = [0f32; 3];
    let mut mid = [0f32; 3];
    let mut velocity = [0f32; 3];
    let mut cmdmove = [0f32; 3];
    let mut move_: aas_clientmove_t = std::mem::zeroed();

    let mut ent = aas_next_bsp_entity(0, aasworld);
    while ent != 0 {
        'body: {
            if aas_value_for_bsp_epair_key(ent, cs!("classname"), classname.as_mut_ptr(), MAX_EPAIRKEY, aasworld) == 0 {
                break 'body;
            }
            if strcmp(classname.as_ptr(), c"trigger_multiple".as_ptr()) == 0 {
                aas_value_for_bsp_epair_key(ent, cs!("model"), model.as_mut_ptr(), MAX_EPAIRKEY, aasworld);
                bprint!(PRT_MESSAGE, "trigger_multiple model = \"%s\"\n", model.as_ptr());
                VectorClear(angles.as_mut_ptr());
                AAS_BSPModelMinsMaxsOrigin(
                    atoi(model.as_ptr().add(1)),
                    angles.as_mut_ptr(),
                    mins.as_mut_ptr(),
                    maxs.as_mut_ptr(),
                    origin.as_mut_ptr(),
                );
                //
                if aas_value_for_bsp_epair_key(ent, cs!("target"), target.as_mut_ptr(), MAX_EPAIRKEY, aasworld) == 0 {
                    bprint!(
                        PRT_ERROR,
                        "trigger_multiple at %1.0f %1.0f %1.0f without target\n",
                        origin[0] as f64,
                        origin[1] as f64,
                        origin[2] as f64
                    );
                    break 'body;
                }
                dest = aas_next_bsp_entity(0, aasworld);
                while dest != 0 {
                    if aas_value_for_bsp_epair_key(
                        dest,
                        cs!("classname"),
                        classname.as_mut_ptr(),
                        MAX_EPAIRKEY,
                        aasworld,
                    ) != 0
                        && strcmp(classname.as_ptr(), c"target_teleporter".as_ptr()) == 0
                    {
                        if aas_value_for_bsp_epair_key(
                            dest,
                            cs!("targetname"),
                            targetname.as_mut_ptr(),
                            MAX_EPAIRKEY,
                            aasworld,
                        ) != 0
                            && strcmp(targetname.as_ptr(), target.as_ptr()) == 0
                        {
                            break;
                        }
                    }
                    dest = aas_next_bsp_entity(dest, aasworld);
                }
                if dest == 0 {
                    break 'body;
                }
                if aas_value_for_bsp_epair_key(dest, cs!("target"), target.as_mut_ptr(), MAX_EPAIRKEY, aasworld) == 0 {
                    bprint!(PRT_ERROR, "target_teleporter without target\n");
                    break 'body;
                }
            } else if strcmp(classname.as_ptr(), c"trigger_teleport".as_ptr()) == 0 {
                aas_value_for_bsp_epair_key(ent, cs!("model"), model.as_mut_ptr(), MAX_EPAIRKEY, aasworld);
                bprint!(PRT_MESSAGE, "trigger_teleport model = \"%s\"\n", model.as_ptr());
                VectorClear(angles.as_mut_ptr());
                AAS_BSPModelMinsMaxsOrigin(
                    atoi(model.as_ptr().add(1)),
                    angles.as_mut_ptr(),
                    mins.as_mut_ptr(),
                    maxs.as_mut_ptr(),
                    origin.as_mut_ptr(),
                );
                //
                if aas_value_for_bsp_epair_key(ent, cs!("target"), target.as_mut_ptr(), MAX_EPAIRKEY, aasworld) == 0 {
                    bprint!(
                        PRT_ERROR,
                        "trigger_teleport at %1.0f %1.0f %1.0f without target\n",
                        origin[0] as f64,
                        origin[1] as f64,
                        origin[2] as f64
                    );
                    break 'body;
                }
            } else {
                break 'body;
            }
            //
            dest = aas_next_bsp_entity(0, aasworld);
            while dest != 0 {
                //classname should be misc_teleporter_dest
                //but I've also seen target_position and actually any
                //entity could be used... burp
                if aas_value_for_bsp_epair_key(dest, cs!("targetname"), targetname.as_mut_ptr(), MAX_EPAIRKEY, aasworld)
                    != 0
                    && strcmp(targetname.as_ptr(), target.as_ptr()) == 0
                {
                    break;
                }
                dest = aas_next_bsp_entity(dest, aasworld);
            }
            if dest == 0 {
                bprint!(PRT_ERROR, "teleporter without misc_teleporter_dest (%s)\n", target.as_ptr());
                break 'body;
            }
            if aas_vector_for_bsp_epair_key(dest, cs!("origin"), destorigin.as_mut_ptr(), aasworld) == 0 {
                bprint!(PRT_ERROR, "teleporter destination (%s) without origin\n", target.as_ptr());
                break 'body;
            }
            //
            area2num = aas_point_area_num(destorigin.as_mut_ptr(), aasworld);
            //if not teleported into a teleporter or into a jumppad
            if AAS_AreaTeleporter(area2num, aasworld) == 0 && aas_area_jump_pad(area2num, aasworld) == 0 {
                VectorCopy(destorigin.as_ptr(), end.as_mut_ptr());
                end[2] -= 64.0;
                let mut trace =
                    aas_trace_client_b_box(destorigin.as_mut_ptr(), end.as_mut_ptr(), PRESENCE_CROUCH, -1, aasworld);
                if trace.startsolid != 0 {
                    bprint!(PRT_ERROR, "teleporter destination (%s) in solid\n", target.as_ptr());
                    break 'body;
                }
                // (the area the C computes here is replaced below)
                let _ = aas_point_area_num(trace.endpos.as_mut_ptr(), aasworld);
                //
                {
                    //predict where you'll end up
                    aas_float_for_bsp_epair_key(dest, cs!("angle"), &mut angle, aasworld);
                    if angle != 0.0 {
                        VectorSet(angles.as_mut_ptr(), 0.0, angle, 0.0);
                        AngleVectors(angles.as_ptr(), velocity.as_mut_ptr(), null_mut(), null_mut());
                        VectorScale(velocity.as_ptr(), 400.0, velocity.as_mut_ptr());
                    } else {
                        VectorClear(velocity.as_mut_ptr());
                    }
                    VectorClear(cmdmove.as_mut_ptr());
                    aas_predict_client_movement(
                        &mut move_,
                        -1,
                        destorigin.as_mut_ptr(),
                        PRESENCE_NORMAL,
                        qfalse,
                        velocity.as_mut_ptr(),
                        cmdmove.as_mut_ptr(),
                        0,
                        30,
                        0.1f32,
                        SE_HITGROUND
                            | SE_ENTERWATER
                            | SE_ENTERSLIME
                            | SE_ENTERLAVA
                            | SE_HITGROUNDDAMAGE
                            | SE_TOUCHJUMPPAD
                            | SE_TOUCHTELEPORTER,
                        0,
                        qfalse,
                        aasworld,
                    ); //qtrue);
                    area2num = aas_point_area_num(move_.endpos.as_mut_ptr(), aasworld);
                    if move_.stopevent & (SE_ENTERSLIME | SE_ENTERLAVA) != 0 {
                        bprint!(PRT_WARNING, "teleported into slime or lava at dest %s\n", target.as_ptr());
                    }
                    VectorCopy(move_.endpos.as_ptr(), destorigin.as_mut_ptr());
                }
            }
            //
            VectorAdd(origin.as_ptr(), mins.as_ptr(), mins.as_mut_ptr());
            VectorAdd(origin.as_ptr(), maxs.as_ptr(), maxs.as_mut_ptr());
            //
            VectorAdd(mins.as_ptr(), maxs.as_ptr(), mid.as_mut_ptr());
            VectorScale_d(mid.as_ptr(), 0.5, mid.as_mut_ptr());
            //link an invalid (-1) entity
            let areas = AAS_LinkEntityClientBBox(mins.as_mut_ptr(), maxs.as_mut_ptr(), -1, PRESENCE_CROUCH, aasworld);
            if areas.is_null() {
                bprint!(PRT_MESSAGE, "trigger_multiple not in any area\n");
            }
            //
            let mut link = areas;
            while !link.is_null() {
                //if (!AAS_AreaGrounded(link->areanum)) continue;
                if AAS_AreaTeleporter((*link).areanum, aasworld) != 0 {
                    //
                    let area1num = (*link).areanum;
                    //create a new reachability link
                    let lreach = AAS_AllocReachability(aasworld);
                    if lreach.is_null() {
                        break;
                    }
                    (*lreach).areanum = area2num;
                    (*lreach).facenum = 0;
                    (*lreach).edgenum = 0;
                    VectorCopy(mid.as_ptr(), (*lreach).start.as_mut_ptr());
                    VectorCopy(destorigin.as_ptr(), (*lreach).end.as_mut_ptr());
                    (*lreach).traveltype = TRAVEL_TELEPORT;
                    (*lreach).traveltype |= AAS_TravelFlagsForTeam(ent, aasworld);
                    (*lreach).traveltime = ftous(aasworld.aassettings.rs_teleport);
                    link_reach(area1num, lreach, aasworld);
                    //
                    aasworld.reach_teleport = aasworld.reach_teleport.wrapping_add(1);
                }
                link = (*link).next_area;
            }
            //unlink the invalid entity
            AAS_UnlinkFromAreas(areas, aasworld);
        }
        ent = aas_next_bsp_entity(ent, aasworld);
    }
}

// create possible elevator (func_plat) reachabilities
// this is very game dependent.... :(
pub(crate) unsafe fn AAS_Reachability_Elevator(aasworld: &mut AasWorld) {
    let mut lip: f32 = 0.0;
    let mut height: f32 = 0.0;
    let mut speed: f32 = 0.0;
    let mut model = [0 as c_char; MAX_EPAIRKEY_U];
    let mut classname = [0 as c_char; MAX_EPAIRKEY_U];
    let mut mins = [0f32; 3];
    let mut maxs = [0f32; 3];
    let mut origin = [0f32; 3];
    let mut angles: [f32; 3] = [0.0, 0.0, 0.0];
    let mut pos1 = [0f32; 3];
    let mut pos2 = [0f32; 3];
    let mut mids = [0f32; 3];
    let mut platbottom = [0f32; 3];
    let mut plattop = [0f32; 3];
    let mut bottomorg = [0f32; 3];
    let mut toporg = [0f32; 3];
    let mut start = [0f32; 3];
    let mut end = [0f32; 3];
    let mut dir = [0f32; 3];
    let mut xvals = [0f32; 8];
    let mut yvals = [0f32; 8];
    let mut xvals_top = [0f32; 8];
    let mut yvals_top = [0f32; 8];

    let mut ent = aas_next_bsp_entity(0, aasworld);
    while ent != 0 {
        'body: {
            if aas_value_for_bsp_epair_key(ent, cs!("classname"), classname.as_mut_ptr(), MAX_EPAIRKEY, aasworld) == 0 {
                break 'body;
            }
            if strcmp(classname.as_ptr(), c"func_plat".as_ptr()) != 0 {
                break 'body;
            }
            if aas_value_for_bsp_epair_key(ent, cs!("model"), model.as_mut_ptr(), MAX_EPAIRKEY, aasworld) == 0 {
                bprint!(PRT_ERROR, "func_plat without model\n");
                break 'body;
            }
            //get the model number, and skip the leading *
            let modelnum = atoi(model.as_ptr().add(1));
            if modelnum <= 0 {
                bprint!(PRT_ERROR, "func_plat with invalid model number\n");
                break 'body;
            }
            //get the mins, maxs and origin of the model
            //NOTE: the origin is usually (0,0,0) and the mins and maxs
            //      are the absolute mins and maxs
            AAS_BSPModelMinsMaxsOrigin(
                modelnum,
                angles.as_mut_ptr(),
                mins.as_mut_ptr(),
                maxs.as_mut_ptr(),
                origin.as_mut_ptr(),
            );
            //
            aas_vector_for_bsp_epair_key(ent, cs!("origin"), origin.as_mut_ptr(), aasworld);
            //pos1 is the top position, pos2 is the bottom
            VectorCopy(origin.as_ptr(), pos1.as_mut_ptr());
            VectorCopy(origin.as_ptr(), pos2.as_mut_ptr());
            //get the lip of the plat
            aas_float_for_bsp_epair_key(ent, cs!("lip"), &mut lip, aasworld);
            if lip == 0.0 {
                lip = 8.0;
            }
            //get the movement height of the plat
            aas_float_for_bsp_epair_key(ent, cs!("height"), &mut height, aasworld);
            if height == 0.0 {
                height = (maxs[2] - mins[2]) - lip;
            }
            //get the speed of the plat
            aas_float_for_bsp_epair_key(ent, cs!("speed"), &mut speed, aasworld);
            if speed == 0.0 {
                speed = 200.0;
            }
            //get bottom position below pos1
            pos2[2] -= height;
            //
            //get a point just above the plat in the bottom position
            VectorAdd(mins.as_ptr(), maxs.as_ptr(), mids.as_mut_ptr());
            VectorMA_d(pos2.as_ptr(), 0.5, mids.as_ptr(), platbottom.as_mut_ptr());
            platbottom[2] = maxs[2] - (pos1[2] - pos2[2]) + 2.0;
            //get a point just above the plat in the top position
            VectorAdd(mins.as_ptr(), maxs.as_ptr(), mids.as_mut_ptr());
            VectorMA_d(pos2.as_ptr(), 0.5, mids.as_ptr(), plattop.as_mut_ptr());
            plattop[2] = maxs[2] + 2.0;
            //
            //get the mins and maxs a little larger
            for i in 0..3 {
                mins[i] -= 1.0;
                maxs[i] += 1.0;
            }
            //
            VectorAdd(mins.as_ptr(), maxs.as_ptr(), mids.as_mut_ptr());
            VectorScale_d(mids.as_ptr(), 0.5, mids.as_mut_ptr());
            //
            xvals[0] = mins[0];
            xvals[1] = mids[0];
            xvals[2] = maxs[0];
            xvals[3] = mids[0];
            yvals[0] = mids[1];
            yvals[1] = maxs[1];
            yvals[2] = mids[1];
            yvals[3] = mins[1];
            //
            xvals[4] = mins[0];
            xvals[5] = maxs[0];
            xvals[6] = maxs[0];
            xvals[7] = mins[0];
            yvals[4] = maxs[1];
            yvals[5] = maxs[1];
            yvals[6] = mins[1];
            yvals[7] = mins[1];
            //find adjacent areas around the bottom of the plat
            for i in 0..9usize {
                let mut area1num;
                if i < 8 {
                    //check at the sides of the plat
                    bottomorg[0] = origin[0] + xvals[i];
                    bottomorg[1] = origin[1] + yvals[i];
                    bottomorg[2] = platbottom[2] + 16.0;
                    //get a grounded or swim area near the plat in the bottom position
                    area1num = aas_point_area_num(bottomorg.as_mut_ptr(), aasworld);
                    let mut k = 0;
                    while k < 16 {
                        if area1num != 0
                            && (AAS_AreaGrounded(area1num, aasworld) != 0 || AAS_AreaSwim(area1num, aasworld) != 0)
                        {
                            break;
                        }
                        bottomorg[2] += 4.0;
                        area1num = aas_point_area_num(bottomorg.as_mut_ptr(), aasworld);
                        k += 1;
                    }
                    //if in solid
                    if k >= 16 {
                        continue;
                    }
                } else {
                    //at the middle of the plat
                    VectorCopy(plattop.as_ptr(), bottomorg.as_mut_ptr());
                    bottomorg[2] += 24.0;
                    area1num = aas_point_area_num(bottomorg.as_mut_ptr(), aasworld);
                    if area1num == 0 {
                        continue;
                    }
                    VectorCopy(platbottom.as_ptr(), bottomorg.as_mut_ptr());
                    bottomorg[2] += 24.0;
                }
                //look at adjacent areas around the top of the plat
                //make larger steps to outside the plat everytime
                let mut n = 0;
                while n < 3 {
                    for k in 0..3 {
                        mins[k] -= 4.0;
                        maxs[k] += 4.0;
                    }
                    xvals_top[0] = mins[0];
                    xvals_top[1] = mids[0];
                    xvals_top[2] = maxs[0];
                    xvals_top[3] = mids[0];
                    yvals_top[0] = mids[1];
                    yvals_top[1] = maxs[1];
                    yvals_top[2] = mids[1];
                    yvals_top[3] = mins[1];
                    //
                    xvals_top[4] = mins[0];
                    xvals_top[5] = maxs[0];
                    xvals_top[6] = maxs[0];
                    xvals_top[7] = mins[0];
                    yvals_top[4] = maxs[1];
                    yvals_top[5] = maxs[1];
                    yvals_top[6] = mins[1];
                    yvals_top[7] = mins[1];
                    //
                    for j in 0..8usize {
                        toporg[0] = origin[0] + xvals_top[j];
                        toporg[1] = origin[1] + yvals_top[j];
                        toporg[2] = plattop[2] + 16.0;
                        //get a grounded or swim area near the plat in the top position
                        let mut area2num = aas_point_area_num(toporg.as_mut_ptr(), aasworld);
                        let mut l = 0;
                        while l < 16 {
                            if area2num != 0
                                && (AAS_AreaGrounded(area2num, aasworld) != 0 || AAS_AreaSwim(area2num, aasworld) != 0)
                            {
                                VectorCopy(plattop.as_ptr(), start.as_mut_ptr());
                                start[2] += 32.0;
                                VectorCopy(toporg.as_ptr(), end.as_mut_ptr());
                                end[2] += 1.0;
                                let trace = aas_trace_client_b_box(
                                    start.as_mut_ptr(),
                                    end.as_mut_ptr(),
                                    PRESENCE_CROUCH,
                                    -1,
                                    aasworld,
                                );
                                if trace.fraction >= 1.0 {
                                    break;
                                }
                            }
                            toporg[2] += 4.0;
                            area2num = aas_point_area_num(toporg.as_mut_ptr(), aasworld);
                            l += 1;
                        }
                        //if in solid
                        if l >= 16 {
                            continue;
                        }
                        //never create a reachability in the same area
                        if area2num == area1num {
                            continue;
                        }
                        //if the area isn't grounded
                        if AAS_AreaGrounded(area2num, aasworld) == 0 {
                            continue;
                        }
                        //if there already exists reachability between the areas
                        if AAS_ReachabilityExists(area1num, area2num, aasworld) != 0 {
                            continue;
                        }
                        //if the reachability start is within the elevator bounding box
                        VectorSubtract(bottomorg.as_ptr(), platbottom.as_ptr(), dir.as_mut_ptr());
                        VectorNormalize(dir.as_mut_ptr());
                        dir[0] = bottomorg[0] + 24.0 * dir[0];
                        dir[1] = bottomorg[1] + 24.0 * dir[1];
                        dir[2] = bottomorg[2];
                        //
                        let mut p = 0;
                        while p < 3 {
                            if dir[p] < origin[p] + mins[p] || dir[p] > origin[p] + maxs[p] {
                                break;
                            }
                            p += 1;
                        }
                        if p >= 3 {
                            continue;
                        }
                        //create a new reachability link
                        let lreach = AAS_AllocReachability(aasworld);
                        if lreach.is_null() {
                            continue;
                        }
                        (*lreach).areanum = area2num;
                        //the facenum is the model number
                        (*lreach).facenum = modelnum;
                        //the edgenum is the height
                        (*lreach).edgenum = c_ftoi(height);
                        //
                        VectorCopy(dir.as_ptr(), (*lreach).start.as_mut_ptr());
                        VectorCopy(toporg.as_ptr(), (*lreach).end.as_mut_ptr());
                        (*lreach).traveltype = TRAVEL_ELEVATOR;
                        (*lreach).traveltype |= AAS_TravelFlagsForTeam(ent, aasworld);
                        (*lreach).traveltime = ftous(aasworld.aassettings.rs_startelevator + height * 100.0 / speed);
                        link_reach(area1num, lreach, aasworld);
                        //don't go any further to the outside
                        n = 9999;
                        //
                        aasworld.reach_elevator = aasworld.reach_elevator.wrapping_add(1);
                    }
                    n += 1;
                }
            }
        }
        ent = aas_next_bsp_entity(ent, aasworld);
    }
}

pub(crate) unsafe fn AAS_FindFaceReachabilities(
    facepoints: *mut vec3_t,
    numpoints: c_int,
    plane: *mut aas_plane_t,
    towardsface: c_int,
    aasworld: &mut AasWorld,
) -> *mut aas_lreachability_t {
    let mut speed: f32 = 0.0;
    let mut beststart = [0f32; 3];
    let mut beststart2 = [0f32; 3];
    let mut bestend = [0f32; 3];
    let mut bestend2 = [0f32; 3];
    let mut tmp = [0f32; 3];
    let mut hordir = [0f32; 3];
    let mut testpoint = [0f32; 3];

    //
    let mut lreachabilities: *mut aas_lreachability_t = null_mut();
    let mut bestfacenum = 0;
    let mut bestfaceplane: *mut aas_plane_t = null_mut();
    //
    for i in 1..aasworld.numareas {
        let area = area_at(i, aasworld);
        // get the shortest distance between one of the func_bob start edges and
        // one of the face edges of area1
        let mut bestdist: f32 = 999999.0;
        for j in 0..(*area).numfaces {
            let facenum = faceindex((*area).firstface + j, aasworld);
            let face = face_at(facenum.wrapping_abs(), aasworld);
            //if not a ground face
            if (*face).faceflags & FACE_GROUND == 0 {
                continue;
            }
            //get the ground planes
            let faceplane = plane_at((*face).planenum, aasworld);
            //
            for k in 0..(*face).numedges {
                let edgenum = edgeindex((*face).firstedge + k, aasworld).wrapping_abs();
                let edge = edge_at(edgenum, aasworld);
                //calculate the minimum distance between the two edges
                let v1 = vert((*edge).v[0], aasworld);
                let v2 = vert((*edge).v[1], aasworld);
                //
                for l in 0..numpoints {
                    let v3 = (*facepoints.offset(l as isize)).as_mut_ptr();
                    let v4 = (*facepoints.offset(((l + 1) % numpoints) as isize)).as_mut_ptr();
                    let dist = AAS_ClosestEdgePoints(
                        v1,
                        v2,
                        v3,
                        v4,
                        faceplane,
                        plane,
                        beststart.as_mut_ptr(),
                        bestend.as_mut_ptr(),
                        beststart2.as_mut_ptr(),
                        bestend2.as_mut_ptr(),
                        bestdist,
                    );
                    if dist < bestdist {
                        bestfacenum = facenum;
                        bestfaceplane = faceplane;
                        bestdist = dist;
                    }
                }
            }
        }
        //
        if bestdist > 192.0 {
            continue;
        }
        //
        VectorMiddle(beststart.as_mut_ptr(), beststart2.as_mut_ptr(), beststart.as_mut_ptr());
        VectorMiddle(bestend.as_mut_ptr(), bestend2.as_mut_ptr(), bestend.as_mut_ptr());
        //
        if towardsface == 0 {
            VectorCopy(beststart.as_ptr(), tmp.as_mut_ptr());
            VectorCopy(bestend.as_ptr(), beststart.as_mut_ptr());
            VectorCopy(tmp.as_ptr(), bestend.as_mut_ptr());
        }
        //
        VectorSubtract(bestend.as_ptr(), beststart.as_ptr(), hordir.as_mut_ptr());
        hordir[2] = 0.0;
        let hordist = VectorLength(hordir.as_ptr());
        //
        if hordist > 2.0 * AAS_MaxJumpDistance(aasworld.aassettings.phys_jumpvel, aasworld) {
            continue;
        }
        //the end point should not be significantly higher than the start point
        if bestend[2] - 32.0 > beststart[2] {
            continue;
        }
        //don't fall down too far
        if bestend[2] < beststart[2] - 128.0 {
            continue;
        }
        //the distance should not be too far
        if hordist > 32.0 {
            //check for walk off ledge
            if aas_horizontal_velocity_for_jump(0.0, beststart.as_mut_ptr(), bestend.as_mut_ptr(), &mut speed, aasworld)
                == 0
            {
                continue;
            }
        }
        //
        beststart[2] += 1.0;
        bestend[2] += 1.0;
        //
        if towardsface != 0 {
            VectorCopy(bestend.as_ptr(), testpoint.as_mut_ptr());
        } else {
            VectorCopy(beststart.as_ptr(), testpoint.as_mut_ptr());
        }
        testpoint[2] = 0.0;
        testpoint[2] = ((*bestfaceplane).dist - DotProduct((*bestfaceplane).normal.as_ptr(), testpoint.as_ptr()))
            / (*bestfaceplane).normal[2];
        //
        if AAS_PointInsideFace(bestfacenum, testpoint.as_mut_ptr(), 0.1f32, aasworld) == 0 {
            //if the faces are not overlapping then only go down
            if bestend[2] - 16.0 > beststart[2] {
                continue;
            }
        }
        let lreach = AAS_AllocReachability(aasworld);
        if lreach.is_null() {
            return lreachabilities;
        }
        (*lreach).areanum = i;
        (*lreach).facenum = 0;
        (*lreach).edgenum = 0;
        VectorCopy(beststart.as_ptr(), (*lreach).start.as_mut_ptr());
        VectorCopy(bestend.as_ptr(), (*lreach).end.as_mut_ptr());
        (*lreach).traveltype = 0;
        (*lreach).traveltime = 0;
        (*lreach).next = lreachabilities;
        lreachabilities = lreach;
        if towardsface != 0 {
            AAS_PermanentLine((*lreach).start.as_mut_ptr(), (*lreach).end.as_mut_ptr(), 1);
        } else {
            AAS_PermanentLine((*lreach).start.as_mut_ptr(), (*lreach).end.as_mut_ptr(), 2);
        }
    }
    lreachabilities
}

pub(crate) unsafe fn AAS_Reachability_FuncBobbing(aasworld: &mut AasWorld) {
    let mut spawnflags: c_int = 0;
    let mut areas = [0 as c_int; 10];
    let mut classname = [0 as c_char; MAX_EPAIRKEY_U];
    let mut model = [0 as c_char; MAX_EPAIRKEY_U];
    let mut origin = [0f32; 3];
    let mut move_end = [0f32; 3];
    let mut move_start = [0f32; 3];
    let mut move_start_top = [0f32; 3];
    let mut move_end_top = [0f32; 3];
    let mut mins = [0f32; 3];
    let mut maxs = [0f32; 3];
    let mut angles: [f32; 3] = [0.0, 0.0, 0.0];
    let mut start_edgeverts = [[0f32; 3]; 4];
    let mut end_edgeverts = [[0f32; 3]; 4];
    let mut mid = [0f32; 3];
    let mut org = [0f32; 3];
    let mut start = [0f32; 3];
    let mut end = [0f32; 3];
    let mut dir = [0f32; 3];
    let mut points = [[0f32; 3]; 10];
    let mut height: f32 = 0.0;
    let mut start_plane: aas_plane_t = std::mem::zeroed();
    let mut end_plane: aas_plane_t = std::mem::zeroed();

    let mut ent = aas_next_bsp_entity(0, aasworld);
    while ent != 0 {
        'body: {
            if aas_value_for_bsp_epair_key(ent, cs!("classname"), classname.as_mut_ptr(), MAX_EPAIRKEY, aasworld) == 0 {
                break 'body;
            }
            if strcmp(classname.as_ptr(), c"func_bobbing".as_ptr()) != 0 {
                break 'body;
            }
            aas_float_for_bsp_epair_key(ent, cs!("height"), &mut height, aasworld);
            if height == 0.0 {
                height = 32.0;
            }
            //
            if aas_value_for_bsp_epair_key(ent, cs!("model"), model.as_mut_ptr(), MAX_EPAIRKEY, aasworld) == 0 {
                bprint!(PRT_ERROR, "func_bobbing without model\n");
                break 'body;
            }
            //get the model number, and skip the leading *
            let modelnum = atoi(model.as_ptr().add(1));
            if modelnum <= 0 {
                bprint!(PRT_ERROR, "func_bobbing with invalid model number\n");
                break 'body;
            }
            //if the entity has an origin set then use it
            if aas_vector_for_bsp_epair_key(ent, cs!("origin"), origin.as_mut_ptr(), aasworld) == 0 {
                VectorSet(origin.as_mut_ptr(), 0.0, 0.0, 0.0);
            }
            //
            AAS_BSPModelMinsMaxsOrigin(modelnum, angles.as_mut_ptr(), mins.as_mut_ptr(), maxs.as_mut_ptr(), null_mut());
            //
            VectorAdd(mins.as_ptr(), origin.as_ptr(), mins.as_mut_ptr());
            VectorAdd(maxs.as_ptr(), origin.as_ptr(), maxs.as_mut_ptr());
            //
            VectorAdd(mins.as_ptr(), maxs.as_ptr(), mid.as_mut_ptr());
            VectorScale_d(mid.as_ptr(), 0.5, mid.as_mut_ptr());
            VectorCopy(mid.as_ptr(), origin.as_mut_ptr());
            //
            VectorCopy(origin.as_ptr(), move_end.as_mut_ptr());
            VectorCopy(origin.as_ptr(), move_start.as_mut_ptr());
            //
            aas_int_for_bsp_epair_key(ent, cs!("spawnflags"), &mut spawnflags, aasworld);
            // set the axis of bobbing
            let axis: usize = if spawnflags & 1 != 0 {
                0
            } else if spawnflags & 2 != 0 {
                1
            } else {
                2
            };
            //
            move_start[axis] -= height;
            move_end[axis] += height;
            //
            Log_Write!(
                c"funcbob model %d, start = {%1.1f, %1.1f, %1.1f} end = {%1.1f, %1.1f, %1.1f}\n".as_ptr(),
                modelnum,
                move_start[0] as f64,
                move_start[1] as f64,
                move_start[2] as f64,
                move_end[0] as f64,
                move_end[1] as f64,
                move_end[2] as f64,
            );
            //
            for v in start_edgeverts.iter_mut() {
                VectorCopy(move_start.as_ptr(), v.as_mut_ptr());
                v[2] += maxs[2] - mid[2]; //+ bbox maxs z
                v[2] += 24.0; //+ player origin to ground dist
            }
            start_edgeverts[0][0] += maxs[0] - mid[0];
            start_edgeverts[0][1] += maxs[1] - mid[1];
            start_edgeverts[1][0] += maxs[0] - mid[0];
            start_edgeverts[1][1] += mins[1] - mid[1];
            start_edgeverts[2][0] += mins[0] - mid[0];
            start_edgeverts[2][1] += mins[1] - mid[1];
            start_edgeverts[3][0] += mins[0] - mid[0];
            start_edgeverts[3][1] += maxs[1] - mid[1];
            //
            start_plane.dist = start_edgeverts[0][2];
            VectorSet(start_plane.normal.as_mut_ptr(), 0.0, 0.0, 1.0);
            //
            for v in end_edgeverts.iter_mut() {
                VectorCopy(move_end.as_ptr(), v.as_mut_ptr());
                v[2] += maxs[2] - mid[2]; //+ bbox maxs z
                v[2] += 24.0; //+ player origin to ground dist
            }
            end_edgeverts[0][0] += maxs[0] - mid[0];
            end_edgeverts[0][1] += maxs[1] - mid[1];
            end_edgeverts[1][0] += maxs[0] - mid[0];
            end_edgeverts[1][1] += mins[1] - mid[1];
            end_edgeverts[2][0] += mins[0] - mid[0];
            end_edgeverts[2][1] += mins[1] - mid[1];
            end_edgeverts[3][0] += mins[0] - mid[0];
            end_edgeverts[3][1] += maxs[1] - mid[1];
            //
            end_plane.dist = end_edgeverts[0][2];
            VectorSet(end_plane.normal.as_mut_ptr(), 0.0, 0.0, 1.0);
            //
            VectorCopy(move_start.as_ptr(), move_start_top.as_mut_ptr());
            move_start_top[2] += maxs[2] - mid[2] + 24.0; //+ bbox maxs z
            VectorCopy(move_end.as_ptr(), move_end_top.as_mut_ptr());
            move_end_top[2] += maxs[2] - mid[2] + 24.0; //+ bbox maxs z
                                                        //
            if aas_point_area_num(move_start_top.as_mut_ptr(), aasworld) == 0 {
                break 'body;
            }
            if aas_point_area_num(move_end_top.as_mut_ptr(), aasworld) == 0 {
                break 'body;
            }
            //
            for i in 0..2 {
                let firststartreach;
                let firstendreach;
                //
                if i == 0 {
                    firststartreach =
                        AAS_FindFaceReachabilities(start_edgeverts.as_mut_ptr(), 4, &mut start_plane, qtrue, aasworld);
                    firstendreach =
                        AAS_FindFaceReachabilities(end_edgeverts.as_mut_ptr(), 4, &mut end_plane, qfalse, aasworld);
                } else {
                    firststartreach =
                        AAS_FindFaceReachabilities(end_edgeverts.as_mut_ptr(), 4, &mut end_plane, qtrue, aasworld);
                    firstendreach =
                        AAS_FindFaceReachabilities(start_edgeverts.as_mut_ptr(), 4, &mut start_plane, qfalse, aasworld);
                }
                //
                //create reachabilities from start to end
                let mut startreach = firststartreach;
                while !startreach.is_null() {
                    let nextstartreach = (*startreach).next;
                    //
                    let mut endreach = firstendreach;
                    while !endreach.is_null() {
                        let nextendreach = (*endreach).next;
                        'pair: {
                            //
                            Log_Write!(
                                c"funcbob reach from area %d to %d\n".as_ptr(),
                                (*startreach).areanum,
                                (*endreach).areanum,
                            );
                            //
                            //
                            if i == 0 {
                                VectorCopy(move_start_top.as_ptr(), org.as_mut_ptr());
                            } else {
                                VectorCopy(move_end_top.as_ptr(), org.as_mut_ptr());
                            }
                            VectorSubtract((*startreach).start.as_ptr(), org.as_ptr(), dir.as_mut_ptr());
                            dir[2] = 0.0;
                            VectorNormalize(dir.as_mut_ptr());
                            VectorCopy((*startreach).start.as_ptr(), start.as_mut_ptr());
                            VectorMA((*startreach).start.as_ptr(), 1.0, dir.as_ptr(), start.as_mut_ptr());
                            start[2] += 1.0;
                            VectorMA((*startreach).start.as_ptr(), 16.0, dir.as_ptr(), end.as_mut_ptr());
                            end[2] += 1.0;
                            //
                            let numareas = aas_trace_areas(
                                start.as_mut_ptr(),
                                end.as_mut_ptr(),
                                areas.as_mut_ptr(),
                                points.as_mut_ptr(),
                                10,
                                aasworld,
                            );
                            if numareas <= 0 {
                                break 'pair;
                            }
                            if numareas > 1 {
                                VectorCopy(points[1].as_ptr(), (*startreach).start.as_mut_ptr());
                            } else {
                                VectorCopy(end.as_ptr(), (*startreach).start.as_mut_ptr());
                            }
                            //
                            if aas_point_area_num((*startreach).start.as_mut_ptr(), aasworld) == 0 {
                                break 'pair;
                            }
                            if aas_point_area_num((*endreach).end.as_mut_ptr(), aasworld) == 0 {
                                break 'pair;
                            }
                            //
                            let lreach = AAS_AllocReachability(aasworld);
                            // the C does not check for a full heap here
                            if lreach.is_null() {
                                break 'pair;
                            }
                            (*lreach).areanum = (*endreach).areanum;
                            if i == 0 {
                                (*lreach).edgenum =
                                    (c_ftoi(move_start[axis]) << 16) | (c_ftoi(move_end[axis]) & 0x0000ffff);
                            } else {
                                (*lreach).edgenum =
                                    (c_ftoi(move_end[axis]) << 16) | (c_ftoi(move_start[axis]) & 0x0000ffff);
                            }
                            (*lreach).facenum = (spawnflags << 16) | modelnum;
                            VectorCopy((*startreach).start.as_ptr(), (*lreach).start.as_mut_ptr());
                            VectorCopy((*endreach).end.as_ptr(), (*lreach).end.as_mut_ptr());
                            (*lreach).traveltype = TRAVEL_FUNCBOB;
                            (*lreach).traveltype |= AAS_TravelFlagsForTeam(ent, aasworld);
                            (*lreach).traveltime = ftous(aasworld.aassettings.rs_funcbob);
                            aasworld.reach_funcbob = aasworld.reach_funcbob.wrapping_add(1);
                            link_reach((*startreach).areanum, lreach, aasworld);
                            //
                        }
                        endreach = nextendreach;
                    }
                    startreach = nextstartreach;
                }
                let mut startreach = firststartreach;
                while !startreach.is_null() {
                    let nextstartreach = (*startreach).next;
                    AAS_FreeReachability(startreach, aasworld);
                    startreach = nextstartreach;
                }
                let mut endreach = firstendreach;
                while !endreach.is_null() {
                    let nextendreach = (*endreach).next;
                    AAS_FreeReachability(endreach, aasworld);
                    endreach = nextendreach;
                }
                //only go up with func_bobbing entities that go up and down
                if spawnflags & 1 == 0 && spawnflags & 2 == 0 {
                    break;
                }
            }
        }
        ent = aas_next_bsp_entity(ent, aasworld);
    }
}

pub(crate) unsafe fn AAS_Reachability_JumpPad(aasworld: &mut AasWorld) {
    let mut speed: f32 = 0.0;
    let mut areastart = [0f32; 3];
    let mut facecenter = [0f32; 3];
    let mut dir = [0f32; 3];
    let mut cmdmove = [0f32; 3];
    let mut velocity = [0f32; 3];
    let mut absmins = [0f32; 3];
    let mut absmaxs = [0f32; 3];
    let mut move_: aas_clientmove_t = std::mem::zeroed();
    let mut classname = [0 as c_char; MAX_EPAIRKEY_U];

    let bot_visualizejumppads = c_ftoi(LibVarValue(cs!("bot_visualizejumppads"), cs!("0")));
    let mut ent = aas_next_bsp_entity(0, aasworld);
    while ent != 0 {
        'body: {
            if aas_value_for_bsp_epair_key(ent, cs!("classname"), classname.as_mut_ptr(), MAX_EPAIRKEY, aasworld) == 0 {
                break 'body;
            }
            if strcmp(classname.as_ptr(), c"trigger_push".as_ptr()) != 0 {
                break 'body;
            }
            //
            if AAS_GetJumpPadInfo(
                ent,
                areastart.as_mut_ptr(),
                absmins.as_mut_ptr(),
                absmaxs.as_mut_ptr(),
                velocity.as_mut_ptr(),
                aasworld,
            ) == 0
            {
                break 'body;
            }
            //get the areas the jump pad brush is in
            let areas =
                AAS_LinkEntityClientBBox(absmins.as_mut_ptr(), absmaxs.as_mut_ptr(), -1, PRESENCE_CROUCH, aasworld);
            let mut link = areas;
            while !link.is_null() {
                if aas_area_jump_pad((*link).areanum, aasworld) != 0 {
                    break;
                }
                link = (*link).next_area;
            }
            if link.is_null() {
                bprint!(PRT_MESSAGE, "trigger_push not in any jump pad area\n");
                AAS_UnlinkFromAreas(areas, aasworld);
                break 'body;
            }
            //
            bprint!(
                PRT_MESSAGE,
                "found a trigger_push with velocity %f %f %f\n",
                velocity[0] as f64,
                velocity[1] as f64,
                velocity[2] as f64
            );
            //if there is a horizontal velocity check for a reachability without air control
            if velocity[0] != 0.0 || velocity[1] != 0.0 {
                VectorSet(cmdmove.as_mut_ptr(), 0.0, 0.0, 0.0);
                memzero(&mut move_);
                let mut area2num = 0;
                let mut i = 0;
                while i < 20 {
                    aas_predict_client_movement(
                        &mut move_,
                        -1,
                        areastart.as_mut_ptr(),
                        PRESENCE_NORMAL,
                        qfalse,
                        velocity.as_mut_ptr(),
                        cmdmove.as_mut_ptr(),
                        0,
                        30,
                        0.1f32,
                        SE_HITGROUND
                            | SE_ENTERWATER
                            | SE_ENTERSLIME
                            | SE_ENTERLAVA
                            | SE_HITGROUNDDAMAGE
                            | SE_TOUCHJUMPPAD
                            | SE_TOUCHTELEPORTER,
                        0,
                        bot_visualizejumppads,
                        aasworld,
                    );
                    area2num = move_.endarea;
                    link = areas;
                    while !link.is_null() {
                        if aas_area_jump_pad((*link).areanum, aasworld) != 0 && (*link).areanum == area2num {
                            break;
                        }
                        link = (*link).next_area;
                    }
                    if link.is_null() {
                        break;
                    }
                    VectorCopy(move_.endpos.as_ptr(), areastart.as_mut_ptr());
                    VectorCopy(move_.velocity.as_ptr(), velocity.as_mut_ptr());
                    i += 1;
                }
                if area2num != 0 && i < 20 {
                    link = areas;
                    while !link.is_null() {
                        if aas_area_jump_pad((*link).areanum, aasworld) != 0
                            && AAS_ReachabilityExists((*link).areanum, area2num, aasworld) == 0
                        {
                            //create a rocket or bfg jump reachability from area1 to area2
                            let lreach = AAS_AllocReachability(aasworld);
                            if lreach.is_null() {
                                AAS_UnlinkFromAreas(areas, aasworld);
                                return;
                            }
                            (*lreach).areanum = area2num;
                            //NOTE: the facenum is the Z velocity
                            (*lreach).facenum = c_ftoi(velocity[2]);
                            //NOTE: the edgenum is the horizontal velocity
                            (*lreach).edgenum =
                                c_dtoi(((velocity[0] * velocity[0] + velocity[1] * velocity[1]) as f64).sqrt());
                            VectorCopy(areastart.as_ptr(), (*lreach).start.as_mut_ptr());
                            VectorCopy(move_.endpos.as_ptr(), (*lreach).end.as_mut_ptr());
                            (*lreach).traveltype = TRAVEL_JUMPPAD;
                            (*lreach).traveltype |= AAS_TravelFlagsForTeam(ent, aasworld);
                            (*lreach).traveltime = ftous(aasworld.aassettings.rs_jumppad);
                            link_reach((*link).areanum, lreach, aasworld);
                            //
                            aasworld.reach_jumppad = aasworld.reach_jumppad.wrapping_add(1);
                        }
                        link = (*link).next_area;
                    }
                }
            }
            //
            if (velocity[0] as f64).abs() > 100.0 || (velocity[1] as f64).abs() > 100.0 {
                break 'body;
            }
            //check for areas we can reach with air control
            for area2num in 1..aasworld.numareas {
                let visualize = qfalse;
                //never try to go back to one of the original jumppad areas
                //and don't create reachabilities if they already exist
                link = areas;
                while !link.is_null() {
                    if AAS_ReachabilityExists((*link).areanum, area2num, aasworld) != 0 {
                        break;
                    }
                    if aas_area_jump_pad((*link).areanum, aasworld) != 0 && (*link).areanum == area2num {
                        break;
                    }
                    link = (*link).next_area;
                }
                if !link.is_null() {
                    continue;
                }
                //
                let area2 = area_at(area2num, aasworld);
                for i in 0..(*area2).numfaces {
                    let face2num = faceindex((*area2).firstface + i, aasworld);
                    let face2 = face_at(face2num.wrapping_abs(), aasworld);
                    //if it is not a ground face
                    if (*face2).faceflags & FACE_GROUND == 0 {
                        continue;
                    }
                    //get the center of the face
                    AAS_FaceCenter(face2num, facecenter.as_mut_ptr(), aasworld);
                    //only go higher up
                    if facecenter[2] < areastart[2] {
                        continue;
                    }
                    //get the jumppad jump z velocity
                    let zvel = velocity[2];
                    //get the horizontal speed for the jump, if it isn't possible to calculate this
                    //speed
                    let ret = aas_horizontal_velocity_for_jump(
                        zvel,
                        areastart.as_mut_ptr(),
                        facecenter.as_mut_ptr(),
                        &mut speed,
                        aasworld,
                    );
                    if ret != 0 && speed < 150.0 {
                        //direction towards the face center
                        VectorSubtract(facecenter.as_ptr(), areastart.as_ptr(), dir.as_mut_ptr());
                        dir[2] = 0.0;
                        let _hordist = VectorNormalize(dir.as_mut_ptr());
                        //get command movement
                        VectorScale(dir.as_ptr(), speed, cmdmove.as_mut_ptr());
                        //
                        aas_predict_client_movement(
                            &mut move_,
                            -1,
                            areastart.as_mut_ptr(),
                            PRESENCE_NORMAL,
                            qfalse,
                            velocity.as_mut_ptr(),
                            cmdmove.as_mut_ptr(),
                            30,
                            30,
                            0.1f32,
                            SE_ENTERWATER
                                | SE_ENTERSLIME
                                | SE_ENTERLAVA
                                | SE_HITGROUNDDAMAGE
                                | SE_TOUCHJUMPPAD
                                | SE_TOUCHTELEPORTER
                                | SE_HITGROUNDAREA,
                            area2num,
                            visualize,
                            aasworld,
                        );
                        //if prediction time wasn't enough to fully predict the movement
                        //don't enter slime or lava and don't fall from too high
                        if move_.frames < 30
                            && move_.stopevent & (SE_ENTERSLIME | SE_ENTERLAVA | SE_HITGROUNDDAMAGE) == 0
                            && move_.stopevent & (SE_HITGROUNDAREA | SE_TOUCHJUMPPAD | SE_TOUCHTELEPORTER) != 0
                        {
                            //never go back to the same jumppad
                            link = areas;
                            while !link.is_null() {
                                if (*link).areanum == move_.endarea {
                                    break;
                                }
                                link = (*link).next_area;
                            }
                            if link.is_null() {
                                link = areas;
                                while !link.is_null() {
                                    if aas_area_jump_pad((*link).areanum, aasworld) != 0
                                        && AAS_ReachabilityExists((*link).areanum, area2num, aasworld) == 0
                                    {
                                        //create a jumppad reachability from area1 to area2
                                        let lreach = AAS_AllocReachability(aasworld);
                                        if lreach.is_null() {
                                            AAS_UnlinkFromAreas(areas, aasworld);
                                            return;
                                        }
                                        (*lreach).areanum = move_.endarea;
                                        //NOTE: the facenum is the Z velocity
                                        (*lreach).facenum = c_ftoi(velocity[2]);
                                        //NOTE: the edgenum is the horizontal velocity
                                        (*lreach).edgenum =
                                            c_dtoi(((cmdmove[0] * cmdmove[0] + cmdmove[1] * cmdmove[1]) as f64).sqrt());
                                        VectorCopy(areastart.as_ptr(), (*lreach).start.as_mut_ptr());
                                        VectorCopy(facecenter.as_ptr(), (*lreach).end.as_mut_ptr());
                                        (*lreach).traveltype = TRAVEL_JUMPPAD;
                                        (*lreach).traveltype |= AAS_TravelFlagsForTeam(ent, aasworld);
                                        (*lreach).traveltime = ftous(aasworld.aassettings.rs_aircontrolledjumppad);
                                        link_reach((*link).areanum, lreach, aasworld);
                                        //
                                        aasworld.reach_jumppad = aasworld.reach_jumppad.wrapping_add(1);
                                    }
                                    link = (*link).next_area;
                                }
                            }
                        }
                    }
                }
            }
            AAS_UnlinkFromAreas(areas, aasworld);
        }
        ent = aas_next_bsp_entity(ent, aasworld);
    }
}

// never point at ground faces
// always a higher and pretty far area
pub(crate) unsafe fn AAS_Reachability_Grapple(area1num: c_int, area2num: c_int, aasworld: &mut AasWorld) -> c_int {
    let mut areas = [0 as c_int; 20];
    let mut areastart = [0f32; 3];
    let mut facecenter = [0f32; 3];
    let mut start = [0f32; 3];
    let mut end = [0f32; 3];
    let mut dir = [0f32; 3];
    let down: [f32; 3] = [0.0, 0.0, -1.0];

    //only grapple when on the ground or swimming
    if AAS_AreaGrounded(area1num, aasworld) == 0 && AAS_AreaSwim(area1num, aasworld) == 0 {
        return qfalse;
    }
    //don't grapple from a crouch area
    if aas_area_presence_type(area1num, aasworld) & PRESENCE_NORMAL == 0 {
        return qfalse;
    }
    //NOTE: disabled area swim it doesn't work right
    if AAS_AreaSwim(area1num, aasworld) != 0 {
        return qfalse;
    }
    //
    let area1 = area_at(area1num, aasworld);
    let area2 = area_at(area2num, aasworld);
    //don't grapple towards way lower areas
    if (*area2).maxs[2] < (*area1).mins[2] {
        return qfalse;
    }
    //
    VectorCopy((*area_at(area1num, aasworld)).center.as_ptr(), start.as_mut_ptr());
    //if not a swim area
    if AAS_AreaSwim(area1num, aasworld) == 0 {
        if aas_point_area_num(start.as_mut_ptr(), aasworld) == 0 {
            Log_Write!(
                c"area %d center %f %f %f in solid?\r\n".as_ptr(),
                area1num,
                start[0] as f64,
                start[1] as f64,
                start[2] as f64,
            );
        }
        VectorCopy(start.as_ptr(), end.as_mut_ptr());
        end[2] -= 1000.0;
        let trace = aas_trace_client_b_box(start.as_mut_ptr(), end.as_mut_ptr(), PRESENCE_CROUCH, -1, aasworld);
        if trace.startsolid != 0 {
            return qfalse;
        }
        VectorCopy(trace.endpos.as_ptr(), areastart.as_mut_ptr());
    } else if AAS_PointContents(start.as_mut_ptr()) & (CONTENTS_LAVA | CONTENTS_SLIME | CONTENTS_WATER) == 0 {
        return qfalse;
    }
    //
    //start is now the start point
    //
    for i in 0..(*area2).numfaces {
        let face2num = faceindex((*area2).firstface + i, aasworld);
        let face2 = face_at(face2num.wrapping_abs(), aasworld);
        //if it is not a solid face
        if (*face2).faceflags & FACE_SOLID == 0 {
            continue;
        }
        //direction towards the first vertex of the face
        let v = vert((*edge_at(edgeindex((*face2).firstedge, aasworld).wrapping_abs(), aasworld)).v[0], aasworld);
        VectorSubtract(v, areastart.as_ptr(), dir.as_mut_ptr());
        //if the face plane is facing away
        if DotProduct((*plane_at((*face2).planenum, aasworld)).normal.as_ptr(), dir.as_ptr()) > 0.0 {
            continue;
        }
        //get the center of the face
        AAS_FaceCenter(face2num, facecenter.as_mut_ptr(), aasworld);
        //only go higher up with the grapple
        if facecenter[2] < areastart[2] + 64.0 {
            continue;
        }
        //only use vertical faces or downward facing faces
        if DotProduct((*plane_at((*face2).planenum, aasworld)).normal.as_ptr(), down.as_ptr()) < 0.0 {
            continue;
        }
        //direction towards the face center
        VectorSubtract(facecenter.as_ptr(), areastart.as_ptr(), dir.as_mut_ptr());
        //
        let z = dir[2];
        dir[2] = 0.0;
        let hordist = VectorLength(dir.as_ptr());
        if hordist == 0.0 {
            continue;
        }
        //if too far
        if hordist > 2000.0 {
            continue;
        }
        //check the minimal angle of the movement
        let mingrappleangle: f32 = 15.0; //15 degrees
        if ((z / hordist) as f64) < (2.0 * std::f64::consts::PI * mingrappleangle as f64 / 360.0).tan() {
            continue;
        }
        //
        VectorCopy(facecenter.as_ptr(), start.as_mut_ptr());
        VectorMA(
            facecenter.as_ptr(),
            -500.0,
            (*plane_at((*face2).planenum, aasworld)).normal.as_ptr(),
            end.as_mut_ptr(),
        );
        //
        let mut bsptrace = AAS_Trace(start.as_mut_ptr(), null_mut(), null_mut(), end.as_mut_ptr(), 0, CONTENTS_SOLID);
        //the grapple won't stick to the sky and the grapple point should be near the AAS wall
        if (bsptrace.surface.flags & SURF_SKY) != 0 || (bsptrace.fraction * 500.0 > 32.0) {
            continue;
        }
        //trace a full bounding box from the area center on the ground to
        //the center of the face
        VectorSubtract(facecenter.as_ptr(), areastart.as_ptr(), dir.as_mut_ptr());
        VectorNormalize(dir.as_mut_ptr());
        VectorMA(areastart.as_ptr(), 4.0, dir.as_ptr(), start.as_mut_ptr());
        VectorCopy(bsptrace.endpos.as_ptr(), end.as_mut_ptr());
        let mut trace = aas_trace_client_b_box(start.as_mut_ptr(), end.as_mut_ptr(), PRESENCE_NORMAL, -1, aasworld);
        VectorSubtract(trace.endpos.as_ptr(), facecenter.as_ptr(), dir.as_mut_ptr());
        if VectorLength(dir.as_ptr()) > 24.0 {
            continue;
        }
        //
        VectorCopy(trace.endpos.as_ptr(), start.as_mut_ptr());
        VectorCopy(trace.endpos.as_ptr(), end.as_mut_ptr());
        end[2] -= AAS_FallDamageDistance(aasworld) as f32;
        trace = aas_trace_client_b_box(start.as_mut_ptr(), end.as_mut_ptr(), PRESENCE_NORMAL, -1, aasworld);
        if trace.fraction >= 1.0 {
            continue;
        }
        //area to end in
        let areanum = aas_point_area_num(trace.endpos.as_mut_ptr(), aasworld);
        //if not in lava or slime
        if (*settings_at(areanum, aasworld)).contents & (AREACONTENTS_SLIME | AREACONTENTS_LAVA) != 0 {
            continue;
        }
        //do not go the the source area
        if areanum == area1num {
            continue;
        }
        //don't create reachabilities if they already exist
        if AAS_ReachabilityExists(area1num, areanum, aasworld) != 0 {
            continue;
        }
        //only end in areas we can stand
        if AAS_AreaGrounded(areanum, aasworld) == 0 {
            continue;
        }
        //never go through cluster portals!!
        let numareas = aas_trace_areas(
            areastart.as_mut_ptr(),
            bsptrace.endpos.as_mut_ptr(),
            areas.as_mut_ptr(),
            null_mut(),
            20,
            aasworld,
        );
        if numareas >= 20 {
            continue;
        }
        let mut j = 0;
        while j < numareas {
            if (*settings_at(areas[j as usize], aasworld)).contents & AREACONTENTS_CLUSTERPORTAL != 0 {
                break;
            }
            j += 1;
        }
        if j < numareas {
            continue;
        }
        //create a new reachability link
        let lreach = AAS_AllocReachability(aasworld);
        if lreach.is_null() {
            return qfalse;
        }
        (*lreach).areanum = areanum;
        (*lreach).facenum = face2num;
        (*lreach).edgenum = 0;
        VectorCopy(areastart.as_ptr(), (*lreach).start.as_mut_ptr());
        VectorCopy(bsptrace.endpos.as_ptr(), (*lreach).end.as_mut_ptr());
        (*lreach).traveltype = TRAVEL_GRAPPLEHOOK;
        VectorSubtract((*lreach).end.as_ptr(), (*lreach).start.as_ptr(), dir.as_mut_ptr());
        (*lreach).traveltime =
            dtous(aasworld.aassettings.rs_startgrapple as f64 + VectorLength(dir.as_ptr()) as f64 * 0.25);
        link_reach(area1num, lreach, aasworld);
        //
        aasworld.reach_grapple = aasworld.reach_grapple.wrapping_add(1);
    }
    //
    qfalse
}

pub(crate) unsafe fn AAS_SetWeaponJumpAreaFlags(aasworld: &mut AasWorld) {
    let mut mins: [f32; 3] = [-15.0, -15.0, -15.0];
    let mut maxs: [f32; 3] = [15.0, 15.0, 15.0];
    let mut origin = [0f32; 3];
    let mut spawnflags: c_int;
    let mut classname = [0 as c_char; MAX_EPAIRKEY_U];

    let mut weaponjumpareas: c_int = 0;
    let mut ent = aas_next_bsp_entity(0, aasworld);
    while ent != 0 {
        if aas_value_for_bsp_epair_key(ent, cs!("classname"), classname.as_mut_ptr(), MAX_EPAIRKEY, aasworld) != 0 {
            let is = |n: &std::ffi::CStr| strcmp(classname.as_ptr(), n.as_ptr()) == 0;
            if is(c"item_armor_body")
                || is(c"item_armor_combat")
                || is(c"item_health_mega")
                || is(c"weapon_grenadelauncher")
                || is(c"weapon_rocketlauncher")
                || is(c"weapon_lightning")
                || is(c"weapon_plasmagun")
                || is(c"weapon_railgun")
                || is(c"weapon_bfg")
                || is(c"item_quad")
                || is(c"item_regen")
                || is(c"item_invulnerability")
            {
                if aas_vector_for_bsp_epair_key(ent, cs!("origin"), origin.as_mut_ptr(), aasworld) != 0 {
                    spawnflags = 0;
                    aas_int_for_bsp_epair_key(ent, cs!("spawnflags"), &mut spawnflags, aasworld);
                    //if not a stationary item
                    if spawnflags & 1 == 0
                        && AAS_DropToFloor(origin.as_mut_ptr(), mins.as_mut_ptr(), maxs.as_mut_ptr()) == 0
                    {
                        bprint!(
                            PRT_MESSAGE,
                            "%s in solid at (%1.1f %1.1f %1.1f)\n",
                            classname.as_ptr(),
                            origin[0] as f64,
                            origin[1] as f64,
                            origin[2] as f64
                        );
                    }
                    //areanum = AAS_PointAreaNum(origin);
                    let areanum = aas_best_reachable_area(
                        origin.as_mut_ptr(),
                        mins.as_mut_ptr(),
                        maxs.as_mut_ptr(),
                        origin.as_mut_ptr(),
                        aasworld,
                    );
                    //the bot may rocket jump towards this area
                    (*settings_at(areanum, aasworld)).areaflags |= AREA_WEAPONJUMP;
                    //
                    weaponjumpareas = weaponjumpareas.wrapping_add(1);
                }
            }
        }
        ent = aas_next_bsp_entity(ent, aasworld);
    }
    for i in 1..aasworld.numareas {
        if (*settings_at(i, aasworld)).contents & AREACONTENTS_JUMPPAD != 0 {
            (*settings_at(i, aasworld)).areaflags |= AREA_WEAPONJUMP;
            weaponjumpareas = weaponjumpareas.wrapping_add(1);
        }
    }
    bprint!(PRT_MESSAGE, "%d weapon jump areas\n", weaponjumpareas);
}

// create a possible weapon jump reachability from area1 to area2
// check if there's a cool item in the second area
// check if area1 is lower than area2
// check if the bot can rocketjump from area1 to area2
pub(crate) unsafe fn AAS_Reachability_WeaponJump(area1num: c_int, area2num: c_int, aasworld: &mut AasWorld) -> c_int {
    let mut speed: f32 = 0.0;
    let mut areastart = [0f32; 3];
    let mut facecenter = [0f32; 3];
    let mut start = [0f32; 3];
    let mut end = [0f32; 3];
    let mut dir = [0f32; 3];
    let mut cmdmove = [0f32; 3];
    let mut velocity = [0f32; 3];
    let mut move_: aas_clientmove_t = std::mem::zeroed();

    let visualize = qfalse;
    if AAS_AreaGrounded(area1num, aasworld) == 0 || AAS_AreaSwim(area1num, aasworld) != 0 {
        return qfalse;
    }
    if AAS_AreaGrounded(area2num, aasworld) == 0 {
        return qfalse;
    }
    //NOTE: only weapon jump towards areas with an interesting item in it??
    if (*settings_at(area2num, aasworld)).areaflags & AREA_WEAPONJUMP == 0 {
        return qfalse;
    }
    //
    let area1 = area_at(area1num, aasworld);
    let area2 = area_at(area2num, aasworld);
    //don't weapon jump towards way lower areas
    if (*area2).maxs[2] < (*area1).mins[2] {
        return qfalse;
    }
    //
    VectorCopy((*area_at(area1num, aasworld)).center.as_ptr(), start.as_mut_ptr());
    //if not a swim area
    if aas_point_area_num(start.as_mut_ptr(), aasworld) == 0 {
        Log_Write!(
            c"area %d center %f %f %f in solid?\r\n".as_ptr(),
            area1num,
            start[0] as f64,
            start[1] as f64,
            start[2] as f64,
        );
    }
    VectorCopy(start.as_ptr(), end.as_mut_ptr());
    end[2] -= 1000.0;
    let trace = aas_trace_client_b_box(start.as_mut_ptr(), end.as_mut_ptr(), PRESENCE_CROUCH, -1, aasworld);
    if trace.startsolid != 0 {
        return qfalse;
    }
    VectorCopy(trace.endpos.as_ptr(), areastart.as_mut_ptr());
    //
    //areastart is now the start point
    //
    for i in 0..(*area2).numfaces {
        let face2num = faceindex((*area2).firstface + i, aasworld);
        let face2 = face_at(face2num.wrapping_abs(), aasworld);
        //if it is not a solid face
        if (*face2).faceflags & FACE_GROUND == 0 {
            continue;
        }
        //get the center of the face
        AAS_FaceCenter(face2num, facecenter.as_mut_ptr(), aasworld);
        //only go higher up with weapon jumps
        if facecenter[2] < areastart[2] + 64.0 {
            continue;
        }
        //NOTE: set to 2 to allow bfg jump reachabilities
        for n in 0..1 {
            //get the rocket jump z velocity
            let zvel = if n != 0 {
                AAS_BFGJumpZVelocity(areastart.as_mut_ptr(), aasworld)
            } else {
                AAS_RocketJumpZVelocity(areastart.as_mut_ptr(), aasworld)
            };
            //get the horizontal speed for the jump, if it isn't possible to calculate this
            //speed (the jump is not possible) then there's no jump reachability created
            let ret = aas_horizontal_velocity_for_jump(
                zvel,
                areastart.as_mut_ptr(),
                facecenter.as_mut_ptr(),
                &mut speed,
                aasworld,
            );
            if ret != 0 && speed < 300.0 {
                //direction towards the face center
                VectorSubtract(facecenter.as_ptr(), areastart.as_ptr(), dir.as_mut_ptr());
                dir[2] = 0.0;
                let _hordist = VectorNormalize(dir.as_mut_ptr());
                //get command movement
                VectorScale(dir.as_ptr(), speed, cmdmove.as_mut_ptr());
                VectorSet(velocity.as_mut_ptr(), 0.0, 0.0, zvel);
                //
                aas_predict_client_movement(
                    &mut move_,
                    -1,
                    areastart.as_mut_ptr(),
                    PRESENCE_NORMAL,
                    qtrue,
                    velocity.as_mut_ptr(),
                    cmdmove.as_mut_ptr(),
                    30,
                    30,
                    0.1f32,
                    SE_ENTERWATER
                        | SE_ENTERSLIME
                        | SE_ENTERLAVA
                        | SE_HITGROUNDDAMAGE
                        | SE_TOUCHJUMPPAD
                        | SE_HITGROUND
                        | SE_HITGROUNDAREA,
                    area2num,
                    visualize,
                    aasworld,
                );
                //if prediction time wasn't enough to fully predict the movement
                //don't enter slime or lava and don't fall from too high
                if move_.frames < 30
                    && move_.stopevent & (SE_ENTERSLIME | SE_ENTERLAVA | SE_HITGROUNDDAMAGE) == 0
                    && move_.stopevent & (SE_HITGROUNDAREA | SE_TOUCHJUMPPAD) != 0
                {
                    //create a rocket or bfg jump reachability from area1 to area2
                    let lreach = AAS_AllocReachability(aasworld);
                    if lreach.is_null() {
                        return qfalse;
                    }
                    (*lreach).areanum = area2num;
                    (*lreach).facenum = 0;
                    (*lreach).edgenum = 0;
                    VectorCopy(areastart.as_ptr(), (*lreach).start.as_mut_ptr());
                    VectorCopy(facecenter.as_ptr(), (*lreach).end.as_mut_ptr());
                    if n != 0 {
                        (*lreach).traveltype = TRAVEL_BFGJUMP;
                        (*lreach).traveltime = ftous(aasworld.aassettings.rs_bfgjump);
                    } else {
                        (*lreach).traveltype = TRAVEL_ROCKETJUMP;
                        (*lreach).traveltime = ftous(aasworld.aassettings.rs_rocketjump);
                    }
                    link_reach(area1num, lreach, aasworld);
                    //
                    aasworld.reach_rocketjump = aasworld.reach_rocketjump.wrapping_add(1);
                    return qtrue;
                }
            }
        }
    }
    //
    qfalse
}

// calculates additional walk off ledge reachabilities for the given area
pub(crate) unsafe fn AAS_Reachability_WalkOffLedge(areanum: c_int, aasworld: &mut AasWorld) {
    let mut areas = [0 as c_int; 10];
    let mut sharededgevec = [0f32; 3];
    let mut mid = [0f32; 3];
    let mut dir = [0f32; 3];
    let mut testend = [0f32; 3];

    if AAS_AreaGrounded(areanum, aasworld) == 0 || AAS_AreaSwim(areanum, aasworld) != 0 {
        return;
    }
    //
    let area = area_at(areanum, aasworld);
    //
    for i in 0..(*area).numfaces {
        let face1num = faceindex((*area).firstface + i, aasworld);
        let face1 = face_at(face1num.wrapping_abs(), aasworld);
        //face 1 must be a ground face
        if (*face1).faceflags & FACE_GROUND == 0 {
            continue;
        }
        //go through all the edges of this ground face
        for k in 0..(*face1).numedges {
            let edge1num = edgeindex((*face1).firstedge + k, aasworld);
            //find another not ground face using this same edge
            for j in 0..(*area).numfaces {
                let face2num = faceindex((*area).firstface + j, aasworld);
                let face2 = face_at(face2num.wrapping_abs(), aasworld);
                //face 2 may not be a ground face
                if (*face2).faceflags & FACE_GROUND != 0 {
                    continue;
                }
                //compare all the edges
                for l in 0..(*face2).numedges {
                    let edge2num = edgeindex((*face2).firstedge + l, aasworld);
                    if edge1num.wrapping_abs() == edge2num.wrapping_abs() {
                        //get the area at the other side of the face
                        let otherareanum =
                            if (*face2).frontarea == areanum { (*face2).backarea } else { (*face2).frontarea };
                        //
                        let area2 = area_at(otherareanum, aasworld);
                        //if the other area is grounded!
                        if (*settings_at(otherareanum, aasworld)).areaflags & AREA_GROUNDED != 0 {
                            //check for a possible gap
                            let mut gap = qfalse;
                            for n in 0..(*area2).numfaces {
                                let face3num = faceindex((*area2).firstface + n, aasworld);
                                //may not be the shared face of the two areas
                                if face3num.wrapping_abs() == face2num.wrapping_abs() {
                                    continue;
                                }
                                //
                                let face3 = face_at(face3num.wrapping_abs(), aasworld);
                                //find an edge shared by all three faces
                                let mut m = 0;
                                while m < (*face3).numedges {
                                    let edge3num = edgeindex((*face3).firstedge + m, aasworld);
                                    //but the edge should be shared by all three faces
                                    if edge3num.wrapping_abs() == edge1num.wrapping_abs() {
                                        if (*face3).faceflags & FACE_SOLID == 0 {
                                            gap = qtrue;
                                            break;
                                        }
                                        //
                                        if (*face3).faceflags & FACE_GROUND != 0 {
                                            gap = qfalse;
                                            break;
                                        }
                                        //FIXME: there are more situations to be handled
                                        gap = qtrue;
                                        break;
                                    }
                                    m += 1;
                                }
                                if m < (*face3).numedges {
                                    break;
                                }
                            }
                            if gap == 0 {
                                break;
                            }
                        }
                        //check for a walk off ledge reachability
                        let edge = edge_at(edge1num.wrapping_abs(), aasworld);
                        let side = (edge1num < 0) as usize;
                        //
                        let v1 = vert((*edge).v[side], aasworld);
                        let v2 = vert((*edge).v[1 - side], aasworld);
                        //
                        let plane = plane_at((*face1).planenum, aasworld);
                        //get the points really into the areas
                        VectorSubtract(v2, v1, sharededgevec.as_mut_ptr());
                        CrossProduct((*plane).normal.as_ptr(), sharededgevec.as_ptr(), dir.as_mut_ptr());
                        VectorNormalize(dir.as_mut_ptr());
                        //
                        VectorAdd(v1, v2, mid.as_mut_ptr());
                        VectorScale_d(mid.as_ptr(), 0.5, mid.as_mut_ptr());
                        VectorMA(mid.as_ptr(), 8.0, dir.as_ptr(), mid.as_mut_ptr());
                        //
                        VectorCopy(mid.as_ptr(), testend.as_mut_ptr());
                        testend[2] -= 1000.0;
                        let mut trace = aas_trace_client_b_box(
                            mid.as_mut_ptr(),
                            testend.as_mut_ptr(),
                            PRESENCE_CROUCH,
                            -1,
                            aasworld,
                        );
                        //
                        if trace.startsolid != 0 {
                            break;
                        }
                        let reachareanum = aas_point_area_num(trace.endpos.as_mut_ptr(), aasworld);
                        if reachareanum == areanum {
                            break;
                        }
                        if AAS_ReachabilityExists(areanum, reachareanum, aasworld) != 0 {
                            break;
                        }
                        if AAS_AreaGrounded(reachareanum, aasworld) == 0 && AAS_AreaSwim(reachareanum, aasworld) == 0 {
                            break;
                        }
                        //
                        if (*settings_at(reachareanum, aasworld)).contents & (AREACONTENTS_SLIME | AREACONTENTS_LAVA)
                            != 0
                        {
                            break;
                        }
                        //if not going through a cluster portal
                        let numareas = aas_trace_areas(
                            mid.as_mut_ptr(),
                            testend.as_mut_ptr(),
                            areas.as_mut_ptr(),
                            null_mut(),
                            areas.len() as c_int,
                            aasworld,
                        );
                        let mut p = 0;
                        while p < numareas {
                            if AAS_AreaClusterPortal(areas[p as usize], aasworld) != 0 {
                                break;
                            }
                            p += 1;
                        }
                        if p < numareas {
                            break;
                        }
                        // if a maximum fall height is set and the bot would fall down further
                        if aasworld.aassettings.rs_maxfallheight != 0.0
                            && ((mid[2] - trace.endpos[2]) as f64).abs() > aasworld.aassettings.rs_maxfallheight as f64
                        {
                            break;
                        }
                        //
                        let lreach = AAS_AllocReachability(aasworld);
                        if lreach.is_null() {
                            break;
                        }
                        (*lreach).areanum = reachareanum;
                        (*lreach).facenum = 0;
                        (*lreach).edgenum = edge1num;
                        VectorCopy(mid.as_ptr(), (*lreach).start.as_mut_ptr());
                        VectorCopy(trace.endpos.as_ptr(), (*lreach).end.as_mut_ptr());
                        (*lreach).traveltype = TRAVEL_WALKOFFLEDGE;
                        (*lreach).traveltime = dtous(
                            aasworld.aassettings.rs_startwalkoffledge as f64
                                + ((mid[2] - trace.endpos[2]) as f64).abs() * 50.0
                                    / aasworld.aassettings.phys_gravity as f64,
                        );
                        if AAS_AreaSwim(reachareanum, aasworld) == 0 && aas_area_jump_pad(reachareanum, aasworld) == 0 {
                            if AAS_FallDelta(mid[2] - trace.endpos[2], aasworld) > aasworld.aassettings.phys_falldelta5
                            {
                                (*lreach).traveltime =
                                    us_add_f((*lreach).traveltime, aasworld.aassettings.rs_falldamage5);
                            } else if AAS_FallDelta(mid[2] - trace.endpos[2], aasworld)
                                > aasworld.aassettings.phys_falldelta10
                            {
                                (*lreach).traveltime =
                                    us_add_f((*lreach).traveltime, aasworld.aassettings.rs_falldamage10);
                            }
                        }
                        link_reach(areanum, lreach, aasworld);
                        //we've got another walk off ledge reachability
                        aasworld.reach_walkoffledge = aasworld.reach_walkoffledge.wrapping_add(1);
                    }
                }
            }
        }
    }
}

pub(crate) unsafe fn AAS_StoreReachability(aasworld: &mut AasWorld) {
    aasworld.reachability = zeroed_vec(aasworld.numlreachabilities.wrapping_add(10) as isize as usize);
    aasworld.reachabilitysize = 1;
    for i in 0..aasworld.numareas {
        let areasettings = settings_at(i, aasworld);
        (*areasettings).firstreachablearea = aasworld.reachabilitysize;
        (*areasettings).numreachableareas = 0;
        let mut lreach = *areach(i, aasworld);
        while !lreach.is_null() {
            let reach = aasworld
                .reachability
                .as_mut_ptr()
                .offset(((*areasettings).firstreachablearea + (*areasettings).numreachableareas) as isize);
            (*reach).areanum = (*lreach).areanum;
            (*reach).facenum = (*lreach).facenum;
            (*reach).edgenum = (*lreach).edgenum;
            VectorCopy((*lreach).start.as_ptr(), (*reach).start.as_mut_ptr());
            VectorCopy((*lreach).end.as_ptr(), (*reach).end.as_mut_ptr());
            (*reach).traveltype = (*lreach).traveltype;
            (*reach).traveltime = (*lreach).traveltime;
            //
            (*areasettings).numreachableareas += 1;
            lreach = (*lreach).next;
        }
        aasworld.reachabilitysize += (*areasettings).numreachableareas;
    }
}

// TRAVEL_WALK					100%	equal floor height + steps
// TRAVEL_CROUCH				100%
// TRAVEL_BARRIERJUMP			100%
// TRAVEL_JUMP					 80%
// TRAVEL_LADDER				100%	+ fall down from ladder + jump up to ladder
// TRAVEL_WALKOFFLEDGE			 90%	walk off very steep walls?
// TRAVEL_SWIM					100%
// TRAVEL_WATERJUMP				100%
// TRAVEL_TELEPORT				100%
// TRAVEL_ELEVATOR				100%
// TRAVEL_GRAPPLEHOOK			100%
// TRAVEL_DOUBLEJUMP			  0%
// TRAVEL_RAMPJUMP				  0%
// TRAVEL_STRAFEJUMP			  0%
// TRAVEL_ROCKETJUMP			100%	(currently limited towards areas with items)
// TRAVEL_BFGJUMP				  0%	(currently disabled)
// TRAVEL_JUMPPAD				100%
// TRAVEL_FUNCBOB				100%
pub(crate) unsafe fn AAS_ContinueInitReachability(_time: f32, aasworld: &mut AasWorld) -> c_int {
    if aasworld.loaded == 0 {
        return qfalse;
    }
    //if reachability is calculated for all areas
    if aasworld.numreachabilityareas >= aasworld.numareas + 2 {
        return qfalse;
    }
    //if starting with area 1 (area 0 is a dummy)
    if aasworld.numreachabilityareas == 1 {
        bprint!(PRT_MESSAGE, "calculating reachability...\n");
        aasworld.lastpercentage = 0;
        aasworld.framereachability = 2000.0;
        aasworld.reachability_delay = 1000.0;
    }
    //number of areas to calculate reachability for this cycle
    let todo = aasworld.numreachabilityareas.wrapping_add(c_ftoi(aasworld.framereachability));
    let start_time = Sys_MilliSeconds();
    //loop over the areas
    let mut i = aasworld.numreachabilityareas;
    while i < aasworld.numareas && i < todo {
        aasworld.numreachabilityareas += 1;
        //only create jumppad reachabilities from jumppad areas
        if (*settings_at(i, aasworld)).contents & AREACONTENTS_JUMPPAD != 0 {
            i += 1;
            continue;
        }
        //loop over the areas
        for j in 1..aasworld.numareas {
            if i == j {
                continue;
            }
            //never create reachabilities from teleporter or jumppad areas to regular areas
            if (*settings_at(i, aasworld)).contents & (AREACONTENTS_TELEPORTER | AREACONTENTS_JUMPPAD) != 0
                && (*settings_at(j, aasworld)).contents & (AREACONTENTS_TELEPORTER | AREACONTENTS_JUMPPAD) == 0
            {
                continue;
            }
            //if there already is a reachability link from area i to j
            if AAS_ReachabilityExists(i, j, aasworld) != 0 {
                continue;
            }
            //check for a swim reachability
            if AAS_Reachability_Swim(i, j, aasworld) != 0 {
                continue;
            }
            //check for a simple walk on equal floor height reachability
            if AAS_Reachability_EqualFloorHeight(i, j, aasworld) != 0 {
                continue;
            }
            //check for step, barrier, waterjump and walk off ledge reachabilities
            if AAS_Reachability_Step_Barrier_WaterJump_WalkOffLedge(i, j, aasworld) != 0 {
                continue;
            }
            //check for ladder reachabilities
            if AAS_Reachability_Ladder(i, j, aasworld) != 0 {
                continue;
            }
            //check for a jump reachability
            if AAS_Reachability_Jump(i, j, aasworld) != 0 {
                continue;
            }
        }
        //never create these reachabilities from teleporter or jumppad areas
        if (*settings_at(i, aasworld)).contents & (AREACONTENTS_TELEPORTER | AREACONTENTS_JUMPPAD) != 0 {
            i += 1;
            continue;
        }
        //loop over the areas
        for j in 1..aasworld.numareas {
            if i == j {
                continue;
            }
            //
            if AAS_ReachabilityExists(i, j, aasworld) != 0 {
                continue;
            }
            //check for a grapple hook reachability
            if aasworld.calcgrapplereach != 0 {
                AAS_Reachability_Grapple(i, j, aasworld);
            }
            //check for a weapon jump reachability
            AAS_Reachability_WeaponJump(i, j, aasworld);
        }
        //if the calculation took more time than the max reachability delay
        if Sys_MilliSeconds().wrapping_sub(start_time) > c_ftoi(aasworld.reachability_delay) {
            break;
        }
        //
        if aasworld.numreachabilityareas.wrapping_mul(1000) / aasworld.numareas > aasworld.lastpercentage {
            break;
        }
        i += 1;
    }
    //
    if aasworld.numreachabilityareas == aasworld.numareas {
        bprint!(PRT_MESSAGE, "\r%6.1f%%", 100.0f32 as f64);
        bprint!(PRT_MESSAGE, "\nplease wait while storing reachability...\n");
        aasworld.numreachabilityareas += 1;
    }
    //if this is the last step in the reachability calculations
    else if aasworld.numreachabilityareas == aasworld.numareas + 1 {
        //create additional walk off ledge reachabilities for every area
        for i in 1..aasworld.numareas {
            //only create jumppad reachabilities from jumppad areas
            if (*settings_at(i, aasworld)).contents & AREACONTENTS_JUMPPAD != 0 {
                continue;
            }
            AAS_Reachability_WalkOffLedge(i, aasworld);
        }
        //create jump pad reachabilities
        AAS_Reachability_JumpPad(aasworld);
        //create teleporter reachabilities
        AAS_Reachability_Teleport(aasworld);
        //create elevator (func_plat) reachabilities
        AAS_Reachability_Elevator(aasworld);
        //create func_bobbing reachabilities
        AAS_Reachability_FuncBobbing(aasworld);
        //
        //store all the reachabilities
        AAS_StoreReachability(aasworld);
        //free the reachability link heap
        AAS_ShutDownReachabilityHeap(aasworld);
        //
        FreeMemory(aasworld.areareachability as _);
        //
        aasworld.numreachabilityareas += 1;
        //
        bprint!(PRT_MESSAGE, "calculating clusters...\n");
    } else {
        aasworld.lastpercentage = aasworld.numreachabilityareas.wrapping_mul(1000) / aasworld.numareas;
        bprint!(PRT_MESSAGE, "\r%6.1f%%", (aasworld.lastpercentage as f32 / 10.0) as f64);
    }
    //not yet finished
    qtrue
}

pub(crate) unsafe fn AAS_InitReachability(aasworld: &mut AasWorld) {
    if aasworld.loaded == 0 {
        return;
    }

    if aasworld.reachabilitysize != 0 && c_ftoi(LibVarGetValue(cs!("forcereachability"))) == 0 {
        aasworld.numreachabilityareas = aasworld.numareas + 2;
        return;
    }
    aasworld.calcgrapplereach = c_ftoi(LibVarGetValue(cs!("grapplereach")));
    aasworld.savefile = qtrue;
    //start with area 1 because area zero is a dummy
    aasworld.numreachabilityareas = 1;
    //setup the heap with reachability links
    AAS_SetupReachabilityHeap(aasworld);
    //allocate area reachability link array
    aasworld.areareachability = GetClearedMemory(
        (aasworld.numareas as isize as usize).wrapping_mul(std::mem::size_of::<*mut aas_lreachability_t>()) as _,
    ) as *mut *mut aas_lreachability_t;
    //
    AAS_SetWeaponJumpAreaFlags(aasworld);
}
