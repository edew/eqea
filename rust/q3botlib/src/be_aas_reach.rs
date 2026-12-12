//! be_aas_reach.c's queries on the reachabilities the .aas file holds: the
//! best reachable area near a point or from a jump pad, and the area
//! predicates (crouch, swim, jump pad, do not enter, ...).
//!
//! 1.32 also calculates reachabilities in the game when the file has none
//! (or "forcereachability" is set); that is bspc's job, and the port
//! refuses such a file (`check_aas`).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int};

use crate::l_libvar::LibVarValue;
use crate::shared::*;
use q3shared::c_ftoi;

// defined in other botlib files
use crate::be_aas_bspq3::{
    AAS_BSPModelMinsMaxsOrigin, AAS_FloatForBSPEpairKey, AAS_NextBSPEntity, AAS_ValueForBSPEpairKey,
    AAS_VectorForBSPEpairKey,
};
use crate::be_aas_main::AasWorld;
use crate::be_aas_move::AAS_ClientMovementHitBBox;
use crate::be_aas_sample::{AAS_LinkEntityClientBBox, AAS_PointAreaNum, AAS_TraceClientBBox, AAS_UnlinkFromAreas};

const MAX_EPAIRKEY_U: usize = MAX_EPAIRKEY as usize;

// returns the surface area of the given face
pub(crate) fn AAS_FaceArea(face: &aas_face_t, aasworld: &mut AasWorld) -> f32 {
    let mut d1 = [0f32; 3];
    let mut d2 = [0f32; 3];
    let mut cross = [0f32; 3];

    let mut edgenum = aasworld.edgeindex[face.firstedge as usize];
    let mut side = (edgenum < 0) as usize;
    let mut edge = aasworld.edges[edgenum.wrapping_abs() as usize];
    let v = aasworld.vertexes[edge.v[side] as usize];

    let mut total: f32 = 0.0;
    let mut i = 1;
    while i < face.numedges - 1 {
        edgenum = aasworld.edgeindex[(face.firstedge + i) as usize];
        side = (edgenum < 0) as usize;
        edge = aasworld.edges[edgenum.wrapping_abs() as usize];
        VectorSubtract(&aasworld.vertexes[edge.v[side] as usize], &v, &mut d1);
        VectorSubtract(&aasworld.vertexes[edge.v[1 - side] as usize], &v, &mut d2);
        CrossProduct(&d1, &d2, &mut cross);
        total = (total as f64 + 0.5 * VectorLength(&cross) as f64) as f32;
        i += 1;
    }
    total
}

// returns the volume of an area
pub(crate) fn AAS_AreaVolume(areanum: c_int, aasworld: &mut AasWorld) -> f32 {
    let mut corner = [0f32; 3];

    let area = aasworld.areas[areanum as usize];
    let mut facenum = aasworld.faceindex[area.firstface as usize];
    let mut face = aasworld.faces[facenum.wrapping_abs() as usize];
    let edgenum = aasworld.edgeindex[face.firstedge as usize];
    let edge = aasworld.edges[edgenum.wrapping_abs() as usize];
    //
    VectorCopy(&aasworld.vertexes[edge.v[0] as usize], &mut corner);

    //make tetrahedrons to all other faces
    let mut volume: f32 = 0.0;
    for i in 0..area.numfaces {
        facenum = aasworld.faceindex[(area.firstface + i) as usize].wrapping_abs();
        face = aasworld.faces[facenum as usize];
        let side = (face.backarea != areanum) as c_int;
        let plane = aasworld.planes[(face.planenum ^ side) as usize];
        let d = -(DotProduct(&corner, &plane.normal) - plane.dist);
        let a = AAS_FaceArea(&face, aasworld);
        volume += d * a;
    }

    volume /= 3.0;
    volume
}

pub(crate) fn AAS_BestReachableLinkArea(areas: LinkIdx, aasworld: &mut AasWorld) -> c_int {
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
        if AAS_AreaReachability(areanum, aasworld) != 0 {
            return areanum;
        }
        link = aasworld.linkheap[l].next_area;
    }
    0
}

pub(crate) fn AAS_GetJumpPadInfo(
    ent: c_int,
    areastart: &mut vec3_t,
    absmins: &mut vec3_t,
    absmaxs: &mut vec3_t,
    velocity: &mut vec3_t,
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
    AAS_FloatForBSPEpairKey(ent, cs!("speed"), &mut speed, aasworld);
    if speed == 0.0 {
        speed = 1000.0;
    }
    let _ = speed;
    VectorClear(&mut angles);
    //get the mins, maxs and origin of the model
    AAS_ValueForBSPEpairKey(ent, cs!("model"), &mut model, aasworld);
    if model[0] != 0 {
        modelnum = c_atoi(&cstr(&model[1..]));
    } else {
        modelnum = 0;
    }
    AAS_BSPModelMinsMaxsOrigin(modelnum, &angles, absmins, absmaxs, Some(&mut origin));
    let m = *absmins;
    VectorAdd(&origin, &m, absmins);
    let m = *absmaxs;
    VectorAdd(&origin, &m, absmaxs);
    VectorAdd(absmins, absmaxs, &mut origin);
    let m = origin;
    VectorScale_d(&m, 0.5, &mut origin);

    //get the start areas
    VectorCopy(&origin, &mut teststart);
    teststart[2] += 64.0;
    let trace = AAS_TraceClientBBox(&teststart, &origin, PRESENCE_CROUCH, -1, aasworld);
    if trace.startsolid != 0 {
        bprint!(PRT_MESSAGE, "trigger_push start solid\n");
        VectorCopy(&origin, areastart);
    } else {
        VectorCopy(&trace.endpos, areastart);
    }
    areastart[2] = (areastart[2] as f64 + 0.125) as f32;
    //
    //get the target entity
    AAS_ValueForBSPEpairKey(ent, cs!("target"), &mut target, aasworld);
    ent2 = AAS_NextBSPEntity(0, aasworld);
    while ent2 != 0 {
        if AAS_ValueForBSPEpairKey(ent2, cs!("targetname"), &mut targetname, aasworld) != 0
            && cstr(&targetname) == cstr(&target)
        {
            break;
        }
        ent2 = AAS_NextBSPEntity(ent2, aasworld);
    }
    if ent2 == 0 {
        bprint!(PRT_MESSAGE, "trigger_push without target entity %s\n", cstr(&target));
        return qfalse;
    }
    AAS_VectorForBSPEpairKey(ent2, cs!("origin"), &mut ent2origin, aasworld);
    //
    let height = ent2origin[2] - origin[2];
    let gravity = aasworld.aassettings.phys_gravity;
    let time = (height as f64 / (0.5 * gravity as f64)).sqrt() as f32;
    if time == 0.0 {
        bprint!(PRT_MESSAGE, "trigger_push without time\n");
        return qfalse;
    }
    // set s.origin2 to the push velocity
    VectorSubtract(&ent2origin, &origin, velocity);
    let dist = VectorNormalize(velocity);
    let mut forward = dist / time;
    //FIXME: why multiply by 1.1
    forward *= 1.1f32;
    let v = *velocity;
    VectorScale(&v, forward, velocity);
    velocity[2] = time * gravity;
    qtrue
}

pub(crate) fn AAS_BestReachableFromJumpPadArea(
    origin: &vec3_t,
    mins: &vec3_t,
    maxs: &vec3_t,
    aasworld: &mut AasWorld,
) -> c_int {
    let mut areastart = [0f32; 3];
    let mut cmdmove = [0f32; 3];
    let mut bboxmins = [0f32; 3];
    let mut bboxmaxs = [0f32; 3];
    let mut absmins = [0f32; 3];
    let mut absmaxs = [0f32; 3];
    let mut velocity = [0f32; 3];
    let mut move_ = aas_clientmove_t::default();
    let mut classname = [0 as c_char; MAX_EPAIRKEY_U];

    let bot_visualizejumppads = c_ftoi(LibVarValue(cs!("bot_visualizejumppads"), cs!("0")));
    VectorAdd(origin, mins, &mut bboxmins);
    VectorAdd(origin, maxs, &mut bboxmaxs);
    let mut ent = AAS_NextBSPEntity(0, aasworld);
    while ent != 0 {
        'body: {
            if AAS_ValueForBSPEpairKey(ent, cs!("classname"), &mut classname, aasworld) == 0 {
                break 'body;
            }
            if cstr(&classname) != c"trigger_push" {
                break 'body;
            }
            //
            if AAS_GetJumpPadInfo(ent, &mut areastart, &mut absmins, &mut absmaxs, &mut velocity, aasworld) == 0 {
                break 'body;
            }
            //get the areas the jump pad brush is in
            let areas = AAS_LinkEntityClientBBox(&absmins, &absmaxs, -1, PRESENCE_CROUCH, aasworld);
            let mut link = areas;
            while let Some(l) = link.get() {
                if AAS_AreaJumpPad(aasworld.linkheap[l].areanum, aasworld) != 0 {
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
            VectorSet(&mut cmdmove, 0.0, 0.0, 0.0);
            AAS_ClientMovementHitBBox(
                &mut move_,
                -1,
                &areastart,
                PRESENCE_NORMAL,
                qfalse,
                &velocity,
                &cmdmove,
                0,
                30,
                0.1f32,
                &bboxmins,
                &bboxmaxs,
                bot_visualizejumppads,
                aasworld,
            );
            if move_.frames < 30 {
                let mut bestareanum = 0;
                let mut bestareavolume: f32 = 0.0;
                link = areas;
                while let Some(l) = link.get() {
                    let areanum = aasworld.linkheap[l].areanum;
                    if AAS_AreaJumpPad(areanum, aasworld) != 0 {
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
        ent = AAS_NextBSPEntity(ent, aasworld);
    }
    0
}

pub(crate) fn AAS_BestReachableArea(
    origin: &vec3_t,
    mins: &vec3_t,
    maxs: &vec3_t,
    goalorigin: &mut vec3_t,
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
    VectorCopy(origin, &mut start);
    let mut areanum = AAS_PointAreaNum(&start, aasworld);
    //while no area found fudge around a little
    let mut i = 0;
    while i < 5 && areanum == 0 {
        let mut j = 0;
        while j < 5 && areanum == 0 {
            let mut k = -1;
            while k <= 1 && areanum == 0 {
                let mut l = -1;
                while l <= 1 && areanum == 0 {
                    VectorCopy(origin, &mut start);
                    start[0] += j as f32 * 4.0 * k as f32;
                    start[1] += j as f32 * 4.0 * l as f32;
                    start[2] += i as f32 * 4.0;
                    areanum = AAS_PointAreaNum(&start, aasworld);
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
        VectorCopy(&start, &mut end);
        start[2] = (start[2] as f64 + 0.25) as f32;
        end[2] -= 50.0;
        let trace = AAS_TraceClientBBox(&start, &end, PRESENCE_CROUCH, -1, aasworld);
        if trace.startsolid == 0 {
            areanum = AAS_PointAreaNum(&trace.endpos, aasworld);
            VectorCopy(&trace.endpos, goalorigin);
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
            VectorCopy(&start, goalorigin);
            return areanum;
        }
    }
    //
    //NOTE: the goal origin does not have to be in the goal area
    // because the bot will have to move towards the item origin anyway
    VectorCopy(origin, goalorigin);
    //
    VectorAdd(origin, mins, &mut absmins);
    VectorAdd(origin, maxs, &mut absmaxs);
    //link an invalid (-1) entity
    let areas = AAS_LinkEntityClientBBox(&absmins, &absmaxs, -1, PRESENCE_CROUCH, aasworld);
    //get the reachable link arae
    areanum = AAS_BestReachableLinkArea(areas, aasworld);
    //unlink the invalid entity
    AAS_UnlinkFromAreas(areas, aasworld);
    //
    areanum
}

// returns qtrue if the area has reachability links
pub(crate) fn AAS_AreaReachability(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    if areanum < 0 || areanum >= aasworld.numareas {
        AAS_Error!(c"AAS_AreaReachability: areanum %d out of range", areanum);
        return 0;
    }
    aasworld.areasettings[areanum as usize].numreachableareas
}

// returns true if a player can only crouch in the area
pub(crate) fn AAS_AreaCrouch(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    if aasworld.areasettings[areanum as usize].presencetype & PRESENCE_NORMAL == 0 {
        qtrue
    } else {
        qfalse
    }
}

// returns qtrue if it is possible to swim in the area
pub(crate) fn AAS_AreaSwim(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    if aasworld.areasettings[areanum as usize].areaflags & AREA_LIQUID != 0 {
        qtrue
    } else {
        qfalse
    }
}

// returns qtrue if the area contains ground faces
pub(crate) fn AAS_AreaGrounded(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    aasworld.areasettings[areanum as usize].areaflags & AREA_GROUNDED
}

pub(crate) fn AAS_AreaJumpPad(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    aasworld.areasettings[areanum as usize].contents & AREACONTENTS_JUMPPAD
}

pub(crate) fn AAS_AreaDoNotEnter(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    aasworld.areasettings[areanum as usize].contents & AREACONTENTS_DONOTENTER
}
