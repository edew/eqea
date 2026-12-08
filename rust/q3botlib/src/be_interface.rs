//! be_interface.c: the botlib's interface to the engine. `GetBotLibAPI`
//! takes the engine's import table (`botimport`) and fills the export
//! table with the botlib's entry points; the library globals live here.
//!
//! Found in the C: `Export_BotLibVarGet` with a size below 1 writes before
//! the buffer; the port writes nothing then. `BotExportTest` only does
//! something with DEBUG, which the engine does not define: it returns 0.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_long};

use crate::be_aas_bspq3::*;
use crate::be_aas_entity::*;
use crate::be_aas_main::*;
use crate::be_aas_move::*;
use crate::be_aas_reach::*;
use crate::be_aas_route::*;
use crate::be_aas_routealt::*;
use crate::be_aas_sample::*;
use crate::be_ai_char::*;
use crate::be_ai_chat::*;
use crate::be_ai_gen::*;
use crate::be_ai_goal::*;
use crate::be_ai_move::*;
use crate::be_ai_weap::*;
use crate::be_ai_weight::*;
use crate::be_ea::*;
use crate::l_libvar::*;
use crate::l_log::*;
use crate::l_precomp::*;
use crate::shared::*;

/// library globals in a structure
#[no_mangle]
pub static mut botlibglobals: botlib_globals_t = unsafe { std::mem::zeroed() };

#[no_mangle]
pub static mut be_botlib_export: botlib_export_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut botimport: botlib_import_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut bot_developer: c_int = 0;
/// qtrue if the library is setup
#[no_mangle]
pub static mut botlibsetup: c_int = 0;

extern "C" {
    fn clock() -> c_long;
}
const CLOCKS_PER_SEC: c_long = 1_000_000;

#[no_mangle]
pub unsafe extern "C" fn Sys_MilliSeconds() -> c_int {
    (clock().wrapping_mul(1000) / CLOCKS_PER_SEC) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn ValidClientNumber(num: c_int, str_: *mut c_char) -> qboolean {
    if num < 0 || num > botlibglobals.maxclients {
        //weird: the disabled stuff results in a crash
        bprint!(PRT_ERROR, "%s: invalid client number %d, [0, %d]\n", str_, num, botlibglobals.maxclients);
        return 0;
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn ValidEntityNumber(num: c_int, str_: *mut c_char) -> qboolean {
    if num < 0 || num > botlibglobals.maxentities {
        bprint!(PRT_ERROR, "%s: invalid entity number %d, [0, %d]\n", str_, num, botlibglobals.maxentities);
        return 0;
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn BotLibSetup(str_: *mut c_char) -> qboolean {
    if botlibglobals.botlibsetup == 0 {
        bprint!(PRT_ERROR, "%s: bot library used before being setup\n", str_);
        return 0;
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn Export_BotLibSetup() -> c_int {
    bot_developer = LibVarGetValue(cs!("bot_developer")) as c_int;
    std::ptr::write_bytes(std::ptr::addr_of_mut!(botlibglobals), 0, 1);
    Log_Open(cs!("botlib.log"));
    bprint!(PRT_MESSAGE, "------- BotLib Initialization -------\n");
    botlibglobals.maxclients = q3shared::c_ftoi(LibVarValue(cs!("maxclients"), cs!("128")));
    botlibglobals.maxentities = q3shared::c_ftoi(LibVarValue(cs!("maxentities"), cs!("1024")));

    let mut errnum = AAS_Setup(); //be_aas_main.c
    if errnum != BLERR_NOERROR {
        return errnum;
    }
    errnum = EA_Setup(); //be_ea.c
    if errnum != BLERR_NOERROR {
        return errnum;
    }
    errnum = BotSetupWeaponAI(); //be_ai_weap.c
    if errnum != BLERR_NOERROR {
        return errnum;
    }
    errnum = BotSetupGoalAI(); //be_ai_goal.c
    if errnum != BLERR_NOERROR {
        return errnum;
    }
    errnum = BotSetupChatAI(); //be_ai_chat.c
    if errnum != BLERR_NOERROR {
        return errnum;
    }
    errnum = BotSetupMoveAI(); //be_ai_move.c
    if errnum != BLERR_NOERROR {
        return errnum;
    }
    botlibsetup = 1;
    botlibglobals.botlibsetup = 1;
    BLERR_NOERROR
}

#[no_mangle]
pub unsafe extern "C" fn Export_BotLibShutdown() -> c_int {
    if BotLibSetup(cs!("BotLibShutdown")) == 0 {
        return BLERR_LIBRARYNOTSETUP;
    }
    BotShutdownChatAI(); //be_ai_chat.c
    BotShutdownMoveAI(); //be_ai_move.c
    BotShutdownGoalAI(); //be_ai_goal.c
    BotShutdownWeaponAI(); //be_ai_weap.c
    BotShutdownWeights(); //be_ai_weight.c
    BotShutdownCharacters(); //be_ai_char.c
    //shut down aas
    AAS_Shutdown();
    //shut down bot elemantary actions
    EA_Shutdown();
    //free all libvars
    LibVarDeAllocAll();
    //remove all global defines from the pre compiler
    PC_RemoveAllGlobalDefines();
    //shut down library log file
    Log_Shutdown();
    botlibsetup = 0;
    botlibglobals.botlibsetup = 0;
    // print any files still open
    PC_CheckOpenSourceHandles();
    BLERR_NOERROR
}

#[no_mangle]
pub unsafe extern "C" fn Export_BotLibVarSet(var_name: *mut c_char, value: *mut c_char) -> c_int {
    LibVarSet(var_name, value);
    BLERR_NOERROR
}

#[no_mangle]
pub unsafe extern "C" fn Export_BotLibVarGet(var_name: *mut c_char, value: *mut c_char, size: c_int) -> c_int {
    let varvalue = LibVarGetString(var_name);
    if size >= 1 {
        crate::shared::strncpy(value, varvalue, (size - 1) as usize);
        *value.add((size - 1) as usize) = 0;
    }
    BLERR_NOERROR
}

#[no_mangle]
pub unsafe extern "C" fn Export_BotLibStartFrame(time: f32) -> c_int {
    if BotLibSetup(cs!("BotStartFrame")) == 0 {
        return BLERR_LIBRARYNOTSETUP;
    }
    AAS_StartFrame(time)
}

#[no_mangle]
pub unsafe extern "C" fn Export_BotLibLoadMap(mapname: *const c_char) -> c_int {
    if BotLibSetup(cs!("BotLoadMap")) == 0 {
        return BLERR_LIBRARYNOTSETUP;
    }
    bprint!(PRT_MESSAGE, "------------ Map Loading ------------\n");
    //startup AAS for the current map, model and sound index
    let errnum = AAS_LoadMap(mapname);
    if errnum != BLERR_NOERROR {
        return errnum;
    }
    //initialize the items in the level
    BotInitLevelItems(); //be_ai_goal.h
    BotSetBrushModelTypes(); //be_ai_move.h
    bprint!(PRT_MESSAGE, "-------------------------------------\n");
    BLERR_NOERROR
}

#[no_mangle]
pub unsafe extern "C" fn Export_BotLibUpdateEntity(ent: c_int, state: *mut bot_entitystate_t) -> c_int {
    if BotLibSetup(cs!("BotUpdateEntity")) == 0 {
        return BLERR_LIBRARYNOTSETUP;
    }
    if ValidEntityNumber(ent, cs!("BotUpdateEntity")) == 0 {
        return BLERR_INVALIDENTITYNUMBER;
    }
    AAS_UpdateEntity(ent, state)
}

#[no_mangle]
pub unsafe extern "C" fn BotExportTest(_parm0: c_int, _parm1: *mut c_char, _parm2: *mut f32, _parm3: *mut f32) -> c_int {
    0
}

/// An exported function for the export table (type-checked against the
/// slot's prototype).
macro_rules! slot {
    ($f:expr) => {
        Some($f)
    };
}

unsafe fn Init_AAS_Export(aas: *mut aas_export_t) {
    let aas = &mut *aas;
    // be_aas_entity.c
    aas.AAS_EntityInfo = slot!(AAS_EntityInfo);
    // be_aas_main.c
    aas.AAS_Initialized = slot!(AAS_Initialized);
    aas.AAS_PresenceTypeBoundingBox = slot!(AAS_PresenceTypeBoundingBox);
    aas.AAS_Time = slot!(AAS_Time);
    // be_aas_sample.c
    aas.AAS_PointAreaNum = slot!(AAS_PointAreaNum);
    aas.AAS_PointReachabilityAreaIndex = slot!(AAS_PointReachabilityAreaIndex);
    aas.AAS_TraceAreas = slot!(AAS_TraceAreas);
    aas.AAS_BBoxAreas = slot!(AAS_BBoxAreas);
    aas.AAS_AreaInfo = slot!(AAS_AreaInfo);
    // be_aas_bspq3.c
    aas.AAS_PointContents = slot!(AAS_PointContents);
    aas.AAS_NextBSPEntity = slot!(AAS_NextBSPEntity);
    aas.AAS_ValueForBSPEpairKey = slot!(AAS_ValueForBSPEpairKey);
    aas.AAS_VectorForBSPEpairKey = slot!(AAS_VectorForBSPEpairKey);
    aas.AAS_FloatForBSPEpairKey = slot!(AAS_FloatForBSPEpairKey);
    aas.AAS_IntForBSPEpairKey = slot!(AAS_IntForBSPEpairKey);
    // be_aas_reach.c
    aas.AAS_AreaReachability = slot!(AAS_AreaReachability);
    // be_aas_route.c
    aas.AAS_AreaTravelTimeToGoalArea = slot!(AAS_AreaTravelTimeToGoalArea);
    aas.AAS_EnableRoutingArea = slot!(AAS_EnableRoutingArea);
    aas.AAS_PredictRoute = slot!(AAS_PredictRoute);
    // be_aas_altroute.c
    aas.AAS_AlternativeRouteGoals = slot!(AAS_AlternativeRouteGoals);
    // be_aas_move.c
    aas.AAS_Swimming = slot!(AAS_Swimming);
    aas.AAS_PredictClientMovement = slot!(AAS_PredictClientMovement);
}

unsafe fn Init_EA_Export(ea: *mut ea_export_t) {
    let ea = &mut *ea;
    //ClientCommand elementary actions
    ea.EA_Command = slot!(EA_Command);
    ea.EA_Say = slot!(EA_Say);
    ea.EA_SayTeam = slot!(EA_SayTeam);
    ea.EA_Action = slot!(EA_Action);
    ea.EA_Gesture = slot!(EA_Gesture);
    ea.EA_Talk = slot!(EA_Talk);
    ea.EA_Attack = slot!(EA_Attack);
    ea.EA_Use = slot!(EA_Use);
    ea.EA_Respawn = slot!(EA_Respawn);
    ea.EA_Crouch = slot!(EA_Crouch);
    ea.EA_MoveUp = slot!(EA_MoveUp);
    ea.EA_MoveDown = slot!(EA_MoveDown);
    ea.EA_MoveForward = slot!(EA_MoveForward);
    ea.EA_MoveBack = slot!(EA_MoveBack);
    ea.EA_MoveLeft = slot!(EA_MoveLeft);
    ea.EA_MoveRight = slot!(EA_MoveRight);
    ea.EA_SelectWeapon = slot!(EA_SelectWeapon);
    ea.EA_Jump = slot!(EA_Jump);
    ea.EA_DelayedJump = slot!(EA_DelayedJump);
    ea.EA_Move = slot!(EA_Move);
    ea.EA_View = slot!(EA_View);
    ea.EA_GetInput = slot!(EA_GetInput);
    ea.EA_EndRegular = slot!(EA_EndRegular);
    ea.EA_ResetInput = slot!(EA_ResetInput);
}

unsafe fn Init_AI_Export(ai: *mut ai_export_t) {
    let ai = &mut *ai;
    // be_ai_char.h
    ai.BotLoadCharacter = slot!(BotLoadCharacter);
    ai.BotFreeCharacter = slot!(BotFreeCharacter);
    ai.Characteristic_Float = slot!(Characteristic_Float);
    ai.Characteristic_BFloat = slot!(Characteristic_BFloat);
    ai.Characteristic_Integer = slot!(Characteristic_Integer);
    ai.Characteristic_BInteger = slot!(Characteristic_BInteger);
    ai.Characteristic_String = slot!(Characteristic_String);
    // be_ai_chat.h
    ai.BotAllocChatState = slot!(BotAllocChatState);
    ai.BotFreeChatState = slot!(BotFreeChatState);
    ai.BotQueueConsoleMessage = slot!(BotQueueConsoleMessage);
    ai.BotRemoveConsoleMessage = slot!(BotRemoveConsoleMessage);
    ai.BotNextConsoleMessage = slot!(BotNextConsoleMessage);
    ai.BotNumConsoleMessages = slot!(BotNumConsoleMessages);
    ai.BotInitialChat = slot!(BotInitialChat);
    ai.BotNumInitialChats = slot!(BotNumInitialChats);
    ai.BotReplyChat = slot!(BotReplyChat);
    ai.BotChatLength = slot!(BotChatLength);
    ai.BotEnterChat = slot!(BotEnterChat);
    ai.BotGetChatMessage = slot!(BotGetChatMessage);
    ai.StringContains = slot!(StringContains);
    ai.BotFindMatch = slot!(BotFindMatch);
    ai.BotMatchVariable = slot!(BotMatchVariable);
    ai.UnifyWhiteSpaces = slot!(UnifyWhiteSpaces);
    ai.BotReplaceSynonyms = slot!(BotReplaceSynonyms);
    ai.BotLoadChatFile = slot!(BotLoadChatFile);
    ai.BotSetChatGender = slot!(BotSetChatGender);
    ai.BotSetChatName = slot!(BotSetChatName);
    // be_ai_goal.h
    ai.BotResetGoalState = slot!(BotResetGoalState);
    ai.BotResetAvoidGoals = slot!(BotResetAvoidGoals);
    ai.BotRemoveFromAvoidGoals = slot!(BotRemoveFromAvoidGoals);
    ai.BotPushGoal = slot!(BotPushGoal);
    ai.BotPopGoal = slot!(BotPopGoal);
    ai.BotEmptyGoalStack = slot!(BotEmptyGoalStack);
    ai.BotDumpAvoidGoals = slot!(BotDumpAvoidGoals);
    ai.BotDumpGoalStack = slot!(BotDumpGoalStack);
    ai.BotGoalName = slot!(BotGoalName);
    ai.BotGetTopGoal = slot!(BotGetTopGoal);
    ai.BotGetSecondGoal = slot!(BotGetSecondGoal);
    ai.BotChooseLTGItem = slot!(BotChooseLTGItem);
    ai.BotChooseNBGItem = slot!(BotChooseNBGItem);
    ai.BotTouchingGoal = slot!(BotTouchingGoal);
    ai.BotItemGoalInVisButNotVisible = slot!(BotItemGoalInVisButNotVisible);
    ai.BotGetLevelItemGoal = slot!(BotGetLevelItemGoal);
    ai.BotGetNextCampSpotGoal = slot!(BotGetNextCampSpotGoal);
    ai.BotGetMapLocationGoal = slot!(BotGetMapLocationGoal);
    ai.BotAvoidGoalTime = slot!(BotAvoidGoalTime);
    ai.BotSetAvoidGoalTime = slot!(BotSetAvoidGoalTime);
    ai.BotInitLevelItems = slot!(BotInitLevelItems);
    ai.BotUpdateEntityItems = slot!(BotUpdateEntityItems);
    ai.BotLoadItemWeights = slot!(BotLoadItemWeights);
    ai.BotFreeItemWeights = slot!(BotFreeItemWeights);
    ai.BotInterbreedGoalFuzzyLogic = slot!(BotInterbreedGoalFuzzyLogic);
    ai.BotSaveGoalFuzzyLogic = slot!(BotSaveGoalFuzzyLogic);
    ai.BotMutateGoalFuzzyLogic = slot!(BotMutateGoalFuzzyLogic);
    ai.BotAllocGoalState = slot!(BotAllocGoalState);
    ai.BotFreeGoalState = slot!(BotFreeGoalState);
    // be_ai_move.h
    ai.BotResetMoveState = slot!(BotResetMoveState);
    ai.BotMoveToGoal = slot!(BotMoveToGoal);
    ai.BotMoveInDirection = slot!(BotMoveInDirection);
    ai.BotResetAvoidReach = slot!(BotResetAvoidReach);
    ai.BotResetLastAvoidReach = slot!(BotResetLastAvoidReach);
    ai.BotReachabilityArea = slot!(BotReachabilityArea);
    ai.BotMovementViewTarget = slot!(BotMovementViewTarget);
    ai.BotPredictVisiblePosition = slot!(BotPredictVisiblePosition);
    ai.BotAllocMoveState = slot!(BotAllocMoveState);
    ai.BotFreeMoveState = slot!(BotFreeMoveState);
    ai.BotInitMoveState = slot!(BotInitMoveState);
    ai.BotAddAvoidSpot = slot!(BotAddAvoidSpot);
    // be_ai_weap.h
    ai.BotChooseBestFightWeapon = slot!(BotChooseBestFightWeapon);
    ai.BotGetWeaponInfo = slot!(BotGetWeaponInfo);
    ai.BotLoadWeaponWeights = slot!(BotLoadWeaponWeights);
    ai.BotAllocWeaponState = slot!(BotAllocWeaponState);
    ai.BotFreeWeaponState = slot!(BotFreeWeaponState);
    ai.BotResetWeaponState = slot!(BotResetWeaponState);
    // be_ai_gen.h
    ai.GeneticParentsAndChildSelection = slot!(GeneticParentsAndChildSelection);
}

/// The engine's entry point: the import table in, the export table out
/// (NULL for another API version).
#[no_mangle]
pub unsafe extern "C" fn GetBotLibAPI(apiVersion: c_int, import: *mut botlib_import_t) -> *mut botlib_export_t {
    botimport = *import;
    std::ptr::write_bytes(std::ptr::addr_of_mut!(be_botlib_export), 0, 1);
    if apiVersion != BOTLIB_API_VERSION {
        bprint!(PRT_ERROR, "Mismatched BOTLIB_API_VERSION: expected %i, got %i\n", BOTLIB_API_VERSION, apiVersion);
        return std::ptr::null_mut();
    }
    Init_AAS_Export(std::ptr::addr_of_mut!(be_botlib_export.aas));
    Init_EA_Export(std::ptr::addr_of_mut!(be_botlib_export.ea));
    Init_AI_Export(std::ptr::addr_of_mut!(be_botlib_export.ai));
    let e = &mut *std::ptr::addr_of_mut!(be_botlib_export);
    e.BotLibSetup = slot!(Export_BotLibSetup);
    e.BotLibShutdown = slot!(Export_BotLibShutdown);
    e.BotLibVarSet = slot!(Export_BotLibVarSet);
    e.BotLibVarGet = slot!(Export_BotLibVarGet);
    e.PC_AddGlobalDefine = slot!(PC_AddGlobalDefine);
    e.PC_LoadSourceHandle = slot!(PC_LoadSourceHandle);
    e.PC_FreeSourceHandle = slot!(PC_FreeSourceHandle);
    e.PC_ReadTokenHandle = slot!(PC_ReadTokenHandle);
    e.PC_SourceFileAndLine = slot!(PC_SourceFileAndLine);
    e.BotLibStartFrame = slot!(Export_BotLibStartFrame);
    e.BotLibLoadMap = slot!(Export_BotLibLoadMap);
    e.BotLibUpdateEntity = slot!(Export_BotLibUpdateEntity);
    e.Test = slot!(BotExportTest);
    std::ptr::addr_of_mut!(be_botlib_export)
}
