//! be_ai_goal.c: the goal AI: the item configuration (botfiles/items.c),
//! the level items found in the map's entities and among the live
//! entities, map locations and camp spots, per-bot goal states (goal stack,
//! goals to avoid), and the choice of long and nearby goals by fuzzy item
//! weights and travel times. Built as the engine builds it: RANDOMIZE (so
//! UNDECIDEDFUZZY) and DROPPEDWEIGHT on.
//!
//! Found in the C:
//! - `LoadItemConfig` copies the file name with `strncpy` into 64 bytes,
//!   unterminated for a longer name; the port cuts it at 63.
//! - `InitLevelItemHeap` with "max_levelitems" 0 or less writes before the
//!   heap; the port then leaves the heap empty.
//! - `BotChooseLTGItem`/`BotChooseNBGItem` add `droppedweight->value` for
//!   a dropped item, NULL until `BotSetupGoalAI`; the port adds nothing
//!   then. `BotInterbreedGoalFuzzyLogic` and `BotMutateGoalFuzzyLogic`
//!   use the goal states without checking them (NULL for a bad handle);
//!   the port returns.
//! - `BotGoalName` with a size of 0 or less writes before the buffer; the
//!   port copies nothing then.
//! - `LoadItemConfig` frees the source with `FreeMemory` (not
//!   `FreeSource`) after a missing class name, and frees the hunk config
//!   with `FreeMemory` (a no-op on hunk memory): kept.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, CStr};
use std::mem::{offset_of, size_of};

use crate::l_libvar::{LibVar, LibVarSet, LibVarString, LibVarValue};
use crate::l_memory::{FreeMemory, GetClearedHunkMemory, GetClearedMemory};
use crate::l_precomp::*;
use crate::l_script::StripDoubleQuotes;
use crate::l_struct::ReadStructure;
use crate::shared::*;
use q3shared::c_ftoi;
use q3shared::global::Global;

// defined in other botlib files
use crate::be_aas_bspq3::{
    AAS_FloatForBSPEpairKey, AAS_IntForBSPEpairKey, AAS_NextBSPEntity, AAS_PointContents, AAS_Trace,
    AAS_ValueForBSPEpairKey, AAS_VectorForBSPEpairKey,
};
use crate::be_aas_entity::{AAS_EntityInfo, AAS_EntityModelindex, AAS_EntityType, AAS_NextEntity};
use crate::be_aas_main::{AAS_Loaded, AAS_Time};
use crate::be_aas_move::AAS_DropToFloor;
use crate::be_aas_reach::{
    AAS_AreaJumpPad, AAS_AreaReachability, AAS_BestReachableArea, AAS_BestReachableFromJumpPadArea,
};
use crate::be_aas_route::AAS_AreaTravelTimeToGoalArea;
use crate::be_aas_sample::{AAS_PointAreaNum, AAS_PresenceTypeBoundingBox};
use crate::be_ai_move::BotReachabilityArea;
use crate::be_ai_weight::{
    EvolveWeightConfig, FindFuzzyWeight, FreeWeightConfig, FuzzyWeightUndecided, InterbreedWeightConfigs,
    ReadWeightConfig,
};

const MAX_CLIENTS: usize = 64;
const BOTFILESBASEFOLDER: *mut c_char = cs!("botfiles");

//minimum avoid goal time
const AVOID_MINIMUM_TIME: f32 = 10.0;
//default avoid goal time
const AVOID_DEFAULT_TIME: f32 = 30.0;
//avoid dropped goal time
const AVOID_DROPPED_TIME: f32 = 10.0;
//
const TRAVELTIME_SCALE: f64 = 0.01;
//item flags
const IFL_NOTFREE: c_int = 1; //not in free for all
const IFL_NOTTEAM: c_int = 2; //not in team play
const IFL_NOTSINGLE: c_int = 4; //not in single player
const IFL_NOTBOT: c_int = 8; //bot should never go for this
const IFL_ROAM: c_int = 16; //bot roam goal

// gametype_t (game specific)
const GT_SINGLE_PLAYER: c_int = 2;
const GT_TEAM: c_int = 3;

// surfaceflags.h
const CONTENTS_SOLID: c_int = 1;
const CONTENTS_WATER: c_int = 32;
const CONTENTS_PLAYERCLIP: c_int = 0x10000;

//NOTE: enum entityType_t in bg_public.h
const ET_ITEM: c_int = 2;

const fn fd(name: &'static CStr, offset: usize, type_: c_int, maxarray: c_int) -> fielddef_t {
    fielddef_t {
        name: name.as_ptr() as *mut c_char,
        offset: offset as c_int,
        type_,
        maxarray,
        floatmin: 0.0,
        floatmax: 0.0,
        substruct: null_mut(),
    }
}

// The field tables are Globals only for their address (structdef_t points
// to its fields): ReadStructure reads them, nothing writes them.
pub(crate) static iteminfo_fields: Global<[fielddef_t; 9]> = Global::new([
    fd(c"name", offset_of!(iteminfo_t, name), FT_STRING, 0),
    fd(c"model", offset_of!(iteminfo_t, model), FT_STRING, 0),
    fd(c"modelindex", offset_of!(iteminfo_t, modelindex), FT_INT, 0),
    fd(c"type", offset_of!(iteminfo_t, type_), FT_INT, 0),
    fd(c"index", offset_of!(iteminfo_t, index), FT_INT, 0),
    fd(c"respawntime", offset_of!(iteminfo_t, respawntime), FT_FLOAT, 0),
    fd(c"mins", offset_of!(iteminfo_t, mins), FT_FLOAT | FT_ARRAY, 3),
    fd(c"maxs", offset_of!(iteminfo_t, maxs), FT_FLOAT | FT_ARRAY, 3),
    fielddef_t {
        name: null_mut(),
        offset: 0,
        type_: 0,
        maxarray: 0,
        floatmin: 0.0,
        floatmax: 0.0,
        substruct: null_mut(),
    },
]);

pub(crate) static iteminfo_struct: Global<structdef_t> = Global::new(structdef_t {
    size: size_of::<iteminfo_t>() as c_int,
    fields: iteminfo_fields.as_ptr() as *mut fielddef_t,
});

/// be_ai_goal.c's globals: the subsystem's state, taken from
/// [`GOALAI`] by its entry points and passed down as the last parameter.
pub struct GoalState {
    pub botgoalstates: [*mut bot_goalstate_t; MAX_CLIENTS + 1],
    /// item configuration
    pub itemconfig: *mut itemconfig_t,
    /// level items
    pub levelitemheap: *mut levelitem_t,
    pub freelevelitems: *mut levelitem_t,
    pub levelitems: *mut levelitem_t,
    pub numlevelitems: c_int,
    /// map locations
    pub maplocations: *mut maplocation_t,
    /// camp spots
    pub campspots: *mut campspot_t,
    /// the game type
    pub g_gametype: c_int,
    /// additional dropped item weight
    pub droppedweight: *mut libvar_t,
}

impl GoalState {
    pub const fn new() -> Self {
        GoalState {
            botgoalstates: [null_mut(); MAX_CLIENTS + 1],
            itemconfig: null_mut(),
            levelitemheap: null_mut(),
            freelevelitems: null_mut(),
            levelitems: null_mut(),
            numlevelitems: 0,
            maplocations: null_mut(),
            campspots: null_mut(),
            g_gametype: 0,
            droppedweight: null_mut(),
        }
    }
}

pub static GOALAI: q3shared::global::Global<GoalState> = q3shared::global::Global::new(GoalState::new());

pub(crate) unsafe fn BotGoalStateFromHandle(handle: c_int, goalai: &mut GoalState) -> *mut bot_goalstate_t {
    if handle <= 0 || handle > MAX_CLIENTS as c_int {
        bprint!(PRT_FATAL, "goal state handle %d out of range\n", handle);
        return null_mut();
    }
    if goalai.botgoalstates[handle as usize].is_null() {
        bprint!(PRT_FATAL, "invalid goal state %d\n", handle);
        return null_mut();
    }
    goalai.botgoalstates[handle as usize]
}

pub(crate) unsafe fn bot_interbreed_goal_fuzzy_logic(
    parent1: c_int,
    parent2: c_int,
    child: c_int,
    goalai: &mut GoalState,
) {
    let p1 = BotGoalStateFromHandle(parent1, goalai);
    let p2 = BotGoalStateFromHandle(parent2, goalai);
    let c = BotGoalStateFromHandle(child, goalai);
    // unchecked in the C (module doc)
    if p1.is_null() || p2.is_null() || c.is_null() {
        return;
    }

    InterbreedWeightConfigs((*p1).itemweightconfig, (*p2).itemweightconfig, (*c).itemweightconfig);
}

/// `bot_interbreed_goal_fuzzy_logic` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotInterbreedGoalFuzzyLogic(parent1: c_int, parent2: c_int, child: c_int) {
    bot_interbreed_goal_fuzzy_logic(parent1, parent2, child, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_save_goal_fuzzy_logic(goalstate: c_int, _filename: *mut c_char, goalai: &mut GoalState) {
    let _gs = BotGoalStateFromHandle(goalstate, goalai);

    //WriteWeightConfig(filename, gs->itemweightconfig);
}

/// `bot_save_goal_fuzzy_logic` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotSaveGoalFuzzyLogic(goalstate: c_int, _filename: *mut c_char) {
    bot_save_goal_fuzzy_logic(goalstate, _filename, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_mutate_goal_fuzzy_logic(goalstate: c_int, _range: f32, goalai: &mut GoalState) {
    let gs = BotGoalStateFromHandle(goalstate, goalai);
    // unchecked in the C (module doc)
    if gs.is_null() {
        return;
    }

    EvolveWeightConfig((*gs).itemweightconfig);
}

/// `bot_mutate_goal_fuzzy_logic` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotMutateGoalFuzzyLogic(goalstate: c_int, _range: f32) {
    bot_mutate_goal_fuzzy_logic(goalstate, _range, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn LoadItemConfig(filename: *mut c_char) -> *mut itemconfig_t {
    let mut token: token_t = std::mem::zeroed();
    let mut path = [0 as c_char; MAX_PATH as usize];

    let mut max_iteminfo = c_ftoi(LibVarValue(cs!("max_iteminfo"), cs!("256")));
    if max_iteminfo < 0 {
        bprint!(PRT_ERROR, "max_iteminfo = %d\n", max_iteminfo);
        max_iteminfo = 256;
        LibVarSet(cs!("max_iteminfo"), cs!("256"));
    }

    strncpy(path.as_mut_ptr(), filename, MAX_PATH as usize);
    // a longer name: unterminated in the C (module doc)
    path[MAX_PATH as usize - 1] = 0;
    let path = path.as_mut_ptr();
    PC_SetBaseFolder(BOTFILESBASEFOLDER);
    let source = LoadSourceFile(path);
    if source.is_null() {
        bprint!(PRT_ERROR, "counldn't load %s\n", path);
        return null_mut();
    }
    //initialize item config
    let ic = GetClearedHunkMemory((size_of::<itemconfig_t>() + max_iteminfo as usize * size_of::<iteminfo_t>()) as _)
        as *mut itemconfig_t;
    (*ic).iteminfo = (ic as *mut u8).add(size_of::<itemconfig_t>()) as *mut iteminfo_t;
    (*ic).numiteminfo = 0;
    //parse the item config file
    while PC_ReadToken(source, &mut token) != 0 {
        if strcmp(token.string.as_ptr(), c"iteminfo".as_ptr()) == 0 {
            if (*ic).numiteminfo >= max_iteminfo {
                SourceError!(source, c"more than %d item info defined\n".as_ptr(), max_iteminfo);
                FreeMemory(ic as _);
                FreeSource(source);
                return null_mut();
            }
            let ii = (*ic).iteminfo.add((*ic).numiteminfo as usize);
            memzero(ii);
            if PC_ExpectTokenType(source, TT_STRING, 0, &mut token) == 0 {
                FreeMemory(ic as _);
                FreeMemory(source as _);
                return null_mut();
            }
            StripDoubleQuotes(token.string.as_mut_ptr());
            strncpy((*ii).classname.as_mut_ptr(), token.string.as_ptr(), (*ii).classname.len() - 1);
            if ReadStructure(source, iteminfo_struct.as_ptr(), ii as *mut c_char) == 0 {
                FreeMemory(ic as _);
                FreeSource(source);
                return null_mut();
            }
            (*ii).number = (*ic).numiteminfo;
            (*ic).numiteminfo += 1;
        } else {
            SourceError!(source, c"unknown definition %s\n".as_ptr(), token.string.as_ptr());
            FreeMemory(ic as _);
            FreeSource(source);
            return null_mut();
        }
    }
    FreeSource(source);
    //
    if (*ic).numiteminfo == 0 {
        bprint!(PRT_WARNING, "no item info loaded\n");
    }
    bprint!(PRT_MESSAGE, "loaded %s\n", path);
    ic
}

pub(crate) unsafe fn ItemWeightIndex(iwc: *mut weightconfig_t, ic: *mut itemconfig_t) -> *mut c_int {
    //initialize item weight index
    let index =
        GetClearedMemory((size_of::<c_int>() as u64).wrapping_mul((*ic).numiteminfo as i64 as u64) as _) as *mut c_int;

    for i in 0..(*ic).numiteminfo.max(0) {
        let ii = (*ic).iteminfo.add(i as usize);
        *index.add(i as usize) = FindFuzzyWeight(iwc, (*ii).classname.as_mut_ptr());
        if *index.add(i as usize) < 0 {
            Log_Write!(c"item info %d \"%s\" has no fuzzy weight\r\n".as_ptr(), i, (*ii).classname.as_ptr());
        }
    }
    index
}

pub(crate) unsafe fn InitLevelItemHeap(goalai: &mut GoalState) {
    if !goalai.levelitemheap.is_null() {
        FreeMemory(goalai.levelitemheap as _);
    }

    let max_levelitems = c_ftoi(LibVarValue(cs!("max_levelitems"), cs!("256")));
    goalai.levelitemheap =
        GetClearedMemory((max_levelitems as i64 as u64).wrapping_mul(size_of::<levelitem_t>() as u64) as _)
            as *mut levelitem_t;

    // 0 or less: the C writes before the heap (module doc)
    if max_levelitems <= 0 {
        goalai.freelevelitems = null_mut();
        return;
    }
    for i in 0..(max_levelitems - 1) as usize {
        (*goalai.levelitemheap.add(i)).next = goalai.levelitemheap.add(i + 1);
    }
    (*goalai.levelitemheap.add(max_levelitems as usize - 1)).next = null_mut();
    //
    goalai.freelevelitems = goalai.levelitemheap;
}

pub(crate) unsafe fn AllocLevelItem(goalai: &mut GoalState) -> *mut levelitem_t {
    let li = goalai.freelevelitems;
    if li.is_null() {
        bprint!(PRT_FATAL, "out of level items\n");
        return null_mut();
    }
    //
    goalai.freelevelitems = (*goalai.freelevelitems).next;
    memzero(li);
    li
}

pub(crate) unsafe fn FreeLevelItem(li: *mut levelitem_t, goalai: &mut GoalState) {
    (*li).next = goalai.freelevelitems;
    goalai.freelevelitems = li;
}

pub(crate) unsafe fn AddLevelItemToList(li: *mut levelitem_t, goalai: &mut GoalState) {
    if !goalai.levelitems.is_null() {
        (*goalai.levelitems).prev = li;
    }
    (*li).prev = null_mut();
    (*li).next = goalai.levelitems;
    goalai.levelitems = li;
}

pub(crate) unsafe fn RemoveLevelItemFromList(li: *mut levelitem_t, goalai: &mut GoalState) {
    if !(*li).prev.is_null() {
        (*(*li).prev).next = (*li).next;
    } else {
        goalai.levelitems = (*li).next;
    }
    if !(*li).next.is_null() {
        (*(*li).next).prev = (*li).prev;
    }
}

pub(crate) unsafe fn BotFreeInfoEntities(goalai: &mut GoalState) {
    let mut ml = goalai.maplocations;
    while !ml.is_null() {
        let nextml = (*ml).next;
        FreeMemory(ml as _);
        ml = nextml;
    }
    goalai.maplocations = null_mut();
    let mut cs = goalai.campspots;
    while !cs.is_null() {
        let nextcs = (*cs).next;
        FreeMemory(cs as _);
        cs = nextcs;
    }
    goalai.campspots = null_mut();
}

pub(crate) unsafe fn BotInitInfoEntities(goalai: &mut GoalState) {
    let mut classname = [0 as c_char; MAX_EPAIRKEY as usize];

    BotFreeInfoEntities(goalai);
    //
    let mut numlocations = 0;
    let mut numcampspots = 0;
    let mut ent = AAS_NextBSPEntity(0);
    while ent != 0 {
        if AAS_ValueForBSPEpairKey(ent, cs!("classname"), classname.as_mut_ptr(), MAX_EPAIRKEY) == 0 {
            ent = AAS_NextBSPEntity(ent);
            continue;
        }

        //map locations
        if strcmp(classname.as_ptr(), c"target_location".as_ptr()) == 0 {
            let ml = GetClearedMemory(size_of::<maplocation_t>() as _) as *mut maplocation_t;
            AAS_VectorForBSPEpairKey(ent, cs!("origin"), (*ml).origin.as_mut_ptr());
            AAS_ValueForBSPEpairKey(ent, cs!("message"), (*ml).name.as_mut_ptr(), (*ml).name.len() as c_int);
            (*ml).areanum = AAS_PointAreaNum((*ml).origin.as_mut_ptr());
            (*ml).next = goalai.maplocations;
            goalai.maplocations = ml;
            numlocations += 1;
        }
        //camp spots
        else if strcmp(classname.as_ptr(), c"info_camp".as_ptr()) == 0 {
            let cs = GetClearedMemory(size_of::<campspot_t>() as _) as *mut campspot_t;
            AAS_VectorForBSPEpairKey(ent, cs!("origin"), (*cs).origin.as_mut_ptr());
            //cs->origin[2] += 16;
            AAS_ValueForBSPEpairKey(ent, cs!("message"), (*cs).name.as_mut_ptr(), (*cs).name.len() as c_int);
            AAS_FloatForBSPEpairKey(ent, cs!("range"), &mut (*cs).range);
            AAS_FloatForBSPEpairKey(ent, cs!("weight"), &mut (*cs).weight);
            AAS_FloatForBSPEpairKey(ent, cs!("wait"), &mut (*cs).wait);
            AAS_FloatForBSPEpairKey(ent, cs!("random"), &mut (*cs).random);
            (*cs).areanum = AAS_PointAreaNum((*cs).origin.as_mut_ptr());
            if (*cs).areanum == 0 {
                bprint!(
                    PRT_MESSAGE,
                    "camp spot at %1.1f %1.1f %1.1f in solid\n",
                    (*cs).origin[0] as f64,
                    (*cs).origin[1] as f64,
                    (*cs).origin[2] as f64
                );
                FreeMemory(cs as _);
                ent = AAS_NextBSPEntity(ent);
                continue;
            }
            (*cs).next = goalai.campspots;
            goalai.campspots = cs;
            //AAS_DrawPermanentCross(cs->origin, 4, LINECOLOR_YELLOW);
            numcampspots += 1;
        }
        ent = AAS_NextBSPEntity(ent);
    }
    if bot_developer() != 0 {
        bprint!(PRT_MESSAGE, "%d map locations\n", numlocations as c_int);
        bprint!(PRT_MESSAGE, "%d camp spots\n", numcampspots as c_int);
    }
}

pub(crate) unsafe fn bot_init_level_items(goalai: &mut GoalState) {
    let mut spawnflags: c_int;
    let mut value: c_int = 0;
    let mut classname = [0 as c_char; MAX_EPAIRKEY as usize];
    let mut origin: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut goalareanum: c_int;

    //initialize the map locations and camp spots
    BotInitInfoEntities(goalai);

    //initialize the level item heap
    InitLevelItemHeap(goalai);
    goalai.levelitems = null_mut();
    goalai.numlevelitems = 0;
    //
    let ic = goalai.itemconfig;
    if ic.is_null() {
        return;
    }

    //if there's no AAS file loaded
    if AAS_Loaded() == 0 {
        return;
    }

    //update the modelindexes of the item info
    for i in 0..(*ic).numiteminfo {
        let ii = (*ic).iteminfo.add(i as usize);
        //ic->iteminfo[i].modelindex = AAS_IndexFromModel(ic->iteminfo[i].model);
        if (*ii).modelindex == 0 {
            Log_Write!(c"item %s has modelindex 0".as_ptr(), (*ii).classname.as_ptr());
        }
    }

    let mut ent = AAS_NextBSPEntity(0);
    while ent != 0 {
        let this = ent;
        ent = AAS_NextBSPEntity(ent);
        if AAS_ValueForBSPEpairKey(this, cs!("classname"), classname.as_mut_ptr(), MAX_EPAIRKEY) == 0 {
            continue;
        }
        //
        spawnflags = 0;
        AAS_IntForBSPEpairKey(this, cs!("spawnflags"), &mut spawnflags);
        //
        let mut i = 0;
        while i < (*ic).numiteminfo {
            if strcmp(classname.as_ptr(), (*(*ic).iteminfo.add(i as usize)).classname.as_ptr()) == 0 {
                break;
            }
            i += 1;
        }
        if i >= (*ic).numiteminfo {
            Log_Write!(c"entity %s unknown item\r\n".as_ptr(), classname.as_ptr());
            continue;
        }
        let ii = (*ic).iteminfo.add(i as usize);
        //get the origin of the item
        if AAS_VectorForBSPEpairKey(this, cs!("origin"), origin.as_mut_ptr()) == 0 {
            bprint!(PRT_ERROR, "item %s without origin\n", classname.as_ptr());
            continue;
        }
        //
        goalareanum = 0;
        //if it is a floating item
        if spawnflags & 1 != 0 {
            //if the item is not floating in water
            if AAS_PointContents(origin.as_mut_ptr()) & CONTENTS_WATER == 0 {
                VectorCopy(origin.as_ptr(), end.as_mut_ptr());
                end[2] -= 32.0;
                let trace = AAS_Trace(
                    origin.as_mut_ptr(),
                    (*ii).mins.as_mut_ptr(),
                    (*ii).maxs.as_mut_ptr(),
                    end.as_mut_ptr(),
                    -1,
                    CONTENTS_SOLID | CONTENTS_PLAYERCLIP,
                );
                //if the item not near the ground
                if trace.fraction >= 1.0 {
                    //if the item is not reachable from a jumppad
                    goalareanum = AAS_BestReachableFromJumpPadArea(
                        origin.as_mut_ptr(),
                        (*ii).mins.as_mut_ptr(),
                        (*ii).maxs.as_mut_ptr(),
                    );
                    Log_Write!(
                        c"item %s reachable from jumppad area %d\r\n".as_ptr(),
                        (*ii).classname.as_ptr(),
                        goalareanum
                    );
                    //botimport.Print(PRT_MESSAGE, "item %s reachable from jumppad area %d\r\n", ic->iteminfo[i].classname, goalareanum);
                    if goalareanum == 0 {
                        continue;
                    }
                }
            }
        }

        let li = AllocLevelItem(goalai);
        if li.is_null() {
            return;
        }
        //
        goalai.numlevelitems += 1;
        (*li).number = goalai.numlevelitems;
        (*li).timeout = 0.0;
        (*li).entitynum = 0;
        //
        (*li).flags = 0;
        AAS_IntForBSPEpairKey(this, cs!("notfree"), &mut value);
        if value != 0 {
            (*li).flags |= IFL_NOTFREE;
        }
        AAS_IntForBSPEpairKey(this, cs!("notteam"), &mut value);
        if value != 0 {
            (*li).flags |= IFL_NOTTEAM;
        }
        AAS_IntForBSPEpairKey(this, cs!("notsingle"), &mut value);
        if value != 0 {
            (*li).flags |= IFL_NOTSINGLE;
        }
        AAS_IntForBSPEpairKey(this, cs!("notbot"), &mut value);
        if value != 0 {
            (*li).flags |= IFL_NOTBOT;
        }
        if strcmp(classname.as_ptr(), c"item_botroam".as_ptr()) == 0 {
            (*li).flags |= IFL_ROAM;
            AAS_FloatForBSPEpairKey(this, cs!("weight"), &mut (*li).weight);
        }
        //if not a stationary item
        if spawnflags & 1 == 0
            && AAS_DropToFloor(origin.as_mut_ptr(), (*ii).mins.as_mut_ptr(), (*ii).maxs.as_mut_ptr()) == 0
        {
            bprint!(
                PRT_MESSAGE,
                "%s in solid at (%1.1f %1.1f %1.1f)\n",
                classname.as_ptr(),
                origin[0] as f64,
                origin[1] as f64,
                origin[2] as f64
            );
        }
        //item info of the level item
        (*li).iteminfo = i;
        //origin of the item
        VectorCopy(origin.as_ptr(), (*li).origin.as_mut_ptr());
        //
        if goalareanum != 0 {
            (*li).goalareanum = goalareanum;
            VectorCopy(origin.as_ptr(), (*li).goalorigin.as_mut_ptr());
        } else {
            //get the item goal area and goal origin
            (*li).goalareanum = AAS_BestReachableArea(
                origin.as_mut_ptr(),
                (*ii).mins.as_mut_ptr(),
                (*ii).maxs.as_mut_ptr(),
                (*li).goalorigin.as_mut_ptr(),
            );
            if (*li).goalareanum == 0 {
                bprint!(
                    PRT_MESSAGE,
                    "%s not reachable for bots at (%1.1f %1.1f %1.1f)\n",
                    classname.as_ptr(),
                    origin[0] as f64,
                    origin[1] as f64,
                    origin[2] as f64
                );
            }
        }
        //
        AddLevelItemToList(li, goalai);
    }
    bprint!(PRT_MESSAGE, "found %d level items\n", goalai.numlevelitems);
}

/// `bot_init_level_items` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotInitLevelItems() {
    bot_init_level_items(crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_goal_name(number: c_int, name: *mut c_char, size: c_int, goalai: &mut GoalState) {
    if goalai.itemconfig.is_null() {
        return;
    }
    //
    let mut li = goalai.levelitems;
    while !li.is_null() {
        if (*li).number == number {
            // a size of 0 or less: the C writes before the buffer (module doc)
            if size > 0 {
                strncpy(
                    name,
                    (*(*goalai.itemconfig).iteminfo.offset((*li).iteminfo as isize)).name.as_ptr(),
                    (size - 1) as usize,
                );
                *name.offset((size - 1) as isize) = 0;
            }
            return;
        }
        li = (*li).next;
    }
    *name = 0;
}

/// `bot_goal_name` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotGoalName(number: c_int, name: *mut c_char, size: c_int) {
    bot_goal_name(number, name, size, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_reset_avoid_goals(goalstate: c_int, goalai: &mut GoalState) {
    let gs = BotGoalStateFromHandle(goalstate, goalai);
    if gs.is_null() {
        return;
    }
    (*gs).avoidgoals = [0; MAX_AVOIDGOALS as usize];
    (*gs).avoidgoaltimes = [0.0; MAX_AVOIDGOALS as usize];
}

/// `bot_reset_avoid_goals` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotResetAvoidGoals(goalstate: c_int) {
    bot_reset_avoid_goals(goalstate, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_dump_avoid_goals(goalstate: c_int, goalai: &mut GoalState) {
    let mut name = [0 as c_char; 32];

    let gs = BotGoalStateFromHandle(goalstate, goalai);
    if gs.is_null() {
        return;
    }
    for i in 0..MAX_AVOIDGOALS as usize {
        if (*gs).avoidgoaltimes[i] >= AAS_Time() {
            bot_goal_name((*gs).avoidgoals[i], name.as_mut_ptr(), 32, goalai);
            Log_Write!(
                c"avoid goal %s, number %d for %f seconds".as_ptr(),
                name.as_ptr(),
                (*gs).avoidgoals[i],
                ((*gs).avoidgoaltimes[i] - AAS_Time()) as f64,
            );
        }
    }
}

/// `bot_dump_avoid_goals` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotDumpAvoidGoals(goalstate: c_int) {
    bot_dump_avoid_goals(goalstate, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn BotAddToAvoidGoals(gs: *mut bot_goalstate_t, number: c_int, avoidtime: f32) {
    for i in 0..MAX_AVOIDGOALS as usize {
        //if the avoid goal is already stored
        if (*gs).avoidgoals[i] == number {
            (*gs).avoidgoals[i] = number;
            (*gs).avoidgoaltimes[i] = AAS_Time() + avoidtime;
            return;
        }
    }

    for i in 0..MAX_AVOIDGOALS as usize {
        //if this avoid goal has expired
        if (*gs).avoidgoaltimes[i] < AAS_Time() {
            (*gs).avoidgoals[i] = number;
            (*gs).avoidgoaltimes[i] = AAS_Time() + avoidtime;
            return;
        }
    }
}

pub(crate) unsafe fn bot_remove_from_avoid_goals(goalstate: c_int, number: c_int, goalai: &mut GoalState) {
    let gs = BotGoalStateFromHandle(goalstate, goalai);
    if gs.is_null() {
        return;
    }
    //don't use the goals the bot wants to avoid
    for i in 0..MAX_AVOIDGOALS as usize {
        if (*gs).avoidgoals[i] == number && (*gs).avoidgoaltimes[i] >= AAS_Time() {
            (*gs).avoidgoaltimes[i] = 0.0;
            return;
        }
    }
}

/// `bot_remove_from_avoid_goals` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotRemoveFromAvoidGoals(goalstate: c_int, number: c_int) {
    bot_remove_from_avoid_goals(goalstate, number, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_avoid_goal_time(goalstate: c_int, number: c_int, goalai: &mut GoalState) -> f32 {
    let gs = BotGoalStateFromHandle(goalstate, goalai);
    if gs.is_null() {
        return 0.0;
    }
    //don't use the goals the bot wants to avoid
    for i in 0..MAX_AVOIDGOALS as usize {
        if (*gs).avoidgoals[i] == number && (*gs).avoidgoaltimes[i] >= AAS_Time() {
            return (*gs).avoidgoaltimes[i] - AAS_Time();
        }
    }
    0.0
}

/// `bot_avoid_goal_time` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotAvoidGoalTime(goalstate: c_int, number: c_int) -> f32 {
    bot_avoid_goal_time(goalstate, number, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_set_avoid_goal_time(
    goalstate: c_int,
    number: c_int,
    mut avoidtime: f32,
    goalai: &mut GoalState,
) {
    let gs = BotGoalStateFromHandle(goalstate, goalai);
    if gs.is_null() {
        return;
    }
    if avoidtime < 0.0 {
        if goalai.itemconfig.is_null() {
            return;
        }
        //
        let mut li = goalai.levelitems;
        while !li.is_null() {
            if (*li).number == number {
                avoidtime = (*(*goalai.itemconfig).iteminfo.offset((*li).iteminfo as isize)).respawntime;
                if avoidtime == 0.0 {
                    avoidtime = AVOID_DEFAULT_TIME;
                }
                if avoidtime < AVOID_MINIMUM_TIME {
                    avoidtime = AVOID_MINIMUM_TIME;
                }
                BotAddToAvoidGoals(gs, number, avoidtime);
                return;
            }
            li = (*li).next;
        }
    } else {
        BotAddToAvoidGoals(gs, number, avoidtime);
    }
}

/// `bot_set_avoid_goal_time` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotSetAvoidGoalTime(goalstate: c_int, number: c_int, avoidtime: f32) {
    bot_set_avoid_goal_time(goalstate, number, avoidtime, crate::be_ai_goal::GOALAI.get())
}

/// The game type's item flag filter, as each goal search writes it.
#[inline]
unsafe fn skip_for_gametype(li: *mut levelitem_t, goalai: &mut GoalState) -> bool {
    if goalai.g_gametype == GT_SINGLE_PLAYER {
        (*li).flags & IFL_NOTSINGLE != 0
    } else if goalai.g_gametype >= GT_TEAM {
        (*li).flags & IFL_NOTTEAM != 0
    } else {
        (*li).flags & IFL_NOTFREE != 0
    }
}

pub(crate) unsafe fn bot_get_level_item_goal(
    index: c_int,
    name: *mut c_char,
    goal: *mut bot_goal_t,
    goalai: &mut GoalState,
) -> c_int {
    if goalai.itemconfig.is_null() {
        return -1;
    }
    let mut li = goalai.levelitems;
    if index >= 0 {
        while !li.is_null() {
            if (*li).number == index {
                li = (*li).next;
                break;
            }
            li = (*li).next;
        }
    }
    while !li.is_null() {
        let cur = li;
        li = (*li).next;
        //
        if skip_for_gametype(cur, goalai) {
            continue;
        }
        if (*cur).flags & IFL_NOTBOT != 0 {
            continue;
        }
        //
        let ii = (*goalai.itemconfig).iteminfo.offset((*cur).iteminfo as isize);
        if Q_stricmp(name, (*ii).name.as_ptr()) == 0 {
            (*goal).areanum = (*cur).goalareanum;
            VectorCopy((*cur).goalorigin.as_ptr(), (*goal).origin.as_mut_ptr());
            (*goal).entitynum = (*cur).entitynum;
            VectorCopy((*ii).mins.as_ptr(), (*goal).mins.as_mut_ptr());
            VectorCopy((*ii).maxs.as_ptr(), (*goal).maxs.as_mut_ptr());
            (*goal).number = (*cur).number;
            (*goal).flags = GFL_ITEM;
            if (*cur).timeout != 0.0 {
                (*goal).flags |= GFL_DROPPED;
            }
            //botimport.Print(PRT_MESSAGE, "found li %s\n", itemconfig->iteminfo[li->iteminfo].name);
            return (*cur).number;
        }
    }
    -1
}

/// `bot_get_level_item_goal` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotGetLevelItemGoal(index: c_int, name: *mut c_char, goal: *mut bot_goal_t) -> c_int {
    bot_get_level_item_goal(index, name, goal, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_get_map_location_goal(
    name: *mut c_char,
    goal: *mut bot_goal_t,
    goalai: &mut GoalState,
) -> c_int {
    let mins: vec3_t = [-8.0, -8.0, -8.0];
    let maxs: vec3_t = [8.0, 8.0, 8.0];

    let mut ml = goalai.maplocations;
    while !ml.is_null() {
        if Q_stricmp((*ml).name.as_ptr(), name) == 0 {
            (*goal).areanum = (*ml).areanum;
            VectorCopy((*ml).origin.as_ptr(), (*goal).origin.as_mut_ptr());
            (*goal).entitynum = 0;
            VectorCopy(mins.as_ptr(), (*goal).mins.as_mut_ptr());
            VectorCopy(maxs.as_ptr(), (*goal).maxs.as_mut_ptr());
            return qtrue;
        }
        ml = (*ml).next;
    }
    qfalse
}

/// `bot_get_map_location_goal` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotGetMapLocationGoal(name: *mut c_char, goal: *mut bot_goal_t) -> c_int {
    bot_get_map_location_goal(name, goal, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_get_next_camp_spot_goal(
    mut num: c_int,
    goal: *mut bot_goal_t,
    goalai: &mut GoalState,
) -> c_int {
    let mins: vec3_t = [-8.0, -8.0, -8.0];
    let maxs: vec3_t = [8.0, 8.0, 8.0];

    if num < 0 {
        num = 0;
    }
    let mut i = num;
    let mut cs = goalai.campspots;
    while !cs.is_null() {
        i -= 1;
        if i < 0 {
            (*goal).areanum = (*cs).areanum;
            VectorCopy((*cs).origin.as_ptr(), (*goal).origin.as_mut_ptr());
            (*goal).entitynum = 0;
            VectorCopy(mins.as_ptr(), (*goal).mins.as_mut_ptr());
            VectorCopy(maxs.as_ptr(), (*goal).maxs.as_mut_ptr());
            return num.wrapping_add(1);
        }
        cs = (*cs).next;
    }
    0
}

/// `bot_get_next_camp_spot_goal` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotGetNextCampSpotGoal(num: c_int, goal: *mut bot_goal_t) -> c_int {
    bot_get_next_camp_spot_goal(num, goal, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_update_entity_items(goalai: &mut GoalState) {
    let mut dir: vec3_t = [0.0; 3];
    let mut entinfo: aas_entityinfo_t = std::mem::zeroed();

    //timeout current entity items if necessary
    let mut li = goalai.levelitems;
    while !li.is_null() {
        let nextli = (*li).next;
        //if it is a item that will time out
        //timeout the item
        if (*li).timeout != 0.0 && (*li).timeout < AAS_Time() {
            RemoveLevelItemFromList(li, goalai);
            FreeLevelItem(li, goalai);
        }
        li = nextli;
    }
    //find new entity items
    let ic = goalai.itemconfig;
    if goalai.itemconfig.is_null() {
        return;
    }
    //
    let mut ent = AAS_NextEntity(0);
    while ent != 0 {
        let this = ent;
        ent = AAS_NextEntity(ent);
        if AAS_EntityType(this) != ET_ITEM {
            continue;
        }
        //get the model index of the entity
        let modelindex = AAS_EntityModelindex(this);
        //
        if modelindex == 0 {
            continue;
        }
        //get info about the entity
        AAS_EntityInfo(this, &mut entinfo);
        //FIXME: don't do this
        //skip all floating items for now
        //if (entinfo.groundent != ENTITYNUM_WORLD) continue;
        //if the entity is still moving
        if entinfo.origin[0] != entinfo.lastvisorigin[0]
            || entinfo.origin[1] != entinfo.lastvisorigin[1]
            || entinfo.origin[2] != entinfo.lastvisorigin[2]
        {
            continue;
        }
        //check if the entity is already stored as a level item
        li = goalai.levelitems;
        while !li.is_null() {
            //if the level item is linked to an entity
            if (*li).entitynum != 0 && (*li).entitynum == this {
                let ii = (*ic).iteminfo.offset((*li).iteminfo as isize);
                //the entity is re-used if the models are different
                if (*ii).modelindex != modelindex {
                    //remove this level item
                    RemoveLevelItemFromList(li, goalai);
                    FreeLevelItem(li, goalai);
                    li = null_mut();
                    break;
                } else {
                    if entinfo.origin[0] != (*li).origin[0]
                        || entinfo.origin[1] != (*li).origin[1]
                        || entinfo.origin[2] != (*li).origin[2]
                    {
                        VectorCopy(entinfo.origin.as_ptr(), (*li).origin.as_mut_ptr());
                        //also update the goal area number
                        (*li).goalareanum = AAS_BestReachableArea(
                            (*li).origin.as_mut_ptr(),
                            (*ii).mins.as_mut_ptr(),
                            (*ii).maxs.as_mut_ptr(),
                            (*li).goalorigin.as_mut_ptr(),
                        );
                    }
                    break;
                }
            }
            li = (*li).next;
        }
        if !li.is_null() {
            continue;
        }
        //try to link the entity to a level item
        li = goalai.levelitems;
        while !li.is_null() {
            //if this level item is already linked
            if (*li).entitynum != 0 || skip_for_gametype(li, goalai) {
                li = (*li).next;
                continue;
            }
            let ii = (*ic).iteminfo.offset((*li).iteminfo as isize);
            //if the model of the level item and the entity are the same
            if (*ii).modelindex == modelindex {
                //check if the entity is very close
                VectorSubtract((*li).origin.as_ptr(), entinfo.origin.as_ptr(), dir.as_mut_ptr());
                if VectorLength(dir.as_ptr()) < 30.0 {
                    //found an entity for this level item
                    (*li).entitynum = this;
                    //if the origin is different
                    if entinfo.origin[0] != (*li).origin[0]
                        || entinfo.origin[1] != (*li).origin[1]
                        || entinfo.origin[2] != (*li).origin[2]
                    {
                        //update the level item origin
                        VectorCopy(entinfo.origin.as_ptr(), (*li).origin.as_mut_ptr());
                        //also update the goal area number
                        (*li).goalareanum = AAS_BestReachableArea(
                            (*li).origin.as_mut_ptr(),
                            (*ii).mins.as_mut_ptr(),
                            (*ii).maxs.as_mut_ptr(),
                            (*li).goalorigin.as_mut_ptr(),
                        );
                    }
                    break;
                }
            }
            li = (*li).next;
        }
        if !li.is_null() {
            continue;
        }
        //check if the model is from a known item
        let mut i = 0;
        while i < (*ic).numiteminfo {
            if (*(*ic).iteminfo.add(i as usize)).modelindex == modelindex {
                break;
            }
            i += 1;
        }
        //if the model is not from a known item
        if i >= (*ic).numiteminfo {
            continue;
        }
        //allocate a new level item
        li = AllocLevelItem(goalai);
        //
        if li.is_null() {
            continue;
        }
        let ii = (*ic).iteminfo.add(i as usize);
        //entity number of the level item
        (*li).entitynum = this;
        //number for the level item
        (*li).number = goalai.numlevelitems.wrapping_add(this);
        //set the item info index for the level item
        (*li).iteminfo = i;
        //origin of the item
        VectorCopy(entinfo.origin.as_ptr(), (*li).origin.as_mut_ptr());
        //get the item goal area and goal origin
        (*li).goalareanum = AAS_BestReachableArea(
            (*li).origin.as_mut_ptr(),
            (*ii).mins.as_mut_ptr(),
            (*ii).maxs.as_mut_ptr(),
            (*li).goalorigin.as_mut_ptr(),
        );
        //never go for items dropped into jumppads
        if AAS_AreaJumpPad((*li).goalareanum) != 0 {
            FreeLevelItem(li, goalai);
            continue;
        }
        //time this item out after 30 seconds
        //dropped items disappear after 30 seconds
        (*li).timeout = AAS_Time() + 30.0;
        //add the level item to the list
        AddLevelItemToList(li, goalai);
        //botimport.Print(PRT_MESSAGE, "found new level item %s\n", ic->iteminfo[i].classname);
    }
}

/// `bot_update_entity_items` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotUpdateEntityItems() {
    bot_update_entity_items(crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_dump_goal_stack(goalstate: c_int, goalai: &mut GoalState) {
    let mut name = [0 as c_char; 32];

    let gs = BotGoalStateFromHandle(goalstate, goalai);
    if gs.is_null() {
        return;
    }
    let mut i = 1;
    while i <= (*gs).goalstacktop {
        bot_goal_name((*gs).goalstack[i as usize].number, name.as_mut_ptr(), 32, goalai);
        Log_Write!(c"%d: %s".as_ptr(), i, name.as_ptr());
        i += 1;
    }
}

/// `bot_dump_goal_stack` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotDumpGoalStack(goalstate: c_int) {
    bot_dump_goal_stack(goalstate, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_push_goal(goalstate: c_int, goal: *mut bot_goal_t, goalai: &mut GoalState) {
    let gs = BotGoalStateFromHandle(goalstate, goalai);
    if gs.is_null() {
        return;
    }
    if (*gs).goalstacktop >= MAX_GOALSTACK - 1 {
        bprint!(PRT_ERROR, "goal heap overflow\n");
        bot_dump_goal_stack(goalstate, goalai);
        return;
    }
    (*gs).goalstacktop += 1;
    std::ptr::copy(goal, &mut (*gs).goalstack[(*gs).goalstacktop as usize], 1);
}

/// `bot_push_goal` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotPushGoal(goalstate: c_int, goal: *mut bot_goal_t) {
    bot_push_goal(goalstate, goal, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_pop_goal(goalstate: c_int, goalai: &mut GoalState) {
    let gs = BotGoalStateFromHandle(goalstate, goalai);
    if gs.is_null() {
        return;
    }
    if (*gs).goalstacktop > 0 {
        (*gs).goalstacktop -= 1;
    }
}

/// `bot_pop_goal` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotPopGoal(goalstate: c_int) {
    bot_pop_goal(goalstate, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_empty_goal_stack(goalstate: c_int, goalai: &mut GoalState) {
    let gs = BotGoalStateFromHandle(goalstate, goalai);
    if gs.is_null() {
        return;
    }
    (*gs).goalstacktop = 0;
}

/// `bot_empty_goal_stack` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotEmptyGoalStack(goalstate: c_int) {
    bot_empty_goal_stack(goalstate, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_get_top_goal(goalstate: c_int, goal: *mut bot_goal_t, goalai: &mut GoalState) -> c_int {
    let gs = BotGoalStateFromHandle(goalstate, goalai);
    if gs.is_null() {
        return qfalse;
    }
    if (*gs).goalstacktop == 0 {
        return qfalse;
    }
    std::ptr::copy(&(*gs).goalstack[(*gs).goalstacktop as usize], goal, 1);
    qtrue
}

/// `bot_get_top_goal` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotGetTopGoal(goalstate: c_int, goal: *mut bot_goal_t) -> c_int {
    bot_get_top_goal(goalstate, goal, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_get_second_goal(goalstate: c_int, goal: *mut bot_goal_t, goalai: &mut GoalState) -> c_int {
    let gs = BotGoalStateFromHandle(goalstate, goalai);
    if gs.is_null() {
        return qfalse;
    }
    if (*gs).goalstacktop <= 1 {
        return qfalse;
    }
    std::ptr::copy(&(*gs).goalstack[((*gs).goalstacktop - 1) as usize], goal, 1);
    qtrue
}

/// `bot_get_second_goal` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotGetSecondGoal(goalstate: c_int, goal: *mut bot_goal_t) -> c_int {
    bot_get_second_goal(goalstate, goal, crate::be_ai_goal::GOALAI.get())
}

/// The goal for the chosen level item, put on the goal stack and avoided
/// for a while (the common end of `BotChooseLTGItem` and
/// `BotChooseNBGItem`).
unsafe fn push_item_goal(
    goalstate: c_int,
    gs: *mut bot_goalstate_t,
    ic: *mut itemconfig_t,
    bestitem: *mut levelitem_t,
    goalai: &mut GoalState,
) {
    let mut goal: bot_goal_t = std::mem::zeroed();
    let avoidtime: f32;

    //create a bot goal for this item
    let iteminfo = (*ic).iteminfo.offset((*bestitem).iteminfo as isize);
    VectorCopy((*bestitem).goalorigin.as_ptr(), goal.origin.as_mut_ptr());
    VectorCopy((*iteminfo).mins.as_ptr(), goal.mins.as_mut_ptr());
    VectorCopy((*iteminfo).maxs.as_ptr(), goal.maxs.as_mut_ptr());
    goal.areanum = (*bestitem).goalareanum;
    goal.entitynum = (*bestitem).entitynum;
    goal.number = (*bestitem).number;
    goal.flags = GFL_ITEM;
    if (*bestitem).timeout != 0.0 {
        goal.flags |= GFL_DROPPED;
    }
    if (*bestitem).flags & IFL_ROAM != 0 {
        goal.flags |= GFL_ROAM;
    }
    goal.iteminfo = (*bestitem).iteminfo;
    //if it's a dropped item
    if (*bestitem).timeout != 0.0 {
        avoidtime = AVOID_DROPPED_TIME;
    } else {
        let mut t = (*iteminfo).respawntime;
        if t == 0.0 {
            t = AVOID_DEFAULT_TIME;
        }
        if t < AVOID_MINIMUM_TIME {
            t = AVOID_MINIMUM_TIME;
        }
        avoidtime = t;
    }
    //add the chosen goal to the goals to avoid for a while
    BotAddToAvoidGoals(gs, (*bestitem).number, avoidtime);
    //push the goal on the stack
    bot_push_goal(goalstate, &mut goal, goalai);
}

/// The fuzzy weight of a level item for the goal searches: None when the
/// item is skipped.
unsafe fn item_weight(
    gs: *mut bot_goalstate_t,
    ic: *mut itemconfig_t,
    li: *mut levelitem_t,
    inventory: *mut c_int,
    goalai: &mut GoalState,
) -> Option<f32> {
    if skip_for_gametype(li, goalai) {
        return None;
    }
    if (*li).flags & IFL_NOTBOT != 0 {
        return None;
    }
    //if the item is not in a possible goal area
    if (*li).goalareanum == 0 {
        return None;
    }
    //FIXME: is this a good thing? added this for items that never spawned into the game (f.i. CTF flags in obelisk)
    if (*li).entitynum == 0 && (*li).flags & IFL_ROAM == 0 {
        return None;
    }
    //get the fuzzy weight function for this item
    let iteminfo = (*ic).iteminfo.offset((*li).iteminfo as isize);
    let weightnum = *(*gs).itemweightindex.offset((*iteminfo).number as isize);
    if weightnum < 0 {
        return None;
    }

    let mut weight = FuzzyWeightUndecided(inventory, (*gs).itemweightconfig, weightnum);
    //HACK: to make dropped items more attractive
    // (droppedweight is NULL before BotSetupGoalAI: module doc)
    if (*li).timeout != 0.0 && !goalai.droppedweight.is_null() {
        weight += (*goalai.droppedweight).value;
    }
    //use weight scale for item_botroam
    if (*li).flags & IFL_ROAM != 0 {
        weight *= (*li).weight;
    }
    Some(weight)
}

/// The area the bot is in, or the last with reachabilities (0: in solid).
unsafe fn goal_search_area(gs: *mut bot_goalstate_t, origin: *mut f32) -> c_int {
    //get the area the bot is in
    let mut areanum = BotReachabilityArea(origin, (*gs).client);
    //if the bot is in solid or if the area the bot is in has no reachability links
    if areanum == 0 || AAS_AreaReachability(areanum) == 0 {
        //use the last valid area the bot was in
        areanum = (*gs).lastreachabilityarea;
    }
    //remember the last area with reachabilities the bot was in
    (*gs).lastreachabilityarea = areanum;
    areanum
}

pub(crate) unsafe fn bot_choose_ltg_item(
    goalstate: c_int,
    origin: *mut f32,
    inventory: *mut c_int,
    travelflags: c_int,
    goalai: &mut GoalState,
) -> c_int {
    let gs = BotGoalStateFromHandle(goalstate, goalai);
    if gs.is_null() {
        return qfalse;
    }
    if (*gs).itemweightconfig.is_null() {
        return qfalse;
    }
    let areanum = goal_search_area(gs, origin);
    //if still in solid
    if areanum == 0 {
        return qfalse;
    }
    //the item configuration
    let ic = goalai.itemconfig;
    if goalai.itemconfig.is_null() {
        return qfalse;
    }
    //best weight and item so far
    let mut bestweight: f32 = 0.0;
    let mut bestitem: *mut levelitem_t = null_mut();
    //go through the items in the level
    let mut li = goalai.levelitems;
    while !li.is_null() {
        let cur = li;
        li = (*li).next;
        let Some(mut weight) = item_weight(gs, ic, cur, inventory, goalai) else {
            continue;
        };
        //
        if weight > 0.0 {
            //get the travel time towards the goal area
            let t = AAS_AreaTravelTimeToGoalArea(areanum, origin, (*cur).goalareanum, travelflags);
            //if the goal is reachable
            if t > 0 {
                //if this item won't respawn before we get there
                let avoidtime = bot_avoid_goal_time(goalstate, (*cur).number, goalai);
                if avoidtime as f64 - t as f64 * 0.009 > 0.0 {
                    continue;
                }
                //
                weight = (weight as f64 / (t as f32 as f64 * TRAVELTIME_SCALE)) as f32;
                //
                if weight > bestweight {
                    bestweight = weight;
                    bestitem = cur;
                }
            }
        }
    }
    //if no goal item found
    if bestitem.is_null() {
        return qfalse;
    }
    push_item_goal(goalstate, gs, ic, bestitem, goalai);
    //
    qtrue
}

/// `bot_choose_ltg_item` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotChooseLTGItem(
    goalstate: c_int,
    origin: *mut f32,
    inventory: *mut c_int,
    travelflags: c_int,
) -> c_int {
    bot_choose_ltg_item(goalstate, origin, inventory, travelflags, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_choose_nbg_item(
    goalstate: c_int,
    origin: *mut f32,
    inventory: *mut c_int,
    travelflags: c_int,
    ltg: *mut bot_goal_t,
    maxtime: f32,
    goalai: &mut GoalState,
) -> c_int {
    let gs = BotGoalStateFromHandle(goalstate, goalai);
    if gs.is_null() {
        return qfalse;
    }
    if (*gs).itemweightconfig.is_null() {
        return qfalse;
    }
    let areanum = goal_search_area(gs, origin);
    //if still in solid
    if areanum == 0 {
        return qfalse;
    }
    //
    let ltg_time =
        if !ltg.is_null() { AAS_AreaTravelTimeToGoalArea(areanum, origin, (*ltg).areanum, travelflags) } else { 99999 };
    //the item configuration
    let ic = goalai.itemconfig;
    if goalai.itemconfig.is_null() {
        return qfalse;
    }
    //best weight and item so far
    let mut bestweight: f32 = 0.0;
    let mut bestitem: *mut levelitem_t = null_mut();
    //go through the items in the level
    let mut li = goalai.levelitems;
    while !li.is_null() {
        let cur = li;
        li = (*li).next;
        let Some(mut weight) = item_weight(gs, ic, cur, inventory, goalai) else {
            continue;
        };
        //
        if weight > 0.0 {
            //get the travel time towards the goal area
            let mut t = AAS_AreaTravelTimeToGoalArea(areanum, origin, (*cur).goalareanum, travelflags);
            //if the goal is reachable
            if t > 0 && (t as f32) < maxtime {
                //if this item won't respawn before we get there
                let avoidtime = bot_avoid_goal_time(goalstate, (*cur).number, goalai);
                if avoidtime as f64 - t as f64 * 0.009 > 0.0 {
                    continue;
                }
                //
                weight = (weight as f64 / (t as f32 as f64 * TRAVELTIME_SCALE)) as f32;
                //
                if weight > bestweight {
                    t = 0;
                    if !ltg.is_null() && (*cur).timeout == 0.0 {
                        //get the travel time from the goal to the long term goal
                        t = AAS_AreaTravelTimeToGoalArea(
                            (*cur).goalareanum,
                            (*cur).goalorigin.as_mut_ptr(),
                            (*ltg).areanum,
                            travelflags,
                        );
                    }
                    //if the travel back is possible and doesn't take too long
                    if t <= ltg_time {
                        bestweight = weight;
                        bestitem = cur;
                    }
                }
            }
        }
    }
    //if no goal item found
    if bestitem.is_null() {
        return qfalse;
    }
    push_item_goal(goalstate, gs, ic, bestitem, goalai);
    //
    qtrue
}

/// `bot_choose_nbg_item` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotChooseNBGItem(
    goalstate: c_int,
    origin: *mut f32,
    inventory: *mut c_int,
    travelflags: c_int,
    ltg: *mut bot_goal_t,
    maxtime: f32,
) -> c_int {
    bot_choose_nbg_item(goalstate, origin, inventory, travelflags, ltg, maxtime, unsafe {
        crate::be_ai_goal::GOALAI.get()
    })
}

pub(crate) unsafe fn BotTouchingGoal(origin: *mut f32, goal: *mut bot_goal_t) -> c_int {
    let mut boxmins: vec3_t = [0.0; 3];
    let mut boxmaxs: vec3_t = [0.0; 3];
    let mut absmins: vec3_t = [0.0; 3];
    let mut absmaxs: vec3_t = [0.0; 3];
    let safety_maxs: vec3_t = [0.0, 0.0, 0.0]; //{4, 4, 10};
    let safety_mins: vec3_t = [0.0, 0.0, 0.0]; //{-4, -4, 0};

    AAS_PresenceTypeBoundingBox(PRESENCE_NORMAL, boxmins.as_mut_ptr(), boxmaxs.as_mut_ptr());
    VectorSubtract((*goal).mins.as_ptr(), boxmaxs.as_ptr(), absmins.as_mut_ptr());
    VectorSubtract((*goal).maxs.as_ptr(), boxmins.as_ptr(), absmaxs.as_mut_ptr());
    VectorAdd(absmins.as_ptr(), (*goal).origin.as_ptr(), absmins.as_mut_ptr());
    VectorAdd(absmaxs.as_ptr(), (*goal).origin.as_ptr(), absmaxs.as_mut_ptr());
    //make the box a little smaller for safety
    VectorSubtract(absmaxs.as_ptr(), safety_maxs.as_ptr(), absmaxs.as_mut_ptr());
    VectorSubtract(absmins.as_ptr(), safety_mins.as_ptr(), absmins.as_mut_ptr());

    for i in 0..3 {
        if *origin.add(i) < absmins[i] || *origin.add(i) > absmaxs[i] {
            return qfalse;
        }
    }
    qtrue
}

pub(crate) unsafe fn BotItemGoalInVisButNotVisible(
    viewer: c_int,
    eye: *mut f32,
    _viewangles: *mut f32,
    goal: *mut bot_goal_t,
) -> c_int {
    let mut entinfo: aas_entityinfo_t = std::mem::zeroed();
    let mut middle: vec3_t = [0.0; 3];

    if (*goal).flags & GFL_ITEM == 0 {
        return qfalse;
    }
    //
    VectorAdd((*goal).mins.as_ptr(), (*goal).mins.as_ptr(), middle.as_mut_ptr());
    VectorScale_d(middle.as_ptr(), 0.5, middle.as_mut_ptr());
    VectorAdd((*goal).origin.as_ptr(), middle.as_ptr(), middle.as_mut_ptr());
    //
    let trace = AAS_Trace(eye, null_mut(), null_mut(), middle.as_mut_ptr(), viewer, CONTENTS_SOLID);
    //if the goal middle point is visible
    if trace.fraction >= 1.0 {
        //the goal entity number doesn't have to be valid
        //just assume it's valid
        if (*goal).entitynum <= 0 {
            return qfalse;
        }
        //
        //if the entity data isn't valid
        AAS_EntityInfo((*goal).entitynum, &mut entinfo);
        //NOTE: for some wacko reason entities are sometimes
        // not updated
        //if (!entinfo.valid) return qtrue;
        if (entinfo.ltime as f64) < AAS_Time() as f64 - 0.5 {
            return qtrue;
        }
    }
    qfalse
}

pub(crate) unsafe fn bot_reset_goal_state(goalstate: c_int, goalai: &mut GoalState) {
    let gs = BotGoalStateFromHandle(goalstate, goalai);
    if gs.is_null() {
        return;
    }
    memzero(std::ptr::addr_of_mut!((*gs).goalstack));
    (*gs).goalstacktop = 0;
    bot_reset_avoid_goals(goalstate, goalai);
}

/// `bot_reset_goal_state` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotResetGoalState(goalstate: c_int) {
    bot_reset_goal_state(goalstate, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_load_item_weights(goalstate: c_int, filename: *mut c_char, goalai: &mut GoalState) -> c_int {
    let gs = BotGoalStateFromHandle(goalstate, goalai);
    if gs.is_null() {
        return BLERR_CANNOTLOADITEMWEIGHTS;
    }
    //load the weight configuration
    (*gs).itemweightconfig = ReadWeightConfig(filename);
    if (*gs).itemweightconfig.is_null() {
        bprint!(PRT_FATAL, "couldn't load weights\n");
        return BLERR_CANNOTLOADITEMWEIGHTS;
    }
    //if there's no item configuration
    if goalai.itemconfig.is_null() {
        return BLERR_CANNOTLOADITEMWEIGHTS;
    }
    //create the item weight index
    (*gs).itemweightindex = ItemWeightIndex((*gs).itemweightconfig, goalai.itemconfig);
    //everything went ok
    BLERR_NOERROR
}

/// `bot_load_item_weights` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotLoadItemWeights(goalstate: c_int, filename: *mut c_char) -> c_int {
    bot_load_item_weights(goalstate, filename, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_free_item_weights(goalstate: c_int, goalai: &mut GoalState) {
    let gs = BotGoalStateFromHandle(goalstate, goalai);
    if gs.is_null() {
        return;
    }
    if !(*gs).itemweightconfig.is_null() {
        FreeWeightConfig((*gs).itemweightconfig);
    }
    if !(*gs).itemweightindex.is_null() {
        FreeMemory((*gs).itemweightindex as _);
    }
}

/// `bot_free_item_weights` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotFreeItemWeights(goalstate: c_int) {
    bot_free_item_weights(goalstate, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_alloc_goal_state(client: c_int, goalai: &mut GoalState) -> c_int {
    for i in 1..=MAX_CLIENTS {
        if goalai.botgoalstates[i].is_null() {
            goalai.botgoalstates[i] = GetClearedMemory(size_of::<bot_goalstate_t>() as _) as *mut bot_goalstate_t;
            (*goalai.botgoalstates[i]).client = client;
            return i as c_int;
        }
    }
    0
}

/// `bot_alloc_goal_state` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotAllocGoalState(client: c_int) -> c_int {
    bot_alloc_goal_state(client, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_free_goal_state(handle: c_int, goalai: &mut GoalState) {
    if handle <= 0 || handle > MAX_CLIENTS as c_int {
        bprint!(PRT_FATAL, "goal state handle %d out of range\n", handle);
        return;
    }
    if goalai.botgoalstates[handle as usize].is_null() {
        bprint!(PRT_FATAL, "invalid goal state handle %d\n", handle);
        return;
    }
    bot_free_item_weights(handle, goalai);
    FreeMemory(goalai.botgoalstates[handle as usize] as _);
    goalai.botgoalstates[handle as usize] = null_mut();
}

/// `bot_free_goal_state` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotFreeGoalState(handle: c_int) {
    bot_free_goal_state(handle, crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_setup_goal_ai(goalai: &mut GoalState) -> c_int {
    //check if teamplay is on
    goalai.g_gametype = c_ftoi(LibVarValue(cs!("g_gametype"), cs!("0")));
    //item configuration file
    let filename = LibVarString(cs!("itemconfig"), cs!("items.c"));
    //load the item configuration
    goalai.itemconfig = LoadItemConfig(filename);
    if goalai.itemconfig.is_null() {
        bprint!(PRT_FATAL, "couldn't load item config\n");
        return BLERR_CANNOTLOADITEMCONFIG;
    }
    //
    goalai.droppedweight = LibVar(cs!("droppedweight"), cs!("1000"));
    //everything went ok
    BLERR_NOERROR
}

/// `bot_setup_goal_ai` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotSetupGoalAI() -> c_int {
    bot_setup_goal_ai(crate::be_ai_goal::GOALAI.get())
}

pub(crate) unsafe fn bot_shutdown_goal_ai(goalai: &mut GoalState) {
    if !goalai.itemconfig.is_null() {
        FreeMemory(goalai.itemconfig as _);
    }
    goalai.itemconfig = null_mut();
    if !goalai.levelitemheap.is_null() {
        FreeMemory(goalai.levelitemheap as _);
    }
    goalai.levelitemheap = null_mut();
    goalai.freelevelitems = null_mut();
    goalai.levelitems = null_mut();
    goalai.numlevelitems = 0;

    BotFreeInfoEntities(goalai);

    for i in 1..=MAX_CLIENTS {
        if !goalai.botgoalstates[i].is_null() {
            bot_free_goal_state(i as c_int, goalai);
        }
    }
}

/// `bot_shutdown_goal_ai` with the state from its Global: an entry point to the subsystem
pub(crate) unsafe fn BotShutdownGoalAI() {
    bot_shutdown_goal_ai(crate::be_ai_goal::GOALAI.get())
}
