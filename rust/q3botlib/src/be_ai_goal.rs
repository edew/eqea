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
//! - `BotFreeItemWeights` leaves the goal state's weight configuration and
//!   index pointing at what it freed; the port clears them (the goal
//!   searches then find no weights).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, CStr};

use crate::be_aas_bspq3::{
    AAS_FloatForBSPEpairKey, AAS_IntForBSPEpairKey, AAS_NextBSPEntity, AAS_PointContents, AAS_Trace,
    AAS_ValueForBSPEpairKey, AAS_VectorForBSPEpairKey,
};
use crate::be_aas_entity::{AAS_EntityInfo, AAS_EntityModelindex, AAS_EntityType, AAS_NextEntity};
use crate::be_aas_main::{AasWorld, AAS_Loaded, AAS_Time};
use crate::be_aas_move::AAS_DropToFloor;
use crate::be_aas_reach::{
    AAS_AreaJumpPad, AAS_AreaReachability, AAS_BestReachableArea, AAS_BestReachableFromJumpPadArea,
};
use crate::be_aas_route::AAS_AreaTravelTimeToGoalArea;
use crate::be_aas_sample::{AAS_PointAreaNum, AAS_PresenceTypeBoundingBox};
use crate::be_ai_move::BotReachabilityArea;
use crate::be_ai_weight::{
    EvolveWeightConfig, FindFuzzyWeight, FreeWeightConfig, FuzzyWeightUndecided, InterbreedWeightConfigs,
    ReadWeightConfig, WeightState,
};
use crate::be_interface::BotLibState;
use crate::l_libvar::{LibVar, LibVarSet, LibVarString, LibVarValue};
use crate::l_precomp::*;
use crate::l_script::StripDoubleQuotes;
use crate::l_struct::ReadStructure;
use crate::shared::*;
use q3shared::c_ftoi;

const MAX_CLIENTS: usize = 64;
const BOTFILESBASEFOLDER: &CStr = c"botfiles";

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

/// a field of iteminfo_t read by l_struct: `$f` stores `$v`
macro_rules! fdef {
    ($name:expr, $t:expr, $max:expr, $set:expr) => {
        fielddef_t { name: $name, type_: $t, maxarray: $max, floatmin: 0.0, floatmax: 0.0, set: $set }
    };
}

pub(crate) static iteminfo_fields: [fielddef_t<iteminfo_t>; 8] = [
    fdef!(c"name", FT_STRING, 0, |ii, _, v| if let FieldValue::String(s) = v {
        ii.name = s
    }),
    fdef!(c"model", FT_STRING, 0, |ii, _, v| if let FieldValue::String(s) = v {
        ii.model = s
    }),
    fdef!(c"modelindex", FT_INT, 0, |ii, _, v| if let FieldValue::Int(x) = v {
        ii.modelindex = x
    }),
    fdef!(c"type", FT_INT, 0, |ii, _, v| if let FieldValue::Int(x) = v {
        ii.type_ = x
    }),
    fdef!(c"index", FT_INT, 0, |ii, _, v| if let FieldValue::Int(x) = v {
        ii.index = x
    }),
    fdef!(c"respawntime", FT_FLOAT, 0, |ii, _, v| if let FieldValue::Float(x) = v {
        ii.respawntime = x
    }),
    fdef!(c"mins", FT_FLOAT | FT_ARRAY, 3, |ii, i, v| if let FieldValue::Float(x) = v {
        ii.mins[i] = x
    }),
    fdef!(c"maxs", FT_FLOAT | FT_ARRAY, 3, |ii, i, v| if let FieldValue::Float(x) = v {
        ii.maxs[i] = x
    }),
];

pub(crate) static iteminfo_struct: structdef_t<iteminfo_t> = structdef_t { fields: &iteminfo_fields };

/// be_ai_goal.c's globals (`BotLibState::goal`): the goal states (handles 1
/// to MAX_CLIENTS), the item configuration, the level items and the map's
/// locations and camp spots.
pub struct GoalState {
    pub botgoalstates: [Option<bot_goalstate_t>; MAX_CLIENTS + 1],
    /// item configuration
    pub itemconfig: Option<itemconfig_t>,
    /// level items: the heap's slots, and the lists through them
    pub levelitemheap: Vec<levelitem_t>,
    pub freelevelitems: Option<LevelItemIdx>,
    pub levelitems: Option<LevelItemIdx>,
    pub numlevelitems: c_int,
    /// map locations, in the C's list order (the last parsed first)
    pub maplocations: Vec<maplocation_t>,
    /// camp spots, in the C's list order (the last parsed first)
    pub campspots: Vec<campspot_t>,
    /// the game type
    pub g_gametype: c_int,
    /// additional dropped item weight (None until BotSetupGoalAI)
    pub droppedweight: Option<LibVarRef>,
}

impl GoalState {
    pub const fn new() -> Self {
        GoalState {
            botgoalstates: [const { None }; MAX_CLIENTS + 1],
            itemconfig: None,
            levelitemheap: Vec::new(),
            freelevelitems: None,
            levelitems: None,
            numlevelitems: 0,
            maplocations: Vec::new(),
            campspots: Vec::new(),
            g_gametype: 0,
            droppedweight: None,
        }
    }
}

/// the handle's slot in `botgoalstates`, None (the error printed) if not a goal state
pub(crate) fn BotGoalStateFromHandle(handle: c_int, goalai: &GoalState) -> Option<usize> {
    if handle <= 0 || handle > MAX_CLIENTS as c_int {
        bprint!(PRT_FATAL, "goal state handle %d out of range\n", handle);
        return None;
    }
    if goalai.botgoalstates[handle as usize].is_none() {
        bprint!(PRT_FATAL, "invalid goal state %d\n", handle);
        return None;
    }
    Some(handle as usize)
}

/// the goal state of a handle `BotGoalStateFromHandle` gave
#[inline]
fn gstate(goalai: &mut GoalState, h: usize) -> &mut bot_goalstate_t {
    match goalai.botgoalstates[h].as_mut() {
        Some(gs) => gs,
        None => panic!("goal state {h} is not allocated"),
    }
}

pub(crate) fn BotInterbreedGoalFuzzyLogic(parent1: c_int, parent2: c_int, child: c_int, bl: &mut BotLibState) {
    let p1 = BotGoalStateFromHandle(parent1, &bl.goal);
    let p2 = BotGoalStateFromHandle(parent2, &bl.goal);
    let c = BotGoalStateFromHandle(child, &bl.goal);
    // unchecked in the C (module doc)
    let (Some(p1), Some(p2), Some(c)) = (p1, p2, c) else {
        return;
    };
    let (Some(c1), Some(c2), Some(cout)) = (
        gstate(&mut bl.goal, p1).itemweightconfig,
        gstate(&mut bl.goal, p2).itemweightconfig,
        gstate(&mut bl.goal, c).itemweightconfig,
    ) else {
        return;
    };

    InterbreedWeightConfigs(c1, c2, cout, &mut bl.weight);
}

pub(crate) fn BotSaveGoalFuzzyLogic(goalstate: c_int, _filename: &CStr, goalai: &mut GoalState) {
    let _gs = BotGoalStateFromHandle(goalstate, goalai);

    //WriteWeightConfig(filename, gs->itemweightconfig);
}

pub(crate) fn BotMutateGoalFuzzyLogic(goalstate: c_int, _range: f32, bl: &mut BotLibState) {
    let Some(h) = BotGoalStateFromHandle(goalstate, &bl.goal) else {
        return;
    };
    // unchecked in the C (module doc)
    let Some(cfg) = gstate(&mut bl.goal, h).itemweightconfig else {
        return;
    };

    if let Some(Some(config)) = bl.weight.weightFileList.get_mut(cfg) {
        EvolveWeightConfig(config);
    }
}

pub(crate) fn LoadItemConfig(filename: &CStr, precomp: &mut Precomp) -> Option<itemconfig_t> {
    let mut token: token_t = q3zero::zeroed();
    let mut path = [0 as c_char; MAX_PATH as usize];

    let mut max_iteminfo = c_ftoi(LibVarValue(cs!("max_iteminfo"), cs!("256")));
    if max_iteminfo < 0 {
        bprint!(PRT_ERROR, "max_iteminfo = %d\n", max_iteminfo);
        max_iteminfo = 256;
        LibVarSet(cs!("max_iteminfo"), cs!("256"));
    }

    // strncpy into 64 bytes: a longer name is unterminated in the C (module doc)
    strcpy_bounded(&mut path, &chars(filename));
    let path = cstr(&path);
    PC_SetBaseFolder(BOTFILESBASEFOLDER, precomp);
    let Some(mut source) = LoadSourceFile(&path, precomp) else {
        bprint!(PRT_ERROR, "counldn't load %s\n", path);
        return None;
    };
    //initialize item config
    let mut ic = itemconfig_t { numiteminfo: 0, iteminfo: Vec::new() };
    //parse the item config file
    while PC_ReadToken(&mut source, &mut token) != 0 {
        if cstr(&token.string) == c"iteminfo" {
            if ic.numiteminfo >= max_iteminfo {
                SourceError!(&source, c"more than %d item info defined\n", max_iteminfo);
                return None;
            }
            let mut ii = iteminfo_t::default();
            if PC_ExpectTokenType(&mut source, TT_STRING, 0, &mut token) == 0 {
                return None;
            }
            StripDoubleQuotes(&mut token.string);
            // strncpy(classname, token, sizeof - 1) into the zeroed struct
            let src = chars(&cstr(&token.string));
            let n = src.len().min(ii.classname.len() - 1);
            ii.classname[..n].copy_from_slice(&src[..n]);
            if ReadStructure(&mut source, &iteminfo_struct, &mut ii) == 0 {
                return None;
            }
            ii.number = ic.numiteminfo;
            ic.iteminfo.push(ii);
            ic.numiteminfo += 1;
        } else {
            SourceError!(&source, c"unknown definition %s\n", token.string);
            return None;
        }
    }
    drop(source);
    //
    if ic.numiteminfo == 0 {
        bprint!(PRT_WARNING, "no item info loaded\n");
    }
    bprint!(PRT_MESSAGE, "loaded %s\n", path);
    Some(ic)
}

/// per item info, the index of its fuzzy weight in the weight configuration
pub(crate) fn ItemWeightIndex(iwc: &weightconfig_t, ic: &itemconfig_t) -> Vec<c_int> {
    //initialize item weight index
    let mut index = vec![0 as c_int; ic.numiteminfo.max(0) as usize];

    for i in 0..ic.numiteminfo.max(0) {
        let ii = &ic.iteminfo[i as usize];
        index[i as usize] = FindFuzzyWeight(iwc, &cstr(&ii.classname));
        if index[i as usize] < 0 {
            Log_Write!(c"item info %d \"%s\" has no fuzzy weight\r\n", i, cstr(&ii.classname));
        }
    }
    index
}

pub(crate) fn InitLevelItemHeap(goalai: &mut GoalState) {
    let max_levelitems = c_ftoi(LibVarValue(cs!("max_levelitems"), cs!("256")));
    // 0 or less: the C writes before the heap (module doc)
    if max_levelitems <= 0 {
        goalai.levelitemheap = Vec::new();
        goalai.freelevelitems = None;
        return;
    }
    goalai.levelitemheap = vec![levelitem_t::default(); max_levelitems as usize];

    for i in 0..(max_levelitems - 1) as usize {
        goalai.levelitemheap[i].next = Some(i + 1);
    }
    goalai.levelitemheap[max_levelitems as usize - 1].next = None;
    //
    goalai.freelevelitems = Some(0);
}

pub(crate) fn AllocLevelItem(goalai: &mut GoalState) -> Option<LevelItemIdx> {
    let Some(li) = goalai.freelevelitems else {
        bprint!(PRT_FATAL, "out of level items\n");
        return None;
    };
    //
    goalai.freelevelitems = goalai.levelitemheap[li].next;
    goalai.levelitemheap[li] = levelitem_t::default();
    Some(li)
}

pub(crate) fn FreeLevelItem(li: LevelItemIdx, goalai: &mut GoalState) {
    goalai.levelitemheap[li].next = goalai.freelevelitems;
    goalai.freelevelitems = Some(li);
}

pub(crate) fn AddLevelItemToList(li: LevelItemIdx, goalai: &mut GoalState) {
    if let Some(head) = goalai.levelitems {
        goalai.levelitemheap[head].prev = Some(li);
    }
    goalai.levelitemheap[li].prev = None;
    goalai.levelitemheap[li].next = goalai.levelitems;
    goalai.levelitems = Some(li);
}

pub(crate) fn RemoveLevelItemFromList(li: LevelItemIdx, goalai: &mut GoalState) {
    let (prev, next) = (goalai.levelitemheap[li].prev, goalai.levelitemheap[li].next);
    if let Some(prev) = prev {
        goalai.levelitemheap[prev].next = next;
    } else {
        goalai.levelitems = next;
    }
    if let Some(next) = next {
        goalai.levelitemheap[next].prev = prev;
    }
}

pub(crate) fn BotFreeInfoEntities(goalai: &mut GoalState) {
    goalai.maplocations = Vec::new();
    goalai.campspots = Vec::new();
}

pub(crate) fn BotInitInfoEntities(goalai: &mut GoalState, aasworld: &mut AasWorld) {
    let mut classname = [0 as c_char; MAX_EPAIRKEY as usize];

    BotFreeInfoEntities(goalai);
    //
    let mut numlocations = 0;
    let mut numcampspots = 0;
    let mut ent = AAS_NextBSPEntity(0, aasworld);
    while ent != 0 {
        if AAS_ValueForBSPEpairKey(ent, cs!("classname"), &mut classname, aasworld) == 0 {
            ent = AAS_NextBSPEntity(ent, aasworld);
            continue;
        }

        //map locations
        if cstr(&classname) == c"target_location" {
            let mut ml = maplocation_t { origin: [0.0; 3], areanum: 0, name: [0; 128] };
            AAS_VectorForBSPEpairKey(ent, cs!("origin"), &mut ml.origin, aasworld);
            AAS_ValueForBSPEpairKey(ent, cs!("message"), &mut ml.name, aasworld);
            ml.areanum = AAS_PointAreaNum(&ml.origin, aasworld);
            goalai.maplocations.push(ml);
            numlocations += 1;
        }
        //camp spots
        else if cstr(&classname) == c"info_camp" {
            let mut cs = campspot_t { origin: [0.0; 3], areanum: 0, name: [0; 128], range: 0.0, weight: 0.0, wait: 0.0, random: 0.0 };
            AAS_VectorForBSPEpairKey(ent, cs!("origin"), &mut cs.origin, aasworld);
            //cs->origin[2] += 16;
            AAS_ValueForBSPEpairKey(ent, cs!("message"), &mut cs.name, aasworld);
            AAS_FloatForBSPEpairKey(ent, cs!("range"), &mut cs.range, aasworld);
            AAS_FloatForBSPEpairKey(ent, cs!("weight"), &mut cs.weight, aasworld);
            AAS_FloatForBSPEpairKey(ent, cs!("wait"), &mut cs.wait, aasworld);
            AAS_FloatForBSPEpairKey(ent, cs!("random"), &mut cs.random, aasworld);
            cs.areanum = AAS_PointAreaNum(&cs.origin, aasworld);
            if cs.areanum == 0 {
                bprint!(PRT_MESSAGE, "camp spot at %1.1f %1.1f %1.1f in solid\n", cs.origin[0], cs.origin[1], cs.origin[2]);
                ent = AAS_NextBSPEntity(ent, aasworld);
                continue;
            }
            goalai.campspots.push(cs);
            //AAS_DrawPermanentCross(cs->origin, 4, LINECOLOR_YELLOW);
            numcampspots += 1;
        }
        ent = AAS_NextBSPEntity(ent, aasworld);
    }
    // the C put each at the head of its list
    goalai.maplocations.reverse();
    goalai.campspots.reverse();
    if bot_developer() != 0 {
        bprint!(PRT_MESSAGE, "%d map locations\n", numlocations as c_int);
        bprint!(PRT_MESSAGE, "%d camp spots\n", numcampspots as c_int);
    }
}

pub(crate) fn BotInitLevelItems(bl: &mut BotLibState) {
    bot_init_level_items(&mut bl.goal, &mut bl.aas)
}

fn bot_init_level_items(goalai: &mut GoalState, aasworld: &mut AasWorld) {
    let mut spawnflags: c_int;
    let mut value: c_int = 0;
    let mut classname = [0 as c_char; MAX_EPAIRKEY as usize];
    let mut origin: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut goalareanum: c_int;

    //initialize the map locations and camp spots
    BotInitInfoEntities(goalai, aasworld);

    //initialize the level item heap
    InitLevelItemHeap(goalai);
    goalai.levelitems = None;
    goalai.numlevelitems = 0;
    //
    let Some(ic) = &goalai.itemconfig else {
        return;
    };
    let numiteminfo = ic.numiteminfo;

    //if there's no AAS file loaded
    if AAS_Loaded(aasworld) == 0 {
        return;
    }

    //update the modelindexes of the item info
    for i in 0..numiteminfo {
        let ii = &ic.iteminfo[i as usize];
        //ic->iteminfo[i].modelindex = AAS_IndexFromModel(ic->iteminfo[i].model);
        if ii.modelindex == 0 {
            Log_Write!(c"item %s has modelindex 0", cstr(&ii.classname));
        }
    }

    let mut ent = AAS_NextBSPEntity(0, aasworld);
    while ent != 0 {
        let this = ent;
        ent = AAS_NextBSPEntity(ent, aasworld);
        if AAS_ValueForBSPEpairKey(this, cs!("classname"), &mut classname, aasworld) == 0 {
            continue;
        }
        //
        spawnflags = 0;
        AAS_IntForBSPEpairKey(this, cs!("spawnflags"), &mut spawnflags, aasworld);
        //
        let Some(ic) = &goalai.itemconfig else {
            return;
        };
        let mut i = 0;
        while i < numiteminfo {
            if cstr(&classname) == cstr(&ic.iteminfo[i as usize].classname) {
                break;
            }
            i += 1;
        }
        if i >= numiteminfo {
            Log_Write!(c"entity %s unknown item\r\n", cstr(&classname));
            continue;
        }
        let ii = ic.iteminfo[i as usize];
        //get the origin of the item
        if AAS_VectorForBSPEpairKey(this, cs!("origin"), &mut origin, aasworld) == 0 {
            bprint!(PRT_ERROR, "item %s without origin\n", cstr(&classname));
            continue;
        }
        //
        goalareanum = 0;
        //if it is a floating item
        if spawnflags & 1 != 0 {
            //if the item is not floating in water
            if AAS_PointContents(&origin, aasworld) & CONTENTS_WATER == 0 {
                VectorCopy(&origin, &mut end);
                end[2] -= 32.0;
                let trace = AAS_Trace(&origin, &ii.mins, &ii.maxs, &end, -1, CONTENTS_SOLID | CONTENTS_PLAYERCLIP);
                //if the item not near the ground
                if trace.fraction >= 1.0 {
                    //if the item is not reachable from a jumppad
                    goalareanum = AAS_BestReachableFromJumpPadArea(&origin, &ii.mins, &ii.maxs, aasworld);
                    Log_Write!(c"item %s reachable from jumppad area %d\r\n", cstr(&ii.classname), goalareanum);
                    //botimport.Print(PRT_MESSAGE, "item %s reachable from jumppad area %d\r\n", ic->iteminfo[i].classname, goalareanum);
                    if goalareanum == 0 {
                        continue;
                    }
                }
            }
        }

        let Some(li) = AllocLevelItem(goalai) else {
            return;
        };
        //
        goalai.numlevelitems += 1;
        let item = &mut goalai.levelitemheap[li];
        item.number = goalai.numlevelitems;
        item.timeout = 0.0;
        item.entitynum = 0;
        //
        item.flags = 0;
        AAS_IntForBSPEpairKey(this, cs!("notfree"), &mut value, aasworld);
        if value != 0 {
            item.flags |= IFL_NOTFREE;
        }
        AAS_IntForBSPEpairKey(this, cs!("notteam"), &mut value, aasworld);
        if value != 0 {
            item.flags |= IFL_NOTTEAM;
        }
        AAS_IntForBSPEpairKey(this, cs!("notsingle"), &mut value, aasworld);
        if value != 0 {
            item.flags |= IFL_NOTSINGLE;
        }
        AAS_IntForBSPEpairKey(this, cs!("notbot"), &mut value, aasworld);
        if value != 0 {
            item.flags |= IFL_NOTBOT;
        }
        if cstr(&classname) == c"item_botroam" {
            item.flags |= IFL_ROAM;
            AAS_FloatForBSPEpairKey(this, cs!("weight"), &mut item.weight, aasworld);
        }
        //if not a stationary item
        if spawnflags & 1 == 0 && AAS_DropToFloor(&mut origin, &ii.mins, &ii.maxs) == 0 {
            bprint!(
                PRT_MESSAGE,
                "%s in solid at (%1.1f %1.1f %1.1f)\n",
                cstr(&classname),
                origin[0],
                origin[1],
                origin[2]
            );
        }
        //item info of the level item
        item.iteminfo = i;
        //origin of the item
        VectorCopy(&origin, &mut item.origin);
        //
        if goalareanum != 0 {
            item.goalareanum = goalareanum;
            VectorCopy(&origin, &mut item.goalorigin);
        } else {
            //get the item goal area and goal origin
            item.goalareanum = AAS_BestReachableArea(&origin, &ii.mins, &ii.maxs, &mut item.goalorigin, aasworld);
            if item.goalareanum == 0 {
                bprint!(
                    PRT_MESSAGE,
                    "%s not reachable for bots at (%1.1f %1.1f %1.1f)\n",
                    cstr(&classname),
                    origin[0],
                    origin[1],
                    origin[2]
                );
            }
        }
        //
        AddLevelItemToList(li, goalai);
    }
    bprint!(PRT_MESSAGE, "found %d level items\n", goalai.numlevelitems);
}

/// size = name.len()
pub(crate) fn BotGoalName(number: c_int, name: &mut [c_char], goalai: &mut GoalState) {
    let Some(ic) = &goalai.itemconfig else {
        return;
    };
    //
    let mut li = goalai.levelitems;
    while let Some(cur) = li {
        let item = &goalai.levelitemheap[cur];
        if item.number == number {
            // a size of 0 or less: the C writes before the buffer (module doc)
            if let Some(last) = name.len().checked_sub(1) {
                // strncpy(name, name of the item info, size - 1), name[size - 1] = 0
                let src = chars(&cstr(&ic.iteminfo[item.iteminfo as usize].name));
                for (i, d) in name[..last].iter_mut().enumerate() {
                    *d = if i < src.len() { src[i] } else { 0 };
                }
                name[last] = 0;
            }
            return;
        }
        li = item.next;
    }
    if let Some(d) = name.first_mut() {
        *d = 0;
    }
}

pub(crate) fn BotResetAvoidGoals(goalstate: c_int, goalai: &mut GoalState) {
    let Some(h) = BotGoalStateFromHandle(goalstate, goalai) else {
        return;
    };
    let gs = gstate(goalai, h);
    gs.avoidgoals = [0; MAX_AVOIDGOALS as usize];
    gs.avoidgoaltimes = [0.0; MAX_AVOIDGOALS as usize];
}

pub(crate) fn BotDumpAvoidGoals(goalstate: c_int, bl: &mut BotLibState) {
    let mut name = [0 as c_char; 32];

    let Some(h) = BotGoalStateFromHandle(goalstate, &bl.goal) else {
        return;
    };
    for i in 0..MAX_AVOIDGOALS as usize {
        let time = AAS_Time(&mut bl.aas);
        let (number, avoidtime) = {
            let gs = gstate(&mut bl.goal, h);
            (gs.avoidgoals[i], gs.avoidgoaltimes[i])
        };
        if avoidtime >= time {
            BotGoalName(number, &mut name, &mut bl.goal);
            Log_Write!(c"avoid goal %s, number %d for %f seconds", cstr(&name), number, avoidtime - time);
        }
    }
}

pub(crate) fn BotAddToAvoidGoals(gs: &mut bot_goalstate_t, number: c_int, avoidtime: f32, now: f32) {
    for i in 0..MAX_AVOIDGOALS as usize {
        //if the avoid goal is already stored
        if gs.avoidgoals[i] == number {
            gs.avoidgoals[i] = number;
            gs.avoidgoaltimes[i] = now + avoidtime;
            return;
        }
    }

    for i in 0..MAX_AVOIDGOALS as usize {
        //if this avoid goal has expired
        if gs.avoidgoaltimes[i] < now {
            gs.avoidgoals[i] = number;
            gs.avoidgoaltimes[i] = now + avoidtime;
            return;
        }
    }
}

pub(crate) fn BotRemoveFromAvoidGoals(goalstate: c_int, number: c_int, bl: &mut BotLibState) {
    let Some(h) = BotGoalStateFromHandle(goalstate, &bl.goal) else {
        return;
    };
    let time = AAS_Time(&mut bl.aas);
    let gs = gstate(&mut bl.goal, h);
    //don't use the goals the bot wants to avoid
    for i in 0..MAX_AVOIDGOALS as usize {
        if gs.avoidgoals[i] == number && gs.avoidgoaltimes[i] >= time {
            gs.avoidgoaltimes[i] = 0.0;
            return;
        }
    }
}

/// the time the goal is still avoided (0: not)
fn avoid_goal_time(gs: &bot_goalstate_t, number: c_int, now: f32) -> f32 {
    //don't use the goals the bot wants to avoid
    for i in 0..MAX_AVOIDGOALS as usize {
        if gs.avoidgoals[i] == number && gs.avoidgoaltimes[i] >= now {
            return gs.avoidgoaltimes[i] - now;
        }
    }
    0.0
}

pub(crate) fn BotAvoidGoalTime(goalstate: c_int, number: c_int, bl: &mut BotLibState) -> f32 {
    let Some(h) = BotGoalStateFromHandle(goalstate, &bl.goal) else {
        return 0.0;
    };
    let time = AAS_Time(&mut bl.aas);
    avoid_goal_time(gstate(&mut bl.goal, h), number, time)
}

pub(crate) fn BotSetAvoidGoalTime(goalstate: c_int, number: c_int, mut avoidtime: f32, bl: &mut BotLibState) {
    let Some(h) = BotGoalStateFromHandle(goalstate, &bl.goal) else {
        return;
    };
    let time = AAS_Time(&mut bl.aas);
    let goalai = &mut bl.goal;
    if avoidtime < 0.0 {
        let Some(ic) = &goalai.itemconfig else {
            return;
        };
        //
        let mut li = goalai.levelitems;
        while let Some(cur) = li {
            let item = &goalai.levelitemheap[cur];
            if item.number == number {
                avoidtime = ic.iteminfo[item.iteminfo as usize].respawntime;
                if avoidtime == 0.0 {
                    avoidtime = AVOID_DEFAULT_TIME;
                }
                if avoidtime < AVOID_MINIMUM_TIME {
                    avoidtime = AVOID_MINIMUM_TIME;
                }
                if let Some(gs) = goalai.botgoalstates[h].as_mut() {
                    BotAddToAvoidGoals(gs, number, avoidtime, time);
                }
                return;
            }
            li = item.next;
        }
    } else {
        BotAddToAvoidGoals(gstate(goalai, h), number, avoidtime, time);
    }
}

/// The game type's item flag filter, as each goal search writes it.
#[inline]
fn skip_for_gametype(li: &levelitem_t, g_gametype: c_int) -> bool {
    if g_gametype == GT_SINGLE_PLAYER {
        li.flags & IFL_NOTSINGLE != 0
    } else if g_gametype >= GT_TEAM {
        li.flags & IFL_NOTTEAM != 0
    } else {
        li.flags & IFL_NOTFREE != 0
    }
}

pub(crate) fn BotGetLevelItemGoal(index: c_int, name: &CStr, goal: &mut bot_goal_t, goalai: &mut GoalState) -> c_int {
    let Some(ic) = &goalai.itemconfig else {
        return -1;
    };
    let mut li = goalai.levelitems;
    if index >= 0 {
        while let Some(cur) = li {
            if goalai.levelitemheap[cur].number == index {
                li = goalai.levelitemheap[cur].next;
                break;
            }
            li = goalai.levelitemheap[cur].next;
        }
    }
    while let Some(cur) = li {
        let item = &goalai.levelitemheap[cur];
        li = item.next;
        //
        if skip_for_gametype(item, goalai.g_gametype) {
            continue;
        }
        if item.flags & IFL_NOTBOT != 0 {
            continue;
        }
        //
        let ii = &ic.iteminfo[item.iteminfo as usize];
        if Q_stricmp(name, &cstr(&ii.name)) == 0 {
            goal.areanum = item.goalareanum;
            VectorCopy(&item.goalorigin, &mut goal.origin);
            goal.entitynum = item.entitynum;
            VectorCopy(&ii.mins, &mut goal.mins);
            VectorCopy(&ii.maxs, &mut goal.maxs);
            goal.number = item.number;
            goal.flags = GFL_ITEM;
            if item.timeout != 0.0 {
                goal.flags |= GFL_DROPPED;
            }
            //botimport.Print(PRT_MESSAGE, "found li %s\n", itemconfig->iteminfo[li->iteminfo].name);
            return item.number;
        }
    }
    -1
}

pub(crate) fn BotGetMapLocationGoal(name: &CStr, goal: &mut bot_goal_t, goalai: &mut GoalState) -> c_int {
    let mins: vec3_t = [-8.0, -8.0, -8.0];
    let maxs: vec3_t = [8.0, 8.0, 8.0];

    for ml in &goalai.maplocations {
        if Q_stricmp(&cstr(&ml.name), name) == 0 {
            goal.areanum = ml.areanum;
            VectorCopy(&ml.origin, &mut goal.origin);
            goal.entitynum = 0;
            VectorCopy(&mins, &mut goal.mins);
            VectorCopy(&maxs, &mut goal.maxs);
            return qtrue;
        }
    }
    qfalse
}

pub(crate) fn BotGetNextCampSpotGoal(mut num: c_int, goal: &mut bot_goal_t, goalai: &mut GoalState) -> c_int {
    let mins: vec3_t = [-8.0, -8.0, -8.0];
    let maxs: vec3_t = [8.0, 8.0, 8.0];

    if num < 0 {
        num = 0;
    }
    let mut i = num;
    for cs in &goalai.campspots {
        i -= 1;
        if i < 0 {
            goal.areanum = cs.areanum;
            VectorCopy(&cs.origin, &mut goal.origin);
            goal.entitynum = 0;
            VectorCopy(&mins, &mut goal.mins);
            VectorCopy(&maxs, &mut goal.maxs);
            return num.wrapping_add(1);
        }
    }
    0
}

pub(crate) fn BotUpdateEntityItems(bl: &mut BotLibState) {
    bot_update_entity_items(&mut bl.goal, &mut bl.aas)
}

fn bot_update_entity_items(goalai: &mut GoalState, aasworld: &mut AasWorld) {
    let mut dir: vec3_t = [0.0; 3];
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();

    //timeout current entity items if necessary
    let mut li = goalai.levelitems;
    while let Some(cur) = li {
        let nextli = goalai.levelitemheap[cur].next;
        //if it is a item that will time out
        //timeout the item
        let timeout = goalai.levelitemheap[cur].timeout;
        if timeout != 0.0 && timeout < AAS_Time(aasworld) {
            RemoveLevelItemFromList(cur, goalai);
            FreeLevelItem(cur, goalai);
        }
        li = nextli;
    }
    //find new entity items
    let Some(ic) = &goalai.itemconfig else {
        return;
    };
    let numiteminfo = ic.numiteminfo;
    //
    let mut ent = AAS_NextEntity(0, aasworld);
    while ent != 0 {
        let this = ent;
        ent = AAS_NextEntity(ent, aasworld);
        if AAS_EntityType(this, aasworld) != ET_ITEM {
            continue;
        }
        //get the model index of the entity
        let modelindex = AAS_EntityModelindex(this, aasworld);
        //
        if modelindex == 0 {
            continue;
        }
        //get info about the entity
        AAS_EntityInfo(this, &mut entinfo, aasworld);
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
        while let Some(cur) = li {
            //if the level item is linked to an entity
            if goalai.levelitemheap[cur].entitynum != 0 && goalai.levelitemheap[cur].entitynum == this {
                let ii = goalai.itemconfig.as_ref().map(|ic| ic.iteminfo[goalai.levelitemheap[cur].iteminfo as usize]);
                let Some(ii) = ii else { return };
                //the entity is re-used if the models are different
                if ii.modelindex != modelindex {
                    //remove this level item
                    RemoveLevelItemFromList(cur, goalai);
                    FreeLevelItem(cur, goalai);
                    li = None;
                    break;
                } else {
                    let item = &mut goalai.levelitemheap[cur];
                    if entinfo.origin[0] != item.origin[0]
                        || entinfo.origin[1] != item.origin[1]
                        || entinfo.origin[2] != item.origin[2]
                    {
                        VectorCopy(&entinfo.origin, &mut item.origin);
                        //also update the goal area number
                        item.goalareanum =
                            AAS_BestReachableArea(&item.origin, &ii.mins, &ii.maxs, &mut item.goalorigin, aasworld);
                    }
                    break;
                }
            }
            li = goalai.levelitemheap[cur].next;
        }
        if li.is_some() {
            continue;
        }
        //try to link the entity to a level item
        li = goalai.levelitems;
        while let Some(cur) = li {
            //if this level item is already linked
            if goalai.levelitemheap[cur].entitynum != 0
                || skip_for_gametype(&goalai.levelitemheap[cur], goalai.g_gametype)
            {
                li = goalai.levelitemheap[cur].next;
                continue;
            }
            let ii = goalai.itemconfig.as_ref().map(|ic| ic.iteminfo[goalai.levelitemheap[cur].iteminfo as usize]);
            let Some(ii) = ii else { return };
            //if the model of the level item and the entity are the same
            if ii.modelindex == modelindex {
                //check if the entity is very close
                let item = &mut goalai.levelitemheap[cur];
                VectorSubtract(&item.origin, &entinfo.origin, &mut dir);
                if VectorLength(&dir) < 30.0 {
                    //found an entity for this level item
                    item.entitynum = this;
                    //if the origin is different
                    if entinfo.origin[0] != item.origin[0]
                        || entinfo.origin[1] != item.origin[1]
                        || entinfo.origin[2] != item.origin[2]
                    {
                        //update the level item origin
                        VectorCopy(&entinfo.origin, &mut item.origin);
                        //also update the goal area number
                        item.goalareanum =
                            AAS_BestReachableArea(&item.origin, &ii.mins, &ii.maxs, &mut item.goalorigin, aasworld);
                    }
                    break;
                }
            }
            li = goalai.levelitemheap[cur].next;
        }
        if li.is_some() {
            continue;
        }
        //check if the model is from a known item
        let mut i = 0;
        let Some(ic) = &goalai.itemconfig else { return };
        while i < numiteminfo {
            if ic.iteminfo[i as usize].modelindex == modelindex {
                break;
            }
            i += 1;
        }
        //if the model is not from a known item
        if i >= numiteminfo {
            continue;
        }
        let ii = ic.iteminfo[i as usize];
        //allocate a new level item
        let Some(li) = AllocLevelItem(goalai) else {
            continue;
        };
        //
        let numlevelitems = goalai.numlevelitems;
        let item = &mut goalai.levelitemheap[li];
        //entity number of the level item
        item.entitynum = this;
        //number for the level item
        item.number = numlevelitems.wrapping_add(this);
        //set the item info index for the level item
        item.iteminfo = i;
        //origin of the item
        VectorCopy(&entinfo.origin, &mut item.origin);
        //get the item goal area and goal origin
        item.goalareanum = AAS_BestReachableArea(&item.origin, &ii.mins, &ii.maxs, &mut item.goalorigin, aasworld);
        //never go for items dropped into jumppads
        if AAS_AreaJumpPad(item.goalareanum, aasworld) != 0 {
            FreeLevelItem(li, goalai);
            continue;
        }
        //time this item out after 30 seconds
        //dropped items disappear after 30 seconds
        item.timeout = AAS_Time(aasworld) + 30.0;
        //add the level item to the list
        AddLevelItemToList(li, goalai);
        //botimport.Print(PRT_MESSAGE, "found new level item %s\n", ic->iteminfo[i].classname);
    }
}

pub(crate) fn BotDumpGoalStack(goalstate: c_int, goalai: &mut GoalState) {
    let mut name = [0 as c_char; 32];

    let Some(h) = BotGoalStateFromHandle(goalstate, goalai) else {
        return;
    };
    let mut i = 1;
    while i <= gstate(goalai, h).goalstacktop {
        let number = gstate(goalai, h).goalstack[i as usize].number;
        BotGoalName(number, &mut name, goalai);
        Log_Write!(c"%d: %s", i, cstr(&name));
        i += 1;
    }
}

pub(crate) fn BotPushGoal(goalstate: c_int, goal: &bot_goal_t, goalai: &mut GoalState) {
    let Some(h) = BotGoalStateFromHandle(goalstate, goalai) else {
        return;
    };
    let gs = gstate(goalai, h);
    if gs.goalstacktop >= MAX_GOALSTACK - 1 {
        bprint!(PRT_ERROR, "goal heap overflow\n");
        BotDumpGoalStack(goalstate, goalai);
        return;
    }
    gs.goalstacktop += 1;
    gs.goalstack[gs.goalstacktop as usize] = *goal;
}

pub(crate) fn BotPopGoal(goalstate: c_int, goalai: &mut GoalState) {
    let Some(h) = BotGoalStateFromHandle(goalstate, goalai) else {
        return;
    };
    let gs = gstate(goalai, h);
    if gs.goalstacktop > 0 {
        gs.goalstacktop -= 1;
    }
}

pub(crate) fn BotEmptyGoalStack(goalstate: c_int, goalai: &mut GoalState) {
    let Some(h) = BotGoalStateFromHandle(goalstate, goalai) else {
        return;
    };
    gstate(goalai, h).goalstacktop = 0;
}

pub(crate) fn BotGetTopGoal(goalstate: c_int, goal: &mut bot_goal_t, goalai: &mut GoalState) -> c_int {
    let Some(h) = BotGoalStateFromHandle(goalstate, goalai) else {
        return qfalse;
    };
    let gs = gstate(goalai, h);
    if gs.goalstacktop == 0 {
        return qfalse;
    }
    *goal = gs.goalstack[gs.goalstacktop as usize];
    qtrue
}

pub(crate) fn BotGetSecondGoal(goalstate: c_int, goal: &mut bot_goal_t, goalai: &mut GoalState) -> c_int {
    let Some(h) = BotGoalStateFromHandle(goalstate, goalai) else {
        return qfalse;
    };
    let gs = gstate(goalai, h);
    if gs.goalstacktop <= 1 {
        return qfalse;
    }
    *goal = gs.goalstack[(gs.goalstacktop - 1) as usize];
    qtrue
}

/// The goal for the chosen level item, put on the goal stack and avoided
/// for a while (the common end of `BotChooseLTGItem` and
/// `BotChooseNBGItem`).
fn push_item_goal(goalstate: c_int, bestitem: LevelItemIdx, bl: &mut BotLibState) {
    let mut goal: bot_goal_t = q3zero::zeroed();
    let avoidtime: f32;
    let now = AAS_Time(&mut bl.aas);
    let goalai = &mut bl.goal;

    //create a bot goal for this item
    let best = goalai.levelitemheap[bestitem];
    let Some(ic) = &goalai.itemconfig else {
        return;
    };
    let iteminfo = &ic.iteminfo[best.iteminfo as usize];
    VectorCopy(&best.goalorigin, &mut goal.origin);
    VectorCopy(&iteminfo.mins, &mut goal.mins);
    VectorCopy(&iteminfo.maxs, &mut goal.maxs);
    goal.areanum = best.goalareanum;
    goal.entitynum = best.entitynum;
    goal.number = best.number;
    goal.flags = GFL_ITEM;
    if best.timeout != 0.0 {
        goal.flags |= GFL_DROPPED;
    }
    if best.flags & IFL_ROAM != 0 {
        goal.flags |= GFL_ROAM;
    }
    goal.iteminfo = best.iteminfo;
    //if it's a dropped item
    if best.timeout != 0.0 {
        avoidtime = AVOID_DROPPED_TIME;
    } else {
        let mut t = iteminfo.respawntime;
        if t == 0.0 {
            t = AVOID_DEFAULT_TIME;
        }
        if t < AVOID_MINIMUM_TIME {
            t = AVOID_MINIMUM_TIME;
        }
        avoidtime = t;
    }
    //add the chosen goal to the goals to avoid for a while
    if let Some(Some(gs)) = goalai.botgoalstates.get_mut(goalstate as usize) {
        BotAddToAvoidGoals(gs, best.number, avoidtime, now);
    }
    //push the goal on the stack
    BotPushGoal(goalstate, &goal, goalai);
}

/// The fuzzy weight of a level item for the goal searches: None when the
/// item is skipped.
fn item_weight(
    goalai: &GoalState,
    weightai: &WeightState,
    gs: &bot_goalstate_t,
    li: &levelitem_t,
    inventory: &[c_int],
) -> Option<f32> {
    if skip_for_gametype(li, goalai.g_gametype) {
        return None;
    }
    if li.flags & IFL_NOTBOT != 0 {
        return None;
    }
    //if the item is not in a possible goal area
    if li.goalareanum == 0 {
        return None;
    }
    //FIXME: is this a good thing? added this for items that never spawned into the game (f.i. CTF flags in obelisk)
    if li.entitynum == 0 && li.flags & IFL_ROAM == 0 {
        return None;
    }
    //get the fuzzy weight function for this item
    let ic = goalai.itemconfig.as_ref()?;
    let iteminfo = &ic.iteminfo[li.iteminfo as usize];
    let weightnum = *gs.itemweightindex.get(iteminfo.number as usize)?;
    if weightnum < 0 {
        return None;
    }

    let wc = weightai.config(gs.itemweightconfig?)?;
    let mut weight = FuzzyWeightUndecided(inventory, wc, weightnum);
    //HACK: to make dropped items more attractive
    // (droppedweight is NULL before BotSetupGoalAI: module doc)
    if li.timeout != 0.0 {
        if let Some(dw) = goalai.droppedweight {
            weight += dw.value();
        }
    }
    //use weight scale for item_botroam
    if li.flags & IFL_ROAM != 0 {
        weight *= li.weight;
    }
    Some(weight)
}

/// The area the bot is in, or the last with reachabilities (0: in solid).
fn goal_search_area(h: usize, origin: &vec3_t, bl: &mut BotLibState) -> c_int {
    //get the area the bot is in
    let client = gstate(&mut bl.goal, h).client;
    let mut areanum = BotReachabilityArea(origin, client, bl);
    //if the bot is in solid or if the area the bot is in has no reachability links
    if areanum == 0 || AAS_AreaReachability(areanum, &mut bl.aas) == 0 {
        //use the last valid area the bot was in
        areanum = gstate(&mut bl.goal, h).lastreachabilityarea;
    }
    //remember the last area with reachabilities the bot was in
    gstate(&mut bl.goal, h).lastreachabilityarea = areanum;
    areanum
}

pub(crate) fn BotChooseLTGItem(
    goalstate: c_int,
    origin: &vec3_t,
    inventory: &[c_int],
    travelflags: c_int,
    bl: &mut BotLibState,
) -> c_int {
    let Some(h) = BotGoalStateFromHandle(goalstate, &bl.goal) else {
        return qfalse;
    };
    if gstate(&mut bl.goal, h).itemweightconfig.is_none() {
        return qfalse;
    }
    let areanum = goal_search_area(h, origin, bl);
    //if still in solid
    if areanum == 0 {
        return qfalse;
    }
    //the item configuration
    if bl.goal.itemconfig.is_none() {
        return qfalse;
    }
    //best weight and item so far
    let mut bestweight: f32 = 0.0;
    let mut bestitem: Option<LevelItemIdx> = None;
    //go through the items in the level
    let BotLibState { goal: goalai, weight: weightai, aas, .. } = bl;
    let Some(gs) = goalai.botgoalstates[h].as_ref() else {
        return qfalse;
    };
    let mut li = goalai.levelitems;
    while let Some(cur) = li {
        let item = &goalai.levelitemheap[cur];
        li = item.next;
        let Some(mut weight) = item_weight(goalai, weightai, gs, item, inventory) else {
            continue;
        };
        //
        if weight > 0.0 {
            //get the travel time towards the goal area
            let t = AAS_AreaTravelTimeToGoalArea(areanum, origin, item.goalareanum, travelflags, aas);
            //if the goal is reachable
            if t > 0 {
                //if this item won't respawn before we get there
                let avoidtime = avoid_goal_time(gs, item.number, AAS_Time(aas));
                if avoidtime as f64 - t as f64 * 0.009 > 0.0 {
                    continue;
                }
                //
                weight = (weight as f64 / (t as f32 as f64 * TRAVELTIME_SCALE)) as f32;
                //
                if weight > bestweight {
                    bestweight = weight;
                    bestitem = Some(cur);
                }
            }
        }
    }
    //if no goal item found
    let Some(bestitem) = bestitem else {
        return qfalse;
    };
    push_item_goal(goalstate, bestitem, bl);
    //
    qtrue
}

pub(crate) fn BotChooseNBGItem(
    goalstate: c_int,
    origin: &vec3_t,
    inventory: &[c_int],
    travelflags: c_int,
    ltg: Option<&bot_goal_t>,
    maxtime: f32,
    bl: &mut BotLibState,
) -> c_int {
    let Some(h) = BotGoalStateFromHandle(goalstate, &bl.goal) else {
        return qfalse;
    };
    if gstate(&mut bl.goal, h).itemweightconfig.is_none() {
        return qfalse;
    }
    let areanum = goal_search_area(h, origin, bl);
    //if still in solid
    if areanum == 0 {
        return qfalse;
    }
    //
    let ltg_time = match ltg {
        Some(ltg) => AAS_AreaTravelTimeToGoalArea(areanum, origin, ltg.areanum, travelflags, &mut bl.aas),
        None => 99999,
    };
    //the item configuration
    if bl.goal.itemconfig.is_none() {
        return qfalse;
    }
    //best weight and item so far
    let mut bestweight: f32 = 0.0;
    let mut bestitem: Option<LevelItemIdx> = None;
    //go through the items in the level
    let BotLibState { goal: goalai, weight: weightai, aas, .. } = bl;
    let Some(gs) = goalai.botgoalstates[h].as_ref() else {
        return qfalse;
    };
    let mut li = goalai.levelitems;
    while let Some(cur) = li {
        let item = &goalai.levelitemheap[cur];
        li = item.next;
        let Some(mut weight) = item_weight(goalai, weightai, gs, item, inventory) else {
            continue;
        };
        //
        if weight > 0.0 {
            //get the travel time towards the goal area
            let mut t = AAS_AreaTravelTimeToGoalArea(areanum, origin, item.goalareanum, travelflags, aas);
            //if the goal is reachable
            if t > 0 && (t as f32) < maxtime {
                //if this item won't respawn before we get there
                let avoidtime = avoid_goal_time(gs, item.number, AAS_Time(aas));
                if avoidtime as f64 - t as f64 * 0.009 > 0.0 {
                    continue;
                }
                //
                weight = (weight as f64 / (t as f32 as f64 * TRAVELTIME_SCALE)) as f32;
                //
                if weight > bestweight {
                    t = 0;
                    if let (Some(ltg), true) = (ltg, item.timeout == 0.0) {
                        //get the travel time from the goal to the long term goal
                        t = AAS_AreaTravelTimeToGoalArea(item.goalareanum, &item.goalorigin, ltg.areanum, travelflags, aas);
                    }
                    //if the travel back is possible and doesn't take too long
                    if t <= ltg_time {
                        bestweight = weight;
                        bestitem = Some(cur);
                    }
                }
            }
        }
    }
    //if no goal item found
    let Some(bestitem) = bestitem else {
        return qfalse;
    };
    push_item_goal(goalstate, bestitem, bl);
    //
    qtrue
}

pub(crate) fn BotTouchingGoal(origin: &vec3_t, goal: &bot_goal_t, aasworld: &mut AasWorld) -> c_int {
    let mut boxmins: vec3_t = [0.0; 3];
    let mut boxmaxs: vec3_t = [0.0; 3];
    let mut absmins: vec3_t = [0.0; 3];
    let mut absmaxs: vec3_t = [0.0; 3];
    let safety_maxs: vec3_t = [0.0, 0.0, 0.0]; //{4, 4, 10};
    let safety_mins: vec3_t = [0.0, 0.0, 0.0]; //{-4, -4, 0};

    AAS_PresenceTypeBoundingBox(PRESENCE_NORMAL, &mut boxmins, &mut boxmaxs, aasworld);
    VectorSubtract(&goal.mins, &boxmaxs, &mut absmins);
    VectorSubtract(&goal.maxs, &boxmins, &mut absmaxs);
    let t = absmins;
    VectorAdd(&t, &goal.origin, &mut absmins);
    let t = absmaxs;
    VectorAdd(&t, &goal.origin, &mut absmaxs);
    //make the box a little smaller for safety
    let t = absmaxs;
    VectorSubtract(&t, &safety_maxs, &mut absmaxs);
    let t = absmins;
    VectorSubtract(&t, &safety_mins, &mut absmins);

    for i in 0..3 {
        if origin[i] < absmins[i] || origin[i] > absmaxs[i] {
            return qfalse;
        }
    }
    qtrue
}

pub(crate) fn BotItemGoalInVisButNotVisible(
    viewer: c_int,
    eye: &vec3_t,
    _viewangles: &vec3_t,
    goal: &bot_goal_t,
    aasworld: &mut AasWorld,
) -> c_int {
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();
    let mut middle: vec3_t = [0.0; 3];

    if goal.flags & GFL_ITEM == 0 {
        return qfalse;
    }
    //
    VectorAdd(&goal.mins, &goal.mins, &mut middle);
    let t = middle;
    VectorScale_d(&t, 0.5, &mut middle);
    let t = middle;
    VectorAdd(&goal.origin, &t, &mut middle);
    //
    let trace = AAS_Trace(eye, &vec3_origin, &vec3_origin, &middle, viewer, CONTENTS_SOLID);
    //if the goal middle point is visible
    if trace.fraction >= 1.0 {
        //the goal entity number doesn't have to be valid
        //just assume it's valid
        if goal.entitynum <= 0 {
            return qfalse;
        }
        //
        //if the entity data isn't valid
        AAS_EntityInfo(goal.entitynum, &mut entinfo, aasworld);
        //NOTE: for some wacko reason entities are sometimes
        // not updated
        //if (!entinfo.valid) return qtrue;
        if (entinfo.ltime as f64) < AAS_Time(aasworld) as f64 - 0.5 {
            return qtrue;
        }
    }
    qfalse
}

pub(crate) fn BotResetGoalState(goalstate: c_int, goalai: &mut GoalState) {
    let Some(h) = BotGoalStateFromHandle(goalstate, goalai) else {
        return;
    };
    let gs = gstate(goalai, h);
    gs.goalstack = [bot_goal_t::default(); MAX_GOALSTACK as usize];
    gs.goalstacktop = 0;
    BotResetAvoidGoals(goalstate, goalai);
}

pub(crate) fn BotLoadItemWeights(goalstate: c_int, filename: &CStr, bl: &mut BotLibState) -> c_int {
    let Some(h) = BotGoalStateFromHandle(goalstate, &bl.goal) else {
        return BLERR_CANNOTLOADITEMWEIGHTS;
    };
    //load the weight configuration
    let cfg = ReadWeightConfig(filename, &mut bl.weight, &mut bl.precomp);
    gstate(&mut bl.goal, h).itemweightconfig = cfg;
    let Some(cfg) = cfg else {
        bprint!(PRT_FATAL, "couldn't load weights\n");
        return BLERR_CANNOTLOADITEMWEIGHTS;
    };
    //if there's no item configuration
    let Some(ic) = &bl.goal.itemconfig else {
        return BLERR_CANNOTLOADITEMWEIGHTS;
    };
    //create the item weight index
    let Some(wc) = bl.weight.config(cfg) else {
        return BLERR_CANNOTLOADITEMWEIGHTS;
    };
    let index = ItemWeightIndex(wc, ic);
    gstate(&mut bl.goal, h).itemweightindex = index;
    //everything went ok
    BLERR_NOERROR
}

pub(crate) fn BotFreeItemWeights(goalstate: c_int, bl: &mut BotLibState) {
    let Some(h) = BotGoalStateFromHandle(goalstate, &bl.goal) else {
        return;
    };
    free_item_weights(gstate(&mut bl.goal, h), &mut bl.weight);
}

fn free_item_weights(gs: &mut bot_goalstate_t, weightai: &mut WeightState) {
    // (the C leaves both pointing at what it freed: module doc)
    if let Some(cfg) = gs.itemweightconfig.take() {
        FreeWeightConfig(cfg, weightai);
    }
    gs.itemweightindex = Vec::new();
}

pub(crate) fn BotAllocGoalState(client: c_int, goalai: &mut GoalState) -> c_int {
    for i in 1..=MAX_CLIENTS {
        if goalai.botgoalstates[i].is_none() {
            goalai.botgoalstates[i] = Some(bot_goalstate_t {
                itemweightconfig: None,
                itemweightindex: Vec::new(),
                client,
                lastreachabilityarea: 0,
                goalstack: [bot_goal_t::default(); MAX_GOALSTACK as usize],
                goalstacktop: 0,
                avoidgoals: [0; MAX_AVOIDGOALS as usize],
                avoidgoaltimes: [0.0; MAX_AVOIDGOALS as usize],
            });
            return i as c_int;
        }
    }
    0
}

pub(crate) fn BotFreeGoalState(handle: c_int, bl: &mut BotLibState) {
    if handle <= 0 || handle > MAX_CLIENTS as c_int {
        bprint!(PRT_FATAL, "goal state handle %d out of range\n", handle);
        return;
    }
    if bl.goal.botgoalstates[handle as usize].is_none() {
        bprint!(PRT_FATAL, "invalid goal state handle %d\n", handle);
        return;
    }
    BotFreeItemWeights(handle, bl);
    bl.goal.botgoalstates[handle as usize] = None;
}

pub(crate) fn BotSetupGoalAI(bl: &mut BotLibState) -> c_int {
    let goalai = &mut bl.goal;
    //check if teamplay is on
    goalai.g_gametype = c_ftoi(LibVarValue(cs!("g_gametype"), cs!("0")));
    //item configuration file
    let filename = LibVarString(cs!("itemconfig"), cs!("items.c"));
    //load the item configuration
    goalai.itemconfig = LoadItemConfig(&filename, &mut bl.precomp);
    if goalai.itemconfig.is_none() {
        bprint!(PRT_FATAL, "couldn't load item config\n");
        return BLERR_CANNOTLOADITEMCONFIG;
    }
    //
    goalai.droppedweight = Some(LibVar(cs!("droppedweight"), cs!("1000")));
    //everything went ok
    BLERR_NOERROR
}

pub(crate) fn BotShutdownGoalAI(bl: &mut BotLibState) {
    let goalai = &mut bl.goal;
    goalai.itemconfig = None;
    goalai.levelitemheap = Vec::new();
    goalai.freelevelitems = None;
    goalai.levelitems = None;
    goalai.numlevelitems = 0;

    BotFreeInfoEntities(goalai);

    for i in 1..=MAX_CLIENTS {
        if bl.goal.botgoalstates[i].is_some() {
            BotFreeGoalState(i as c_int, bl);
        }
    }
}
