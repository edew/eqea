//! The game module's system calls (g_public.h's gameImport_t, and the
//! botlib's calls through it, which id numbered after them), as one table:
//! see [`crate::imports`] for how to read it, and its generators for what
//! it writes. The server implements the trait ([`GameImports`]) and
//! decodes a QVM's calls into it; the game module's `trap_` functions call
//! it.
//!
//! The first list is the calls the trait has, the second the QVM-only ones
//! (calls the module sources do not make: they go to the botlib as the
//! QVM sends them).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

/// Hands the table of the game module's imports to the macro `$gen`, after
/// the tokens `$($pre)*` (the generator's own arguments).
#[macro_export]
macro_rules! game_imports {
    ($gen:path ; $($pre:tt)*) => {
        $gen! { $($pre)*
            [
                G_PRINT => trap_Printf(fmt: str @1);
                G_ERROR => trap_Error(fmt: str @1);
                G_MILLISECONDS => trap_Milliseconds() -> int;
                G_ARGC => trap_Argc() -> int;
                G_ARGV => trap_Argv(n_: int @1, buffer: cbuf @2 / 3);
                G_FS_FOPEN_FILE => trap_FS_FOpenFile(qpath: str @1, f: iint @2, mode: num(fsMode_t) @3) -> int [qvm(fopen_file)];
                G_FS_READ => trap_FS_Read(buffer: cblk @1 / 2, f: num(fileHandle_t) @3);
                G_FS_WRITE => trap_FS_Write(buffer: cin @1 / 2, f: num(fileHandle_t) @3);
                G_FS_FCLOSE_FILE => trap_FS_FCloseFile(f: num(fileHandle_t) @1);
                G_FS_GETFILELIST => trap_FS_GetFileList(path: str @1, extension: str @2, listbuf: cbuf @3 / 4) -> int;
                G_SEND_CONSOLE_COMMAND => trap_SendConsoleCommand(exec_when: int @1, text: str @2);
                G_CVAR_REGISTER => trap_Cvar_Register(
                    cvar: oio(vmCvar_t) @1, var_name: str @2, value: str @3, flags: int @4);
                G_CVAR_UPDATE => trap_Cvar_Update(cvar: io(vmCvar_t) @1);
                G_CVAR_SET => trap_Cvar_Set(var_name: str @1, value: str @2);
                G_CVAR_VARIABLE_INTEGER_VALUE => trap_Cvar_VariableIntegerValue(var_name: str @1) -> int;
                G_CVAR_VARIABLE_STRING_BUFFER => trap_Cvar_VariableStringBuffer(var_name: str @1, buffer: cbuf @2 / 3);
                /// The module's arrays are lent (q3shared::lent), `numGEntities` of the
                /// entities in use. A QVM passes its arrays' addresses and strides instead.
                G_LOCATE_GAME_DATA => trap_LocateGameData(numGEntities: int @2) [noshim qvm(locate_game_data)];
                G_DROP_CLIENT => trap_DropClient(clientNum: int @1, reason: str @2) [park];
                G_SEND_SERVER_COMMAND => trap_SendServerCommand(clientNum: int @1, text: str @2);
                /// NULL (None) sets the configstring to "" (SV_SetConfigstring)
                G_SET_CONFIGSTRING => trap_SetConfigstring(num: int @1, string: ostr @2) [noshim];
                G_GET_CONFIGSTRING => trap_GetConfigstring(num: int @1, buffer: cbuf @2 / 3);
                G_GET_USERINFO => trap_GetUserinfo(num: int @1, buffer: cbuf @2 / 3);
                G_SET_USERINFO => trap_SetUserinfo(num: int @1, buffer: str @2);
                G_GET_SERVERINFO => trap_GetServerinfo(buffer: cbuf @1 / 2);
                /// NULL (None) is an error (SV_SetBrushModel)
                G_SET_BRUSH_MODEL => trap_SetBrushModel(ent: io(sharedEntity_t) @1, name: ostr @2) [noshim];
                G_TRACE => trap_Trace(
                    start: v3 @2, mins: ov3 @3, maxs: ov3 @4, end: v3 @5, passEntityNum: int @6, contentmask: int @7)
                    -> out(trace_t) @1 [lent];
                G_POINT_CONTENTS => trap_PointContents(point: v3 @1, passEntityNum: int @2) -> int [lent];
                G_IN_PVS => trap_InPVS(p1: v3 @1, p2: v3 @2) -> bool;
                G_ADJUST_AREA_PORTAL_STATE => trap_AdjustAreaPortalState(ent: st(sharedEntity_t) @1, open: flag @2) [noshim];
                G_LINKENTITY => trap_LinkEntity(ent: io(sharedEntity_t) @1) [noshim];
                G_UNLINKENTITY => trap_UnlinkEntity(ent: io(sharedEntity_t) @1) [noshim];
                G_ENTITIES_IN_BOX => trap_EntitiesInBox(mins: v3 @1, maxs: v3 @2, list: ibuf @3 / 4) -> int [lent];
                G_ENTITY_CONTACT => trap_EntityContact(mins: v3 @1, maxs: v3 @2, ent: st(sharedEntity_t) @3) -> bool [noshim];
                G_BOT_ALLOCATE_CLIENT => trap_BotAllocateClient() -> int [lent];
                G_GET_USERCMD => trap_GetUsercmd(clientNum: int @1) -> out(usercmd_t) @2;
                G_GET_ENTITY_TOKEN => trap_GetEntityToken(buffer: cbuf @1 / 2) -> bool;
                G_SNAPVECTOR => trap_SnapVector(v: v3io @1);

                BOTLIB_SETUP => trap_BotLibSetup() -> int;
                BOTLIB_SHUTDOWN => trap_BotLibShutdown() -> int;
                BOTLIB_LIBVAR_SET => trap_BotLibVarSet/BotLibVarSet(var_name: str @1, value: str @2) -> int;
                BOTLIB_PC_ADD_GLOBAL_DEFINE => trap_BotLibDefine/PC_AddGlobalDefine(string: str @1) -> int;
                BOTLIB_START_FRAME => trap_BotLibStartFrame/BotLibStartFrame(time: flo @1) -> int [lent];
                BOTLIB_LOAD_MAP => trap_BotLibLoadMap/BotLibLoadMap(mapname: str @1) -> int [lent];
                BOTLIB_UPDATENTITY => trap_BotLibUpdateEntity/BotLibUpdateEntity(
                    ent: int @1, bue: ost(bot_entitystate_t) @2) -> int [lent];
                BOTLIB_GET_SNAPSHOT_ENTITY => trap_BotGetSnapshotEntity(clientNum: int @1, sequence: int @2) -> int;
                BOTLIB_GET_CONSOLE_MESSAGE => trap_BotGetServerCommand(clientNum: int @1, message: cbuf @2 / 3) -> int;
                /// Re-enters the module (SV_ClientThink calls GAME_CLIENT_THINK)
                BOTLIB_USER_COMMAND => trap_BotUserCommand(clientNum: int @1, ucmd: st(usercmd_t) @2) [park];

                BOTLIB_AAS_ENTITY_INFO => trap_AAS_EntityInfo/AAS_EntityInfo(
                    entnum: int @1, info: io(aas_entityinfo_t) @2);
                BOTLIB_AAS_INITIALIZED => trap_AAS_Initialized/AAS_Initialized() -> int;
                BOTLIB_AAS_PRESENCE_TYPE_BOUNDING_BOX => trap_AAS_PresenceTypeBoundingBox/AAS_PresenceTypeBoundingBox(
                    presencetype: int @1, mins: v3io @2, maxs: v3io @3);
                BOTLIB_AAS_TIME => trap_AAS_Time/AAS_Time() -> flo;
                BOTLIB_AAS_POINT_AREA_NUM => trap_AAS_PointAreaNum/AAS_PointAreaNum(point: v3 @1) -> int;
                /// `points`, when given, holds at least as many vectors as `areas` ints
                BOTLIB_AAS_TRACE_AREAS => trap_AAS_TraceAreas/AAS_TraceAreas(
                    start: v3 @1, end: v3 @2, areas: ibuf @3 / 5, points: ov3s @4 / 5) -> int [qvm(trace_areas)];
                BOTLIB_AAS_BBOX_AREAS => trap_AAS_BBoxAreas/AAS_BBoxAreas(
                    absmins: v3 @1, absmaxs: v3 @2, areas: ibuf @3 / 4) -> int;
                BOTLIB_AAS_AREA_INFO => trap_AAS_AreaInfo/AAS_AreaInfo(areanum: int @1, info: io(aas_areainfo_t) @2) -> int;
                BOTLIB_AAS_POINT_CONTENTS => trap_AAS_PointContents/AAS_PointContents(point: v3 @1) -> int [lent];
                BOTLIB_AAS_NEXT_BSP_ENTITY => trap_AAS_NextBSPEntity/AAS_NextBSPEntity(ent: int @1) -> int;
                BOTLIB_AAS_VALUE_FOR_BSP_EPAIR_KEY => trap_AAS_ValueForBSPEpairKey/AAS_ValueForBSPEpairKey(
                    ent: int @1, key: str @2, value: cbuf @3 / 4) -> int;
                BOTLIB_AAS_VECTOR_FOR_BSP_EPAIR_KEY => trap_AAS_VectorForBSPEpairKey/AAS_VectorForBSPEpairKey(
                    ent: int @1, key: str @2, v: v3io @3) -> int;
                BOTLIB_AAS_FLOAT_FOR_BSP_EPAIR_KEY => trap_AAS_FloatForBSPEpairKey/AAS_FloatForBSPEpairKey(
                    ent: int @1, key: str @2, value: iflo @3) -> int;
                BOTLIB_AAS_INT_FOR_BSP_EPAIR_KEY => trap_AAS_IntForBSPEpairKey/AAS_IntForBSPEpairKey(
                    ent: int @1, key: str @2, value: iint @3) -> int;
                BOTLIB_AAS_AREA_REACHABILITY => trap_AAS_AreaReachability/AAS_AreaReachability(areanum: int @1) -> int;
                BOTLIB_AAS_AREA_TRAVEL_TIME_TO_GOAL_AREA => trap_AAS_AreaTravelTimeToGoalArea/AAS_AreaTravelTimeToGoalArea(
                    areanum: int @1, origin: v3 @2, goalareanum: int @3, travelflags: int @4) -> int;
                BOTLIB_AAS_ENABLE_ROUTING_AREA => trap_AAS_EnableRoutingArea/AAS_EnableRoutingArea(
                    areanum: int @1, enable: int @2) -> int;
                BOTLIB_AAS_PREDICT_ROUTE => trap_AAS_PredictRoute/AAS_PredictRoute(
                    route: io(aas_predictroute_t) @1, areanum: int @2, origin: v3 @3, goalareanum: int @4,
                    travelflags: int @5, maxareas: int @6, maxtime: int @7, stopevent: int @8, stopcontents: int @9,
                    stoptfl: int @10, stopareanum: int @11) -> int;
                BOTLIB_AAS_ALTERNATIVE_ROUTE_GOAL => trap_AAS_AlternativeRouteGoals/AAS_AlternativeRouteGoals(
                    start: v3 @1, startareanum: int @2, goal: v3 @3, goalareanum: int @4, travelflags: int @5,
                    altroutegoals: ios(aas_altroutegoal_t) @6 / 7, type_: int @8) -> int;
                BOTLIB_AAS_SWIMMING => trap_AAS_Swimming/AAS_Swimming(origin: v3 @1) -> int [lent];
                BOTLIB_AAS_PREDICT_CLIENT_MOVEMENT => trap_AAS_PredictClientMovement/AAS_PredictClientMovement(
                    move_: io(aas_clientmove_t) @1, entnum: int @2, origin: v3 @3, presencetype: int @4,
                    onground: int @5, velocity: v3 @6, cmdmove: v3 @7, cmdframes: int @8, maxframes: int @9,
                    frametime: flo @10, stopevent: int @11, stopareanum: int @12, visualize: int @13) -> int [lent];

                /// the server runs the client's command in the module: `g` parked
                BOTLIB_EA_SAY_TEAM => trap_EA_SayTeam/EA_SayTeam(client: int @1, str_: str @2) [park];
                BOTLIB_EA_COMMAND => trap_EA_Command/EA_Command(client: int @1, command: str @2) [park];
                // the C breaks out of the switch here instead of returning 0
                BOTLIB_EA_ACTION => trap_EA_Action/EA_Action(client: int @1, action: int @2) -> unit(-1);
                BOTLIB_EA_GESTURE => trap_EA_Gesture/EA_Gesture(client: int @1);
                BOTLIB_EA_TALK => trap_EA_Talk/EA_Talk(client: int @1);
                BOTLIB_EA_ATTACK => trap_EA_Attack/EA_Attack(client: int @1);
                BOTLIB_EA_USE => trap_EA_Use/EA_Use(client: int @1);
                BOTLIB_EA_RESPAWN => trap_EA_Respawn/EA_Respawn(client: int @1);
                BOTLIB_EA_CROUCH => trap_EA_Crouch/EA_Crouch(client: int @1);
                BOTLIB_EA_SELECT_WEAPON => trap_EA_SelectWeapon/EA_SelectWeapon(client: int @1, weapon: int @2);
                BOTLIB_EA_VIEW => trap_EA_View/EA_View(client: int @1, viewangles: v3 @2);
                BOTLIB_EA_GET_INPUT => trap_EA_GetInput/EA_GetInput(
                    client: int @1, thinktime: flo @2, input: io(bot_input_t) @3);
                BOTLIB_EA_RESET_INPUT => trap_EA_ResetInput/EA_ResetInput(client: int @1);

                BOTLIB_AI_LOAD_CHARACTER => trap_BotLoadCharacter/BotLoadCharacter(charfile: str @1, skill: flo @2) -> int;
                BOTLIB_AI_FREE_CHARACTER => trap_BotFreeCharacter/BotFreeCharacter(character: int @1);
                BOTLIB_AI_CHARACTERISTIC_BFLOAT => trap_Characteristic_BFloat/Characteristic_BFloat(
                    character: int @1, index: int @2, min: flo @3, max: flo @4) -> flo;
                BOTLIB_AI_CHARACTERISTIC_BINTEGER => trap_Characteristic_BInteger/Characteristic_BInteger(
                    character: int @1, index: int @2, min: int @3, max: int @4) -> int;
                BOTLIB_AI_CHARACTERISTIC_STRING => trap_Characteristic_String/Characteristic_String(
                    character: int @1, index: int @2, buf: cbuf @3 / 4);

                BOTLIB_AI_ALLOC_CHAT_STATE => trap_BotAllocChatState/BotAllocChatState() -> int;
                BOTLIB_AI_FREE_CHAT_STATE => trap_BotFreeChatState/BotFreeChatState(handle: int @1);
                BOTLIB_AI_QUEUE_CONSOLE_MESSAGE => trap_BotQueueConsoleMessage/BotQueueConsoleMessage(
                    chatstate: int @1, type_: int @2, message: str @3);
                BOTLIB_AI_REMOVE_CONSOLE_MESSAGE => trap_BotRemoveConsoleMessage/BotRemoveConsoleMessage(
                    chatstate: int @1, handle: int @2);
                BOTLIB_AI_NEXT_CONSOLE_MESSAGE => trap_BotNextConsoleMessage/BotNextConsoleMessage(
                    chatstate: int @1, cm: io(bot_consolemessage_t) @2) -> int [qvm(next_console_message)];
                BOTLIB_AI_NUM_CONSOLE_MESSAGE => trap_BotNumConsoleMessages/BotNumConsoleMessages(chatstate: int @1) -> int;
                BOTLIB_AI_INITIAL_CHAT => trap_BotInitialChat(
                    chatstate: int @1, type_: str @2, mcontext: int @3, vars: ostr8 @4);
                BOTLIB_AI_NUM_INITIAL_CHATS => trap_BotNumInitialChats/BotNumInitialChats(
                    chatstate: int @1, type_: str @2) -> int;
                BOTLIB_AI_REPLY_CHAT => trap_BotReplyChat(
                    chatstate: int @1, message: str @2, mcontext: int @3, vcontext: int @4, vars: ostr8 @5) -> int;
                /// (the botlib's EA_Command makes the server run the client's command in the module: `g` parked)
                BOTLIB_AI_ENTER_CHAT => trap_BotEnterChat/BotEnterChat(chatstate: int @1, client: int @2, sendto: int @3) [park];
                BOTLIB_AI_GET_CHAT_MESSAGE => trap_BotGetChatMessage/BotGetChatMessage(chatstate: int @1, buf: cbuf @2 / 3);
                BOTLIB_AI_FIND_MATCH => trap_BotFindMatch/BotFindMatch(
                    str_: str @1, match_: io(bot_match_t) @2, context: num(c_ulong) @3) -> int;
                BOTLIB_AI_MATCH_VARIABLE => trap_BotMatchVariable/BotMatchVariable(
                    match_: st(bot_match_t) @1, variable: int @2, buf: cbuf @3 / 4);
                /// The botlib rewrites the NUL-terminated string in place (it only shortens it)
                BOTLIB_AI_UNIFY_WHITE_SPACES => trap_UnifyWhiteSpaces/UnifyWhiteSpaces(string: sbuf @1);
                /// The botlib rewrites the string in place, up to MAX_MESSAGE_SIZE from where
                /// it starts: it works in a buffer of that size, and the result is copied
                /// back as far as `string` reaches
                BOTLIB_AI_REPLACE_SYNONYMS => trap_BotReplaceSynonyms/BotReplaceSynonyms(
                    string: sbuf @1, context: num(c_ulong) @2) [noshim qvm(replace_synonyms)];
                BOTLIB_AI_LOAD_CHAT_FILE => trap_BotLoadChatFile/BotLoadChatFile(
                    chatstate: int @1, chatfile: str @2, chatname: str @3) -> int;
                BOTLIB_AI_SET_CHAT_GENDER => trap_BotSetChatGender/BotSetChatGender(chatstate: int @1, gender: int @2);
                BOTLIB_AI_SET_CHAT_NAME => trap_BotSetChatName/BotSetChatName(chatstate: int @1, name: str @2, client: int @3);

                BOTLIB_AI_RESET_GOAL_STATE => trap_BotResetGoalState/BotResetGoalState(goalstate: int @1);
                BOTLIB_AI_RESET_AVOID_GOALS => trap_BotResetAvoidGoals/BotResetAvoidGoals(goalstate: int @1);
                BOTLIB_AI_REMOVE_FROM_AVOID_GOALS => trap_BotRemoveFromAvoidGoals/BotRemoveFromAvoidGoals(
                    goalstate: int @1, number: int @2);
                BOTLIB_AI_PUSH_GOAL => trap_BotPushGoal/BotPushGoal(goalstate: int @1, goal: st(bot_goal_t) @2);
                BOTLIB_AI_POP_GOAL => trap_BotPopGoal/BotPopGoal(goalstate: int @1);
                BOTLIB_AI_EMPTY_GOAL_STACK => trap_BotEmptyGoalStack/BotEmptyGoalStack(goalstate: int @1);
                BOTLIB_AI_DUMP_AVOID_GOALS => trap_BotDumpAvoidGoals/BotDumpAvoidGoals(goalstate: int @1);
                BOTLIB_AI_DUMP_GOAL_STACK => trap_BotDumpGoalStack/BotDumpGoalStack(goalstate: int @1);
                BOTLIB_AI_GOAL_NAME => trap_BotGoalName/BotGoalName(number: int @1, name: cbuf @2 / 3);
                BOTLIB_AI_GET_TOP_GOAL => trap_BotGetTopGoal/BotGetTopGoal(goalstate: int @1, goal: io(bot_goal_t) @2) -> int;
                BOTLIB_AI_GET_SECOND_GOAL => trap_BotGetSecondGoal/BotGetSecondGoal(
                    goalstate: int @1, goal: io(bot_goal_t) @2) -> int;
                BOTLIB_AI_CHOOSE_LTG_ITEM => trap_BotChooseLTGItem/BotChooseLTGItem(
                    goalstate: int @1, origin: v3 @2, inventory: ivec @3, travelflags: int @4) -> int [lent];
                BOTLIB_AI_CHOOSE_NBG_ITEM => trap_BotChooseNBGItem/BotChooseNBGItem(
                    goalstate: int @1, origin: v3 @2, inventory: ivec @3, travelflags: int @4,
                    ltg: ost(bot_goal_t) @5, maxtime: flo @6) -> int [lent];
                BOTLIB_AI_TOUCHING_GOAL => trap_BotTouchingGoal/BotTouchingGoal(
                    origin: v3 @1, goal: st(bot_goal_t) @2) -> int [lent];
                BOTLIB_AI_ITEM_GOAL_IN_VIS_BUT_NOT_VISIBLE => trap_BotItemGoalInVisButNotVisible/BotItemGoalInVisButNotVisible(
                    viewer: int @1, eye: v3 @2, viewangles: v3 @3, goal: st(bot_goal_t) @4) -> int [lent];
                BOTLIB_AI_GET_LEVEL_ITEM_GOAL => trap_BotGetLevelItemGoal/BotGetLevelItemGoal(
                    index: int @1, classname: str @2, goal: io(bot_goal_t) @3) -> int [lent];
                BOTLIB_AI_GET_NEXT_CAMP_SPOT_GOAL => trap_BotGetNextCampSpotGoal/BotGetNextCampSpotGoal(
                    num: int @1, goal: io(bot_goal_t) @2) -> int [lent];
                BOTLIB_AI_SET_AVOID_GOAL_TIME => trap_BotSetAvoidGoalTime/BotSetAvoidGoalTime(
                    goalstate: int @1, number: int @2, avoidtime: flo @3);
                BOTLIB_AI_UPDATE_ENTITY_ITEMS => trap_BotUpdateEntityItems/BotUpdateEntityItems() [lent];
                BOTLIB_AI_LOAD_ITEM_WEIGHTS => trap_BotLoadItemWeights/BotLoadItemWeights(goalstate: int @1, filename: str @2) -> int;
                BOTLIB_AI_INTERBREED_GOAL_FUZZY_LOGIC => trap_BotInterbreedGoalFuzzyLogic/BotInterbreedGoalFuzzyLogic(
                    parent1: int @1, parent2: int @2, child: int @3);
                BOTLIB_AI_SAVE_GOAL_FUZZY_LOGIC => trap_BotSaveGoalFuzzyLogic/BotSaveGoalFuzzyLogic(
                    goalstate: int @1, filename: str @2);
                BOTLIB_AI_MUTATE_GOAL_FUZZY_LOGIC => trap_BotMutateGoalFuzzyLogic/BotMutateGoalFuzzyLogic(
                    goalstate: int @1, range: flo @2);
                BOTLIB_AI_ALLOC_GOAL_STATE => trap_BotAllocGoalState/BotAllocGoalState(state: int @1) -> int;
                BOTLIB_AI_FREE_GOAL_STATE => trap_BotFreeGoalState/BotFreeGoalState(handle: int @1);

                BOTLIB_AI_RESET_MOVE_STATE => trap_BotResetMoveState/BotResetMoveState(movestate: int @1);
                BOTLIB_AI_ADD_AVOID_SPOT => trap_BotAddAvoidSpot/BotAddAvoidSpot(
                    movestate: int @1, origin: v3 @2, radius: flo @3, type_: int @4);
                BOTLIB_AI_MOVE_TO_GOAL => trap_BotMoveToGoal/BotMoveToGoal(
                    result: io(bot_moveresult_t) @1, movestate: int @2, goal: st(bot_goal_t) @3, travelflags: int @4) [lent];
                BOTLIB_AI_MOVE_IN_DIRECTION => trap_BotMoveInDirection/BotMoveInDirection(
                    movestate: int @1, dir: v3 @2, speed: flo @3, type_: int @4) -> int [lent];
                BOTLIB_AI_RESET_AVOID_REACH => trap_BotResetAvoidReach/BotResetAvoidReach(movestate: int @1) [lent];
                BOTLIB_AI_RESET_LAST_AVOID_REACH => trap_BotResetLastAvoidReach/BotResetLastAvoidReach(movestate: int @1) [lent];
                BOTLIB_AI_MOVEMENT_VIEW_TARGET => trap_BotMovementViewTarget/BotMovementViewTarget(
                    movestate: int @1, goal: st(bot_goal_t) @2, travelflags: int @3, lookahead: flo @4, target: v3io @5)
                    -> int [lent];
                BOTLIB_AI_PREDICT_VISIBLE_POSITION => trap_BotPredictVisiblePosition/BotPredictVisiblePosition(
                    origin: v3 @1, areanum: int @2, goal: st(bot_goal_t) @3, travelflags: int @4, target: v3io @5)
                    -> int [lent];
                BOTLIB_AI_ALLOC_MOVE_STATE => trap_BotAllocMoveState/BotAllocMoveState() -> int;
                BOTLIB_AI_FREE_MOVE_STATE => trap_BotFreeMoveState/BotFreeMoveState(handle: int @1);
                BOTLIB_AI_INIT_MOVE_STATE => trap_BotInitMoveState/BotInitMoveState(
                    handle: int @1, initmove: st(bot_initmove_t) @2);

                BOTLIB_AI_CHOOSE_BEST_FIGHT_WEAPON => trap_BotChooseBestFightWeapon/BotChooseBestFightWeapon(
                    weaponstate: int @1, inventory: ivec @2) -> int;
                BOTLIB_AI_GET_WEAPON_INFO => trap_BotGetWeaponInfo/BotGetWeaponInfo(
                    weaponstate: int @1, weapon: int @2, weaponinfo: io(weaponinfo_t) @3);
                BOTLIB_AI_LOAD_WEAPON_WEIGHTS => trap_BotLoadWeaponWeights/BotLoadWeaponWeights(
                    weaponstate: int @1, filename: str @2) -> int;
                BOTLIB_AI_ALLOC_WEAPON_STATE => trap_BotAllocWeaponState/BotAllocWeaponState() -> int;
                BOTLIB_AI_FREE_WEAPON_STATE => trap_BotFreeWeaponState/BotFreeWeaponState(weaponstate: int @1);
                BOTLIB_AI_RESET_WEAPON_STATE => trap_BotResetWeaponState/BotResetWeaponState(weaponstate: int @1);
                BOTLIB_AI_GENETIC_PARENTS_AND_CHILD_SELECTION => trap_GeneticParentsAndChildSelection/GeneticParentsAndChildSelection(
                    ranks: ranks @2 / 1, parent1: iint @3, parent2: iint @4, child: iint @5) -> int;
            ]
            [
                BOTLIB_LIBVAR_GET => BotLibVarGet(var_name: str @1, buf: cbuf @2 / 3) -> int;
                BOTLIB_PC_LOAD_SOURCE => PC_LoadSourceHandle(filename: str @1) -> int;
                BOTLIB_PC_FREE_SOURCE => PC_FreeSourceHandle(handle: int @1) -> int;
                BOTLIB_PC_READ_TOKEN => PC_ReadTokenHandle(handle: int @1, token: io(pc_token_t) @2) -> int;
                BOTLIB_AAS_POINT_REACHABILITY_AREA_INDEX => AAS_PointReachabilityAreaIndex(point: ov3 @1) -> int;
                BOTLIB_EA_SAY => EA_Say(client: int @1, str_: str @2);
                BOTLIB_EA_MOVE_UP => EA_MoveUp(client: int @1);
                BOTLIB_EA_MOVE_DOWN => EA_MoveDown(client: int @1);
                BOTLIB_EA_MOVE_FORWARD => EA_MoveForward(client: int @1);
                BOTLIB_EA_MOVE_BACK => EA_MoveBack(client: int @1);
                BOTLIB_EA_MOVE_LEFT => EA_MoveLeft(client: int @1);
                BOTLIB_EA_MOVE_RIGHT => EA_MoveRight(client: int @1);
                BOTLIB_EA_JUMP => EA_Jump(client: int @1);
                BOTLIB_EA_DELAYED_JUMP => EA_DelayedJump(client: int @1);
                BOTLIB_EA_MOVE => EA_Move(client: int @1, dir: v3 @2, speed: flo @3);
                BOTLIB_EA_END_REGULAR => EA_EndRegular(client: int @1, thinktime: flo @2);
                BOTLIB_AI_CHARACTERISTIC_FLOAT => Characteristic_Float(character: int @1, index: int @2) -> flo;
                BOTLIB_AI_CHARACTERISTIC_INTEGER => Characteristic_Integer(character: int @1, index: int @2) -> int;
                BOTLIB_AI_CHAT_LENGTH => BotChatLength(chatstate: int @1) -> int;
                BOTLIB_AI_STRING_CONTAINS => StringContains(str1: str @1, str2: str @2, casesensitive: int @3) -> int;
                BOTLIB_AI_GET_MAP_LOCATION_GOAL => BotGetMapLocationGoal(name: str @1, goal: io(bot_goal_t) @2) -> int;
                BOTLIB_AI_AVOID_GOAL_TIME => BotAvoidGoalTime(goalstate: int @1, number: int @2) -> flo;
                BOTLIB_AI_INIT_LEVEL_ITEMS => BotInitLevelItems();
                BOTLIB_AI_FREE_ITEM_WEIGHTS => BotFreeItemWeights(goalstate: int @1);
                BOTLIB_AI_REACHABILITY_AREA => BotReachabilityArea(origin: v3 @1, client: int @2) -> int;
            ]
        }
    };
}
