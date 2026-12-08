//! be_aas_main.c: the AAS world (`aasworld`), its setup, per-frame update,
//! map loading and shutdown, and the config string indexes.
//!
//! Found in the C, and what the port does instead:
//! - `AAS_Error` formats with `vsprintf` into 1024 bytes and then hands the
//!   result to `botimport.Print` as the format; the port formats with
//!   `vsnprintf` (cutting a longer message) and prints it through "%s", so
//!   a '%' in the message is printed, not read as a conversion.
//! - `AAS_LoadFiles` copies the map name into the 64-byte `aasworld.mapname`
//!   with `strcpy`; the port cuts it at 63 characters.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int};

use crate::l_libvar::{LibVar, LibVarGetValue, LibVarSet, LibVarValue};
use crate::l_memory::{FreeMemory, GetClearedHunkMemory, GetMemory, PrintMemoryLabels, PrintUsedMemorySize};
use crate::shared::*;
use q3shared::{c_ftoi, VaList};

const MAX_MODELS: c_int = 256;
const MAX_PATH: usize = MAX_QPATH;

// defined in other botlib files
use crate::be_aas_bspq3::{AAS_DumpBSPData, AAS_LoadBSPFile};
use crate::be_aas_cluster::{AAS_InitClustering};
use crate::be_aas_entity::{AAS_InvalidateEntities, AAS_ResetEntityLinks, AAS_UnlinkInvalidEntities};
use crate::be_aas_file::{AAS_DumpAASData, AAS_LoadAASFile, AAS_WriteAASFile};
use crate::be_aas_move::{AAS_InitSettings};
use crate::be_aas_optimize::{AAS_Optimize};
use crate::be_aas_reach::{AAS_ContinueInitReachability, AAS_InitReachability};
use crate::be_aas_route::{AAS_FreeRoutingCaches, AAS_InitRouting, AAS_RoutingInfo, AAS_WriteRouteCache};
use crate::be_aas_routealt::{AAS_InitAlternativeRouting, AAS_ShutdownAlternativeRouting};
use crate::be_aas_sample::{AAS_FreeAASLinkHeap, AAS_FreeAASLinkedEntities, AAS_InitAASLinkHeap, AAS_InitAASLinkedEntities};

#[no_mangle]
pub static mut aasworld: aas_t = unsafe { std::mem::zeroed() };

#[no_mangle]
pub static mut saveroutingcache: *mut libvar_t = null_mut();

unsafe extern "C" fn aas_error_v(fmt: *const c_char, ap: VaList) {
    let mut str_ = [0 as c_char; 1024];
    vsnprintf(str_.as_mut_ptr(), str_.len(), fmt, ap);
    bprint!(PRT_FATAL, "%s", str_.as_ptr());
}
q3shared::variadic!(AAS_Error / 1 => aas_error_v);

#[no_mangle]
pub unsafe extern "C" fn AAS_StringFromIndex(
    indexname: *mut c_char,
    stringindex: *mut *mut c_char,
    numindexes: c_int,
    index: c_int,
) -> *mut c_char {
    if aasworld.indexessetup == 0 {
        bprint!(PRT_ERROR, "%s: index %d not setup\n", indexname, index);
        return cs!("");
    }
    if index < 0 || index >= numindexes {
        bprint!(PRT_ERROR, "%s: index %d out of range\n", indexname, index);
        return cs!("");
    }
    if (*stringindex.add(index as usize)).is_null() {
        if index != 0 {
            bprint!(PRT_ERROR, "%s: reference to unused index %d\n", indexname, index);
        }
        return cs!("");
    }
    *stringindex.add(index as usize)
}

#[no_mangle]
pub unsafe extern "C" fn AAS_IndexFromString(
    indexname: *mut c_char,
    stringindex: *mut *mut c_char,
    numindexes: c_int,
    string: *mut c_char,
) -> c_int {
    if aasworld.indexessetup == 0 {
        bprint!(PRT_ERROR, "%s: index not setup \"%s\"\n", indexname, string);
        return 0;
    }
    for i in 0..numindexes.max(0) {
        let s = *stringindex.add(i as usize);
        if s.is_null() {
            continue;
        }
        if Q_stricmp(s, string) == 0 {
            return i;
        }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn AAS_ModelFromIndex(index: c_int) -> *mut c_char {
    AAS_StringFromIndex(
        cs!("ModelFromIndex"),
        aasworld.configstrings.as_mut_ptr().add(CS_MODELS as usize),
        MAX_MODELS,
        index,
    )
}

#[no_mangle]
pub unsafe extern "C" fn AAS_IndexFromModel(modelname: *mut c_char) -> c_int {
    AAS_IndexFromString(
        cs!("IndexFromModel"),
        aasworld.configstrings.as_mut_ptr().add(CS_MODELS as usize),
        MAX_MODELS,
        modelname,
    )
}

#[no_mangle]
pub unsafe extern "C" fn AAS_UpdateStringIndexes(numconfigstrings: c_int, configstrings: *mut *mut c_char) {
    //set string pointers and copy the strings
    for i in 0..numconfigstrings.max(0) as usize {
        let s = *configstrings.add(i);
        if !s.is_null() {
            aasworld.configstrings[i] = GetMemory((strlen(s) + 1) as _) as *mut c_char;
            strcpy(aasworld.configstrings[i], s);
        }
    }
    aasworld.indexessetup = qtrue;
}

#[no_mangle]
pub unsafe extern "C" fn AAS_Loaded() -> c_int {
    aasworld.loaded
}

#[no_mangle]
pub unsafe extern "C" fn AAS_Initialized() -> c_int {
    aasworld.initialized
}

#[no_mangle]
pub unsafe extern "C" fn AAS_SetInitialized() {
    aasworld.initialized = qtrue;
    bprint!(PRT_MESSAGE, "AAS initialized.\n");
}

#[no_mangle]
pub unsafe extern "C" fn AAS_ContinueInit(time: f32) {
    //if no AAS file loaded
    if aasworld.loaded == 0 {
        return;
    }
    //if AAS is already initialized
    if aasworld.initialized != 0 {
        return;
    }
    //calculate reachability, if not finished return
    if AAS_ContinueInitReachability(time) != 0 {
        return;
    }
    //initialize clustering for the new map
    AAS_InitClustering();
    //if reachability has been calculated and an AAS file should be written
    //or there is a forced data optimization
    if aasworld.savefile != 0 || c_ftoi(LibVarGetValue(cs!("forcewrite"))) != 0 {
        //optimize the AAS data
        if c_ftoi(LibVarValue(cs!("aasoptimize"), cs!("0"))) != 0 {
            AAS_Optimize();
        }
        //save the AAS file
        if AAS_WriteAASFile(aasworld.filename.as_mut_ptr()) != 0 {
            bprint!(PRT_MESSAGE, "%s written succesfully\n", aasworld.filename.as_ptr());
        } else {
            bprint!(PRT_ERROR, "couldn't write %s\n", aasworld.filename.as_ptr());
        }
    }
    //initialize the routing
    AAS_InitRouting();
    //at this point AAS is initialized
    AAS_SetInitialized();
}

/// called at the start of every frame
#[no_mangle]
pub unsafe extern "C" fn AAS_StartFrame(time: f32) -> c_int {
    aasworld.time = time;
    //unlink all entities that were not updated last frame
    AAS_UnlinkInvalidEntities();
    //invalidate the entities
    AAS_InvalidateEntities();
    //initialize AAS
    AAS_ContinueInit(time);
    //
    aasworld.frameroutingupdates = 0;
    //
    if bot_developer != 0 {
        if LibVarGetValue(cs!("showcacheupdates")) != 0.0 {
            AAS_RoutingInfo();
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
    if (*saveroutingcache).value != 0.0 {
        AAS_WriteRouteCache();
        LibVarSet(cs!("saveroutingcache"), cs!("0"));
    }
    //
    aasworld.numframes = aasworld.numframes.wrapping_add(1);
    BLERR_NOERROR
}

#[no_mangle]
pub unsafe extern "C" fn AAS_Time() -> f32 {
    aasworld.time
}

#[no_mangle]
pub unsafe extern "C" fn AAS_ProjectPointOntoVector(point: *mut f32, vStart: *mut f32, vEnd: *mut f32, vProj: *mut f32) {
    let mut pVec = [0f32; 3];
    let mut vec = [0f32; 3];

    VectorSubtract(point, vStart, pVec.as_mut_ptr());
    VectorSubtract(vEnd, vStart, vec.as_mut_ptr());
    VectorNormalize(vec.as_mut_ptr());
    // project onto the directional vector for this segment
    VectorMA(vStart, DotProduct(pVec.as_ptr(), vec.as_ptr()), vec.as_ptr(), vProj);
}

#[no_mangle]
pub unsafe extern "C" fn AAS_LoadFiles(mapname: *const c_char) -> c_int {
    let mut aasfile = [0 as c_char; MAX_PATH];

    strcpy_bounded(aasworld.mapname.as_mut_ptr(), mapname, aasworld.mapname.len());
    //NOTE: first reset the entity links into the AAS areas and BSP leaves
    // the AAS link heap and BSP link heap are reset after respectively the
    // AAS file and BSP file are loaded
    AAS_ResetEntityLinks();
    // load bsp info
    AAS_LoadBSPFile();

    //load the aas file
    Com_sprintf(aasfile.as_mut_ptr(), MAX_PATH as c_int, c"maps/%s.aas".as_ptr(), mapname);
    let errnum = AAS_LoadAASFile(aasfile.as_mut_ptr());
    if errnum != BLERR_NOERROR {
        return errnum;
    }

    bprint!(PRT_MESSAGE, "loaded %s\n", aasfile.as_ptr());
    strncpy(aasworld.filename.as_mut_ptr(), aasfile.as_ptr(), MAX_PATH);
    BLERR_NOERROR
}

/// called everytime a map changes
#[no_mangle]
pub unsafe extern "C" fn AAS_LoadMap(mapname: *const c_char) -> c_int {
    //if no mapname is provided then the string indexes are updated
    if mapname.is_null() {
        return 0;
    }
    //
    aasworld.initialized = qfalse;
    //NOTE: free the routing caches before loading a new map because
    // to free the caches the old number of areas, number of clusters
    // and number of areas in a clusters must be available
    AAS_FreeRoutingCaches();
    //load the map
    let errnum = AAS_LoadFiles(mapname);
    if errnum != BLERR_NOERROR {
        aasworld.loaded = qfalse;
        return errnum;
    }
    //
    AAS_InitSettings();
    //initialize the AAS link heap for the new map
    AAS_InitAASLinkHeap();
    //initialize the AAS linked entities for the new map
    AAS_InitAASLinkedEntities();
    //initialize reachability for the new map
    AAS_InitReachability();
    //initialize the alternative routing
    AAS_InitAlternativeRouting();
    //everything went ok
    0
}

/// called when the library is first loaded
#[no_mangle]
pub unsafe extern "C" fn AAS_Setup() -> c_int {
    aasworld.maxclients = c_ftoi(LibVarValue(cs!("maxclients"), cs!("128")));
    aasworld.maxentities = c_ftoi(LibVarValue(cs!("maxentities"), cs!("1024")));
    // as soon as it's set to 1 the routing cache will be saved
    saveroutingcache = LibVar(cs!("saveroutingcache"), cs!("0"));
    //allocate memory for the entities
    if !aasworld.entities.is_null() {
        FreeMemory(aasworld.entities as _);
    }
    aasworld.entities = GetClearedHunkMemory(
        (aasworld.maxentities as i64 as u64).wrapping_mul(std::mem::size_of::<aas_entity_t>() as u64) as _,
    ) as *mut aas_entity_t;
    //invalidate all the entities
    AAS_InvalidateEntities();
    aasworld.numframes = 0;
    BLERR_NOERROR
}

#[no_mangle]
pub unsafe extern "C" fn AAS_Shutdown() {
    AAS_ShutdownAlternativeRouting();
    //
    AAS_DumpBSPData();
    //free routing caches
    AAS_FreeRoutingCaches();
    //free aas link heap
    AAS_FreeAASLinkHeap();
    //free aas linked entities
    AAS_FreeAASLinkedEntities();
    //free the aas data
    AAS_DumpAASData();
    //free the entities
    if !aasworld.entities.is_null() {
        FreeMemory(aasworld.entities as _);
    }
    //clear the aasworld structure
    memzero(addr_of_mut!(aasworld));
    //aas has not been initialized
    aasworld.initialized = qfalse;
    //NOTE: as soon as a new .bsp file is loaded the .bsp file memory is
    // freed an reallocated, so there's no need to free that memory here
    //print shutdown
    bprint!(PRT_MESSAGE, "AAS shutdown.\n");
}
