//! The cgame module's system calls (cg_public.h's cgameImport_t) as one
//! table: see [`crate::imports`] for how to read it. The client implements
//! the trait ([`CgameImports`]) and decodes a QVM's calls into it; the
//! cgame module's `trap_` functions call it. The second list is empty:
//! every call a QVM makes that is not here (C library and math traps,
//! G_R_ADDPOLYSTOSCENE ...) is the client's own `cgame_other_calls`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

/// Hands the table of the cgame module's imports to the macro `$gen`, after
/// the tokens `$($pre)*` (the generator's own arguments).
#[macro_export]
macro_rules! cgame_imports {
    ($gen:path ; $($pre:tt)*) => {
        $gen! { $($pre)*
            [
                CG_PRINT => trap_Print(text: str @1);
                CG_ERROR => trap_Error(text: str @1);
                CG_MILLISECONDS => trap_Milliseconds() -> int;
                CG_CVAR_REGISTER => trap_Cvar_Register(
                    vmCvar: oio(vmCvar_t) @1, varName: str @2, defaultValue: str @3, flags: int @4);
                CG_CVAR_UPDATE => trap_Cvar_Update(vmCvar: io(vmCvar_t) @1);
                CG_CVAR_SET => trap_Cvar_Set(var_name: str @1, value: str @2);
                CG_CVAR_VARIABLESTRINGBUFFER => trap_Cvar_VariableStringBuffer(var_name: str @1, buffer: cbuf @2 / 3);
                CG_ARGC => trap_Argc() -> int;
                CG_ARGV => trap_Argv(n: int @1, buffer: cbuf @2 / 3);
                CG_ARGS => trap_Args(buffer: cbuf @1 / 2);
                /// `f` None asks only for the length (the C's NULL).
                CG_FS_FOPENFILE => trap_FS_FOpenFile(qpath: str @1, f: oint @2, mode: num(fsMode_t) @3) -> int [qvm(fopen_file)];
                CG_FS_READ => trap_FS_Read(buffer: cblk @1 / 2, f: num(fileHandle_t) @3);
                CG_FS_WRITE => trap_FS_Write(buffer: cin @1 / 2, f: num(fileHandle_t) @3);
                CG_FS_FCLOSEFILE => trap_FS_FCloseFile(f: num(fileHandle_t) @1);
                CG_FS_SEEK => trap_FS_Seek(f: num(fileHandle_t) @1, offset: num(c_long) @2, origin: int @3) -> int;
                CG_SENDCONSOLECOMMAND => trap_SendConsoleCommand(text: str @1);
                CG_ADDCOMMAND => trap_AddCommand(cmdName: str @1);
                CG_REMOVECOMMAND => trap_RemoveCommand(cmdName: str @1);
                CG_SENDCLIENTCOMMAND => trap_SendClientCommand(text: str @1);
                CG_UPDATESCREEN => trap_UpdateScreen();
                CG_CM_LOADMAP => trap_CM_LoadMap(mapname: str @1);
                CG_CM_NUMINLINEMODELS => trap_CM_NumInlineModels() -> int;
                CG_CM_INLINEMODEL => trap_CM_InlineModel(index: int @1) -> num(clipHandle_t);
                CG_CM_TEMPBOXMODEL => trap_CM_TempBoxModel(mins: v3 @1, maxs: v3 @2) -> num(clipHandle_t);
                CG_CM_TEMPCAPSULEMODEL => trap_CM_TempCapsuleModel(mins: v3 @1, maxs: v3 @2) -> num(clipHandle_t);
                CG_CM_POINTCONTENTS => trap_CM_PointContents(p: v3 @1, model: num(clipHandle_t) @2) -> int;
                CG_CM_TRANSFORMEDPOINTCONTENTS => trap_CM_TransformedPointContents(
                    p: v3 @1, model: num(clipHandle_t) @2, origin: v3 @3, angles: v3 @4) -> int;
                /// `mins`/`maxs` None is the C's NULL (a point trace).
                CG_CM_BOXTRACE => trap_CM_BoxTrace(
                    results: io(trace_t) @1, start: v3 @2, end: v3 @3, mins: ov3 @4, maxs: ov3 @5,
                    model: num(clipHandle_t) @6, brushmask: int @7);
                CG_CM_CAPSULETRACE => trap_CM_CapsuleTrace(
                    results: io(trace_t) @1, start: v3 @2, end: v3 @3, mins: ov3 @4, maxs: ov3 @5,
                    model: num(clipHandle_t) @6, brushmask: int @7);
                CG_CM_TRANSFORMEDBOXTRACE => trap_CM_TransformedBoxTrace(
                    results: io(trace_t) @1, start: v3 @2, end: v3 @3, mins: ov3 @4, maxs: ov3 @5,
                    model: num(clipHandle_t) @6, brushmask: int @7, origin: v3 @8, angles: v3 @9);
                CG_CM_TRANSFORMEDCAPSULETRACE => trap_CM_TransformedCapsuleTrace(
                    results: io(trace_t) @1, start: v3 @2, end: v3 @3, mins: ov3 @4, maxs: ov3 @5,
                    model: num(clipHandle_t) @6, brushmask: int @7, origin: v3 @8, angles: v3 @9);
                /// numPoints, maxPoints and maxFragments are the slices' lengths.
                CG_CM_MARKFRAGMENTS => trap_CM_MarkFragments(
                    points: sts(vec3_t) @2 / 1, projection: v3 @3, pointBuffer: ios(vec3_t) @5 / 4,
                    fragmentBuffer: ios(markFragment_t) @7 / 6) -> int [qvm(mark_fragments)];
                /// `origin` None is the C's NULL (the entity's own origin).
                CG_S_STARTSOUND => trap_S_StartSound(
                    origin: ov3 @1, entityNum: int @2, entchannel: int @3, sfx: num(sfxHandle_t) @4);
                CG_S_STARTLOCALSOUND => trap_S_StartLocalSound(sfx: num(sfxHandle_t) @1, channelNum: int @2);
                CG_S_CLEARLOOPINGSOUNDS => trap_S_ClearLoopingSounds(killall: flag @1);
                CG_S_ADDLOOPINGSOUND => trap_S_AddLoopingSound(
                    entityNum: int @1, origin: v3 @2, velocity: v3 @3, sfx: num(sfxHandle_t) @4);
                CG_S_ADDREALLOOPINGSOUND => trap_S_AddRealLoopingSound(
                    entityNum: int @1, origin: v3 @2, velocity: v3 @3, sfx: num(sfxHandle_t) @4);
                CG_S_STOPLOOPINGSOUND => trap_S_StopLoopingSound(entityNum: int @1);
                CG_S_UPDATEENTITYPOSITION => trap_S_UpdateEntityPosition(entityNum: int @1, origin: v3 @2);
                CG_S_RESPATIALIZE => trap_S_Respatialize(entityNum: int @1, origin: v3 @2, axis: axis @3, inwater: int @4);
                CG_S_REGISTERSOUND => trap_S_RegisterSound(sample: str @1, compressed: flag @2) -> num(sfxHandle_t);
                CG_S_STARTBACKGROUNDTRACK => trap_S_StartBackgroundTrack(intro: str @1, loop_: str @2);
                CG_R_LOADWORLDMAP => trap_R_LoadWorldMap(mapname: str @1);
                CG_R_REGISTERMODEL => trap_R_RegisterModel(name: str @1) -> num(qhandle_t);
                CG_R_REGISTERSKIN => trap_R_RegisterSkin(name: str @1) -> num(qhandle_t);
                CG_R_REGISTERSHADER => trap_R_RegisterShader(name: str @1) -> num(qhandle_t);
                CG_R_REGISTERSHADERNOMIP => trap_R_RegisterShaderNoMip(name: str @1) -> num(qhandle_t);
                CG_R_REGISTERFONT => trap_R_RegisterFont(fontName: str @1, pointSize: int @2, font: io(fontInfo_t) @3);
                CG_R_CLEARSCENE => trap_R_ClearScene();
                CG_R_ADDREFENTITYTOSCENE => trap_R_AddRefEntityToScene(re: st(refEntity_t) @1);
                /// numVerts is the slice's length.
                CG_R_ADDPOLYTOSCENE => trap_R_AddPolyToScene(hShader: num(qhandle_t) @1, verts: sts(polyVert_t) @3 / 2);
                CG_R_ADDLIGHTTOSCENE => trap_R_AddLightToScene(
                    org: v3 @1, intensity: flo @2, r: flo @3, g: flo @4, b: flo @5);
                CG_R_ADDADDITIVELIGHTTOSCENE => trap_R_AddAdditiveLightToScene(
                    org: v3 @1, intensity: flo @2, r: flo @3, g: flo @4, b: flo @5);
                CG_R_RENDERSCENE => trap_R_RenderScene(fd: st(refdef_t) @1);
                /// `rgba` None is the C's NULL (back to white).
                CG_R_SETCOLOR => trap_R_SetColor(rgba: v4o @1);
                CG_R_DRAWSTRETCHPIC => trap_R_DrawStretchPic(
                    x: flo @1, y: flo @2, w: flo @3, h: flo @4, s1: flo @5, t1: flo @6, s2: flo @7, t2: flo @8,
                    hShader: num(qhandle_t) @9);
                CG_R_MODELBOUNDS => trap_R_ModelBounds(model: num(clipHandle_t) @1, mins: v3io @2, maxs: v3io @3);
                CG_R_LERPTAG => trap_R_LerpTag(
                    tag: io(orientation_t) @1, mod_: num(clipHandle_t) @2, startFrame: int @3, endFrame: int @4,
                    frac: flo @5, tagName: str @6) -> int;
                CG_R_REMAP_SHADER => trap_R_RemapShader(oldShader: str @1, newShader: str @2, timeOffset: str @3) [qvm(remap_shader)];
                CG_GETGLCONFIG => trap_GetGlconfig(glconfig: io(glconfig_t) @1);
                CG_GETGAMESTATE => trap_GetGameState(gamestate: io(gameState_t) @1);
                CG_GETCURRENTSNAPSHOTNUMBER => trap_GetCurrentSnapshotNumber(snapshotNumber: iint @1, serverTime: iint @2);
                CG_GETSNAPSHOT => trap_GetSnapshot(snapshotNumber: int @1, snapshot: iok(snapshot_t) @2) -> bool;
                CG_GETSERVERCOMMAND => trap_GetServerCommand(serverCommandNumber: int @1) -> bool;
                CG_GETCURRENTCMDNUMBER => trap_GetCurrentCmdNumber() -> int;
                CG_GETUSERCMD => trap_GetUserCmd(cmdNumber: int @1, ucmd: iok(usercmd_t) @2) -> bool;
                CG_SETUSERCMDVALUE => trap_SetUserCmdValue(stateValue: int @1, sensitivityScale: flo @2);
                CG_MEMORY_REMAINING => trap_MemoryRemaining() -> int;
                CG_KEY_ISDOWN => trap_Key_IsDown(keynum: int @1) -> bool;
                CG_KEY_GETCATCHER => trap_Key_GetCatcher() -> int;
                CG_KEY_SETCATCHER => trap_Key_SetCatcher(catcher: int @1);
                CG_KEY_GETKEY => trap_Key_GetKey(binding: str @1) -> int;
                CG_PC_ADD_GLOBAL_DEFINE => trap_PC_AddGlobalDefine(define: str @1) -> int;
                CG_PC_LOAD_SOURCE => trap_PC_LoadSource(filename: str @1) -> int;
                CG_PC_FREE_SOURCE => trap_PC_FreeSource(handle: int @1) -> int;
                CG_PC_READ_TOKEN => trap_PC_ReadToken(handle: int @1, pc_token: io(pc_token_t) @2) -> int;
                /// `filename` takes up to MAX_QPATH chars.
                CG_PC_SOURCE_FILE_AND_LINE => trap_PC_SourceFileAndLine(
                    handle: int @1, filename: cbuf @2 / 3, line: iint @3) -> int [qvm(pc_source_file_and_line)];
                CG_S_STOPBACKGROUNDTRACK => trap_S_StopBackgroundTrack();
                CG_REAL_TIME => trap_RealTime(qtime: io(qtime_t) @1) -> int;
                CG_SNAPVECTOR => trap_SnapVector(v: v3io @1);
                CG_CIN_PLAYCINEMATIC => trap_CIN_PlayCinematic(
                    arg0: str @1, xpos: int @2, ypos: int @3, width: int @4, height: int @5, bits: int @6) -> int;
                CG_CIN_STOPCINEMATIC => trap_CIN_StopCinematic(handle: int @1) -> num(e_status);
                CG_CIN_RUNCINEMATIC => trap_CIN_RunCinematic(handle: int @1) -> num(e_status);
                CG_CIN_DRAWCINEMATIC => trap_CIN_DrawCinematic(handle: int @1);
                CG_CIN_SETEXTENTS => trap_CIN_SetExtents(handle: int @1, x: int @2, y: int @3, w: int @4, h: int @5);
                CG_GET_ENTITY_TOKEN => trap_GetEntityToken(buffer: cbuf @1 / 2) -> bool;
                CG_R_INPVS => trap_R_inPVS(p1: v3 @1, p2: v3 @2) -> bool;
            ]
            [
            ]
        }
    };
}
