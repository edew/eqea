//! be_aas_route.c: routing over the AAS areas. Travel times within a
//! cluster are kept in per-area routing caches (cluster area cache), travel
//! times between clusters in per-goal portal caches; both are built on
//! demand by a flood over the reversed reachabilities and kept in a list
//! by last use, the oldest freed when memory runs low. Also writing the
//! route cache file (maps/<map>.rcd) and route prediction. Built with
//! ROUTING_DEBUG on, as the C defines it.
//!
//! Found in the C, and what the port does instead:
//! - `AAS_InitRouting` reads maps/<map>.rcd back (`AAS_ReadRouteCache`),
//!   but `AAS_ReadCache` reads the first int of each cache in the file as
//!   its size while `AAS_WriteRouteCache` writes the caches from their
//!   first field, the `type` byte (and padding): the size read is 0 or 1
//!   and the C then writes and reads past the block it allocates. A route
//!   cache the botlib wrote never loads, so the port does not read the
//!   file.
//! - `AAS_UpdateAreaRoutingCache` keeps the start area's travel times in a
//!   128-entry local array and indexes it by the number of reversed links
//!   into the area, which can be more than 128; the port reads 0 (what the
//!   array holds) for those.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_uchar, c_ulong, c_ushort, c_void};
use std::mem::size_of;

use crate::be_aas_main::{zeroed_vec, AasWorld};
use crate::l_crc::CRC_ProcessString;
use crate::l_libvar::LibVarValue;
use crate::l_memory::{AvailableMemory, FreeMemory, GetClearedMemory};
use crate::shared::*;
use q3shared::c_ftoi;

// defined in other botlib files
use crate::be_aas_main::aas_time;
use crate::be_aas_reach::{aas_area_do_not_enter, AAS_AreaCrouch, AAS_AreaSwim};
use crate::be_aas_sample::aas_trace_areas;
use crate::be_interface::Sys_MilliSeconds;

//travel time in hundreths of a second = distance * 100 / speed
const DISTANCEFACTOR_CROUCH: f32 = 1.3; //crouch speed = 100
const DISTANCEFACTOR_SWIM: c_int = 1; //should be 0.66, swim speed = 150
const DISTANCEFACTOR_WALK: f32 = 0.33; //walk speed = 300

#[inline]
unsafe fn settings(i: c_int, aasworld: &mut AasWorld) -> *mut aas_areasettings_t {
    aasworld.areasettings.as_mut_ptr().offset(i as isize)
}
#[inline]
unsafe fn portal_at(i: c_int, aasworld: &mut AasWorld) -> *mut aas_portal_t {
    aasworld.portals.as_mut_ptr().offset(i as isize)
}
#[inline]
unsafe fn cluster_at(i: c_int, aasworld: &mut AasWorld) -> *mut aas_cluster_t {
    aasworld.clusters.as_mut_ptr().offset(i as isize)
}
#[inline]
unsafe fn area_at(i: c_int, aasworld: &mut AasWorld) -> *mut aas_area_t {
    aasworld.areas.as_mut_ptr().offset(i as isize)
}
#[inline]
unsafe fn reach_at(i: c_int, aasworld: &mut AasWorld) -> *mut aas_reachability_t {
    aasworld.reachability.as_mut_ptr().offset(i as isize)
}
#[inline]
unsafe fn portalindex(i: c_int, aasworld: &mut AasWorld) -> c_int {
    *aasworld.portalindex.as_mut_ptr().offset(i as isize)
}
/// `&cache->traveltimes[i]` (the array runs past the struct)
#[inline]
unsafe fn tt(cache: *mut aas_routingcache_t, i: c_int) -> *mut c_ushort {
    (addr_of_mut!((*cache).traveltimes) as *mut c_ushort).offset(i as isize)
}
/// `&aasworld.clusterareacache[cluster][i]`
#[inline]
unsafe fn clustercache(cluster: c_int, i: c_int, aasworld: &mut AasWorld) -> *mut *mut aas_routingcache_t {
    (*aasworld.clusterareacache.offset(cluster as isize)).offset(i as isize)
}
/// `&aasworld.portalcache.as_mut_ptr()[i]`
#[inline]
unsafe fn portalcache(i: c_int, aasworld: &mut AasWorld) -> *mut *mut aas_routingcache_t {
    aasworld.portalcache.as_mut_ptr().offset(i as isize)
}
/// a float stored into an unsigned short, as gcc converts it (through int)
#[inline]
fn f2us(f: f32) -> c_ushort {
    c_ftoi(f) as c_ushort
}

pub(crate) unsafe fn AAS_RoutingInfo(aasworld: &mut AasWorld) {
    bprint!(PRT_MESSAGE, "%d area cache updates\n", aasworld.numareacacheupdates);
    bprint!(PRT_MESSAGE, "%d portal cache updates\n", aasworld.numportalcacheupdates);
    bprint!(PRT_MESSAGE, "%d bytes routing cache\n", aasworld.routingcachesize);
}

/// returns the number of the area in the cluster
/// assumes the given area is in the given cluster or a portal of the cluster
pub(crate) unsafe fn AAS_ClusterAreaNum(cluster: c_int, areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    let areacluster = (*settings(areanum, aasworld)).cluster;
    if areacluster > 0 {
        (*settings(areanum, aasworld)).clusterareanum
    } else {
        let portal = portal_at(areacluster.wrapping_neg(), aasworld);
        let side = ((*portal).frontcluster != cluster) as usize;
        (*portal).clusterareanum[side]
    }
}

pub(crate) fn AAS_InitTravelFlagFromType(aasworld: &mut AasWorld) {
    for i in 0..MAX_TRAVELTYPES as usize {
        aasworld.travelflagfortype[i] = TFL_INVALID;
    }
    let t = &mut aasworld.travelflagfortype;
    t[TRAVEL_INVALID as usize] = TFL_INVALID;
    t[TRAVEL_WALK as usize] = TFL_WALK;
    t[TRAVEL_CROUCH as usize] = TFL_CROUCH;
    t[TRAVEL_BARRIERJUMP as usize] = TFL_BARRIERJUMP;
    t[TRAVEL_JUMP as usize] = TFL_JUMP;
    t[TRAVEL_LADDER as usize] = TFL_LADDER;
    t[TRAVEL_WALKOFFLEDGE as usize] = TFL_WALKOFFLEDGE;
    t[TRAVEL_SWIM as usize] = TFL_SWIM;
    t[TRAVEL_WATERJUMP as usize] = TFL_WATERJUMP;
    t[TRAVEL_TELEPORT as usize] = TFL_TELEPORT;
    t[TRAVEL_ELEVATOR as usize] = TFL_ELEVATOR;
    t[TRAVEL_ROCKETJUMP as usize] = TFL_ROCKETJUMP;
    t[TRAVEL_BFGJUMP as usize] = TFL_BFGJUMP;
    t[TRAVEL_GRAPPLEHOOK as usize] = TFL_GRAPPLEHOOK;
    t[TRAVEL_DOUBLEJUMP as usize] = TFL_DOUBLEJUMP;
    t[TRAVEL_RAMPJUMP as usize] = TFL_RAMPJUMP;
    t[TRAVEL_STRAFEJUMP as usize] = TFL_STRAFEJUMP;
    t[TRAVEL_JUMPPAD as usize] = TFL_JUMPPAD;
    t[TRAVEL_FUNCBOB as usize] = TFL_FUNCBOB;
}

pub(crate) fn AAS_TravelFlagForType_inline(mut traveltype: c_int, aasworld: &mut AasWorld) -> c_int {
    let mut tfl: c_int = 0;
    if tfl & TRAVELFLAG_NOTTEAM1 != 0 {
        tfl |= TFL_NOTTEAM1;
    }
    if tfl & TRAVELFLAG_NOTTEAM2 != 0 {
        tfl |= TFL_NOTTEAM2;
    }
    traveltype &= TRAVELTYPE_MASK;
    if !(0..MAX_TRAVELTYPES).contains(&traveltype) {
        return TFL_INVALID;
    }
    tfl |= aasworld.travelflagfortype[traveltype as usize];
    tfl
}

pub(crate) fn aas_travel_flag_for_type(traveltype: c_int, aasworld: &mut AasWorld) -> c_int {
    AAS_TravelFlagForType_inline(traveltype, aasworld)
}

/// `aas_travel_flag_for_type` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_TravelFlagForType(traveltype: c_int) -> c_int {
    aas_travel_flag_for_type(traveltype, crate::be_aas_main::AASWORLD.get())
}

pub(crate) unsafe fn AAS_UnlinkCache(cache: *mut aas_routingcache_t, aasworld: &mut AasWorld) {
    if !(*cache).time_next.is_null() {
        (*(*cache).time_next).time_prev = (*cache).time_prev;
    } else {
        aasworld.newestcache = (*cache).time_prev;
    }
    if !(*cache).time_prev.is_null() {
        (*(*cache).time_prev).time_next = (*cache).time_next;
    } else {
        aasworld.oldestcache = (*cache).time_next;
    }
    (*cache).time_next = null_mut();
    (*cache).time_prev = null_mut();
}

pub(crate) unsafe fn AAS_LinkCache(cache: *mut aas_routingcache_t, aasworld: &mut AasWorld) {
    if !aasworld.newestcache.is_null() {
        (*aasworld.newestcache).time_next = cache;
        (*cache).time_prev = aasworld.newestcache;
    } else {
        aasworld.oldestcache = cache;
        (*cache).time_prev = null_mut();
    }
    (*cache).time_next = null_mut();
    aasworld.newestcache = cache;
}

pub(crate) unsafe fn AAS_FreeRoutingCache(cache: *mut aas_routingcache_t, aasworld: &mut AasWorld) {
    AAS_UnlinkCache(cache, aasworld);
    aasworld.routingcachesize = aasworld.routingcachesize.wrapping_sub((*cache).size);
    FreeMemory(cache as *mut c_void);
}

pub(crate) unsafe fn AAS_RemoveRoutingCacheInCluster(clusternum: c_int, aasworld: &mut AasWorld) {
    if aasworld.clusterareacache.is_null() {
        return;
    }
    let cluster = cluster_at(clusternum, aasworld);
    for i in 0..(*cluster).numareas {
        let mut cache = *clustercache(clusternum, i, aasworld);
        while !cache.is_null() {
            let nextcache = (*cache).next;
            AAS_FreeRoutingCache(cache, aasworld);
            cache = nextcache;
        }
        *clustercache(clusternum, i, aasworld) = null_mut();
    }
}

pub(crate) unsafe fn AAS_RemoveRoutingCacheUsingArea(areanum: c_int, aasworld: &mut AasWorld) {
    let clusternum = (*settings(areanum, aasworld)).cluster;
    if clusternum > 0 {
        //remove all the cache in the cluster the area is in
        AAS_RemoveRoutingCacheInCluster(clusternum, aasworld);
    } else {
        // if this is a portal remove all cache in both the front and back cluster
        AAS_RemoveRoutingCacheInCluster((*portal_at(clusternum.wrapping_neg(), aasworld)).frontcluster, aasworld);
        AAS_RemoveRoutingCacheInCluster((*portal_at(clusternum.wrapping_neg(), aasworld)).backcluster, aasworld);
    }
    // remove all portal cache
    for i in 0..aasworld.numareas {
        //refresh portal cache
        let mut cache = *portalcache(i, aasworld);
        while !cache.is_null() {
            let nextcache = (*cache).next;
            AAS_FreeRoutingCache(cache, aasworld);
            cache = nextcache;
        }
        *portalcache(i, aasworld) = null_mut();
    }
}

pub(crate) unsafe fn aas_enable_routing_area(areanum: c_int, enable: c_int, aasworld: &mut AasWorld) -> c_int {
    if areanum <= 0 || areanum >= aasworld.numareas {
        if bot_developer() != 0 {
            bprint!(PRT_ERROR, "AAS_EnableRoutingArea: areanum %d out of range\n", areanum);
        }
        return 0;
    }
    let flags = (*settings(areanum, aasworld)).areaflags & AREA_DISABLED;
    if enable < 0 {
        return (flags == 0) as c_int;
    }

    if enable != 0 {
        (*settings(areanum, aasworld)).areaflags &= !AREA_DISABLED;
    } else {
        (*settings(areanum, aasworld)).areaflags |= AREA_DISABLED;
    }
    // if the status of the area changed
    if (flags & AREA_DISABLED) != ((*settings(areanum, aasworld)).areaflags & AREA_DISABLED) {
        //remove all routing cache involving this area
        AAS_RemoveRoutingCacheUsingArea(areanum, aasworld);
    }
    (flags == 0) as c_int
}

/// `aas_enable_routing_area` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_EnableRoutingArea(areanum: c_int, enable: c_int) -> c_int {
    aas_enable_routing_area(areanum, enable, crate::be_aas_main::AASWORLD.get())
}

pub(crate) fn AAS_RoutingTime(aasworld: &mut AasWorld) -> f32 {
    aas_time(aasworld)
}

pub(crate) unsafe fn AAS_GetAreaContentsTravelFlags(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    let contents = (*settings(areanum, aasworld)).contents;
    let mut tfl: c_int = 0;
    if contents & AREACONTENTS_WATER != 0 {
        tfl |= TFL_WATER;
    } else if contents & AREACONTENTS_SLIME != 0 {
        tfl |= TFL_SLIME;
    } else if contents & AREACONTENTS_LAVA != 0 {
        tfl |= TFL_LAVA;
    } else {
        tfl |= TFL_AIR;
    }
    if contents & AREACONTENTS_DONOTENTER != 0 {
        tfl |= TFL_DONOTENTER;
    }
    if contents & AREACONTENTS_NOTTEAM1 != 0 {
        tfl |= TFL_NOTTEAM1;
    }
    if contents & AREACONTENTS_NOTTEAM2 != 0 {
        tfl |= TFL_NOTTEAM2;
    }
    if (*settings(areanum, aasworld)).areaflags & AREA_BRIDGE != 0 {
        tfl |= TFL_BRIDGE;
    }
    tfl
}

pub(crate) unsafe fn AAS_AreaContentsTravelFlags_inline(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    *aasworld.areacontentstravelflags.as_mut_ptr().offset(areanum as isize)
}

pub(crate) unsafe fn aas_area_contents_travel_flags(areanum: c_int, aasworld: &mut AasWorld) -> c_int {
    *aasworld.areacontentstravelflags.as_mut_ptr().offset(areanum as isize)
}

/// `aas_area_contents_travel_flags` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_AreaContentsTravelFlags(areanum: c_int) -> c_int {
    aas_area_contents_travel_flags(areanum, crate::be_aas_main::AASWORLD.get())
}

pub(crate) unsafe fn AAS_InitAreaContentsTravelFlags(aasworld: &mut AasWorld) {
    aasworld.areacontentstravelflags = zeroed_vec(aasworld.numareas as usize);
    //
    for i in 0..aasworld.numareas {
        *aasworld.areacontentstravelflags.as_mut_ptr().offset(i as isize) = AAS_GetAreaContentsTravelFlags(i, aasworld);
    }
}

pub(crate) unsafe fn AAS_CreateReversedReachability(aasworld: &mut AasWorld) {
    //free reversed links that have already been created
    if !aasworld.reversedreachability.is_null() {
        FreeMemory(aasworld.reversedreachability as *mut c_void);
    }
    //allocate memory for the reversed reachability links
    let mut ptr = GetClearedMemory(
        (aasworld.numareas as usize)
            .wrapping_mul(size_of::<aas_reversedreachability_t>())
            .wrapping_add((aasworld.reachabilitysize as usize).wrapping_mul(size_of::<aas_reversedlink_t>()))
            as c_ulong,
    ) as *mut c_char;
    //
    aasworld.reversedreachability = ptr as *mut aas_reversedreachability_t;
    //pointer to the memory for the reversed links
    ptr = ptr.add(aasworld.numareas as usize * size_of::<aas_reversedreachability_t>());
    //check all reachabilities of all areas
    for i in 1..aasworld.numareas {
        //settings of the area
        let settings = settings(i, aasworld);
        //
        if (*settings).numreachableareas >= 128 {
            bprint!(PRT_WARNING, "area %d has more than 128 reachabilities\n", i);
        }
        //create reversed links for the reachabilities
        let mut n = 0;
        while n < (*settings).numreachableareas && n < 128 {
            //reachability link
            let reach = reach_at((*settings).firstreachablearea + n, aasworld);
            //
            let revlink = ptr as *mut aas_reversedlink_t;
            ptr = ptr.add(size_of::<aas_reversedlink_t>());
            //
            (*revlink).areanum = i;
            (*revlink).linknum = (*settings).firstreachablearea + n;
            let rr = aasworld.reversedreachability.offset((*reach).areanum as isize);
            (*revlink).next = (*rr).first;
            (*rr).first = revlink;
            (*rr).numlinks += 1;
            n += 1;
        }
    }
}

pub(crate) unsafe fn AAS_AreaTravelTime(
    areanum: c_int,
    start: *mut f32,
    end: *mut f32,
    aasworld: &mut AasWorld,
) -> c_ushort {
    let mut dir = [0f32; 3];

    VectorSubtract(start, end, dir.as_mut_ptr());
    let mut dist = VectorLength(dir.as_ptr());
    //if crouch only area
    if AAS_AreaCrouch(areanum, aasworld) != 0 {
        dist *= DISTANCEFACTOR_CROUCH;
    }
    //if swim area
    else if AAS_AreaSwim(areanum, aasworld) != 0 {
        dist *= DISTANCEFACTOR_SWIM as f32;
    }
    //normal walk area
    else {
        dist *= DISTANCEFACTOR_WALK;
    }
    //
    let mut intdist = c_ftoi(dist);
    //make sure the distance isn't zero
    if intdist <= 0 {
        intdist = 1;
    }
    intdist as c_ushort
}

/// PAD( base, alignment )
#[inline]
fn pad(base: usize, alignment: usize) -> usize {
    base.wrapping_add(alignment - 1) & !(alignment - 1)
}

pub(crate) unsafe fn AAS_CalculateAreaTravelTimes(aasworld: &mut AasWorld) {
    let mut end = [0f32; 3];

    let _starttime = Sys_MilliSeconds();
    //if there are still area travel times, free the memory
    if !aasworld.areatraveltimes.is_null() {
        FreeMemory(aasworld.areatraveltimes as *mut c_void);
    }
    //get the total size of all the area travel times
    let mut size: c_int = (aasworld.numareas as usize).wrapping_mul(size_of::<*mut *mut c_ushort>()) as c_int;
    for i in 0..aasworld.numareas {
        let revreach = aasworld.reversedreachability.offset(i as isize);
        //settings of the area
        let settings = settings(i, aasworld);
        //
        size = (size as usize)
            .wrapping_add(((*settings).numreachableareas as usize).wrapping_mul(size_of::<*mut c_ushort>()))
            as c_int;
        //
        // keep the next area's pointer table aligned
        size = (size as usize).wrapping_add(((*settings).numreachableareas as usize).wrapping_mul(pad(
            ((*revreach).numlinks as usize).wrapping_mul(size_of::<c_ushort>()),
            size_of::<*mut c_void>(),
        ))) as c_int;
    }
    //allocate memory for the area travel times
    let mut ptr = GetClearedMemory(size as c_ulong) as *mut c_char;
    aasworld.areatraveltimes = ptr as *mut *mut *mut c_ushort;
    ptr = ptr.add(aasworld.numareas as usize * size_of::<*mut *mut c_ushort>());
    //calcluate the travel times for all the areas
    for i in 0..aasworld.numareas {
        //reversed reachabilities of this area
        let revreach = aasworld.reversedreachability.offset(i as isize);
        //settings of the area
        let settings = settings(i, aasworld);
        //
        let table = ptr as *mut *mut c_ushort;
        *aasworld.areatraveltimes.offset(i as isize) = table;
        ptr = ptr.add((*settings).numreachableareas as usize * size_of::<*mut c_ushort>());
        //
        for l in 0..(*settings).numreachableareas {
            let times = ptr as *mut c_ushort;
            *table.offset(l as isize) = times;
            ptr = ptr.add(pad((*revreach).numlinks as usize * size_of::<c_ushort>(), size_of::<*mut c_void>()));
            //reachability link
            let reach = reach_at((*settings).firstreachablearea + l, aasworld);
            //
            let mut n = 0isize;
            let mut revlink = (*revreach).first;
            while !revlink.is_null() {
                VectorCopy((*reach_at((*revlink).linknum, aasworld)).end.as_ptr(), end.as_mut_ptr());
                //
                *times.offset(n) = AAS_AreaTravelTime(i, end.as_mut_ptr(), (*reach).start.as_mut_ptr(), aasworld);
                revlink = (*revlink).next;
                n += 1;
            }
        }
    }
}

pub(crate) unsafe fn AAS_PortalMaxTravelTime(portalnum: c_int, aasworld: &mut AasWorld) -> c_int {
    let portal = portal_at(portalnum, aasworld);
    //reversed reachabilities of this portal area
    let revreach = aasworld.reversedreachability.offset((*portal).areanum as isize);
    //settings of the portal area
    let settings = settings((*portal).areanum, aasworld);
    //
    let mut maxt: c_int = 0;
    for l in 0..(*settings).numreachableareas {
        let mut n = 0isize;
        let mut revlink = (*revreach).first;
        while !revlink.is_null() {
            let t = *(*(*aasworld.areatraveltimes.offset((*portal).areanum as isize)).offset(l as isize)).offset(n)
                as c_int;
            if t > maxt {
                maxt = t;
            }
            revlink = (*revlink).next;
            n += 1;
        }
    }
    maxt
}

pub(crate) unsafe fn AAS_InitPortalMaxTravelTimes(aasworld: &mut AasWorld) {
    aasworld.portalmaxtraveltimes = zeroed_vec(aasworld.numportals as usize);

    for i in 0..aasworld.numportals {
        *aasworld.portalmaxtraveltimes.as_mut_ptr().offset(i as isize) = AAS_PortalMaxTravelTime(i, aasworld);
    }
}

pub(crate) unsafe fn AAS_FreeOldestCache(aasworld: &mut AasWorld) -> c_int {
    let mut cache = aasworld.oldestcache;
    while !cache.is_null() {
        // never free area cache leading towards a portal
        if (*cache).type_ as c_int == CACHETYPE_AREA && (*settings((*cache).areanum, aasworld)).cluster < 0 {
            cache = (*cache).time_next;
            continue;
        }
        break;
    }
    if !cache.is_null() {
        // unlink the cache
        if (*cache).type_ as c_int == CACHETYPE_AREA {
            //number of the area in the cluster
            let clusterareanum = AAS_ClusterAreaNum((*cache).cluster, (*cache).areanum, aasworld);
            // unlink from cluster area cache
            if !(*cache).prev.is_null() {
                (*(*cache).prev).next = (*cache).next;
            } else {
                *clustercache((*cache).cluster, clusterareanum, aasworld) = (*cache).next;
            }
            if !(*cache).next.is_null() {
                (*(*cache).next).prev = (*cache).prev;
            }
        } else {
            // unlink from portal cache
            if !(*cache).prev.is_null() {
                (*(*cache).prev).next = (*cache).next;
            } else {
                *portalcache((*cache).areanum, aasworld) = (*cache).next;
            }
            if !(*cache).next.is_null() {
                (*(*cache).next).prev = (*cache).prev;
            }
        }
        AAS_FreeRoutingCache(cache, aasworld);
        return qtrue;
    }
    qfalse
}

pub(crate) unsafe fn AAS_AllocRoutingCache(numtraveltimes: c_int, aasworld: &mut AasWorld) -> *mut aas_routingcache_t {
    //
    let size = size_of::<aas_routingcache_t>()
        .wrapping_add((numtraveltimes as usize).wrapping_mul(size_of::<c_ushort>()))
        .wrapping_add((numtraveltimes as usize).wrapping_mul(size_of::<c_uchar>())) as c_int;
    //
    aasworld.routingcachesize = aasworld.routingcachesize.wrapping_add(size);
    //
    let cache = GetClearedMemory(size as c_ulong) as *mut aas_routingcache_t;
    (*cache).reachabilities = (cache as *mut c_uchar)
        .add(size_of::<aas_routingcache_t>())
        .add(numtraveltimes as usize * size_of::<c_ushort>());
    (*cache).size = size;
    cache
}

pub(crate) unsafe fn AAS_FreeAllClusterAreaCache(aasworld: &mut AasWorld) {
    //free all cluster cache if existing
    if aasworld.clusterareacache.is_null() {
        return;
    }
    //free caches
    for i in 0..aasworld.numclusters {
        let cluster = cluster_at(i, aasworld);
        for j in 0..(*cluster).numareas {
            let mut cache = *clustercache(i, j, aasworld);
            while !cache.is_null() {
                let nextcache = (*cache).next;
                AAS_FreeRoutingCache(cache, aasworld);
                cache = nextcache;
            }
            *clustercache(i, j, aasworld) = null_mut();
        }
    }
    //free the cluster cache array
    FreeMemory(aasworld.clusterareacache as *mut c_void);
    aasworld.clusterareacache = null_mut();
}

pub(crate) unsafe fn AAS_InitClusterAreaCache(aasworld: &mut AasWorld) {
    //
    let mut size: c_int = 0;
    for i in 0..aasworld.numclusters {
        size = size.wrapping_add((*cluster_at(i, aasworld)).numareas);
    }
    //two dimensional array with pointers for every cluster to routing cache
    //for every area in that cluster
    let mut ptr = GetClearedMemory(
        (aasworld.numclusters as usize)
            .wrapping_mul(size_of::<*mut *mut aas_routingcache_t>())
            .wrapping_add((size as usize).wrapping_mul(size_of::<*mut aas_routingcache_t>())) as c_ulong,
    ) as *mut c_char;
    aasworld.clusterareacache = ptr as *mut *mut *mut aas_routingcache_t;
    ptr = ptr.add(aasworld.numclusters as usize * size_of::<*mut *mut aas_routingcache_t>());
    for i in 0..aasworld.numclusters {
        *aasworld.clusterareacache.offset(i as isize) = ptr as *mut *mut aas_routingcache_t;
        ptr = ptr.add((*cluster_at(i, aasworld)).numareas as usize * size_of::<*mut aas_routingcache_t>());
    }
}

pub(crate) unsafe fn AAS_FreeAllPortalCache(aasworld: &mut AasWorld) {
    //free all portal cache if existing
    if aasworld.portalcache.is_empty() {
        return;
    }
    //free portal caches
    for i in 0..aasworld.numareas {
        let mut cache = *portalcache(i, aasworld);
        while !cache.is_null() {
            let nextcache = (*cache).next;
            AAS_FreeRoutingCache(cache, aasworld);
            cache = nextcache;
        }
        *portalcache(i, aasworld) = null_mut();
    }
    aasworld.portalcache = Vec::new();
}

pub(crate) fn AAS_InitPortalCache(aasworld: &mut AasWorld) {
    //
    aasworld.portalcache = zeroed_vec(aasworld.numareas as usize);
}

pub(crate) unsafe fn AAS_InitRoutingUpdate(aasworld: &mut AasWorld) {
    //free routing update fields if already existing
    //
    let mut maxreachabilityareas: c_int = 0;
    for i in 0..aasworld.numclusters {
        if (*cluster_at(i, aasworld)).numreachabilityareas > maxreachabilityareas {
            maxreachabilityareas = (*cluster_at(i, aasworld)).numreachabilityareas;
        }
    }
    //allocate memory for the routing update fields
    aasworld.areaupdate = zeroed_vec(maxreachabilityareas as usize);
    //
    //allocate memory for the portal update fields
    aasworld.portalupdate = zeroed_vec(aasworld.numportals.wrapping_add(1) as usize);
}

const RCID: c_int = ((b'C' as c_int) << 24) + ((b'R' as c_int) << 16) + ((b'E' as c_int) << 8) + b'M' as c_int;
const RCVERSION: c_int = 2;

pub(crate) unsafe fn AAS_WriteRouteCache(aasworld: &mut AasWorld) {
    let mut fp: fileHandle_t = 0;
    let mut filename = [0 as c_char; MAX_QPATH];
    let mut routecacheheader: routecacheheader_t = std::mem::zeroed();

    let mut numportalcache: c_int = 0;
    for i in 0..aasworld.numareas {
        let mut cache = *portalcache(i, aasworld);
        while !cache.is_null() {
            numportalcache += 1;
            cache = (*cache).next;
        }
    }
    let mut numareacache: c_int = 0;
    for i in 0..aasworld.numclusters {
        let cluster = cluster_at(i, aasworld);
        for j in 0..(*cluster).numareas {
            let mut cache = *clustercache(i, j, aasworld);
            while !cache.is_null() {
                numareacache += 1;
                cache = (*cache).next;
            }
        }
    }
    // open the file for writing
    com_sprintf!(filename.as_mut_ptr(), MAX_QPATH as c_int, c"maps/%s.rcd".as_ptr(), aasworld.mapname.as_ptr());
    botimport().FS_FOpenFile(filename.as_ptr(), &mut fp, FS_WRITE);
    if fp == 0 {
        AAS_Error!(c"Unable to open file: %s\n".as_ptr(), filename.as_ptr());
        return;
    }
    //create the header
    routecacheheader.ident = RCID;
    routecacheheader.version = RCVERSION;
    routecacheheader.numareas = aasworld.numareas;
    routecacheheader.numclusters = aasworld.numclusters;
    routecacheheader.areacrc = CRC_ProcessString(
        aasworld.areas.as_mut_ptr() as *mut u8,
        size_of::<aas_area_t>().wrapping_mul(aasworld.numareas as usize) as c_int,
    ) as c_int;
    routecacheheader.clustercrc = CRC_ProcessString(
        aasworld.clusters.as_mut_ptr() as *mut u8,
        size_of::<aas_cluster_t>().wrapping_mul(aasworld.numclusters as usize) as c_int,
    ) as c_int;
    routecacheheader.numportalcache = numportalcache;
    routecacheheader.numareacache = numareacache;
    //write the header
    botimport().FS_Write(
        &routecacheheader as *const routecacheheader_t as *const c_void,
        size_of::<routecacheheader_t>() as c_int,
        fp,
    );
    //
    let mut totalsize: c_int = 0;
    //write all the cache
    for i in 0..aasworld.numareas {
        let mut cache = *portalcache(i, aasworld);
        while !cache.is_null() {
            botimport().FS_Write(cache as *const c_void, (*cache).size, fp);
            totalsize = totalsize.wrapping_add((*cache).size);
            cache = (*cache).next;
        }
    }
    for i in 0..aasworld.numclusters {
        let cluster = cluster_at(i, aasworld);
        for j in 0..(*cluster).numareas {
            let mut cache = *clustercache(i, j, aasworld);
            while !cache.is_null() {
                botimport().FS_Write(cache as *const c_void, (*cache).size, fp);
                totalsize = totalsize.wrapping_add((*cache).size);
                cache = (*cache).next;
            }
        }
    }
    //
    botimport().FS_FCloseFile(fp);
    bprint!(PRT_MESSAGE, "\nroute cache written to %s\n", filename.as_ptr());
    bprint!(PRT_MESSAGE, "written %d bytes of routing cache\n", totalsize);
}

const MAX_REACHABILITYPASSAREAS: c_int = 32;

pub(crate) unsafe fn AAS_InitReachabilityAreas(aasworld: &mut AasWorld) {
    let mut areas = [0 as c_int; MAX_REACHABILITYPASSAREAS as usize];
    let mut start = [0f32; 3];
    let mut end = [0f32; 3];

    aasworld.reachabilityareas = zeroed_vec(aasworld.reachabilitysize as usize);
    aasworld.reachabilityareaindex =
        zeroed_vec(aasworld.reachabilitysize.wrapping_mul(MAX_REACHABILITYPASSAREAS) as usize);
    let mut numreachareas: c_int = 0;
    for i in 0..aasworld.reachabilitysize {
        let reach = reach_at(i, aasworld);
        let mut numareas: c_int = 0;
        match (*reach).traveltype & TRAVELTYPE_MASK {
            //trace areas from start to end
            TRAVEL_BARRIERJUMP | TRAVEL_WATERJUMP => {
                VectorCopy((*reach).start.as_ptr(), end.as_mut_ptr());
                end[2] = (*reach).end[2];
                numareas = aas_trace_areas(
                    (*reach).start.as_mut_ptr(),
                    end.as_mut_ptr(),
                    areas.as_mut_ptr(),
                    null_mut(),
                    MAX_REACHABILITYPASSAREAS,
                    aasworld,
                );
            }
            TRAVEL_WALKOFFLEDGE => {
                VectorCopy((*reach).end.as_ptr(), start.as_mut_ptr());
                start[2] = (*reach).start[2];
                numareas = aas_trace_areas(
                    start.as_mut_ptr(),
                    (*reach).end.as_mut_ptr(),
                    areas.as_mut_ptr(),
                    null_mut(),
                    MAX_REACHABILITYPASSAREAS,
                    aasworld,
                );
            }
            TRAVEL_GRAPPLEHOOK => {
                numareas = aas_trace_areas(
                    (*reach).start.as_mut_ptr(),
                    (*reach).end.as_mut_ptr(),
                    areas.as_mut_ptr(),
                    null_mut(),
                    MAX_REACHABILITYPASSAREAS,
                    aasworld,
                );
            }
            //trace arch, along entity movement, no areas in between
            _ => {}
        }
        (*aasworld.reachabilityareas.as_mut_ptr().offset(i as isize)).firstarea = numreachareas;
        (*aasworld.reachabilityareas.as_mut_ptr().offset(i as isize)).numareas = numareas;
        for j in 0..numareas {
            *aasworld.reachabilityareaindex.as_mut_ptr().offset(numreachareas as isize) = areas[j as usize];
            numreachareas += 1;
        }
    }
}

pub(crate) unsafe fn AAS_InitRouting(aasworld: &mut AasWorld) {
    AAS_InitTravelFlagFromType(aasworld);
    //
    AAS_InitAreaContentsTravelFlags(aasworld);
    //initialize the routing update fields
    AAS_InitRoutingUpdate(aasworld);
    //create reversed reachability links used by the routing update algorithm
    AAS_CreateReversedReachability(aasworld);
    //initialize the cluster cache
    AAS_InitClusterAreaCache(aasworld);
    //initialize portal cache
    AAS_InitPortalCache(aasworld);
    //initialize the area travel times
    AAS_CalculateAreaTravelTimes(aasworld);
    //calculate the maximum travel times through portals
    AAS_InitPortalMaxTravelTimes(aasworld);
    //get the areas reachabilities go through
    AAS_InitReachabilityAreas(aasworld);
    //
    aasworld.numareacacheupdates = 0;
    aasworld.numportalcacheupdates = 0;
    //
    aasworld.routingcachesize = 0;
    aasworld.max_routingcachesize = 1024i32.wrapping_mul(c_ftoi(LibVarValue(cs!("max_routingcache"), cs!("4096"))));
}

pub(crate) unsafe fn AAS_FreeRoutingCaches(aasworld: &mut AasWorld) {
    // free all the existing cluster area cache
    AAS_FreeAllClusterAreaCache(aasworld);
    // free all the existing portal cache
    AAS_FreeAllPortalCache(aasworld);
    // free cached travel times within areas
    if !aasworld.areatraveltimes.is_null() {
        FreeMemory(aasworld.areatraveltimes as *mut c_void);
    }
    aasworld.areatraveltimes = null_mut();
    // free cached maximum travel time through cluster portals
    aasworld.portalmaxtraveltimes = Vec::new();
    // free reversed reachability links
    if !aasworld.reversedreachability.is_null() {
        FreeMemory(aasworld.reversedreachability as *mut c_void);
    }
    aasworld.reversedreachability = null_mut();
    // free routing algorithm memory
    aasworld.areaupdate = Vec::new();
    aasworld.portalupdate = Vec::new();
    // free lists with areas the reachabilities go through
    aasworld.reachabilityareas = Vec::new();
    // free the reachability area index
    aasworld.reachabilityareaindex = Vec::new();
    // free area contents travel flags look up table
    aasworld.areacontentstravelflags = Vec::new();
}

/// update the given routing cache
pub(crate) unsafe fn AAS_UpdateAreaRoutingCache(areacache: *mut aas_routingcache_t, aasworld: &mut AasWorld) {
    //NOTE: not more than 128 reachabilities per area allowed
    let mut startareatraveltimes = [0 as c_ushort; 128];

    aasworld.numareacacheupdates = aasworld.numareacacheupdates.wrapping_add(1);
    //number of reachability areas within this cluster
    let numreachabilityareas = (*cluster_at((*areacache).cluster, aasworld)).numreachabilityareas;
    //
    aasworld.frameroutingupdates = aasworld.frameroutingupdates.wrapping_add(1);
    //
    let badtravelflags = !(*areacache).travelflags;
    //
    let mut clusterareanum = AAS_ClusterAreaNum((*areacache).cluster, (*areacache).areanum, aasworld);
    if clusterareanum >= numreachabilityareas {
        return;
    }
    //
    let start_tt = startareatraveltimes.as_mut_ptr();
    let mut curupdate = aasworld.areaupdate.as_mut_ptr().offset(clusterareanum as isize);
    (*curupdate).areanum = (*areacache).areanum;
    (*curupdate).areatraveltimes = start_tt;
    (*curupdate).tmptraveltime = f2us((*areacache).starttraveltime);
    //
    *tt(areacache, clusterareanum) = f2us((*areacache).starttraveltime);
    //put the area to start with in the current read list
    (*curupdate).next = null_mut();
    (*curupdate).prev = null_mut();
    let mut updateliststart = curupdate;
    let mut updatelistend = curupdate;
    //while there are updates in the current list
    while !updateliststart.is_null() {
        curupdate = updateliststart;
        //
        if !(*curupdate).next.is_null() {
            (*(*curupdate).next).prev = null_mut();
        } else {
            updatelistend = null_mut();
        }
        updateliststart = (*curupdate).next;
        //
        (*curupdate).inlist = qfalse as qboolean;
        //check all reversed reachability links
        let revreach = aasworld.reversedreachability.offset((*curupdate).areanum as isize);
        //
        let mut i = 0isize;
        let mut revlink = (*revreach).first;
        while !revlink.is_null() {
            let linknum = (*revlink).linknum;
            let reach = reach_at(linknum, aasworld);
            'link: {
                //if there is used an undesired travel type
                if AAS_TravelFlagForType_inline((*reach).traveltype, aasworld) & badtravelflags != 0 {
                    break 'link;
                }
                //if not allowed to enter the next area
                if (*settings((*reach).areanum, aasworld)).areaflags & AREA_DISABLED != 0 {
                    break 'link;
                }
                //if the next area has a not allowed travel flag
                if AAS_AreaContentsTravelFlags_inline((*reach).areanum, aasworld) & badtravelflags != 0 {
                    break 'link;
                }
                //number of the area the reversed reachability leads to
                let nextareanum = (*revlink).areanum;
                //get the cluster number of the area
                let cluster = (*settings(nextareanum, aasworld)).cluster;
                //don't leave the cluster
                if cluster > 0 && cluster != (*areacache).cluster {
                    break 'link;
                }
                //get the number of the area in the cluster
                clusterareanum = AAS_ClusterAreaNum((*areacache).cluster, nextareanum, aasworld);
                if clusterareanum >= numreachabilityareas {
                    break 'link;
                }
                //time already travelled plus the traveltime through
                //the current area plus the travel time from the reachability
                // (the start area's table has 128 entries, zero: see the module doc)
                let through = if (*curupdate).areatraveltimes == start_tt && i >= 128 {
                    0
                } else {
                    *(*curupdate).areatraveltimes.offset(i)
                };
                let t =
                    ((*curupdate).tmptraveltime as c_int + through as c_int + (*reach).traveltime as c_int) as c_ushort;
                //
                if *tt(areacache, clusterareanum) == 0 || *tt(areacache, clusterareanum) > t {
                    *tt(areacache, clusterareanum) = t;
                    *(*areacache).reachabilities.offset(clusterareanum as isize) =
                        linknum.wrapping_sub((*settings(nextareanum, aasworld)).firstreachablearea) as c_uchar;
                    let nextupdate = aasworld.areaupdate.as_mut_ptr().offset(clusterareanum as isize);
                    (*nextupdate).areanum = nextareanum;
                    (*nextupdate).tmptraveltime = t;
                    (*nextupdate).areatraveltimes = *(*aasworld.areatraveltimes.offset(nextareanum as isize))
                        .offset(linknum.wrapping_sub((*settings(nextareanum, aasworld)).firstreachablearea) as isize);
                    if (*nextupdate).inlist == 0 {
                        // we add the update to the end of the list
                        // we could also use a B+ tree to have a real sorted list
                        // on travel time which makes for faster routing updates
                        (*nextupdate).next = null_mut();
                        (*nextupdate).prev = updatelistend;
                        if !updatelistend.is_null() {
                            (*updatelistend).next = nextupdate;
                        } else {
                            updateliststart = nextupdate;
                        }
                        updatelistend = nextupdate;
                        (*nextupdate).inlist = qtrue as qboolean;
                    }
                }
            }
            revlink = (*revlink).next;
            i += 1;
        }
    }
}

pub(crate) unsafe fn AAS_GetAreaRoutingCache(
    clusternum: c_int,
    areanum: c_int,
    travelflags: c_int,
    aasworld: &mut AasWorld,
) -> *mut aas_routingcache_t {
    //number of the area in the cluster
    let clusterareanum = AAS_ClusterAreaNum(clusternum, areanum, aasworld);
    //pointer to the cache for the area in the cluster
    let clustercache_ = *clustercache(clusternum, clusterareanum, aasworld);
    //find the cache without undesired travel flags
    let mut cache = clustercache_;
    while !cache.is_null() {
        //if there aren't used any undesired travel types for the cache
        if (*cache).travelflags == travelflags {
            break;
        }
        cache = (*cache).next;
    }
    //if there was no cache
    if cache.is_null() {
        cache = AAS_AllocRoutingCache((*cluster_at(clusternum, aasworld)).numreachabilityareas, aasworld);
        (*cache).cluster = clusternum;
        (*cache).areanum = areanum;
        VectorCopy((*area_at(areanum, aasworld)).center.as_ptr(), (*cache).origin.as_mut_ptr());
        (*cache).starttraveltime = 1.0;
        (*cache).travelflags = travelflags;
        (*cache).prev = null_mut();
        (*cache).next = clustercache_;
        if !clustercache_.is_null() {
            (*clustercache_).prev = cache;
        }
        *clustercache(clusternum, clusterareanum, aasworld) = cache;
        AAS_UpdateAreaRoutingCache(cache, aasworld);
    } else {
        AAS_UnlinkCache(cache, aasworld);
    }
    //the cache has been accessed
    (*cache).time = AAS_RoutingTime(aasworld);
    (*cache).type_ = CACHETYPE_AREA as byte;
    AAS_LinkCache(cache, aasworld);
    cache
}

pub(crate) unsafe fn AAS_UpdatePortalRoutingCache(portalcache_: *mut aas_routingcache_t, aasworld: &mut AasWorld) {
    aasworld.numportalcacheupdates = aasworld.numportalcacheupdates.wrapping_add(1);
    //
    let mut curupdate = aasworld.portalupdate.as_mut_ptr().offset(aasworld.numportals as isize);
    (*curupdate).cluster = (*portalcache_).cluster;
    (*curupdate).areanum = (*portalcache_).areanum;
    (*curupdate).tmptraveltime = f2us((*portalcache_).starttraveltime);
    //if the start area is a cluster portal, store the travel time for that portal
    let clusternum = (*settings((*portalcache_).areanum, aasworld)).cluster;
    if clusternum < 0 {
        *tt(portalcache_, clusternum.wrapping_neg()) = f2us((*portalcache_).starttraveltime);
    }
    //put the area to start with in the current read list
    (*curupdate).next = null_mut();
    (*curupdate).prev = null_mut();
    let mut updateliststart = curupdate;
    let mut updatelistend = curupdate;
    //while there are updates in the current list
    while !updateliststart.is_null() {
        curupdate = updateliststart;
        //remove the current update from the list
        if !(*curupdate).next.is_null() {
            (*(*curupdate).next).prev = null_mut();
        } else {
            updatelistend = null_mut();
        }
        updateliststart = (*curupdate).next;
        //current update is removed from the list
        (*curupdate).inlist = qfalse as qboolean;
        //
        let cluster = cluster_at((*curupdate).cluster, aasworld);
        //
        let cache =
            AAS_GetAreaRoutingCache((*curupdate).cluster, (*curupdate).areanum, (*portalcache_).travelflags, aasworld);
        //take all portals of the cluster
        for i in 0..(*cluster).numportals {
            let portalnum = portalindex((*cluster).firstportal + i, aasworld);
            let portal = portal_at(portalnum, aasworld);
            //if this is the portal of the current update continue
            if (*portal).areanum == (*curupdate).areanum {
                continue;
            }
            //
            let clusterareanum = AAS_ClusterAreaNum((*curupdate).cluster, (*portal).areanum, aasworld);
            if clusterareanum >= (*cluster).numreachabilityareas {
                continue;
            }
            //
            let mut t = *tt(cache, clusterareanum);
            if t == 0 {
                continue;
            }
            t = t.wrapping_add((*curupdate).tmptraveltime);
            //
            if *tt(portalcache_, portalnum) == 0 || *tt(portalcache_, portalnum) > t {
                *tt(portalcache_, portalnum) = t;
                let nextupdate = aasworld.portalupdate.as_mut_ptr().offset(portalnum as isize);
                if (*portal).frontcluster == (*curupdate).cluster {
                    (*nextupdate).cluster = (*portal).backcluster;
                } else {
                    (*nextupdate).cluster = (*portal).frontcluster;
                }
                (*nextupdate).areanum = (*portal).areanum;
                //add travel time through the actual portal area for the next update
                (*nextupdate).tmptraveltime = (t as c_int)
                    .wrapping_add(*aasworld.portalmaxtraveltimes.as_mut_ptr().offset(portalnum as isize))
                    as c_ushort;
                if (*nextupdate).inlist == 0 {
                    // we add the update to the end of the list
                    // we could also use a B+ tree to have a real sorted list
                    // on travel time which makes for faster routing updates
                    (*nextupdate).next = null_mut();
                    (*nextupdate).prev = updatelistend;
                    if !updatelistend.is_null() {
                        (*updatelistend).next = nextupdate;
                    } else {
                        updateliststart = nextupdate;
                    }
                    updatelistend = nextupdate;
                    (*nextupdate).inlist = qtrue as qboolean;
                }
            }
        }
    }
}

pub(crate) unsafe fn AAS_GetPortalRoutingCache(
    clusternum: c_int,
    areanum: c_int,
    travelflags: c_int,
    aasworld: &mut AasWorld,
) -> *mut aas_routingcache_t {
    //find the cached portal routing if existing
    let mut cache = *portalcache(areanum, aasworld);
    while !cache.is_null() {
        if (*cache).travelflags == travelflags {
            break;
        }
        cache = (*cache).next;
    }
    //if the portal routing isn't cached
    if cache.is_null() {
        cache = AAS_AllocRoutingCache(aasworld.numportals, aasworld);
        (*cache).cluster = clusternum;
        (*cache).areanum = areanum;
        VectorCopy((*area_at(areanum, aasworld)).center.as_ptr(), (*cache).origin.as_mut_ptr());
        (*cache).starttraveltime = 1.0;
        (*cache).travelflags = travelflags;
        //add the cache to the cache list
        (*cache).prev = null_mut();
        (*cache).next = *portalcache(areanum, aasworld);
        if !(*portalcache(areanum, aasworld)).is_null() {
            (**portalcache(areanum, aasworld)).prev = cache;
        }
        *portalcache(areanum, aasworld) = cache;
        //update the cache
        AAS_UpdatePortalRoutingCache(cache, aasworld);
    } else {
        AAS_UnlinkCache(cache, aasworld);
    }
    //the cache has been accessed
    (*cache).time = AAS_RoutingTime(aasworld);
    (*cache).type_ = CACHETYPE_PORTAL as byte;
    AAS_LinkCache(cache, aasworld);
    cache
}

pub(crate) unsafe fn AAS_AreaRouteToGoalArea(
    areanum: c_int,
    origin: *mut f32,
    goalareanum: c_int,
    mut travelflags: c_int,
    traveltime: *mut c_int,
    reachnum: *mut c_int,
    aasworld: &mut AasWorld,
) -> c_int {
    if aasworld.initialized == 0 {
        return qfalse;
    }

    if areanum == goalareanum {
        *traveltime = 1;
        *reachnum = 0;
        return qtrue;
    }
    //
    if areanum <= 0 || areanum >= aasworld.numareas {
        if bot_developer() != 0 {
            bprint!(PRT_ERROR, "AAS_AreaTravelTimeToGoalArea: areanum %d out of range\n", areanum);
        }
        return qfalse;
    }
    if goalareanum <= 0 || goalareanum >= aasworld.numareas {
        if bot_developer() != 0 {
            bprint!(PRT_ERROR, "AAS_AreaTravelTimeToGoalArea: goalareanum %d out of range\n", goalareanum);
        }
        return qfalse;
    }
    // make sure the routing cache doesn't grow to large
    while AvailableMemory() < 1024 * 1024 {
        if AAS_FreeOldestCache(aasworld) == 0 {
            break;
        }
    }
    //
    if aas_area_do_not_enter(areanum, aasworld) != 0 || aas_area_do_not_enter(goalareanum, aasworld) != 0 {
        travelflags |= TFL_DONOTENTER;
    }
    //
    let mut clusternum = (*settings(areanum, aasworld)).cluster;
    let mut goalclusternum = (*settings(goalareanum, aasworld)).cluster;
    //check if the area is a portal of the goal area cluster
    if clusternum < 0 && goalclusternum > 0 {
        let portal = portal_at(clusternum.wrapping_neg(), aasworld);
        if (*portal).frontcluster == goalclusternum || (*portal).backcluster == goalclusternum {
            clusternum = goalclusternum;
        }
    }
    //check if the goalarea is a portal of the area cluster
    else if clusternum > 0 && goalclusternum < 0 {
        let portal = portal_at(goalclusternum.wrapping_neg(), aasworld);
        if (*portal).frontcluster == clusternum || (*portal).backcluster == clusternum {
            goalclusternum = clusternum;
        }
    }
    //if both areas are in the same cluster
    //NOTE: there might be a shorter route via another cluster!!! but we don't care
    if clusternum > 0 && goalclusternum > 0 && clusternum == goalclusternum {
        //
        let areacache = AAS_GetAreaRoutingCache(clusternum, goalareanum, travelflags, aasworld);
        //the number of the area in the cluster
        let clusterareanum = AAS_ClusterAreaNum(clusternum, areanum, aasworld);
        //the cluster the area is in
        let cluster = cluster_at(clusternum, aasworld);
        //if the area is NOT a reachability area
        if clusterareanum >= (*cluster).numreachabilityareas {
            return 0;
        }
        //if it is possible to travel to the goal area through this cluster
        if *tt(areacache, clusterareanum) != 0 {
            *reachnum = (*settings(areanum, aasworld))
                .firstreachablearea
                .wrapping_add(*(*areacache).reachabilities.offset(clusterareanum as isize) as c_int);
            if origin.is_null() {
                *traveltime = *tt(areacache, clusterareanum) as c_int;
                return qtrue;
            }
            let reach = reach_at(*reachnum, aasworld);
            *traveltime = *tt(areacache, clusterareanum) as c_int
                + AAS_AreaTravelTime(areanum, origin, (*reach).start.as_mut_ptr(), aasworld) as c_int;
            //
            return qtrue;
        }
    }
    //
    let clusternum = (*settings(areanum, aasworld)).cluster;
    let mut goalclusternum = (*settings(goalareanum, aasworld)).cluster;
    //if the goal area is a portal
    if goalclusternum < 0 {
        //just assume the goal area is part of the front cluster
        let portal = portal_at(goalclusternum.wrapping_neg(), aasworld);
        goalclusternum = (*portal).frontcluster;
    }
    // A goal area in no cluster (cluster 0: no reachabilities, which
    // recomputed clustering leaves) has no route. The C went on to build a
    // routing cache for cluster 0, filed under cluster 0's first area: with
    // no areas in cluster 0 that slot is cluster 1's first, so cluster 1's
    // routes then read travel times past the end of that one-entry cache.
    if goalclusternum == 0 {
        return qfalse;
    }
    //get the portal routing cache
    let portalcache_ = AAS_GetPortalRoutingCache(goalclusternum, goalareanum, travelflags, aasworld);
    //if the area is a cluster portal, read directly from the portal cache
    if clusternum < 0 {
        *traveltime = *tt(portalcache_, clusternum.wrapping_neg()) as c_int;
        *reachnum = (*settings(areanum, aasworld))
            .firstreachablearea
            .wrapping_add(*(*portalcache_).reachabilities.offset(clusternum.wrapping_neg() as isize) as c_int);
        return qtrue;
    }
    //
    let mut besttime: c_ushort = 0;
    let mut bestreachnum: c_int = -1;
    //the cluster the area is in
    let cluster = cluster_at(clusternum, aasworld);
    //find the portal of the area cluster leading towards the goal area
    for i in 0..(*cluster).numportals {
        let portalnum = portalindex((*cluster).firstportal + i, aasworld);
        //if the goal area isn't reachable from the portal
        if *tt(portalcache_, portalnum) == 0 {
            continue;
        }
        //
        let portal = portal_at(portalnum, aasworld);
        //get the cache of the portal area
        let areacache = AAS_GetAreaRoutingCache(clusternum, (*portal).areanum, travelflags, aasworld);
        //current area inside the current cluster
        let clusterareanum = AAS_ClusterAreaNum(clusternum, areanum, aasworld);
        //if the area is NOT a reachability area
        if clusterareanum >= (*cluster).numreachabilityareas {
            continue;
        }
        //if the portal is NOT reachable from this area
        if *tt(areacache, clusterareanum) == 0 {
            continue;
        }
        //total travel time is the travel time the portal area is from
        //the goal area plus the travel time towards the portal area
        let mut t = (*tt(portalcache_, portalnum) as c_int + *tt(areacache, clusterareanum) as c_int) as c_ushort;
        //FIXME: add the exact travel time through the actual portal area
        //NOTE: for now we just add the largest travel time through the portal area
        //		because we can't directly calculate the exact travel time
        //		to be more specific we don't know which reachability was used to travel
        //		into the portal area
        t = (t as c_int).wrapping_add(*aasworld.portalmaxtraveltimes.as_mut_ptr().offset(portalnum as isize))
            as c_ushort;
        //
        if !origin.is_null() {
            *reachnum = (*settings(areanum, aasworld))
                .firstreachablearea
                .wrapping_add(*(*areacache).reachabilities.offset(clusterareanum as isize) as c_int);
            let reach = aasworld.reachability.as_mut_ptr().offset(*reachnum as isize);
            t = (t as c_int + AAS_AreaTravelTime(areanum, origin, (*reach).start.as_mut_ptr(), aasworld) as c_int)
                as c_ushort;
        }
        //if the time is better than the one already found
        if besttime == 0 || t < besttime {
            bestreachnum = *reachnum;
            besttime = t;
        }
    }
    if bestreachnum < 0 {
        return qfalse;
    }
    *reachnum = bestreachnum;
    *traveltime = besttime as c_int;
    qtrue
}

pub(crate) unsafe fn aas_area_travel_time_to_goal_area(
    areanum: c_int,
    origin: *mut f32,
    goalareanum: c_int,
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

/// `aas_area_travel_time_to_goal_area` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_AreaTravelTimeToGoalArea(
    areanum: c_int,
    origin: *mut f32,
    goalareanum: c_int,
    travelflags: c_int,
) -> c_int {
    aas_area_travel_time_to_goal_area(areanum, origin, goalareanum, travelflags, crate::be_aas_main::AASWORLD.get())
}

pub(crate) unsafe fn AAS_AreaReachabilityToGoalArea(
    areanum: c_int,
    origin: *mut f32,
    goalareanum: c_int,
    travelflags: c_int,
    aasworld: &mut AasWorld,
) -> c_int {
    let mut traveltime: c_int = 0;
    let mut reachnum: c_int = 0;

    if AAS_AreaRouteToGoalArea(areanum, origin, goalareanum, travelflags, &mut traveltime, &mut reachnum, aasworld) != 0
    {
        return reachnum;
    }
    0
}

/// predict the route and stop on one of the stop events
pub(crate) unsafe fn aas_predict_route(
    route: *mut aas_predictroute_s,
    areanum: c_int,
    origin: *mut f32,
    goalareanum: c_int,
    travelflags: c_int,
    maxareas: c_int,
    maxtime: c_int,
    stopevent: c_int,
    stopcontents: c_int,
    stoptfl: c_int,
    stopareanum: c_int,
    aasworld: &mut AasWorld,
) -> c_int {
    let mut curorigin = [0f32; 3];

    //init output
    (*route).stopevent = RSE_NONE;
    (*route).endarea = goalareanum;
    (*route).endcontents = 0;
    (*route).endtravelflags = 0;
    VectorCopy(origin, (*route).endpos.as_mut_ptr());
    (*route).time = 0;

    let mut curareanum = areanum;
    VectorCopy(origin, curorigin.as_mut_ptr());

    let mut i: c_int = 0;
    while curareanum != goalareanum && (maxareas == 0 || i < maxareas) && i < aasworld.numareas {
        let reachnum =
            AAS_AreaReachabilityToGoalArea(curareanum, curorigin.as_mut_ptr(), goalareanum, travelflags, aasworld);
        if reachnum == 0 {
            (*route).stopevent = RSE_NOROUTE;
            return qfalse;
        }
        let reach = reach_at(reachnum, aasworld);
        //
        if stopevent & RSE_USETRAVELTYPE != 0 {
            if AAS_TravelFlagForType_inline((*reach).traveltype, aasworld) & stoptfl != 0 {
                (*route).stopevent = RSE_USETRAVELTYPE;
                (*route).endarea = curareanum;
                (*route).endcontents = (*settings(curareanum, aasworld)).contents;
                (*route).endtravelflags = AAS_TravelFlagForType_inline((*reach).traveltype, aasworld);
                VectorCopy((*reach).start.as_ptr(), (*route).endpos.as_mut_ptr());
                return qtrue;
            }
            if AAS_AreaContentsTravelFlags_inline((*reach).areanum, aasworld) & stoptfl != 0 {
                (*route).stopevent = RSE_USETRAVELTYPE;
                (*route).endarea = (*reach).areanum;
                (*route).endcontents = (*settings((*reach).areanum, aasworld)).contents;
                (*route).endtravelflags = AAS_AreaContentsTravelFlags_inline((*reach).areanum, aasworld);
                VectorCopy((*reach).end.as_ptr(), (*route).endpos.as_mut_ptr());
                (*route).time = (*route).time.wrapping_add(AAS_AreaTravelTime(
                    areanum,
                    origin,
                    (*reach).start.as_mut_ptr(),
                    aasworld,
                ) as c_int);
                (*route).time = (*route).time.wrapping_add((*reach).traveltime as c_int);
                return qtrue;
            }
        }
        let reachareas = aasworld.reachabilityareas.as_mut_ptr().offset(reachnum as isize);
        for j in 0..(*reachareas).numareas + 1 {
            let testareanum = if j >= (*reachareas).numareas {
                (*reach).areanum
            } else {
                *aasworld.reachabilityareaindex.as_mut_ptr().offset(((*reachareas).firstarea + j) as isize)
            };
            if stopevent & RSE_ENTERCONTENTS != 0 && (*settings(testareanum, aasworld)).contents & stopcontents != 0 {
                (*route).stopevent = RSE_ENTERCONTENTS;
                (*route).endarea = testareanum;
                (*route).endcontents = (*settings(testareanum, aasworld)).contents;
                VectorCopy((*reach).end.as_ptr(), (*route).endpos.as_mut_ptr());
                (*route).time = (*route).time.wrapping_add(AAS_AreaTravelTime(
                    areanum,
                    origin,
                    (*reach).start.as_mut_ptr(),
                    aasworld,
                ) as c_int);
                (*route).time = (*route).time.wrapping_add((*reach).traveltime as c_int);
                return qtrue;
            }
            if stopevent & RSE_ENTERAREA != 0 && testareanum == stopareanum {
                (*route).stopevent = RSE_ENTERAREA;
                (*route).endarea = testareanum;
                (*route).endcontents = (*settings(testareanum, aasworld)).contents;
                VectorCopy((*reach).start.as_ptr(), (*route).endpos.as_mut_ptr());
                return qtrue;
            }
        }

        (*route).time =
            (*route)
                .time
                .wrapping_add(AAS_AreaTravelTime(areanum, origin, (*reach).start.as_mut_ptr(), aasworld) as c_int);
        (*route).time = (*route).time.wrapping_add((*reach).traveltime as c_int);
        (*route).endarea = (*reach).areanum;
        (*route).endcontents = (*settings((*reach).areanum, aasworld)).contents;
        (*route).endtravelflags = AAS_TravelFlagForType_inline((*reach).traveltype, aasworld);
        VectorCopy((*reach).end.as_ptr(), (*route).endpos.as_mut_ptr());
        //
        curareanum = (*reach).areanum;
        VectorCopy((*reach).end.as_ptr(), curorigin.as_mut_ptr());
        //
        if maxtime != 0 && (*route).time > maxtime {
            break;
        }
        i += 1;
    }
    if curareanum != goalareanum {
        return qfalse;
    }
    qtrue
}

/// `aas_predict_route` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_PredictRoute(
    route: *mut aas_predictroute_s,
    areanum: c_int,
    origin: *mut f32,
    goalareanum: c_int,
    travelflags: c_int,
    maxareas: c_int,
    maxtime: c_int,
    stopevent: c_int,
    stopcontents: c_int,
    stoptfl: c_int,
    stopareanum: c_int,
) -> c_int {
    aas_predict_route(
        route,
        areanum,
        origin,
        goalareanum,
        travelflags,
        maxareas,
        maxtime,
        stopevent,
        stopcontents,
        stoptfl,
        stopareanum,
        unsafe { crate::be_aas_main::AASWORLD.get() },
    )
}

pub(crate) unsafe fn aas_reachability_from_num(num: c_int, reach: *mut aas_reachability_s, aasworld: &mut AasWorld) {
    if aasworld.initialized == 0 {
        memzero(reach);
        return;
    }
    if num < 0 || num >= aasworld.reachabilitysize {
        memzero(reach);
        return;
    }
    std::ptr::copy(reach_at(num, aasworld), reach, 1);
}

/// `aas_reachability_from_num` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_ReachabilityFromNum(num: c_int, reach: *mut aas_reachability_s) {
    aas_reachability_from_num(num, reach, crate::be_aas_main::AASWORLD.get())
}

pub(crate) unsafe fn aas_next_area_reachability(areanum: c_int, mut reachnum: c_int, aasworld: &mut AasWorld) -> c_int {
    if aasworld.initialized == 0 {
        return 0;
    }

    if areanum <= 0 || areanum >= aasworld.numareas {
        bprint!(PRT_ERROR, "AAS_NextAreaReachability: areanum %d out of range\n", areanum);
        return 0;
    }

    let settings = settings(areanum, aasworld);
    if reachnum == 0 {
        return (*settings).firstreachablearea;
    }
    if reachnum < (*settings).firstreachablearea {
        bprint!(PRT_FATAL, "AAS_NextAreaReachability: reachnum < settings->firstreachableara");
        return 0;
    }
    reachnum += 1;
    if reachnum >= (*settings).firstreachablearea.wrapping_add((*settings).numreachableareas) {
        return 0;
    }
    reachnum
}

/// `aas_next_area_reachability` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_NextAreaReachability(areanum: c_int, reachnum: c_int) -> c_int {
    aas_next_area_reachability(areanum, reachnum, crate::be_aas_main::AASWORLD.get())
}

pub(crate) unsafe fn aas_next_model_reachability(mut num: c_int, modelnum: c_int, aasworld: &mut AasWorld) -> c_int {
    if num <= 0 {
        num = 1;
    } else if num >= aasworld.reachabilitysize {
        return 0;
    } else {
        num += 1;
    }
    //
    for i in num..aasworld.reachabilitysize {
        let r = reach_at(i, aasworld);
        if ((*r).traveltype & TRAVELTYPE_MASK) == TRAVEL_ELEVATOR {
            if (*r).facenum == modelnum {
                return i;
            }
        } else if ((*r).traveltype & TRAVELTYPE_MASK) == TRAVEL_FUNCBOB && ((*r).facenum & 0x0000FFFF) == modelnum {
            return i;
        }
    }
    0
}

/// `aas_next_model_reachability` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_NextModelReachability(num: c_int, modelnum: c_int) -> c_int {
    aas_next_model_reachability(num, modelnum, crate::be_aas_main::AASWORLD.get())
}
