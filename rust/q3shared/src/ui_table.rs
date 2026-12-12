//! The ui module's system calls (ui_public.h's uiImport_t) as one table:
//! see [`crate::imports`] for how to read it. The client implements the
//! trait ([`UiImports`]) and decodes a QVM's calls into it; the ui
//! module's `trap_` functions call it (q3_ui's and Team Arena's: the
//! trait is the union of what either calls). A QVM call that is not here
//! (UI_CVAR_CREATE, the C library and math traps) is the client's own
//! `ui_other_calls`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

/// Hands the table of the ui module's imports to the macro `$gen`, after
/// the tokens `$($pre)*` (the generator's own arguments).
#[macro_export]
macro_rules! ui_imports {
    ($gen:path ; $($pre:tt)*) => {
        $gen! { $($pre)*
            [
                UI_PRINT => trap_Print(string: str @1);
                UI_ERROR => trap_Error(string: str @1);
                UI_MILLISECONDS => trap_Milliseconds() -> int;
                /// The C passes NULL for a cvar it only creates.
                UI_CVAR_REGISTER => trap_Cvar_Register(
                    cvar: oio(vmCvar_t) @1, var_name: str @2, value: str @3, flags: int @4);
                UI_CVAR_UPDATE => trap_Cvar_Update(cvar: io(vmCvar_t) @1);
                UI_CVAR_SET => trap_Cvar_Set(var_name: str @1, value: str @2);
                UI_CVAR_VARIABLEVALUE => trap_Cvar_VariableValue(var_name: str @1) -> flo;
                UI_CVAR_VARIABLESTRINGBUFFER => trap_Cvar_VariableStringBuffer(var_name: str @1, buffer: cbuf @2 / 3);
                UI_CVAR_SETVALUE => trap_Cvar_SetValue(var_name: str @1, value: flo @2);
                UI_CVAR_RESET => trap_Cvar_Reset(name: str @1);
                UI_ARGC => trap_Argc() -> int;
                UI_ARGV => trap_Argv(n: int @1, buffer: cbuf @2 / 3);
                UI_CMD_EXECUTETEXT => trap_Cmd_ExecuteText(exec_when: int @1, text: str @2);
                /// With no handle (None) the engine only answers the file's length.
                UI_FS_FOPENFILE => trap_FS_FOpenFile(qpath: str @1, f: oint @2, mode: num(fsMode_t) @3) -> int [qvm(fopen_file)];
                UI_FS_READ => trap_FS_Read(buffer: bblk @1 / 2, f: num(fileHandle_t) @3);
                UI_FS_WRITE => trap_FS_Write(buffer: bin @1 / 2, f: num(fileHandle_t) @3);
                UI_FS_FCLOSEFILE => trap_FS_FCloseFile(f: num(fileHandle_t) @1);
                UI_FS_GETFILELIST => trap_FS_GetFileList(path: str @1, extension: str @2, listbuf: cbuf @3 / 4) -> int;
                UI_FS_SEEK => trap_FS_Seek(f: num(fileHandle_t) @1, offset: num(c_long) @2, origin: int @3) -> int;
                UI_R_REGISTERMODEL => trap_R_RegisterModel(name: str @1) -> num(qhandle_t);
                UI_R_REGISTERSKIN => trap_R_RegisterSkin(name: str @1) -> num(qhandle_t);
                UI_R_REGISTERFONT => trap_R_RegisterFont(fontName: str @1, pointSize: int @2, font: io(fontInfo_t) @3);
                UI_R_REGISTERSHADERNOMIP => trap_R_RegisterShaderNoMip(name: str @1) -> num(qhandle_t);
                // also the display context's clearScene
                UI_R_CLEARSCENE => trap_R_ClearScene();
                UI_R_ADDREFENTITYTOSCENE => trap_R_AddRefEntityToScene(re: st(refEntity_t) @1);
                UI_R_ADDPOLYTOSCENE => trap_R_AddPolyToScene(hShader: num(qhandle_t) @1, verts: sts(polyVert_t) @3 / 2);
                UI_R_ADDLIGHTTOSCENE => trap_R_AddLightToScene(
                    org: v3 @1, intensity: flo @2, r: flo @3, g: flo @4, b: flo @5);
                UI_R_RENDERSCENE => trap_R_RenderScene(fd: st(refdef_t) @1);
                /// None: white (NULL in the C)
                UI_R_SETCOLOR => trap_R_SetColor(rgba: v4o @1);
                // also the display context's drawStretchPic
                UI_R_DRAWSTRETCHPIC => trap_R_DrawStretchPic(
                    x: flo @1, y: flo @2, w: flo @3, h: flo @4, s1: flo @5, t1: flo @6, s2: flo @7, t2: flo @8,
                    hShader: num(qhandle_t) @9);
                UI_R_MODELBOUNDS => trap_R_ModelBounds(model: num(clipHandle_t) @1, mins: v3io @2, maxs: v3io @3);
                UI_UPDATESCREEN => trap_UpdateScreen();
                UI_CM_LERPTAG => trap_CM_LerpTag(
                    tag: io(orientation_t) @1, mod_: num(clipHandle_t) @2, startFrame: int @3, endFrame: int @4,
                    frac: flo @5, tagName: str @6) -> int;
                // also the display context's startLocalSound
                UI_S_STARTLOCALSOUND => trap_S_StartLocalSound(sfx: num(sfxHandle_t) @1, channelNum: int @2);
                UI_S_REGISTERSOUND => trap_S_RegisterSound(sample: str @1, compressed: flag @2) -> num(sfxHandle_t);
                UI_KEY_KEYNUMTOSTRINGBUF => trap_Key_KeynumToStringBuf(keynum: int @1, buf: cbuf @2 / 3);
                UI_KEY_GETBINDINGBUF => trap_Key_GetBindingBuf(keynum: int @1, buf: cbuf @2 / 3);
                UI_KEY_SETBINDING => trap_Key_SetBinding(keynum: int @1, binding: str @2);
                UI_KEY_ISDOWN => trap_Key_IsDown(keynum: int @1) -> bool;
                UI_KEY_GETOVERSTRIKEMODE => trap_Key_GetOverstrikeMode() -> bool;
                UI_KEY_SETOVERSTRIKEMODE => trap_Key_SetOverstrikeMode(state: flag @1);
                UI_KEY_CLEARSTATES => trap_Key_ClearStates();
                UI_KEY_GETCATCHER => trap_Key_GetCatcher() -> int;
                UI_KEY_SETCATCHER => trap_Key_SetCatcher(catcher: int @1);
                UI_GETCLIPBOARDDATA => trap_GetClipboardData(buf: cbuf @1 / 2);
                UI_GETCLIENTSTATE => trap_GetClientState(state: io(uiClientState_t) @1);
                UI_GETGLCONFIG => trap_GetGlconfig(glconfig: io(glconfig_t) @1);
                UI_GETCONFIGSTRING => trap_GetConfigString(index: int @1, buff: cbuf @2 / 3) -> int;
                UI_LAN_GETSERVERCOUNT => trap_LAN_GetServerCount(source: int @1) -> int;
                UI_LAN_GETSERVERADDRESSSTRING => trap_LAN_GetServerAddressString(
                    source: int @1, n: int @2, buf: cbuf @3 / 4);
                /// A NULL buffer does nothing
                UI_LAN_GETSERVERINFO => trap_LAN_GetServerInfo(source: int @1, n: int @2, buf: cbuf @3 / 4) [qvm(lan_get_server_info)];
                UI_LAN_GETSERVERPING => trap_LAN_GetServerPing(source: int @1, n: int @2) -> int;
                UI_LAN_GETPINGQUEUECOUNT => trap_LAN_GetPingQueueCount() -> int;
                /// None, None: the C's (NULL, NULL, 0), which resets the status queries.
                UI_LAN_SERVERSTATUS => trap_LAN_ServerStatus(serverAddress: ostr @1, serverStatus: obuf @2 / 3) -> int [qvm(lan_server_status)];
                UI_LAN_SAVECACHEDSERVERS => trap_LAN_SaveCachedServers();
                UI_LAN_LOADCACHEDSERVERS => trap_LAN_LoadCachedServers();
                UI_LAN_RESETPINGS => trap_LAN_ResetPings(n: int @1);
                UI_LAN_CLEARPING => trap_LAN_ClearPing(n: int @1);
                UI_LAN_GETPING => trap_LAN_GetPing(n: int @1, buf: cbuf @2 / 3, pingtime: iint @4);
                UI_LAN_GETPINGINFO => trap_LAN_GetPingInfo(n: int @1, buf: cbuf @2 / 3);
                UI_LAN_MARKSERVERVISIBLE => trap_LAN_MarkServerVisible(source: int @1, n: int @2, visible: flag @3);
                UI_LAN_SERVERISVISIBLE => trap_LAN_ServerIsVisible(source: int @1, n: int @2) -> int;
                UI_LAN_UPDATEVISIBLEPINGS => trap_LAN_UpdateVisiblePings(source: int @1) -> bool;
                UI_LAN_ADDSERVER => trap_LAN_AddServer(source: int @1, name: str @2, addr: str @3) -> int;
                UI_LAN_REMOVESERVER => trap_LAN_RemoveServer(source: int @1, addr: str @2);
                UI_LAN_COMPARESERVERS => trap_LAN_CompareServers(
                    source: int @1, sortKey: int @2, sortDir: int @3, s1: int @4, s2: int @5) -> int;
                UI_MEMORY_REMAINING => trap_MemoryRemaining() -> int;
                /// The key is 16 bytes in the module, whether or not it ends in a NUL
                UI_GET_CDKEY => trap_GetCDKey(buf: cbuf @1 / 2);
                UI_SET_CDKEY => trap_SetCDKey(buf: str @1) [qvm(set_cdkey)];
                UI_PC_ADD_GLOBAL_DEFINE => trap_PC_AddGlobalDefine(define: str @1) -> int;
                UI_PC_LOAD_SOURCE => trap_PC_LoadSource(filename: str @1) -> int;
                UI_PC_FREE_SOURCE => trap_PC_FreeSource(handle: int @1) -> int;
                UI_PC_READ_TOKEN => trap_PC_ReadToken(handle: int @1, pc_token: iok(pc_token_t) @2) -> int;
                /// `filename`: room for the engine's file name (the C's MAX_QPATH chars)
                UI_PC_SOURCE_FILE_AND_LINE => trap_PC_SourceFileAndLine(
                    handle: int @1, filename: cbuf @2 / 3, line: iint @3) -> int [qvm(pc_source_file_and_line)];
                // also the display context's stopBackgroundTrack
                UI_S_STOPBACKGROUNDTRACK => trap_S_StopBackgroundTrack();
                UI_S_STARTBACKGROUNDTRACK => trap_S_StartBackgroundTrack(intro: str @1, loop_: str @2);
                /// The module may pass NULL for the time
                UI_REAL_TIME => trap_RealTime(qtime: io(qtime_t) @1) -> int [qvm(real_time)];
                UI_CIN_PLAYCINEMATIC => trap_CIN_PlayCinematic(
                    arg0: str @1, xpos: int @2, ypos: int @3, width: int @4, height: int @5, bits: int @6) -> int;
                UI_CIN_STOPCINEMATIC => trap_CIN_StopCinematic(handle: int @1) -> num(e_status);
                UI_CIN_RUNCINEMATIC => trap_CIN_RunCinematic(handle: int @1) -> num(e_status);
                UI_CIN_DRAWCINEMATIC => trap_CIN_DrawCinematic(handle: int @1);
                UI_CIN_SETEXTENTS => trap_CIN_SetExtents(handle: int @1, x: int @2, y: int @3, w: int @4, h: int @5);
                UI_R_REMAP_SHADER => trap_R_RemapShader(oldShader: str @1, newShader: str @2, timeOffset: str @3);
                /// chksum None: NULL in the C (no checksum to check)
                UI_VERIFY_CDKEY => trap_VerifyCDKey(key: str @1, chksum: ostr @2) -> bool;
                UI_SET_PBCLSTATUS => trap_SetPbClStatus(status: int @1);
            ]
            [
            ]
        }
    };
}
