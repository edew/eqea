//! be_aas_reach.c's queries on the reachabilities the .aas file holds: the
//! best reachable area near a point or from a jump pad, and the area
//! predicates (crouch, swim, jump pad, do not enter, ...).
//!
//! 1.32 also calculates reachabilities in the game when the file has none
//! (or "forcereachability" is set); that is bspc's job, and the port
//! refuses such a file (`check_aas`).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::index::Idx;
use std::ffi::{c_char, c_int};

use crate::l_libvar::LibVarValue;
use crate::shared::*;
use q3shared::c_ftoi;

// defined in other botlib files
use crate::be_aas_bspq3::{
    aas_float_for_bsp_epair_key, aas_next_bsp_entity, aas_value_for_bsp_epair_key, aas_vector_for_bsp_epair_key,
    AAS_BSPModelMinsMaxsOrigin,
};
use crate::be_aas_main::AasWorld;
use crate::be_aas_move::AAS_ClientMovementHitBBox;
use crate::be_aas_sample::{aas_point_area_num, aas_trace_client_b_box, AAS_LinkEntityClientBBox, AAS_UnlinkFromAreas};

const MAX_EPAIRKEY_U: usize = MAX_EPAIRKEY as usize;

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

pub(crate) unsafe fn AAS_BestReachableLinkArea(areas: Idx, aasworld: &mut AasWorld) -> c_int {
    let mut link = areas;
    while let Some(l) = link.get() {
        let areanum = aasworld.linkheap[l].areanum;
        if AAS_AreaGrounded(areanum, aasworld) != 0 || AAS_AreaSwim(areanum, aasworld) != 0 {
            return areanum;
        }
        link = aasworld.linkheap[l].next_area;
    }
    //
    link = areas;
    while let Some(l) = link.get() {
        let areanum = aasworld.linkheap[l].areanum;
        if areanum != 0 {
            return areanum;
        }
        //FIXME: this is a bad idea when the reachability is not yet
        // calculated when the level items are loaded
        if aas_area_reachability(areanum, aasworld) != 0 {
            return areanum;
        }
        link = aasworld.linkheap[l].next_area;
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
            while let Some(l) = link.get() {
                if aas_area_jump_pad(aasworld.linkheap[l].areanum, aasworld) != 0 {
                    break;
                }
                link = aasworld.linkheap[l].next_area;
            }
            if link.is_none() {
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
                while let Some(l) = link.get() {
                    let areanum = aasworld.linkheap[l].areanum;
                    if aas_area_jump_pad(areanum, aasworld) != 0 {
                        let volume = AAS_AreaVolume(areanum, aasworld);
                        if volume >= bestareavolume {
                            bestareanum = areanum;
                            bestareavolume = volume;
                        }
                    }
                    link = aasworld.linkheap[l].next_area;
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

pub(crate) unsafe fn aas_area_jump_pad(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    (*settings_at(areanum, aasworld)).contents & AREACONTENTS_JUMPPAD
}

/// `aas_area_jump_pad` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_AreaJumpPad(areanum: c_int) -> c_int {
    aas_area_jump_pad(areanum, crate::be_aas_main::AASWORLD.get())
}

pub(crate) unsafe fn aas_area_do_not_enter(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    (*settings_at(areanum, aasworld)).contents & AREACONTENTS_DONOTENTER
}

/// `aas_area_do_not_enter` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_AreaDoNotEnter(areanum: c_int) -> c_int {
    aas_area_do_not_enter(areanum, crate::be_aas_main::AASWORLD.get())
}
