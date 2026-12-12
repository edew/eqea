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

use q3core::cstr_raw::{bytes, with_bytes_mut};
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
    ($f:ident $(, $a:expr)* $(,)?) => {{
        let on = qcommon::common::Com_StateTraceOn();
        let mut line = String::new();
        if on {
            line = format!("bot {}", stringify!($f));
            $(line += &format!(" {}", qcommon::common::Com_StateArg(&&$a));)*
        }
        let r = botlib().$f($($a),*);
        if on {
            line += &format!(" -> {}", qcommon::common::Com_StateArg(&r));
            qcommon::common::Com_StateTrace(&line);
        }
        r
    }};
}

pub(crate) use bl;

/// EXEC_NOW of cmd.c
const EXEC_NOW: c_int = 0;

impl GameImports for ServerImports {
    fn trap_Printf(&self, fmt: &CStr) -> ComResult<()> {
        com_printf!(c"%s", fmt);
        Ok(())
    }
    fn trap_Error(&self, fmt: &CStr) -> ComResult<()> {
        com_err!(ERR_DROP as c_int, c"%s", fmt)
    }
    fn trap_Milliseconds(&self) -> ComResult<c_int> {
        Ok(Sys_Milliseconds())
    }
    fn trap_Argc(&self) -> ComResult<c_int> {
        Ok(Cmd_Argc())
    }
    fn trap_Argv(&self, n_: c_int, buffer: &mut [c_char]) -> ComResult<()> {
        Cmd_ArgvBuffer(n_, buffer);
        Ok(())
    }
    fn trap_FS_FOpenFile(&self, qpath: &CStr, f: &mut fileHandle_t, mode: fsMode_t) -> ComResult<c_int> {
        let (len, handle) = FS_FOpenFileByMode(qpath, mode)?;
        *f = handle;
        Ok(len)
    }
    fn trap_FS_Read(&self, buffer: &mut [c_char], f: fileHandle_t) -> ComResult<()> {
        with_bytes_mut(buffer, |b| FS_Read(b, f))?;
        Ok(())
    }
    fn trap_FS_Write(&self, buffer: &[c_char], f: fileHandle_t) -> ComResult<()> {
        FS_Write(&bytes(buffer), f)?;
        Ok(())
    }
    fn trap_FS_FCloseFile(&self, f: fileHandle_t) -> ComResult<()> {
        FS_FCloseFile(f)
    }
    fn trap_FS_GetFileList(&self, path: &CStr, extension: &CStr, listbuf: &mut [c_char]) -> ComResult<c_int> {
        FS_GetFileList(path, extension, listbuf)
    }
    fn trap_SendConsoleCommand(&self, exec_when: c_int, text: &CStr) -> ComResult<()> {
        if exec_when == EXEC_NOW {
            // the commands run the server's own handlers
            park(&mut enter(), || Cbuf_ExecuteText(exec_when, text))
        } else {
            Cbuf_ExecuteText(exec_when, text)
        }
    }
    fn trap_Cvar_Register(&self, cvar: Option<&mut vmCvar_t>, var_name: &CStr, value: &CStr, flags: c_int) -> ComResult<()> {
        Cvar_Register(cvar, var_name, value, flags)
    }
    fn trap_Cvar_Update(&self, cvar: &mut vmCvar_t) -> ComResult<()> {
        Cvar_Update(cvar)
    }
    fn trap_Cvar_Set(&self, var_name: &CStr, value: &CStr) -> ComResult<()> {
        Cvar_Set(var_name, value)
    }
    fn trap_Cvar_VariableIntegerValue(&self, var_name: &CStr) -> ComResult<c_int> {
        Ok(Cvar_VariableIntegerValue(var_name))
    }
    fn trap_Cvar_VariableStringBuffer(&self, var_name: &CStr, buffer: &mut [c_char]) -> ComResult<()> {
        Cvar_VariableStringBuffer(var_name, buffer);
        Ok(())
    }
    fn trap_LocateGameData(&self, numGEntities: c_int) -> ComResult<()> {
        SV_LocateGameData(&mut enter(), GameMem::native(), numGEntities, GameMem::native());
        Ok(())
    }
    fn trap_DropClient(&self, clientNum: c_int, reason: &CStr) -> ComResult<()> {
        SV_GameDropClient(&mut enter(), clientNum, reason)
    }
    fn trap_SendServerCommand(&self, clientNum: c_int, text: &CStr) -> ComResult<()> {
        SV_GameSendServerCommand(&mut enter(), clientNum, text)
    }
    fn trap_SetConfigstring(&self, num: c_int, string: Option<&CStr>) -> ComResult<()> {
        SV_SetConfigstring(&mut enter(), num, string.unwrap_or_default())
    }
    fn trap_GetConfigstring(&self, num: c_int, buffer: &mut [c_char]) -> ComResult<()> {
        SV_GetConfigstring(&enter(), num, buffer)
    }
    fn trap_GetUserinfo(&self, num: c_int, buffer: &mut [c_char]) -> ComResult<()> {
        SV_GetUserinfo(&enter(), num, buffer)
    }
    fn trap_SetUserinfo(&self, num: c_int, buffer: &CStr) -> ComResult<()> {
        SV_SetUserinfo(&mut enter(), num, buffer)
    }
    fn trap_GetServerinfo(&self, buffer: &mut [c_char]) -> ComResult<()> {
        SV_GetServerinfo(buffer)
    }
    fn trap_SetBrushModel(&self, ent: &mut sharedEntity_t, name: Option<&CStr>) -> ComResult<()> {
        let Some(name) = name else {
            return com_err!(ERR_DROP as c_int, c"SV_SetBrushModel: NULL");
        };
        SV_SetBrushModel(&mut enter(), ent, name)
    }
    fn trap_Trace(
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
    fn trap_PointContents(&self, point: &vec3_t, passEntityNum: c_int) -> ComResult<c_int> {
        SV_PointContents(&enter(), point, passEntityNum)
    }
    fn trap_InPVS(&self, p1: &vec3_t, p2: &vec3_t) -> ComResult<bool> {
        Ok(SV_inPVS(p1, p2)? != 0)
    }
    fn trap_AdjustAreaPortalState(&self, ent: &sharedEntity_t, open: bool) -> ComResult<()> {
        SV_AdjustAreaPortalState(&enter(), ent, open as c_int)
    }
    fn trap_LinkEntity(&self, ent: &mut sharedEntity_t) -> ComResult<()> {
        SV_LinkEntity(&mut enter(), ent)
    }
    fn trap_UnlinkEntity(&self, ent: &mut sharedEntity_t) -> ComResult<()> {
        SV_UnlinkEntity(&mut enter(), ent)
    }
    fn trap_EntitiesInBox(&self, mins: &vec3_t, maxs: &vec3_t, list: &mut [c_int]) -> ComResult<c_int> {
        Ok(SV_AreaEntities(&enter(), mins, maxs, list))
    }
    fn trap_EntityContact(&self, mins: &vec3_t, maxs: &vec3_t, ent: &sharedEntity_t) -> ComResult<bool> {
        Ok(SV_EntityContact(mins, maxs, ent, 0)? != 0)
    }
    fn trap_BotAllocateClient(&self) -> ComResult<c_int> {
        Ok(SV_BotAllocateClient(&mut enter()))
    }
    fn trap_GetUsercmd(&self, clientNum: c_int) -> ComResult<usercmd_t> {
        SV_GetUsercmd(&enter(), clientNum)
    }
    fn trap_GetEntityToken(&self, buffer: &mut [c_char]) -> ComResult<bool> {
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
    fn trap_SnapVector(&self, v: &mut vec3_t) -> ComResult<()> {
        Sys_SnapVector(v);
        Ok(())
    }
    fn trap_BotLibSetup(&self) -> ComResult<c_int> {
        Ok(SV_BotLibSetup())
    }
    fn trap_BotLibShutdown(&self) -> ComResult<c_int> {
        Ok(SV_BotLibShutdown())
    }
    fn trap_BotGetSnapshotEntity(&self, clientNum: c_int, sequence: c_int) -> ComResult<c_int> {
        Ok(SV_BotGetSnapshotEntity(&enter(), clientNum, sequence))
    }
    fn trap_BotGetServerCommand(&self, clientNum: c_int, message: &mut [c_char]) -> ComResult<c_int> {
        Ok(SV_BotGetConsoleMessage(&mut enter(), clientNum, message))
    }
    fn trap_BotUserCommand(&self, clientNum: c_int, ucmd: &usercmd_t) -> ComResult<()> {
        if clientNum >= 0 && clientNum < sv_maxclients.get().integer() {
            SV_ClientThink(&mut enter(), clientNum as usize, ucmd)?;
        }
        Ok(())
    }
    fn trap_BotInitialChat(&self, chatstate: c_int, type_: &CStr, mcontext: c_int, v: [Option<&CStr>; 8]) -> ComResult<()> {
        bl!(BotInitialChat, chatstate, type_, mcontext, v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]);
        Ok(())
    }
    fn trap_BotReplyChat(
        &self,
        chatstate: c_int,
        message: &CStr,
        mcontext: c_int,
        vcontext: c_int,
        v: [Option<&CStr>; 8],
    ) -> ComResult<c_int> {
        Ok(bl!(BotReplyChat, chatstate, message, mcontext, vcontext, v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]))
    }

    // the botlib's calls, from the table
    q3shared::game_imports! { q3shared::gen_bot_imports; bot = bl; }
}
