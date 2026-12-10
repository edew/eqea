//! be_interface.c: the botlib's interface to the engine, as Rust traits:
//! `GetBotLibAPI` takes the engine's imports (`BotImport`, botlib.h's
//! botlib_import_t) and gives the botlib's entry points (`BotLib`,
//! botlib_export_t); the library globals live here. The C function-pointer
//! tables are c_abi.rs's, for the comparisons with id's C botlib.
//!
//! Found in the C: `Export_BotLibVarGet` with a size below 1 writes before
//! the buffer; the port writes nothing then. `BotExportTest` only does
//! something with DEBUG, which the engine does not define: it returns 0.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_long, c_ulong, c_void, CStr};
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

use q3shared::global::Global;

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

/// be_interface.c's library globals (`botlibglobals`, a botlib_globals_t
/// whose `time` nothing uses): set by BotLibSetup and BotLibShutdown and
/// read from everywhere below them, so atomics rather than a state passed
/// down. (The C's separate `botlibsetup` is only ever written: gone.)
pub(crate) struct BotLibGlobals {
    /// qtrue if the library is setup
    pub botlibsetup: AtomicI32,
    pub maxentities: AtomicI32,
    pub maxclients: AtomicI32,
}

impl BotLibGlobals {
    pub(crate) fn maxclients(&self) -> c_int {
        self.maxclients.load(Relaxed)
    }
}

pub(crate) static botlibglobals: BotLibGlobals =
    BotLibGlobals { botlibsetup: AtomicI32::new(0), maxentities: AtomicI32::new(0), maxclients: AtomicI32::new(0) };

static BOT_DEVELOPER: AtomicI32 = AtomicI32::new(0);

/// be_interface.c's `bot_developer`
#[inline]
pub(crate) fn bot_developer() -> c_int {
    BOT_DEVELOPER.load(Relaxed)
}

extern "C" {
    fn clock() -> c_long;
}
const CLOCKS_PER_SEC: c_long = 1_000_000;

pub(crate) unsafe fn Sys_MilliSeconds() -> c_int {
    (clock().wrapping_mul(1000) / CLOCKS_PER_SEC) as c_int
}

pub(crate) unsafe fn ValidEntityNumber(num: c_int, str_: *mut c_char) -> qboolean {
    let maxentities = botlibglobals.maxentities.load(Relaxed);
    if num < 0 || num > maxentities {
        bprint!(PRT_ERROR, "%s: invalid entity number %d, [0, %d]\n", str_, num, maxentities);
        return 0;
    }
    1
}

pub(crate) unsafe fn BotLibSetup(str_: *mut c_char) -> qboolean {
    if botlibglobals.botlibsetup.load(Relaxed) == 0 {
        bprint!(PRT_ERROR, "%s: bot library used before being setup\n", str_);
        return 0;
    }
    1
}

pub(crate) unsafe fn Export_BotLibSetup() -> c_int {
    BOT_DEVELOPER.store(LibVarGetValue(cs!("bot_developer")) as c_int, Relaxed);
    botlibglobals.botlibsetup.store(0, Relaxed);
    Log_Open(cs!("botlib.log"));
    bprint!(PRT_MESSAGE, "------- BotLib Initialization -------\n");
    botlibglobals.maxclients.store(q3shared::c_ftoi(LibVarValue(cs!("maxclients"), cs!("128"))), Relaxed);
    botlibglobals.maxentities.store(q3shared::c_ftoi(LibVarValue(cs!("maxentities"), cs!("1024"))), Relaxed);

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
    botlibglobals.botlibsetup.store(1, Relaxed);
    BLERR_NOERROR
}

pub(crate) unsafe fn Export_BotLibShutdown() -> c_int {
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
    botlibglobals.botlibsetup.store(0, Relaxed);
    // print any files still open
    PC_CheckOpenSourceHandles();
    BLERR_NOERROR
}

pub(crate) unsafe fn Export_BotLibVarSet(var_name: *mut c_char, value: *mut c_char) -> c_int {
    LibVarSet(var_name, value);
    BLERR_NOERROR
}

pub(crate) unsafe fn Export_BotLibVarGet(var_name: *mut c_char, value: *mut c_char, size: c_int) -> c_int {
    let varvalue = LibVarGetString(var_name);
    if size >= 1 {
        crate::shared::strncpy(value, varvalue, (size - 1) as usize);
        *value.add((size - 1) as usize) = 0;
    }
    BLERR_NOERROR
}

pub(crate) unsafe fn Export_BotLibStartFrame(time: f32) -> c_int {
    if BotLibSetup(cs!("BotStartFrame")) == 0 {
        return BLERR_LIBRARYNOTSETUP;
    }
    AAS_StartFrame(time)
}

pub(crate) unsafe fn Export_BotLibLoadMap(mapname: *const c_char) -> c_int {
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

pub(crate) unsafe fn Export_BotLibUpdateEntity(ent: c_int, state: *mut bot_entitystate_t) -> c_int {
    if BotLibSetup(cs!("BotUpdateEntity")) == 0 {
        return BLERR_LIBRARYNOTSETUP;
    }
    if ValidEntityNumber(ent, cs!("BotUpdateEntity")) == 0 {
        return BLERR_INVALIDENTITYNUMBER;
    }
    AAS_UpdateEntity(ent, state)
}

pub(crate) unsafe fn BotExportTest(_parm0: c_int, _parm1: *mut c_char, _parm2: *mut f32, _parm3: *mut f32) -> c_int {
    0
}

// ---------------------------------------------------------------------------
// The interface: what the engine gives the botlib (`BotImport`, botlib.h's
// botlib_import_t) and what the botlib gives the engine (`BotLib`,
// botlib_export_t), under the C's names.

/// The engine's side of the botlib: botlib.h's `botlib_import_t` (sv_bot.c's
/// `BotImport_*` in the server), and `Com_Error`, which the C botlib calls
/// by name.
///
/// # Safety
/// The pointers are the C's, valid as botlib.h's prototypes say.
pub trait BotImport: Sync {
    /// `Print(type, fmt, ...)` with the message already formatted: as
    /// sv_bot.c's `vsnprintf` into `char str[2048]`, cut at 2047 bytes.
    unsafe fn Print(&self, type_: c_int, text: &CStr);
    /// `Com_Error(ERR_FATAL, "%s", text)`: does not return.
    unsafe fn Error(&self, text: &CStr) -> !;
    unsafe fn Trace(
        &self,
        trace: *mut bsp_trace_t,
        start: *mut vec_t,
        mins: *mut vec_t,
        maxs: *mut vec_t,
        end: *mut vec_t,
        passent: c_int,
        contentmask: c_int,
    );
    unsafe fn EntityTrace(
        &self,
        trace: *mut bsp_trace_t,
        start: *mut vec_t,
        mins: *mut vec_t,
        maxs: *mut vec_t,
        end: *mut vec_t,
        entnum: c_int,
        contentmask: c_int,
    );
    unsafe fn PointContents(&self, point: *mut vec_t) -> c_int;
    unsafe fn inPVS(&self, p1: *mut vec_t, p2: *mut vec_t) -> c_int;
    unsafe fn BSPEntityData(&self) -> *mut c_char;
    unsafe fn BSPModelMinsMaxsOrigin(
        &self,
        modelnum: c_int,
        angles: *mut vec_t,
        mins: *mut vec_t,
        maxs: *mut vec_t,
        origin: *mut vec_t,
    );
    unsafe fn BotClientCommand(&self, client: c_int, command: *mut c_char);
    unsafe fn GetMemory(&self, size: c_int) -> *mut c_void;
    unsafe fn FreeMemory(&self, ptr: *mut c_void);
    unsafe fn AvailableMemory(&self) -> c_int;
    unsafe fn HunkAlloc(&self, size: c_int) -> *mut c_void;
    unsafe fn FS_FOpenFile(&self, qpath: *const c_char, file: *mut fileHandle_t, mode: fsMode_t) -> c_int;
    unsafe fn FS_Read(&self, buffer: *mut c_void, len: c_int, f: fileHandle_t) -> c_int;
    unsafe fn FS_Write(&self, buffer: *const c_void, len: c_int, f: fileHandle_t) -> c_int;
    unsafe fn FS_FCloseFile(&self, f: fileHandle_t);
    unsafe fn FS_Seek(&self, f: fileHandle_t, offset: c_long, origin: c_int) -> c_int;
    unsafe fn DebugLineCreate(&self) -> c_int;
    unsafe fn DebugLineDelete(&self, line: c_int);
    unsafe fn DebugLineShow(&self, line: c_int, start: *mut vec_t, end: *mut vec_t, color: c_int);
    unsafe fn DebugPolygonCreate(&self, color: c_int, numPoints: c_int, points: *mut vec3_t) -> c_int;
    unsafe fn DebugPolygonDelete(&self, id: c_int);
}

/// The engine's imports, from GetBotLibAPI on (which alone writes it).
static IMPORT: Global<Option<&'static dyn BotImport>> = Global::new(None);

/// The engine's imports (the C's `botimport`).
#[inline]
pub(crate) fn botimport() -> &'static dyn BotImport {
    // SAFETY: a copy of the reference; only GetBotLibAPI writes IMPORT
    match unsafe { *IMPORT.as_ptr() } {
        Some(i) => i,
        None => panic!("the botlib used before GetBotLibAPI"),
    }
}

/// botlib.h's `botlib_export_t`, one list for everything built from it:
/// each entry is the slot (`[sub-table] fn name(parameters) -> result`,
/// the C's prototype) and the botlib function behind it. `$m!` gets the
/// list; c_abi.rs builds the C tables from it too.
macro_rules! botlib_exports {
    ($m:ident) => {
        $m! {
            [aas] fn AAS_EntityInfo(entnum: c_int, info: *mut aas_entityinfo_s) = AAS_EntityInfo;
            [aas] fn AAS_Initialized() -> c_int = AAS_Initialized;
            [aas] fn AAS_PresenceTypeBoundingBox(presencetype: c_int, mins: *mut vec_t, maxs: *mut vec_t)
                = AAS_PresenceTypeBoundingBox;
            [aas] fn AAS_Time() -> f32 = AAS_Time;
            [aas] fn AAS_PointAreaNum(point: *mut vec_t) -> c_int = AAS_PointAreaNum;
            [aas] fn AAS_PointReachabilityAreaIndex(point: *mut vec_t) -> c_int = AAS_PointReachabilityAreaIndex;
            [aas] fn AAS_TraceAreas(start: *mut vec_t, end: *mut vec_t, areas: *mut c_int, points: *mut vec3_t,
                maxareas: c_int) -> c_int = AAS_TraceAreas;
            [aas] fn AAS_BBoxAreas(absmins: *mut vec_t, absmaxs: *mut vec_t, areas: *mut c_int, maxareas: c_int)
                -> c_int = AAS_BBoxAreas;
            [aas] fn AAS_AreaInfo(areanum: c_int, info: *mut aas_areainfo_s) -> c_int = AAS_AreaInfo;
            [aas] fn AAS_PointContents(point: *mut vec_t) -> c_int = AAS_PointContents;
            [aas] fn AAS_NextBSPEntity(ent: c_int) -> c_int = AAS_NextBSPEntity;
            [aas] fn AAS_ValueForBSPEpairKey(ent: c_int, key: *mut c_char, value: *mut c_char, size: c_int)
                -> c_int = AAS_ValueForBSPEpairKey;
            [aas] fn AAS_VectorForBSPEpairKey(ent: c_int, key: *mut c_char, v: *mut vec_t)
                -> c_int = AAS_VectorForBSPEpairKey;
            [aas] fn AAS_FloatForBSPEpairKey(ent: c_int, key: *mut c_char, value: *mut f32)
                -> c_int = AAS_FloatForBSPEpairKey;
            [aas] fn AAS_IntForBSPEpairKey(ent: c_int, key: *mut c_char, value: *mut c_int)
                -> c_int = AAS_IntForBSPEpairKey;
            [aas] fn AAS_AreaReachability(areanum: c_int) -> c_int = AAS_AreaReachability;
            [aas] fn AAS_AreaTravelTimeToGoalArea(areanum: c_int, origin: *mut vec_t, goalareanum: c_int,
                travelflags: c_int) -> c_int = AAS_AreaTravelTimeToGoalArea;
            [aas] fn AAS_EnableRoutingArea(areanum: c_int, enable: c_int) -> c_int = AAS_EnableRoutingArea;
            [aas] fn AAS_PredictRoute(route: *mut aas_predictroute_s, areanum: c_int, origin: *mut vec_t,
                goalareanum: c_int, travelflags: c_int, maxareas: c_int, maxtime: c_int, stopevent: c_int,
                stopcontents: c_int, stoptfl: c_int, stopareanum: c_int) -> c_int = AAS_PredictRoute;
            [aas] fn AAS_AlternativeRouteGoals(start: *mut vec_t, startareanum: c_int, goal: *mut vec_t,
                goalareanum: c_int, travelflags: c_int, altroutegoals: *mut aas_altroutegoal_s,
                maxaltroutegoals: c_int, type_: c_int) -> c_int = AAS_AlternativeRouteGoals;
            [aas] fn AAS_Swimming(origin: *mut vec_t) -> c_int = AAS_Swimming;
            [aas] fn AAS_PredictClientMovement(move_: *mut aas_clientmove_s, entnum: c_int, origin: *mut vec_t,
                presencetype: c_int, onground: c_int, velocity: *mut vec_t, cmdmove: *mut vec_t, cmdframes: c_int,
                maxframes: c_int, frametime: f32, stopevent: c_int, stopareanum: c_int, visualize: c_int)
                -> c_int = AAS_PredictClientMovement;
            [ea] fn EA_Command(client: c_int, command: *mut c_char) = EA_Command;
            [ea] fn EA_Say(client: c_int, str_: *mut c_char) = EA_Say;
            [ea] fn EA_SayTeam(client: c_int, str_: *mut c_char) = EA_SayTeam;
            [ea] fn EA_Action(client: c_int, action: c_int) = EA_Action;
            [ea] fn EA_Gesture(client: c_int) = EA_Gesture;
            [ea] fn EA_Talk(client: c_int) = EA_Talk;
            [ea] fn EA_Attack(client: c_int) = EA_Attack;
            [ea] fn EA_Use(client: c_int) = EA_Use;
            [ea] fn EA_Respawn(client: c_int) = EA_Respawn;
            [ea] fn EA_MoveUp(client: c_int) = EA_MoveUp;
            [ea] fn EA_MoveDown(client: c_int) = EA_MoveDown;
            [ea] fn EA_MoveForward(client: c_int) = EA_MoveForward;
            [ea] fn EA_MoveBack(client: c_int) = EA_MoveBack;
            [ea] fn EA_MoveLeft(client: c_int) = EA_MoveLeft;
            [ea] fn EA_MoveRight(client: c_int) = EA_MoveRight;
            [ea] fn EA_Crouch(client: c_int) = EA_Crouch;
            [ea] fn EA_SelectWeapon(client: c_int, weapon: c_int) = EA_SelectWeapon;
            [ea] fn EA_Jump(client: c_int) = EA_Jump;
            [ea] fn EA_DelayedJump(client: c_int) = EA_DelayedJump;
            [ea] fn EA_Move(client: c_int, dir: *mut vec_t, speed: f32) = EA_Move;
            [ea] fn EA_View(client: c_int, viewangles: *mut vec_t) = EA_View;
            [ea] fn EA_EndRegular(client: c_int, thinktime: f32) = EA_EndRegular;
            [ea] fn EA_GetInput(client: c_int, thinktime: f32, input: *mut bot_input_t) = EA_GetInput;
            [ea] fn EA_ResetInput(client: c_int) = EA_ResetInput;
            [ai] fn BotLoadCharacter(charfile: *mut c_char, skill: f32) -> c_int = BotLoadCharacter;
            [ai] fn BotFreeCharacter(character: c_int) = BotFreeCharacter;
            [ai] fn Characteristic_Float(character: c_int, index: c_int) -> f32 = Characteristic_Float;
            [ai] fn Characteristic_BFloat(character: c_int, index: c_int, min: f32, max: f32)
                -> f32 = Characteristic_BFloat;
            [ai] fn Characteristic_Integer(character: c_int, index: c_int) -> c_int = Characteristic_Integer;
            [ai] fn Characteristic_BInteger(character: c_int, index: c_int, min: c_int, max: c_int)
                -> c_int = Characteristic_BInteger;
            [ai] fn Characteristic_String(character: c_int, index: c_int, buf: *mut c_char, size: c_int)
                = Characteristic_String;
            [ai] fn BotAllocChatState() -> c_int = BotAllocChatState;
            [ai] fn BotFreeChatState(handle: c_int) = BotFreeChatState;
            [ai] fn BotQueueConsoleMessage(chatstate: c_int, type_: c_int, message: *mut c_char)
                = BotQueueConsoleMessage;
            [ai] fn BotRemoveConsoleMessage(chatstate: c_int, handle: c_int) = BotRemoveConsoleMessage;
            [ai] fn BotNextConsoleMessage(chatstate: c_int, cm: *mut bot_consolemessage_s)
                -> c_int = BotNextConsoleMessage;
            [ai] fn BotNumConsoleMessages(chatstate: c_int) -> c_int = BotNumConsoleMessages;
            [ai] fn BotInitialChat(chatstate: c_int, type_: *mut c_char, mcontext: c_int, var0: *mut c_char,
                var1: *mut c_char, var2: *mut c_char, var3: *mut c_char, var4: *mut c_char, var5: *mut c_char,
                var6: *mut c_char, var7: *mut c_char) = BotInitialChat;
            [ai] fn BotNumInitialChats(chatstate: c_int, type_: *mut c_char) -> c_int = BotNumInitialChats;
            [ai] fn BotReplyChat(chatstate: c_int, message: *mut c_char, mcontext: c_int, vcontext: c_int,
                var0: *mut c_char, var1: *mut c_char, var2: *mut c_char, var3: *mut c_char, var4: *mut c_char,
                var5: *mut c_char, var6: *mut c_char, var7: *mut c_char) -> c_int = BotReplyChat;
            [ai] fn BotChatLength(chatstate: c_int) -> c_int = BotChatLength;
            [ai] fn BotEnterChat(chatstate: c_int, client: c_int, sendto: c_int) = BotEnterChat;
            [ai] fn BotGetChatMessage(chatstate: c_int, buf: *mut c_char, size: c_int) = BotGetChatMessage;
            [ai] fn StringContains(str1: *mut c_char, str2: *mut c_char, casesensitive: c_int)
                -> c_int = StringContains;
            [ai] fn BotFindMatch(str_: *mut c_char, match_: *mut bot_match_s, context: c_ulong)
                -> c_int = BotFindMatch;
            [ai] fn BotMatchVariable(match_: *mut bot_match_s, variable: c_int, buf: *mut c_char, size: c_int)
                = BotMatchVariable;
            [ai] fn UnifyWhiteSpaces(string: *mut c_char) = UnifyWhiteSpaces;
            [ai] fn BotReplaceSynonyms(string: *mut c_char, context: c_ulong) = BotReplaceSynonyms;
            [ai] fn BotLoadChatFile(chatstate: c_int, chatfile: *mut c_char, chatname: *mut c_char)
                -> c_int = BotLoadChatFile;
            [ai] fn BotSetChatGender(chatstate: c_int, gender: c_int) = BotSetChatGender;
            [ai] fn BotSetChatName(chatstate: c_int, name: *mut c_char, client: c_int) = BotSetChatName;
            [ai] fn BotResetGoalState(goalstate: c_int) = BotResetGoalState;
            [ai] fn BotResetAvoidGoals(goalstate: c_int) = BotResetAvoidGoals;
            [ai] fn BotRemoveFromAvoidGoals(goalstate: c_int, number: c_int) = BotRemoveFromAvoidGoals;
            [ai] fn BotPushGoal(goalstate: c_int, goal: *mut bot_goal_s) = BotPushGoal;
            [ai] fn BotPopGoal(goalstate: c_int) = BotPopGoal;
            [ai] fn BotEmptyGoalStack(goalstate: c_int) = BotEmptyGoalStack;
            [ai] fn BotDumpAvoidGoals(goalstate: c_int) = BotDumpAvoidGoals;
            [ai] fn BotDumpGoalStack(goalstate: c_int) = BotDumpGoalStack;
            [ai] fn BotGoalName(number: c_int, name: *mut c_char, size: c_int) = BotGoalName;
            [ai] fn BotGetTopGoal(goalstate: c_int, goal: *mut bot_goal_s) -> c_int = BotGetTopGoal;
            [ai] fn BotGetSecondGoal(goalstate: c_int, goal: *mut bot_goal_s) -> c_int = BotGetSecondGoal;
            [ai] fn BotChooseLTGItem(goalstate: c_int, origin: *mut vec_t, inventory: *mut c_int, travelflags: c_int)
                -> c_int = BotChooseLTGItem;
            [ai] fn BotChooseNBGItem(goalstate: c_int, origin: *mut vec_t, inventory: *mut c_int,
                travelflags: c_int, ltg: *mut bot_goal_s, maxtime: f32) -> c_int = BotChooseNBGItem;
            [ai] fn BotTouchingGoal(origin: *mut vec_t, goal: *mut bot_goal_s) -> c_int = BotTouchingGoal;
            [ai] fn BotItemGoalInVisButNotVisible(viewer: c_int, eye: *mut vec_t, viewangles: *mut vec_t,
                goal: *mut bot_goal_s) -> c_int = BotItemGoalInVisButNotVisible;
            [ai] fn BotGetLevelItemGoal(index: c_int, classname: *mut c_char, goal: *mut bot_goal_s)
                -> c_int = BotGetLevelItemGoal;
            [ai] fn BotGetNextCampSpotGoal(num: c_int, goal: *mut bot_goal_s) -> c_int = BotGetNextCampSpotGoal;
            [ai] fn BotGetMapLocationGoal(name: *mut c_char, goal: *mut bot_goal_s) -> c_int = BotGetMapLocationGoal;
            [ai] fn BotAvoidGoalTime(goalstate: c_int, number: c_int) -> f32 = BotAvoidGoalTime;
            [ai] fn BotSetAvoidGoalTime(goalstate: c_int, number: c_int, avoidtime: f32) = BotSetAvoidGoalTime;
            [ai] fn BotInitLevelItems() = BotInitLevelItems;
            [ai] fn BotUpdateEntityItems() = BotUpdateEntityItems;
            [ai] fn BotLoadItemWeights(goalstate: c_int, filename: *mut c_char) -> c_int = BotLoadItemWeights;
            [ai] fn BotFreeItemWeights(goalstate: c_int) = BotFreeItemWeights;
            [ai] fn BotInterbreedGoalFuzzyLogic(parent1: c_int, parent2: c_int, child: c_int)
                = BotInterbreedGoalFuzzyLogic;
            [ai] fn BotSaveGoalFuzzyLogic(goalstate: c_int, filename: *mut c_char) = BotSaveGoalFuzzyLogic;
            [ai] fn BotMutateGoalFuzzyLogic(goalstate: c_int, range: f32) = BotMutateGoalFuzzyLogic;
            [ai] fn BotAllocGoalState(client: c_int) -> c_int = BotAllocGoalState;
            [ai] fn BotFreeGoalState(handle: c_int) = BotFreeGoalState;
            [ai] fn BotResetMoveState(movestate: c_int) = BotResetMoveState;
            [ai] fn BotMoveToGoal(result: *mut bot_moveresult_s, movestate: c_int, goal: *mut bot_goal_s,
                travelflags: c_int) = BotMoveToGoal;
            [ai] fn BotMoveInDirection(movestate: c_int, dir: *mut vec_t, speed: f32, type_: c_int)
                -> c_int = BotMoveInDirection;
            [ai] fn BotResetAvoidReach(movestate: c_int) = BotResetAvoidReach;
            [ai] fn BotResetLastAvoidReach(movestate: c_int) = BotResetLastAvoidReach;
            [ai] fn BotReachabilityArea(origin: *mut vec_t, testground: c_int) -> c_int = BotReachabilityArea;
            [ai] fn BotMovementViewTarget(movestate: c_int, goal: *mut bot_goal_s, travelflags: c_int,
                lookahead: f32, target: *mut vec_t) -> c_int = BotMovementViewTarget;
            [ai] fn BotPredictVisiblePosition(origin: *mut vec_t, areanum: c_int, goal: *mut bot_goal_s,
                travelflags: c_int, target: *mut vec_t) -> c_int = BotPredictVisiblePosition;
            [ai] fn BotAllocMoveState() -> c_int = BotAllocMoveState;
            [ai] fn BotFreeMoveState(handle: c_int) = BotFreeMoveState;
            [ai] fn BotInitMoveState(handle: c_int, initmove: *mut bot_initmove_s) = BotInitMoveState;
            [ai] fn BotAddAvoidSpot(movestate: c_int, origin: *mut vec_t, radius: f32, type_: c_int)
                = BotAddAvoidSpot;
            [ai] fn BotChooseBestFightWeapon(weaponstate: c_int, inventory: *mut c_int)
                -> c_int = BotChooseBestFightWeapon;
            [ai] fn BotGetWeaponInfo(weaponstate: c_int, weapon: c_int, weaponinfo: *mut weaponinfo_s)
                = BotGetWeaponInfo;
            [ai] fn BotLoadWeaponWeights(weaponstate: c_int, filename: *mut c_char) -> c_int = BotLoadWeaponWeights;
            [ai] fn BotAllocWeaponState() -> c_int = BotAllocWeaponState;
            [ai] fn BotFreeWeaponState(weaponstate: c_int) = BotFreeWeaponState;
            [ai] fn BotResetWeaponState(weaponstate: c_int) = BotResetWeaponState;
            [ai] fn GeneticParentsAndChildSelection(numranks: c_int, ranks: *mut f32, parent1: *mut c_int,
                parent2: *mut c_int, child: *mut c_int) -> c_int = GeneticParentsAndChildSelection;
            [] fn BotLibSetup() -> c_int = Export_BotLibSetup;
            [] fn BotLibShutdown() -> c_int = Export_BotLibShutdown;
            [] fn BotLibVarSet(var_name: *mut c_char, value: *mut c_char) -> c_int = Export_BotLibVarSet;
            [] fn BotLibVarGet(var_name: *mut c_char, value: *mut c_char, size: c_int) -> c_int = Export_BotLibVarGet;
            [] fn PC_AddGlobalDefine(string: *mut c_char) -> c_int = PC_AddGlobalDefine;
            [] fn PC_LoadSourceHandle(filename: *const c_char) -> c_int = PC_LoadSourceHandle;
            [] fn PC_FreeSourceHandle(handle: c_int) -> c_int = PC_FreeSourceHandle;
            [] fn PC_ReadTokenHandle(handle: c_int, pc_token: *mut pc_token_t) -> c_int = PC_ReadTokenHandle;
            [] fn PC_SourceFileAndLine(handle: c_int, filename: *mut c_char, line: *mut c_int)
                -> c_int = PC_SourceFileAndLine;
            [] fn BotLibStartFrame(time: f32) -> c_int = Export_BotLibStartFrame;
            [] fn BotLibLoadMap(mapname: *const c_char) -> c_int = Export_BotLibLoadMap;
            [] fn BotLibUpdateEntity(ent: c_int, state: *mut bot_entitystate_t) -> c_int = Export_BotLibUpdateEntity;
            [] fn Test(parm0: c_int, parm1: *mut c_char, parm2: *mut vec_t, parm3: *mut vec_t)
                -> c_int = BotExportTest;
        }
    };
}
#[cfg(feature = "c-abi")]
pub(crate) use botlib_exports;

/// Declares the trait and implements it for the Rust botlib.
macro_rules! botlib_trait {
    ($([$($sub:ident)?] fn $name:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)? = $func:ident;)*) => {
        /// What the botlib gives the engine: botlib.h's `botlib_export_t`
        /// (its `aas`, `ea` and `ai` sub-tables flattened), under the C's
        /// names. The server reaches the botlib only through this
        /// (`GetBotLibAPI`), so that a test can put a stand-in behind it.
        ///
        /// # Safety
        /// The pointers are the C's, valid as botlib.h's prototypes say.
        pub trait BotLib: Sync {
            $(unsafe fn $name(&self, $($arg: $ty),*) $(-> $ret)?;)*
        }

        impl BotLib for Botlib {
            $(
                #[inline]
                unsafe fn $name(&self, $($arg: $ty),*) $(-> $ret)? {
                    $func($($arg),*)
                }
            )*
        }
    };
}

/// The botlib (its state is global: there is one).
pub struct Botlib;

botlib_exports!(botlib_trait);

/// The engine's entry point: the engine's imports in, the botlib out (None
/// for another API version).
pub unsafe fn GetBotLibAPI(apiVersion: c_int, import: &'static dyn BotImport) -> Option<&'static dyn BotLib> {
    *IMPORT.get() = Some(import);
    if apiVersion != BOTLIB_API_VERSION {
        bprint!(PRT_ERROR, "Mismatched BOTLIB_API_VERSION: expected %i, got %i\n", BOTLIB_API_VERSION, apiVersion);
        return None;
    }
    Some(&Botlib)
}
