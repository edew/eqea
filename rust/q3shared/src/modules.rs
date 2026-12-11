//! The engine and the game modules linked into it, as Rust traits: what a
//! module calls in the engine (its imports: id's system calls, the
//! `trap_` functions) and what the engine calls in a module (its exports:
//! id's vmMain commands).
//!
//! In id's C both went through one integer interface, so that a QVM and a
//! native .so looked alike: the module called `syscall(G_TRACE, ...)` with
//! every argument cast to an intptr_t, and the engine called
//! `vmMain(GAME_RUN_FRAME, time, ...)`. A native module here is linked into
//! the same executable, so it calls the engine's methods with their own
//! types, and the engine calls the module's. A QVM still speaks the
//! integers (the engine's `*_SystemCalls` and `vm_call`).
//!
//! An import that can fail returns a [`ComResult`]; the module raises the
//! error (`or_raise`), and the engine's call into the module catches it, as
//! it caught a native module's syscall error before.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(non_snake_case, clippy::too_many_arguments, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int, c_ulong, CStr};
use std::sync::atomic::{AtomicPtr, Ordering};

use crate::error::ComResult;
use q3types::*;

/// Where a module keeps the imports the engine gave it: one `&'static dyn`
/// trait object, set at VM_Create, read at every call. `T` is the trait
/// (`dyn GameImports`); the engine hands over a `&'static &'static dyn`,
/// so that the slot is one atomic pointer.
pub struct Slot<T: ?Sized + 'static>(AtomicPtr<&'static T>);

impl<T: ?Sized + 'static> Slot<T> {
    pub const fn new() -> Self {
        Slot(AtomicPtr::new(std::ptr::null_mut()))
    }

    pub fn set(&self, v: &'static &'static T) {
        self.0.store(v as *const &'static T as *mut &'static T, Ordering::Release);
    }

    /// The imports. Aborts before [`Slot::set`] (the C jumped to address
    /// -1: a module calls the engine only once VM_Create has set them).
    #[inline(always)]
    pub fn get(&self) -> &'static T {
        let p = self.0.load(Ordering::Acquire);
        if p.is_null() {
            std::process::abort();
        }
        // SAFETY: only set stores, and it stores a &'static &'static T
        unsafe { *p }
    }
}

impl<T: ?Sized + 'static> Default for Slot<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// What the game module (qagame) calls in the server: g_public.h's
/// gameImport_t, under the trap_ functions' names. A pointer the C passes
/// as an out-buffer and its size is a slice here.
pub trait GameImports: Sync {
    fn Printf(&self, fmt: &CStr) -> ComResult<()>;
    fn Error(&self, fmt: &CStr) -> ComResult<()>;
    fn Milliseconds(&self) -> ComResult<c_int>;
    fn Argc(&self) -> ComResult<c_int>;
    fn Argv(&self, n_: c_int, buffer: &mut [c_char]) -> ComResult<()>;
    fn FS_FOpenFile(&self, qpath: &CStr, f: &mut fileHandle_t, mode: fsMode_t) -> ComResult<c_int>;
    fn FS_Read(&self, buffer: &mut [c_char], f: fileHandle_t) -> ComResult<()>;
    fn FS_Write(&self, buffer: &[c_char], f: fileHandle_t) -> ComResult<()>;
    fn FS_FCloseFile(&self, f: fileHandle_t) -> ComResult<()>;
    fn FS_GetFileList(&self, path: &CStr, extension: &CStr, listbuf: &mut [c_char]) -> ComResult<c_int>;
    fn SendConsoleCommand(&self, exec_when: c_int, text: &CStr) -> ComResult<()>;
    fn Cvar_Register(&self, cvar: Option<&mut vmCvar_t>, var_name: &CStr, value: &CStr, flags: c_int) -> ComResult<()>;
    fn Cvar_Update(&self, cvar: &mut vmCvar_t) -> ComResult<()>;
    fn Cvar_Set(&self, var_name: &CStr, value: &CStr) -> ComResult<()>;
    fn Cvar_VariableIntegerValue(&self, var_name: &CStr) -> ComResult<c_int>;
    fn Cvar_VariableStringBuffer(&self, var_name: &CStr, buffer: &mut [c_char]) -> ComResult<()>;
    unsafe fn LocateGameData(
        &self,
        gEnts: *mut sharedEntity_t,
        numGEntities: c_int,
        sizeofGEntity_t: c_int,
        clients: *mut playerState_t,
        sizeofGClient: c_int,
    ) -> ComResult<()>;
    fn DropClient(&self, clientNum: c_int, reason: &CStr) -> ComResult<()>;
    fn SendServerCommand(&self, clientNum: c_int, text: &CStr) -> ComResult<()>;
    fn SetConfigstring(&self, num: c_int, string: Option<&CStr>) -> ComResult<()>;
    fn GetConfigstring(&self, num: c_int, buffer: &mut [c_char]) -> ComResult<()>;
    fn GetUserinfo(&self, num: c_int, buffer: &mut [c_char]) -> ComResult<()>;
    fn SetUserinfo(&self, num: c_int, buffer: &CStr) -> ComResult<()>;
    fn GetServerinfo(&self, buffer: &mut [c_char]) -> ComResult<()>;
    fn SetBrushModel(&self, ent: &mut sharedEntity_t, name: Option<&CStr>) -> ComResult<()>;
    fn Trace(
        &self,
        start: &vec3_t,
        mins: Option<&vec3_t>,
        maxs: Option<&vec3_t>,
        end: &vec3_t,
        passEntityNum: c_int,
        contentmask: c_int,
    ) -> ComResult<trace_t>;
    fn PointContents(&self, point: &vec3_t, passEntityNum: c_int) -> ComResult<c_int>;
    fn InPVS(&self, p1: &vec3_t, p2: &vec3_t) -> ComResult<bool>;
    fn AdjustAreaPortalState(&self, ent: &mut sharedEntity_t, open: bool) -> ComResult<()>;
    fn LinkEntity(&self, ent: &mut sharedEntity_t) -> ComResult<()>;
    fn UnlinkEntity(&self, ent: &mut sharedEntity_t) -> ComResult<()>;
    fn EntitiesInBox(&self, mins: &vec3_t, maxs: &vec3_t, list: &mut [c_int]) -> ComResult<c_int>;
    fn EntityContact(&self, mins: &vec3_t, maxs: &vec3_t, ent: &sharedEntity_t) -> ComResult<bool>;
    fn BotAllocateClient(&self) -> ComResult<c_int>;
    fn GetUsercmd(&self, clientNum: c_int) -> ComResult<usercmd_t>;
    fn GetEntityToken(&self, buffer: &mut [c_char]) -> ComResult<bool>;
    fn SnapVector(&self, v: &mut vec3_t) -> ComResult<()>;
    fn BotLibSetup(&self) -> ComResult<c_int>;
    fn BotLibShutdown(&self) -> ComResult<c_int>;
    fn BotLibVarSet(&self, var_name: &CStr, value: &CStr) -> ComResult<c_int>;
    fn BotLibDefine(&self, string: &CStr) -> ComResult<c_int>;
    fn BotLibStartFrame(&self, time: f32) -> ComResult<c_int>;
    fn BotLibLoadMap(&self, mapname: &CStr) -> ComResult<c_int>;
    fn BotLibUpdateEntity(&self, ent: c_int, bue: Option<&bot_entitystate_t>) -> ComResult<c_int>;
    fn BotGetSnapshotEntity(&self, clientNum: c_int, sequence: c_int) -> ComResult<c_int>;
    fn BotGetServerCommand(&self, clientNum: c_int, message: &mut [c_char]) -> ComResult<c_int>;
    fn BotUserCommand(&self, clientNum: c_int, ucmd: &usercmd_t) -> ComResult<()>;
    fn AAS_EntityInfo(&self, entnum: c_int, info: &mut aas_entityinfo_t) -> ComResult<()>;
    fn AAS_Initialized(&self) -> ComResult<c_int>;
    fn AAS_PresenceTypeBoundingBox(&self, presencetype: c_int, mins: &mut vec3_t, maxs: &mut vec3_t) -> ComResult<()>;
    fn AAS_Time(&self) -> ComResult<f32>;
    fn AAS_PointAreaNum(&self, point: &vec3_t) -> ComResult<c_int>;
    fn AAS_TraceAreas(
        &self,
        start: &vec3_t,
        end: &vec3_t,
        areas: &mut [c_int],
        points: Option<&mut [vec3_t]>,
    ) -> ComResult<c_int>;
    fn AAS_BBoxAreas(&self, absmins: &vec3_t, absmaxs: &vec3_t, areas: &mut [c_int]) -> ComResult<c_int>;
    fn AAS_AreaInfo(&self, areanum: c_int, info: &mut aas_areainfo_t) -> ComResult<c_int>;
    fn AAS_PointContents(&self, point: &vec3_t) -> ComResult<c_int>;
    fn AAS_NextBSPEntity(&self, ent: c_int) -> ComResult<c_int>;
    fn AAS_ValueForBSPEpairKey(&self, ent: c_int, key: &CStr, value: &mut [c_char]) -> ComResult<c_int>;
    fn AAS_VectorForBSPEpairKey(&self, ent: c_int, key: &CStr, v: &mut vec3_t) -> ComResult<c_int>;
    fn AAS_FloatForBSPEpairKey(&self, ent: c_int, key: &CStr, value: &mut f32) -> ComResult<c_int>;
    fn AAS_IntForBSPEpairKey(&self, ent: c_int, key: &CStr, value: &mut c_int) -> ComResult<c_int>;
    fn AAS_AreaReachability(&self, areanum: c_int) -> ComResult<c_int>;
    fn AAS_AreaTravelTimeToGoalArea(
        &self,
        areanum: c_int,
        origin: &vec3_t,
        goalareanum: c_int,
        travelflags: c_int,
    ) -> ComResult<c_int>;
    fn AAS_EnableRoutingArea(&self, areanum: c_int, enable: c_int) -> ComResult<c_int>;
    fn AAS_PredictRoute(
        &self,
        route: &mut aas_predictroute_t,
        areanum: c_int,
        origin: &vec3_t,
        goalareanum: c_int,
        travelflags: c_int,
        maxareas: c_int,
        maxtime: c_int,
        stopevent: c_int,
        stopcontents: c_int,
        stoptfl: c_int,
        stopareanum: c_int,
    ) -> ComResult<c_int>;
    fn AAS_AlternativeRouteGoals(
        &self,
        start: &vec3_t,
        startareanum: c_int,
        goal: &vec3_t,
        goalareanum: c_int,
        travelflags: c_int,
        altroutegoals: &mut [aas_altroutegoal_t],
        type_: c_int,
    ) -> ComResult<c_int>;
    fn AAS_Swimming(&self, origin: &vec3_t) -> ComResult<c_int>;
    fn AAS_PredictClientMovement(
        &self,
        move_: &mut aas_clientmove_t,
        entnum: c_int,
        origin: &vec3_t,
        presencetype: c_int,
        onground: c_int,
        velocity: &vec3_t,
        cmdmove: &vec3_t,
        cmdframes: c_int,
        maxframes: c_int,
        frametime: f32,
        stopevent: c_int,
        stopareanum: c_int,
        visualize: c_int,
    ) -> ComResult<c_int>;
    fn EA_SayTeam(&self, client: c_int, str_: &CStr) -> ComResult<()>;
    fn EA_Command(&self, client: c_int, command: &CStr) -> ComResult<()>;
    fn EA_Action(&self, client: c_int, action: c_int) -> ComResult<()>;
    fn EA_Gesture(&self, client: c_int) -> ComResult<()>;
    fn EA_Talk(&self, client: c_int) -> ComResult<()>;
    fn EA_Attack(&self, client: c_int) -> ComResult<()>;
    fn EA_Use(&self, client: c_int) -> ComResult<()>;
    fn EA_Respawn(&self, client: c_int) -> ComResult<()>;
    fn EA_Crouch(&self, client: c_int) -> ComResult<()>;
    fn EA_SelectWeapon(&self, client: c_int, weapon: c_int) -> ComResult<()>;
    fn EA_View(&self, client: c_int, viewangles: &vec3_t) -> ComResult<()>;
    fn EA_GetInput(&self, client: c_int, thinktime: f32, input: &mut bot_input_t) -> ComResult<()>;
    fn EA_ResetInput(&self, client: c_int) -> ComResult<()>;
    fn BotLoadCharacter(&self, charfile: &CStr, skill: f32) -> ComResult<c_int>;
    fn BotFreeCharacter(&self, character: c_int) -> ComResult<()>;
    fn Characteristic_BFloat(&self, character: c_int, index: c_int, min: f32, max: f32) -> ComResult<f32>;
    fn Characteristic_BInteger(&self, character: c_int, index: c_int, min: c_int, max: c_int) -> ComResult<c_int>;
    fn Characteristic_String(&self, character: c_int, index: c_int, buf: &mut [c_char]) -> ComResult<()>;
    fn BotAllocChatState(&self) -> ComResult<c_int>;
    fn BotFreeChatState(&self, handle: c_int) -> ComResult<()>;
    fn BotQueueConsoleMessage(&self, chatstate: c_int, type_: c_int, message: &CStr) -> ComResult<()>;
    fn BotRemoveConsoleMessage(&self, chatstate: c_int, handle: c_int) -> ComResult<()>;
    fn BotNextConsoleMessage(&self, chatstate: c_int, cm: &mut bot_consolemessage_t) -> ComResult<c_int>;
    fn BotNumConsoleMessages(&self, chatstate: c_int) -> ComResult<c_int>;
    fn BotInitialChat(
        &self,
        chatstate: c_int,
        type_: &CStr,
        mcontext: c_int,
        vars: [Option<&CStr>; 8],
    ) -> ComResult<()>;
    fn BotNumInitialChats(&self, chatstate: c_int, type_: &CStr) -> ComResult<c_int>;
    fn BotReplyChat(
        &self,
        chatstate: c_int,
        message: &CStr,
        mcontext: c_int,
        vcontext: c_int,
        vars: [Option<&CStr>; 8],
    ) -> ComResult<c_int>;
    fn BotEnterChat(&self, chatstate: c_int, client: c_int, sendto: c_int) -> ComResult<()>;
    fn BotGetChatMessage(&self, chatstate: c_int, buf: &mut [c_char]) -> ComResult<()>;
    fn BotFindMatch(&self, str_: &CStr, match_: &mut bot_match_t, context: c_ulong) -> ComResult<c_int>;
    fn BotMatchVariable(&self, match_: &mut bot_match_t, variable: c_int, buf: &mut [c_char]) -> ComResult<()>;
    unsafe fn UnifyWhiteSpaces(&self, string: *mut c_char) -> ComResult<()>;
    unsafe fn BotReplaceSynonyms(&self, string: *mut c_char, context: c_ulong) -> ComResult<()>;
    fn BotLoadChatFile(&self, chatstate: c_int, chatfile: &CStr, chatname: &CStr) -> ComResult<c_int>;
    fn BotSetChatGender(&self, chatstate: c_int, gender: c_int) -> ComResult<()>;
    fn BotSetChatName(&self, chatstate: c_int, name: &CStr, client: c_int) -> ComResult<()>;
    fn BotResetGoalState(&self, goalstate: c_int) -> ComResult<()>;
    fn BotResetAvoidGoals(&self, goalstate: c_int) -> ComResult<()>;
    fn BotRemoveFromAvoidGoals(&self, goalstate: c_int, number: c_int) -> ComResult<()>;
    fn BotPushGoal(&self, goalstate: c_int, goal: &bot_goal_t) -> ComResult<()>;
    fn BotPopGoal(&self, goalstate: c_int) -> ComResult<()>;
    fn BotEmptyGoalStack(&self, goalstate: c_int) -> ComResult<()>;
    fn BotDumpAvoidGoals(&self, goalstate: c_int) -> ComResult<()>;
    fn BotDumpGoalStack(&self, goalstate: c_int) -> ComResult<()>;
    fn BotGoalName(&self, number: c_int, name: &mut [c_char]) -> ComResult<()>;
    fn BotGetTopGoal(&self, goalstate: c_int, goal: &mut bot_goal_t) -> ComResult<c_int>;
    fn BotGetSecondGoal(&self, goalstate: c_int, goal: &mut bot_goal_t) -> ComResult<c_int>;
    fn BotChooseLTGItem(
        &self,
        goalstate: c_int,
        origin: &vec3_t,
        inventory: &[c_int],
        travelflags: c_int,
    ) -> ComResult<c_int>;
    fn BotChooseNBGItem(
        &self,
        goalstate: c_int,
        origin: &vec3_t,
        inventory: &[c_int],
        travelflags: c_int,
        ltg: Option<&bot_goal_t>,
        maxtime: f32,
    ) -> ComResult<c_int>;
    fn BotTouchingGoal(&self, origin: &vec3_t, goal: &bot_goal_t) -> ComResult<c_int>;
    fn BotItemGoalInVisButNotVisible(
        &self,
        viewer: c_int,
        eye: &vec3_t,
        viewangles: &vec3_t,
        goal: &bot_goal_t,
    ) -> ComResult<c_int>;
    fn BotGetLevelItemGoal(&self, index: c_int, classname: &CStr, goal: &mut bot_goal_t) -> ComResult<c_int>;
    fn BotGetNextCampSpotGoal(&self, num: c_int, goal: &mut bot_goal_t) -> ComResult<c_int>;
    fn BotSetAvoidGoalTime(&self, goalstate: c_int, number: c_int, avoidtime: f32) -> ComResult<()>;
    fn BotUpdateEntityItems(&self) -> ComResult<()>;
    fn BotLoadItemWeights(&self, goalstate: c_int, filename: &CStr) -> ComResult<c_int>;
    fn BotInterbreedGoalFuzzyLogic(&self, parent1: c_int, parent2: c_int, child: c_int) -> ComResult<()>;
    fn BotSaveGoalFuzzyLogic(&self, goalstate: c_int, filename: &CStr) -> ComResult<()>;
    fn BotMutateGoalFuzzyLogic(&self, goalstate: c_int, range: f32) -> ComResult<()>;
    fn BotAllocGoalState(&self, state: c_int) -> ComResult<c_int>;
    fn BotFreeGoalState(&self, handle: c_int) -> ComResult<()>;
    fn BotResetMoveState(&self, movestate: c_int) -> ComResult<()>;
    fn BotAddAvoidSpot(&self, movestate: c_int, origin: &vec3_t, radius: f32, type_: c_int) -> ComResult<()>;
    fn BotMoveToGoal(
        &self,
        result: &mut bot_moveresult_t,
        movestate: c_int,
        goal: &bot_goal_t,
        travelflags: c_int,
    ) -> ComResult<()>;
    fn BotMoveInDirection(&self, movestate: c_int, dir: &vec3_t, speed: f32, type_: c_int) -> ComResult<c_int>;
    fn BotResetAvoidReach(&self, movestate: c_int) -> ComResult<()>;
    fn BotResetLastAvoidReach(&self, movestate: c_int) -> ComResult<()>;
    fn BotMovementViewTarget(
        &self,
        movestate: c_int,
        goal: &bot_goal_t,
        travelflags: c_int,
        lookahead: f32,
        target: &mut vec3_t,
    ) -> ComResult<c_int>;
    fn BotPredictVisiblePosition(
        &self,
        origin: &vec3_t,
        areanum: c_int,
        goal: &bot_goal_t,
        travelflags: c_int,
        target: &mut vec3_t,
    ) -> ComResult<c_int>;
    fn BotAllocMoveState(&self) -> ComResult<c_int>;
    fn BotFreeMoveState(&self, handle: c_int) -> ComResult<()>;
    fn BotInitMoveState(&self, handle: c_int, initmove: &bot_initmove_t) -> ComResult<()>;
    fn BotChooseBestFightWeapon(&self, weaponstate: c_int, inventory: &[c_int]) -> ComResult<c_int>;
    fn BotGetWeaponInfo(&self, weaponstate: c_int, weapon: c_int, weaponinfo: &mut weaponinfo_t) -> ComResult<()>;
    fn BotLoadWeaponWeights(&self, weaponstate: c_int, filename: &CStr) -> ComResult<c_int>;
    fn BotAllocWeaponState(&self) -> ComResult<c_int>;
    fn BotFreeWeaponState(&self, weaponstate: c_int) -> ComResult<()>;
    fn BotResetWeaponState(&self, weaponstate: c_int) -> ComResult<()>;
    fn GeneticParentsAndChildSelection(
        &self,
        ranks: &mut [f32],
        parent1: &mut c_int,
        parent2: &mut c_int,
        child: &mut c_int,
    ) -> ComResult<c_int>;
}

/// What the server calls in the game module: g_public.h's gameExport_t
/// (vmMain's commands).
pub trait GameExports: Sync {
    /// GAME_INIT
    fn Init(&self, levelTime: c_int, randomSeed: c_int, restart: bool);
    /// GAME_SHUTDOWN
    fn Shutdown(&self, restart: bool);
    /// GAME_CLIENT_CONNECT: None, or the reason the client is refused
    fn ClientConnect(&self, clientNum: c_int, firstTime: bool, isBot: bool) -> Option<std::ffi::CString>;
    /// GAME_CLIENT_BEGIN
    fn ClientBegin(&self, clientNum: c_int);
    /// GAME_CLIENT_USERINFO_CHANGED
    fn ClientUserinfoChanged(&self, clientNum: c_int);
    /// GAME_CLIENT_DISCONNECT
    fn ClientDisconnect(&self, clientNum: c_int);
    /// GAME_CLIENT_COMMAND
    fn ClientCommand(&self, clientNum: c_int);
    /// GAME_CLIENT_THINK
    fn ClientThink(&self, clientNum: c_int);
    /// GAME_RUN_FRAME
    fn RunFrame(&self, levelTime: c_int);
    /// GAME_CONSOLE_COMMAND: whether the game took the command
    fn ConsoleCommand(&self) -> bool;
    /// BOTAI_START_FRAME
    fn BotAIStartFrame(&self, time: c_int) -> c_int;
}

/// The most arguments a system call takes, the call number included
/// (vm_local.h's MAX_VMSYSCALL_ARGS)
pub const MAX_VMSYSCALL_ARGS: usize = q3types::MAX_VMSYSCALL_ARGS as usize;
/// id's integer interface, which the modules not yet on traits still use:
/// the engine's system call function a native module gets from dllEntry
/// (id's variadic `intptr_t syscall(intptr_t arg, ...)`): the call number,
/// then its arguments in the int encoding, the ones it does not take 0.
/// The engine reads and writes through the pointer arguments the call
/// takes, so they must be valid for it.
pub type SyscallFn = unsafe fn(&[isize; MAX_VMSYSCALL_ARGS]) -> isize;
/// A module's dllEntry in the integer interface
pub type DllEntryFn = fn(SyscallFn);
/// A module's vmMain in the integer interface: the command and twelve
/// arguments (VM_Call passes thirteen ints)
pub type ModuleMainFn = unsafe extern "C-unwind" fn(
    c_int,
    c_int,
    c_int,
    c_int,
    c_int,
    c_int,
    c_int,
    c_int,
    c_int,
    c_int,
    c_int,
    c_int,
    c_int,
) -> isize;

/// How the engine enters a module linked into the executable.
pub enum ModuleEntry {
    /// The game module: `set_imports` takes the server's imports, and the
    /// server calls `exports`
    Game { set_imports: fn(&'static &'static dyn GameImports), exports: &'static dyn GameExports },
    /// id's integer interface: dllEntry and vmMain
    Syscalls { dll_entry: DllEntryFn, vm_main: ModuleMainFn },
}

/// The imports the engine hands the module it creates (VM_Create): the
/// trait the module's [`ModuleEntry`] takes. A QVM, or a module in the
/// integer interface, gets the system call handler instead.
#[derive(Clone, Copy)]
pub enum ModuleImports {
    Syscalls,
    Game(&'static &'static dyn GameImports),
}
