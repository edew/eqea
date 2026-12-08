//! be_aas_cluster.c: divides the AAS areas into clusters separated by
//! cluster portals (areas the routing passes from one cluster to the
//! next), when the .aas file has none or clustering is forced.
//!
//! The commented-out and `#if 0` functions of the C (AAS_MapContainsTeleporters,
//! AAS_NonConvexFaces, AAS_CanMergeAreas, AAS_NonConvexEdges,
//! AAS_CanMergeFaces, AAS_FloodCluster_r, AAS_RemoveTeleporterPortals,
//! AAS_FloodClusterReachabilities, AAS_RemoveNotClusterClosingPortals,
//! AAS_AddTeleporterPortals) are not built and not ported.
//!
//! Found in the C, and what the port does instead:
//! - `AAS_CheckAreaForPossiblePortals` collects front and back faces and
//!   areas into arrays of MAX_PORTALAREAS (1024) without a bound check (the
//!   faces of up to 1024 areas can be more). The port gives up on the area
//!   (no portal, return 0) when one of them is full.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_ulong};

use crate::l_libvar::LibVarGetValue;
use crate::l_log::log_write;
use crate::l_memory::{FreeMemory, GetClearedMemory};
use crate::shared::*;
use q3shared::c_ftoi;

// defined in other botlib files
use crate::be_aas_main::{aasworld};
use crate::be_aas_reach::{AAS_AreaReachability};
extern "C" {
    /// be_aas_main.c
    fn AAS_Error(fmt: *const c_char, ...);
}

const AAS_MAX_PORTALS: c_int = 65536;
const AAS_MAX_PORTALINDEXSIZE: c_int = 65536;
const AAS_MAX_CLUSTERS: c_int = 65536;
//
const MAX_PORTALAREAS: usize = 1024;

/// do not flood through area faces, only use reachabilities
#[no_mangle]
pub static mut nofaceflood: c_int = qtrue;

#[inline]
unsafe fn settings(i: c_int) -> *mut aas_areasettings_t {
    aasworld.areasettings.offset(i as isize)
}
#[inline]
unsafe fn portal_at(i: c_int) -> *mut aas_portal_t {
    aasworld.portals.offset(i as isize)
}
#[inline]
unsafe fn cluster_at(i: c_int) -> *mut aas_cluster_t {
    aasworld.clusters.offset(i as isize)
}
#[inline]
unsafe fn area_at(i: c_int) -> *mut aas_area_t {
    aasworld.areas.offset(i as isize)
}
#[inline]
unsafe fn face_at(i: c_int) -> *mut aas_face_t {
    aasworld.faces.offset(i as isize)
}
#[inline]
unsafe fn faceindex(i: c_int) -> c_int {
    *aasworld.faceindex.offset(i as isize)
}
#[inline]
unsafe fn edgeindex(i: c_int) -> c_int {
    *aasworld.edgeindex.offset(i as isize)
}
#[inline]
unsafe fn portalindex(i: c_int) -> c_int {
    *aasworld.portalindex.offset(i as isize)
}
#[inline]
unsafe fn reach_at(i: c_int) -> *mut aas_reachability_t {
    aasworld.reachability.offset(i as isize)
}

#[no_mangle]
pub unsafe extern "C" fn AAS_RemoveClusterAreas() {
    for i in 1..aasworld.numareas {
        (*settings(i)).cluster = 0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_ClearCluster(clusternum: c_int) {
    for i in 1..aasworld.numareas {
        if (*settings(i)).cluster == clusternum {
            (*settings(i)).cluster = 0;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_RemovePortalsClusterReference(clusternum: c_int) {
    for portalnum in 1..aasworld.numportals {
        if (*portal_at(portalnum)).frontcluster == clusternum {
            (*portal_at(portalnum)).frontcluster = 0;
        }
        if (*portal_at(portalnum)).backcluster == clusternum {
            (*portal_at(portalnum)).backcluster = 0;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_UpdatePortal(areanum: c_int, clusternum: c_int) -> c_int {
    //find the portal of the area
    let mut portalnum = 1;
    while portalnum < aasworld.numportals {
        if (*portal_at(portalnum)).areanum == areanum {
            break;
        }
        portalnum += 1;
    }
    //
    if portalnum == aasworld.numportals {
        AAS_Error(c"no portal of area %d".as_ptr(), areanum);
        return qtrue;
    }
    //
    let portal = portal_at(portalnum);
    //if the portal is already fully updated
    if (*portal).frontcluster == clusternum {
        return qtrue;
    }
    if (*portal).backcluster == clusternum {
        return qtrue;
    }
    //if the portal has no front cluster yet
    if (*portal).frontcluster == 0 {
        (*portal).frontcluster = clusternum;
    }
    //if the portal has no back cluster yet
    else if (*portal).backcluster == 0 {
        (*portal).backcluster = clusternum;
    } else {
        //remove the cluster portal flag contents
        (*settings(areanum)).contents &= !AREACONTENTS_CLUSTERPORTAL;
        log_write(c"portal area %d is seperating more than two clusters\r\n".as_ptr(), areanum);
        return qfalse;
    }
    if aasworld.portalindexsize >= AAS_MAX_PORTALINDEXSIZE {
        AAS_Error(c"AAS_MAX_PORTALINDEXSIZE".as_ptr());
        return qtrue;
    }
    //set the area cluster number to the negative portal number
    (*settings(areanum)).cluster = portalnum.wrapping_neg();
    //add the portal to the cluster using the portal index
    let cluster = cluster_at(clusternum);
    *aasworld.portalindex.offset((*cluster).firstportal.wrapping_add((*cluster).numportals) as isize) = portalnum;
    aasworld.portalindexsize += 1;
    (*cluster).numportals += 1;
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn AAS_FloodClusterAreas_r(areanum: c_int, clusternum: c_int) -> c_int {
    //
    if areanum <= 0 || areanum >= aasworld.numareas {
        AAS_Error(c"AAS_FloodClusterAreas_r: areanum out of range".as_ptr());
        return qfalse;
    }
    //if the area is already part of a cluster
    if (*settings(areanum)).cluster > 0 {
        if (*settings(areanum)).cluster == clusternum {
            return qtrue;
        }
        //
        //there's a reachability going from one cluster to another only in one direction
        //
        AAS_Error(
            c"cluster %d touched cluster %d at area %d\r\n".as_ptr(),
            clusternum,
            (*settings(areanum)).cluster,
            areanum,
        );
        return qfalse;
    }
    //don't add the cluster portal areas to the clusters
    if (*settings(areanum)).contents & AREACONTENTS_CLUSTERPORTAL != 0 {
        return AAS_UpdatePortal(areanum, clusternum);
    }
    //set the area cluster number
    (*settings(areanum)).cluster = clusternum;
    (*settings(areanum)).clusterareanum = (*cluster_at(clusternum)).numareas;
    //the cluster has an extra area
    (*cluster_at(clusternum)).numareas += 1;

    let area = area_at(areanum);
    //use area faces to flood into adjacent areas
    if nofaceflood == 0 {
        for i in 0..(*area).numfaces {
            let facenum = faceindex((*area).firstface + i).wrapping_abs();
            let face = face_at(facenum);
            if (*face).frontarea == areanum {
                if (*face).backarea != 0 && AAS_FloodClusterAreas_r((*face).backarea, clusternum) == 0 {
                    return qfalse;
                }
            } else if (*face).frontarea != 0 && AAS_FloodClusterAreas_r((*face).frontarea, clusternum) == 0 {
                return qfalse;
            }
        }
    }
    //use the reachabilities to flood into other areas
    for i in 0..(*settings(areanum)).numreachableareas {
        let r = reach_at((*settings(areanum)).firstreachablearea + i);
        if (*r).areanum == 0 {
            continue;
        }
        if AAS_FloodClusterAreas_r((*r).areanum, clusternum) == 0 {
            return qfalse;
        }
    }
    qtrue
}

/// try to flood from all areas without cluster into areas with a cluster set
#[no_mangle]
pub unsafe extern "C" fn AAS_FloodClusterAreasUsingReachabilities(clusternum: c_int) -> c_int {
    let mut i = 1;
    while i < aasworld.numareas {
        //if this area already has a cluster set
        //if this area is a cluster portal
        if (*settings(i)).cluster != 0 || (*settings(i)).contents & AREACONTENTS_CLUSTERPORTAL != 0 {
            i += 1;
            continue;
        }
        //loop over the reachable areas from this area
        for j in 0..(*settings(i)).numreachableareas {
            //the reachable area
            let areanum = (*reach_at((*settings(i)).firstreachablearea + j)).areanum;
            //if this area is a cluster portal
            if (*settings(areanum)).contents & AREACONTENTS_CLUSTERPORTAL != 0 {
                continue;
            }
            //if this area has a cluster set
            if (*settings(areanum)).cluster != 0 {
                if AAS_FloodClusterAreas_r(i, clusternum) == 0 {
                    return qfalse;
                }
                i = 0;
                break;
            }
        }
        i += 1;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn AAS_NumberClusterPortals(clusternum: c_int) {
    let cluster = cluster_at(clusternum);
    for i in 0..(*cluster).numportals {
        let portalnum = portalindex((*cluster).firstportal + i);
        let portal = portal_at(portalnum);
        if (*portal).frontcluster == clusternum {
            (*portal).clusterareanum[0] = (*cluster).numareas;
        } else {
            (*portal).clusterareanum[1] = (*cluster).numareas;
        }
        (*cluster).numareas += 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_NumberClusterAreas(clusternum: c_int) {
    (*cluster_at(clusternum)).numareas = 0;
    (*cluster_at(clusternum)).numreachabilityareas = 0;
    //number all areas in this cluster WITH reachabilities
    for i in 1..aasworld.numareas {
        //
        if (*settings(i)).cluster != clusternum {
            continue;
        }
        //
        if AAS_AreaReachability(i) == 0 {
            continue;
        }
        //
        (*settings(i)).clusterareanum = (*cluster_at(clusternum)).numareas;
        //the cluster has an extra area
        (*cluster_at(clusternum)).numareas += 1;
        (*cluster_at(clusternum)).numreachabilityareas += 1;
    }
    //number all portals in this cluster WITH reachabilities
    let cluster = cluster_at(clusternum);
    for i in 0..(*cluster).numportals {
        let portalnum = portalindex((*cluster).firstportal + i);
        let portal = portal_at(portalnum);
        if AAS_AreaReachability((*portal).areanum) == 0 {
            continue;
        }
        if (*portal).frontcluster == clusternum {
            (*portal).clusterareanum[0] = (*cluster).numareas;
        } else {
            (*portal).clusterareanum[1] = (*cluster).numareas;
        }
        (*cluster).numareas += 1;
        (*cluster_at(clusternum)).numreachabilityareas += 1;
    }
    //number all areas in this cluster WITHOUT reachabilities
    for i in 1..aasworld.numareas {
        //
        if (*settings(i)).cluster != clusternum {
            continue;
        }
        //
        if AAS_AreaReachability(i) != 0 {
            continue;
        }
        //
        (*settings(i)).clusterareanum = (*cluster_at(clusternum)).numareas;
        //the cluster has an extra area
        (*cluster_at(clusternum)).numareas += 1;
    }
    //number all portals in this cluster WITHOUT reachabilities
    let cluster = cluster_at(clusternum);
    for i in 0..(*cluster).numportals {
        let portalnum = portalindex((*cluster).firstportal + i);
        let portal = portal_at(portalnum);
        if AAS_AreaReachability((*portal).areanum) != 0 {
            continue;
        }
        if (*portal).frontcluster == clusternum {
            (*portal).clusterareanum[0] = (*cluster).numareas;
        } else {
            (*portal).clusterareanum[1] = (*cluster).numareas;
        }
        (*cluster).numareas += 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_FindClusters() -> c_int {
    AAS_RemoveClusterAreas();
    //
    for i in 1..aasworld.numareas {
        //if the area is already part of a cluster
        if (*settings(i)).cluster != 0 {
            continue;
        }
        // if not flooding through faces only use areas that have reachabilities
        if nofaceflood != 0 && (*settings(i)).numreachableareas == 0 {
            continue;
        }
        //if the area is a cluster portal
        if (*settings(i)).contents & AREACONTENTS_CLUSTERPORTAL != 0 {
            continue;
        }
        if aasworld.numclusters >= AAS_MAX_CLUSTERS {
            AAS_Error(c"AAS_MAX_CLUSTERS".as_ptr());
            return qfalse;
        }
        let cluster = cluster_at(aasworld.numclusters);
        (*cluster).numareas = 0;
        (*cluster).numreachabilityareas = 0;
        (*cluster).firstportal = aasworld.portalindexsize;
        (*cluster).numportals = 0;
        //flood the areas in this cluster
        if AAS_FloodClusterAreas_r(i, aasworld.numclusters) == 0 {
            return qfalse;
        }
        if AAS_FloodClusterAreasUsingReachabilities(aasworld.numclusters) == 0 {
            return qfalse;
        }
        //number the cluster areas
        AAS_NumberClusterAreas(aasworld.numclusters);
        aasworld.numclusters += 1;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn AAS_CreatePortals() {
    for i in 1..aasworld.numareas {
        //if the area is a cluster portal
        if (*settings(i)).contents & AREACONTENTS_CLUSTERPORTAL != 0 {
            if aasworld.numportals >= AAS_MAX_PORTALS {
                AAS_Error(c"AAS_MAX_PORTALS".as_ptr());
                return;
            }
            let portal = portal_at(aasworld.numportals);
            (*portal).areanum = i;
            (*portal).frontcluster = 0;
            (*portal).backcluster = 0;
            aasworld.numportals += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_ConnectedAreas_r(areanums: *mut c_int, numareas: c_int, connectedareas: *mut c_int, curarea: c_int) {
    *connectedareas.offset(curarea as isize) = qtrue;
    let area = area_at(*areanums.offset(curarea as isize));
    for i in 0..(*area).numfaces {
        let facenum = faceindex((*area).firstface + i).wrapping_abs();
        let face = face_at(facenum);
        //if the face is solid
        if (*face).faceflags & FACE_SOLID != 0 {
            continue;
        }
        //get the area at the other side of the face
        let otherareanum = if (*face).frontarea != *areanums.offset(curarea as isize) {
            (*face).frontarea
        } else {
            (*face).backarea
        };
        //check if the face is leading to one of the other areas
        let mut j = 0;
        while j < numareas {
            if *areanums.offset(j as isize) == otherareanum {
                break;
            }
            j += 1;
        }
        //if the face isn't leading to one of the other areas
        if j == numareas {
            continue;
        }
        //if the other area is already connected
        if *connectedareas.offset(j as isize) != 0 {
            continue;
        }
        //recursively proceed with the other area
        AAS_ConnectedAreas_r(areanums, numareas, connectedareas, j);
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_ConnectedAreas(areanums: *mut c_int, numareas: c_int) -> qboolean {
    let mut connectedareas = [0 as c_int; MAX_PORTALAREAS];

    if numareas < 1 {
        return qfalse as qboolean;
    }
    if numareas == 1 {
        return qtrue as qboolean;
    }
    AAS_ConnectedAreas_r(areanums, numareas, connectedareas.as_mut_ptr(), 0);
    for i in 0..numareas {
        if connectedareas[i as usize] == 0 {
            return qfalse as qboolean;
        }
    }
    qtrue as qboolean
}

/// gets adjacent areas with less presence types recursively
#[no_mangle]
pub unsafe extern "C" fn AAS_GetAdjacentAreasWithLessPresenceTypes_r(areanums: *mut c_int, mut numareas: c_int, curareanum: c_int) -> c_int {
    *areanums.offset(numareas as isize) = curareanum;
    numareas += 1;
    let area = area_at(curareanum);
    let presencetype = (*settings(curareanum)).presencetype;
    for i in 0..(*area).numfaces {
        let facenum = faceindex((*area).firstface + i).wrapping_abs();
        let face = face_at(facenum);
        //if the face is solid
        if (*face).faceflags & FACE_SOLID != 0 {
            continue;
        }
        //the area at the other side of the face
        let otherareanum = if (*face).frontarea != curareanum { (*face).frontarea } else { (*face).backarea };
        //
        let otherpresencetype = (*settings(otherareanum)).presencetype;
        //if the other area has less presence types
        if (presencetype & !otherpresencetype) != 0 && (otherpresencetype & !presencetype) == 0 {
            //check if the other area isn't already in the list
            let mut j = 0;
            while j < numareas {
                if otherareanum == *areanums.offset(j as isize) {
                    break;
                }
                j += 1;
            }
            //if the other area isn't already in the list
            if j == numareas {
                if numareas >= MAX_PORTALAREAS as c_int {
                    AAS_Error(c"MAX_PORTALAREAS".as_ptr());
                    return numareas;
                }
                numareas = AAS_GetAdjacentAreasWithLessPresenceTypes_r(areanums, numareas, otherareanum);
            }
        }
    }
    numareas
}

#[no_mangle]
pub unsafe extern "C" fn AAS_CheckAreaForPossiblePortals(areanum: c_int) -> c_int {
    let mut areanums = [0 as c_int; MAX_PORTALAREAS];
    let mut numareafrontfaces = [0 as c_int; MAX_PORTALAREAS];
    let mut numareabackfaces = [0 as c_int; MAX_PORTALAREAS];
    let mut frontfacenums = [0 as c_int; MAX_PORTALAREAS];
    let mut backfacenums = [0 as c_int; MAX_PORTALAREAS];
    let mut frontareanums = [0 as c_int; MAX_PORTALAREAS];
    let mut backareanums = [0 as c_int; MAX_PORTALAREAS];
    let mut numfrontfaces: usize = 0;
    let mut numbackfaces: usize = 0;
    let mut numfrontareas: usize = 0;
    let mut numbackareas: usize = 0;

    //if it isn't already a portal
    if (*settings(areanum)).contents & AREACONTENTS_CLUSTERPORTAL != 0 {
        return 0;
    }
    //it must be a grounded area
    if (*settings(areanum)).areaflags & AREA_GROUNDED == 0 {
        return 0;
    }
    //
    let mut frontplanenum: c_int = -1;
    let mut backplanenum: c_int = -1;
    //add any adjacent areas with less presence types
    let numareas = AAS_GetAdjacentAreasWithLessPresenceTypes_r(areanums.as_mut_ptr(), 0, areanum);
    //
    for i in 0..numareas as usize {
        let area = area_at(areanums[i]);
        for j in 0..(*area).numfaces {
            let facenum = faceindex((*area).firstface + j).wrapping_abs();
            let face = face_at(facenum);
            //if the face is solid
            if (*face).faceflags & FACE_SOLID != 0 {
                continue;
            }
            //check if the face is shared with one of the other areas
            let mut k = 0usize;
            while k < numareas as usize {
                if k != i && ((*face).frontarea == areanums[k] || (*face).backarea == areanums[k]) {
                    break;
                }
                k += 1;
            }
            //if the face is shared
            if k != numareas as usize {
                continue;
            }
            //the number of the area at the other side of the face
            let otherareanum = if (*face).frontarea == areanums[i] { (*face).backarea } else { (*face).frontarea };
            //if the other area already is a cluter portal
            if (*settings(otherareanum)).contents & AREACONTENTS_CLUSTERPORTAL != 0 {
                return 0;
            }
            //number of the plane of the area
            let faceplanenum = (*face).planenum & !1;
            //
            if frontplanenum < 0 || faceplanenum == frontplanenum {
                // the C writes past its arrays here
                if numfrontfaces >= MAX_PORTALAREAS {
                    return 0;
                }
                frontplanenum = faceplanenum;
                frontfacenums[numfrontfaces] = facenum;
                numfrontfaces += 1;
                let mut k = 0;
                while k < numfrontareas {
                    if frontareanums[k] == otherareanum {
                        break;
                    }
                    k += 1;
                }
                if k == numfrontareas {
                    frontareanums[numfrontareas] = otherareanum;
                    numfrontareas += 1;
                }
                numareafrontfaces[i] += 1;
            } else if backplanenum < 0 || faceplanenum == backplanenum {
                // the C writes past its arrays here
                if numbackfaces >= MAX_PORTALAREAS {
                    return 0;
                }
                backplanenum = faceplanenum;
                backfacenums[numbackfaces] = facenum;
                numbackfaces += 1;
                let mut k = 0;
                while k < numbackareas {
                    if backareanums[k] == otherareanum {
                        break;
                    }
                    k += 1;
                }
                if k == numbackareas {
                    backareanums[numbackareas] = otherareanum;
                    numbackareas += 1;
                }
                numareabackfaces[i] += 1;
            } else {
                return 0;
            }
        }
    }
    //every area should have at least one front face and one back face
    for i in 0..numareas as usize {
        if numareafrontfaces[i] == 0 || numareabackfaces[i] == 0 {
            return 0;
        }
    }
    //the front areas should all be connected
    if AAS_ConnectedAreas(frontareanums.as_mut_ptr(), numfrontareas as c_int) == 0 {
        return 0;
    }
    //the back areas should all be connected
    if AAS_ConnectedAreas(backareanums.as_mut_ptr(), numbackareas as c_int) == 0 {
        return 0;
    }
    //none of the front faces should have a shared edge with a back face
    let mut i = 0;
    while i < numfrontfaces {
        let frontface = face_at(frontfacenums[i]);
        let mut fen = 0;
        while fen < (*frontface).numedges {
            let frontedgenum = edgeindex((*frontface).firstedge + fen).wrapping_abs();
            let mut j = 0;
            while j < numbackfaces {
                let backface = face_at(backfacenums[j]);
                let mut ben = 0;
                while ben < (*backface).numedges {
                    let backedgenum = edgeindex((*backface).firstedge + ben).wrapping_abs();
                    if frontedgenum == backedgenum {
                        break;
                    }
                    ben += 1;
                }
                if ben != (*backface).numedges {
                    break;
                }
                j += 1;
            }
            if j != numbackfaces {
                break;
            }
            fen += 1;
        }
        if fen != (*frontface).numedges {
            break;
        }
        i += 1;
    }
    if i != numfrontfaces {
        return 0;
    }
    //set the cluster portal contents
    for i in 0..numareas as usize {
        (*settings(areanums[i])).contents |= AREACONTENTS_CLUSTERPORTAL;
        //this area can be used as a route portal
        (*settings(areanums[i])).contents |= AREACONTENTS_ROUTEPORTAL;
        log_write(c"possible portal: %d\r\n".as_ptr(), areanums[i]);
    }
    //
    numareas
}

#[no_mangle]
pub unsafe extern "C" fn AAS_FindPossiblePortals() {
    let mut numpossibleportals: c_int = 0;
    for i in 1..aasworld.numareas {
        numpossibleportals = numpossibleportals.wrapping_add(AAS_CheckAreaForPossiblePortals(i));
    }
    bprint!(PRT_MESSAGE, "\r%6d possible portal areas\n", numpossibleportals);
}

#[no_mangle]
pub unsafe extern "C" fn AAS_RemoveAllPortals() {
    for i in 1..aasworld.numareas {
        (*settings(i)).contents &= !AREACONTENTS_CLUSTERPORTAL;
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_TestPortals() -> c_int {
    for i in 1..aasworld.numportals {
        let portal = portal_at(i);
        if (*portal).frontcluster == 0 {
            (*settings((*portal).areanum)).contents &= !AREACONTENTS_CLUSTERPORTAL;
            log_write(c"portal area %d has no front cluster\r\n".as_ptr(), (*portal).areanum);
            return qfalse;
        }
        if (*portal).backcluster == 0 {
            (*settings((*portal).areanum)).contents &= !AREACONTENTS_CLUSTERPORTAL;
            log_write(c"portal area %d has no back cluster\r\n".as_ptr(), (*portal).areanum);
            return qfalse;
        }
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn AAS_CountForcedClusterPortals() {
    let mut num: c_int = 0;
    for i in 1..aasworld.numareas {
        if (*settings(i)).contents & AREACONTENTS_CLUSTERPORTAL != 0 {
            log_write(c"area %d is a forced portal area\r\n".as_ptr(), i);
            num += 1;
        }
    }
    bprint!(PRT_MESSAGE, "%6d forced portal areas\n", num);
}

#[no_mangle]
pub unsafe extern "C" fn AAS_CreateViewPortals() {
    for i in 1..aasworld.numareas {
        if (*settings(i)).contents & AREACONTENTS_CLUSTERPORTAL != 0 {
            (*settings(i)).contents |= AREACONTENTS_VIEWPORTAL;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_SetViewPortalsAsClusterPortals() {
    for i in 1..aasworld.numareas {
        if (*settings(i)).contents & AREACONTENTS_VIEWPORTAL != 0 {
            (*settings(i)).contents |= AREACONTENTS_CLUSTERPORTAL;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn AAS_InitClustering() {
    if aasworld.loaded == 0 {
        return;
    }
    //if there are clusters
    //if clustering isn't forced
    if aasworld.numclusters >= 1
        && c_ftoi(LibVarGetValue(cs!("forceclustering"))) == 0
        && c_ftoi(LibVarGetValue(cs!("forcereachability"))) == 0
    {
        return;
    }
    //set all view portals as cluster portals in case we re-calculate the reachabilities and clusters (with -reach)
    AAS_SetViewPortalsAsClusterPortals();
    //count the number of forced cluster portals
    AAS_CountForcedClusterPortals();
    //remove all area cluster marks
    AAS_RemoveClusterAreas();
    //find possible cluster portals
    AAS_FindPossiblePortals();
    //craete portals to for the bot view
    AAS_CreateViewPortals();
    //initialize portal memory
    if !aasworld.portals.is_null() {
        FreeMemory(aasworld.portals as _);
    }
    aasworld.portals =
        GetClearedMemory((AAS_MAX_PORTALS as usize * std::mem::size_of::<aas_portal_t>()) as c_ulong) as *mut aas_portal_t;
    //initialize portal index memory
    if !aasworld.portalindex.is_null() {
        FreeMemory(aasworld.portalindex as _);
    }
    aasworld.portalindex = GetClearedMemory(
        (AAS_MAX_PORTALINDEXSIZE as usize * std::mem::size_of::<aas_portalindex_t>()) as c_ulong,
    ) as *mut aas_portalindex_t;
    //initialize cluster memory
    if !aasworld.clusters.is_null() {
        FreeMemory(aasworld.clusters as _);
    }
    aasworld.clusters =
        GetClearedMemory((AAS_MAX_CLUSTERS as usize * std::mem::size_of::<aas_cluster_t>()) as c_ulong) as *mut aas_cluster_t;
    //
    let mut removedPortalAreas: c_int = 0;
    bprint!(PRT_MESSAGE, "\r%6d removed portal areas", removedPortalAreas);
    loop {
        bprint!(PRT_MESSAGE, "\r%6d", removedPortalAreas);
        //initialize the number of portals and clusters
        aasworld.numportals = 1; //portal 0 is a dummy
        aasworld.portalindexsize = 0;
        aasworld.numclusters = 1; //cluster 0 is a dummy
        //create the portals from the portal areas
        AAS_CreatePortals();
        //
        removedPortalAreas = removedPortalAreas.wrapping_add(1);
        //find the clusters
        if AAS_FindClusters() == 0 {
            continue;
        }
        //test the portals
        if AAS_TestPortals() == 0 {
            continue;
        }
        //
        break;
    }
    bprint!(PRT_MESSAGE, "\n");
    //the AAS file should be saved
    aasworld.savefile = qtrue;
    //write the portal areas to the log file
    for i in 1..aasworld.numportals {
        log_write(c"portal %d: area %d\r\n".as_ptr(), i, (*portal_at(i)).areanum);
    }
    // report cluster info
    bprint!(PRT_MESSAGE, "%6d portals created\n", aasworld.numportals);
    bprint!(PRT_MESSAGE, "%6d clusters created\n", aasworld.numclusters);
    for i in 1..aasworld.numclusters {
        bprint!(
            PRT_MESSAGE,
            "cluster %d has %d reachability areas\n",
            i,
            (*cluster_at(i)).numreachabilityareas
        );
    }
    // report AAS file efficiency
    let mut numreachabilityareas: c_int = 0;
    let mut total: c_int = 0;
    for i in 0..aasworld.numclusters {
        let n = (*cluster_at(i)).numreachabilityareas;
        numreachabilityareas = numreachabilityareas.wrapping_add(n);
        total = total.wrapping_add(n.wrapping_mul(n));
    }
    total = total.wrapping_add(numreachabilityareas.wrapping_mul(aasworld.numportals));
    //
    bprint!(PRT_MESSAGE, "%6i total reachability areas\n", numreachabilityareas);
    bprint!(PRT_MESSAGE, "%6i AAS memory/CPU usage (the lower the better)\n", total.wrapping_mul(3));
}
