//! be_aas_main.c: the AAS world (`aasworld`), its setup, per-frame update,
//! map loading and shutdown, and the config string indexes.
//!
//! Found in the C, and what the port does instead:
//! - `AAS_Error` formats with `vsprintf` into 1024 bytes and then hands the
//!   result to `botimport.Print` as the format; the port formats with
//!   `snprintf` (cutting a longer message) and prints it through "%s", so
//!   a '%' in the message is printed, not read as a conversion.
//! - `AAS_LoadFiles` copies the map name into the 64-byte `aasworld.mapname`
//!   with `strcpy`; the port cuts it at 63 characters.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_ushort};

use q3shared::global::Global;

use crate::l_libvar::{LibVarGetValue, LibVarSet, LibVarValue};
use crate::l_memory::{PrintMemoryLabels, PrintUsedMemorySize};
use crate::shared::*;
use q3shared::c_ftoi;

const MAX_PATH: usize = MAX_QPATH;

// defined in other botlib files
use crate::be_aas_bspq3::{AAS_DumpBSPData, AAS_LoadBSPFile};
use crate::be_aas_entity::{AAS_InvalidateEntities, AAS_ResetEntityLinks, AAS_UnlinkInvalidEntities};
use crate::be_aas_file::{AAS_DumpAASData, AAS_LoadAASFile};
use crate::be_aas_move::AAS_InitSettings;
use crate::be_aas_route::{
    AAS_FreeRoutingCaches, AAS_InitRouting, AAS_RoutingInfo, RevLink, RoutingCache, RoutingUpdate,
};
use crate::be_aas_routealt::{AAS_InitAlternativeRouting, AAS_ShutdownAlternativeRouting};
use crate::be_aas_sample::{
    AAS_FreeAASLinkHeap, AAS_FreeAASLinkedEntities, AAS_InitAASLinkHeap, AAS_InitAASLinkedEntities,
};
use q3shared::index::Idx;

/// The AAS world (be_aas_main.c's `aasworld`, an aas_t) and the rest of
/// the be_aas_*.c files' globals: the AAS subsystem's state. Its entry
/// points (the functions the rest of the botlib and the engine call) take
/// it from [`AASWORLD`] and pass it down as the last parameter.
///
/// The lumps are `Vec`s of their allocated size; the counts stay fields.
/// The routing caches are a slab, linked by slot number (be_aas_route).
pub struct AasWorld {
    pub loaded: c_int,
    pub initialized: c_int,
    pub bspchecksum: c_int,
    pub time: f32,
    pub numframes: c_int,
    pub filename: [c_char; 64],
    pub mapname: [c_char; 64],
    pub numbboxes: c_int,
    pub bboxes: Vec<aas_bbox_t>,
    pub numvertexes: c_int,
    pub vertexes: Vec<aas_vertex_t>,
    pub numplanes: c_int,
    pub planes: Vec<aas_plane_t>,
    pub numedges: c_int,
    pub edges: Vec<aas_edge_t>,
    pub edgeindexsize: c_int,
    pub edgeindex: Vec<aas_edgeindex_t>,
    pub numfaces: c_int,
    pub faces: Vec<aas_face_t>,
    pub faceindexsize: c_int,
    pub faceindex: Vec<aas_faceindex_t>,
    pub numareas: c_int,
    pub areas: Vec<aas_area_t>,
    pub numareasettings: c_int,
    pub areasettings: Vec<aas_areasettings_t>,
    pub reachabilitysize: c_int,
    pub reachability: Vec<aas_reachability_t>,
    pub numnodes: c_int,
    pub nodes: Vec<aas_node_t>,
    pub numportals: c_int,
    pub portals: Vec<aas_portal_t>,
    pub portalindexsize: c_int,
    pub portalindex: Vec<aas_portalindex_t>,
    pub numclusters: c_int,
    pub clusters: Vec<aas_cluster_t>,
    /// the entity links; their pointers point into this
    pub linkheap: Vec<aas_link_t>,
    pub linkheapsize: c_int,
    pub freelinks: *mut aas_link_t,
    pub arealinkedentities: Vec<*mut aas_link_t>,
    pub maxentities: c_int,
    pub maxclients: c_int,
    pub entities: Vec<aas_entity_t>,
    pub travelflagfortype: [c_int; 32],
    pub areacontentstravelflags: Vec<c_int>,
    pub areaupdate: Vec<RoutingUpdate>,
    pub portalupdate: Vec<RoutingUpdate>,
    pub frameroutingupdates: c_int,
    /// for each area, the reachabilities into it (newest first, as the C
    /// linked them)
    pub reversedreachability: Vec<Vec<RevLink>>,
    /// travel times through an area, from each of its reversed links to
    /// each of its reachabilities
    pub areatraveltimes: Vec<c_ushort>,
    /// for each reachability, where its area's travel times to it start in
    /// areatraveltimes
    pub areatraveltimestart: Vec<usize>,
    /// the routing caches, by slot (None: free)
    pub caches: Vec<Option<RoutingCache>>,
    /// the free slots of caches
    pub freecaches: Vec<usize>,
    /// for each cluster, for each of its areas, its first area cache
    pub clusterareacache: Vec<Vec<Idx>>,
    /// for each area, its first portal cache
    pub portalcache: Vec<Idx>,
    /// the list of caches by last use
    pub oldestcache: Idx,
    pub newestcache: Idx,
    pub portalmaxtraveltimes: Vec<c_int>,
    pub reachabilityareaindex: Vec<c_int>,
    pub reachabilityareas: Vec<aas_reachabilityareas_t>,

    // be_aas_bspq3.c
    pub bspworld: bsp_t,
    // be_aas_move.c
    pub aassettings: aas_settings_t,
    // be_aas_sample.c
    pub numaaslinks: c_int,
    // be_aas_debug.c
    pub debuglines: [c_int; MAX_DEBUGLINES],
    pub debuglinevisible: [c_int; MAX_DEBUGLINES],
    pub numdebuglines: c_int,
    // be_aas_routealt.c
    pub midrangeareas: *mut midrangearea_t,
    pub clusterareas: *mut c_int,
    pub numclusterareas: c_int,
    // be_aas_route.c
    pub numareacacheupdates: c_int,
    pub numportalcacheupdates: c_int,
    pub routingcachesize: c_int,
    pub max_routingcachesize: c_int,
}

pub(crate) const MAX_DEBUGLINES: usize = 1024;

impl AasWorld {
    pub const fn new() -> Self {
        AasWorld {
            loaded: 0,
            initialized: 0,
            bspchecksum: 0,
            time: 0.0,
            numframes: 0,
            filename: [0; 64],
            mapname: [0; 64],
            numbboxes: 0,
            bboxes: Vec::new(),
            numvertexes: 0,
            vertexes: Vec::new(),
            numplanes: 0,
            planes: Vec::new(),
            numedges: 0,
            edges: Vec::new(),
            edgeindexsize: 0,
            edgeindex: Vec::new(),
            numfaces: 0,
            faces: Vec::new(),
            faceindexsize: 0,
            faceindex: Vec::new(),
            numareas: 0,
            areas: Vec::new(),
            numareasettings: 0,
            areasettings: Vec::new(),
            reachabilitysize: 0,
            reachability: Vec::new(),
            numnodes: 0,
            nodes: Vec::new(),
            numportals: 0,
            portals: Vec::new(),
            portalindexsize: 0,
            portalindex: Vec::new(),
            numclusters: 0,
            clusters: Vec::new(),
            linkheap: Vec::new(),
            linkheapsize: 0,
            freelinks: null_mut(),
            arealinkedentities: Vec::new(),
            maxentities: 0,
            maxclients: 0,
            entities: Vec::new(),
            travelflagfortype: [0; 32],
            areacontentstravelflags: Vec::new(),
            areaupdate: Vec::new(),
            portalupdate: Vec::new(),
            frameroutingupdates: 0,
            reversedreachability: Vec::new(),
            areatraveltimes: Vec::new(),
            areatraveltimestart: Vec::new(),
            caches: Vec::new(),
            freecaches: Vec::new(),
            clusterareacache: Vec::new(),
            portalcache: Vec::new(),
            oldestcache: Idx::NONE,
            newestcache: Idx::NONE,
            portalmaxtraveltimes: Vec::new(),
            reachabilityareaindex: Vec::new(),
            reachabilityareas: Vec::new(),
            bspworld: unsafe { std::mem::zeroed() },
            aassettings: unsafe { std::mem::zeroed() },
            numaaslinks: 0,
            debuglines: [0; MAX_DEBUGLINES],
            debuglinevisible: [0; MAX_DEBUGLINES],
            numdebuglines: 0,
            midrangeareas: null_mut(),
            clusterareas: null_mut(),
            numclusterareas: 0,
            numareacacheupdates: 0,
            numportalcacheupdates: 0,
            routingcachesize: 0,
            max_routingcachesize: 0,
        }
    }

    /// The C's `Com_Memset(&aasworld, 0, sizeof(aas_t))`: the world's
    /// fields back to their start, the other files' globals kept.
    pub(crate) fn clear_world(&mut self) {
        let mut old = std::mem::replace(self, AasWorld::new());
        std::mem::swap(&mut self.bspworld, &mut old.bspworld);
        self.aassettings = old.aassettings;
        self.numaaslinks = old.numaaslinks;
        self.debuglines = old.debuglines;
        self.debuglinevisible = old.debuglinevisible;
        self.numdebuglines = old.numdebuglines;
        self.midrangeareas = old.midrangeareas;
        self.clusterareas = old.clusterareas;
        self.numclusterareas = old.numclusterareas;
        self.numareacacheupdates = old.numareacacheupdates;
        self.numportalcacheupdates = old.numportalcacheupdates;
        self.routingcachesize = old.routingcachesize;
        self.max_routingcachesize = old.max_routingcachesize;
    }
}

/// The AAS subsystem's state.
pub static AASWORLD: Global<AasWorld> = Global::new(AasWorld::new());

/// A `Vec` of `n` zeroed `T`s: the C's GetClearedMemory(n * sizeof(T)) for
/// the plain C structs the AAS keeps.
pub(crate) fn zeroed_vec<T: Copy>(n: usize) -> Vec<T> {
    let mut v = Vec::with_capacity(n);
    // SAFETY: T is one of the C's plain structs (Copy), for which all zero
    // bytes is a value
    unsafe {
        std::ptr::write_bytes(v.as_mut_ptr(), 0, n);
        v.set_len(n);
    }
    v
}

/// `AAS_Error`'s print, of the text `AAS_Error!` formatted
pub(crate) unsafe fn aas_error(text: *const c_char) {
    bprint!(PRT_FATAL, "%s", text);
}

pub(crate) fn aas_loaded(aasworld: &mut AasWorld) -> c_int {
    aasworld.loaded
}

/// `aas_loaded` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_Loaded() -> c_int {
    aas_loaded(crate::be_aas_main::AASWORLD.get())
}

pub(crate) fn aas_initialized(aasworld: &mut AasWorld) -> c_int {
    aasworld.initialized
}

/// `aas_initialized` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_Initialized() -> c_int {
    aas_initialized(crate::be_aas_main::AASWORLD.get())
}

pub(crate) unsafe fn AAS_SetInitialized(aasworld: &mut AasWorld) {
    aasworld.initialized = qtrue;
    bprint!(PRT_MESSAGE, "AAS initialized.\n");
}

pub(crate) unsafe fn AAS_ContinueInit(aasworld: &mut AasWorld) {
    //if no AAS file loaded
    if aasworld.loaded == 0 {
        return;
    }
    //if AAS is already initialized
    if aasworld.initialized != 0 {
        return;
    }
    //initialize the routing
    AAS_InitRouting(aasworld);
    //at this point AAS is initialized
    AAS_SetInitialized(aasworld);
}

/// called at the start of every frame
pub(crate) unsafe fn aas_start_frame(time: f32, aasworld: &mut AasWorld) -> c_int {
    aasworld.time = time;
    //unlink all entities that were not updated last frame
    AAS_UnlinkInvalidEntities(aasworld);
    //invalidate the entities
    AAS_InvalidateEntities(aasworld);
    //initialize AAS
    AAS_ContinueInit(aasworld);
    //
    aasworld.frameroutingupdates = 0;
    //
    if bot_developer() != 0 {
        if LibVarGetValue(cs!("showcacheupdates")) != 0.0 {
            AAS_RoutingInfo(aasworld);
            LibVarSet(cs!("showcacheupdates"), cs!("0"));
        }
        if LibVarGetValue(cs!("showmemoryusage")) != 0.0 {
            PrintUsedMemorySize();
            LibVarSet(cs!("showmemoryusage"), cs!("0"));
        }
        if LibVarGetValue(cs!("memorydump")) != 0.0 {
            PrintMemoryLabels();
            LibVarSet(cs!("memorydump"), cs!("0"));
        }
    }
    //
    aasworld.numframes = aasworld.numframes.wrapping_add(1);
    BLERR_NOERROR
}

/// `aas_start_frame` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_StartFrame(time: f32) -> c_int {
    aas_start_frame(time, crate::be_aas_main::AASWORLD.get())
}

pub(crate) fn aas_time(aasworld: &mut AasWorld) -> f32 {
    aasworld.time
}

/// `aas_time` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_Time() -> f32 {
    aas_time(crate::be_aas_main::AASWORLD.get())
}

pub(crate) unsafe fn AAS_ProjectPointOntoVector(point: *mut f32, vStart: *mut f32, vEnd: *mut f32, vProj: *mut f32) {
    let mut pVec = [0f32; 3];
    let mut vec = [0f32; 3];

    VectorSubtract(point, vStart, pVec.as_mut_ptr());
    VectorSubtract(vEnd, vStart, vec.as_mut_ptr());
    VectorNormalize(vec.as_mut_ptr());
    // project onto the directional vector for this segment
    VectorMA(vStart, DotProduct(pVec.as_ptr(), vec.as_ptr()), vec.as_ptr(), vProj);
}

pub(crate) unsafe fn AAS_LoadFiles(mapname: *const c_char, aasworld: &mut AasWorld) -> c_int {
    let mut aasfile = [0 as c_char; MAX_PATH];

    strcpy_bounded(aasworld.mapname.as_mut_ptr(), mapname, aasworld.mapname.len());
    //NOTE: first reset the entity links into the AAS areas and BSP leaves
    // the AAS link heap and BSP link heap are reset after respectively the
    // AAS file and BSP file are loaded
    AAS_ResetEntityLinks(aasworld);
    // load bsp info
    AAS_LoadBSPFile(aasworld);

    //load the aas file
    com_sprintf!(aasfile.as_mut_ptr(), MAX_PATH as c_int, c"maps/%s.aas".as_ptr(), mapname);
    let errnum = AAS_LoadAASFile(aasfile.as_mut_ptr(), aasworld);
    if errnum != BLERR_NOERROR {
        return errnum;
    }

    bprint!(PRT_MESSAGE, "loaded %s\n", aasfile.as_ptr());
    strncpy(aasworld.filename.as_mut_ptr(), aasfile.as_ptr(), MAX_PATH);
    BLERR_NOERROR
}

/// called everytime a map changes
pub(crate) unsafe fn aas_load_map(mapname: *const c_char, aasworld: &mut AasWorld) -> c_int {
    //if no mapname is provided then the string indexes are updated
    if mapname.is_null() {
        return 0;
    }
    //
    aasworld.initialized = qfalse;
    //NOTE: free the routing caches before loading a new map because
    // to free the caches the old number of areas, number of clusters
    // and number of areas in a clusters must be available
    AAS_FreeRoutingCaches(aasworld);
    //load the map
    let errnum = AAS_LoadFiles(mapname, aasworld);
    if errnum != BLERR_NOERROR {
        aasworld.loaded = qfalse;
        return errnum;
    }
    //
    AAS_InitSettings(aasworld);
    //initialize the AAS link heap for the new map
    AAS_InitAASLinkHeap(aasworld);
    //initialize the AAS linked entities for the new map
    AAS_InitAASLinkedEntities(aasworld);
    //initialize the alternative routing
    AAS_InitAlternativeRouting(aasworld);
    //everything went ok
    0
}

/// `aas_load_map` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_LoadMap(mapname: *const c_char) -> c_int {
    aas_load_map(mapname, crate::be_aas_main::AASWORLD.get())
}

/// called when the library is first loaded
pub(crate) unsafe fn aas_setup(aasworld: &mut AasWorld) -> c_int {
    aasworld.maxclients = c_ftoi(LibVarValue(cs!("maxclients"), cs!("128")));
    aasworld.maxentities = c_ftoi(LibVarValue(cs!("maxentities"), cs!("1024")));
    //allocate memory for the entities
    aasworld.entities = zeroed_vec(aasworld.maxentities as i64 as usize);
    //invalidate all the entities
    AAS_InvalidateEntities(aasworld);
    aasworld.numframes = 0;
    BLERR_NOERROR
}

/// `aas_setup` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_Setup() -> c_int {
    aas_setup(crate::be_aas_main::AASWORLD.get())
}

pub(crate) unsafe fn aas_shutdown(aasworld: &mut AasWorld) {
    AAS_ShutdownAlternativeRouting(aasworld);
    //
    AAS_DumpBSPData(aasworld);
    //free routing caches
    AAS_FreeRoutingCaches(aasworld);
    //free aas link heap
    AAS_FreeAASLinkHeap(aasworld);
    //free aas linked entities
    AAS_FreeAASLinkedEntities(aasworld);
    //free the aas data
    AAS_DumpAASData(aasworld);
    //free the entities
    //clear the aasworld structure
    aasworld.clear_world();
    //aas has not been initialized
    aasworld.initialized = qfalse;
    //NOTE: as soon as a new .bsp file is loaded the .bsp file memory is
    // freed an reallocated, so there's no need to free that memory here
    //print shutdown
    bprint!(PRT_MESSAGE, "AAS shutdown.\n");
}

/// `aas_shutdown` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn AAS_Shutdown() {
    aas_shutdown(crate::be_aas_main::AASWORLD.get())
}
