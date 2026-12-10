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
//!   cache the botlib wrote never loads, so the port neither reads nor
//!   writes the file (the saveroutingcache libvar does nothing).
//! - `AAS_UpdateAreaRoutingCache` keeps the start area's travel times in a
//!   128-entry local array and indexes it by the number of reversed links
//!   into the area, which can be more than 128; the port reads 0 (what the
//!   array holds) for those.
//!
//! The caches are Rust values in a slab (`AasWorld::caches`), linked by
//! slot number into their cluster area's or portal area's list and the
//! list by last use, where the C linked blocks of the botlib's memory by
//! pointer. Being outside the engine's zone, they no longer make
//! `AvailableMemory()` fall below 1 MB, which is what made the C free the
//! oldest: the port frees the oldest while they take more than
//! max_routingcache KB (4096 by default; the C read the libvar and never
//! used it). Which caches are kept changes only how often a cache is
//! rebuilt, never a route: a cache is a function of the map, the travel
//! flags and the disabled areas, and enabling or disabling an area frees
//! the caches it is in.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_int, c_uchar, c_ushort};
use std::mem::size_of;

use crate::be_aas_main::{zeroed_vec, AasWorld};
use crate::l_libvar::LibVarValue;
use crate::shared::*;
use q3shared::c_ftoi;
use q3shared::index::Idx;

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
unsafe fn reach_at(i: c_int, aasworld: &mut AasWorld) -> *mut aas_reachability_t {
    aasworld.reachability.as_mut_ptr().offset(i as isize)
}
#[inline]
unsafe fn portalindex(i: c_int, aasworld: &mut AasWorld) -> c_int {
    *aasworld.portalindex.as_mut_ptr().offset(i as isize)
}
/// The C's sizeof(aas_routingcache_t), which it counted in a cache's size.
const CACHE_HEADER_SIZE: usize = 88;

/// A routing cache (the C's aas_routingcache_t): travel times to its
/// area from each reachability area of its cluster (an area cache) or
/// from each portal (a portal cache), and the reachability to take.
pub struct RoutingCache {
    /// CACHETYPE_AREA or CACHETYPE_PORTAL
    pub type_: c_int,
    /// last time accessed
    pub time: f32,
    /// the bytes the C allocated for it
    pub size: c_int,
    pub cluster: c_int,
    pub areanum: c_int,
    pub origin: vec3_t,
    pub starttraveltime: f32,
    pub travelflags: c_int,
    /// the neighbours in its cluster area's or portal area's list
    prev: Idx,
    next: Idx,
    /// the neighbours in the list by last use
    time_prev: Idx,
    time_next: Idx,
    pub traveltimes: Vec<c_ushort>,
    pub reachabilities: Vec<c_uchar>,
}

/// One link of an area's reversed reachabilities: reachability `linknum`
/// of area `areanum` leads into the area.
#[derive(Copy, Clone)]
pub struct RevLink {
    pub linknum: c_int,
    pub areanum: c_int,
}

/// A routing update (the C's aas_routingupdate_t), linked by slot into
/// the update list.
#[derive(Copy, Clone, Default)]
pub struct RoutingUpdate {
    pub cluster: c_int,
    pub areanum: c_int,
    pub tmptraveltime: c_ushort,
    /// where in areatraveltimes the travel times through the area start,
    /// None for the start area's (all zero)
    pub areatraveltimes: Option<usize>,
    pub inlist: bool,
    next: Idx,
    prev: Idx,
}

#[inline]
fn cache(c: usize, aasworld: &AasWorld) -> &RoutingCache {
    aasworld.caches[c].as_ref().expect("a freed routing cache")
}
#[inline]
fn cache_mut(c: usize, aasworld: &mut AasWorld) -> &mut RoutingCache {
    aasworld.caches[c].as_mut().expect("a freed routing cache")
}
/// The head of the list of cluster area `i`'s caches
#[inline]
fn clustercache(cluster: c_int, i: c_int, aasworld: &mut AasWorld) -> &mut Idx {
    &mut aasworld.clusterareacache[cluster as usize][i as usize]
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
pub(crate) fn AAS_ClusterAreaNum(cluster: c_int, areanum: c_int, aasworld: &AasWorld) -> c_int {
    let settings = &aasworld.areasettings[areanum as usize];
    if settings.cluster > 0 {
        settings.clusterareanum
    } else {
        let portal = &aasworld.portals[settings.cluster.wrapping_neg() as usize];
        let side = (portal.frontcluster != cluster) as usize;
        portal.clusterareanum[side]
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

pub(crate) fn AAS_TravelFlagForType_inline(mut traveltype: c_int, aasworld: &AasWorld) -> c_int {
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

/// Takes cache `c` off the list by last use.
fn AAS_UnlinkCache(c: usize, aasworld: &mut AasWorld) {
    let (time_prev, time_next) = {
        let cache = cache(c, aasworld);
        (cache.time_prev, cache.time_next)
    };
    match time_next.get() {
        Some(n) => cache_mut(n, aasworld).time_prev = time_prev,
        None => aasworld.newestcache = time_prev,
    }
    match time_prev.get() {
        Some(p) => cache_mut(p, aasworld).time_next = time_next,
        None => aasworld.oldestcache = time_next,
    }
    let cache = cache_mut(c, aasworld);
    cache.time_next = Idx::NONE;
    cache.time_prev = Idx::NONE;
}

/// Puts cache `c` at the newest end of the list by last use.
fn AAS_LinkCache(c: usize, aasworld: &mut AasWorld) {
    let newest = aasworld.newestcache;
    match newest.get() {
        Some(n) => cache_mut(n, aasworld).time_next = Idx::some(c),
        None => aasworld.oldestcache = Idx::some(c),
    }
    let cache = cache_mut(c, aasworld);
    cache.time_prev = newest;
    cache.time_next = Idx::NONE;
    aasworld.newestcache = Idx::some(c);
}

/// Frees cache `c`, which its own list no longer links to.
fn AAS_FreeRoutingCache(c: usize, aasworld: &mut AasWorld) {
    AAS_UnlinkCache(c, aasworld);
    let cache = aasworld.caches[c].take().expect("a freed routing cache");
    aasworld.routingcachesize = aasworld.routingcachesize.wrapping_sub(cache.size);
    aasworld.freecaches.push(c);
}

/// Frees the caches of the list starting at `head`.
fn free_cache_list(head: Idx, aasworld: &mut AasWorld) {
    let mut c = head;
    while let Some(i) = c.get() {
        c = cache(i, aasworld).next;
        AAS_FreeRoutingCache(i, aasworld);
    }
}

pub(crate) fn AAS_RemoveRoutingCacheInCluster(clusternum: c_int, aasworld: &mut AasWorld) {
    if aasworld.clusterareacache.is_empty() {
        return;
    }
    for i in 0..aasworld.clusters[clusternum as usize].numareas {
        let head = std::mem::take(clustercache(clusternum, i, aasworld));
        free_cache_list(head, aasworld);
    }
}

pub(crate) fn AAS_RemoveRoutingCacheUsingArea(areanum: c_int, aasworld: &mut AasWorld) {
    let clusternum = aasworld.areasettings[areanum as usize].cluster;
    if clusternum > 0 {
        //remove all the cache in the cluster the area is in
        AAS_RemoveRoutingCacheInCluster(clusternum, aasworld);
    } else {
        // if this is a portal remove all cache in both the front and back cluster
        let portal = aasworld.portals[clusternum.wrapping_neg() as usize];
        AAS_RemoveRoutingCacheInCluster(portal.frontcluster, aasworld);
        AAS_RemoveRoutingCacheInCluster(portal.backcluster, aasworld);
    }
    // remove all portal cache
    for i in 0..aasworld.numareas as usize {
        //refresh portal cache
        let head = std::mem::take(&mut aasworld.portalcache[i]);
        free_cache_list(head, aasworld);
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
    let mut reversed: Vec<Vec<RevLink>> = vec![Vec::new(); aasworld.numareas as usize];
    //check all reachabilities of all areas
    for i in 1..aasworld.numareas {
        //settings of the area
        let settings = aasworld.areasettings[i as usize];
        //
        if settings.numreachableareas >= 128 {
            bprint!(PRT_WARNING, "area %d has more than 128 reachabilities\n", i);
        }
        //create reversed links for the reachabilities
        let mut n = 0;
        while n < settings.numreachableareas && n < 128 {
            //reachability link
            let linknum = settings.firstreachablearea + n;
            let reach = &aasworld.reachability[linknum as usize];
            reversed[reach.areanum as usize].push(RevLink { areanum: i, linknum });
            n += 1;
        }
    }
    // the C put each link at the front of its list
    for links in &mut reversed {
        links.reverse();
    }
    aasworld.reversedreachability = reversed;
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

pub(crate) unsafe fn AAS_CalculateAreaTravelTimes(aasworld: &mut AasWorld) {
    let _starttime = Sys_MilliSeconds();
    let mut times = Vec::new();
    let mut start = vec![0usize; aasworld.reachabilitysize as usize];
    //calcluate the travel times for all the areas
    for i in 0..aasworld.numareas {
        //settings of the area
        let settings = aasworld.areasettings[i as usize];
        //
        for l in 0..settings.numreachableareas {
            //reachability link
            let reachnum = (settings.firstreachablearea + l) as usize;
            start[reachnum] = times.len();
            let mut reachstart = aasworld.reachability[reachnum].start;
            //reversed reachabilities of this area
            for n in 0..aasworld.reversedreachability[i as usize].len() {
                let revlink = aasworld.reversedreachability[i as usize][n];
                let mut end = aasworld.reachability[revlink.linknum as usize].end;
                //
                times.push(AAS_AreaTravelTime(i, end.as_mut_ptr(), reachstart.as_mut_ptr(), aasworld));
            }
        }
    }
    aasworld.areatraveltimes = times;
    aasworld.areatraveltimestart = start;
}

/// Where in areatraveltimes the travel times through area `areanum` to
/// its reachability `reachnum` start: one for each of its reversed links
/// (the C's `aasworld.areatraveltimes[areanum][reachnum - first]`).
#[inline]
fn traveltimes_at(reachnum: c_int, aasworld: &AasWorld) -> usize {
    aasworld.areatraveltimestart[reachnum as usize]
}

pub(crate) fn AAS_PortalMaxTravelTime(portalnum: c_int, aasworld: &mut AasWorld) -> c_int {
    let areanum = aasworld.portals[portalnum as usize].areanum;
    //settings of the portal area
    let settings = aasworld.areasettings[areanum as usize];
    //reversed reachabilities of this portal area
    let numlinks = aasworld.reversedreachability[areanum as usize].len();
    //
    let mut maxt: c_int = 0;
    for l in 0..settings.numreachableareas {
        let at = traveltimes_at(settings.firstreachablearea + l, aasworld);
        for &t in &aasworld.areatraveltimes[at..at + numlinks] {
            if t as c_int > maxt {
                maxt = t as c_int;
            }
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

pub(crate) fn AAS_FreeOldestCache(aasworld: &mut AasWorld) -> c_int {
    let mut c = aasworld.oldestcache;
    while let Some(i) = c.get() {
        let cache = cache(i, aasworld);
        // never free area cache leading towards a portal
        if cache.type_ == CACHETYPE_AREA && aasworld.areasettings[cache.areanum as usize].cluster < 0 {
            c = cache.time_next;
            continue;
        }
        break;
    }
    let Some(i) = c.get() else {
        return qfalse;
    };
    // unlink the cache
    let (type_, cluster, areanum, prev, next) = {
        let cache = cache(i, aasworld);
        (cache.type_, cache.cluster, cache.areanum, cache.prev, cache.next)
    };
    match prev.get() {
        Some(p) => cache_mut(p, aasworld).next = next,
        None if type_ == CACHETYPE_AREA => {
            // unlink from cluster area cache
            let clusterareanum = AAS_ClusterAreaNum(cluster, areanum, aasworld);
            *clustercache(cluster, clusterareanum, aasworld) = next;
        }
        // unlink from portal cache
        None => aasworld.portalcache[areanum as usize] = next,
    }
    if let Some(n) = next.get() {
        cache_mut(n, aasworld).prev = prev;
    }
    AAS_FreeRoutingCache(i, aasworld);
    qtrue
}

/// A new cache of `numtraveltimes` travel times, linked nowhere.
fn AAS_AllocRoutingCache(numtraveltimes: c_int, aasworld: &mut AasWorld) -> usize {
    let n = numtraveltimes as usize;
    let size = (CACHE_HEADER_SIZE + n * size_of::<c_ushort>() + n * size_of::<c_uchar>()) as c_int;
    aasworld.routingcachesize = aasworld.routingcachesize.wrapping_add(size);
    let cache = RoutingCache {
        type_: 0,
        time: 0.0,
        size,
        cluster: 0,
        areanum: 0,
        origin: [0.0; 3],
        starttraveltime: 0.0,
        travelflags: 0,
        prev: Idx::NONE,
        next: Idx::NONE,
        time_prev: Idx::NONE,
        time_next: Idx::NONE,
        traveltimes: vec![0; n],
        reachabilities: vec![0; n],
    };
    match aasworld.freecaches.pop() {
        Some(c) => {
            aasworld.caches[c] = Some(cache);
            c
        }
        None => {
            aasworld.caches.push(Some(cache));
            aasworld.caches.len() - 1
        }
    }
}

fn AAS_FreeAllClusterAreaCache(aasworld: &mut AasWorld) {
    //free caches
    for cluster in std::mem::take(&mut aasworld.clusterareacache) {
        for head in cluster {
            free_cache_list(head, aasworld);
        }
    }
}

fn AAS_InitClusterAreaCache(aasworld: &mut AasWorld) {
    //for every cluster a list of routing caches for every area in that cluster
    aasworld.clusterareacache = aasworld.clusters[..aasworld.numclusters as usize]
        .iter()
        .map(|c| vec![Idx::NONE; c.numareas as usize])
        .collect();
}

fn AAS_FreeAllPortalCache(aasworld: &mut AasWorld) {
    //free portal caches
    for head in std::mem::take(&mut aasworld.portalcache) {
        free_cache_list(head, aasworld);
    }
}

fn AAS_InitPortalCache(aasworld: &mut AasWorld) {
    //
    aasworld.portalcache = vec![Idx::NONE; aasworld.numareas as usize];
}

fn AAS_InitRoutingUpdate(aasworld: &mut AasWorld) {
    //
    let maxreachabilityareas =
        aasworld.clusters[..aasworld.numclusters as usize].iter().map(|c| c.numreachabilityareas).fold(0, c_int::max);
    //allocate memory for the routing update fields
    aasworld.areaupdate = vec![RoutingUpdate::default(); maxreachabilityareas as usize];
    //
    //allocate memory for the portal update fields
    aasworld.portalupdate = vec![RoutingUpdate::default(); aasworld.numportals.wrapping_add(1) as usize];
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

pub(crate) fn AAS_FreeRoutingCaches(aasworld: &mut AasWorld) {
    // free all the existing cluster area cache
    AAS_FreeAllClusterAreaCache(aasworld);
    // free all the existing portal cache
    AAS_FreeAllPortalCache(aasworld);
    // free cached travel times within areas
    aasworld.areatraveltimes = Vec::new();
    aasworld.areatraveltimestart = Vec::new();
    // free cached maximum travel time through cluster portals
    aasworld.portalmaxtraveltimes = Vec::new();
    // free reversed reachability links
    aasworld.reversedreachability = Vec::new();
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

/// Appends update `u` of `updates` to the list from `start` to `end`.
fn push_update(updates: &mut [RoutingUpdate], u: usize, start: &mut Idx, end: &mut Idx) {
    // we add the update to the end of the list
    // we could also use a B+ tree to have a real sorted list
    // on travel time which makes for faster routing updates
    updates[u].next = Idx::NONE;
    updates[u].prev = *end;
    match end.get() {
        Some(e) => updates[e].next = Idx::some(u),
        None => *start = Idx::some(u),
    }
    *end = Idx::some(u);
    updates[u].inlist = true;
}

/// Takes the first update off the list from `start` to `end`.
fn pop_update(updates: &mut [RoutingUpdate], start: &mut Idx, end: &mut Idx) -> Option<usize> {
    let u = start.get()?;
    match updates[u].next.get() {
        Some(n) => updates[n].prev = Idx::NONE,
        None => *end = Idx::NONE,
    }
    *start = updates[u].next;
    updates[u].inlist = false;
    Some(u)
}

/// update the given routing cache
fn AAS_UpdateAreaRoutingCache(areacache: &mut RoutingCache, aasworld: &mut AasWorld) {
    aasworld.numareacacheupdates = aasworld.numareacacheupdates.wrapping_add(1);
    //number of reachability areas within this cluster
    let numreachabilityareas = aasworld.clusters[areacache.cluster as usize].numreachabilityareas;
    //
    aasworld.frameroutingupdates = aasworld.frameroutingupdates.wrapping_add(1);
    //
    let badtravelflags = !areacache.travelflags;
    //
    let mut clusterareanum = AAS_ClusterAreaNum(areacache.cluster, areacache.areanum, aasworld);
    if clusterareanum >= numreachabilityareas {
        return;
    }
    //
    let mut updates = std::mem::take(&mut aasworld.areaupdate);
    let first = clusterareanum as usize;
    updates[first].areanum = areacache.areanum;
    // the start area's travel times: the C's local 128 entries, all zero
    // (see the module doc)
    updates[first].areatraveltimes = None;
    updates[first].tmptraveltime = f2us(areacache.starttraveltime);
    //
    areacache.traveltimes[first] = f2us(areacache.starttraveltime);
    //put the area to start with in the current read list
    updates[first].next = Idx::NONE;
    updates[first].prev = Idx::NONE;
    let mut updateliststart = Idx::some(first);
    let mut updatelistend = Idx::some(first);
    //while there are updates in the current list
    while let Some(cur) = pop_update(&mut updates, &mut updateliststart, &mut updatelistend) {
        let curupdate = updates[cur];
        //check all reversed reachability links
        for (i, revlink) in aasworld.reversedreachability[curupdate.areanum as usize].iter().enumerate() {
            let linknum = revlink.linknum;
            let reach = &aasworld.reachability[linknum as usize];
            //if there is used an undesired travel type
            if AAS_TravelFlagForType_inline(reach.traveltype, aasworld) & badtravelflags != 0 {
                continue;
            }
            //if not allowed to enter the next area
            if aasworld.areasettings[reach.areanum as usize].areaflags & AREA_DISABLED != 0 {
                continue;
            }
            //if the next area has a not allowed travel flag
            if aasworld.areacontentstravelflags[reach.areanum as usize] & badtravelflags != 0 {
                continue;
            }
            //number of the area the reversed reachability leads to
            let nextareanum = revlink.areanum;
            //get the cluster number of the area
            let cluster = aasworld.areasettings[nextareanum as usize].cluster;
            //don't leave the cluster
            if cluster > 0 && cluster != areacache.cluster {
                continue;
            }
            //get the number of the area in the cluster
            clusterareanum = AAS_ClusterAreaNum(areacache.cluster, nextareanum, aasworld);
            if clusterareanum >= numreachabilityareas {
                continue;
            }
            //time already travelled plus the traveltime through
            //the current area plus the travel time from the reachability
            let through = match curupdate.areatraveltimes {
                Some(at) => aasworld.areatraveltimes[at + i],
                None => 0,
            };
            let t = (curupdate.tmptraveltime as c_int + through as c_int + reach.traveltime as c_int) as c_ushort;
            //
            let n = clusterareanum as usize;
            if areacache.traveltimes[n] == 0 || areacache.traveltimes[n] > t {
                let firstreachablearea = aasworld.areasettings[nextareanum as usize].firstreachablearea;
                areacache.traveltimes[n] = t;
                areacache.reachabilities[n] = linknum.wrapping_sub(firstreachablearea) as c_uchar;
                updates[n].areanum = nextareanum;
                updates[n].tmptraveltime = t;
                updates[n].areatraveltimes = Some(traveltimes_at(linknum, aasworld));
                if !updates[n].inlist {
                    push_update(&mut updates, n, &mut updateliststart, &mut updatelistend);
                }
            }
        }
    }
    aasworld.areaupdate = updates;
}

/// The slot of the area cache for `areanum` in cluster `clusternum` with
/// `travelflags`, built if there is none.
pub(crate) fn AAS_GetAreaRoutingCache(
    clusternum: c_int,
    areanum: c_int,
    travelflags: c_int,
    aasworld: &mut AasWorld,
) -> usize {
    //number of the area in the cluster
    let clusterareanum = AAS_ClusterAreaNum(clusternum, areanum, aasworld);
    //the cache for the area in the cluster
    let clustercache_ = *clustercache(clusternum, clusterareanum, aasworld);
    //find the cache without undesired travel flags
    let mut c = clustercache_;
    while let Some(i) = c.get() {
        //if there aren't used any undesired travel types for the cache
        if cache(i, aasworld).travelflags == travelflags {
            break;
        }
        c = cache(i, aasworld).next;
    }
    let c = match c.get() {
        Some(c) => {
            AAS_UnlinkCache(c, aasworld);
            c
        }
        //if there was no cache
        None => {
            let c = AAS_AllocRoutingCache(aasworld.clusters[clusternum as usize].numreachabilityareas, aasworld);
            let mut cache = aasworld.caches[c].take().unwrap();
            cache.cluster = clusternum;
            cache.areanum = areanum;
            cache.origin = aasworld.areas[areanum as usize].center;
            cache.starttraveltime = 1.0;
            cache.travelflags = travelflags;
            cache.prev = Idx::NONE;
            cache.next = clustercache_;
            if let Some(h) = clustercache_.get() {
                cache_mut(h, aasworld).prev = Idx::some(c);
            }
            *clustercache(clusternum, clusterareanum, aasworld) = Idx::some(c);
            AAS_UpdateAreaRoutingCache(&mut cache, aasworld);
            aasworld.caches[c] = Some(cache);
            c
        }
    };
    //the cache has been accessed
    let time = AAS_RoutingTime(aasworld);
    let cache = cache_mut(c, aasworld);
    cache.time = time;
    cache.type_ = CACHETYPE_AREA;
    AAS_LinkCache(c, aasworld);
    c
}

fn AAS_UpdatePortalRoutingCache(portalcache_: &mut RoutingCache, aasworld: &mut AasWorld) {
    aasworld.numportalcacheupdates = aasworld.numportalcacheupdates.wrapping_add(1);
    //
    let mut updates = std::mem::take(&mut aasworld.portalupdate);
    let first = aasworld.numportals as usize;
    updates[first].cluster = portalcache_.cluster;
    updates[first].areanum = portalcache_.areanum;
    updates[first].tmptraveltime = f2us(portalcache_.starttraveltime);
    //if the start area is a cluster portal, store the travel time for that portal
    let clusternum = aasworld.areasettings[portalcache_.areanum as usize].cluster;
    if clusternum < 0 {
        portalcache_.traveltimes[clusternum.wrapping_neg() as usize] = f2us(portalcache_.starttraveltime);
    }
    //put the area to start with in the current read list
    updates[first].next = Idx::NONE;
    updates[first].prev = Idx::NONE;
    let mut updateliststart = Idx::some(first);
    let mut updatelistend = Idx::some(first);
    //while there are updates in the current list
    while let Some(cur) = pop_update(&mut updates, &mut updateliststart, &mut updatelistend) {
        let curupdate = updates[cur];
        //
        let cluster = aasworld.clusters[curupdate.cluster as usize];
        //
        let c = AAS_GetAreaRoutingCache(curupdate.cluster, curupdate.areanum, portalcache_.travelflags, aasworld);
        //take all portals of the cluster
        for i in 0..cluster.numportals {
            let portalnum = aasworld.portalindex[(cluster.firstportal + i) as usize];
            let portal = aasworld.portals[portalnum as usize];
            //if this is the portal of the current update continue
            if portal.areanum == curupdate.areanum {
                continue;
            }
            //
            let clusterareanum = AAS_ClusterAreaNum(curupdate.cluster, portal.areanum, aasworld);
            if clusterareanum >= cluster.numreachabilityareas {
                continue;
            }
            //
            let mut t = cache(c, aasworld).traveltimes[clusterareanum as usize];
            if t == 0 {
                continue;
            }
            t = t.wrapping_add(curupdate.tmptraveltime);
            //
            let p = portalnum as usize;
            if portalcache_.traveltimes[p] == 0 || portalcache_.traveltimes[p] > t {
                portalcache_.traveltimes[p] = t;
                updates[p].cluster =
                    if portal.frontcluster == curupdate.cluster { portal.backcluster } else { portal.frontcluster };
                updates[p].areanum = portal.areanum;
                //add travel time through the actual portal area for the next update
                updates[p].tmptraveltime = (t as c_int).wrapping_add(aasworld.portalmaxtraveltimes[p]) as c_ushort;
                if !updates[p].inlist {
                    push_update(&mut updates, p, &mut updateliststart, &mut updatelistend);
                }
            }
        }
    }
    aasworld.portalupdate = updates;
}

/// The slot of the portal cache for goal area `areanum` with
/// `travelflags`, built if there is none.
pub(crate) fn AAS_GetPortalRoutingCache(
    clusternum: c_int,
    areanum: c_int,
    travelflags: c_int,
    aasworld: &mut AasWorld,
) -> usize {
    //find the cached portal routing if existing
    let head = aasworld.portalcache[areanum as usize];
    let mut c = head;
    while let Some(i) = c.get() {
        if cache(i, aasworld).travelflags == travelflags {
            break;
        }
        c = cache(i, aasworld).next;
    }
    let c = match c.get() {
        Some(c) => {
            AAS_UnlinkCache(c, aasworld);
            c
        }
        //if the portal routing isn't cached
        None => {
            let c = AAS_AllocRoutingCache(aasworld.numportals, aasworld);
            let mut cache = aasworld.caches[c].take().unwrap();
            cache.cluster = clusternum;
            cache.areanum = areanum;
            cache.origin = aasworld.areas[areanum as usize].center;
            cache.starttraveltime = 1.0;
            cache.travelflags = travelflags;
            //add the cache to the cache list
            cache.prev = Idx::NONE;
            cache.next = head;
            if let Some(h) = head.get() {
                cache_mut(h, aasworld).prev = Idx::some(c);
            }
            aasworld.portalcache[areanum as usize] = Idx::some(c);
            //update the cache
            AAS_UpdatePortalRoutingCache(&mut cache, aasworld);
            aasworld.caches[c] = Some(cache);
            c
        }
    };
    //the cache has been accessed
    let time = AAS_RoutingTime(aasworld);
    let cache = cache_mut(c, aasworld);
    cache.time = time;
    cache.type_ = CACHETYPE_PORTAL;
    AAS_LinkCache(c, aasworld);
    c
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
    // make sure the routing cache doesn't grow to large (see the module doc)
    while aasworld.routingcachesize > aasworld.max_routingcachesize {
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
        let t = cache(areacache, aasworld).traveltimes[clusterareanum as usize];
        if t != 0 {
            *reachnum = (*settings(areanum, aasworld))
                .firstreachablearea
                .wrapping_add(cache(areacache, aasworld).reachabilities[clusterareanum as usize] as c_int);
            if origin.is_null() {
                *traveltime = t as c_int;
                return qtrue;
            }
            let reach = reach_at(*reachnum, aasworld);
            *traveltime =
                t as c_int + AAS_AreaTravelTime(areanum, origin, (*reach).start.as_mut_ptr(), aasworld) as c_int;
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
        let p = clusternum.wrapping_neg() as usize;
        *traveltime = cache(portalcache_, aasworld).traveltimes[p] as c_int;
        *reachnum = (*settings(areanum, aasworld))
            .firstreachablearea
            .wrapping_add(cache(portalcache_, aasworld).reachabilities[p] as c_int);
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
        let portaltime = cache(portalcache_, aasworld).traveltimes[portalnum as usize];
        if portaltime == 0 {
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
        let areatime = cache(areacache, aasworld).traveltimes[clusterareanum as usize];
        if areatime == 0 {
            continue;
        }
        //total travel time is the travel time the portal area is from
        //the goal area plus the travel time towards the portal area
        let mut t = (portaltime as c_int + areatime as c_int) as c_ushort;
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
                .wrapping_add(cache(areacache, aasworld).reachabilities[clusterareanum as usize] as c_int);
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
