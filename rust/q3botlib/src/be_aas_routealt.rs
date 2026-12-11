//! be_aas_routealt.c: alternative route goals: areas about midway between
//! start and goal, grouped into clusters, one goal per cluster
//! (ENABLE_ALTROUTING is defined, ALTROUTE_DEBUG is not).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_int, c_ushort};

use crate::shared::*;

// defined in other botlib files
use crate::be_aas_main::{zeroed_vec, AasWorld};
use crate::be_aas_reach::AAS_AreaReachability;
use crate::be_aas_route::AAS_AreaRouteToGoalArea;

pub(crate) fn AAS_AltRoutingFloodCluster_r(areanum: c_int, aasworld: &mut AasWorld) {
    //add the current area to the areas of the current cluster
    aasworld.clusterareas[aasworld.numclusterareas as usize] = areanum;
    aasworld.numclusterareas += 1;
    //remove the area from the mid range areas
    aasworld.midrangeareas[areanum as usize].valid = qfalse;
    //flood to other areas through the faces of this area
    let area = aasworld.areas[areanum as usize];
    for i in 0..area.numfaces.max(0) {
        let face = aasworld.faces[aasworld.faceindex[area.firstface.wrapping_add(i) as usize].wrapping_abs() as usize];
        //get the area at the other side of the face
        let otherareanum = if face.frontarea == areanum { face.backarea } else { face.frontarea };
        //if there is an area at the other side of this face
        if otherareanum == 0 {
            continue;
        }
        //if the other area is not a midrange area
        if aasworld.midrangeareas[otherareanum as usize].valid == 0 {
            continue;
        }
        //
        AAS_AltRoutingFloodCluster_r(otherareanum, aasworld);
    }
}

/// AAS_AreaTravelTimeToGoalArea with the origin possibly NULL
fn area_travel_time(
    areanum: AreaNum,
    origin: Option<&vec3_t>,
    goalareanum: AreaNum,
    travelflags: c_int,
    aasworld: &mut AasWorld,
) -> c_int {
    let mut traveltime: c_int = 0;
    let mut reachnum: c_int = 0;

    if AAS_AreaRouteToGoalArea(areanum, origin, goalareanum, travelflags, &mut traveltime, &mut reachnum, aasworld) != 0
    {
        return traveltime;
    }
    0
}

/// maxaltroutegoals = altroutegoals.len()
pub(crate) fn AAS_AlternativeRouteGoals(
    start: &vec3_t,
    startareanum: c_int,
    _goal: &vec3_t,
    goalareanum: c_int,
    travelflags: c_int,
    altroutegoals: &mut [aas_altroutegoal_t],
    type_: c_int,
    aasworld: &mut AasWorld,
) -> c_int {
    let mut mid = [0f32; 3];
    let mut dir = [0f32; 3];

    if startareanum == 0 || goalareanum == 0 {
        return 0;
    }
    //travel time towards the goal area
    let goaltraveltime = area_travel_time(startareanum, Some(start), goalareanum, travelflags, aasworld);
    //clear the midrange areas
    let n = (aasworld.numareas.max(0) as usize).min(aasworld.midrangeareas.len());
    aasworld.midrangeareas[..n].fill(midrangearea_t::default());
    let mut numaltroutegoals = 0;
    //
    let mut nummidrangeareas: c_int = 0;
    //
    for i in 1..aasworld.numareas.max(1) {
        let contents = aasworld.areasettings[i as usize].contents;
        //
        if type_ & ALTROUTEGOAL_ALL == 0
            && !(type_ & ALTROUTEGOAL_CLUSTERPORTALS != 0 && contents & AREACONTENTS_CLUSTERPORTAL != 0)
            && !(type_ & ALTROUTEGOAL_VIEWPORTALS != 0 && contents & AREACONTENTS_VIEWPORTAL != 0)
        {
            continue;
        }
        //if the area has no reachabilities
        if AAS_AreaReachability(i, aasworld) == 0 {
            continue;
        }
        //tavel time from the area to the start area
        let starttime = area_travel_time(startareanum, Some(start), i, travelflags, aasworld);
        if starttime == 0 {
            continue;
        }
        //if the travel time from the start to the area is greater than the shortest goal travel time
        if starttime as f32 > 1.1f32 * goaltraveltime as f32 {
            continue;
        }
        //travel time from the area to the goal area
        let goaltime = area_travel_time(i, None, goalareanum, travelflags, aasworld);
        if goaltime == 0 {
            continue;
        }
        //if the travel time from the area to the goal is greater than the shortest goal travel time
        if goaltime as f32 > 0.8f32 * goaltraveltime as f32 {
            continue;
        }
        //this is a mid range area
        let m = &mut aasworld.midrangeareas[i as usize];
        m.valid = qtrue;
        m.starttime = starttime as c_ushort;
        m.goaltime = goaltime as c_ushort;
        Log_Write!(c"%d midrange area %d", nummidrangeareas, i);
        nummidrangeareas += 1;
    }
    //
    for i in 1..aasworld.numareas.max(1) {
        if aasworld.midrangeareas[i as usize].valid == 0 {
            continue;
        }
        //get the areas in one cluster
        aasworld.numclusterareas = 0;
        AAS_AltRoutingFloodCluster_r(i, aasworld);
        //now we've got a cluster with areas through which an alternative route could go
        //get the 'center' of the cluster
        VectorClear(&mut mid);
        for j in 0..aasworld.numclusterareas as usize {
            let c = aasworld.areas[aasworld.clusterareas[j] as usize].center;
            let m = mid;
            VectorAdd(&m, &c, &mut mid);
        }
        let m = mid;
        VectorScale_d(&m, 1.0 / aasworld.numclusterareas as f64, &mut mid);
        //get the area closest to the center of the cluster
        let mut bestdist: f32 = 999999.0;
        let mut bestareanum = 0;
        for j in 0..aasworld.numclusterareas as usize {
            let c = aasworld.areas[aasworld.clusterareas[j] as usize].center;
            VectorSubtract(&mid, &c, &mut dir);
            let dist = VectorLength(&dir);
            if dist < bestdist {
                bestdist = dist;
                bestareanum = aasworld.clusterareas[j];
            }
        }
        //now we've got an area for an alternative route
        //FIXME: add alternative goal origin
        let Some(g) = altroutegoals.get_mut(numaltroutegoals as usize) else { break };
        let best = aasworld.midrangeareas[bestareanum as usize];
        VectorCopy(&aasworld.areas[bestareanum as usize].center, &mut g.origin);
        g.areanum = bestareanum;
        g.starttraveltime = best.starttime;
        g.goaltraveltime = best.goaltime;
        g.extratraveltime = (best.starttime as c_int + best.goaltime as c_int).wrapping_sub(goaltraveltime) as c_ushort;
        numaltroutegoals += 1;
        //
        //don't return more than the maximum alternative route goals
        if numaltroutegoals as usize >= altroutegoals.len() {
            break;
        }
    }
    numaltroutegoals
}

pub(crate) fn AAS_InitAlternativeRouting(aasworld: &mut AasWorld) {
    let n = aasworld.numareas.max(0) as usize;
    aasworld.midrangeareas = zeroed_vec(n);
    aasworld.clusterareas = zeroed_vec(n);
}

pub(crate) fn AAS_ShutdownAlternativeRouting(aasworld: &mut AasWorld) {
    aasworld.midrangeareas = Vec::new();
    aasworld.clusterareas = Vec::new();
    aasworld.numclusterareas = 0;
}
