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

use std::ffi::{c_char, c_int, c_long, c_ulong, CStr};

use crate::error::ComResult;
use q3types::*;

pub use q3core::global::Slot;
pub use q3core::region::Region;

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
    fn LocateGameData(
        &self,
        gEnts: Region,
        numGEntities: c_int,
        sizeofGEntity_t: c_int,
        clients: Region,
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
    fn UnifyWhiteSpaces(&self, string: &mut [c_char]) -> ComResult<()>;
    fn BotReplaceSynonyms(&self, string: &mut [c_char], context: c_ulong) -> ComResult<()>;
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

/// What the cgame module calls in the client: cg_public.h's
/// cgameImport_t, under the trap_ functions' names.
pub trait CgameImports: Sync {
    fn Print(&self, text: &CStr) -> ComResult<()>;
    fn Error(&self, text: &CStr) -> ComResult<()>;
    fn Milliseconds(&self) -> ComResult<c_int>;
    fn Cvar_Register(
        &self,
        vmCvar: Option<&mut vmCvar_t>,
        varName: &CStr,
        defaultValue: &CStr,
        flags: c_int,
    ) -> ComResult<()>;
    fn Cvar_Update(&self, vmCvar: &mut vmCvar_t) -> ComResult<()>;
    fn Cvar_Set(&self, var_name: &CStr, value: &CStr) -> ComResult<()>;
    fn Cvar_VariableStringBuffer(&self, var_name: &CStr, buffer: &mut [c_char]) -> ComResult<()>;
    fn Argc(&self) -> ComResult<c_int>;
    fn Argv(&self, n: c_int, buffer: &mut [c_char]) -> ComResult<()>;
    fn Args(&self, buffer: &mut [c_char]) -> ComResult<()>;
    fn FS_FOpenFile(&self, qpath: &CStr, f: Option<&mut fileHandle_t>, mode: fsMode_t) -> ComResult<c_int>;
    fn FS_Read(&self, buffer: &mut [c_char], f: fileHandle_t) -> ComResult<()>;
    fn FS_Write(&self, buffer: &[c_char], f: fileHandle_t) -> ComResult<()>;
    fn FS_FCloseFile(&self, f: fileHandle_t) -> ComResult<()>;
    fn FS_Seek(&self, f: fileHandle_t, offset: c_long, origin: c_int) -> ComResult<c_int>;
    fn SendConsoleCommand(&self, text: &CStr) -> ComResult<()>;
    fn AddCommand(&self, cmdName: &CStr) -> ComResult<()>;
    fn RemoveCommand(&self, cmdName: &CStr) -> ComResult<()>;
    fn SendClientCommand(&self, text: &CStr) -> ComResult<()>;
    fn UpdateScreen(&self) -> ComResult<()>;
    fn CM_LoadMap(&self, mapname: &CStr) -> ComResult<()>;
    fn CM_NumInlineModels(&self) -> ComResult<c_int>;
    fn CM_InlineModel(&self, index: c_int) -> ComResult<clipHandle_t>;
    fn CM_TempBoxModel(&self, mins: &vec3_t, maxs: &vec3_t) -> ComResult<clipHandle_t>;
    fn CM_TempCapsuleModel(&self, mins: &vec3_t, maxs: &vec3_t) -> ComResult<clipHandle_t>;
    fn CM_PointContents(&self, p: &vec3_t, model: clipHandle_t) -> ComResult<c_int>;
    fn CM_TransformedPointContents(
        &self,
        p: &vec3_t,
        model: clipHandle_t,
        origin: &vec3_t,
        angles: &vec3_t,
    ) -> ComResult<c_int>;
    fn CM_BoxTrace(
        &self,
        results: &mut trace_t,
        start: &vec3_t,
        end: &vec3_t,
        mins: Option<&vec3_t>,
        maxs: Option<&vec3_t>,
        model: clipHandle_t,
        brushmask: c_int,
    ) -> ComResult<()>;
    fn CM_CapsuleTrace(
        &self,
        results: &mut trace_t,
        start: &vec3_t,
        end: &vec3_t,
        mins: Option<&vec3_t>,
        maxs: Option<&vec3_t>,
        model: clipHandle_t,
        brushmask: c_int,
    ) -> ComResult<()>;
    fn CM_TransformedBoxTrace(
        &self,
        results: &mut trace_t,
        start: &vec3_t,
        end: &vec3_t,
        mins: Option<&vec3_t>,
        maxs: Option<&vec3_t>,
        model: clipHandle_t,
        brushmask: c_int,
        origin: &vec3_t,
        angles: &vec3_t,
    ) -> ComResult<()>;
    fn CM_TransformedCapsuleTrace(
        &self,
        results: &mut trace_t,
        start: &vec3_t,
        end: &vec3_t,
        mins: Option<&vec3_t>,
        maxs: Option<&vec3_t>,
        model: clipHandle_t,
        brushmask: c_int,
        origin: &vec3_t,
        angles: &vec3_t,
    ) -> ComResult<()>;
    fn CM_MarkFragments(
        &self,
        points: &[vec3_t],
        projection: &vec3_t,
        pointBuffer: &mut [vec3_t],
        fragmentBuffer: &mut [markFragment_t],
    ) -> ComResult<c_int>;
    fn S_StartSound(
        &self,
        origin: Option<&vec3_t>,
        entityNum: c_int,
        entchannel: c_int,
        sfx: sfxHandle_t,
    ) -> ComResult<()>;
    fn S_StartLocalSound(&self, sfx: sfxHandle_t, channelNum: c_int) -> ComResult<()>;
    fn S_ClearLoopingSounds(&self, killall: bool) -> ComResult<()>;
    fn S_AddLoopingSound(
        &self,
        entityNum: c_int,
        origin: &vec3_t,
        velocity: &vec3_t,
        sfx: sfxHandle_t,
    ) -> ComResult<()>;
    fn S_AddRealLoopingSound(
        &self,
        entityNum: c_int,
        origin: &vec3_t,
        velocity: &vec3_t,
        sfx: sfxHandle_t,
    ) -> ComResult<()>;
    fn S_StopLoopingSound(&self, entityNum: c_int) -> ComResult<()>;
    fn S_UpdateEntityPosition(&self, entityNum: c_int, origin: &vec3_t) -> ComResult<()>;
    fn S_Respatialize(&self, entityNum: c_int, origin: &vec3_t, axis: &[vec3_t; 3], inwater: c_int) -> ComResult<()>;
    fn S_RegisterSound(&self, sample: &CStr, compressed: bool) -> ComResult<sfxHandle_t>;
    fn S_StartBackgroundTrack(&self, intro: &CStr, loop_: &CStr) -> ComResult<()>;
    fn R_LoadWorldMap(&self, mapname: &CStr) -> ComResult<()>;
    fn R_RegisterModel(&self, name: &CStr) -> ComResult<qhandle_t>;
    fn R_RegisterSkin(&self, name: &CStr) -> ComResult<qhandle_t>;
    fn R_RegisterShader(&self, name: &CStr) -> ComResult<qhandle_t>;
    fn R_RegisterShaderNoMip(&self, name: &CStr) -> ComResult<qhandle_t>;
    fn R_RegisterFont(&self, fontName: &CStr, pointSize: c_int, font: &mut fontInfo_t) -> ComResult<()>;
    fn R_ClearScene(&self) -> ComResult<()>;
    fn R_AddRefEntityToScene(&self, re: &refEntity_t) -> ComResult<()>;
    fn R_AddPolyToScene(&self, hShader: qhandle_t, verts: &[polyVert_t]) -> ComResult<()>;
    fn R_AddLightToScene(&self, org: &vec3_t, intensity: f32, r: f32, g: f32, b: f32) -> ComResult<()>;
    fn R_AddAdditiveLightToScene(&self, org: &vec3_t, intensity: f32, r: f32, g: f32, b: f32) -> ComResult<()>;
    fn R_RenderScene(&self, fd: &refdef_t) -> ComResult<()>;
    fn R_SetColor(&self, rgba: Option<&vec4_t>) -> ComResult<()>;
    fn R_DrawStretchPic(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        s1: f32,
        t1: f32,
        s2: f32,
        t2: f32,
        hShader: qhandle_t,
    ) -> ComResult<()>;
    fn R_ModelBounds(&self, model: clipHandle_t, mins: &mut vec3_t, maxs: &mut vec3_t) -> ComResult<()>;
    fn R_LerpTag(
        &self,
        tag: &mut orientation_t,
        mod_: clipHandle_t,
        startFrame: c_int,
        endFrame: c_int,
        frac: f32,
        tagName: &CStr,
    ) -> ComResult<c_int>;
    fn R_RemapShader(&self, oldShader: &CStr, newShader: &CStr, timeOffset: &CStr) -> ComResult<()>;
    fn GetGlconfig(&self, glconfig: &mut glconfig_t) -> ComResult<()>;
    fn GetGameState(&self, gamestate: &mut gameState_t) -> ComResult<()>;
    fn GetCurrentSnapshotNumber(&self, snapshotNumber: &mut c_int, serverTime: &mut c_int) -> ComResult<()>;
    fn GetSnapshot(&self, snapshotNumber: c_int, snapshot: &mut snapshot_t) -> ComResult<bool>;
    fn GetServerCommand(&self, serverCommandNumber: c_int) -> ComResult<bool>;
    fn GetCurrentCmdNumber(&self) -> ComResult<c_int>;
    fn GetUserCmd(&self, cmdNumber: c_int, ucmd: &mut usercmd_t) -> ComResult<bool>;
    fn SetUserCmdValue(&self, stateValue: c_int, sensitivityScale: f32) -> ComResult<()>;
    fn MemoryRemaining(&self) -> ComResult<c_int>;
    fn Key_IsDown(&self, keynum: c_int) -> ComResult<bool>;
    fn Key_GetCatcher(&self) -> ComResult<c_int>;
    fn Key_SetCatcher(&self, catcher: c_int) -> ComResult<()>;
    fn Key_GetKey(&self, binding: &CStr) -> ComResult<c_int>;
    fn PC_AddGlobalDefine(&self, define: &CStr) -> ComResult<c_int>;
    fn PC_LoadSource(&self, filename: &CStr) -> ComResult<c_int>;
    fn PC_FreeSource(&self, handle: c_int) -> ComResult<c_int>;
    fn PC_ReadToken(&self, handle: c_int, pc_token: &mut pc_token_t) -> ComResult<c_int>;
    fn PC_SourceFileAndLine(&self, handle: c_int, filename: &mut [c_char], line: &mut c_int) -> ComResult<c_int>;
    fn S_StopBackgroundTrack(&self) -> ComResult<()>;
    fn RealTime(&self, qtime: &mut qtime_t) -> ComResult<c_int>;
    fn SnapVector(&self, v: &mut vec3_t) -> ComResult<()>;
    fn CIN_PlayCinematic(
        &self,
        arg0: &CStr,
        xpos: c_int,
        ypos: c_int,
        width: c_int,
        height: c_int,
        bits: c_int,
    ) -> ComResult<c_int>;
    fn CIN_StopCinematic(&self, handle: c_int) -> ComResult<e_status>;
    fn CIN_RunCinematic(&self, handle: c_int) -> ComResult<e_status>;
    fn CIN_DrawCinematic(&self, handle: c_int) -> ComResult<()>;
    fn CIN_SetExtents(&self, handle: c_int, x: c_int, y: c_int, w: c_int, h: c_int) -> ComResult<()>;
    fn GetEntityToken(&self, buffer: &mut [c_char]) -> ComResult<bool>;
    fn R_inPVS(&self, p1: &vec3_t, p2: &vec3_t) -> ComResult<bool>;
}

/// What the client calls in the cgame module: cg_public.h's cgameExport_t
/// (vmMain's commands).
pub trait CgameExports: Sync {
    /// CG_INIT
    fn Init(&self, serverMessageNum: c_int, serverCommandSequence: c_int, clientNum: c_int);
    /// CG_SHUTDOWN
    fn Shutdown(&self);
    /// CG_CONSOLE_COMMAND: whether the cgame took the command
    fn ConsoleCommand(&self) -> bool;
    /// CG_DRAW_ACTIVE_FRAME
    fn DrawActiveFrame(&self, serverTime: c_int, stereoView: stereoFrame_t, demoPlayback: bool);
    /// CG_CROSSHAIR_PLAYER
    fn CrosshairPlayer(&self) -> c_int;
    /// CG_LAST_ATTACKER
    fn LastAttacker(&self) -> c_int;
    /// CG_KEY_EVENT
    fn KeyEvent(&self, key: c_int, down: bool);
    /// CG_MOUSE_EVENT
    fn MouseEvent(&self, dx: c_int, dy: c_int);
    /// CG_EVENT_HANDLING
    fn EventHandling(&self, type_: c_int);
}

/// What the ui module calls in the client: ui_public.h's uiImport_t,
/// under the trap_ functions' names.
pub trait UiImports: Sync {
    fn Print(&self, string: &CStr) -> ComResult<()>;
    fn Error(&self, string: &CStr) -> ComResult<()>;
    fn Milliseconds(&self) -> ComResult<c_int>;
    fn Cvar_Register(&self, cvar: Option<&mut vmCvar_t>, var_name: &CStr, value: &CStr, flags: c_int) -> ComResult<()>;
    fn Cvar_Update(&self, cvar: &mut vmCvar_t) -> ComResult<()>;
    fn Cvar_Set(&self, var_name: &CStr, value: &CStr) -> ComResult<()>;
    fn Cvar_VariableValue(&self, var_name: &CStr) -> ComResult<f32>;
    fn Cvar_VariableStringBuffer(&self, var_name: &CStr, buffer: &mut [c_char]) -> ComResult<()>;
    fn Cvar_SetValue(&self, var_name: &CStr, value: f32) -> ComResult<()>;
    fn Cvar_Reset(&self, name: &CStr) -> ComResult<()>;
    fn Argc(&self) -> ComResult<c_int>;
    fn Argv(&self, n: c_int, buffer: &mut [c_char]) -> ComResult<()>;
    fn Cmd_ExecuteText(&self, exec_when: c_int, text: &CStr) -> ComResult<()>;
    fn FS_FOpenFile(&self, qpath: &CStr, f: Option<&mut fileHandle_t>, mode: fsMode_t) -> ComResult<c_int>;
    fn FS_Read(&self, buffer: &mut [u8], f: fileHandle_t) -> ComResult<()>;
    fn FS_Write(&self, buffer: &[u8], f: fileHandle_t) -> ComResult<()>;
    fn FS_FCloseFile(&self, f: fileHandle_t) -> ComResult<()>;
    fn FS_GetFileList(&self, path: &CStr, extension: &CStr, listbuf: &mut [c_char]) -> ComResult<c_int>;
    fn FS_Seek(&self, f: fileHandle_t, offset: c_long, origin: c_int) -> ComResult<c_int>;
    fn R_RegisterModel(&self, name: &CStr) -> ComResult<qhandle_t>;
    fn R_RegisterSkin(&self, name: &CStr) -> ComResult<qhandle_t>;
    fn R_RegisterFont(&self, fontName: &CStr, pointSize: c_int, font: &mut fontInfo_t) -> ComResult<()>;
    fn R_RegisterShaderNoMip(&self, name: &CStr) -> ComResult<qhandle_t>;
    fn R_ClearScene(&self) -> ComResult<()>;
    fn R_AddRefEntityToScene(&self, re: &refEntity_t) -> ComResult<()>;
    fn R_AddPolyToScene(&self, hShader: qhandle_t, verts: &[polyVert_t]) -> ComResult<()>;
    fn R_AddLightToScene(&self, org: &vec3_t, intensity: f32, r: f32, g: f32, b: f32) -> ComResult<()>;
    fn R_RenderScene(&self, fd: &refdef_t) -> ComResult<()>;
    fn R_SetColor(&self, rgba: Option<&vec4_t>) -> ComResult<()>;
    fn R_DrawStretchPic(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        s1: f32,
        t1: f32,
        s2: f32,
        t2: f32,
        hShader: qhandle_t,
    ) -> ComResult<()>;
    fn R_ModelBounds(&self, model: clipHandle_t, mins: &mut vec3_t, maxs: &mut vec3_t) -> ComResult<()>;
    fn UpdateScreen(&self) -> ComResult<()>;
    fn CM_LerpTag(
        &self,
        tag: &mut orientation_t,
        mod_: clipHandle_t,
        startFrame: c_int,
        endFrame: c_int,
        frac: f32,
        tagName: &CStr,
    ) -> ComResult<c_int>;
    fn S_StartLocalSound(&self, sfx: sfxHandle_t, channelNum: c_int) -> ComResult<()>;
    fn S_RegisterSound(&self, sample: &CStr, compressed: bool) -> ComResult<sfxHandle_t>;
    fn Key_KeynumToStringBuf(&self, keynum: c_int, buf: &mut [c_char]) -> ComResult<()>;
    fn Key_GetBindingBuf(&self, keynum: c_int, buf: &mut [c_char]) -> ComResult<()>;
    fn Key_SetBinding(&self, keynum: c_int, binding: &CStr) -> ComResult<()>;
    fn Key_IsDown(&self, keynum: c_int) -> ComResult<bool>;
    fn Key_GetOverstrikeMode(&self) -> ComResult<bool>;
    fn Key_SetOverstrikeMode(&self, state: bool) -> ComResult<()>;
    fn Key_ClearStates(&self) -> ComResult<()>;
    fn Key_GetCatcher(&self) -> ComResult<c_int>;
    fn Key_SetCatcher(&self, catcher: c_int) -> ComResult<()>;
    fn GetClipboardData(&self, buf: &mut [c_char]) -> ComResult<()>;
    fn GetClientState(&self, state: &mut uiClientState_t) -> ComResult<()>;
    fn GetGlconfig(&self, glconfig: &mut glconfig_t) -> ComResult<()>;
    fn GetConfigString(&self, index: c_int, buff: &mut [c_char]) -> ComResult<c_int>;
    fn LAN_GetServerCount(&self, source: c_int) -> ComResult<c_int>;
    fn LAN_GetServerAddressString(&self, source: c_int, n: c_int, buf: &mut [c_char]) -> ComResult<()>;
    fn LAN_GetServerInfo(&self, source: c_int, n: c_int, buf: &mut [c_char]) -> ComResult<()>;
    fn LAN_GetServerPing(&self, source: c_int, n: c_int) -> ComResult<c_int>;
    fn LAN_GetPingQueueCount(&self) -> ComResult<c_int>;
    fn LAN_ServerStatus(&self, serverAddress: Option<&CStr>, serverStatus: Option<&mut [c_char]>) -> ComResult<c_int>;
    fn LAN_SaveCachedServers(&self) -> ComResult<()>;
    fn LAN_LoadCachedServers(&self) -> ComResult<()>;
    fn LAN_ResetPings(&self, n: c_int) -> ComResult<()>;
    fn LAN_ClearPing(&self, n: c_int) -> ComResult<()>;
    fn LAN_GetPing(&self, n: c_int, buf: &mut [c_char], pingtime: &mut c_int) -> ComResult<()>;
    fn LAN_GetPingInfo(&self, n: c_int, buf: &mut [c_char]) -> ComResult<()>;
    fn LAN_MarkServerVisible(&self, source: c_int, n: c_int, visible: bool) -> ComResult<()>;
    fn LAN_ServerIsVisible(&self, source: c_int, n: c_int) -> ComResult<c_int>;
    fn LAN_UpdateVisiblePings(&self, source: c_int) -> ComResult<bool>;
    fn LAN_AddServer(&self, source: c_int, name: &CStr, addr: &CStr) -> ComResult<c_int>;
    fn LAN_RemoveServer(&self, source: c_int, addr: &CStr) -> ComResult<()>;
    fn LAN_CompareServers(
        &self,
        source: c_int,
        sortKey: c_int,
        sortDir: c_int,
        s1: c_int,
        s2: c_int,
    ) -> ComResult<c_int>;
    fn MemoryRemaining(&self) -> ComResult<c_int>;
    fn GetCDKey(&self, buf: &mut [c_char]) -> ComResult<()>;
    fn SetCDKey(&self, buf: &CStr) -> ComResult<()>;
    fn PC_AddGlobalDefine(&self, define: &CStr) -> ComResult<c_int>;
    fn PC_LoadSource(&self, filename: &CStr) -> ComResult<c_int>;
    fn PC_FreeSource(&self, handle: c_int) -> ComResult<c_int>;
    fn PC_ReadToken(&self, handle: c_int, pc_token: &mut pc_token_t) -> ComResult<c_int>;
    fn PC_SourceFileAndLine(&self, handle: c_int, filename: &mut [c_char], line: &mut c_int) -> ComResult<c_int>;
    fn S_StopBackgroundTrack(&self) -> ComResult<()>;
    fn S_StartBackgroundTrack(&self, intro: &CStr, loop_: &CStr) -> ComResult<()>;
    fn RealTime(&self, qtime: &mut qtime_t) -> ComResult<c_int>;
    fn CIN_PlayCinematic(
        &self,
        arg0: &CStr,
        xpos: c_int,
        ypos: c_int,
        width: c_int,
        height: c_int,
        bits: c_int,
    ) -> ComResult<c_int>;
    fn CIN_StopCinematic(&self, handle: c_int) -> ComResult<e_status>;
    fn CIN_RunCinematic(&self, handle: c_int) -> ComResult<e_status>;
    fn CIN_DrawCinematic(&self, handle: c_int) -> ComResult<()>;
    fn CIN_SetExtents(&self, handle: c_int, x: c_int, y: c_int, w: c_int, h: c_int) -> ComResult<()>;
    fn R_RemapShader(&self, oldShader: &CStr, newShader: &CStr, timeOffset: &CStr) -> ComResult<()>;
    fn VerifyCDKey(&self, key: &CStr, chksum: Option<&CStr>) -> ComResult<bool>;
    fn SetPbClStatus(&self, status: c_int) -> ComResult<()>;
}

/// What the client calls in the ui module: ui_public.h's uiExport_t
/// (vmMain's commands).
pub trait UiExports: Sync {
    /// UI_GETAPIVERSION
    fn GetApiVersion(&self) -> c_int;
    /// UI_INIT
    fn Init(&self, inGameLoad: bool);
    /// UI_SHUTDOWN
    fn Shutdown(&self);
    /// UI_KEY_EVENT
    fn KeyEvent(&self, key: c_int, down: bool);
    /// UI_MOUSE_EVENT
    fn MouseEvent(&self, dx: c_int, dy: c_int);
    /// UI_REFRESH
    fn Refresh(&self, realtime: c_int);
    /// UI_IS_FULLSCREEN
    fn IsFullscreen(&self) -> bool;
    /// UI_SET_ACTIVE_MENU
    fn SetActiveMenu(&self, menu: uiMenuCommand_t);
    /// UI_CONSOLE_COMMAND: whether the ui took the command
    fn ConsoleCommand(&self, realTime: c_int) -> bool;
    /// UI_DRAW_CONNECT_SCREEN
    fn DrawConnectScreen(&self, overlay: bool);
    /// UI_HASUNIQUECDKEY
    fn HasUniqueCDKey(&self) -> bool;
}

/// The most arguments a system call takes, the call number included
/// (vm_local.h's MAX_VMSYSCALL_ARGS)
pub const MAX_VMSYSCALL_ARGS: usize = q3types::MAX_VMSYSCALL_ARGS as usize;
/// How the engine enters a module linked into the executable.
pub enum ModuleEntry {
    /// The game module: `set_imports` takes the server's imports, and the
    /// server calls `exports`
    Game { set_imports: fn(&'static &'static dyn GameImports), exports: &'static dyn GameExports },
    /// The cgame module, likewise with the client's imports
    Cgame { set_imports: fn(&'static &'static dyn CgameImports), exports: &'static dyn CgameExports },
    /// The ui module, likewise with the client's imports
    Ui { set_imports: fn(&'static &'static dyn UiImports), exports: &'static dyn UiExports },
}

/// The imports the engine hands the module it creates (VM_Create): the
/// trait the module's [`ModuleEntry`] takes. A QVM gets the system call
/// handler instead.
#[derive(Clone, Copy)]
pub enum ModuleImports {
    Game(&'static &'static dyn GameImports),
    Cgame(&'static &'static dyn CgameImports),
    Ui(&'static &'static dyn UiImports),
}

/// The engine's side of the imports: the raw pointers its functions take,
/// from the module's references and slices.
pub mod ptr {
    use std::ffi::{c_char, c_int, CStr};
    use std::ptr::null_mut;

    #[inline(always)]
    pub fn cs(x: &CStr) -> *mut c_char {
        x.as_ptr() as *mut c_char
    }
    #[inline(always)]
    pub fn ocs(x: Option<&CStr>) -> *mut c_char {
        x.map_or(null_mut(), cs)
    }
    #[inline(always)]
    pub fn r<T>(x: &T) -> *mut T {
        x as *const T as *mut T
    }
    #[inline(always)]
    pub fn m<T>(x: &mut T) -> *mut T {
        x
    }
    #[inline(always)]
    pub fn or<T>(x: Option<&T>) -> *mut T {
        x.map_or(null_mut(), r)
    }
    #[inline(always)]
    pub fn om<T>(x: Option<&mut T>) -> *mut T {
        x.map_or(null_mut(), m)
    }
    /// a slice's length as the C's int size
    #[inline(always)]
    pub fn len<T>(x: &[T]) -> c_int {
        x.len() as c_int
    }
}

/// The arguments of `re.UploadCinematic` (see [`RefImport::CIN_UploadCinematic`])
pub struct CinUpload {
    pub w: c_int,
    pub h: c_int,
    pub cols: c_int,
    pub rows: c_int,
    pub data: Vec<u8>,
    pub client: c_int,
    pub dirty: qboolean,
}

/// What the client gives the renderer (tr_public.h's refimport_t, to
/// GetRefAPI): the engine functions it calls. It lives here and not with
/// `RefExport` in q3types because `Cvar_Get` returns a q3core `CvarRef`.
/// There is no Hunk_Alloc, Malloc or Free (the renderer owns its data), and
/// a file is read whole into a `Vec`, a directory listing is a `Vec` of
/// names (nothing to free).
pub trait RefImport: Sync {
    fn Printf(&self, printLevel: c_int, msg: &CStr);
    /// does not return (the engine's Com_Error raises)
    fn Error(&self, errorLevel: c_int, msg: &CStr);
    fn Milliseconds(&self) -> c_int;
    fn Cvar_Get(&self, name: &CStr, value: &CStr, flags: c_int) -> q3core::cvar::CvarRef;
    fn Cvar_Set(&self, name: &CStr, value: Option<&CStr>);
    fn Cmd_AddCommand(&self, name: &CStr, cmd: fn());
    fn Cmd_RemoveCommand(&self, name: &CStr);
    fn Cmd_Argc(&self) -> c_int;
    fn Cmd_Argv(&self, i: c_int) -> std::ffi::CString;
    /// CM_DrawDebugSurface: calls `drawPoly(color, points)` for each polygon
    /// of the debug surface (r_debugSurface)
    fn CM_DrawDebugSurface(&self, drawPoly: &mut dyn FnMut(c_int, &[vec3_t]));
    /// the whole file, or None if there is none
    fn FS_ReadFile(&self, name: &CStr) -> Option<Vec<u8>>;
    fn FS_ListFiles(&self, name: &CStr, extension: &CStr) -> Vec<std::ffi::CString>;
    fn FS_WriteFile(&self, qpath: &CStr, buffer: &[u8]);
    fn FS_FileExists(&self, file: &CStr) -> qboolean;
    /// CIN_UploadCinematic: the frame the video wants uploaded, or None
    /// (the C called `re.UploadCinematic` with it from inside; the renderer
    /// cannot be entered twice, so the renderer makes that call itself)
    fn CIN_UploadCinematic(&self, handle: c_int) -> Option<CinUpload>;
    fn CIN_PlayCinematic(
        &self,
        arg0: &CStr,
        xpos: c_int,
        ypos: c_int,
        width: c_int,
        height: c_int,
        bits: c_int,
    ) -> c_int;
    fn CIN_RunCinematic(&self, handle: c_int) -> e_status;
}
