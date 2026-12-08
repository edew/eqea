//! be_aas_debug.c: drawing AAS faces, areas, reachabilities, boxes and
//! crosses with the engine's debug lines and polygons.
//!
//! Found in the C, and what the port does instead:
//! - `AAS_ShowFace`, `AAS_ShowArea` and `AAS_ShowAreaPolygons` print an
//!   error for a face or edge number out of range and then index with it
//!   anyway; the port prints the error and returns (for an edge in
//!   `AAS_ShowFace` / `AAS_ShowArea`, skips it).
//! - `AAS_ShowFacePolygon` collects a face's points into `vec3_t[128]`
//!   without a bound; the port stops at 128 points.
//! - `AAS_DrawPlaneCross` indexes with `type % 3`, which a negative type
//!   makes negative; the port takes the remainder as non-negative.
//! - `AAS_DrawPlaneCross` and `AAS_ShowBoundingBox` show lines from a
//!   `lines[]` local the loop may not fill (all debug lines in use); the
//!   port's is zeroed (the oracle is built with
//!   -ftrivial-auto-var-init=zero to match).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::c_int;
use std::mem::size_of;

use crate::l_memory::GetClearedMemory;
use crate::shared::*;

const MAX_DEBUGLINES: usize = 1024;
const MAX_DEBUGPOLYGONS: usize = 8192;

// defined in other botlib files
use crate::be_aas_main::{AAS_Time, aasworld};
use crate::be_aas_move::{AAS_HorizontalVelocityForJump, AAS_JumpReachRunStart, AAS_PredictClientMovement, AAS_RocketJumpZVelocity, aassettings};
use crate::be_aas_sample::{AAS_AreaCluster, AAS_PointAreaNum};

#[no_mangle]
pub static mut debuglines: [c_int; MAX_DEBUGLINES] = [0; MAX_DEBUGLINES];
#[no_mangle]
pub static mut debuglinevisible: [c_int; MAX_DEBUGLINES] = [0; MAX_DEBUGLINES];
#[no_mangle]
pub static mut numdebuglines: c_int = 0;

static mut debugpolygons: [c_int; MAX_DEBUGPOLYGONS] = [0; MAX_DEBUGPOLYGONS];

#[no_mangle]
pub unsafe extern "C" fn AAS_ClearShownPolygons() {
    for i in 0..MAX_DEBUGPOLYGONS {
        if debugpolygons[i] != 0 {
            (botimport.DebugPolygonDelete.unwrap())(debugpolygons[i]);
        }
        debugpolygons[i] = 0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_ShowPolygon(color: c_int, numpoints: c_int, points: *mut vec3_t) {
    for i in 0..MAX_DEBUGPOLYGONS {
        if debugpolygons[i] == 0 {
            debugpolygons[i] = (botimport.DebugPolygonCreate.unwrap())(color, numpoints, points);
            break;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_ClearShownDebugLines() {
    //make all lines invisible
    for i in 0..MAX_DEBUGLINES {
        if debuglines[i] != 0 {
            //botimport.DebugLineShow(debuglines[i], NULL, NULL, LINECOLOR_NONE);
            (botimport.DebugLineDelete.unwrap())(debuglines[i]);
            debuglines[i] = 0;
            debuglinevisible[i] = qfalse;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_DebugLine(start: *mut f32, end: *mut f32, color: c_int) {
    for line in 0..MAX_DEBUGLINES {
        if debuglines[line] == 0 {
            debuglines[line] = (botimport.DebugLineCreate.unwrap())();
            debuglinevisible[line] = qfalse;
            numdebuglines = numdebuglines.wrapping_add(1);
        }
        if debuglinevisible[line] == 0 {
            (botimport.DebugLineShow.unwrap())(debuglines[line], start, end, color);
            debuglinevisible[line] = qtrue;
            return;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_PermanentLine(start: *mut f32, end: *mut f32, color: c_int) {
    let line = (botimport.DebugLineCreate.unwrap())();
    (botimport.DebugLineShow.unwrap())(line, start, end, color);
}

#[no_mangle]
pub unsafe extern "C" fn AAS_DrawPermanentCross(origin: *mut f32, size: f32, color: c_int) {
    let mut start = [0f32; 3];
    let mut end = [0f32; 3];

    for i in 0..3 {
        VectorCopy(origin, start.as_mut_ptr());
        start[i] += size;
        VectorCopy(origin, end.as_mut_ptr());
        end[i] -= size;
        AAS_DebugLine(start.as_mut_ptr(), end.as_mut_ptr(), color);
        let debugline = (botimport.DebugLineCreate.unwrap())();
        (botimport.DebugLineShow.unwrap())(debugline, start.as_mut_ptr(), end.as_mut_ptr(), color);
    }
}

/// Takes free (or hidden) debug lines for `lines`, as the C's loop does.
unsafe fn take_lines(lines: &mut [c_int]) {
    let mut j = 0;
    let mut line = 0;
    while j < lines.len() && line < MAX_DEBUGLINES {
        if debuglines[line] == 0 {
            debuglines[line] = (botimport.DebugLineCreate.unwrap())();
            lines[j] = debuglines[line];
            j += 1;
            debuglinevisible[line] = qtrue;
            numdebuglines = numdebuglines.wrapping_add(1);
        } else if debuglinevisible[line] == 0 {
            lines[j] = debuglines[line];
            j += 1;
            debuglinevisible[line] = qtrue;
        }
        line += 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_DrawPlaneCross(point: *mut f32, normal: *mut f32, dist: f32, type_: c_int, color: c_int) {
    let mut lines: [c_int; 2] = [0; 2];
    let mut start1 = [0f32; 3];
    let mut end1 = [0f32; 3];
    let mut start2 = [0f32; 3];
    let mut end2 = [0f32; 3];

    //make a cross in the hit plane at the hit point
    VectorCopy(point, start1.as_mut_ptr());
    VectorCopy(point, end1.as_mut_ptr());
    VectorCopy(point, start2.as_mut_ptr());
    VectorCopy(point, end2.as_mut_ptr());

    let n0 = type_.rem_euclid(3) as usize;
    let n1 = type_.wrapping_add(1).rem_euclid(3) as usize;
    let n2 = type_.wrapping_add(2).rem_euclid(3) as usize;
    start1[n1] -= 6.0;
    start1[n2] -= 6.0;
    end1[n1] += 6.0;
    end1[n2] += 6.0;
    start2[n1] += 6.0;
    start2[n2] -= 6.0;
    end2[n1] -= 6.0;
    end2[n2] += 6.0;

    let normal = std::slice::from_raw_parts(normal, 3);
    start1[n0] = (dist - (start1[n1] * normal[n1] + start1[n2] * normal[n2])) / normal[n0];
    end1[n0] = (dist - (end1[n1] * normal[n1] + end1[n2] * normal[n2])) / normal[n0];
    start2[n0] = (dist - (start2[n1] * normal[n1] + start2[n2] * normal[n2])) / normal[n0];
    end2[n0] = (dist - (end2[n1] * normal[n1] + end2[n2] * normal[n2])) / normal[n0];

    take_lines(&mut lines);
    (botimport.DebugLineShow.unwrap())(lines[0], start1.as_mut_ptr(), end1.as_mut_ptr(), color);
    (botimport.DebugLineShow.unwrap())(lines[1], start2.as_mut_ptr(), end2.as_mut_ptr(), color);
}

#[no_mangle]
pub unsafe extern "C" fn AAS_ShowBoundingBox(origin: *mut f32, mins: *mut f32, maxs: *mut f32) {
    let mut bboxcorners: [vec3_t; 8] = [[0.0; 3]; 8];
    let mut lines: [c_int; 3] = [0; 3];
    let o = std::slice::from_raw_parts(origin, 3);
    let mn = std::slice::from_raw_parts(mins, 3);
    let mx = std::slice::from_raw_parts(maxs, 3);

    //upper corners
    bboxcorners[0][0] = o[0] + mx[0];
    bboxcorners[0][1] = o[1] + mx[1];
    bboxcorners[0][2] = o[2] + mx[2];
    //
    bboxcorners[1][0] = o[0] + mn[0];
    bboxcorners[1][1] = o[1] + mx[1];
    bboxcorners[1][2] = o[2] + mx[2];
    //
    bboxcorners[2][0] = o[0] + mn[0];
    bboxcorners[2][1] = o[1] + mn[1];
    bboxcorners[2][2] = o[2] + mx[2];
    //
    bboxcorners[3][0] = o[0] + mx[0];
    bboxcorners[3][1] = o[1] + mn[1];
    bboxcorners[3][2] = o[2] + mx[2];
    //lower corners
    for i in 0..4 {
        bboxcorners[4 + i] = bboxcorners[i];
    }
    for i in 0..4 {
        bboxcorners[4 + i][2] = o[2] + mn[2];
    }
    //draw bounding box
    for i in 0..4 {
        take_lines(&mut lines);
        //top plane
        (botimport.DebugLineShow.unwrap())(
            lines[0],
            bboxcorners[i].as_mut_ptr(),
            bboxcorners[(i + 1) & 3].as_mut_ptr(),
            LINECOLOR_RED,
        );
        //bottom plane
        (botimport.DebugLineShow.unwrap())(
            lines[1],
            bboxcorners[4 + i].as_mut_ptr(),
            bboxcorners[4 + ((i + 1) & 3)].as_mut_ptr(),
            LINECOLOR_RED,
        );
        //vertical lines
        (botimport.DebugLineShow.unwrap())(
            lines[2],
            bboxcorners[i].as_mut_ptr(),
            bboxcorners[4 + i].as_mut_ptr(),
            LINECOLOR_RED,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_ShowFace(facenum: c_int) {
    let mut start = [0f32; 3];
    let mut end = [0f32; 3];

    let mut color = LINECOLOR_YELLOW;
    //check if face number is in range
    if facenum >= aasworld.numfaces || facenum < 0 {
        bprint!(PRT_ERROR, "facenum %d out of range\n", facenum);
        return;
    }
    let face = &*aasworld.faces.add(facenum as usize);
    //walk through the edges of the face
    for i in 0..face.numedges.max(0) {
        //edge number
        let edgenum = (*aasworld.edgeindex.offset(face.firstedge.wrapping_add(i) as isize)).wrapping_abs();
        //check if edge number is in range
        if edgenum >= aasworld.numedges || edgenum < 0 {
            bprint!(PRT_ERROR, "edgenum %d out of range\n", edgenum);
            continue;
        }
        let edge = &*aasworld.edges.add(edgenum as usize);
        color = if color == LINECOLOR_RED {
            LINECOLOR_GREEN
        } else if color == LINECOLOR_GREEN {
            LINECOLOR_BLUE
        } else if color == LINECOLOR_BLUE {
            LINECOLOR_YELLOW
        } else {
            LINECOLOR_RED
        };
        AAS_DebugLine(
            (*aasworld.vertexes.offset(edge.v[0] as isize)).as_mut_ptr(),
            (*aasworld.vertexes.offset(edge.v[1] as isize)).as_mut_ptr(),
            color,
        );
    }
    let plane = &*aasworld.planes.offset(face.planenum as isize);
    let edgenum = (*aasworld.edgeindex.offset(face.firstedge as isize)).wrapping_abs();
    let edge = &*aasworld.edges.offset(edgenum as isize);
    VectorCopy((*aasworld.vertexes.offset(edge.v[0] as isize)).as_ptr(), start.as_mut_ptr());
    VectorMA(start.as_ptr(), 20.0, plane.normal.as_ptr(), end.as_mut_ptr());
    AAS_DebugLine(start.as_mut_ptr(), end.as_mut_ptr(), LINECOLOR_RED);
}

#[no_mangle]
pub unsafe extern "C" fn AAS_ShowFacePolygon(facenum: c_int, color: c_int, flip: c_int) {
    let mut points: [vec3_t; 128] = [[0.0; 3]; 128];

    //check if face number is in range
    if facenum >= aasworld.numfaces || facenum < 0 {
        bprint!(PRT_ERROR, "facenum %d out of range\n", facenum);
        return;
    }
    let face = &*aasworld.faces.add(facenum as usize);
    //walk through the edges of the face
    let mut numpoints = 0usize;
    let mut point = |i: c_int, numpoints: &mut usize| {
        if *numpoints >= points.len() {
            return;
        }
        //edge number
        let edgenum = *aasworld.edgeindex.offset(face.firstedge.wrapping_add(i) as isize);
        let edge = &*aasworld.edges.offset(edgenum.wrapping_abs() as isize);
        VectorCopy(
            (*aasworld.vertexes.offset(edge.v[(edgenum < 0) as usize] as isize)).as_ptr(),
            points[*numpoints].as_mut_ptr(),
        );
        *numpoints += 1;
    };
    if flip != 0 {
        let mut i = face.numedges - 1;
        while i >= 0 {
            point(i, &mut numpoints);
            i -= 1;
        }
    } else {
        for i in 0..face.numedges.max(0) {
            point(i, &mut numpoints);
        }
    }
    AAS_ShowPolygon(color, numpoints as c_int, points.as_mut_ptr());
}

#[no_mangle]
pub unsafe extern "C" fn AAS_ShowArea(areanum: c_int, groundfacesonly: c_int) {
    let mut areaedges = [0 as c_int; MAX_DEBUGLINES];
    let mut color = 0;

    //
    let mut numareaedges = 0usize;
    //
    if areanum < 0 || areanum >= aasworld.numareas {
        bprint!(PRT_ERROR, "area %d out of range [0, %d]\n", areanum, aasworld.numareas);
        return;
    }
    //pointer to the convex area
    let area = &*aasworld.areas.add(areanum as usize);
    //walk through the faces of the area
    for i in 0..area.numfaces.max(0) {
        let facenum = (*aasworld.faceindex.offset(area.firstface.wrapping_add(i) as isize)).wrapping_abs();
        //check if face number is in range
        if facenum >= aasworld.numfaces || facenum < 0 {
            bprint!(PRT_ERROR, "facenum %d out of range\n", facenum);
            return;
        }
        let face = &*aasworld.faces.add(facenum as usize);
        //ground faces only
        if groundfacesonly != 0 && face.faceflags & (FACE_GROUND | FACE_LADDER) == 0 {
            continue;
        }
        //walk through the edges of the face
        for j in 0..face.numedges.max(0) {
            //edge number
            let edgenum = (*aasworld.edgeindex.offset(face.firstedge.wrapping_add(j) as isize)).wrapping_abs();
            //check if edge number is in range
            if edgenum >= aasworld.numedges || edgenum < 0 {
                bprint!(PRT_ERROR, "edgenum %d out of range\n", edgenum);
                continue;
            }
            //check if the edge is stored already
            let mut n = 0;
            while n < numareaedges {
                if areaedges[n] == edgenum {
                    break;
                }
                n += 1;
            }
            if n == numareaedges && numareaedges < MAX_DEBUGLINES {
                areaedges[numareaedges] = edgenum;
                numareaedges += 1;
            }
        }
    }
    //draw all the edges
    for n in 0..numareaedges {
        let mut line = 0;
        while line < MAX_DEBUGLINES {
            if debuglines[line] == 0 {
                debuglines[line] = (botimport.DebugLineCreate.unwrap())();
                debuglinevisible[line] = qfalse;
                numdebuglines = numdebuglines.wrapping_add(1);
            }
            if debuglinevisible[line] == 0 {
                break;
            }
            line += 1;
        }
        if line >= MAX_DEBUGLINES {
            return;
        }
        let edge = &*aasworld.edges.add(areaedges[n] as usize);
        color = if color == LINECOLOR_RED {
            LINECOLOR_BLUE
        } else if color == LINECOLOR_BLUE {
            LINECOLOR_GREEN
        } else if color == LINECOLOR_GREEN {
            LINECOLOR_YELLOW
        } else {
            LINECOLOR_RED
        };
        (botimport.DebugLineShow.unwrap())(
            debuglines[line],
            (*aasworld.vertexes.offset(edge.v[0] as isize)).as_mut_ptr(),
            (*aasworld.vertexes.offset(edge.v[1] as isize)).as_mut_ptr(),
            color,
        );
        debuglinevisible[line] = qtrue;
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_ShowAreaPolygons(areanum: c_int, color: c_int, groundfacesonly: c_int) {
    //
    if areanum < 0 || areanum >= aasworld.numareas {
        bprint!(PRT_ERROR, "area %d out of range [0, %d]\n", areanum, aasworld.numareas);
        return;
    }
    //pointer to the convex area
    let area = &*aasworld.areas.add(areanum as usize);
    //walk through the faces of the area
    for i in 0..area.numfaces.max(0) {
        let facenum = (*aasworld.faceindex.offset(area.firstface.wrapping_add(i) as isize)).wrapping_abs();
        //check if face number is in range
        if facenum >= aasworld.numfaces || facenum < 0 {
            bprint!(PRT_ERROR, "facenum %d out of range\n", facenum);
            return;
        }
        let face = &*aasworld.faces.add(facenum as usize);
        //ground faces only
        if groundfacesonly != 0 && face.faceflags & (FACE_GROUND | FACE_LADDER) == 0 {
            continue;
        }
        AAS_ShowFacePolygon(facenum, color, (face.frontarea != areanum) as c_int);
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_DrawCross(origin: *mut f32, size: f32, color: c_int) {
    let mut start = [0f32; 3];
    let mut end = [0f32; 3];

    for i in 0..3 {
        VectorCopy(origin, start.as_mut_ptr());
        start[i] += size;
        VectorCopy(origin, end.as_mut_ptr());
        end[i] -= size;
        AAS_DebugLine(start.as_mut_ptr(), end.as_mut_ptr(), color);
    }
}

/// prints nothing without DEBUG, as the engine builds it
#[no_mangle]
pub extern "C" fn AAS_PrintTravelType(_traveltype: c_int) {}

#[no_mangle]
pub unsafe extern "C" fn AAS_DrawArrow(start: *mut f32, end: *mut f32, linecolor: c_int, arrowcolor: c_int) {
    let mut dir = [0f32; 3];
    let mut cross = [0f32; 3];
    let mut p1 = [0f32; 3];
    let mut p2 = [0f32; 3];
    let up: vec3_t = [0.0, 0.0, 1.0];

    VectorSubtract(end, start, dir.as_mut_ptr());
    VectorNormalize(dir.as_mut_ptr());
    let dot = DotProduct(dir.as_ptr(), up.as_ptr());
    if dot as f64 > 0.99 || (dot as f64) < -0.99 {
        VectorSet(cross.as_mut_ptr(), 1.0, 0.0, 0.0);
    } else {
        CrossProduct(dir.as_ptr(), up.as_ptr(), cross.as_mut_ptr());
    }

    VectorMA(end, -6.0, dir.as_ptr(), p1.as_mut_ptr());
    VectorCopy(p1.as_ptr(), p2.as_mut_ptr());
    let p1c = p1;
    VectorMA(p1c.as_ptr(), 6.0, cross.as_ptr(), p1.as_mut_ptr());
    let p2c = p2;
    VectorMA(p2c.as_ptr(), -6.0, cross.as_ptr(), p2.as_mut_ptr());

    AAS_DebugLine(start, end, linecolor);
    AAS_DebugLine(p1.as_mut_ptr(), end, arrowcolor);
    AAS_DebugLine(p2.as_mut_ptr(), end, arrowcolor);
}

#[no_mangle]
pub unsafe extern "C" fn AAS_ShowReachability(reach: *mut aas_reachability_t) {
    let mut dir = [0f32; 3];
    let mut cmdmove = [0f32; 3];
    let mut velocity = [0f32; 3];
    let mut speed: f32 = 0.0;
    let mut move_: aas_clientmove_t = std::mem::zeroed();
    let r = &mut *reach;

    AAS_ShowAreaPolygons(r.areanum, 5, qtrue);
    //AAS_ShowArea(reach->areanum, qtrue);
    AAS_DrawArrow(r.start.as_mut_ptr(), r.end.as_mut_ptr(), LINECOLOR_BLUE, LINECOLOR_YELLOW);
    //
    if (r.traveltype & TRAVELTYPE_MASK) == TRAVEL_JUMP || (r.traveltype & TRAVELTYPE_MASK) == TRAVEL_WALKOFFLEDGE {
        AAS_HorizontalVelocityForJump(aassettings.phys_jumpvel, r.start.as_mut_ptr(), r.end.as_mut_ptr(), &mut speed);
        //
        VectorSubtract(r.end.as_ptr(), r.start.as_ptr(), dir.as_mut_ptr());
        dir[2] = 0.0;
        VectorNormalize(dir.as_mut_ptr());
        //set the velocity
        VectorScale(dir.as_ptr(), speed, velocity.as_mut_ptr());
        //set the command movement
        VectorClear(cmdmove.as_mut_ptr());
        cmdmove[2] = aassettings.phys_jumpvel;
        //
        AAS_PredictClientMovement(
            &mut move_,
            -1,
            r.start.as_mut_ptr(),
            PRESENCE_NORMAL,
            qtrue,
            velocity.as_mut_ptr(),
            cmdmove.as_mut_ptr(),
            3,
            30,
            0.1,
            SE_HITGROUND | SE_ENTERWATER | SE_ENTERSLIME | SE_ENTERLAVA | SE_HITGROUNDDAMAGE,
            0,
            qtrue,
        );
        //
        if (r.traveltype & TRAVELTYPE_MASK) == TRAVEL_JUMP {
            AAS_JumpReachRunStart(reach, dir.as_mut_ptr());
            AAS_DrawCross(dir.as_mut_ptr(), 4.0, LINECOLOR_BLUE);
        }
    } else if (r.traveltype & TRAVELTYPE_MASK) == TRAVEL_ROCKETJUMP {
        let zvel = AAS_RocketJumpZVelocity(r.start.as_mut_ptr());
        AAS_HorizontalVelocityForJump(zvel, r.start.as_mut_ptr(), r.end.as_mut_ptr(), &mut speed);
        //
        VectorSubtract(r.end.as_ptr(), r.start.as_ptr(), dir.as_mut_ptr());
        dir[2] = 0.0;
        VectorNormalize(dir.as_mut_ptr());
        //get command movement
        VectorScale(dir.as_ptr(), speed, cmdmove.as_mut_ptr());
        VectorSet(velocity.as_mut_ptr(), 0.0, 0.0, zvel);
        //
        AAS_PredictClientMovement(
            &mut move_,
            -1,
            r.start.as_mut_ptr(),
            PRESENCE_NORMAL,
            qtrue,
            velocity.as_mut_ptr(),
            cmdmove.as_mut_ptr(),
            30,
            30,
            0.1,
            SE_ENTERWATER | SE_ENTERSLIME | SE_ENTERLAVA | SE_HITGROUNDDAMAGE | SE_TOUCHJUMPPAD | SE_HITGROUNDAREA,
            r.areanum,
            qtrue,
        );
    } else if (r.traveltype & TRAVELTYPE_MASK) == TRAVEL_JUMPPAD {
        VectorSet(cmdmove.as_mut_ptr(), 0.0, 0.0, 0.0);
        //
        VectorSubtract(r.end.as_ptr(), r.start.as_ptr(), dir.as_mut_ptr());
        dir[2] = 0.0;
        VectorNormalize(dir.as_mut_ptr());
        //set the velocity
        //NOTE: the edgenum is the horizontal velocity
        VectorScale(dir.as_ptr(), r.edgenum as f32, velocity.as_mut_ptr());
        //NOTE: the facenum is the Z velocity
        velocity[2] = r.facenum as f32;
        //
        AAS_PredictClientMovement(
            &mut move_,
            -1,
            r.start.as_mut_ptr(),
            PRESENCE_NORMAL,
            qtrue,
            velocity.as_mut_ptr(),
            cmdmove.as_mut_ptr(),
            30,
            30,
            0.1,
            SE_ENTERWATER | SE_ENTERSLIME | SE_ENTERLAVA | SE_HITGROUNDDAMAGE | SE_TOUCHJUMPPAD | SE_HITGROUNDAREA,
            r.areanum,
            qtrue,
        );
    }
}

// AAS_ShowReachableAreas' function statics
static mut reach_shown: aas_reachability_t = unsafe { std::mem::zeroed() };
static mut reach_index: c_int = 0;
static mut reach_lastareanum: c_int = 0;
static mut reach_lasttime: f32 = 0.0;

#[no_mangle]
pub unsafe extern "C" fn AAS_ShowReachableAreas(areanum: c_int) {
    if areanum != reach_lastareanum {
        reach_index = 0;
        reach_lastareanum = areanum;
    }
    let settings = &*aasworld.areasettings.offset(areanum as isize);
    //
    if settings.numreachableareas == 0 {
        return;
    }
    //
    if reach_index >= settings.numreachableareas {
        reach_index = 0;
    }
    //
    if (AAS_Time() - reach_lasttime) as f64 > 1.5 {
        reach_shown = *aasworld
            .reachability
            .offset(settings.firstreachablearea.wrapping_add(reach_index) as isize);
        reach_index += 1;
        reach_lasttime = AAS_Time();
        AAS_PrintTravelType(reach_shown.traveltype & TRAVELTYPE_MASK);
        bprint!(PRT_MESSAGE, "\n");
    }
    AAS_ShowReachability(addr_of_mut!(reach_shown));
}

#[no_mangle]
pub unsafe extern "C" fn AAS_FloodAreas_r(areanum: c_int, cluster: c_int, done: *mut c_int) {
    AAS_ShowAreaPolygons(areanum, 1, qtrue);
    //pointer to the convex area
    let area = &*aasworld.areas.offset(areanum as isize);
    let settings = &*aasworld.areasettings.offset(areanum as isize);
    //walk through the faces of the area
    for i in 0..area.numfaces.max(0) {
        let facenum = (*aasworld.faceindex.offset(area.firstface.wrapping_add(i) as isize)).wrapping_abs();
        let face = &*aasworld.faces.offset(facenum as isize);
        let nextareanum = if face.frontarea == areanum { face.backarea } else { face.frontarea };
        if nextareanum == 0 {
            continue;
        }
        if *done.offset(nextareanum as isize) != 0 {
            continue;
        }
        *done.offset(nextareanum as isize) = qtrue;
        if (*aasworld.areasettings.offset(nextareanum as isize)).contents & AREACONTENTS_VIEWPORTAL != 0 {
            continue;
        }
        if AAS_AreaCluster(nextareanum) != cluster {
            continue;
        }
        AAS_FloodAreas_r(nextareanum, cluster, done);
    }
    //
    for i in 0..settings.numreachableareas.max(0) {
        let reach = &*aasworld.reachability.offset(settings.firstreachablearea.wrapping_add(i) as isize);
        let nextareanum = reach.areanum;
        if nextareanum == 0 {
            continue;
        }
        if *done.offset(nextareanum as isize) != 0 {
            continue;
        }
        *done.offset(nextareanum as isize) = qtrue;
        if (*aasworld.areasettings.offset(nextareanum as isize)).contents & AREACONTENTS_VIEWPORTAL != 0 {
            continue;
        }
        if AAS_AreaCluster(nextareanum) != cluster {
            continue;
        }
        AAS_FloodAreas_r(nextareanum, cluster, done);
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_FloodAreas(origin: *mut f32) {
    let done = GetClearedMemory(
        (aasworld.numareas as i64 as u64).wrapping_mul(size_of::<c_int>() as u64) as _,
    ) as *mut c_int;
    let areanum = AAS_PointAreaNum(origin);
    let cluster = AAS_AreaCluster(areanum);
    AAS_FloodAreas_r(areanum, cluster, done);
}
