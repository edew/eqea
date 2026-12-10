//! be_aas_routealt.c: alternative route goals: areas about midway between
//! start and goal, grouped into clusters, one goal per cluster
//! (ENABLE_ALTROUTING is defined, ALTROUTE_DEBUG is not).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_int, c_ushort, c_void};
use std::mem::size_of;

use crate::l_memory::{FreeMemory, GetMemory};
use crate::shared::*;

// defined in other botlib files
use crate::be_aas_main::AasWorld;
use crate::be_aas_reach::aas_area_reachability;
use crate::be_aas_route::aas_area_travel_time_to_goal_area;

pub(crate) unsafe fn AAS_AltRoutingFloodCluster_r(areanum: c_int, aasworld: &mut AasWorld) {
    //add the current area to the areas of the current cluster
    *aasworld.clusterareas.offset(aasworld.numclusterareas as isize) = areanum;
    aasworld.numclusterareas += 1;
    //remove the area from the mid range areas
    (*aasworld.midrangeareas.offset(areanum as isize)).valid = qfalse;
    //flood to other areas through the faces of this area
    let area = &*aasworld.areas.as_mut_ptr().offset(areanum as isize);
    for i in 0..area.numfaces.max(0) {
        let face = &*aasworld
            .faces
            .as_mut_ptr()
            .offset((*aasworld.faceindex.as_mut_ptr().offset(area.firstface.wrapping_add(i) as isize)).wrapping_abs()
                as isize);
        //get the area at the other side of the face
        let otherareanum = if face.frontarea == areanum { face.backarea } else { face.frontarea };
        //if there is an area at the other side of this face
        if otherareanum == 0 {
            continue;
        }
        //if the other area is not a midrange area
        if (*aasworld.midrangeareas.offset(otherareanum as isize)).valid == 0 {
            continue;
        }
        //
        AAS_AltRoutingFloodCluster_r(otherareanum, aasworld);
    }
}

pub(crate) unsafe fn aas_alternative_route_goals(
    start: *mut f32,
    startareanum: c_int,
    _goal: *mut f32,
    goalareanum: c_int,
    travelflags: c_int,
    altroutegoals: *mut aas_altroutegoal_t,
    maxaltroutegoals: c_int,
    type_: c_int,
    aasworld: &mut AasWorld,
) -> c_int {
    let mut mid = [0f32; 3];
    let mut dir = [0f32; 3];

    if startareanum == 0 || goalareanum == 0 {
        return 0;
    }
    //travel time towards the goal area
    let goaltraveltime = aas_area_travel_time_to_goal_area(startareanum, start, goalareanum, travelflags, aasworld);
    //clear the midrange areas
    std::ptr::write_bytes(
        aasworld.midrangeareas as *mut u8,
        0,
        (aasworld.numareas as i64 as u64).wrapping_mul(size_of::<midrangearea_t>() as u64) as usize,
    );
    let mut numaltroutegoals = 0;
    //
    let mut nummidrangeareas: c_int = 0;
    //
    for i in 1..aasworld.numareas.max(1) {
        let contents = (*aasworld.areasettings.as_mut_ptr().offset(i as isize)).contents;
        //
        if type_ & ALTROUTEGOAL_ALL == 0
            && !(type_ & ALTROUTEGOAL_CLUSTERPORTALS != 0 && contents & AREACONTENTS_CLUSTERPORTAL != 0)
            && !(type_ & ALTROUTEGOAL_VIEWPORTALS != 0 && contents & AREACONTENTS_VIEWPORTAL != 0)
        {
            continue;
        }
        //if the area has no reachabilities
        if aas_area_reachability(i, aasworld) == 0 {
            continue;
        }
        //tavel time from the area to the start area
        let starttime = aas_area_travel_time_to_goal_area(startareanum, start, i, travelflags, aasworld);
        if starttime == 0 {
            continue;
        }
        //if the travel time from the start to the area is greater than the shortest goal travel time
        if starttime as f32 > 1.1f32 * goaltraveltime as f32 {
            continue;
        }
        //travel time from the area to the goal area
        let goaltime = aas_area_travel_time_to_goal_area(i, null_mut(), goalareanum, travelflags, aasworld);
        if goaltime == 0 {
            continue;
        }
        //if the travel time from the area to the goal is greater than the shortest goal travel time
        if goaltime as f32 > 0.8f32 * goaltraveltime as f32 {
            continue;
        }
        //this is a mid range area
        let m = &mut *aasworld.midrangeareas.offset(i as isize);
        m.valid = qtrue;
        m.starttime = starttime as c_ushort;
        m.goaltime = goaltime as c_ushort;
        Log_Write!(c"%d midrange area %d".as_ptr(), nummidrangeareas, i);
        nummidrangeareas += 1;
    }
    //
    for i in 1..aasworld.numareas.max(1) {
        if (*aasworld.midrangeareas.offset(i as isize)).valid == 0 {
            continue;
        }
        //get the areas in one cluster
        aasworld.numclusterareas = 0;
        AAS_AltRoutingFloodCluster_r(i, aasworld);
        //now we've got a cluster with areas through which an alternative route could go
        //get the 'center' of the cluster
        VectorClear(mid.as_mut_ptr());
        for j in 0..aasworld.numclusterareas as isize {
            let c = (*aasworld.areas.as_mut_ptr().offset(*aasworld.clusterareas.offset(j) as isize)).center;
            let m = mid;
            VectorAdd(m.as_ptr(), c.as_ptr(), mid.as_mut_ptr());
        }
        let m = mid;
        VectorScale_d(m.as_ptr(), 1.0 / aasworld.numclusterareas as f64, mid.as_mut_ptr());
        //get the area closest to the center of the cluster
        let mut bestdist: f32 = 999999.0;
        let mut bestareanum = 0;
        for j in 0..aasworld.numclusterareas as isize {
            let c = (*aasworld.areas.as_mut_ptr().offset(*aasworld.clusterareas.offset(j) as isize)).center;
            VectorSubtract(mid.as_ptr(), c.as_ptr(), dir.as_mut_ptr());
            let dist = VectorLength(dir.as_ptr());
            if dist < bestdist {
                bestdist = dist;
                bestareanum = *aasworld.clusterareas.offset(j);
            }
        }
        //now we've got an area for an alternative route
        //FIXME: add alternative goal origin
        let g = &mut *altroutegoals.offset(numaltroutegoals as isize);
        let best = &*aasworld.midrangeareas.offset(bestareanum as isize);
        VectorCopy((*aasworld.areas.as_mut_ptr().offset(bestareanum as isize)).center.as_ptr(), g.origin.as_mut_ptr());
        g.areanum = bestareanum;
        g.starttraveltime = best.starttime;
        g.goaltraveltime = best.goaltime;
        g.extratraveltime = (best.starttime as c_int + best.goaltime as c_int).wrapping_sub(goaltraveltime) as c_ushort;
        numaltroutegoals += 1;
        //
        //don't return more than the maximum alternative route goals
        if numaltroutegoals >= maxaltroutegoals {
            break;
        }
    }
    numaltroutegoals
}

/// `aas_alternative_route_goals` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_AlternativeRouteGoals(
    start: *mut f32,
    startareanum: c_int,
    _goal: *mut f32,
    goalareanum: c_int,
    travelflags: c_int,
    altroutegoals: *mut aas_altroutegoal_t,
    maxaltroutegoals: c_int,
    type_: c_int,
) -> c_int {
    aas_alternative_route_goals(
        start,
        startareanum,
        _goal,
        goalareanum,
        travelflags,
        altroutegoals,
        maxaltroutegoals,
        type_,
        unsafe { crate::be_aas_main::AASWORLD.get() },
    )
}

pub(crate) unsafe fn AAS_InitAlternativeRouting(aasworld: &mut AasWorld) {
    if !aasworld.midrangeareas.is_null() {
        FreeMemory(aasworld.midrangeareas as *mut c_void);
    }
    aasworld.midrangeareas =
        GetMemory((aasworld.numareas as i64 as u64).wrapping_mul(size_of::<midrangearea_t>() as u64) as _)
            as *mut midrangearea_t;
    if !aasworld.clusterareas.is_null() {
        FreeMemory(aasworld.clusterareas as *mut c_void);
    }
    aasworld.clusterareas =
        GetMemory((aasworld.numareas as i64 as u64).wrapping_mul(size_of::<c_int>() as u64) as _) as *mut c_int;
}

pub(crate) unsafe fn AAS_ShutdownAlternativeRouting(aasworld: &mut AasWorld) {
    if !aasworld.midrangeareas.is_null() {
        FreeMemory(aasworld.midrangeareas as *mut c_void);
    }
    aasworld.midrangeareas = null_mut();
    if !aasworld.clusterareas.is_null() {
        FreeMemory(aasworld.clusterareas as *mut c_void);
    }
    aasworld.clusterareas = null_mut();
    aasworld.numclusterareas = 0;
}
