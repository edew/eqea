//! The server's side of the native game module's imports: q3shared's
//! GameImports, which a game module linked into the executable calls in
//! place of the system calls a QVM makes (SV_GameSystemCalls). Each method
//! is the system call's case, with the module's references and slices
//! where the QVM passes offsets into its memory, and an entry point of the
//! server: it enters the state itself (nested in a call the server made
//! into the game, the state the server parked).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(non_snake_case)]

use std::ffi::{c_char, c_int, c_ulong, CStr};

use q3core::cstr_raw::{bytes, bytes_mut};
use q3core::region::Region;
use q3shared::error::ComResult;
use q3shared::modules::GameImports;
use q3shared::q_shared::{COM_Parse, Q_strncpyz};
use q3types::*;
use qcommon::cmd::{Cbuf_ExecuteText, Cmd_Argc, Cmd_ArgvBuffer};
use qcommon::common::ERR_DROP;
use qcommon::cvar::{Cvar_Register, Cvar_Set, Cvar_Update, Cvar_VariableIntegerValue, Cvar_VariableStringBuffer};
use qcommon::files::{FS_FCloseFile, FS_FOpenFileByMode, FS_GetFileList, FS_Read, FS_Write};

use crate::engine::{Sys_Milliseconds, Sys_SnapVector};
use crate::state::{enter, park, GameMem};
use crate::sv_bot::{
    SV_BotAllocateClient, SV_BotGetConsoleMessage, SV_BotGetSnapshotEntity, SV_BotLibSetup, SV_BotLibShutdown,
};
use crate::sv_client::SV_ClientThink;
use crate::sv_game::{
    botlib, SV_AdjustAreaPortalState, SV_EntityContact, SV_GameDropClient, SV_GameSendServerCommand, SV_GetServerinfo,
    SV_GetUsercmd, SV_LocateGameData, SV_SetBrushModel, SV_inPVS,
};
use crate::sv_init::{SV_GetConfigstring, SV_GetUserinfo, SV_SetConfigstring, SV_SetUserinfo};
use crate::sv_main::sv_maxclients;
use crate::sv_world::{SV_AreaEntities, SV_LinkEntity, SV_PointContents, SV_Trace, SV_UnlinkEntity};

/// What VM_Create hands the native game module
pub(crate) static GAME_IMPORTS: &dyn GameImports = &ServerImports;

struct ServerImports;

/// A botlib export. The botlib calls back into the server (its imports
/// enter the state), so none of these holds it.
macro_rules! bl {
    ($f:ident $(, $a:expr)* $(,)?) => {
        botlib().$f($($a),*)
    };
}

/// EXEC_NOW of cmd.c
const EXEC_NOW: c_int = 0;

/// The elements a game array of `region` holds at `stride` bytes apart
fn elements(region: &Region, stride: c_int) -> usize {
    usize::try_from(stride).ok().filter(|&s| s > 0).map_or(0, |s| region.len() / s)
}

impl GameImports for ServerImports {
    fn Printf(&self, fmt: &CStr) -> ComResult<()> {
        com_printf!(c"%s".as_ptr(), fmt.as_ptr());
        Ok(())
    }
    fn Error(&self, fmt: &CStr) -> ComResult<()> {
        com_err!(ERR_DROP as c_int, c"%s".as_ptr(), fmt.as_ptr())
    }
    fn Milliseconds(&self) -> ComResult<c_int> {
        Ok(Sys_Milliseconds())
    }
    fn Argc(&self) -> ComResult<c_int> {
        Ok(Cmd_Argc())
    }
    fn Argv(&self, n_: c_int, buffer: &mut [c_char]) -> ComResult<()> {
        Cmd_ArgvBuffer(n_, buffer);
        Ok(())
    }
    fn FS_FOpenFile(&self, qpath: &CStr, f: &mut fileHandle_t, mode: fsMode_t) -> ComResult<c_int> {
        let (len, handle) = FS_FOpenFileByMode(qpath, mode)?;
        *f = handle;
        Ok(len)
    }
    fn FS_Read(&self, buffer: &mut [c_char], f: fileHandle_t) -> ComResult<()> {
        FS_Read(bytes_mut(buffer), f)?;
        Ok(())
    }
    fn FS_Write(&self, buffer: &[c_char], f: fileHandle_t) -> ComResult<()> {
        FS_Write(bytes(buffer), f)?;
        Ok(())
    }
    fn FS_FCloseFile(&self, f: fileHandle_t) -> ComResult<()> {
        FS_FCloseFile(f)
    }
    fn FS_GetFileList(&self, path: &CStr, extension: &CStr, listbuf: &mut [c_char]) -> ComResult<c_int> {
        FS_GetFileList(path, extension, listbuf)
    }
    fn SendConsoleCommand(&self, exec_when: c_int, text: &CStr) -> ComResult<()> {
        if exec_when == EXEC_NOW {
            // the commands run the server's own handlers
            park(&mut enter(), || Cbuf_ExecuteText(exec_when, text))
        } else {
            Cbuf_ExecuteText(exec_when, text)
        }
    }
    fn Cvar_Register(&self, cvar: Option<&mut vmCvar_t>, var_name: &CStr, value: &CStr, flags: c_int) -> ComResult<()> {
        Cvar_Register(cvar, var_name, value, flags)
    }
    fn Cvar_Update(&self, cvar: &mut vmCvar_t) -> ComResult<()> {
        Cvar_Update(cvar)
    }
    fn Cvar_Set(&self, var_name: &CStr, value: &CStr) -> ComResult<()> {
        Cvar_Set(var_name, value)
    }
    fn Cvar_VariableIntegerValue(&self, var_name: &CStr) -> ComResult<c_int> {
        Ok(Cvar_VariableIntegerValue(var_name))
    }
    fn Cvar_VariableStringBuffer(&self, var_name: &CStr, buffer: &mut [c_char]) -> ComResult<()> {
        Cvar_VariableStringBuffer(var_name, buffer);
        Ok(())
    }
    fn LocateGameData(
        &self,
        gEnts: Region,
        numGEntities: c_int,
        sizeofGEntity_t: c_int,
        clients: Region,
        sizeofGClient: c_int,
    ) -> ComResult<()> {
        let gents = GameMem::native(gEnts, elements(&gEnts, sizeofGEntity_t), sizeofGEntity_t.max(0) as usize);
        let game_clients = GameMem::native(clients, elements(&clients, sizeofGClient), sizeofGClient.max(0) as usize);
        SV_LocateGameData(&mut enter(), gents, numGEntities, game_clients);
        Ok(())
    }
    fn DropClient(&self, clientNum: c_int, reason: &CStr) -> ComResult<()> {
        SV_GameDropClient(&mut enter(), clientNum, reason)
    }
    fn SendServerCommand(&self, clientNum: c_int, text: &CStr) -> ComResult<()> {
        SV_GameSendServerCommand(&mut enter(), clientNum, text)
    }
    fn SetConfigstring(&self, num: c_int, string: Option<&CStr>) -> ComResult<()> {
        SV_SetConfigstring(&mut enter(), num, string.unwrap_or_default())
    }
    fn GetConfigstring(&self, num: c_int, buffer: &mut [c_char]) -> ComResult<()> {
        SV_GetConfigstring(&enter(), num, buffer)
    }
    fn GetUserinfo(&self, num: c_int, buffer: &mut [c_char]) -> ComResult<()> {
        SV_GetUserinfo(&enter(), num, buffer)
    }
    fn SetUserinfo(&self, num: c_int, buffer: &CStr) -> ComResult<()> {
        SV_SetUserinfo(&mut enter(), num, buffer)
    }
    fn GetServerinfo(&self, buffer: &mut [c_char]) -> ComResult<()> {
        SV_GetServerinfo(buffer)
    }
    fn SetBrushModel(&self, ent: &mut sharedEntity_t, name: Option<&CStr>) -> ComResult<()> {
        let Some(name) = name else {
            return com_err!(ERR_DROP as c_int, c"SV_SetBrushModel: NULL".as_ptr());
        };
        SV_SetBrushModel(&mut enter(), ent, name)
    }
    fn Trace(
        &self,
        start: &vec3_t,
        mins: Option<&vec3_t>,
        maxs: Option<&vec3_t>,
        end: &vec3_t,
        passEntityNum: c_int,
        contentmask: c_int,
    ) -> ComResult<trace_t> {
        SV_Trace(&enter(), start, mins, maxs, end, passEntityNum, contentmask, 0)
    }
    fn PointContents(&self, point: &vec3_t, passEntityNum: c_int) -> ComResult<c_int> {
        SV_PointContents(&enter(), point, passEntityNum)
    }
    fn InPVS(&self, p1: &vec3_t, p2: &vec3_t) -> ComResult<bool> {
        Ok(SV_inPVS(p1, p2)? != 0)
    }
    fn AdjustAreaPortalState(&self, ent: &mut sharedEntity_t, open: bool) -> ComResult<()> {
        SV_AdjustAreaPortalState(&enter(), ent, open as c_int)
    }
    fn LinkEntity(&self, ent: &mut sharedEntity_t) -> ComResult<()> {
        SV_LinkEntity(&mut enter(), ent)
    }
    fn UnlinkEntity(&self, ent: &mut sharedEntity_t) -> ComResult<()> {
        SV_UnlinkEntity(&mut enter(), ent)
    }
    fn EntitiesInBox(&self, mins: &vec3_t, maxs: &vec3_t, list: &mut [c_int]) -> ComResult<c_int> {
        Ok(SV_AreaEntities(&enter(), mins, maxs, list))
    }
    fn EntityContact(&self, mins: &vec3_t, maxs: &vec3_t, ent: &sharedEntity_t) -> ComResult<bool> {
        Ok(SV_EntityContact(mins, maxs, ent, 0)? != 0)
    }
    fn BotAllocateClient(&self) -> ComResult<c_int> {
        Ok(SV_BotAllocateClient(&mut enter()))
    }
    fn GetUsercmd(&self, clientNum: c_int) -> ComResult<usercmd_t> {
        SV_GetUsercmd(&enter(), clientNum)
    }
    fn GetEntityToken(&self, buffer: &mut [c_char]) -> ComResult<bool> {
        let mut sv = enter();
        let sv = &mut sv.sv;
        let text = q3core::cstr_raw::chars(&sv.entityString);
        let total = text.len();
        let mut cursor = sv.entityParsePoint.map(|o| &text[o.min(total)..]);
        let token = COM_Parse(&mut cursor);
        let at_end = cursor.is_none();
        sv.entityParsePoint = cursor.map(|rest| total - rest.len());
        Q_strncpyz(buffer, &token);
        Ok(!(at_end && token.as_bytes().is_empty()))
    }
    fn SnapVector(&self, v: &mut vec3_t) -> ComResult<()> {
        Sys_SnapVector(v);
        Ok(())
    }
    fn BotLibSetup(&self) -> ComResult<c_int> {
        Ok(SV_BotLibSetup())
    }
    fn BotLibShutdown(&self) -> ComResult<c_int> {
        Ok(SV_BotLibShutdown())
    }
    fn BotGetSnapshotEntity(&self, clientNum: c_int, sequence: c_int) -> ComResult<c_int> {
        Ok(SV_BotGetSnapshotEntity(&enter(), clientNum, sequence))
    }
    fn BotGetServerCommand(&self, clientNum: c_int, message: &mut [c_char]) -> ComResult<c_int> {
        Ok(SV_BotGetConsoleMessage(&mut enter(), clientNum, message))
    }
    fn BotUserCommand(&self, clientNum: c_int, ucmd: &usercmd_t) -> ComResult<()> {
        if clientNum >= 0 && clientNum < sv_maxclients.get().integer() {
            SV_ClientThink(&mut enter(), clientNum as usize, ucmd)?;
        }
        Ok(())
    }
    fn AAS_Time(&self) -> ComResult<f32> {
        Ok(bl!(AAS_Time))
    }
    fn AAS_TraceAreas(
        &self,
        start: &vec3_t,
        end: &vec3_t,
        areas: &mut [c_int],
        points: Option<&mut [vec3_t]>,
    ) -> ComResult<c_int> {
        Ok(bl!(AAS_TraceAreas, start, end, areas, points))
    }
    fn Characteristic_BFloat(&self, character: c_int, index: c_int, min: f32, max: f32) -> ComResult<f32> {
        Ok(bl!(Characteristic_BFloat, character, index, min, max))
    }
    fn BotReplaceSynonyms(&self, string: &mut [c_char], context: c_ulong) -> ComResult<()> {
        bl!(BotReplaceSynonyms, string, context);
        Ok(())
    }
    fn GeneticParentsAndChildSelection(
        &self,
        ranks: &mut [f32],
        parent1: &mut c_int,
        parent2: &mut c_int,
        child: &mut c_int,
    ) -> ComResult<c_int> {
        Ok(bl!(GeneticParentsAndChildSelection, ranks, parent1, parent2, child))
    }

    fn BotLibVarSet(&self, var_name: &CStr, value: &CStr) -> ComResult<c_int> {
        Ok(bl!(BotLibVarSet, var_name, value))
    }

    fn BotLibDefine(&self, string: &CStr) -> ComResult<c_int> {
        Ok(bl!(PC_AddGlobalDefine, string))
    }

    fn BotLibStartFrame(&self, time: f32) -> ComResult<c_int> {
        Ok(bl!(BotLibStartFrame, time))
    }

    fn BotLibLoadMap(&self, mapname: &CStr) -> ComResult<c_int> {
        Ok(bl!(BotLibLoadMap, mapname))
    }

    fn BotLibUpdateEntity(&self, ent: c_int, bue: Option<&bot_entitystate_t>) -> ComResult<c_int> {
        Ok(bl!(BotLibUpdateEntity, ent, bue))
    }

    fn AAS_EntityInfo(&self, entnum: c_int, info: &mut aas_entityinfo_t) -> ComResult<()> {
        {
            bl!(AAS_EntityInfo, entnum, info);
            Ok(())
        }
    }

    fn AAS_Initialized(&self) -> ComResult<c_int> {
        Ok(bl!(AAS_Initialized))
    }

    fn AAS_PresenceTypeBoundingBox(&self, presencetype: c_int, mins: &mut vec3_t, maxs: &mut vec3_t) -> ComResult<()> {
        {
            bl!(AAS_PresenceTypeBoundingBox, presencetype, mins, maxs);
            Ok(())
        }
    }

    fn AAS_PointAreaNum(&self, point: &vec3_t) -> ComResult<c_int> {
        Ok(bl!(AAS_PointAreaNum, point))
    }

    fn AAS_BBoxAreas(&self, absmins: &vec3_t, absmaxs: &vec3_t, areas: &mut [c_int]) -> ComResult<c_int> {
        Ok(bl!(AAS_BBoxAreas, absmins, absmaxs, areas))
    }

    fn AAS_AreaInfo(&self, areanum: c_int, info: &mut aas_areainfo_t) -> ComResult<c_int> {
        Ok(bl!(AAS_AreaInfo, areanum, info))
    }

    fn AAS_PointContents(&self, point: &vec3_t) -> ComResult<c_int> {
        Ok(bl!(AAS_PointContents, point))
    }

    fn AAS_NextBSPEntity(&self, ent: c_int) -> ComResult<c_int> {
        Ok(bl!(AAS_NextBSPEntity, ent))
    }

    fn AAS_ValueForBSPEpairKey(&self, ent: c_int, key: &CStr, value: &mut [c_char]) -> ComResult<c_int> {
        Ok(bl!(AAS_ValueForBSPEpairKey, ent, key, value))
    }

    fn AAS_VectorForBSPEpairKey(&self, ent: c_int, key: &CStr, v: &mut vec3_t) -> ComResult<c_int> {
        Ok(bl!(AAS_VectorForBSPEpairKey, ent, key, v))
    }

    fn AAS_FloatForBSPEpairKey(&self, ent: c_int, key: &CStr, value: &mut f32) -> ComResult<c_int> {
        Ok(bl!(AAS_FloatForBSPEpairKey, ent, key, value))
    }

    fn AAS_IntForBSPEpairKey(&self, ent: c_int, key: &CStr, value: &mut c_int) -> ComResult<c_int> {
        Ok(bl!(AAS_IntForBSPEpairKey, ent, key, value))
    }

    fn AAS_AreaReachability(&self, areanum: c_int) -> ComResult<c_int> {
        Ok(bl!(AAS_AreaReachability, areanum))
    }

    fn AAS_AreaTravelTimeToGoalArea(
        &self,
        areanum: c_int,
        origin: &vec3_t,
        goalareanum: c_int,
        travelflags: c_int,
    ) -> ComResult<c_int> {
        Ok(bl!(AAS_AreaTravelTimeToGoalArea, areanum, origin, goalareanum, travelflags))
    }

    fn AAS_EnableRoutingArea(&self, areanum: c_int, enable: c_int) -> ComResult<c_int> {
        Ok(bl!(AAS_EnableRoutingArea, areanum, enable))
    }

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
    ) -> ComResult<c_int> {
        {
            Ok(bl!(
                AAS_PredictRoute,
                route,
                areanum,
                origin,
                goalareanum,
                travelflags,
                maxareas,
                maxtime,
                stopevent,
                stopcontents,
                stoptfl,
                stopareanum
            ))
        }
    }

    fn AAS_AlternativeRouteGoals(
        &self,
        start: &vec3_t,
        startareanum: c_int,
        goal: &vec3_t,
        goalareanum: c_int,
        travelflags: c_int,
        altroutegoals: &mut [aas_altroutegoal_t],
        type_: c_int,
    ) -> ComResult<c_int> {
        {
            Ok(bl!(
                AAS_AlternativeRouteGoals,
                start,
                startareanum,
                goal,
                goalareanum,
                travelflags,
                altroutegoals,
                type_
            ))
        }
    }

    fn AAS_Swimming(&self, origin: &vec3_t) -> ComResult<c_int> {
        Ok(bl!(AAS_Swimming, origin))
    }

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
    ) -> ComResult<c_int> {
        {
            Ok(bl!(
                AAS_PredictClientMovement,
                move_,
                entnum,
                origin,
                presencetype,
                onground,
                velocity,
                cmdmove,
                cmdframes,
                maxframes,
                frametime,
                stopevent,
                stopareanum,
                visualize
            ))
        }
    }

    fn EA_SayTeam(&self, client: c_int, str_: &CStr) -> ComResult<()> {
        {
            bl!(EA_SayTeam, client, str_);
            Ok(())
        }
    }

    fn EA_Command(&self, client: c_int, command: &CStr) -> ComResult<()> {
        {
            bl!(EA_Command, client, command);
            Ok(())
        }
    }

    fn EA_Action(&self, client: c_int, action: c_int) -> ComResult<()> {
        {
            bl!(EA_Action, client, action);
            Ok(())
        }
    }

    fn EA_Gesture(&self, client: c_int) -> ComResult<()> {
        {
            bl!(EA_Gesture, client);
            Ok(())
        }
    }

    fn EA_Talk(&self, client: c_int) -> ComResult<()> {
        {
            bl!(EA_Talk, client);
            Ok(())
        }
    }

    fn EA_Attack(&self, client: c_int) -> ComResult<()> {
        {
            bl!(EA_Attack, client);
            Ok(())
        }
    }

    fn EA_Use(&self, client: c_int) -> ComResult<()> {
        {
            bl!(EA_Use, client);
            Ok(())
        }
    }

    fn EA_Respawn(&self, client: c_int) -> ComResult<()> {
        {
            bl!(EA_Respawn, client);
            Ok(())
        }
    }

    fn EA_Crouch(&self, client: c_int) -> ComResult<()> {
        {
            bl!(EA_Crouch, client);
            Ok(())
        }
    }

    fn EA_SelectWeapon(&self, client: c_int, weapon: c_int) -> ComResult<()> {
        {
            bl!(EA_SelectWeapon, client, weapon);
            Ok(())
        }
    }

    fn EA_View(&self, client: c_int, viewangles: &vec3_t) -> ComResult<()> {
        {
            bl!(EA_View, client, viewangles);
            Ok(())
        }
    }

    fn EA_GetInput(&self, client: c_int, thinktime: f32, input: &mut bot_input_t) -> ComResult<()> {
        {
            bl!(EA_GetInput, client, thinktime, input);
            Ok(())
        }
    }

    fn EA_ResetInput(&self, client: c_int) -> ComResult<()> {
        {
            bl!(EA_ResetInput, client);
            Ok(())
        }
    }

    fn BotLoadCharacter(&self, charfile: &CStr, skill: f32) -> ComResult<c_int> {
        Ok(bl!(BotLoadCharacter, charfile, skill))
    }

    fn BotFreeCharacter(&self, character: c_int) -> ComResult<()> {
        {
            bl!(BotFreeCharacter, character);
            Ok(())
        }
    }

    fn Characteristic_BInteger(&self, character: c_int, index: c_int, min: c_int, max: c_int) -> ComResult<c_int> {
        Ok(bl!(Characteristic_BInteger, character, index, min, max))
    }

    fn Characteristic_String(&self, character: c_int, index: c_int, buf: &mut [c_char]) -> ComResult<()> {
        {
            bl!(Characteristic_String, character, index, buf);
            Ok(())
        }
    }

    fn BotAllocChatState(&self) -> ComResult<c_int> {
        Ok(bl!(BotAllocChatState))
    }

    fn BotFreeChatState(&self, handle: c_int) -> ComResult<()> {
        {
            bl!(BotFreeChatState, handle);
            Ok(())
        }
    }

    fn BotQueueConsoleMessage(&self, chatstate: c_int, type_: c_int, message: &CStr) -> ComResult<()> {
        {
            bl!(BotQueueConsoleMessage, chatstate, type_, message);
            Ok(())
        }
    }

    fn BotRemoveConsoleMessage(&self, chatstate: c_int, handle: c_int) -> ComResult<()> {
        {
            bl!(BotRemoveConsoleMessage, chatstate, handle);
            Ok(())
        }
    }

    fn BotNextConsoleMessage(&self, chatstate: c_int, cm: &mut bot_consolemessage_t) -> ComResult<c_int> {
        Ok(bl!(BotNextConsoleMessage, chatstate, cm))
    }

    fn BotNumConsoleMessages(&self, chatstate: c_int) -> ComResult<c_int> {
        Ok(bl!(BotNumConsoleMessages, chatstate))
    }

    fn BotInitialChat(
        &self,
        chatstate: c_int,
        type_: &CStr,
        mcontext: c_int,
        vars: [Option<&CStr>; 8],
    ) -> ComResult<()> {
        let v = vars;
        bl!(BotInitialChat, chatstate, type_, mcontext, v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]);
        Ok(())
    }

    fn BotNumInitialChats(&self, chatstate: c_int, type_: &CStr) -> ComResult<c_int> {
        Ok(bl!(BotNumInitialChats, chatstate, type_))
    }

    fn BotReplyChat(
        &self,
        chatstate: c_int,
        message: &CStr,
        mcontext: c_int,
        vcontext: c_int,
        vars: [Option<&CStr>; 8],
    ) -> ComResult<c_int> {
        {
            let v = vars;
            Ok({
                bl!(
                    BotReplyChat,
                    chatstate,
                    message,
                    mcontext,
                    vcontext,
                    v[0],
                    v[1],
                    v[2],
                    v[3],
                    v[4],
                    v[5],
                    v[6],
                    v[7]
                )
            })
        }
    }

    fn BotEnterChat(&self, chatstate: c_int, client: c_int, sendto: c_int) -> ComResult<()> {
        {
            bl!(BotEnterChat, chatstate, client, sendto);
            Ok(())
        }
    }

    fn BotGetChatMessage(&self, chatstate: c_int, buf: &mut [c_char]) -> ComResult<()> {
        {
            bl!(BotGetChatMessage, chatstate, buf);
            Ok(())
        }
    }

    fn BotFindMatch(&self, str_: &CStr, match_: &mut bot_match_t, context: c_ulong) -> ComResult<c_int> {
        Ok(bl!(BotFindMatch, str_, match_, context))
    }

    fn BotMatchVariable(&self, match_: &mut bot_match_t, variable: c_int, buf: &mut [c_char]) -> ComResult<()> {
        {
            bl!(BotMatchVariable, match_, variable, buf);
            Ok(())
        }
    }

    fn UnifyWhiteSpaces(&self, string: &mut [c_char]) -> ComResult<()> {
        bl!(UnifyWhiteSpaces, string);
        Ok(())
    }

    fn BotLoadChatFile(&self, chatstate: c_int, chatfile: &CStr, chatname: &CStr) -> ComResult<c_int> {
        Ok(bl!(BotLoadChatFile, chatstate, chatfile, chatname))
    }

    fn BotSetChatGender(&self, chatstate: c_int, gender: c_int) -> ComResult<()> {
        {
            bl!(BotSetChatGender, chatstate, gender);
            Ok(())
        }
    }

    fn BotSetChatName(&self, chatstate: c_int, name: &CStr, client: c_int) -> ComResult<()> {
        {
            bl!(BotSetChatName, chatstate, name, client);
            Ok(())
        }
    }

    fn BotResetGoalState(&self, goalstate: c_int) -> ComResult<()> {
        {
            bl!(BotResetGoalState, goalstate);
            Ok(())
        }
    }

    fn BotResetAvoidGoals(&self, goalstate: c_int) -> ComResult<()> {
        {
            bl!(BotResetAvoidGoals, goalstate);
            Ok(())
        }
    }

    fn BotRemoveFromAvoidGoals(&self, goalstate: c_int, number: c_int) -> ComResult<()> {
        {
            bl!(BotRemoveFromAvoidGoals, goalstate, number);
            Ok(())
        }
    }

    fn BotPushGoal(&self, goalstate: c_int, goal: &bot_goal_t) -> ComResult<()> {
        {
            bl!(BotPushGoal, goalstate, goal);
            Ok(())
        }
    }

    fn BotPopGoal(&self, goalstate: c_int) -> ComResult<()> {
        {
            bl!(BotPopGoal, goalstate);
            Ok(())
        }
    }

    fn BotEmptyGoalStack(&self, goalstate: c_int) -> ComResult<()> {
        {
            bl!(BotEmptyGoalStack, goalstate);
            Ok(())
        }
    }

    fn BotDumpAvoidGoals(&self, goalstate: c_int) -> ComResult<()> {
        {
            bl!(BotDumpAvoidGoals, goalstate);
            Ok(())
        }
    }

    fn BotDumpGoalStack(&self, goalstate: c_int) -> ComResult<()> {
        {
            bl!(BotDumpGoalStack, goalstate);
            Ok(())
        }
    }

    fn BotGoalName(&self, number: c_int, name: &mut [c_char]) -> ComResult<()> {
        {
            bl!(BotGoalName, number, name);
            Ok(())
        }
    }

    fn BotGetTopGoal(&self, goalstate: c_int, goal: &mut bot_goal_t) -> ComResult<c_int> {
        Ok(bl!(BotGetTopGoal, goalstate, goal))
    }

    fn BotGetSecondGoal(&self, goalstate: c_int, goal: &mut bot_goal_t) -> ComResult<c_int> {
        Ok(bl!(BotGetSecondGoal, goalstate, goal))
    }

    fn BotChooseLTGItem(
        &self,
        goalstate: c_int,
        origin: &vec3_t,
        inventory: &[c_int],
        travelflags: c_int,
    ) -> ComResult<c_int> {
        Ok(bl!(BotChooseLTGItem, goalstate, origin, inventory, travelflags))
    }

    fn BotChooseNBGItem(
        &self,
        goalstate: c_int,
        origin: &vec3_t,
        inventory: &[c_int],
        travelflags: c_int,
        ltg: Option<&bot_goal_t>,
        maxtime: f32,
    ) -> ComResult<c_int> {
        Ok(bl!(BotChooseNBGItem, goalstate, origin, inventory, travelflags, ltg, maxtime))
    }

    fn BotTouchingGoal(&self, origin: &vec3_t, goal: &bot_goal_t) -> ComResult<c_int> {
        Ok(bl!(BotTouchingGoal, origin, goal))
    }

    fn BotItemGoalInVisButNotVisible(
        &self,
        viewer: c_int,
        eye: &vec3_t,
        viewangles: &vec3_t,
        goal: &bot_goal_t,
    ) -> ComResult<c_int> {
        Ok(bl!(BotItemGoalInVisButNotVisible, viewer, eye, viewangles, goal))
    }

    fn BotGetLevelItemGoal(&self, index: c_int, classname: &CStr, goal: &mut bot_goal_t) -> ComResult<c_int> {
        Ok(bl!(BotGetLevelItemGoal, index, classname, goal))
    }

    fn BotGetNextCampSpotGoal(&self, num: c_int, goal: &mut bot_goal_t) -> ComResult<c_int> {
        Ok(bl!(BotGetNextCampSpotGoal, num, goal))
    }

    fn BotSetAvoidGoalTime(&self, goalstate: c_int, number: c_int, avoidtime: f32) -> ComResult<()> {
        {
            bl!(BotSetAvoidGoalTime, goalstate, number, avoidtime);
            Ok(())
        }
    }

    fn BotUpdateEntityItems(&self) -> ComResult<()> {
        {
            bl!(BotUpdateEntityItems);
            Ok(())
        }
    }

    fn BotLoadItemWeights(&self, goalstate: c_int, filename: &CStr) -> ComResult<c_int> {
        Ok(bl!(BotLoadItemWeights, goalstate, filename))
    }

    fn BotInterbreedGoalFuzzyLogic(&self, parent1: c_int, parent2: c_int, child: c_int) -> ComResult<()> {
        {
            bl!(BotInterbreedGoalFuzzyLogic, parent1, parent2, child);
            Ok(())
        }
    }

    fn BotSaveGoalFuzzyLogic(&self, goalstate: c_int, filename: &CStr) -> ComResult<()> {
        {
            bl!(BotSaveGoalFuzzyLogic, goalstate, filename);
            Ok(())
        }
    }

    fn BotMutateGoalFuzzyLogic(&self, goalstate: c_int, range: f32) -> ComResult<()> {
        {
            bl!(BotMutateGoalFuzzyLogic, goalstate, range);
            Ok(())
        }
    }

    fn BotAllocGoalState(&self, state: c_int) -> ComResult<c_int> {
        Ok(bl!(BotAllocGoalState, state))
    }

    fn BotFreeGoalState(&self, handle: c_int) -> ComResult<()> {
        {
            bl!(BotFreeGoalState, handle);
            Ok(())
        }
    }

    fn BotResetMoveState(&self, movestate: c_int) -> ComResult<()> {
        {
            bl!(BotResetMoveState, movestate);
            Ok(())
        }
    }

    fn BotAddAvoidSpot(&self, movestate: c_int, origin: &vec3_t, radius: f32, type_: c_int) -> ComResult<()> {
        {
            bl!(BotAddAvoidSpot, movestate, origin, radius, type_);
            Ok(())
        }
    }

    fn BotMoveToGoal(
        &self,
        result: &mut bot_moveresult_t,
        movestate: c_int,
        goal: &bot_goal_t,
        travelflags: c_int,
    ) -> ComResult<()> {
        {
            bl!(BotMoveToGoal, result, movestate, goal, travelflags);
            Ok(())
        }
    }

    fn BotMoveInDirection(&self, movestate: c_int, dir: &vec3_t, speed: f32, type_: c_int) -> ComResult<c_int> {
        Ok(bl!(BotMoveInDirection, movestate, dir, speed, type_))
    }

    fn BotResetAvoidReach(&self, movestate: c_int) -> ComResult<()> {
        {
            bl!(BotResetAvoidReach, movestate);
            Ok(())
        }
    }

    fn BotResetLastAvoidReach(&self, movestate: c_int) -> ComResult<()> {
        {
            bl!(BotResetLastAvoidReach, movestate);
            Ok(())
        }
    }

    fn BotMovementViewTarget(
        &self,
        movestate: c_int,
        goal: &bot_goal_t,
        travelflags: c_int,
        lookahead: f32,
        target: &mut vec3_t,
    ) -> ComResult<c_int> {
        Ok(bl!(BotMovementViewTarget, movestate, goal, travelflags, lookahead, target))
    }

    fn BotPredictVisiblePosition(
        &self,
        origin: &vec3_t,
        areanum: c_int,
        goal: &bot_goal_t,
        travelflags: c_int,
        target: &mut vec3_t,
    ) -> ComResult<c_int> {
        Ok(bl!(BotPredictVisiblePosition, origin, areanum, goal, travelflags, target))
    }

    fn BotAllocMoveState(&self) -> ComResult<c_int> {
        Ok(bl!(BotAllocMoveState))
    }

    fn BotFreeMoveState(&self, handle: c_int) -> ComResult<()> {
        {
            bl!(BotFreeMoveState, handle);
            Ok(())
        }
    }

    fn BotInitMoveState(&self, handle: c_int, initmove: &bot_initmove_t) -> ComResult<()> {
        {
            bl!(BotInitMoveState, handle, initmove);
            Ok(())
        }
    }

    fn BotChooseBestFightWeapon(&self, weaponstate: c_int, inventory: &[c_int]) -> ComResult<c_int> {
        Ok(bl!(BotChooseBestFightWeapon, weaponstate, inventory))
    }

    fn BotGetWeaponInfo(&self, weaponstate: c_int, weapon: c_int, weaponinfo: &mut weaponinfo_t) -> ComResult<()> {
        {
            bl!(BotGetWeaponInfo, weaponstate, weapon, weaponinfo);
            Ok(())
        }
    }

    fn BotLoadWeaponWeights(&self, weaponstate: c_int, filename: &CStr) -> ComResult<c_int> {
        Ok(bl!(BotLoadWeaponWeights, weaponstate, filename))
    }

    fn BotAllocWeaponState(&self) -> ComResult<c_int> {
        Ok(bl!(BotAllocWeaponState))
    }

    fn BotFreeWeaponState(&self, weaponstate: c_int) -> ComResult<()> {
        {
            bl!(BotFreeWeaponState, weaponstate);
            Ok(())
        }
    }

    fn BotResetWeaponState(&self, weaponstate: c_int) -> ComResult<()> {
        {
            bl!(BotResetWeaponState, weaponstate);
            Ok(())
        }
    }
}
