//! be_interface.c: the botlib's interface to the engine, as Rust traits:
//! `GetBotLibAPI` takes the engine's imports (`BotImport`, botlib.h's
//! botlib_import_t) and gives the botlib's entry points (`BotLib`,
//! botlib_export_t); the library globals live here.
//!
//! State: all the botlib's state is one [`BotLibState`] in [`BOTLIB`],
//! entered once by each `BotLib` method (`Global::enter`, which panics on
//! re-entrant use) and passed down as `&mut` (the last parameter; a
//! function takes the narrowest part it uses: `&mut AasWorld`, `&mut
//! GoalState`, ... or the whole `bl: &mut BotLibState`). EA_Command, EA_Say
//! and EA_SayTeam don't enter it: they only call the engine, which runs the
//! client command and can come back into the botlib through the game.
//! The imports ([`botimport`]), the libvars and the log are leaf statics.
//!
//! Found in the C: `Export_BotLibVarGet` with a size below 1 writes before
//! the buffer; the port writes nothing then. `BotExportTest` only does
//! something with DEBUG, which the engine does not define: it returns 0.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_long, c_ulong, CStr, CString};
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};
use std::sync::RwLock;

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

/// All the botlib's state (the C's globals of each file), in one Global
pub struct BotLibState {
    /// be_aas_*.c's `aasworld`
    pub aas: AasWorld,
    /// be_ea.c's `botinputs`
    pub ea: EaState,
    /// l_precomp.c's global defines and source handles, l_script.c's base folder
    pub precomp: Precomp,
    /// be_ai_weight.c
    pub weight: WeightState,
    /// be_ai_char.c
    pub character: CharState,
    /// be_ai_goal.c
    pub goal: GoalState,
    /// be_ai_move.c
    pub mv: MoveState,
    /// be_ai_chat.c
    pub chat: ChatState,
    /// be_ai_weap.c
    pub weap: WeapState,
}

impl BotLibState {
    pub const fn new() -> Self {
        BotLibState {
            aas: AasWorld::new(),
            ea: EaState::new(),
            precomp: Precomp::new(),
            weight: WeightState::new(),
            character: CharState::new(),
            goal: GoalState::new(),
            mv: MoveState::new(),
            chat: ChatState::new(),
            weap: WeapState::new(),
        }
    }
}

/// The botlib's state, entered by each `BotLib` method
pub static BOTLIB: Global<BotLibState> = Global::new(BotLibState::new());

/// The part of the state an export function takes as its last parameter:
/// `BotLibState` itself or one of its fields (picked by the parameter's type)
pub trait Part<T> {
    fn part(&mut self) -> &mut T;
}

impl Part<BotLibState> for BotLibState {
    fn part(&mut self) -> &mut BotLibState {
        self
    }
}

macro_rules! parts {
    ($($f:ident: $t:ty),*) => {$(
        impl Part<$t> for BotLibState {
            fn part(&mut self) -> &mut $t {
                &mut self.$f
            }
        }
    )*};
}
parts!(aas: AasWorld, ea: EaState, precomp: Precomp, weight: WeightState, character: CharState, goal: GoalState,
    mv: MoveState, chat: ChatState, weap: WeapState);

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

const CLOCKS_PER_SEC: c_long = 1_000_000;

pub(crate) fn Sys_MilliSeconds() -> c_int {
    (c_clock().wrapping_mul(1000) / CLOCKS_PER_SEC) as c_int
}

pub(crate) fn ValidEntityNumber(num: c_int, str_: &CStr) -> qboolean {
    let maxentities = botlibglobals.maxentities.load(Relaxed);
    if num < 0 || num > maxentities {
        bprint!(PRT_ERROR, "%s: invalid entity number %d, [0, %d]\n", str_, num, maxentities);
        return 0;
    }
    1
}

pub(crate) fn BotLibSetup(str_: &CStr) -> qboolean {
    if botlibglobals.botlibsetup.load(Relaxed) == 0 {
        bprint!(PRT_ERROR, "%s: bot library used before being setup\n", str_);
        return 0;
    }
    1
}

pub(crate) fn Export_BotLibSetup(bl: &mut BotLibState) -> c_int {
    BOT_DEVELOPER.store(LibVarGetValue(cs!("bot_developer")) as c_int, Relaxed);
    botlibglobals.botlibsetup.store(0, Relaxed);
    Log_Open(cs!("botlib.log"));
    bprint!(PRT_MESSAGE, "------- BotLib Initialization -------\n");
    botlibglobals.maxclients.store(q3shared::c_ftoi(LibVarValue(cs!("maxclients"), cs!("128"))), Relaxed);
    botlibglobals.maxentities.store(q3shared::c_ftoi(LibVarValue(cs!("maxentities"), cs!("1024"))), Relaxed);

    let mut errnum = AAS_Setup(Part::part(bl)); //be_aas_main.c
    if errnum != BLERR_NOERROR {
        return errnum;
    }
    errnum = EA_Setup(Part::part(bl)); //be_ea.c
    if errnum != BLERR_NOERROR {
        return errnum;
    }
    errnum = BotSetupWeaponAI(Part::part(bl)); //be_ai_weap.c
    if errnum != BLERR_NOERROR {
        return errnum;
    }
    errnum = BotSetupGoalAI(Part::part(bl)); //be_ai_goal.c
    if errnum != BLERR_NOERROR {
        return errnum;
    }
    errnum = BotSetupChatAI(Part::part(bl)); //be_ai_chat.c
    if errnum != BLERR_NOERROR {
        return errnum;
    }
    errnum = BotSetupMoveAI(Part::part(bl)); //be_ai_move.c
    if errnum != BLERR_NOERROR {
        return errnum;
    }
    botlibglobals.botlibsetup.store(1, Relaxed);
    BLERR_NOERROR
}

pub(crate) fn Export_BotLibShutdown(bl: &mut BotLibState) -> c_int {
    if BotLibSetup(cs!("BotLibShutdown")) == 0 {
        return BLERR_LIBRARYNOTSETUP;
    }
    BotShutdownChatAI(Part::part(bl)); //be_ai_chat.c
    BotShutdownMoveAI(Part::part(bl)); //be_ai_move.c
    BotShutdownGoalAI(Part::part(bl)); //be_ai_goal.c
    BotShutdownWeaponAI(Part::part(bl)); //be_ai_weap.c
    BotShutdownWeights(Part::part(bl)); //be_ai_weight.c
    BotShutdownCharacters(Part::part(bl)); //be_ai_char.c
                             //shut down aas
    AAS_Shutdown(Part::part(bl));
    //shut down bot elemantary actions
    EA_Shutdown(Part::part(bl));
    //free all libvars
    LibVarDeAllocAll();
    //remove all global defines from the pre compiler
    PC_RemoveAllGlobalDefines(&mut bl.precomp);
    //shut down library log file
    Log_Shutdown();
    botlibglobals.botlibsetup.store(0, Relaxed);
    // print any files still open
    PC_CheckOpenSourceHandles(&bl.precomp);
    BLERR_NOERROR
}

pub(crate) fn Export_BotLibVarSet(var_name: &CStr, value: &CStr, _bl: &mut BotLibState) -> c_int {
    LibVarSet(var_name, value);
    BLERR_NOERROR
}

/// size = value.len()
pub(crate) fn Export_BotLibVarGet(var_name: &CStr, value: &mut [c_char], _bl: &mut BotLibState) -> c_int {
    let varvalue = LibVarGetString(var_name);
    // strncpy(value, varvalue, size - 1) (zero-padded), value[size - 1] = 0
    if let Some(last) = value.len().checked_sub(1) {
        let src = chars(&varvalue);
        for (i, d) in value[..last].iter_mut().enumerate() {
            *d = if i < src.len() { src[i] } else { 0 };
        }
        value[last] = 0;
    }
    BLERR_NOERROR
}

pub(crate) fn Export_BotLibStartFrame(time: f32, bl: &mut BotLibState) -> c_int {
    if BotLibSetup(cs!("BotStartFrame")) == 0 {
        return BLERR_LIBRARYNOTSETUP;
    }
    AAS_StartFrame(time, &mut bl.aas)
}

pub(crate) fn Export_BotLibLoadMap(mapname: &CStr, bl: &mut BotLibState) -> c_int {
    if BotLibSetup(cs!("BotLoadMap")) == 0 {
        return BLERR_LIBRARYNOTSETUP;
    }
    bprint!(PRT_MESSAGE, "------------ Map Loading ------------\n");
    //startup AAS for the current map, model and sound index
    let errnum = AAS_LoadMap(mapname, &mut bl.aas);
    if errnum != BLERR_NOERROR {
        return errnum;
    }
    //initialize the items in the level
    BotInitLevelItems(Part::part(bl)); //be_ai_goal.h
    BotSetBrushModelTypes(Part::part(bl)); //be_ai_move.h
    bprint!(PRT_MESSAGE, "-------------------------------------\n");
    BLERR_NOERROR
}

pub(crate) fn Export_BotLibUpdateEntity(ent: c_int, state: Option<&bot_entitystate_t>, bl: &mut BotLibState) -> c_int {
    if BotLibSetup(cs!("BotUpdateEntity")) == 0 {
        return BLERR_LIBRARYNOTSETUP;
    }
    if ValidEntityNumber(ent, cs!("BotUpdateEntity")) == 0 {
        return BLERR_INVALIDENTITYNUMBER;
    }
    AAS_UpdateEntity(ent, state, &mut bl.aas)
}

pub(crate) fn BotExportTest(_parm0: c_int, _parm1: &CStr, _parm2: &mut vec3_t, _parm3: &mut vec3_t, _bl: &mut BotLibState) -> c_int {
    0
}

// ---------------------------------------------------------------------------
// The interface: what the engine gives the botlib (`BotImport`, botlib.h's
// botlib_import_t) and what the botlib gives the engine (`BotLib`,
// botlib_export_t), under the C's names, in safe form: vectors `&vec3_t` /
// `&mut vec3_t`, strings in `&CStr`, a (buffer, size) pair one `&mut
// [c_char]`, an (array, max) pair one slice, a NULL-able pointer an Option.

/// The engine's side of the botlib: botlib.h's `botlib_import_t` (sv_bot.c's
/// `BotImport_*` in the server), and `Com_Error`, which the C botlib calls
/// by name. GetMemory, FreeMemory and HunkAlloc are gone: the botlib's
/// memory is its own `Vec`s.
pub trait BotImport: Sync {
    /// `Print(type, fmt, ...)` with the message already formatted: as
    /// sv_bot.c's `vsnprintf` into `char str[2048]`, cut at 2047 bytes.
    fn Print(&self, type_: c_int, text: &CStr);
    /// `Com_Error(ERR_FATAL, "%s", text)`: does not return.
    fn Error(&self, text: &CStr) -> !;
    fn Trace(
        &self,
        trace: &mut bsp_trace_t,
        start: &vec3_t,
        mins: &vec3_t,
        maxs: &vec3_t,
        end: &vec3_t,
        passent: c_int,
        contentmask: c_int,
    );
    fn EntityTrace(
        &self,
        trace: &mut bsp_trace_t,
        start: &vec3_t,
        mins: &vec3_t,
        maxs: &vec3_t,
        end: &vec3_t,
        entnum: c_int,
        contentmask: c_int,
    );
    fn PointContents(&self, point: &vec3_t) -> c_int;
    fn inPVS(&self, p1: &vec3_t, p2: &vec3_t) -> c_int;
    /// the map's entity string (a copy of CM_EntityString)
    fn BSPEntityData(&self) -> CString;
    /// `origin` NULL in the C: None
    fn BSPModelMinsMaxsOrigin(
        &self,
        modelnum: c_int,
        angles: &vec3_t,
        mins: &mut vec3_t,
        maxs: &mut vec3_t,
        origin: Option<&mut vec3_t>,
    );
    fn BotClientCommand(&self, client: c_int, command: &CStr);
    fn FS_FOpenFile(&self, qpath: &CStr, file: &mut fileHandle_t, mode: fsMode_t) -> c_int;
    /// reads `buffer.len()` bytes
    fn FS_Read(&self, buffer: &mut [u8], f: fileHandle_t) -> c_int;
    /// writes `buffer`
    fn FS_Write(&self, buffer: &[u8], f: fileHandle_t) -> c_int;
    fn FS_FCloseFile(&self, f: fileHandle_t);
    fn FS_Seek(&self, f: fileHandle_t, offset: c_long, origin: c_int) -> c_int;
    fn DebugLineCreate(&self) -> c_int;
    fn DebugLineDelete(&self, line: c_int);
    fn DebugLineShow(&self, line: c_int, start: &vec3_t, end: &vec3_t, color: c_int);
    /// numPoints = points.len()
    fn DebugPolygonCreate(&self, color: c_int, points: &[vec3_t]) -> c_int;
    fn DebugPolygonDelete(&self, id: c_int);
}

/// The engine's imports, from GetBotLibAPI on (which alone writes them).
static IMPORT: RwLock<Option<&'static dyn BotImport>> = RwLock::new(None);

/// The engine's imports (the C's `botimport`).
#[inline]
pub(crate) fn botimport() -> &'static dyn BotImport {
    match *IMPORT.read().unwrap_or_else(|e| e.into_inner()) {
        Some(i) => i,
        None => panic!("the botlib used before GetBotLibAPI"),
    }
}

/// botlib.h's `botlib_export_t`, one list for everything built from it:
/// each entry is the slot (`[sub-table] fn name(parameters) -> result`,
/// the C's prototype in safe form) and the botlib function behind it, which
/// takes the same parameters and then the state: `&mut BotLibState` or the
/// one part of it it uses (`&mut AasWorld`, `&mut GoalState`: see `Part`). The `nostate`
/// ones take no state (see the module doc). `$m!` gets the list.
macro_rules! botlib_exports {
    ($m:ident) => {
        $m! {
            state {
            [aas] fn AAS_EntityInfo(entnum: c_int, info: &mut aas_entityinfo_t) = AAS_EntityInfo;
            [aas] fn AAS_Initialized() -> c_int = AAS_Initialized;
            [aas] fn AAS_PresenceTypeBoundingBox(presencetype: c_int, mins: &mut vec3_t, maxs: &mut vec3_t)
                = AAS_PresenceTypeBoundingBox;
            [aas] fn AAS_Time() -> f32 = AAS_Time;
            [aas] fn AAS_PointAreaNum(point: &vec3_t) -> c_int = AAS_PointAreaNum;
            /// None (the C's NULL): the number of reachability areas
            [aas] fn AAS_PointReachabilityAreaIndex(point: Option<&vec3_t>) -> c_int = AAS_PointReachabilityAreaIndex;
            /// maxareas = areas.len(); points NULL in the C: None
            [aas] fn AAS_TraceAreas(start: &vec3_t, end: &vec3_t, areas: &mut [c_int],
                points: Option<&mut [vec3_t]>) -> c_int = AAS_TraceAreas;
            /// maxareas = areas.len()
            [aas] fn AAS_BBoxAreas(absmins: &vec3_t, absmaxs: &vec3_t, areas: &mut [c_int]) -> c_int = AAS_BBoxAreas;
            [aas] fn AAS_AreaInfo(areanum: c_int, info: &mut aas_areainfo_t) -> c_int = AAS_AreaInfo;
            [aas] fn AAS_PointContents(point: &vec3_t) -> c_int = AAS_PointContents;
            [aas] fn AAS_NextBSPEntity(ent: c_int) -> c_int = AAS_NextBSPEntity;
            /// size = value.len()
            [aas] fn AAS_ValueForBSPEpairKey(ent: c_int, key: &CStr, value: &mut [c_char]) -> c_int
                = AAS_ValueForBSPEpairKey;
            [aas] fn AAS_VectorForBSPEpairKey(ent: c_int, key: &CStr, v: &mut vec3_t) -> c_int
                = AAS_VectorForBSPEpairKey;
            [aas] fn AAS_FloatForBSPEpairKey(ent: c_int, key: &CStr, value: &mut f32) -> c_int
                = AAS_FloatForBSPEpairKey;
            [aas] fn AAS_IntForBSPEpairKey(ent: c_int, key: &CStr, value: &mut c_int) -> c_int
                = AAS_IntForBSPEpairKey;
            [aas] fn AAS_AreaReachability(areanum: c_int) -> c_int = AAS_AreaReachability;
            [aas] fn AAS_AreaTravelTimeToGoalArea(areanum: c_int, origin: &vec3_t, goalareanum: c_int,
                travelflags: c_int) -> c_int = AAS_AreaTravelTimeToGoalArea;
            [aas] fn AAS_EnableRoutingArea(areanum: c_int, enable: c_int) -> c_int = AAS_EnableRoutingArea;
            [aas] fn AAS_PredictRoute(route: &mut aas_predictroute_t, areanum: c_int, origin: &vec3_t,
                goalareanum: c_int, travelflags: c_int, maxareas: c_int, maxtime: c_int, stopevent: c_int,
                stopcontents: c_int, stoptfl: c_int, stopareanum: c_int) -> c_int = AAS_PredictRoute;
            /// maxaltroutegoals = altroutegoals.len()
            [aas] fn AAS_AlternativeRouteGoals(start: &vec3_t, startareanum: c_int, goal: &vec3_t,
                goalareanum: c_int, travelflags: c_int, altroutegoals: &mut [aas_altroutegoal_t],
                type_: c_int) -> c_int = AAS_AlternativeRouteGoals;
            [aas] fn AAS_Swimming(origin: &vec3_t) -> c_int = AAS_Swimming;
            [aas] fn AAS_PredictClientMovement(move_: &mut aas_clientmove_t, entnum: c_int, origin: &vec3_t,
                presencetype: c_int, onground: c_int, velocity: &vec3_t, cmdmove: &vec3_t, cmdframes: c_int,
                maxframes: c_int, frametime: f32, stopevent: c_int, stopareanum: c_int, visualize: c_int)
                -> c_int = AAS_PredictClientMovement;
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
            [ea] fn EA_Move(client: c_int, dir: &vec3_t, speed: f32) = EA_Move;
            [ea] fn EA_View(client: c_int, viewangles: &vec3_t) = EA_View;
            [ea] fn EA_EndRegular(client: c_int, thinktime: f32) = EA_EndRegular;
            [ea] fn EA_GetInput(client: c_int, thinktime: f32, input: &mut bot_input_t) = EA_GetInput;
            [ea] fn EA_ResetInput(client: c_int) = EA_ResetInput;
            [ai] fn BotLoadCharacter(charfile: &CStr, skill: f32) -> c_int = BotLoadCharacter;
            [ai] fn BotFreeCharacter(character: c_int) = BotFreeCharacter;
            [ai] fn Characteristic_Float(character: c_int, index: c_int) -> f32 = Characteristic_Float;
            [ai] fn Characteristic_BFloat(character: c_int, index: c_int, min: f32, max: f32)
                -> f32 = Characteristic_BFloat;
            [ai] fn Characteristic_Integer(character: c_int, index: c_int) -> c_int = Characteristic_Integer;
            [ai] fn Characteristic_BInteger(character: c_int, index: c_int, min: c_int, max: c_int)
                -> c_int = Characteristic_BInteger;
            /// size = buf.len()
            [ai] fn Characteristic_String(character: c_int, index: c_int, buf: &mut [c_char])
                = Characteristic_String;
            [ai] fn BotAllocChatState() -> c_int = BotAllocChatState;
            [ai] fn BotFreeChatState(handle: c_int) = BotFreeChatState;
            [ai] fn BotQueueConsoleMessage(chatstate: c_int, type_: c_int, message: &CStr)
                = BotQueueConsoleMessage;
            [ai] fn BotRemoveConsoleMessage(chatstate: c_int, handle: c_int) = BotRemoveConsoleMessage;
            [ai] fn BotNextConsoleMessage(chatstate: c_int, cm: &mut bot_consolemessage_t)
                -> c_int = BotNextConsoleMessage;
            [ai] fn BotNumConsoleMessages(chatstate: c_int) -> c_int = BotNumConsoleMessages;
            /// a var NULL in the C: None
            [ai] fn BotInitialChat(chatstate: c_int, type_: &CStr, mcontext: c_int, var0: Option<&CStr>,
                var1: Option<&CStr>, var2: Option<&CStr>, var3: Option<&CStr>, var4: Option<&CStr>,
                var5: Option<&CStr>, var6: Option<&CStr>, var7: Option<&CStr>) = BotInitialChat;
            [ai] fn BotNumInitialChats(chatstate: c_int, type_: &CStr) -> c_int = BotNumInitialChats;
            /// a var NULL in the C: None
            [ai] fn BotReplyChat(chatstate: c_int, message: &CStr, mcontext: c_int, vcontext: c_int,
                var0: Option<&CStr>, var1: Option<&CStr>, var2: Option<&CStr>, var3: Option<&CStr>,
                var4: Option<&CStr>, var5: Option<&CStr>, var6: Option<&CStr>, var7: Option<&CStr>)
                -> c_int = BotReplyChat;
            [ai] fn BotChatLength(chatstate: c_int) -> c_int = BotChatLength;
            [ai] fn BotEnterChat(chatstate: c_int, client: c_int, sendto: c_int) = BotEnterChat;
            /// size = buf.len()
            [ai] fn BotGetChatMessage(chatstate: c_int, buf: &mut [c_char]) = BotGetChatMessage;
            [ai] fn StringContains(str1: &CStr, str2: &CStr, casesensitive: c_int) -> c_int = StringContains;
            [ai] fn BotFindMatch(str_: &CStr, match_: &mut bot_match_t, context: c_ulong) -> c_int = BotFindMatch;
            /// size = buf.len()
            [ai] fn BotMatchVariable(match_: &bot_match_t, variable: c_int, buf: &mut [c_char])
                = BotMatchVariable;
            /// in place, in a NUL-terminated buffer
            [ai] fn UnifyWhiteSpaces(string: &mut [c_char]) = UnifyWhiteSpaces;
            /// in place, in a NUL-terminated buffer (MAX_MESSAGE_SIZE in the game)
            [ai] fn BotReplaceSynonyms(string: &mut [c_char], context: c_ulong) = BotReplaceSynonyms;
            [ai] fn BotLoadChatFile(chatstate: c_int, chatfile: &CStr, chatname: &CStr)
                -> c_int = BotLoadChatFile;
            [ai] fn BotSetChatGender(chatstate: c_int, gender: c_int) = BotSetChatGender;
            [ai] fn BotSetChatName(chatstate: c_int, name: &CStr, client: c_int) = BotSetChatName;
            [ai] fn BotResetGoalState(goalstate: c_int) = BotResetGoalState;
            [ai] fn BotResetAvoidGoals(goalstate: c_int) = BotResetAvoidGoals;
            [ai] fn BotRemoveFromAvoidGoals(goalstate: c_int, number: c_int) = BotRemoveFromAvoidGoals;
            [ai] fn BotPushGoal(goalstate: c_int, goal: &bot_goal_t) = BotPushGoal;
            [ai] fn BotPopGoal(goalstate: c_int) = BotPopGoal;
            [ai] fn BotEmptyGoalStack(goalstate: c_int) = BotEmptyGoalStack;
            [ai] fn BotDumpAvoidGoals(goalstate: c_int) = BotDumpAvoidGoals;
            [ai] fn BotDumpGoalStack(goalstate: c_int) = BotDumpGoalStack;
            /// size = name.len()
            [ai] fn BotGoalName(number: c_int, name: &mut [c_char]) = BotGoalName;
            [ai] fn BotGetTopGoal(goalstate: c_int, goal: &mut bot_goal_t) -> c_int = BotGetTopGoal;
            [ai] fn BotGetSecondGoal(goalstate: c_int, goal: &mut bot_goal_t) -> c_int = BotGetSecondGoal;
            [ai] fn BotChooseLTGItem(goalstate: c_int, origin: &vec3_t, inventory: &[c_int], travelflags: c_int)
                -> c_int = BotChooseLTGItem;
            /// ltg NULL in the C: None
            [ai] fn BotChooseNBGItem(goalstate: c_int, origin: &vec3_t, inventory: &[c_int],
                travelflags: c_int, ltg: Option<&bot_goal_t>, maxtime: f32) -> c_int = BotChooseNBGItem;
            [ai] fn BotTouchingGoal(origin: &vec3_t, goal: &bot_goal_t) -> c_int = BotTouchingGoal;
            [ai] fn BotItemGoalInVisButNotVisible(viewer: c_int, eye: &vec3_t, viewangles: &vec3_t,
                goal: &bot_goal_t) -> c_int = BotItemGoalInVisButNotVisible;
            [ai] fn BotGetLevelItemGoal(index: c_int, classname: &CStr, goal: &mut bot_goal_t)
                -> c_int = BotGetLevelItemGoal;
            [ai] fn BotGetNextCampSpotGoal(num: c_int, goal: &mut bot_goal_t) -> c_int = BotGetNextCampSpotGoal;
            [ai] fn BotGetMapLocationGoal(name: &CStr, goal: &mut bot_goal_t) -> c_int = BotGetMapLocationGoal;
            [ai] fn BotAvoidGoalTime(goalstate: c_int, number: c_int) -> f32 = BotAvoidGoalTime;
            [ai] fn BotSetAvoidGoalTime(goalstate: c_int, number: c_int, avoidtime: f32) = BotSetAvoidGoalTime;
            [ai] fn BotInitLevelItems() = BotInitLevelItems;
            [ai] fn BotUpdateEntityItems() = BotUpdateEntityItems;
            [ai] fn BotLoadItemWeights(goalstate: c_int, filename: &CStr) -> c_int = BotLoadItemWeights;
            [ai] fn BotFreeItemWeights(goalstate: c_int) = BotFreeItemWeights;
            [ai] fn BotInterbreedGoalFuzzyLogic(parent1: c_int, parent2: c_int, child: c_int)
                = BotInterbreedGoalFuzzyLogic;
            [ai] fn BotSaveGoalFuzzyLogic(goalstate: c_int, filename: &CStr) = BotSaveGoalFuzzyLogic;
            [ai] fn BotMutateGoalFuzzyLogic(goalstate: c_int, range: f32) = BotMutateGoalFuzzyLogic;
            [ai] fn BotAllocGoalState(client: c_int) -> c_int = BotAllocGoalState;
            [ai] fn BotFreeGoalState(handle: c_int) = BotFreeGoalState;
            [ai] fn BotResetMoveState(movestate: c_int) = BotResetMoveState;
            [ai] fn BotMoveToGoal(result: &mut bot_moveresult_t, movestate: c_int, goal: &bot_goal_t,
                travelflags: c_int) = BotMoveToGoal;
            [ai] fn BotMoveInDirection(movestate: c_int, dir: &vec3_t, speed: f32, type_: c_int)
                -> c_int = BotMoveInDirection;
            [ai] fn BotResetAvoidReach(movestate: c_int) = BotResetAvoidReach;
            [ai] fn BotResetLastAvoidReach(movestate: c_int) = BotResetLastAvoidReach;
            [ai] fn BotReachabilityArea(origin: &vec3_t, testground: c_int) -> c_int = BotReachabilityArea;
            [ai] fn BotMovementViewTarget(movestate: c_int, goal: &bot_goal_t, travelflags: c_int,
                lookahead: f32, target: &mut vec3_t) -> c_int = BotMovementViewTarget;
            [ai] fn BotPredictVisiblePosition(origin: &vec3_t, areanum: c_int, goal: &bot_goal_t,
                travelflags: c_int, target: &mut vec3_t) -> c_int = BotPredictVisiblePosition;
            [ai] fn BotAllocMoveState() -> c_int = BotAllocMoveState;
            [ai] fn BotFreeMoveState(handle: c_int) = BotFreeMoveState;
            [ai] fn BotInitMoveState(handle: c_int, initmove: &bot_initmove_t) = BotInitMoveState;
            [ai] fn BotAddAvoidSpot(movestate: c_int, origin: &vec3_t, radius: f32, type_: c_int)
                = BotAddAvoidSpot;
            [ai] fn BotChooseBestFightWeapon(weaponstate: c_int, inventory: &[c_int])
                -> c_int = BotChooseBestFightWeapon;
            [ai] fn BotGetWeaponInfo(weaponstate: c_int, weapon: c_int, weaponinfo: &mut weaponinfo_t)
                = BotGetWeaponInfo;
            [ai] fn BotLoadWeaponWeights(weaponstate: c_int, filename: &CStr) -> c_int = BotLoadWeaponWeights;
            [ai] fn BotAllocWeaponState() -> c_int = BotAllocWeaponState;
            [ai] fn BotFreeWeaponState(weaponstate: c_int) = BotFreeWeaponState;
            [ai] fn BotResetWeaponState(weaponstate: c_int) = BotResetWeaponState;
            /// numranks = ranks.len()
            [ai] fn GeneticParentsAndChildSelection(ranks: &mut [f32], parent1: &mut c_int,
                parent2: &mut c_int, child: &mut c_int) -> c_int = GeneticParentsAndChildSelection;
            [] fn BotLibSetup() -> c_int = Export_BotLibSetup;
            [] fn BotLibShutdown() -> c_int = Export_BotLibShutdown;
            [] fn BotLibVarSet(var_name: &CStr, value: &CStr) -> c_int = Export_BotLibVarSet;
            /// size = value.len()
            [] fn BotLibVarGet(var_name: &CStr, value: &mut [c_char]) -> c_int = Export_BotLibVarGet;
            [] fn PC_AddGlobalDefine(string: &CStr) -> c_int = PC_AddGlobalDefine;
            [] fn PC_LoadSourceHandle(filename: &CStr) -> c_int = PC_LoadSourceHandle;
            [] fn PC_FreeSourceHandle(handle: c_int) -> c_int = PC_FreeSourceHandle;
            [] fn PC_ReadTokenHandle(handle: c_int, pc_token: &mut pc_token_t) -> c_int = PC_ReadTokenHandle;
            /// the name into `filename` (MAX_QPATH in the callers)
            [] fn PC_SourceFileAndLine(handle: c_int, filename: &mut [c_char], line: &mut c_int)
                -> c_int = PC_SourceFileAndLine;
            [] fn BotLibStartFrame(time: f32) -> c_int = Export_BotLibStartFrame;
            [] fn BotLibLoadMap(mapname: &CStr) -> c_int = Export_BotLibLoadMap;
            [] fn BotLibUpdateEntity(ent: c_int, state: Option<&bot_entitystate_t>) -> c_int = Export_BotLibUpdateEntity;
            [] fn Test(parm0: c_int, parm1: &CStr, parm2: &mut vec3_t, parm3: &mut vec3_t)
                -> c_int = BotExportTest;
            }
            nostate {
            [ea] fn EA_Command(client: c_int, command: &CStr) = EA_Command;
            [ea] fn EA_Say(client: c_int, str_: &CStr) = EA_Say;
            [ea] fn EA_SayTeam(client: c_int, str_: &CStr) = EA_SayTeam;
            }
        }
    };
}

/// Declares the trait and implements it for the Rust botlib.
macro_rules! botlib_trait {
    (
        state { $($(#[$sa:meta])* [$($ssub:ident)?] fn $sname:ident($($sarg:ident: $sty:ty),* $(,)?) $(-> $sret:ty)? = $sfunc:ident;)* }
        nostate { $($(#[$na:meta])* [$($nsub:ident)?] fn $nname:ident($($narg:ident: $nty:ty),* $(,)?) $(-> $nret:ty)? = $nfunc:ident;)* }
    ) => {
        /// What the botlib gives the engine: botlib.h's `botlib_export_t`
        /// (its `aas`, `ea` and `ai` sub-tables flattened), under the C's
        /// names. The server reaches the botlib only through this
        /// (`GetBotLibAPI`), so that a test can put a stand-in behind it.
        pub trait BotLib: Sync {
            $($(#[$sa])* fn $sname(&self, $($sarg: $sty),*) $(-> $sret)?;)*
            $($(#[$na])* fn $nname(&self, $($narg: $nty),*) $(-> $nret)?;)*
        }

        impl BotLib for Botlib {
            $(
                #[inline]
                fn $sname(&self, $($sarg: $sty),*) $(-> $sret)? {
                    let mut bl = BOTLIB.enter();
                    $sfunc($($sarg,)* Part::part(&mut *bl))
                }
            )*
            $(
                #[inline]
                fn $nname(&self, $($narg: $nty),*) $(-> $nret)? {
                    $nfunc($($narg),*)
                }
            )*
        }
    };
}

/// The botlib (its state is [`BOTLIB`]: there is one).
pub struct Botlib;

botlib_exports!(botlib_trait);

/// The engine's entry point: the engine's imports in, the botlib out (None
/// for another API version).
pub fn GetBotLibAPI(apiVersion: c_int, import: &'static dyn BotImport) -> Option<&'static dyn BotLib> {
    *IMPORT.write().unwrap_or_else(|e| e.into_inner()) = Some(import);
    if apiVersion != BOTLIB_API_VERSION {
        bprint!(PRT_ERROR, "Mismatched BOTLIB_API_VERSION: expected %i, got %i\n", BOTLIB_API_VERSION, apiVersion);
        return None;
    }
    Some(&Botlib)
}
