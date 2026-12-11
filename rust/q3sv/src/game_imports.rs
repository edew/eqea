//! The server's side of the native game module's imports: q3shared's
//! GameImports, which a game module linked into the executable calls in
//! place of the system calls a QVM makes (SV_GameSystemCalls). Each method
//! is the system call's case, with the module's references and slices
//! where the QVM passes offsets into its memory.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(non_snake_case)]

use std::ffi::{c_char, c_int, c_ulong, CStr};
use std::ptr::null_mut;

use q3shared::c;
use q3shared::error::ComResult;
use q3shared::modules::GameImports;
use q3shared::q_shared::{COM_Parse, Q_strncpyz};
use q3types::*;
use qcommon::cmd::{Cmd_Argc, Cmd_ArgvBuffer};
use qcommon::common::ERR_DROP;
use qcommon::cvar::{Cvar_Register, Cvar_Set, Cvar_Update, Cvar_VariableIntegerValue, Cvar_VariableStringBuffer};
use qcommon::files::{FS_FCloseFile, FS_FOpenFileByMode, FS_GetFileList, FS_Read2, FS_Write};

use crate::engine::{Sys_Milliseconds, Sys_SnapVector};
use crate::state::state;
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

/// A botlib export, each argument converted as C's implicit conversions to
/// the prototype would.
macro_rules! bl {
    ($f:ident $(, $a:expr)* $(,)?) => {
        botlib().$f($($a as _),*)
    };
}

// the pointers the engine's functions take, from the module's references
fn s(x: &CStr) -> *mut c_char {
    x.as_ptr() as *mut c_char
}
fn os(x: Option<&CStr>) -> *mut c_char {
    x.map_or(null_mut(), s)
}
fn r<T>(x: &T) -> *mut T {
    x as *const T as *mut T
}
fn m<T>(x: &mut T) -> *mut T {
    x
}
fn or<T>(x: Option<&T>) -> *mut T {
    x.map_or(null_mut(), r)
}
fn sl<T>(x: &[T]) -> *mut T {
    x.as_ptr() as *mut T
}
fn slm<T>(x: &mut [T]) -> *mut T {
    x.as_mut_ptr()
}
/// a slice's length as the C's int size
fn n<T>(x: &[T]) -> c_int {
    x.len() as c_int
}

impl GameImports for ServerImports {
    fn Printf(&self, fmt: &CStr) -> ComResult<()> {
        unsafe { com_printf!(c!("%s"), fmt.as_ptr()) };
        Ok(())
    }
    fn Error(&self, fmt: &CStr) -> ComResult<()> {
        com_err!(ERR_DROP as c_int, c!("%s"), fmt.as_ptr())
    }
    fn Milliseconds(&self) -> ComResult<c_int> {
        Ok(unsafe { Sys_Milliseconds() })
    }
    fn Argc(&self) -> ComResult<c_int> {
        Ok(Cmd_Argc())
    }
    fn Argv(&self, n_: c_int, buffer: &mut [c_char]) -> ComResult<()> {
        unsafe { Cmd_ArgvBuffer(n_, slm(buffer), n(buffer)) };
        Ok(())
    }
    fn FS_FOpenFile(&self, qpath: &CStr, f: &mut fileHandle_t, mode: fsMode_t) -> ComResult<c_int> {
        unsafe { FS_FOpenFileByMode(s(qpath), f as *mut fileHandle_t as _, mode) }
    }
    fn FS_Read(&self, buffer: &mut [c_char], f: fileHandle_t) -> ComResult<()> {
        unsafe { FS_Read2(slm(buffer) as _, n(buffer), f as _)? };
        Ok(())
    }
    fn FS_Write(&self, buffer: &[c_char], f: fileHandle_t) -> ComResult<()> {
        unsafe { FS_Write(sl(buffer) as _, n(buffer), f as _)? };
        Ok(())
    }
    fn FS_FCloseFile(&self, f: fileHandle_t) -> ComResult<()> {
        unsafe { FS_FCloseFile(f as _) }
    }
    fn FS_GetFileList(&self, path: &CStr, extension: &CStr, listbuf: &mut [c_char]) -> ComResult<c_int> {
        unsafe { FS_GetFileList(s(path), s(extension), slm(listbuf), n(listbuf)) }
    }
    fn SendConsoleCommand(&self, exec_when: c_int, text: &CStr) -> ComResult<()> {
        unsafe { qcommon::cmd::cbuf_execute_text(exec_when, s(text)) }
    }
    fn Cvar_Register(&self, cvar: Option<&mut vmCvar_t>, var_name: &CStr, value: &CStr, flags: c_int) -> ComResult<()> {
        let cvar = cvar.map_or(null_mut(), |c| c as *mut vmCvar_t);
        unsafe { Cvar_Register(cvar, s(var_name), s(value), flags) }
    }
    fn Cvar_Update(&self, cvar: &mut vmCvar_t) -> ComResult<()> {
        unsafe { Cvar_Update(cvar) }
    }
    fn Cvar_Set(&self, var_name: &CStr, value: &CStr) -> ComResult<()> {
        unsafe { Cvar_Set(s(var_name), s(value)) }
    }
    fn Cvar_VariableIntegerValue(&self, var_name: &CStr) -> ComResult<c_int> {
        Ok(unsafe { Cvar_VariableIntegerValue(s(var_name)) })
    }
    fn Cvar_VariableStringBuffer(&self, var_name: &CStr, buffer: &mut [c_char]) -> ComResult<()> {
        unsafe { Cvar_VariableStringBuffer(s(var_name), slm(buffer), n(buffer)) };
        Ok(())
    }
    fn LocateGameData(
        &self,
        gEnts: *mut sharedEntity_t,
        numGEntities: c_int,
        sizeofGEntity_t: c_int,
        clients: *mut playerState_t,
        sizeofGClient: c_int,
    ) -> ComResult<()> {
        // SAFETY: the game module's pointers, as the C passed them
        unsafe { SV_LocateGameData(gEnts, numGEntities, sizeofGEntity_t, clients, sizeofGClient) };
        Ok(())
    }
    fn DropClient(&self, clientNum: c_int, reason: &CStr) -> ComResult<()> {
        unsafe { SV_GameDropClient(clientNum, s(reason)) }
    }
    fn SendServerCommand(&self, clientNum: c_int, text: &CStr) -> ComResult<()> {
        unsafe { SV_GameSendServerCommand(clientNum, s(text)) }
    }
    fn SetConfigstring(&self, num: c_int, string: Option<&CStr>) -> ComResult<()> {
        unsafe { SV_SetConfigstring(num, os(string)) }
    }
    fn GetConfigstring(&self, num: c_int, buffer: &mut [c_char]) -> ComResult<()> {
        unsafe { SV_GetConfigstring(num, slm(buffer), n(buffer)) }
    }
    fn GetUserinfo(&self, num: c_int, buffer: &mut [c_char]) -> ComResult<()> {
        unsafe { SV_GetUserinfo(num, slm(buffer), n(buffer)) }
    }
    fn SetUserinfo(&self, num: c_int, buffer: &CStr) -> ComResult<()> {
        unsafe { SV_SetUserinfo(num, s(buffer)) }
    }
    fn GetServerinfo(&self, buffer: &mut [c_char]) -> ComResult<()> {
        unsafe { SV_GetServerinfo(slm(buffer), n(buffer)) }
    }
    fn SetBrushModel(&self, ent: &mut sharedEntity_t, name: Option<&CStr>) -> ComResult<()> {
        unsafe { SV_SetBrushModel(ent, os(name)) }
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
        // SAFETY: trace_t is plain old data; SV_Trace writes all of it
        let mut results: trace_t = unsafe { std::mem::zeroed() };
        unsafe {
            SV_Trace(
                &mut results,
                r(start) as _,
                or(mins) as _,
                or(maxs) as _,
                r(end) as _,
                passEntityNum,
                contentmask,
                0,
            )?
        };
        Ok(results)
    }
    fn PointContents(&self, point: &vec3_t, passEntityNum: c_int) -> ComResult<c_int> {
        unsafe { SV_PointContents(point.as_ptr(), passEntityNum) }
    }
    fn InPVS(&self, p1: &vec3_t, p2: &vec3_t) -> ComResult<bool> {
        Ok(unsafe { SV_inPVS(p1.as_ptr(), p2.as_ptr())? } != 0)
    }
    fn AdjustAreaPortalState(&self, ent: &mut sharedEntity_t, open: bool) -> ComResult<()> {
        unsafe { SV_AdjustAreaPortalState(ent, open as c_int) }
    }
    fn LinkEntity(&self, ent: &mut sharedEntity_t) -> ComResult<()> {
        unsafe { SV_LinkEntity(ent) }
    }
    fn UnlinkEntity(&self, ent: &mut sharedEntity_t) -> ComResult<()> {
        unsafe { SV_UnlinkEntity(ent) }
    }
    fn EntitiesInBox(&self, mins: &vec3_t, maxs: &vec3_t, list: &mut [c_int]) -> ComResult<c_int> {
        Ok(unsafe { SV_AreaEntities(mins.as_ptr(), maxs.as_ptr(), slm(list), n(list)) })
    }
    fn EntityContact(&self, mins: &vec3_t, maxs: &vec3_t, ent: &sharedEntity_t) -> ComResult<bool> {
        Ok(unsafe { SV_EntityContact(r(mins) as _, r(maxs) as _, ent, 0)? } != 0)
    }
    fn BotAllocateClient(&self) -> ComResult<c_int> {
        Ok(unsafe { SV_BotAllocateClient() })
    }
    fn GetUsercmd(&self, clientNum: c_int) -> ComResult<usercmd_t> {
        // SAFETY: usercmd_t is plain old data; SV_GetUsercmd writes all of it
        let mut cmd: usercmd_t = unsafe { std::mem::zeroed() };
        unsafe { SV_GetUsercmd(clientNum, &mut cmd)? };
        Ok(cmd)
    }
    fn GetEntityToken(&self, buffer: &mut [c_char]) -> ComResult<bool> {
        unsafe {
            let sv = &mut state().sv;
            let t = COM_Parse(&mut sv.entityParsePoint);
            Q_strncpyz(slm(buffer), t, n(buffer));
            Ok(!(sv.entityParsePoint.is_null() && *t == 0))
        }
    }
    fn SnapVector(&self, v: &mut vec3_t) -> ComResult<()> {
        unsafe { Sys_SnapVector(v.as_mut_ptr()) };
        Ok(())
    }
    fn BotLibSetup(&self) -> ComResult<c_int> {
        Ok(unsafe { SV_BotLibSetup() })
    }
    fn BotLibShutdown(&self) -> ComResult<c_int> {
        Ok(unsafe { SV_BotLibShutdown() })
    }
    fn BotGetSnapshotEntity(&self, clientNum: c_int, sequence: c_int) -> ComResult<c_int> {
        Ok(unsafe { SV_BotGetSnapshotEntity(clientNum, sequence) })
    }
    fn BotGetServerCommand(&self, clientNum: c_int, message: &mut [c_char]) -> ComResult<c_int> {
        Ok(unsafe { SV_BotGetConsoleMessage(clientNum, slm(message), n(message)) })
    }
    fn BotUserCommand(&self, clientNum: c_int, ucmd: &usercmd_t) -> ComResult<()> {
        if clientNum >= 0 && clientNum < sv_maxclients.get().integer() {
            unsafe { SV_ClientThink(clientNum as usize, ucmd)? };
        }
        Ok(())
    }
    fn AAS_Time(&self) -> ComResult<f32> {
        Ok(unsafe { bl!(AAS_Time) })
    }
    fn AAS_TraceAreas(
        &self,
        start: &vec3_t,
        end: &vec3_t,
        areas: &mut [c_int],
        points: Option<&mut [vec3_t]>,
    ) -> ComResult<c_int> {
        let points = points.map_or(null_mut(), |p| p.as_mut_ptr());
        Ok(unsafe { bl!(AAS_TraceAreas, r(start), r(end), slm(areas), points, n(areas)) })
    }
    fn Characteristic_BFloat(&self, character: c_int, index: c_int, min: f32, max: f32) -> ComResult<f32> {
        Ok(unsafe { bl!(Characteristic_BFloat, character, index, min, max) })
    }
    fn BotReplaceSynonyms(&self, string: *mut c_char, context: c_ulong) -> ComResult<()> {
        // SAFETY: the game module's string, as the C passed it
        unsafe { bl!(BotReplaceSynonyms, string, context) };
        Ok(())
    }
    fn GeneticParentsAndChildSelection(
        &self,
        ranks: &mut [f32],
        parent1: &mut c_int,
        parent2: &mut c_int,
        child: &mut c_int,
    ) -> ComResult<c_int> {
        Ok(unsafe { bl!(GeneticParentsAndChildSelection, n(ranks), slm(ranks), m(parent1), m(parent2), m(child)) })
    }

    fn BotLibVarSet(&self, var_name: &CStr, value: &CStr) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotLibVarSet, s(var_name), s(value))) }
    }

    fn BotLibDefine(&self, string: &CStr) -> ComResult<c_int> {
        unsafe { Ok(bl!(PC_AddGlobalDefine, s(string))) }
    }

    fn BotLibStartFrame(&self, time: f32) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotLibStartFrame, time)) }
    }

    fn BotLibLoadMap(&self, mapname: &CStr) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotLibLoadMap, s(mapname))) }
    }

    fn BotLibUpdateEntity(&self, ent: c_int, bue: Option<&bot_entitystate_t>) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotLibUpdateEntity, ent, or(bue))) }
    }

    fn AAS_EntityInfo(&self, entnum: c_int, info: &mut aas_entityinfo_t) -> ComResult<()> {
        unsafe {
            bl!(AAS_EntityInfo, entnum, m(info));
            Ok(())
        }
    }

    fn AAS_Initialized(&self) -> ComResult<c_int> {
        unsafe { Ok(bl!(AAS_Initialized)) }
    }

    fn AAS_PresenceTypeBoundingBox(&self, presencetype: c_int, mins: &mut vec3_t, maxs: &mut vec3_t) -> ComResult<()> {
        unsafe {
            bl!(AAS_PresenceTypeBoundingBox, presencetype, m(mins), m(maxs));
            Ok(())
        }
    }

    fn AAS_PointAreaNum(&self, point: &vec3_t) -> ComResult<c_int> {
        unsafe { Ok(bl!(AAS_PointAreaNum, r(point))) }
    }

    fn AAS_BBoxAreas(&self, absmins: &vec3_t, absmaxs: &vec3_t, areas: &mut [c_int]) -> ComResult<c_int> {
        unsafe { Ok(bl!(AAS_BBoxAreas, r(absmins), r(absmaxs), slm(areas), n(areas))) }
    }

    fn AAS_AreaInfo(&self, areanum: c_int, info: &mut aas_areainfo_t) -> ComResult<c_int> {
        unsafe { Ok(bl!(AAS_AreaInfo, areanum, m(info))) }
    }

    fn AAS_PointContents(&self, point: &vec3_t) -> ComResult<c_int> {
        unsafe { Ok(bl!(AAS_PointContents, r(point))) }
    }

    fn AAS_NextBSPEntity(&self, ent: c_int) -> ComResult<c_int> {
        unsafe { Ok(bl!(AAS_NextBSPEntity, ent)) }
    }

    fn AAS_ValueForBSPEpairKey(&self, ent: c_int, key: &CStr, value: &mut [c_char]) -> ComResult<c_int> {
        unsafe { Ok(bl!(AAS_ValueForBSPEpairKey, ent, s(key), slm(value), n(value))) }
    }

    fn AAS_VectorForBSPEpairKey(&self, ent: c_int, key: &CStr, v: &mut vec3_t) -> ComResult<c_int> {
        unsafe { Ok(bl!(AAS_VectorForBSPEpairKey, ent, s(key), m(v))) }
    }

    fn AAS_FloatForBSPEpairKey(&self, ent: c_int, key: &CStr, value: &mut f32) -> ComResult<c_int> {
        unsafe { Ok(bl!(AAS_FloatForBSPEpairKey, ent, s(key), m(value))) }
    }

    fn AAS_IntForBSPEpairKey(&self, ent: c_int, key: &CStr, value: &mut c_int) -> ComResult<c_int> {
        unsafe { Ok(bl!(AAS_IntForBSPEpairKey, ent, s(key), m(value))) }
    }

    fn AAS_AreaReachability(&self, areanum: c_int) -> ComResult<c_int> {
        unsafe { Ok(bl!(AAS_AreaReachability, areanum)) }
    }

    fn AAS_AreaTravelTimeToGoalArea(
        &self,
        areanum: c_int,
        origin: &vec3_t,
        goalareanum: c_int,
        travelflags: c_int,
    ) -> ComResult<c_int> {
        unsafe { Ok(bl!(AAS_AreaTravelTimeToGoalArea, areanum, r(origin), goalareanum, travelflags)) }
    }

    fn AAS_EnableRoutingArea(&self, areanum: c_int, enable: c_int) -> ComResult<c_int> {
        unsafe { Ok(bl!(AAS_EnableRoutingArea, areanum, enable)) }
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
        unsafe {
            Ok(bl!(
                AAS_PredictRoute,
                m(route),
                areanum,
                r(origin),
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
        unsafe {
            Ok(bl!(
                AAS_AlternativeRouteGoals,
                r(start),
                startareanum,
                r(goal),
                goalareanum,
                travelflags,
                slm(altroutegoals),
                n(altroutegoals),
                type_
            ))
        }
    }

    fn AAS_Swimming(&self, origin: &vec3_t) -> ComResult<c_int> {
        unsafe { Ok(bl!(AAS_Swimming, r(origin))) }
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
        unsafe {
            Ok(bl!(
                AAS_PredictClientMovement,
                m(move_),
                entnum,
                r(origin),
                presencetype,
                onground,
                r(velocity),
                r(cmdmove),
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
        unsafe {
            bl!(EA_SayTeam, client, s(str_));
            Ok(())
        }
    }

    fn EA_Command(&self, client: c_int, command: &CStr) -> ComResult<()> {
        unsafe {
            bl!(EA_Command, client, s(command));
            Ok(())
        }
    }

    fn EA_Action(&self, client: c_int, action: c_int) -> ComResult<()> {
        unsafe {
            bl!(EA_Action, client, action);
            Ok(())
        }
    }

    fn EA_Gesture(&self, client: c_int) -> ComResult<()> {
        unsafe {
            bl!(EA_Gesture, client);
            Ok(())
        }
    }

    fn EA_Talk(&self, client: c_int) -> ComResult<()> {
        unsafe {
            bl!(EA_Talk, client);
            Ok(())
        }
    }

    fn EA_Attack(&self, client: c_int) -> ComResult<()> {
        unsafe {
            bl!(EA_Attack, client);
            Ok(())
        }
    }

    fn EA_Use(&self, client: c_int) -> ComResult<()> {
        unsafe {
            bl!(EA_Use, client);
            Ok(())
        }
    }

    fn EA_Respawn(&self, client: c_int) -> ComResult<()> {
        unsafe {
            bl!(EA_Respawn, client);
            Ok(())
        }
    }

    fn EA_Crouch(&self, client: c_int) -> ComResult<()> {
        unsafe {
            bl!(EA_Crouch, client);
            Ok(())
        }
    }

    fn EA_SelectWeapon(&self, client: c_int, weapon: c_int) -> ComResult<()> {
        unsafe {
            bl!(EA_SelectWeapon, client, weapon);
            Ok(())
        }
    }

    fn EA_View(&self, client: c_int, viewangles: &vec3_t) -> ComResult<()> {
        unsafe {
            bl!(EA_View, client, r(viewangles));
            Ok(())
        }
    }

    fn EA_GetInput(&self, client: c_int, thinktime: f32, input: &mut bot_input_t) -> ComResult<()> {
        unsafe {
            bl!(EA_GetInput, client, thinktime, m(input));
            Ok(())
        }
    }

    fn EA_ResetInput(&self, client: c_int) -> ComResult<()> {
        unsafe {
            bl!(EA_ResetInput, client);
            Ok(())
        }
    }

    fn BotLoadCharacter(&self, charfile: &CStr, skill: f32) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotLoadCharacter, s(charfile), skill)) }
    }

    fn BotFreeCharacter(&self, character: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotFreeCharacter, character);
            Ok(())
        }
    }

    fn Characteristic_BInteger(&self, character: c_int, index: c_int, min: c_int, max: c_int) -> ComResult<c_int> {
        unsafe { Ok(bl!(Characteristic_BInteger, character, index, min, max)) }
    }

    fn Characteristic_String(&self, character: c_int, index: c_int, buf: &mut [c_char]) -> ComResult<()> {
        unsafe {
            bl!(Characteristic_String, character, index, slm(buf), n(buf));
            Ok(())
        }
    }

    fn BotAllocChatState(&self) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotAllocChatState)) }
    }

    fn BotFreeChatState(&self, handle: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotFreeChatState, handle);
            Ok(())
        }
    }

    fn BotQueueConsoleMessage(&self, chatstate: c_int, type_: c_int, message: &CStr) -> ComResult<()> {
        unsafe {
            bl!(BotQueueConsoleMessage, chatstate, type_, s(message));
            Ok(())
        }
    }

    fn BotRemoveConsoleMessage(&self, chatstate: c_int, handle: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotRemoveConsoleMessage, chatstate, handle);
            Ok(())
        }
    }

    fn BotNextConsoleMessage(&self, chatstate: c_int, cm: &mut bot_consolemessage_t) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotNextConsoleMessage, chatstate, m(cm))) }
    }

    fn BotNumConsoleMessages(&self, chatstate: c_int) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotNumConsoleMessages, chatstate)) }
    }

    fn BotInitialChat(
        &self,
        chatstate: c_int,
        type_: &CStr,
        mcontext: c_int,
        vars: [Option<&CStr>; 8],
    ) -> ComResult<()> {
        let v = vars.map(os);
        unsafe { bl!(BotInitialChat, chatstate, s(type_), mcontext, v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]) };
        Ok(())
    }

    fn BotNumInitialChats(&self, chatstate: c_int, type_: &CStr) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotNumInitialChats, chatstate, s(type_))) }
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
            let v = vars.map(os);
            Ok(unsafe {
                bl!(
                    BotReplyChat,
                    chatstate,
                    s(message),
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
        unsafe {
            bl!(BotEnterChat, chatstate, client, sendto);
            Ok(())
        }
    }

    fn BotGetChatMessage(&self, chatstate: c_int, buf: &mut [c_char]) -> ComResult<()> {
        unsafe {
            bl!(BotGetChatMessage, chatstate, slm(buf), n(buf));
            Ok(())
        }
    }

    fn BotFindMatch(&self, str_: &CStr, match_: &mut bot_match_t, context: c_ulong) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotFindMatch, s(str_), m(match_), context)) }
    }

    fn BotMatchVariable(&self, match_: &mut bot_match_t, variable: c_int, buf: &mut [c_char]) -> ComResult<()> {
        unsafe {
            bl!(BotMatchVariable, m(match_), variable, slm(buf), n(buf));
            Ok(())
        }
    }

    fn UnifyWhiteSpaces(&self, string: *mut c_char) -> ComResult<()> {
        // SAFETY: the game module's string, as the C passed it
        unsafe { bl!(UnifyWhiteSpaces, string) };
        Ok(())
    }

    fn BotLoadChatFile(&self, chatstate: c_int, chatfile: &CStr, chatname: &CStr) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotLoadChatFile, chatstate, s(chatfile), s(chatname))) }
    }

    fn BotSetChatGender(&self, chatstate: c_int, gender: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotSetChatGender, chatstate, gender);
            Ok(())
        }
    }

    fn BotSetChatName(&self, chatstate: c_int, name: &CStr, client: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotSetChatName, chatstate, s(name), client);
            Ok(())
        }
    }

    fn BotResetGoalState(&self, goalstate: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotResetGoalState, goalstate);
            Ok(())
        }
    }

    fn BotResetAvoidGoals(&self, goalstate: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotResetAvoidGoals, goalstate);
            Ok(())
        }
    }

    fn BotRemoveFromAvoidGoals(&self, goalstate: c_int, number: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotRemoveFromAvoidGoals, goalstate, number);
            Ok(())
        }
    }

    fn BotPushGoal(&self, goalstate: c_int, goal: &bot_goal_t) -> ComResult<()> {
        unsafe {
            bl!(BotPushGoal, goalstate, r(goal));
            Ok(())
        }
    }

    fn BotPopGoal(&self, goalstate: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotPopGoal, goalstate);
            Ok(())
        }
    }

    fn BotEmptyGoalStack(&self, goalstate: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotEmptyGoalStack, goalstate);
            Ok(())
        }
    }

    fn BotDumpAvoidGoals(&self, goalstate: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotDumpAvoidGoals, goalstate);
            Ok(())
        }
    }

    fn BotDumpGoalStack(&self, goalstate: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotDumpGoalStack, goalstate);
            Ok(())
        }
    }

    fn BotGoalName(&self, number: c_int, name: &mut [c_char]) -> ComResult<()> {
        unsafe {
            bl!(BotGoalName, number, slm(name), n(name));
            Ok(())
        }
    }

    fn BotGetTopGoal(&self, goalstate: c_int, goal: &mut bot_goal_t) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotGetTopGoal, goalstate, m(goal))) }
    }

    fn BotGetSecondGoal(&self, goalstate: c_int, goal: &mut bot_goal_t) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotGetSecondGoal, goalstate, m(goal))) }
    }

    fn BotChooseLTGItem(
        &self,
        goalstate: c_int,
        origin: &vec3_t,
        inventory: &[c_int],
        travelflags: c_int,
    ) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotChooseLTGItem, goalstate, r(origin), sl(inventory), travelflags)) }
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
        unsafe { Ok(bl!(BotChooseNBGItem, goalstate, r(origin), sl(inventory), travelflags, or(ltg), maxtime)) }
    }

    fn BotTouchingGoal(&self, origin: &vec3_t, goal: &bot_goal_t) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotTouchingGoal, r(origin), r(goal))) }
    }

    fn BotItemGoalInVisButNotVisible(
        &self,
        viewer: c_int,
        eye: &vec3_t,
        viewangles: &vec3_t,
        goal: &bot_goal_t,
    ) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotItemGoalInVisButNotVisible, viewer, r(eye), r(viewangles), r(goal))) }
    }

    fn BotGetLevelItemGoal(&self, index: c_int, classname: &CStr, goal: &mut bot_goal_t) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotGetLevelItemGoal, index, s(classname), m(goal))) }
    }

    fn BotGetNextCampSpotGoal(&self, num: c_int, goal: &mut bot_goal_t) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotGetNextCampSpotGoal, num, m(goal))) }
    }

    fn BotSetAvoidGoalTime(&self, goalstate: c_int, number: c_int, avoidtime: f32) -> ComResult<()> {
        unsafe {
            bl!(BotSetAvoidGoalTime, goalstate, number, avoidtime);
            Ok(())
        }
    }

    fn BotUpdateEntityItems(&self) -> ComResult<()> {
        unsafe {
            bl!(BotUpdateEntityItems);
            Ok(())
        }
    }

    fn BotLoadItemWeights(&self, goalstate: c_int, filename: &CStr) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotLoadItemWeights, goalstate, s(filename))) }
    }

    fn BotInterbreedGoalFuzzyLogic(&self, parent1: c_int, parent2: c_int, child: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotInterbreedGoalFuzzyLogic, parent1, parent2, child);
            Ok(())
        }
    }

    fn BotSaveGoalFuzzyLogic(&self, goalstate: c_int, filename: &CStr) -> ComResult<()> {
        unsafe {
            bl!(BotSaveGoalFuzzyLogic, goalstate, s(filename));
            Ok(())
        }
    }

    fn BotMutateGoalFuzzyLogic(&self, goalstate: c_int, range: f32) -> ComResult<()> {
        unsafe {
            bl!(BotMutateGoalFuzzyLogic, goalstate, range);
            Ok(())
        }
    }

    fn BotAllocGoalState(&self, state: c_int) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotAllocGoalState, state)) }
    }

    fn BotFreeGoalState(&self, handle: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotFreeGoalState, handle);
            Ok(())
        }
    }

    fn BotResetMoveState(&self, movestate: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotResetMoveState, movestate);
            Ok(())
        }
    }

    fn BotAddAvoidSpot(&self, movestate: c_int, origin: &vec3_t, radius: f32, type_: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotAddAvoidSpot, movestate, r(origin), radius, type_);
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
        unsafe {
            bl!(BotMoveToGoal, m(result), movestate, r(goal), travelflags);
            Ok(())
        }
    }

    fn BotMoveInDirection(&self, movestate: c_int, dir: &vec3_t, speed: f32, type_: c_int) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotMoveInDirection, movestate, r(dir), speed, type_)) }
    }

    fn BotResetAvoidReach(&self, movestate: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotResetAvoidReach, movestate);
            Ok(())
        }
    }

    fn BotResetLastAvoidReach(&self, movestate: c_int) -> ComResult<()> {
        unsafe {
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
        unsafe { Ok(bl!(BotMovementViewTarget, movestate, r(goal), travelflags, lookahead, m(target))) }
    }

    fn BotPredictVisiblePosition(
        &self,
        origin: &vec3_t,
        areanum: c_int,
        goal: &bot_goal_t,
        travelflags: c_int,
        target: &mut vec3_t,
    ) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotPredictVisiblePosition, r(origin), areanum, r(goal), travelflags, m(target))) }
    }

    fn BotAllocMoveState(&self) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotAllocMoveState)) }
    }

    fn BotFreeMoveState(&self, handle: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotFreeMoveState, handle);
            Ok(())
        }
    }

    fn BotInitMoveState(&self, handle: c_int, initmove: &bot_initmove_t) -> ComResult<()> {
        unsafe {
            bl!(BotInitMoveState, handle, r(initmove));
            Ok(())
        }
    }

    fn BotChooseBestFightWeapon(&self, weaponstate: c_int, inventory: &[c_int]) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotChooseBestFightWeapon, weaponstate, sl(inventory))) }
    }

    fn BotGetWeaponInfo(&self, weaponstate: c_int, weapon: c_int, weaponinfo: &mut weaponinfo_t) -> ComResult<()> {
        unsafe {
            bl!(BotGetWeaponInfo, weaponstate, weapon, m(weaponinfo));
            Ok(())
        }
    }

    fn BotLoadWeaponWeights(&self, weaponstate: c_int, filename: &CStr) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotLoadWeaponWeights, weaponstate, s(filename))) }
    }

    fn BotAllocWeaponState(&self) -> ComResult<c_int> {
        unsafe { Ok(bl!(BotAllocWeaponState)) }
    }

    fn BotFreeWeaponState(&self, weaponstate: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotFreeWeaponState, weaponstate);
            Ok(())
        }
    }

    fn BotResetWeaponState(&self, weaponstate: c_int) -> ComResult<()> {
        unsafe {
            bl!(BotResetWeaponState, weaponstate);
            Ok(())
        }
    }
}
