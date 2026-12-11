//! cl_cgame.c: client system interaction with the client game (cgame):
//! the snapshot, usercmd and gamestate queries the cgame makes, server
//! command and configstring handling, cgame load/unload, the cgame's
//! system call table, and the client's view of server time.
//!
//! Ported line for line. CL_CgameSystemCalls keeps the C's trap numbering
//! and argument handling: pointers through the calling Vm's accessors, floats as the int
//! bits in the low 32 bits of the intptr_t (VMF), float results returned
//! as their bits (FloatAsInt). sin, cos and atan2 compute in double, as
//! the C calls them, and narrow to float; floor, ceil and sqrt as the
//! compiled C does (see below).
//!
//! Found in the C (bounds the port stops at, or where it pins down what
//! the C leaves to the compiler):
//! - CL_GetUserCmd, CL_GetSnapshot and
//!   CL_GetServerCommand subtract the cgame's number from (or a buffer size
//!   from) a counter in signed int, which overflows for numbers near
//!   INT_MIN/INT_MAX. The port wraps, as gcc's x86-64 code does.
//! - The time arithmetic of CL_AdjustTimeDelta, CL_FirstSnapshot and
//!   CL_SetCGameTime (serverTime - realtime, abs() of the difference, the
//!   timedemo time) is signed int too: the port wraps likewise
//!   (abs(INT_MIN) stays INT_MIN).
//! - CL_GetServerCommand's "disconnect" with a reason passes
//!   va("Server Disconnected - %s", reason) to Com_Error as the format, so
//!   a '%' in the server's reason reads arguments that were never passed.
//!   The port passes it through "%s".
//! - CL_AdjustTimeDelta computes resetTime (100 with a local server) and
//!   never uses it: RESET_TIME is compared. Kept.
//! - CL_InitCGame converts Cvar_VariableValue("vm_cgame") (a float) to the
//!   vmInterpret_t enum (unsigned): negative or huge values are undefined;
//!   the port converts as x86-64 does (c_ftou).
//! - The trap pointers and lengths come from the module unchecked: the C
//!   masks the start of a bytecode module's pointer into its data segment,
//!   then reads or writes as many bytes as the call says, past the
//!   segment's end if the module asks (1.32's hole; ioq3 later checked).
//!   The port stops at the end (qcommon's Vm::arg_block, arg_ptr,
//!   arg_string, arg_count): a block (CG_MEMSET/MEMCPY/STRNCPY as ioq3, a negative
//!   size being a huge one; CG_FS_READ/WRITE; the polys and mark fragment
//!   points read), every struct or vector written (glconfig, gamestate,
//!   snapshot, usercmd, trace, font, tag, vmCvar_t ...) or a C string read
//!   that crosses it is ERR_DROP; a (buffer, size) output (CG_ARGV,
//!   CG_ARGS, CG_CVAR_VARIABLESTRINGBUFFER, CG_GET_ENTITY_TOKEN, the mark
//!   fragment buffers) is cut to what fits. A fixed-size input the engine
//!   only reads (a vector, refEntity_t, refdef_t, a color) that crosses it
//!   is ERR_DROP too (the C reads past the segment). A
//!   native module's pointers are unchecked, as in the C.
//! - The entity numbers of the CG_S_* traps go to snd_dma unchecked: see
//!   that module for where it stops.
//! - CG_R_REGISTERFONT has no `return`, so it falls through into
//!   CG_R_CLEARSCENE (re.ClearScene, then 0). Kept.
//! - The default case does `assert(0)` before its Com_Error: a debug build
//!   of the C aborts there. The port keeps only the Com_Error.
//! - The math traps: gcc -O2 narrows `FloatAsInt(floor(VMF(1)))` (and
//!   ceil, sqrt) to the float functions, floor and ceil inlined as SSE2
//!   (`|x| < 2^23 ? trunc then adjust : x`), which hands a NaN back with
//!   its bits untouched (a signalling NaN stays signalling) where the
//!   double functions would quiet it. sin, cos and atan2 stay double. The
//!   port computes as the compiled C does (floor_as_gcc, ceil_as_gcc,
//!   f32 sqrt).
//! - FloatAsInt type-puns through a pointer (an aliasing violation); the
//!   port takes the float's bits (q3shared's FloatAsInt).
//!
//! Departs from the C: CL_InitCGame does not call Com_TouchMemory (a read
//! of every hunk and zone page "to make sure everything is paged in", and
//! a print of how long that took), an optimisation for 1999's machines.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use crate::cl_main::{client, Client, CLIENT};
use q3shared::com_err;
use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, c_long, c_void};
use std::mem::size_of;

use crate::cl_cin::{CIN_DrawCinematic, CIN_PlayCinematic, CIN_RunCinematic, CIN_SetExtents, CIN_StopCinematic};
use crate::cl_console::{Con_ClearNotify, Con_Close, CON};
use crate::cl_keys::{Key_GetKey, Key_IsDown};
use crate::cl_main::{
    cl_activeAction, cl_freezeDemo, cl_showTimeDelta, cl_timeNudge, cl_timedemo, CL_AddReliableCommand,
    CL_ReadDemoMessage,
};
use crate::cl_parse::CL_SystemInfoChanged;
use crate::cl_scrn::SCR_UpdateScreen;
use crate::cl_ui::{Key_GetCatcher, Key_SetCatcher};
use crate::shared::*;
use crate::snd_dma::{
    S_AddLoopingSound, S_AddRealLoopingSound, S_ClearLoopingSounds, S_RegisterSound, S_Respatialize,
    S_StartBackgroundTrack, S_StartLocalSound, S_StartSound, S_StopBackgroundTrack, S_StopLoopingSound,
    S_UpdateEntityPosition,
};
use q3shared::modules::{ptr, CgameExports, CgameImports};
use qcommon::host::ModuleImports;
use qcommon::vm::{cgame_exports, vm_call, vm_call_native, vm_create, vm_free, SyscallArgs, Vm};
use std::ffi::CStr;

/*
====================
CL_GetGameState
====================
*/
pub unsafe fn CL_GetGameState(gs: *mut gameState_t) {
    get_game_state(CLIENT.get(), &mut *gs)
}

pub fn get_game_state(ctx: &mut Client, gs: &mut gameState_t) {
    *gs = ctx.cl.gameState;
}

/*
====================
CL_GetGlconfig
====================
*/
pub unsafe fn CL_GetGlconfig(glconfig: *mut glconfig_t) {
    get_glconfig(CLIENT.get(), &mut *glconfig)
}

pub fn get_glconfig(ctx: &mut Client, glconfig: &mut glconfig_t) {
    *glconfig = ctx.cls.glconfig;
}

/*
====================
CL_GetUserCmd
====================
*/
pub unsafe fn CL_GetUserCmd(cmdNumber: c_int, ucmd: *mut usercmd_t) -> ComResult<c_int> {
    // cmds[cmdNumber] is the last properly generated command

    // can't return anything that we haven't created yet
    if cmdNumber > client!().cl.cmdNumber {
        return com_err!(ERR_DROP as c_int, c!("CL_GetUserCmd: %i >= %i"), cmdNumber, client!().cl.cmdNumber);
    }

    // the usercmd has been overwritten in the wrapping
    // buffer because it is too far out of date
    if cmdNumber <= client!().cl.cmdNumber.wrapping_sub(CMD_BACKUP) {
        return Ok(QFALSE);
    }

    *ucmd = client!().cl.cmds[(cmdNumber & CMD_MASK) as usize];

    Ok(QTRUE)
}

pub unsafe fn CL_GetCurrentCmdNumber() -> c_int {
    get_current_cmd_number(CLIENT.get())
}

pub fn get_current_cmd_number(ctx: &mut Client) -> c_int {
    ctx.cl.cmdNumber
}

/*
====================
CL_GetCurrentSnapshotNumber
====================
*/
pub unsafe fn CL_GetCurrentSnapshotNumber(snapshotNumber: *mut c_int, serverTime: *mut c_int) {
    get_current_snapshot_number(CLIENT.get(), &mut *snapshotNumber, &mut *serverTime)
}

pub fn get_current_snapshot_number(ctx: &mut Client, snapshotNumber: &mut c_int, serverTime: &mut c_int) {
    *snapshotNumber = ctx.cl.snap.messageNum;
    *serverTime = ctx.cl.snap.serverTime;
}

/*
====================
CL_GetSnapshot
====================
*/
pub unsafe fn CL_GetSnapshot(snapshotNumber: c_int, snapshot: *mut snapshot_t) -> ComResult<c_int> {
    let clSnap: *mut clSnapshot_t;
    let mut count: c_int;

    if snapshotNumber > client!().cl.snap.messageNum {
        return com_err!(ERR_DROP as c_int, c!("CL_GetSnapshot: snapshotNumber > cl.snapshot.messageNum"));
    }

    // if the frame has fallen out of the circular buffer, we can't return it
    if client!().cl.snap.messageNum.wrapping_sub(snapshotNumber) >= PACKET_BACKUP {
        return Ok(QFALSE);
    }

    // if the frame is not valid, we can't return it
    clSnap = addr_of_mut!(client!().cl.snapshots[(snapshotNumber & PACKET_MASK) as usize]);
    if (*clSnap).valid == 0 {
        return Ok(QFALSE);
    }

    // if the entities in the frame have fallen out of their
    // circular buffer, we can't return it
    if client!().cl.parseEntitiesNum.wrapping_sub((*clSnap).parseEntitiesNum) >= MAX_PARSE_ENTITIES {
        return Ok(QFALSE);
    }

    // write the snapshot
    (*snapshot).snapFlags = (*clSnap).snapFlags;
    (*snapshot).serverCommandSequence = (*clSnap).serverCommandNum;
    (*snapshot).ping = (*clSnap).ping;
    (*snapshot).serverTime = (*clSnap).serverTime;
    Com_Memcpy(
        (*snapshot).areamask.as_mut_ptr() as *mut c_void,
        (*clSnap).areamask.as_ptr() as *const c_void,
        size_of::<[byte; 32]>(),
    );
    (*snapshot).ps = (*clSnap).ps;
    count = (*clSnap).numEntities;
    if count > MAX_ENTITIES_IN_SNAPSHOT {
        com_dprintf!(c!("CL_GetSnapshot: truncated %i entities to %i\n"), count, MAX_ENTITIES_IN_SNAPSHOT);
        count = MAX_ENTITIES_IN_SNAPSHOT;
    }
    (*snapshot).numEntities = count;
    for i in 0..count.max(0) {
        (*snapshot).entities[i as usize] = client!().cl.parseEntities
            [((*clSnap).parseEntitiesNum.wrapping_add(i) & (MAX_PARSE_ENTITIES - 1)) as usize];
    }

    // FIXME: configstring changes and server commands!!!

    Ok(QTRUE)
}

/*
=====================
CL_SetUserCmdValue
=====================
*/
pub unsafe fn CL_SetUserCmdValue(userCmdValue: c_int, sensitivityScale: f32) {
    set_user_cmd_value(CLIENT.get(), userCmdValue, sensitivityScale)
}

pub fn set_user_cmd_value(ctx: &mut Client, userCmdValue: c_int, sensitivityScale: f32) {
    ctx.cl.cgameUserCmdValue = userCmdValue;
    ctx.cl.cgameSensitivity = sensitivityScale;
}

/*
=====================
CL_AddCgameCommand
=====================
*/
pub unsafe fn CL_AddCgameCommand(cmdName: *const c_char) {
    cmd_add_command(cmdName, None);
}

/*
=====================
CL_ConfigstringModified
=====================
*/
pub unsafe fn CL_ConfigstringModified() -> ComResult<()> {
    let old: *mut c_char;
    let s: *mut c_char;
    let index: c_int;
    let mut dup: *mut c_char;
    let oldGs: gameState_t;
    let mut len: c_int;

    index = atoi(Cmd_Argv(1));
    if !(0..MAX_CONFIGSTRINGS).contains(&index) {
        return com_err!(ERR_DROP as c_int, c!("configstring > MAX_CONFIGSTRINGS"));
    }
    // get everything after "cs <num>"
    s = Cmd_ArgsFrom(2);

    old = client!()
        .cl
        .gameState
        .stringData
        .as_mut_ptr()
        .offset(client!().cl.gameState.stringOffsets[index as usize] as isize);
    if strcmp(old, s) == 0 {
        return Ok(()); // unchanged
    }

    // build the new gameState_t
    oldGs = client!().cl.gameState;

    Com_Memset(addr_of_mut!(client!().cl.gameState) as *mut c_void, 0, size_of::<gameState_t>());

    // leave the first 0 for uninitialized strings
    client!().cl.gameState.dataCount = 1;

    for i in 0..MAX_CONFIGSTRINGS {
        if i == index {
            dup = s;
        } else {
            dup = (oldGs.stringData.as_ptr() as *mut c_char).offset(oldGs.stringOffsets[i as usize] as isize);
        }
        if *dup == 0 {
            continue; // leave with the default empty string
        }

        len = strlen(dup) as c_int;

        if len + 1 + client!().cl.gameState.dataCount > MAX_GAMESTATE_CHARS {
            return com_err!(ERR_DROP as c_int, c!("MAX_GAMESTATE_CHARS exceeded"));
        }

        // append it to the gameState string buffer
        client!().cl.gameState.stringOffsets[i as usize] = client!().cl.gameState.dataCount;
        Com_Memcpy(
            client!().cl.gameState.stringData.as_mut_ptr().offset(client!().cl.gameState.dataCount as isize)
                as *mut c_void,
            dup as *const c_void,
            (len + 1) as usize,
        );
        client!().cl.gameState.dataCount += len + 1;
    }

    if index == CS_SYSTEMINFO {
        // parse serverId and other cvars
        CL_SystemInfoChanged()?;
    }
    Ok(())
}

/*
===================
CL_GetServerCommand

Set up argc/argv for the given command
===================
*/
pub unsafe fn CL_GetServerCommand(serverCommandNumber: c_int) -> ComResult<c_int> {
    let mut s: *mut c_char;
    let mut cmd: *mut c_char;
    let mut argc: c_int;
    let big = addr_of_mut!(client!().bigConfigString) as *mut c_char;

    // if we have irretrievably lost a reliable command, drop the connection
    if serverCommandNumber <= client!().clc.serverCommandSequence.wrapping_sub(MAX_RELIABLE_COMMANDS) {
        // when a demo record was started after the client got a whole bunch of
        // reliable commands then the client never got those first reliable commands
        if client!().clc.demoplaying != 0 {
            return Ok(QFALSE);
        }
        return com_err!(ERR_DROP as c_int, c!("CL_GetServerCommand: a reliable command was cycled out"));
    }

    if serverCommandNumber > client!().clc.serverCommandSequence {
        return com_err!(ERR_DROP as c_int, c!("CL_GetServerCommand: requested a command not received"));
    }

    s = client!().clc.serverCommands[(serverCommandNumber & (MAX_RELIABLE_COMMANDS - 1)) as usize].as_mut_ptr();
    client!().clc.lastExecutedServerCommand = serverCommandNumber;

    com_dprintf!(c!("serverCommand: %i : %s\n"), serverCommandNumber, s);

    // rescan:
    loop {
        Cmd_TokenizeString(s);
        cmd = Cmd_Argv(0);
        argc = Cmd_Argc();

        if strcmp(cmd, c!("disconnect")) == 0 {
            // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=552
            // allow server to indicate why they were disconnected
            if argc >= 2 {
                // the C passes the va() result as the format (see the module doc)
                return com_err!(
                    ERR_SERVERDISCONNECT as c_int,
                    c!("%s"),
                    va!(c!("Server Disconnected - %s"), Cmd_Argv(1))
                );
            } else {
                return com_err!(ERR_SERVERDISCONNECT as c_int, c!("Server disconnected\n"));
            }
        }

        if strcmp(cmd, c!("bcs0")) == 0 {
            com_sprintf!(big, BIG_INFO_STRING, c!("cs %s \"%s"), Cmd_Argv(1), Cmd_Argv(2));
            return Ok(QFALSE);
        }

        if strcmp(cmd, c!("bcs1")) == 0 {
            s = Cmd_Argv(2);
            if strlen(big) + strlen(s) >= BIG_INFO_STRING as usize {
                return com_err!(ERR_DROP as c_int, c!("bcs exceeded BIG_INFO_STRING"));
            }
            strcat(big, s);
            return Ok(QFALSE);
        }

        if strcmp(cmd, c!("bcs2")) == 0 {
            s = Cmd_Argv(2);
            if strlen(big) + strlen(s) + 1 >= BIG_INFO_STRING as usize {
                return com_err!(ERR_DROP as c_int, c!("bcs exceeded BIG_INFO_STRING"));
            }
            strcat(big, s);
            strcat(big, c!("\""));
            s = big;
            continue; // goto rescan
        }

        break;
    }

    if strcmp(cmd, c!("cs")) == 0 {
        CL_ConfigstringModified()?;
        // reparse the string, because CL_ConfigstringModified may have done another Cmd_TokenizeString()
        Cmd_TokenizeString(s);
        return Ok(QTRUE);
    }

    if strcmp(cmd, c!("map_restart")) == 0 {
        // clear notify lines and outgoing commands before passing
        // the restart to the cgame
        Con_ClearNotify(&mut CON.get().con);
        Com_Memset(addr_of_mut!(client!().cl.cmds) as *mut c_void, 0, size_of::<[usercmd_t; CMD_BACKUP as usize]>());
        return Ok(QTRUE);
    }

    // the clientLevelShot command is used during development
    // to generate 128*128 screenshots from the intermission
    // point of levels for the menu system to use
    // we pass it along to the cgame to make apropriate adjustments,
    // but we also clear the console and notify lines here
    if strcmp(cmd, c!("clientLevelShot")) == 0 {
        // don't do it if we aren't running the server locally,
        // otherwise malicious remote servers could overwrite
        // the existing thumbnails
        if com_sv_running.get().integer() == 0 {
            return Ok(QFALSE);
        }
        // close the console
        Con_Close();
        // take a special screenshot next frame
        Cbuf_AddText(c!("wait ; wait ; wait ; wait ; screenshot levelshot\n"));
        return Ok(QTRUE);
    }

    // we may want to put a "connect to other server" command here

    // cgame can now act on the command
    Ok(QTRUE)
}

/*
====================
CL_CM_LoadMap

Just adds default parameters that cgame doesn't need to know about
====================
*/
pub unsafe fn CL_CM_LoadMap(mapname: *const c_char) -> ComResult<()> {
    let mut checksum: c_int = 0;

    CM_LoadMap(mapname, QTRUE, &mut checksum)
}

/*
====================
CL_ShutdonwCGame

====================
*/
pub unsafe fn CL_ShutdownCGame() -> ComResult<()> {
    client!().cls.keyCatchers &= !KEYCATCH_CGAME;
    client!().cls.cgameStarted = qfalse;
    if client!().cgvm.is_null() {
        return Ok(());
    }
    cgame_shutdown()?;
    vm_free(client!().cgvm);
    client!().cgvm = null_mut();
    Ok(())
}

/// `(float)floor((double)f)` as gcc -O2 compiles it for SSE2 (narrowed to
/// floorf and inlined): outside |x| < 2^23 (NaN included) x itself, bits
/// unchanged; inside, the float floor (exact).
#[inline]
pub fn floor_as_gcc(x: f32) -> f32 {
    if x.abs() < 8388608.0 {
        x.floor()
    } else {
        x
    }
}

/// `(float)ceil((double)f)` likewise
#[inline]
pub fn ceil_as_gcc(x: f32) -> f32 {
    if x.abs() < 8388608.0 {
        x.ceil()
    } else {
        x
    }
}

/// PC_SourceFileAndLine for CG_/UI_PC_SOURCE_FILE_AND_LINE. For a bytecode
/// module the name goes through a buffer of the botlib's size (its source
/// filename[1024]), and only what it wrote (up to the NUL) is checked
/// against the segment and copied in; a native module gets the call as it
/// was.
pub(crate) unsafe fn pc_source_file_and_line(vm: &Vm, args: &SyscallArgs) -> ComResult<isize> {
    let f = |h, n, l| qcommon::host::server().pc_source_file_and_line(h, n, l);
    if vm.arg_room(args, 2).is_none() {
        return Ok(f(args[1] as c_int, vm.arg_raw(args[2]) as _, vm.arg_raw(args[3]) as _) as isize);
    }
    let mut name = [0 as c_char; 1024];
    let mut line: c_int = 0;
    let r = f(args[1] as c_int, name.as_mut_ptr(), &mut line);
    if r != 0 {
        let n = strlen(name.as_ptr()) + 1;
        Com_Memcpy(vm.arg_block(args, 2, n)?, name.as_ptr() as *const c_void, n);
        *(vm.arg_block(args, 3, size_of::<c_int>())? as *mut c_int) = line;
    }
    Ok(r as isize)
}

/*
====================
CL_CgameSystemCalls

The cgame module is making a system call
====================
*/
pub unsafe fn CL_CgameSystemCalls(vm: &Vm, args: &SyscallArgs) -> ComResult<isize> {
    // args[x]; VMF(x) = the float in args[x]'s low 32 bits
    let a = |x: usize| args[x];
    // a fixed-size input the engine reads (bounds-checked; NULL passes):
    // a vec3, or a `T` (vm.arg_ptr::<T>)
    let v3 = |x: usize| vm.arg_ptr::<vec3_t>(args, x).map(|p| p as *mut f32);
    // an output buffer whose element count `cnt` cuts to what fits
    let vbuf = |x: usize| vm.arg_raw(args[x]);
    // checked pointers (see the module doc): a C string, a block of len
    // bytes, the count args[k] of size-byte elements cut to what fits
    let vms = |x: usize| vm.arg_string(args, x, usize::MAX);
    let out = |x: usize, len: usize| vm.arg_block(args, x, len);
    let cnt = |x: usize, k: usize, size: usize| vm.arg_count(args, x, args[k] as c_int, size);
    let len = |k: usize| (args[k] as c_int).max(0) as usize;
    const VEC3: usize = size_of::<vec3_t>();
    const INT: usize = size_of::<c_int>();
    let vmf = |x: usize| f32::from_bits(args[x] as i32 as u32);

    // switch on the whole intptr_t: anything outside the enum is the default
    let num = args[0];
    let n: cgameImport_t = if (0..=c_int::MAX as isize).contains(&num) { num as cgameImport_t } else { u32::MAX };

    Ok(match n {
        CG_PRINT => {
            let s = vms(1)?;
            com_printf!(c!("%s"), s);
            0
        }
        CG_ERROR => {
            let s = vms(1)?;
            return com_err!(ERR_DROP as c_int, c!("%s"), s);
        }
        CG_MILLISECONDS => Sys_Milliseconds() as isize,
        CG_CVAR_REGISTER => {
            Cvar_Register(out(1, size_of::<vmCvar_t>())? as _, vms(2)?, vms(3)?, a(4) as c_int)?;
            0
        }
        CG_CVAR_UPDATE => {
            Cvar_Update(out(1, size_of::<vmCvar_t>())? as _)?;
            0
        }
        CG_CVAR_SET => {
            Cvar_Set(vms(1)?, vms(2)?)?;
            0
        }
        CG_CVAR_VARIABLESTRINGBUFFER => {
            Cvar_VariableStringBuffer(vms(1)?, vbuf(2) as _, cnt(2, 3, 1));
            0
        }
        CG_ARGC => Cmd_Argc() as isize,
        CG_ARGV => {
            Cmd_ArgvBuffer(a(1) as c_int, vbuf(2) as _, cnt(2, 3, 1));
            0
        }
        CG_ARGS => {
            Cmd_ArgsBuffer(vbuf(1) as _, cnt(1, 2, 1));
            0
        }
        CG_FS_FOPENFILE => FS_FOpenFileByMode(vms(1)?, out(2, INT)? as _, a(3) as fsMode_t)? as isize,
        CG_FS_READ => {
            FS_Read2(out(1, len(2))?, a(2) as c_int, a(3) as fileHandle_t)?;
            0
        }
        CG_FS_WRITE => {
            FS_Write(out(1, len(2))?, a(2) as c_int, a(3) as fileHandle_t)?;
            0
        }
        CG_FS_FCLOSEFILE => {
            FS_FCloseFile(a(1) as fileHandle_t)?;
            0
        }
        CG_FS_SEEK => FS_Seek(a(1) as fileHandle_t, a(2) as c_long, a(3) as c_int)? as isize,
        CG_SENDCONSOLECOMMAND => {
            Cbuf_AddText(vms(1)?);
            0
        }
        CG_ADDCOMMAND => {
            CL_AddCgameCommand(vms(1)?);
            0
        }
        CG_REMOVECOMMAND => {
            Cmd_RemoveCommand(vms(1)?);
            0
        }
        CG_SENDCLIENTCOMMAND => {
            CL_AddReliableCommand(vms(1)?)?;
            0
        }
        CG_UPDATESCREEN => {
            // this is used during lengthy level loading, so pump message loop
            //		Com_EventLoop();	// FIXME: if a server restarts here, BAD THINGS HAPPEN!
            // We can't call Com_EventLoop here, a restart will crash and this _does_ happen
            // if there is a map change while we are downloading at pk3.
            // ZOID
            SCR_UpdateScreen()?;
            0
        }
        CG_CM_LOADMAP => {
            CL_CM_LoadMap(vms(1)?)?;
            0
        }
        CG_CM_NUMINLINEMODELS => CM_NumInlineModels() as isize,
        CG_CM_INLINEMODEL => CM_InlineModel(a(1) as c_int)? as isize,
        CG_CM_TEMPBOXMODEL => CM_TempBoxModel(v3(1)? as _, v3(2)? as _, /*int capsule*/ QFALSE) as isize,
        CG_CM_TEMPCAPSULEMODEL => CM_TempBoxModel(v3(1)? as _, v3(2)? as _, /*int capsule*/ QTRUE) as isize,
        CG_CM_POINTCONTENTS => CM_PointContents(v3(1)? as _, a(2) as clipHandle_t)? as isize,
        CG_CM_TRANSFORMEDPOINTCONTENTS => {
            CM_TransformedPointContents(v3(1)? as _, a(2) as clipHandle_t, v3(3)? as _, v3(4)? as _)? as isize
        }
        CG_CM_BOXTRACE => {
            CM_BoxTrace(
                out(1, size_of::<trace_t>())? as _,
                v3(2)? as _,
                v3(3)? as _,
                v3(4)? as _,
                v3(5)? as _,
                a(6) as clipHandle_t,
                a(7) as c_int,
                /*int capsule*/ QFALSE,
            )?;
            0
        }
        CG_CM_CAPSULETRACE => {
            CM_BoxTrace(
                out(1, size_of::<trace_t>())? as _,
                v3(2)? as _,
                v3(3)? as _,
                v3(4)? as _,
                v3(5)? as _,
                a(6) as clipHandle_t,
                a(7) as c_int,
                /*int capsule*/ QTRUE,
            )?;
            0
        }
        CG_CM_TRANSFORMEDBOXTRACE => {
            CM_TransformedBoxTrace(
                out(1, size_of::<trace_t>())? as _,
                v3(2)? as _,
                v3(3)? as _,
                v3(4)? as _,
                v3(5)? as _,
                a(6) as clipHandle_t,
                a(7) as c_int,
                v3(8)? as _,
                v3(9)? as _,
                /*int capsule*/ QFALSE,
            )?;
            0
        }
        CG_CM_TRANSFORMEDCAPSULETRACE => {
            CM_TransformedBoxTrace(
                out(1, size_of::<trace_t>())? as _,
                v3(2)? as _,
                v3(3)? as _,
                v3(4)? as _,
                v3(5)? as _,
                a(6) as clipHandle_t,
                a(7) as c_int,
                v3(8)? as _,
                v3(9)? as _,
                /*int capsule*/ QTRUE,
            )?;
            0
        }
        CG_CM_MARKFRAGMENTS => client!().re.unwrap().MarkFragments(
            a(1) as c_int,
            out(2, len(1) * VEC3)? as _,
            v3(3)? as _,
            cnt(5, 4, VEC3),
            vbuf(5) as _,
            cnt(7, 6, size_of::<markFragment_t>()),
            vbuf(7) as _,
        ) as isize,
        CG_S_STARTSOUND => {
            S_StartSound(v3(1)? as _, a(2) as _, a(3) as _, a(4) as _)?;
            0
        }
        CG_S_STARTLOCALSOUND => {
            S_StartLocalSound(a(1) as _, a(2) as _)?;
            0
        }
        CG_S_CLEARLOOPINGSOUNDS => {
            S_ClearLoopingSounds(a(1) as _);
            0
        }
        CG_S_ADDLOOPINGSOUND => {
            S_AddLoopingSound(a(1) as _, v3(2)? as _, v3(3)? as _, a(4) as _)?;
            0
        }
        CG_S_ADDREALLOOPINGSOUND => {
            S_AddRealLoopingSound(a(1) as _, v3(2)? as _, v3(3)? as _, a(4) as _)?;
            0
        }
        CG_S_STOPLOOPINGSOUND => {
            S_StopLoopingSound(a(1) as _);
            0
        }
        CG_S_UPDATEENTITYPOSITION => {
            S_UpdateEntityPosition(a(1) as _, v3(2)? as _)?;
            0
        }
        CG_S_RESPATIALIZE => {
            S_Respatialize(a(1) as _, v3(2)? as _, vm.arg_ptr::<[vec3_t; 3]>(args, 3)? as _, a(4) as _)?;
            0
        }
        CG_S_REGISTERSOUND => S_RegisterSound(vms(1)?, a(2) as _)? as isize,
        CG_S_STARTBACKGROUNDTRACK => {
            S_StartBackgroundTrack(vms(1)?, vms(2)?)?;
            0
        }
        CG_R_LOADWORLDMAP => {
            client!().re.unwrap().LoadWorld(vms(1)?);
            0
        }
        CG_R_REGISTERMODEL => client!().re.unwrap().RegisterModel(vms(1)?) as isize,
        CG_R_REGISTERSKIN => client!().re.unwrap().RegisterSkin(vms(1)?) as isize,
        CG_R_REGISTERSHADER => client!().re.unwrap().RegisterShader(vms(1)?) as isize,
        CG_R_REGISTERSHADERNOMIP => client!().re.unwrap().RegisterShaderNoMip(vms(1)?) as isize,
        CG_R_REGISTERFONT | CG_R_CLEARSCENE => {
            if n == CG_R_REGISTERFONT {
                client!().re.unwrap().RegisterFont(vms(1)?, a(2) as c_int, out(3, size_of::<fontInfo_t>())? as _);
                // no return: falls through to CG_R_CLEARSCENE
            }
            client!().re.unwrap().ClearScene();
            0
        }
        CG_R_ADDREFENTITYTOSCENE => {
            client!().re.unwrap().AddRefEntityToScene(vm.arg_ptr::<refEntity_t>(args, 1)?);
            0
        }
        CG_R_ADDPOLYTOSCENE => {
            client!().re.unwrap().AddPolyToScene(
                a(1) as qhandle_t,
                a(2) as c_int,
                out(3, len(2) * size_of::<polyVert_t>())? as _,
                1,
            );
            0
        }
        CG_R_ADDPOLYSTOSCENE => {
            client!().re.unwrap().AddPolyToScene(
                a(1) as qhandle_t,
                a(2) as c_int,
                out(3, len(2) * len(4) * size_of::<polyVert_t>())? as _,
                a(4) as c_int,
            );
            0
        }
        CG_R_LIGHTFORPOINT => {
            client!().re.unwrap().LightForPoint(v3(1)? as _, out(2, VEC3)? as _, out(3, VEC3)? as _, out(4, VEC3)? as _)
                as isize
        }
        CG_R_ADDLIGHTTOSCENE => {
            client!().re.unwrap().AddLightToScene(v3(1)? as _, vmf(2), vmf(3), vmf(4), vmf(5));
            0
        }
        CG_R_ADDADDITIVELIGHTTOSCENE => {
            client!().re.unwrap().AddAdditiveLightToScene(v3(1)? as _, vmf(2), vmf(3), vmf(4), vmf(5));
            0
        }
        CG_R_RENDERSCENE => {
            client!().re.unwrap().RenderScene(vm.arg_ptr::<refdef_t>(args, 1)?);
            0
        }
        CG_R_SETCOLOR => {
            client!().re.unwrap().SetColor(vm.arg_ptr::<[f32; 4]>(args, 1)? as _);
            0
        }
        CG_R_DRAWSTRETCHPIC => {
            client!().re.unwrap().DrawStretchPic(
                vmf(1),
                vmf(2),
                vmf(3),
                vmf(4),
                vmf(5),
                vmf(6),
                vmf(7),
                vmf(8),
                a(9) as qhandle_t,
            );
            0
        }
        CG_R_MODELBOUNDS => {
            client!().re.unwrap().ModelBounds(a(1) as qhandle_t, out(2, VEC3)? as _, out(3, VEC3)? as _);
            0
        }
        CG_R_LERPTAG => client!().re.unwrap().LerpTag(
            out(1, size_of::<orientation_t>())? as _,
            a(2) as qhandle_t,
            a(3) as c_int,
            a(4) as c_int,
            vmf(5),
            vms(6)?,
        ) as isize,
        CG_GETGLCONFIG => {
            CL_GetGlconfig(out(1, size_of::<glconfig_t>())? as _);
            0
        }
        CG_GETGAMESTATE => {
            CL_GetGameState(out(1, size_of::<gameState_t>())? as _);
            0
        }
        CG_GETCURRENTSNAPSHOTNUMBER => {
            CL_GetCurrentSnapshotNumber(out(1, INT)? as _, out(2, INT)? as _);
            0
        }
        CG_GETSNAPSHOT => CL_GetSnapshot(a(1) as c_int, out(2, size_of::<snapshot_t>())? as _)? as isize,
        CG_GETSERVERCOMMAND => CL_GetServerCommand(a(1) as c_int)? as isize,
        CG_GETCURRENTCMDNUMBER => CL_GetCurrentCmdNumber() as isize,
        CG_GETUSERCMD => CL_GetUserCmd(a(1) as c_int, out(2, size_of::<usercmd_t>())? as _)? as isize,
        CG_SETUSERCMDVALUE => {
            CL_SetUserCmdValue(a(1) as c_int, vmf(2));
            0
        }
        CG_MEMORY_REMAINING => Hunk_MemoryRemaining() as isize,
        CG_KEY_ISDOWN => Key_IsDown(a(1) as _) as isize,
        CG_KEY_GETCATCHER => Key_GetCatcher() as isize,
        CG_KEY_SETCATCHER => {
            Key_SetCatcher(a(1) as c_int);
            0
        }
        CG_KEY_GETKEY => Key_GetKey(vms(1)?) as isize,

        CG_MEMSET => {
            Com_Memset(out(1, a(3) as usize)?, a(2) as c_int, a(3) as usize);
            0
        }
        CG_MEMCPY => {
            Com_Memcpy(out(1, a(3) as usize)?, out(2, a(3) as usize)?, a(3) as usize);
            0
        }
        CG_STRNCPY => {
            strncpy(out(1, a(3) as usize)? as _, vm.arg_string(args, 2, a(3) as usize)?, a(3) as usize);
            a(1)
        }
        CG_SIN => FloatAsInt((vmf(1) as f64).sin() as f32) as isize,
        CG_COS => FloatAsInt((vmf(1) as f64).cos() as f32) as isize,
        CG_ATAN2 => FloatAsInt((vmf(1) as f64).atan2(vmf(2) as f64) as f32) as isize,
        CG_SQRT => FloatAsInt(vmf(1).sqrt()) as isize,
        CG_FLOOR => FloatAsInt(floor_as_gcc(vmf(1))) as isize,
        CG_CEIL => FloatAsInt(ceil_as_gcc(vmf(1))) as isize,
        CG_ACOS => FloatAsInt(Q_acos(vmf(1))) as isize,

        CG_PC_ADD_GLOBAL_DEFINE => qcommon::host::server().pc_add_global_define(vms(1)?) as isize,
        CG_PC_LOAD_SOURCE => qcommon::host::server().pc_load_source_handle(vms(1)?) as isize,
        CG_PC_FREE_SOURCE => qcommon::host::server().pc_free_source_handle(a(1) as c_int) as isize,
        CG_PC_READ_TOKEN => {
            qcommon::host::server().pc_read_token_handle(a(1) as c_int, out(2, size_of::<pc_token_t>())? as _) as isize
        }
        CG_PC_SOURCE_FILE_AND_LINE => pc_source_file_and_line(vm, args)?,

        CG_S_STOPBACKGROUNDTRACK => {
            S_StopBackgroundTrack()?;
            0
        }

        CG_REAL_TIME => Com_RealTime(out(1, size_of::<qtime_t>())? as _) as isize,
        CG_SNAPVECTOR => {
            Sys_SnapVector(out(1, VEC3)? as _);
            0
        }

        CG_CIN_PLAYCINEMATIC => {
            CIN_PlayCinematic(vms(1)?, a(2) as _, a(3) as _, a(4) as _, a(5) as _, a(6) as _)? as isize
        }

        CG_CIN_STOPCINEMATIC => CIN_StopCinematic(a(1) as _)? as isize,

        CG_CIN_RUNCINEMATIC => CIN_RunCinematic(a(1) as _)? as isize,

        CG_CIN_DRAWCINEMATIC => {
            CIN_DrawCinematic(a(1) as _);
            0
        }

        CG_CIN_SETEXTENTS => {
            CIN_SetExtents(a(1) as _, a(2) as _, a(3) as _, a(4) as _, a(5) as _);
            0
        }

        CG_R_REMAP_SHADER => {
            client!().re.unwrap().RemapShader(vms(1)?, vms(2)?, vms(3)?);
            0
        }

        /*
        case CG_LOADCAMERA:
            return Ok(loadCamera(VMA(1)));

        case CG_STARTCAMERA:
            startCamera(args[1]);
            return Ok(0);

        case CG_GETCAMERAINFO:
            return Ok(getCameraInfo(args[1], VMA(2), VMA(3)));
        */
        CG_GET_ENTITY_TOKEN => client!().re.unwrap().GetEntityToken(vbuf(1) as _, cnt(1, 2, 1)) as isize,
        CG_R_INPVS => client!().re.unwrap().inPVS(v3(1)? as _, v3(2)? as _) as isize,

        _ => {
            // assert(0); // bk010102
            return com_err!(ERR_DROP as c_int, c!("Bad cgame system trap: %i"), num as c_int);
        }
    })
}

/*
====================
CL_InitCGame

Should only be called by CL_StartHunkUsers
====================
*/
pub unsafe fn CL_InitCGame() -> ComResult<()> {
    let info: *const c_char;
    let mapname: *const c_char;
    let t1: c_int;
    let t2: c_int;
    let interpret: vmInterpret_t;

    t1 = Sys_Milliseconds();

    // put away the console
    Con_Close();

    // find the current mapname
    info = client!()
        .cl
        .gameState
        .stringData
        .as_ptr()
        .offset(client!().cl.gameState.stringOffsets[CS_SERVERINFO as usize] as isize);
    mapname = Info_ValueForKey(info, c!("mapname"));
    com_sprintf!(client!().cl.mapname.as_mut_ptr(), size_of::<[c_char; 64]>() as c_int, c!("maps/%s.bsp"), mapname);

    // load the dll or bytecode
    if client!().cl_connectedToPureServer != 0 {
        // if sv_pure is set we only allow qvms to be loaded
        interpret = VMI_COMPILED;
    } else {
        interpret = c_ftou(Cvar_VariableValue(c!("vm_cgame")));
    }
    client!().cgvm = vm_create(c!("cgame"), CL_CgameSystemCalls, ModuleImports::Cgame(&CGAME_IMPORTS), interpret)?;
    if client!().cgvm.is_null() {
        return com_err!(ERR_DROP as c_int, c!("VM_Create on cgame failed"));
    }
    client!().cls.state = CA_LOADING;

    // init for this gamestate
    // use the lastExecutedServerCommand instead of the serverCommandSequence
    // otherwise server commands sent just before a gamestate are dropped
    cgame_init(client!().clc.serverMessageSequence, client!().clc.lastExecutedServerCommand, client!().clc.clientNum)?;

    // we will send a usercmd this frame, which
    // will cause the server to send us the first snapshot
    client!().cls.state = CA_PRIMED;

    t2 = Sys_Milliseconds();

    com_printf!(c!("CL_InitCGame: %5.2f seconds\n"), (t2 - t1) as f64 / 1000.0);

    // have the renderer touch all its images, so they are present
    // on the card even if the driver does deferred loading
    client!().re.unwrap().EndRegistration();

    // clear anything that got printed
    Con_ClearNotify(&mut CON.get().con);
    Ok(())
}

/*
====================
CL_GameCommand

See if the current console command is claimed by the cgame
====================
*/
pub unsafe fn CL_GameCommand() -> ComResult<c_int> {
    if client!().cgvm.is_null() {
        return Ok(QFALSE);
    }

    Ok(cgame_console_command()? as c_int)
}

/*
=====================
CL_CGameRendering
=====================
*/
pub unsafe fn CL_CGameRendering(stereo: stereoFrame_t) -> ComResult<()> {
    cgame_draw_active_frame(client!().cl.serverTime, stereo, client!().clc.demoplaying != 0)?;
    VM_Debug(0);
    Ok(())
}

/*
=================
CL_AdjustTimeDelta

Adjust the clients view of server time.

We attempt to have cl.serverTime exactly equal the server's view
of time plus the timeNudge, but with variable latencies over
the internet it will often need to drift a bit to match conditions.

Our ideal time would be to have the adjusted time approach, but not pass,
the very latest snapshot.

Adjustments are only made when a new snapshot arrives with a rational
latency, which keeps the adjustment process framerate independent and
prevents massive overadjustment during times of significant packet loss
or bursted delayed packets.
=================
*/

const RESET_TIME: c_int = 500;

pub unsafe fn CL_AdjustTimeDelta() {
    let _resetTime: c_int;
    let newDelta: c_int;
    let deltaDelta: c_int;

    client!().cl.newSnapshots = qfalse;

    // the delta never drifts when replaying a demo
    if client!().clc.demoplaying != 0 {
        return;
    }

    // if the current time is WAY off, just correct to the current value
    if com_sv_running.get().integer() != 0 {
        _resetTime = 100;
    } else {
        _resetTime = RESET_TIME;
    }

    newDelta = client!().cl.snap.serverTime.wrapping_sub(client!().cls.realtime);
    deltaDelta = newDelta.wrapping_sub(client!().cl.serverTimeDelta).wrapping_abs();

    if deltaDelta > RESET_TIME {
        client!().cl.serverTimeDelta = newDelta;
        client!().cl.oldServerTime = client!().cl.snap.serverTime; // FIXME: is this a problem for cgame?
        client!().cl.serverTime = client!().cl.snap.serverTime;
        if cl_showTimeDelta.get().integer() != 0 {
            com_printf!(c!("<RESET> "));
        }
    } else if deltaDelta > 100 {
        // fast adjust, cut the difference in half
        if cl_showTimeDelta.get().integer() != 0 {
            com_printf!(c!("<FAST> "));
        }
        client!().cl.serverTimeDelta = client!().cl.serverTimeDelta.wrapping_add(newDelta) >> 1;
    } else {
        // slow drift adjust, only move 1 or 2 msec

        // if any of the frames between this and the previous snapshot
        // had to be extrapolated, nudge our sense of time back a little
        // the granularity of +1 / -2 is too high for timescale modified frametimes
        if com_timescale.get().value() == 0.0 || com_timescale.get().value() == 1.0 {
            if client!().cl.extrapolatedSnapshot != 0 {
                client!().cl.extrapolatedSnapshot = qfalse;
                client!().cl.serverTimeDelta -= 2;
            } else {
                // otherwise, move our sense of time forward to minimize total latency
                client!().cl.serverTimeDelta += 1;
            }
        }
    }

    if cl_showTimeDelta.get().integer() != 0 {
        com_printf!(c!("%i "), client!().cl.serverTimeDelta);
    }
}

/*
==================
CL_FirstSnapshot
==================
*/
pub unsafe fn CL_FirstSnapshot() -> ComResult<()> {
    // ignore snapshots that don't have entities
    if client!().cl.snap.snapFlags & SNAPFLAG_NOT_ACTIVE != 0 {
        return Ok(());
    }
    client!().cls.state = CA_ACTIVE;

    // set the timedelta so we are exactly on this first frame
    client!().cl.serverTimeDelta = client!().cl.snap.serverTime.wrapping_sub(client!().cls.realtime);
    client!().cl.oldServerTime = client!().cl.snap.serverTime;

    client!().clc.timeDemoBaseTime = client!().cl.snap.serverTime;

    // if this is the first frame of active play,
    // execute the contents of activeAction now
    // this is to allow scripting a timedemo to start right
    // after loading
    if !cl_activeAction.get().string_eq(c"") {
        Cbuf_AddText(cl_activeAction.get().string_ptr());
        Cvar_Set(c!("activeAction"), c!(""))?;
    }

    Ok(())
}

/*
==================
CL_SetCGameTime
==================
*/
pub unsafe fn CL_SetCGameTime() -> ComResult<()> {
    // getting a valid frame message ends the connection process
    if client!().cls.state != CA_ACTIVE {
        if client!().cls.state != CA_PRIMED {
            return Ok(());
        }
        if client!().clc.demoplaying != 0 {
            // we shouldn't get the first snapshot on the same frame
            // as the gamestate, because it causes a bad time skip
            if client!().clc.firstDemoFrameSkipped == 0 {
                client!().clc.firstDemoFrameSkipped = qtrue;
                return Ok(());
            }
            CL_ReadDemoMessage()?;
        }
        if client!().cl.newSnapshots != 0 {
            client!().cl.newSnapshots = qfalse;
            CL_FirstSnapshot()?;
        }
        if client!().cls.state != CA_ACTIVE {
            return Ok(());
        }
    }

    // if we have gotten to this point, cl.snap is guaranteed to be valid
    if client!().cl.snap.valid == 0 {
        return com_err!(ERR_DROP as c_int, c!("CL_SetCGameTime: !cl.snap.valid"));
    }

    // allow pause in single player
    if sv_paused.get().integer() != 0 && cl_paused.get().integer() != 0 && com_sv_running.get().integer() != 0 {
        // paused
        return Ok(());
    }

    if client!().cl.snap.serverTime < client!().cl.oldFrameServerTime {
        return com_err!(ERR_DROP as c_int, c!("cl.snap.serverTime < cl.oldFrameServerTime"));
    }
    client!().cl.oldFrameServerTime = client!().cl.snap.serverTime;

    // get our current view of time

    if client!().clc.demoplaying != 0 && cl_freezeDemo.get().integer() != 0 {
        // cl_freezeDemo is used to lock a demo in place for single frame advances
    } else {
        // cl_timeNudge is a user adjustable cvar that allows more
        // or less latency to be added in the interest of better
        // smoothness or better responsiveness.
        let mut tn: c_int;

        tn = cl_timeNudge.get().integer();
        if tn < -30 {
            tn = -30;
        } else if tn > 30 {
            tn = 30;
        }

        client!().cl.serverTime = client!().cls.realtime.wrapping_add(client!().cl.serverTimeDelta).wrapping_sub(tn);

        // guarantee that time will never flow backwards, even if
        // serverTimeDelta made an adjustment or cl_timeNudge was changed
        if client!().cl.serverTime < client!().cl.oldServerTime {
            client!().cl.serverTime = client!().cl.oldServerTime;
        }
        client!().cl.oldServerTime = client!().cl.serverTime;

        // note if we are almost past the latest frame (without timeNudge),
        // so we will try and adjust back a bit when the next snapshot arrives
        if client!().cls.realtime.wrapping_add(client!().cl.serverTimeDelta)
            >= client!().cl.snap.serverTime.wrapping_sub(5)
        {
            client!().cl.extrapolatedSnapshot = qtrue;
        }
    }

    // if we have gotten new snapshots, drift serverTimeDelta
    // don't do this every frame, or a period of packet loss would
    // make a huge adjustment
    if client!().cl.newSnapshots != 0 {
        CL_AdjustTimeDelta();
    }

    if client!().clc.demoplaying == 0 {
        return Ok(());
    }

    // if we are playing a demo back, we can just keep reading
    // messages from the demo file until the cgame definately
    // has valid snapshots to interpolate between

    // a timedemo will always use a deterministic set of time samples
    // no matter what speed machine it is run on,
    // while a normal demo may have different time samples
    // each time it is played back
    if cl_timedemo.get().integer() != 0 {
        if client!().clc.timeDemoStart == 0 {
            client!().clc.timeDemoStart = Sys_Milliseconds();
        }
        client!().clc.timeDemoFrames += 1;
        client!().cl.serverTime =
            client!().clc.timeDemoBaseTime.wrapping_add(client!().clc.timeDemoFrames.wrapping_mul(50));
    }

    while client!().cl.serverTime >= client!().cl.snap.serverTime {
        // feed another messag, which should change
        // the contents of cl.snap
        CL_ReadDemoMessage()?;
        if client!().cls.state != CA_ACTIVE {
            return Ok(()); // end of demo
        }
    }
    Ok(())
}

// ---- the native cgame's imports (q3shared's CgameImports): each method
// is CL_CgameSystemCalls' case, with the module's references and slices
// where a QVM passes offsets into its memory ----

/// What VM_Create hands the native cgame
pub(crate) static CGAME_IMPORTS: &dyn CgameImports = &CgameSyscalls;

struct CgameSyscalls;

impl CgameImports for CgameSyscalls {
    fn Print(&self, text: &CStr) -> ComResult<()> {
        unsafe {
            let s = ptr::cs(text);
            com_printf!(c!("%s"), s);
            Ok(())
        }
    }

    fn Error(&self, text: &CStr) -> ComResult<()> {
        com_err!(ERR_DROP as c_int, c!("%s"), text.as_ptr())
    }

    fn Milliseconds(&self) -> ComResult<c_int> {
        unsafe { Ok(Sys_Milliseconds() as c_int) }
    }

    fn Cvar_Register(
        &self,
        vmCvar: Option<&mut vmCvar_t>,
        varName: &CStr,
        defaultValue: &CStr,
        flags: c_int,
    ) -> ComResult<()> {
        unsafe {
            Cvar_Register((ptr::om(vmCvar)) as _, ptr::cs(varName), ptr::cs(defaultValue), flags as c_int)?;
            Ok(())
        }
    }

    fn Cvar_Update(&self, vmCvar: &mut vmCvar_t) -> ComResult<()> {
        unsafe {
            Cvar_Update((ptr::m(vmCvar)) as _)?;
            Ok(())
        }
    }

    fn Cvar_Set(&self, var_name: &CStr, value: &CStr) -> ComResult<()> {
        unsafe {
            Cvar_Set(ptr::cs(var_name), ptr::cs(value))?;
            Ok(())
        }
    }

    fn Cvar_VariableStringBuffer(&self, var_name: &CStr, buffer: &mut [c_char]) -> ComResult<()> {
        unsafe {
            Cvar_VariableStringBuffer(ptr::cs(var_name), buffer.as_mut_ptr() as _, ptr::len(buffer));
            Ok(())
        }
    }

    fn Argc(&self) -> ComResult<c_int> {
        Ok(Cmd_Argc())
    }

    fn Argv(&self, n: c_int, buffer: &mut [c_char]) -> ComResult<()> {
        unsafe {
            Cmd_ArgvBuffer(n as c_int, buffer.as_mut_ptr() as _, ptr::len(buffer));
            Ok(())
        }
    }

    fn Args(&self, buffer: &mut [c_char]) -> ComResult<()> {
        unsafe {
            Cmd_ArgsBuffer(buffer.as_mut_ptr() as _, ptr::len(buffer));
            Ok(())
        }
    }

    fn FS_FOpenFile(&self, qpath: &CStr, f: Option<&mut fileHandle_t>, mode: fsMode_t) -> ComResult<c_int> {
        unsafe { Ok(FS_FOpenFileByMode(ptr::cs(qpath), (ptr::om(f)) as _, mode as fsMode_t)? as c_int) }
    }

    fn FS_Read(&self, buffer: &mut [c_char], f: fileHandle_t) -> ComResult<()> {
        unsafe {
            FS_Read2(buffer.as_mut_ptr() as _, ptr::len(buffer) as c_int, f as fileHandle_t)?;
            Ok(())
        }
    }

    fn FS_Write(&self, buffer: &[c_char], f: fileHandle_t) -> ComResult<()> {
        unsafe {
            FS_Write(buffer.as_ptr() as _, ptr::len(buffer) as c_int, f as fileHandle_t)?;
            Ok(())
        }
    }

    fn FS_FCloseFile(&self, f: fileHandle_t) -> ComResult<()> {
        unsafe {
            FS_FCloseFile(f as fileHandle_t)?;
            Ok(())
        }
    }

    fn FS_Seek(&self, f: fileHandle_t, offset: c_long, origin: c_int) -> ComResult<c_int> {
        unsafe { Ok(FS_Seek(f as fileHandle_t, offset as c_long, origin as c_int)? as c_int) }
    }

    fn SendConsoleCommand(&self, text: &CStr) -> ComResult<()> {
        unsafe {
            Cbuf_AddText(ptr::cs(text));
            Ok(())
        }
    }

    fn AddCommand(&self, cmdName: &CStr) -> ComResult<()> {
        unsafe {
            CL_AddCgameCommand(ptr::cs(cmdName));
            Ok(())
        }
    }

    fn RemoveCommand(&self, cmdName: &CStr) -> ComResult<()> {
        unsafe {
            Cmd_RemoveCommand(ptr::cs(cmdName));
            Ok(())
        }
    }

    fn SendClientCommand(&self, text: &CStr) -> ComResult<()> {
        unsafe {
            CL_AddReliableCommand(ptr::cs(text))?;
            Ok(())
        }
    }

    fn UpdateScreen(&self) -> ComResult<()> {
        unsafe {
            // this is used during lengthy level loading, so pump message loop
            //		Com_EventLoop();	// FIXME: if a server restarts here, BAD THINGS HAPPEN!
            // We can't call Com_EventLoop here, a restart will crash and this _does_ happen
            // if there is a map change while we are downloading at pk3.
            // ZOID
            SCR_UpdateScreen()?;
            Ok(())
        }
    }

    fn CM_LoadMap(&self, mapname: &CStr) -> ComResult<()> {
        unsafe {
            CL_CM_LoadMap(ptr::cs(mapname))?;
            Ok(())
        }
    }

    fn CM_NumInlineModels(&self) -> ComResult<c_int> {
        unsafe { Ok(CM_NumInlineModels() as c_int) }
    }

    fn CM_InlineModel(&self, index: c_int) -> ComResult<clipHandle_t> {
        unsafe { Ok(CM_InlineModel(index as c_int)? as clipHandle_t) }
    }

    fn CM_TempBoxModel(&self, mins: &vec3_t, maxs: &vec3_t) -> ComResult<clipHandle_t> {
        unsafe {
            Ok(CM_TempBoxModel((ptr::r(mins)) as _, (ptr::r(maxs)) as _, /*int capsule*/ QFALSE) as clipHandle_t)
        }
    }

    fn CM_TempCapsuleModel(&self, mins: &vec3_t, maxs: &vec3_t) -> ComResult<clipHandle_t> {
        unsafe {
            Ok(CM_TempBoxModel((ptr::r(mins)) as _, (ptr::r(maxs)) as _, /*int capsule*/ QTRUE) as clipHandle_t)
        }
    }

    fn CM_PointContents(&self, p: &vec3_t, model: clipHandle_t) -> ComResult<c_int> {
        unsafe { Ok(CM_PointContents((ptr::r(p)) as _, model as clipHandle_t)? as c_int) }
    }

    fn CM_TransformedPointContents(
        &self,
        p: &vec3_t,
        model: clipHandle_t,
        origin: &vec3_t,
        angles: &vec3_t,
    ) -> ComResult<c_int> {
        unsafe {
            Ok(CM_TransformedPointContents(
                (ptr::r(p)) as _,
                model as clipHandle_t,
                (ptr::r(origin)) as _,
                (ptr::r(angles)) as _,
            )? as isize as c_int)
        }
    }

    fn CM_BoxTrace(
        &self,
        results: &mut trace_t,
        start: &vec3_t,
        end: &vec3_t,
        mins: Option<&vec3_t>,
        maxs: Option<&vec3_t>,
        model: clipHandle_t,
        brushmask: c_int,
    ) -> ComResult<()> {
        unsafe {
            CM_BoxTrace(
                (ptr::m(results)) as _,
                (ptr::r(start)) as _,
                (ptr::r(end)) as _,
                (ptr::or(mins)) as _,
                (ptr::or(maxs)) as _,
                model as clipHandle_t,
                brushmask as c_int,
                /*int capsule*/ QFALSE,
            )?;
            Ok(())
        }
    }

    fn CM_CapsuleTrace(
        &self,
        results: &mut trace_t,
        start: &vec3_t,
        end: &vec3_t,
        mins: Option<&vec3_t>,
        maxs: Option<&vec3_t>,
        model: clipHandle_t,
        brushmask: c_int,
    ) -> ComResult<()> {
        unsafe {
            CM_BoxTrace(
                (ptr::m(results)) as _,
                (ptr::r(start)) as _,
                (ptr::r(end)) as _,
                (ptr::or(mins)) as _,
                (ptr::or(maxs)) as _,
                model as clipHandle_t,
                brushmask as c_int,
                /*int capsule*/ QTRUE,
            )?;
            Ok(())
        }
    }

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
    ) -> ComResult<()> {
        unsafe {
            CM_TransformedBoxTrace(
                (ptr::m(results)) as _,
                (ptr::r(start)) as _,
                (ptr::r(end)) as _,
                (ptr::or(mins)) as _,
                (ptr::or(maxs)) as _,
                model as clipHandle_t,
                brushmask as c_int,
                (ptr::r(origin)) as _,
                (ptr::r(angles)) as _,
                /*int capsule*/ QFALSE,
            )?;
            Ok(())
        }
    }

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
    ) -> ComResult<()> {
        unsafe {
            CM_TransformedBoxTrace(
                (ptr::m(results)) as _,
                (ptr::r(start)) as _,
                (ptr::r(end)) as _,
                (ptr::or(mins)) as _,
                (ptr::or(maxs)) as _,
                model as clipHandle_t,
                brushmask as c_int,
                (ptr::r(origin)) as _,
                (ptr::r(angles)) as _,
                /*int capsule*/ QTRUE,
            )?;
            Ok(())
        }
    }

    fn CM_MarkFragments(
        &self,
        points: &[vec3_t],
        projection: &vec3_t,
        pointBuffer: &mut [vec3_t],
        fragmentBuffer: &mut [markFragment_t],
    ) -> ComResult<c_int> {
        Ok(unsafe {
            client!().re.unwrap().MarkFragments(
                ptr::len(points),
                points.as_ptr() as _,
                projection.as_ptr(),
                ptr::len(pointBuffer),
                pointBuffer.as_mut_ptr() as _,
                ptr::len(fragmentBuffer),
                fragmentBuffer.as_mut_ptr(),
            )
        })
    }

    fn S_StartSound(
        &self,
        origin: Option<&vec3_t>,
        entityNum: c_int,
        entchannel: c_int,
        sfx: sfxHandle_t,
    ) -> ComResult<()> {
        unsafe {
            S_StartSound((ptr::or(origin)) as _, entityNum as _, entchannel as _, sfx as _)?;
            Ok(())
        }
    }

    fn S_StartLocalSound(&self, sfx: sfxHandle_t, channelNum: c_int) -> ComResult<()> {
        unsafe {
            S_StartLocalSound(sfx as _, channelNum as _)?;
            Ok(())
        }
    }

    fn S_ClearLoopingSounds(&self, killall: bool) -> ComResult<()> {
        unsafe {
            S_ClearLoopingSounds(killall as _);
            Ok(())
        }
    }

    fn S_AddLoopingSound(
        &self,
        entityNum: c_int,
        origin: &vec3_t,
        velocity: &vec3_t,
        sfx: sfxHandle_t,
    ) -> ComResult<()> {
        unsafe {
            S_AddLoopingSound(entityNum as _, (ptr::r(origin)) as _, (ptr::r(velocity)) as _, sfx as _)?;
            Ok(())
        }
    }

    fn S_AddRealLoopingSound(
        &self,
        entityNum: c_int,
        origin: &vec3_t,
        velocity: &vec3_t,
        sfx: sfxHandle_t,
    ) -> ComResult<()> {
        unsafe {
            S_AddRealLoopingSound(entityNum as _, (ptr::r(origin)) as _, (ptr::r(velocity)) as _, sfx as _)?;
            Ok(())
        }
    }

    fn S_StopLoopingSound(&self, entityNum: c_int) -> ComResult<()> {
        unsafe {
            S_StopLoopingSound(entityNum as _);
            Ok(())
        }
    }

    fn S_UpdateEntityPosition(&self, entityNum: c_int, origin: &vec3_t) -> ComResult<()> {
        unsafe {
            S_UpdateEntityPosition(entityNum as _, (ptr::r(origin)) as _)?;
            Ok(())
        }
    }

    fn S_Respatialize(&self, entityNum: c_int, origin: &vec3_t, axis: &[vec3_t; 3], inwater: c_int) -> ComResult<()> {
        unsafe {
            S_Respatialize(entityNum as _, (ptr::r(origin)) as _, axis.as_ptr() as _, inwater as _)?;
            Ok(())
        }
    }

    fn S_RegisterSound(&self, sample: &CStr, compressed: bool) -> ComResult<sfxHandle_t> {
        unsafe { Ok(S_RegisterSound(ptr::cs(sample), compressed as _)? as sfxHandle_t) }
    }

    fn S_StartBackgroundTrack(&self, intro: &CStr, loop_: &CStr) -> ComResult<()> {
        unsafe {
            S_StartBackgroundTrack(ptr::cs(intro), ptr::cs(loop_))?;
            Ok(())
        }
    }

    fn R_LoadWorldMap(&self, mapname: &CStr) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().LoadWorld(ptr::cs(mapname));
            Ok(())
        }
    }

    fn R_RegisterModel(&self, name: &CStr) -> ComResult<qhandle_t> {
        unsafe { Ok(client!().re.unwrap().RegisterModel(ptr::cs(name)) as qhandle_t) }
    }

    fn R_RegisterSkin(&self, name: &CStr) -> ComResult<qhandle_t> {
        unsafe { Ok(client!().re.unwrap().RegisterSkin(ptr::cs(name)) as qhandle_t) }
    }

    fn R_RegisterShader(&self, name: &CStr) -> ComResult<qhandle_t> {
        unsafe { Ok(client!().re.unwrap().RegisterShader(ptr::cs(name)) as qhandle_t) }
    }

    fn R_RegisterShaderNoMip(&self, name: &CStr) -> ComResult<qhandle_t> {
        unsafe { Ok(client!().re.unwrap().RegisterShaderNoMip(ptr::cs(name)) as qhandle_t) }
    }

    fn R_RegisterFont(&self, fontName: &CStr, pointSize: c_int, font: &mut fontInfo_t) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().RegisterFont(fontName.as_ptr(), pointSize, font);
            // no return in the C: falls through to CG_R_CLEARSCENE
            client!().re.unwrap().ClearScene();
        }
        Ok(())
    }

    fn R_ClearScene(&self) -> ComResult<()> {
        unsafe { client!().re.unwrap().ClearScene() };
        Ok(())
    }

    fn R_AddRefEntityToScene(&self, re: &refEntity_t) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().AddRefEntityToScene(ptr::r(re));
            Ok(())
        }
    }

    fn R_AddPolyToScene(&self, hShader: qhandle_t, verts: &[polyVert_t]) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().AddPolyToScene(
                hShader as qhandle_t,
                ptr::len(verts) as c_int,
                verts.as_ptr() as _,
                1,
            );
            Ok(())
        }
    }

    fn R_AddLightToScene(&self, org: &vec3_t, intensity: f32, r: f32, g: f32, b: f32) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().AddLightToScene((ptr::r(org)) as _, intensity, r, g, b);
            Ok(())
        }
    }

    fn R_AddAdditiveLightToScene(&self, org: &vec3_t, intensity: f32, r: f32, g: f32, b: f32) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().AddAdditiveLightToScene((ptr::r(org)) as _, intensity, r, g, b);
            Ok(())
        }
    }

    fn R_RenderScene(&self, fd: &refdef_t) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().RenderScene(ptr::r(fd));
            Ok(())
        }
    }

    fn R_SetColor(&self, rgba: Option<&vec4_t>) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().SetColor((ptr::or(rgba)) as _);
            Ok(())
        }
    }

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
    ) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().DrawStretchPic(x, y, w, h, s1, t1, s2, t2, hShader as qhandle_t);
            Ok(())
        }
    }

    fn R_ModelBounds(&self, model: clipHandle_t, mins: &mut vec3_t, maxs: &mut vec3_t) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().ModelBounds(model as qhandle_t, (ptr::m(mins)) as _, (ptr::m(maxs)) as _);
            Ok(())
        }
    }

    fn R_LerpTag(
        &self,
        tag: &mut orientation_t,
        mod_: clipHandle_t,
        startFrame: c_int,
        endFrame: c_int,
        frac: f32,
        tagName: &CStr,
    ) -> ComResult<c_int> {
        unsafe {
            Ok(client!().re.unwrap().LerpTag(
                (ptr::m(tag)) as _,
                mod_ as qhandle_t,
                startFrame as c_int,
                endFrame as c_int,
                frac,
                ptr::cs(tagName),
            ) as c_int)
        }
    }

    fn R_RemapShader(&self, oldShader: &CStr, newShader: &CStr, timeOffset: &CStr) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().RemapShader(ptr::cs(oldShader), ptr::cs(newShader), ptr::cs(timeOffset));
            Ok(())
        }
    }

    fn GetGlconfig(&self, glconfig: &mut glconfig_t) -> ComResult<()> {
        unsafe {
            CL_GetGlconfig((ptr::m(glconfig)) as _);
            Ok(())
        }
    }

    fn GetGameState(&self, gamestate: &mut gameState_t) -> ComResult<()> {
        unsafe {
            CL_GetGameState((ptr::m(gamestate)) as _);
            Ok(())
        }
    }

    fn GetCurrentSnapshotNumber(&self, snapshotNumber: &mut c_int, serverTime: &mut c_int) -> ComResult<()> {
        unsafe {
            CL_GetCurrentSnapshotNumber((ptr::m(snapshotNumber)) as _, (ptr::m(serverTime)) as _);
            Ok(())
        }
    }

    fn GetSnapshot(&self, snapshotNumber: c_int, snapshot: &mut snapshot_t) -> ComResult<bool> {
        unsafe { Ok((CL_GetSnapshot(snapshotNumber as c_int, (ptr::m(snapshot)) as _)?) != 0) }
    }

    fn GetServerCommand(&self, serverCommandNumber: c_int) -> ComResult<bool> {
        unsafe { Ok((CL_GetServerCommand(serverCommandNumber as c_int)?) != 0) }
    }

    fn GetCurrentCmdNumber(&self) -> ComResult<c_int> {
        unsafe { Ok(CL_GetCurrentCmdNumber() as c_int) }
    }

    fn GetUserCmd(&self, cmdNumber: c_int, ucmd: &mut usercmd_t) -> ComResult<bool> {
        unsafe { Ok((CL_GetUserCmd(cmdNumber as c_int, (ptr::m(ucmd)) as _)?) != 0) }
    }

    fn SetUserCmdValue(&self, stateValue: c_int, sensitivityScale: f32) -> ComResult<()> {
        unsafe {
            CL_SetUserCmdValue(stateValue as c_int, sensitivityScale);
            Ok(())
        }
    }

    fn MemoryRemaining(&self) -> ComResult<c_int> {
        unsafe { Ok(Hunk_MemoryRemaining() as c_int) }
    }

    fn Key_IsDown(&self, keynum: c_int) -> ComResult<bool> {
        unsafe { Ok((Key_IsDown(keynum as _)) != 0) }
    }

    fn Key_GetCatcher(&self) -> ComResult<c_int> {
        unsafe { Ok(Key_GetCatcher() as c_int) }
    }

    fn Key_SetCatcher(&self, catcher: c_int) -> ComResult<()> {
        unsafe {
            Key_SetCatcher(catcher as c_int);
            Ok(())
        }
    }

    fn Key_GetKey(&self, binding: &CStr) -> ComResult<c_int> {
        unsafe { Ok(Key_GetKey(ptr::cs(binding)) as c_int) }
    }

    fn PC_AddGlobalDefine(&self, define: &CStr) -> ComResult<c_int> {
        unsafe { Ok(qcommon::host::server().pc_add_global_define(ptr::cs(define)) as c_int) }
    }

    fn PC_LoadSource(&self, filename: &CStr) -> ComResult<c_int> {
        unsafe { Ok(qcommon::host::server().pc_load_source_handle(ptr::cs(filename)) as c_int) }
    }

    fn PC_FreeSource(&self, handle: c_int) -> ComResult<c_int> {
        unsafe { Ok(qcommon::host::server().pc_free_source_handle(handle as c_int) as c_int) }
    }

    fn PC_ReadToken(&self, handle: c_int, pc_token: &mut pc_token_t) -> ComResult<c_int> {
        unsafe {
            Ok(qcommon::host::server().pc_read_token_handle(handle as c_int, (ptr::m(pc_token)) as _) as isize as c_int)
        }
    }

    unsafe fn PC_SourceFileAndLine(&self, handle: c_int, filename: *mut c_char, line: &mut c_int) -> ComResult<c_int> {
        Ok(qcommon::host::server().pc_source_file_and_line(handle, filename, line))
    }

    fn S_StopBackgroundTrack(&self) -> ComResult<()> {
        unsafe {
            S_StopBackgroundTrack()?;
            Ok(())
        }
    }

    fn RealTime(&self, qtime: &mut qtime_t) -> ComResult<c_int> {
        unsafe { Ok(Com_RealTime((ptr::m(qtime)) as _) as c_int) }
    }

    fn SnapVector(&self, v: &mut vec3_t) -> ComResult<()> {
        unsafe { Sys_SnapVector(v.as_mut_ptr()) };
        Ok(())
    }

    fn CIN_PlayCinematic(
        &self,
        arg0: &CStr,
        xpos: c_int,
        ypos: c_int,
        width: c_int,
        height: c_int,
        bits: c_int,
    ) -> ComResult<c_int> {
        unsafe {
            Ok(CIN_PlayCinematic(ptr::cs(arg0), xpos as _, ypos as _, width as _, height as _, bits as _)? as isize
                as c_int)
        }
    }

    fn CIN_StopCinematic(&self, handle: c_int) -> ComResult<e_status> {
        unsafe { Ok(CIN_StopCinematic(handle as _)? as e_status) }
    }

    fn CIN_RunCinematic(&self, handle: c_int) -> ComResult<e_status> {
        unsafe { Ok(CIN_RunCinematic(handle as _)? as e_status) }
    }

    fn CIN_DrawCinematic(&self, handle: c_int) -> ComResult<()> {
        unsafe {
            CIN_DrawCinematic(handle as _);
            Ok(())
        }
    }

    fn CIN_SetExtents(&self, handle: c_int, x: c_int, y: c_int, w: c_int, h: c_int) -> ComResult<()> {
        unsafe {
            CIN_SetExtents(handle as _, x as _, y as _, w as _, h as _);
            Ok(())
        }
    }

    fn GetEntityToken(&self, buffer: &mut [c_char]) -> ComResult<bool> {
        unsafe { Ok((client!().re.unwrap().GetEntityToken(buffer.as_mut_ptr() as _, ptr::len(buffer))) != 0) }
    }

    fn R_inPVS(&self, p1: &vec3_t, p2: &vec3_t) -> ComResult<bool> {
        unsafe { Ok((client!().re.unwrap().inPVS((ptr::r(p1)) as _, (ptr::r(p2)) as _)) != 0) }
    }
}

// ---- the client's calls into the cgame: the native module's
// CgameExports, or the QVM's vmMain ----

/// `native` for a native cgame (inside vm_call_native), `qvm` (vm_call)
/// for a QVM
unsafe fn cgame<R>(
    native: impl FnOnce(&dyn CgameExports) -> R,
    qvm: impl FnOnce(*mut Vm) -> ComResult<R>,
) -> ComResult<R> {
    let vm = client!().cgvm;
    match cgame_exports(vm) {
        Some(g) => vm_call_native(vm, || native(g)),
        None => qvm(vm),
    }
}

/// CG_INIT
pub(crate) unsafe fn cgame_init(
    serverMessageNum: c_int,
    serverCommandSequence: c_int,
    clientNum: c_int,
) -> ComResult<()> {
    let a = [serverMessageNum, serverCommandSequence, clientNum];
    cgame(|g| g.Init(a[0], a[1], a[2]), |vm| vm_call(vm, CG_INIT as c_int, &a).map(drop))
}

/// CG_SHUTDOWN
pub(crate) unsafe fn cgame_shutdown() -> ComResult<()> {
    cgame(|g| g.Shutdown(), |vm| vm_call(vm, CG_SHUTDOWN as c_int, &[]).map(drop))
}

/// CG_CONSOLE_COMMAND
pub(crate) unsafe fn cgame_console_command() -> ComResult<bool> {
    cgame(|g| g.ConsoleCommand(), |vm| Ok(vm_call(vm, CG_CONSOLE_COMMAND as c_int, &[])? as c_int != 0))
}

/// CG_DRAW_ACTIVE_FRAME
pub(crate) unsafe fn cgame_draw_active_frame(
    serverTime: c_int,
    stereo: stereoFrame_t,
    demoPlayback: bool,
) -> ComResult<()> {
    cgame(
        |g| g.DrawActiveFrame(serverTime, stereo, demoPlayback),
        |vm| {
            vm_call(vm, CG_DRAW_ACTIVE_FRAME as c_int, &[serverTime, stereo as c_int, demoPlayback as c_int]).map(drop)
        },
    )
}

/// CG_CROSSHAIR_PLAYER
pub(crate) unsafe fn cgame_crosshair_player() -> ComResult<c_int> {
    cgame(|g| g.CrosshairPlayer(), |vm| Ok(vm_call(vm, CG_CROSSHAIR_PLAYER as c_int, &[])? as c_int))
}

/// CG_LAST_ATTACKER
pub(crate) unsafe fn cgame_last_attacker() -> ComResult<c_int> {
    cgame(|g| g.LastAttacker(), |vm| Ok(vm_call(vm, CG_LAST_ATTACKER as c_int, &[])? as c_int))
}

/// CG_KEY_EVENT
pub(crate) unsafe fn cgame_key_event(key: c_int, down: bool) -> ComResult<()> {
    cgame(|g| g.KeyEvent(key, down), |vm| vm_call(vm, CG_KEY_EVENT as c_int, &[key, down as c_int]).map(drop))
}

/// CG_MOUSE_EVENT
pub(crate) unsafe fn cgame_mouse_event(dx: c_int, dy: c_int) -> ComResult<()> {
    cgame(|g| g.MouseEvent(dx, dy), |vm| vm_call(vm, CG_MOUSE_EVENT as c_int, &[dx, dy]).map(drop))
}

/// CG_EVENT_HANDLING
pub(crate) unsafe fn cgame_event_handling(type_: c_int) -> ComResult<()> {
    cgame(|g| g.EventHandling(type_), |vm| vm_call(vm, CG_EVENT_HANDLING as c_int, &[type_]).map(drop))
}
