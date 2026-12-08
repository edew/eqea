//! be_aas_routealt.c: alternative route goals: areas about midway between
//! start and goal, grouped into clusters, one goal per cluster
//! (ENABLE_ALTROUTING is defined, ALTROUTE_DEBUG is not).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_int, c_ushort, c_void};
use std::mem::size_of;

use crate::l_log::log_write;
use crate::l_memory::{FreeMemory, GetMemory};
use crate::shared::*;

// defined in other botlib files
use crate::be_aas_main::{aasworld};
use crate::be_aas_reach::{AAS_AreaReachability};
use crate::be_aas_route::{AAS_AreaTravelTimeToGoalArea};

#[no_mangle]
pub static mut midrangeareas: *mut midrangearea_t = null_mut();
#[no_mangle]
pub static mut clusterareas: *mut c_int = null_mut();
#[no_mangle]
pub static mut numclusterareas: c_int = 0;

#[no_mangle]
pub unsafe extern "C" fn AAS_AltRoutingFloodCluster_r(areanum: c_int) {
    //add the current area to the areas of the current cluster
    *clusterareas.offset(numclusterareas as isize) = areanum;
    numclusterareas += 1;
    //remove the area from the mid range areas
    (*midrangeareas.offset(areanum as isize)).valid = qfalse;
    //flood to other areas through the faces of this area
    let area = &*aasworld.areas.offset(areanum as isize);
    for i in 0..area.numfaces.max(0) {
        let face = &*aasworld
            .faces
            .offset((*aasworld.faceindex.offset(area.firstface.wrapping_add(i) as isize)).wrapping_abs() as isize);
        //get the area at the other side of the face
        let otherareanum = if face.frontarea == areanum { face.backarea } else { face.frontarea };
        //if there is an area at the other side of this face
        if otherareanum == 0 {
            continue;
        }
        //if the other area is not a midrange area
        if (*midrangeareas.offset(otherareanum as isize)).valid == 0 {
            continue;
        }
        //
        AAS_AltRoutingFloodCluster_r(otherareanum);
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_AlternativeRouteGoals(
    start: *mut f32,
    startareanum: c_int,
    _goal: *mut f32,
    goalareanum: c_int,
    travelflags: c_int,
    altroutegoals: *mut aas_altroutegoal_t,
    maxaltroutegoals: c_int,
    type_: c_int,
) -> c_int {
    let mut mid = [0f32; 3];
    let mut dir = [0f32; 3];

    if startareanum == 0 || goalareanum == 0 {
        return 0;
    }
    //travel time towards the goal area
    let goaltraveltime = AAS_AreaTravelTimeToGoalArea(startareanum, start, goalareanum, travelflags);
    //clear the midrange areas
    std::ptr::write_bytes(
        midrangeareas as *mut u8,
        0,
        (aasworld.numareas as i64 as u64).wrapping_mul(size_of::<midrangearea_t>() as u64) as usize,
    );
    let mut numaltroutegoals = 0;
    //
    let mut nummidrangeareas: c_int = 0;
    //
    for i in 1..aasworld.numareas.max(1) {
        let contents = (*aasworld.areasettings.offset(i as isize)).contents;
        //
        if type_ & ALTROUTEGOAL_ALL == 0
            && !(type_ & ALTROUTEGOAL_CLUSTERPORTALS != 0 && contents & AREACONTENTS_CLUSTERPORTAL != 0)
            && !(type_ & ALTROUTEGOAL_VIEWPORTALS != 0 && contents & AREACONTENTS_VIEWPORTAL != 0)
        {
            continue;
        }
        //if the area has no reachabilities
        if AAS_AreaReachability(i) == 0 {
            continue;
        }
        //tavel time from the area to the start area
        let starttime = AAS_AreaTravelTimeToGoalArea(startareanum, start, i, travelflags);
        if starttime == 0 {
            continue;
        }
        //if the travel time from the start to the area is greater than the shortest goal travel time
        if starttime as f32 > 1.1f32 * goaltraveltime as f32 {
            continue;
        }
        //travel time from the area to the goal area
        let goaltime = AAS_AreaTravelTimeToGoalArea(i, null_mut(), goalareanum, travelflags);
        if goaltime == 0 {
            continue;
        }
        //if the travel time from the area to the goal is greater than the shortest goal travel time
        if goaltime as f32 > 0.8f32 * goaltraveltime as f32 {
            continue;
        }
        //this is a mid range area
        let m = &mut *midrangeareas.offset(i as isize);
        m.valid = qtrue;
        m.starttime = starttime as c_ushort;
        m.goaltime = goaltime as c_ushort;
        log_write(c"%d midrange area %d".as_ptr(), nummidrangeareas, i);
        nummidrangeareas += 1;
    }
    //
    for i in 1..aasworld.numareas.max(1) {
        if (*midrangeareas.offset(i as isize)).valid == 0 {
            continue;
        }
        //get the areas in one cluster
        numclusterareas = 0;
        AAS_AltRoutingFloodCluster_r(i);
        //now we've got a cluster with areas through which an alternative route could go
        //get the 'center' of the cluster
        VectorClear(mid.as_mut_ptr());
        for j in 0..numclusterareas as isize {
            let c = (*aasworld.areas.offset(*clusterareas.offset(j) as isize)).center;
            let m = mid;
            VectorAdd(m.as_ptr(), c.as_ptr(), mid.as_mut_ptr());
        }
        let m = mid;
        VectorScale_d(m.as_ptr(), 1.0 / numclusterareas as f64, mid.as_mut_ptr());
        //get the area closest to the center of the cluster
        let mut bestdist: f32 = 999999.0;
        let mut bestareanum = 0;
        for j in 0..numclusterareas as isize {
            let c = (*aasworld.areas.offset(*clusterareas.offset(j) as isize)).center;
            VectorSubtract(mid.as_ptr(), c.as_ptr(), dir.as_mut_ptr());
            let dist = VectorLength(dir.as_ptr());
            if dist < bestdist {
                bestdist = dist;
                bestareanum = *clusterareas.offset(j);
            }
        }
        //now we've got an area for an alternative route
        //FIXME: add alternative goal origin
        let g = &mut *altroutegoals.offset(numaltroutegoals as isize);
        let best = &*midrangeareas.offset(bestareanum as isize);
        VectorCopy(
            (*aasworld.areas.offset(bestareanum as isize)).center.as_ptr(),
            g.origin.as_mut_ptr(),
        );
        g.areanum = bestareanum;
        g.starttraveltime = best.starttime;
        g.goaltraveltime = best.goaltime;
        g.extratraveltime =
            (best.starttime as c_int + best.goaltime as c_int).wrapping_sub(goaltraveltime) as c_ushort;
        numaltroutegoals += 1;
        //
        //don't return more than the maximum alternative route goals
        if numaltroutegoals >= maxaltroutegoals {
            break;
        }
    }
    numaltroutegoals
}

#[no_mangle]
pub unsafe extern "C" fn AAS_InitAlternativeRouting() {
    if !midrangeareas.is_null() {
        FreeMemory(midrangeareas as *mut c_void);
    }
    midrangeareas = GetMemory(
        (aasworld.numareas as i64 as u64).wrapping_mul(size_of::<midrangearea_t>() as u64) as _,
    ) as *mut midrangearea_t;
    if !clusterareas.is_null() {
        FreeMemory(clusterareas as *mut c_void);
    }
    clusterareas =
        GetMemory((aasworld.numareas as i64 as u64).wrapping_mul(size_of::<c_int>() as u64) as _) as *mut c_int;
}

#[no_mangle]
pub unsafe extern "C" fn AAS_ShutdownAlternativeRouting() {
    if !midrangeareas.is_null() {
        FreeMemory(midrangeareas as *mut c_void);
    }
    midrangeareas = null_mut();
    if !clusterareas.is_null() {
        FreeMemory(clusterareas as *mut c_void);
    }
    clusterareas = null_mut();
    numclusterareas = 0;
}
