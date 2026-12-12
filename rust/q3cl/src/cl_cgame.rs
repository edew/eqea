//! cl_cgame.c: client system interaction with the client game (cgame):
//! the snapshot, usercmd and gamestate queries the cgame makes, server
//! command and configstring handling, cgame load/unload, the cgame's
//! system call table, and the client's view of server time.
//!
//! Ported line for line. CL_CgameSystemCalls keeps the C's trap numbering
//! and argument handling, with the module's memory read and written by the
//! calling Vm's bounds-checked accessors (structs copied in and out through
//! `W`, which views them as words), floats as the int
//! bits in the low 32 bits of the intptr_t (VMF), float results returned
//! as their bits (FloatAsInt). Each case calls the CgameImports method the
//! native module's trap is. sin, cos and atan2 compute in double, as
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
//!   is ERR_DROP too (the C reads past the segment). A native module has
//!   no pointers: it calls CgameImports.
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

use crate::cl_cin::{CIN_DrawCinematic, CIN_PlayCinematic, CIN_RunCinematic, CIN_SetExtents, CIN_StopCinematic};
use crate::cl_console::{Con_ClearNotify, Con_Close, CON};
use crate::cl_keys::{Key_GetKey, Key_IsDown};
use crate::cl_main::{
    cl_activeAction, cl_freezeDemo, cl_showTimeDelta, cl_timeNudge, cl_timedemo, CL_AddReliableCommand,
    CL_ReadDemoMessage,
};
use crate::cl_parse::{config_string, cstring_of, CL_SystemInfoChanged};
use crate::cl_scrn::SCR_UpdateScreen;
use crate::shared::*;
use crate::snd_dma::{
    S_AddLoopingSound, S_AddRealLoopingSound, S_ClearLoopingSounds, S_RegisterSound, S_Respatialize,
    S_StartBackgroundTrack, S_StartLocalSound, S_StartSound, S_StopBackgroundTrack, S_StopLoopingSound,
    S_UpdateEntityPosition,
};
use q3shared::com_err;
use qcommon::cmd::Cmd_AddCommandCompletionOnly;
use q3shared::error::ComResult;
use q3shared::modules::{CgameExports, CgameImports};
use q3shared::q_shared::{bytes, with_bytes_mut};
use qcommon::host::ModuleImports;
use qcommon::vm::{cgame_exports, vm_call, vm_call_native, vm_create, vm_free, SyscallArgs, Vm};
use std::ffi::{c_char, c_int, c_long, CStr};
use std::mem::size_of;
use qcommon::vm_marshal::{check_block, len, opt_string, rd3, rds, vmf, wrs, wr_vecs, rd_vecs};

/// What the memory accounting of the C's hunk answered CG_MEMORY_REMAINING
/// with: the hunk is gone, so a fixed amount (64 MB) that never runs out.
const MEMORY_REMAINING: c_int = 64 * 1024 * 1024;

const ZERO3: vec3_t = [0.0; 3];

/// The renderer's entry points (a `Copy` of the reference, so no borrow of
/// the client's state is live while the renderer runs)
fn re() -> &'static dyn RefExport {
    enter().re.expect("the renderer is not loaded")
}

fn truthy(x: impl Into<i64>) -> bool {
    x.into() != 0
}

/*
====================
CL_GetGameState
====================
*/
pub fn CL_GetGameState(cl: &ClState, gs: &mut gameState_t) {
    *gs = cl.cl.gameState;
}

/*
====================
CL_GetGlconfig
====================
*/
pub fn CL_GetGlconfig(cl: &ClState, glconfig: &mut glconfig_t) {
    *glconfig = cl.cls.glconfig;
}

/*
====================
CL_GetUserCmd
====================
*/
pub fn CL_GetUserCmd(cl: &ClState, cmdNumber: c_int, ucmd: &mut usercmd_t) -> ComResult<bool> {
    // cmds[cmdNumber] is the last properly generated command

    // can't return anything that we haven't created yet
    if cmdNumber > cl.cl.cmdNumber {
        return com_err!(ERR_DROP as c_int, c!("CL_GetUserCmd: %i >= %i"), cmdNumber, cl.cl.cmdNumber);
    }

    // the usercmd has been overwritten in the wrapping
    // buffer because it is too far out of date
    if cmdNumber <= cl.cl.cmdNumber.wrapping_sub(CMD_BACKUP) {
        return Ok(false);
    }

    *ucmd = cl.cl.cmds[(cmdNumber & CMD_MASK) as usize];

    Ok(true)
}

pub fn CL_GetCurrentCmdNumber(cl: &ClState) -> c_int {
    cl.cl.cmdNumber
}

/*
====================
CL_GetCurrentSnapshotNumber
====================
*/
pub fn CL_GetCurrentSnapshotNumber(cl: &ClState, snapshotNumber: &mut c_int, serverTime: &mut c_int) {
    *snapshotNumber = cl.cl.snap.messageNum;
    *serverTime = cl.cl.snap.serverTime;
}

/*
====================
CL_GetSnapshot
====================
*/
pub fn CL_GetSnapshot(cl: &ClState, snapshotNumber: c_int, snapshot: &mut snapshot_t) -> ComResult<bool> {
    let mut count: c_int;

    if snapshotNumber > cl.cl.snap.messageNum {
        return com_err!(ERR_DROP as c_int, c!("CL_GetSnapshot: snapshotNumber > cl.snapshot.messageNum"));
    }

    // if the frame has fallen out of the circular buffer, we can't return it
    if cl.cl.snap.messageNum.wrapping_sub(snapshotNumber) >= PACKET_BACKUP {
        return Ok(false);
    }

    // if the frame is not valid, we can't return it
    let clSnap = &cl.cl.snapshots[(snapshotNumber & PACKET_MASK) as usize];
    if clSnap.valid == 0 {
        return Ok(false);
    }

    // if the entities in the frame have fallen out of their
    // circular buffer, we can't return it
    if cl.cl.parseEntitiesNum.wrapping_sub(clSnap.parseEntitiesNum) >= MAX_PARSE_ENTITIES {
        return Ok(false);
    }

    // write the snapshot
    snapshot.snapFlags = clSnap.snapFlags;
    snapshot.serverCommandSequence = clSnap.serverCommandNum;
    snapshot.ping = clSnap.ping;
    snapshot.serverTime = clSnap.serverTime;
    snapshot.areamask = clSnap.areamask;
    snapshot.ps = clSnap.ps;
    count = clSnap.numEntities;
    if count > MAX_ENTITIES_IN_SNAPSHOT {
        com_dprintf!(c!("CL_GetSnapshot: truncated %i entities to %i\n"), count, MAX_ENTITIES_IN_SNAPSHOT);
        count = MAX_ENTITIES_IN_SNAPSHOT;
    }
    snapshot.numEntities = count;
    for i in 0..count.max(0) {
        snapshot.entities[i as usize] =
            cl.cl.parseEntities[(clSnap.parseEntitiesNum.wrapping_add(i) & (MAX_PARSE_ENTITIES - 1)) as usize];
    }

    // FIXME: configstring changes and server commands!!!

    Ok(true)
}

/*
=====================
CL_SetUserCmdValue
=====================
*/
pub fn CL_SetUserCmdValue(cl: &mut ClState, userCmdValue: c_int, sensitivityScale: f32) {
    cl.cl.cgameUserCmdValue = userCmdValue;
    cl.cl.cgameSensitivity = sensitivityScale;
}

/*
=====================
CL_AddCgameCommand
=====================
*/
pub fn CL_AddCgameCommand(cmdName: &CStr) {
    Cmd_AddCommandCompletionOnly(cmdName);
}

/*
=====================
CL_ConfigstringModified
=====================
*/
pub fn CL_ConfigstringModified(cl: &mut ClState) -> ComResult<()> {
    let index = c_atoi(&Cmd_Argv(1));
    if !(0..MAX_CONFIGSTRINGS).contains(&index) {
        return com_err!(ERR_DROP as c_int, c!("configstring > MAX_CONFIGSTRINGS"));
    }
    // get everything after "cs <num>"
    let s = Cmd_ArgsFrom(2);

    if config_string(&cl.cl.gameState, index as usize) == s {
        return Ok(()); // unchanged
    }

    // build the new gameState_t
    let oldGs = cl.cl.gameState;

    cl.cl.gameState = gameState_t::default();

    // leave the first 0 for uninitialized strings
    cl.cl.gameState.dataCount = 1;

    for i in 0..MAX_CONFIGSTRINGS {
        let dup: Vec<u8> = if i == index {
            s.to_bytes().to_vec()
        } else {
            let off = oldGs.stringOffsets[i as usize].max(0) as usize;
            let tail = bytes(oldGs.stringData.get(off..).unwrap_or(&[]));
            tail[..tail.iter().position(|&b| b == 0).unwrap_or(tail.len())].to_vec()
        };
        if dup.is_empty() {
            continue; // leave with the default empty string
        }

        let len = dup.len() as c_int;

        if len + 1 + cl.cl.gameState.dataCount > MAX_GAMESTATE_CHARS {
            return com_err!(ERR_DROP as c_int, c!("MAX_GAMESTATE_CHARS exceeded"));
        }

        // append it to the gameState string buffer
        let at = cl.cl.gameState.dataCount as usize;
        cl.cl.gameState.stringOffsets[i as usize] = cl.cl.gameState.dataCount;
        with_bytes_mut(&mut cl.cl.gameState.stringData, |data| {
            data[at..at + dup.len()].copy_from_slice(&dup);
            data[at + dup.len()] = 0;
        });
        cl.cl.gameState.dataCount += len + 1;
    }

    if index == CS_SYSTEMINFO {
        // parse serverId and other cvars
        CL_SystemInfoChanged(cl)?;
    }
    Ok(())
}

/*
===================
CL_GetServerCommand

Set up argc/argv for the given command
===================
*/
pub fn CL_GetServerCommand(cl: &mut ClState, serverCommandNumber: c_int) -> ComResult<bool> {
    // if we have irretrievably lost a reliable command, drop the connection
    if serverCommandNumber <= cl.clc.serverCommandSequence.wrapping_sub(MAX_RELIABLE_COMMANDS) {
        // when a demo record was started after the client got a whole bunch of
        // reliable commands then the client never got those first reliable commands
        if cl.clc.demoplaying != 0 {
            return Ok(false);
        }
        return com_err!(ERR_DROP as c_int, c!("CL_GetServerCommand: a reliable command was cycled out"));
    }

    if serverCommandNumber > cl.clc.serverCommandSequence {
        return com_err!(ERR_DROP as c_int, c!("CL_GetServerCommand: requested a command not received"));
    }

    let mut s = cstring_of(&cl.clc.serverCommands[(serverCommandNumber & (MAX_RELIABLE_COMMANDS - 1)) as usize]);
    cl.clc.lastExecutedServerCommand = serverCommandNumber;

    com_dprintf!(c!("serverCommand: %i : %s\n"), serverCommandNumber, s);

    // rescan:
    let cmd = loop {
        Cmd_TokenizeString(&s);
        let cmd = Cmd_Argv(0);
        let argc = Cmd_Argc();

        if cmd.as_bytes() == b"disconnect" {
            // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=552
            // allow server to indicate why they were disconnected
            if argc >= 2 {
                // the C passes the va() result as the format (see the module doc)
                return com_err!(
                    ERR_SERVERDISCONNECT as c_int,
                    c!("%s"),
                    va!(c"Server Disconnected - %s", Cmd_Argv(1))
                );
            } else {
                return com_err!(ERR_SERVERDISCONNECT as c_int, c!("Server disconnected\n"));
            }
        }

        if cmd.as_bytes() == b"bcs0" {
            com_sprintf!(&mut cl.bigConfigString, c"cs %s \"%s", Cmd_Argv(1), Cmd_Argv(2));
            return Ok(false);
        }

        if cmd.as_bytes() == b"bcs1" {
            let arg = Cmd_Argv(2);
            let mut big = cstring_of(&cl.bigConfigString).into_bytes();
            if big.len() + arg.as_bytes().len() >= BIG_INFO_STRING as usize {
                return com_err!(ERR_DROP as c_int, c!("bcs exceeded BIG_INFO_STRING"));
            }
            big.extend_from_slice(arg.as_bytes());
            set_big(cl, &big);
            return Ok(false);
        }

        if cmd.as_bytes() == b"bcs2" {
            let arg = Cmd_Argv(2);
            let mut big = cstring_of(&cl.bigConfigString).into_bytes();
            if big.len() + arg.as_bytes().len() + 1 >= BIG_INFO_STRING as usize {
                return com_err!(ERR_DROP as c_int, c!("bcs exceeded BIG_INFO_STRING"));
            }
            big.extend_from_slice(arg.as_bytes());
            big.push(b'"');
            set_big(cl, &big);
            s = cstring_of(&cl.bigConfigString);
            continue; // goto rescan
        }

        break cmd;
    };

    if cmd.as_bytes() == b"cs" {
        CL_ConfigstringModified(cl)?;
        // reparse the string, because CL_ConfigstringModified may have done another Cmd_TokenizeString()
        Cmd_TokenizeString(&s);
        return Ok(true);
    }

    if cmd.as_bytes() == b"map_restart" {
        // clear notify lines and outgoing commands before passing
        // the restart to the cgame
        Con_ClearNotify(&mut CON.enter().con);
        cl.cl.cmds = [usercmd_t::default(); CMD_BACKUP as usize];
        return Ok(true);
    }

    // the clientLevelShot command is used during development
    // to generate 128*128 screenshots from the intermission
    // point of levels for the menu system to use
    // we pass it along to the cgame to make apropriate adjustments,
    // but we also clear the console and notify lines here
    if cmd.as_bytes() == b"clientLevelShot" {
        // don't do it if we aren't running the server locally,
        // otherwise malicious remote servers could overwrite
        // the existing thumbnails
        if com_sv_running.get().integer() == 0 {
            return Ok(false);
        }
        // close the console
        Con_Close(cl);
        // take a special screenshot next frame
        Cbuf_AddText(c"wait ; wait ; wait ; wait ; screenshot levelshot\n");
        return Ok(true);
    }

    // we may want to put a "connect to other server" command here

    // cgame can now act on the command
    Ok(true)
}

/// `bigConfigString` = `text` (shorter than the buffer: the callers check)
fn set_big(cl: &mut ClState, text: &[u8]) {
    with_bytes_mut(&mut cl.bigConfigString, |b| {
        b[..text.len()].copy_from_slice(text);
        b[text.len()] = 0;
    });
}

/*
====================
CL_CM_LoadMap

Just adds default parameters that cgame doesn't need to know about
====================
*/
pub fn CL_CM_LoadMap(mapname: &CStr) -> ComResult<()> {
    CM_LoadMap(mapname, QTRUE)?;
    Ok(())
}

/*
====================
CL_ShutdonwCGame

====================
*/
pub fn CL_ShutdownCGame(g: &mut ClGuard) -> ComResult<()> {
    g.cls.keyCatchers &= !KEYCATCH_CGAME;
    g.cls.cgameStarted = qfalse;
    let Some(vm) = cgvm() else {
        return Ok(());
    };
    g.released(cgame_shutdown)?;
    vm_free(vm);
    set_cgvm(None);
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

/// PC_SourceFileAndLine for CG_/UI_PC_SOURCE_FILE_AND_LINE: the name is
/// written at argument 2 (up to and including its NUL) and the line at 3,
/// only when the source is found.
pub(crate) fn pc_source_file_and_line<T: ?Sized>(_imp: &T, vm: &Vm, args: &SyscallArgs) -> ComResult<isize> {
    let Some((name, line)) = qcommon::host::server().pc_source_file_and_line(args[1] as c_int) else {
        return Ok(0);
    };
    vm.arg_write(args, 2, name.as_bytes_with_nul())?;
    vm.arg_write_ints(args, 3, &[line])?;
    Ok(1)
}

/// CG_FS_FOPENFILE: the module's handle may be NULL (it only wants the
/// file's length)
fn fopen_file(im: &dyn CgameImports, vm: &Vm, args: &SyscallArgs) -> ComResult<isize> {
    let path = vm.arg_string(args, 1, usize::MAX)?;
    let null = vm.arg_is_null(args, 2);
    if !null {
        vm.arg_ints(args, 2, 1)?; // the handle's room, before the file is opened
    }
    let mut h: fileHandle_t = 0;
    let r = im.trap_FS_FOpenFile(&path, if null { None } else { Some(&mut h) }, args[3] as fsMode_t)?;
    if !null {
        vm.arg_write_ints(args, 2, &[h])?;
    }
    Ok(r as isize)
}

/// CG_CM_MARKFRAGMENTS: the point and fragment buffers are cut to what fits
fn mark_fragments(im: &dyn CgameImports, vm: &Vm, args: &SyscallArgs) -> ComResult<isize> {
    let points = rd_vecs(vm, args, 2, len(args, 1))?;
    let projection = rd3(vm, args, 3)?;
    let np = vm.arg_count(args, 5, args[4] as c_int, size_of::<vec3_t>()).max(0) as usize;
    let nf = vm.arg_count(args, 7, args[6] as c_int, size_of::<markFragment_t>()).max(0) as usize;
    let mut pbuf = rd_vecs(vm, args, 5, np)?;
    let mut fbuf = rds::<markFragment_t>(vm, args, 7, nf)?;
    let r = im.trap_CM_MarkFragments(&points, &projection, &mut pbuf, &mut fbuf)?;
    wr_vecs(vm, args, 5, &pbuf)?;
    wrs(vm, args, 7, &fbuf)?;
    Ok(r as isize)
}

/// CG_R_REMAP_SHADER: the time offset may be NULL
fn remap_shader(_im: &dyn CgameImports, vm: &Vm, args: &SyscallArgs) -> ComResult<isize> {
    let (old, new) = (vm.arg_string(args, 1, usize::MAX)?, vm.arg_string(args, 2, usize::MAX)?);
    let offset = opt_string(vm, args, 3)?;
    re().RemapShader(&old, &new, offset.as_deref());
    Ok(0)
}

/// The cgame calls of a bytecode module that the table has no method for:
/// the renderer's own, and the C library and math the QVM has no code for;
/// the rest is an error.
fn cgame_other_calls(vm: &Vm, args: &SyscallArgs, n: cgameImport_t) -> ComResult<isize> {
    let a = |x: usize| args[x];
    let len = |k: usize| len(args, k);
    let vmf = |x: usize| vmf(args[x]);
    let v3 = |x: usize| rd3(vm, args, x);
    let rd_structs = |x: usize, n: usize| rds::<polyVert_t>(vm, args, x, n);
    Ok(match n {
        CG_R_ADDPOLYSTOSCENE => {
            let verts = rd_structs(3, len(2).saturating_mul(len(4)))?;
            re().AddPolyToScene(a(1) as qhandle_t, &verts, a(4) as c_int);
            0
        }
        CG_R_LIGHTFORPOINT => {
            let mut point = v3(1)?;
            let mut ambient = rd3(vm, args, 2)?;
            let mut directed = rd3(vm, args, 3)?;
            let mut dir = rd3(vm, args, 4)?;
            let r = re().LightForPoint(&mut point, &mut ambient, &mut directed, &mut dir);
            vm.arg_write_floats(args, 2, &ambient)?;
            vm.arg_write_floats(args, 3, &directed)?;
            vm.arg_write_floats(args, 4, &dir)?;
            r as isize
        }
        CG_MEMSET => {
            // a negative size is a huge one, so out of bounds
            let n = a(3) as usize;
            check_block(vm, args, 1, n)?;
            vm.arg_write(args, 1, &vec![a(2) as c_int as u8; n])?;
            0
        }
        CG_MEMCPY => {
            let n = a(3) as usize;
            check_block(vm, args, 1, n)?;
            let src = vm.arg_read(args, 2, n)?;
            vm.arg_write(args, 1, &src)?;
            0
        }
        CG_STRNCPY => {
            let n = a(3) as usize;
            check_block(vm, args, 1, n)?;
            let s = vm.arg_string(args, 2, n)?;
            let mut buf = vec![0u8; n];
            let m = s.as_bytes().len().min(n);
            buf[..m].copy_from_slice(&s.as_bytes()[..m]);
            vm.arg_write(args, 1, &buf)?;
            a(1)
        }
        CG_SIN => FloatAsInt(q3core::libm::sin(vmf(1) as f64) as f32) as isize,
        CG_COS => FloatAsInt(q3core::libm::cos(vmf(1) as f64) as f32) as isize,
        CG_ATAN2 => FloatAsInt(q3core::libm::atan2(vmf(1) as f64, vmf(2) as f64) as f32) as isize,
        CG_SQRT => FloatAsInt(vmf(1).sqrt()) as isize,
        CG_FLOOR => FloatAsInt(floor_as_gcc(vmf(1))) as isize,
        CG_CEIL => FloatAsInt(ceil_as_gcc(vmf(1))) as isize,
        CG_ACOS => FloatAsInt(Q_acos(vmf(1))) as isize,


        _ => {
            // assert(0); // bk010102
            return com_err!(ERR_DROP as c_int, c!("Bad cgame system trap: %i"), args[0] as c_int);
        }
    })
}

q3shared::cgame_imports! { qcommon::gen_syscalls;
    /// The cgame module (a QVM) is making a system call: its integers are
    /// decoded by the table's kinds (see qcommon's `vm_marshal`) and the
    /// method of [`CGAME_IMPORTS`] the table names is called, which is what
    /// a native module calls; the state is entered inside those.
    fn CL_CgameSystemCalls(vm, args);
    imports = CGAME_IMPORTS, bot = no_botlib, other = cgame_other_calls;
}

/*
====================
CL_InitCGame

Should only be called by CL_StartHunkUsers
====================
*/
pub fn CL_InitCGame(g: &mut ClGuard) -> ComResult<()> {
    let t1 = Sys_Milliseconds();

    // put away the console
    Con_Close(g);

    // find the current mapname
    let info = config_string(&g.cl.gameState, CS_SERVERINFO as usize);
    let mapname = Info_ValueForKey(&info, c"mapname");
    com_sprintf!(&mut g.cl.mapname, c"maps/%s.bsp", &mapname);

    // load the dll or bytecode
    let interpret: vmInterpret_t = if g.cl_connectedToPureServer != 0 {
        // if sv_pure is set we only allow qvms to be loaded
        VMI_COMPILED
    } else {
        c_ftou(Cvar_VariableValue(c"vm_cgame"))
    };
    let vm = g.released(|| {
        vm_create(c"cgame", CL_CgameSystemCalls, ModuleImports::Cgame(&CGAME_IMPORTS), interpret)
    })?;
    let Some(vm) = vm else {
        return com_err!(ERR_DROP as c_int, c!("VM_Create on cgame failed"));
    };
    set_cgvm(Some(vm));
    g.cls.state = CA_LOADING;

    // init for this gamestate
    // use the lastExecutedServerCommand instead of the serverCommandSequence
    // otherwise server commands sent just before a gamestate are dropped
    let (message, command, client) = (g.clc.serverMessageSequence, g.clc.lastExecutedServerCommand, g.clc.clientNum);
    g.released(|| cgame_init(message, command, client))?;

    // we will send a usercmd this frame, which
    // will cause the server to send us the first snapshot
    g.cls.state = CA_PRIMED;

    let t2 = Sys_Milliseconds();

    com_printf!(c!("CL_InitCGame: %5.2f seconds\n"), (t2 - t1) as f64 / 1000.0);

    // have the renderer touch all its images, so they are present
    // on the card even if the driver does deferred loading
    g.re.expect("the renderer is not loaded").EndRegistration();

    // clear anything that got printed
    Con_ClearNotify(&mut CON.enter().con);
    Ok(())
}

/*
====================
CL_GameCommand

See if the current console command is claimed by the cgame
====================
*/
pub fn CL_GameCommand(g: &mut ClGuard) -> ComResult<bool> {
    if cgvm().is_none() {
        return Ok(false);
    }

    g.released(cgame_console_command)
}

/*
=====================
CL_CGameRendering
=====================
*/
pub fn CL_CGameRendering(g: &mut ClGuard, stereo: stereoFrame_t) -> ComResult<()> {
    let (serverTime, demoPlayback) = (g.cl.serverTime, g.clc.demoplaying != 0);
    g.released(|| cgame_draw_active_frame(serverTime, stereo, demoPlayback))?;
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

pub fn CL_AdjustTimeDelta(cl: &mut ClState) {

    cl.cl.newSnapshots = qfalse;

    // the delta never drifts when replaying a demo
    if cl.clc.demoplaying != 0 {
        return;
    }

    // if the current time is WAY off, just correct to the current value
    let _resetTime: c_int = if com_sv_running.get().integer() != 0 {
        100
    } else {
        RESET_TIME
    };

    let newDelta = cl.cl.snap.serverTime.wrapping_sub(cl.cls.realtime);
    let deltaDelta = newDelta.wrapping_sub(cl.cl.serverTimeDelta).wrapping_abs();

    if deltaDelta > RESET_TIME {
        cl.cl.serverTimeDelta = newDelta;
        cl.cl.oldServerTime = cl.cl.snap.serverTime; // FIXME: is this a problem for cgame?
        cl.cl.serverTime = cl.cl.snap.serverTime;
        if cl_showTimeDelta.get().integer() != 0 {
            com_printf!(c!("<RESET> "));
        }
    } else if deltaDelta > 100 {
        // fast adjust, cut the difference in half
        if cl_showTimeDelta.get().integer() != 0 {
            com_printf!(c!("<FAST> "));
        }
        cl.cl.serverTimeDelta = cl.cl.serverTimeDelta.wrapping_add(newDelta) >> 1;
    } else {
        // slow drift adjust, only move 1 or 2 msec

        // if any of the frames between this and the previous snapshot
        // had to be extrapolated, nudge our sense of time back a little
        // the granularity of +1 / -2 is too high for timescale modified frametimes
        if com_timescale.get().value() == 0.0 || com_timescale.get().value() == 1.0 {
            if cl.cl.extrapolatedSnapshot != 0 {
                cl.cl.extrapolatedSnapshot = qfalse;
                cl.cl.serverTimeDelta -= 2;
            } else {
                // otherwise, move our sense of time forward to minimize total latency
                cl.cl.serverTimeDelta += 1;
            }
        }
    }

    if cl_showTimeDelta.get().integer() != 0 {
        com_printf!(c!("%i "), cl.cl.serverTimeDelta);
    }
}

/*
==================
CL_FirstSnapshot
==================
*/
pub fn CL_FirstSnapshot(cl: &mut ClState) -> ComResult<()> {
    // ignore snapshots that don't have entities
    if cl.cl.snap.snapFlags & SNAPFLAG_NOT_ACTIVE != 0 {
        return Ok(());
    }
    cl.cls.state = CA_ACTIVE;

    // set the timedelta so we are exactly on this first frame
    cl.cl.serverTimeDelta = cl.cl.snap.serverTime.wrapping_sub(cl.cls.realtime);
    cl.cl.oldServerTime = cl.cl.snap.serverTime;

    cl.clc.timeDemoBaseTime = cl.cl.snap.serverTime;

    // if this is the first frame of active play,
    // execute the contents of activeAction now
    // this is to allow scripting a timedemo to start right
    // after loading
    if !cl_activeAction.get().string_eq(c"") {
        Cbuf_AddText(&cl_activeAction.get().string());
        Cvar_Set(c"activeAction", c"")?;
    }

    Ok(())
}

/*
==================
CL_SetCGameTime
==================
*/
pub fn CL_SetCGameTime(g: &mut ClGuard) -> ComResult<()> {
    // getting a valid frame message ends the connection process
    if g.cls.state != CA_ACTIVE {
        if g.cls.state != CA_PRIMED {
            return Ok(());
        }
        if g.clc.demoplaying != 0 {
            // we shouldn't get the first snapshot on the same frame
            // as the gamestate, because it causes a bad time skip
            if g.clc.firstDemoFrameSkipped == 0 {
                g.clc.firstDemoFrameSkipped = qtrue;
                return Ok(());
            }
            CL_ReadDemoMessage(g)?;
        }
        if g.cl.newSnapshots != 0 {
            g.cl.newSnapshots = qfalse;
            CL_FirstSnapshot(g)?;
        }
        if g.cls.state != CA_ACTIVE {
            return Ok(());
        }
    }

    // if we have gotten to this point, cl.snap is guaranteed to be valid
    if g.cl.snap.valid == 0 {
        return com_err!(ERR_DROP as c_int, c!("CL_SetCGameTime: !cl.snap.valid"));
    }

    // allow pause in single player
    if sv_paused.get().integer() != 0 && cl_paused.get().integer() != 0 && com_sv_running.get().integer() != 0 {
        // paused
        return Ok(());
    }

    if g.cl.snap.serverTime < g.cl.oldFrameServerTime {
        return com_err!(ERR_DROP as c_int, c!("cl.snap.serverTime < cl.oldFrameServerTime"));
    }
    g.cl.oldFrameServerTime = g.cl.snap.serverTime;

    // get our current view of time

    if g.clc.demoplaying != 0 && cl_freezeDemo.get().integer() != 0 {
        // cl_freezeDemo is used to lock a demo in place for single frame advances
    } else {
        // cl_timeNudge is a user adjustable cvar that allows more
        // or less latency to be added in the interest of better
        // smoothness or better responsiveness.
        let tn = cl_timeNudge.get().integer().clamp(-30, 30);

        g.cl.serverTime = g.cls.realtime.wrapping_add(g.cl.serverTimeDelta).wrapping_sub(tn);

        // guarantee that time will never flow backwards, even if
        // serverTimeDelta made an adjustment or cl_timeNudge was changed
        if g.cl.serverTime < g.cl.oldServerTime {
            g.cl.serverTime = g.cl.oldServerTime;
        }
        g.cl.oldServerTime = g.cl.serverTime;

        // note if we are almost past the latest frame (without timeNudge),
        // so we will try and adjust back a bit when the next snapshot arrives
        if g.cls.realtime.wrapping_add(g.cl.serverTimeDelta) >= g.cl.snap.serverTime.wrapping_sub(5) {
            g.cl.extrapolatedSnapshot = qtrue;
        }
    }

    // if we have gotten new snapshots, drift serverTimeDelta
    // don't do this every frame, or a period of packet loss would
    // make a huge adjustment
    if g.cl.newSnapshots != 0 {
        CL_AdjustTimeDelta(g);
    }

    if g.clc.demoplaying == 0 {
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
        if g.clc.timeDemoStart == 0 {
            g.clc.timeDemoStart = Sys_Milliseconds();
        }
        g.clc.timeDemoFrames += 1;
        g.cl.serverTime = g.clc.timeDemoBaseTime.wrapping_add(g.clc.timeDemoFrames.wrapping_mul(50));
    }

    while g.cl.serverTime >= g.cl.snap.serverTime {
        // feed another messag, which should change
        // the contents of cl.snap
        CL_ReadDemoMessage(g)?;
        if g.cls.state != CA_ACTIVE {
            return Ok(()); // end of demo
        }
    }
    Ok(())
}

// ---- the cgame's imports (q3shared's CgameImports): each method is
// CL_CgameSystemCalls' case, with the module's references and slices where
// a QVM passes offsets into its memory. Each enters the client's state for
// what it needs of it (the module is running with the state released) ----

/// What VM_Create hands the native cgame
pub(crate) static CGAME_IMPORTS: &dyn CgameImports = &CgameSyscalls;

struct CgameSyscalls;

impl CgameImports for CgameSyscalls {
    fn trap_Print(&self, text: &CStr) -> ComResult<()> {
        com_printf!(c!("%s"), text);
        Ok(())
    }

    fn trap_Error(&self, text: &CStr) -> ComResult<()> {
        com_err!(ERR_DROP as c_int, c!("%s"), text)
    }

    fn trap_Milliseconds(&self) -> ComResult<c_int> {
        Ok(Sys_Milliseconds())
    }

    fn trap_Cvar_Register(
        &self,
        vmCvar: Option<&mut vmCvar_t>,
        varName: &CStr,
        defaultValue: &CStr,
        flags: c_int,
    ) -> ComResult<()> {
        Cvar_Register(vmCvar, varName, defaultValue, flags)
    }

    fn trap_Cvar_Update(&self, vmCvar: &mut vmCvar_t) -> ComResult<()> {
        Cvar_Update(vmCvar)
    }

    fn trap_Cvar_Set(&self, var_name: &CStr, value: &CStr) -> ComResult<()> {
        Cvar_Set(var_name, value)
    }

    fn trap_Cvar_VariableStringBuffer(&self, var_name: &CStr, buffer: &mut [c_char]) -> ComResult<()> {
        Cvar_VariableStringBuffer(var_name, buffer);
        Ok(())
    }

    fn trap_Argc(&self) -> ComResult<c_int> {
        Ok(Cmd_Argc())
    }

    fn trap_Argv(&self, n: c_int, buffer: &mut [c_char]) -> ComResult<()> {
        Cmd_ArgvBuffer(n, buffer);
        Ok(())
    }

    fn trap_Args(&self, buffer: &mut [c_char]) -> ComResult<()> {
        Cmd_ArgsBuffer(buffer);
        Ok(())
    }

    fn trap_FS_FOpenFile(&self, qpath: &CStr, f: Option<&mut fileHandle_t>, mode: fsMode_t) -> ComResult<c_int> {
        let (r, h) = FS_FOpenFileByMode(qpath, mode)?;
        match f {
            Some(f) => *f = h,
            // the module only wants the length: no handle is kept
            None if h != 0 => FS_FCloseFile(h)?,
            None => {}
        }
        Ok(r)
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

    fn trap_FS_Seek(&self, f: fileHandle_t, offset: c_long, origin: c_int) -> ComResult<c_int> {
        FS_Seek(f, offset, origin)
    }

    fn trap_SendConsoleCommand(&self, text: &CStr) -> ComResult<()> {
        Cbuf_AddText(text);
        Ok(())
    }

    fn trap_AddCommand(&self, cmdName: &CStr) -> ComResult<()> {
        CL_AddCgameCommand(cmdName);
        Ok(())
    }

    fn trap_RemoveCommand(&self, cmdName: &CStr) -> ComResult<()> {
        Cmd_RemoveCommand(cmdName);
        Ok(())
    }

    fn trap_SendClientCommand(&self, text: &CStr) -> ComResult<()> {
        CL_AddReliableCommand(&mut enter(), text)
    }

    fn trap_UpdateScreen(&self) -> ComResult<()> {
        // this is used during lengthy level loading, so pump message loop
        //		Com_EventLoop();	// FIXME: if a server restarts here, BAD THINGS HAPPEN!
        // We can't call Com_EventLoop here, a restart will crash and this _does_ happen
        // if there is a map change while we are downloading at pk3.
        // ZOID
        SCR_UpdateScreen(&mut enter())
    }

    fn trap_CM_LoadMap(&self, mapname: &CStr) -> ComResult<()> {
        CL_CM_LoadMap(mapname)
    }

    fn trap_CM_NumInlineModels(&self) -> ComResult<c_int> {
        Ok(CM_NumInlineModels())
    }

    fn trap_CM_InlineModel(&self, index: c_int) -> ComResult<clipHandle_t> {
        CM_InlineModel(index)
    }

    fn trap_CM_TempBoxModel(&self, mins: &vec3_t, maxs: &vec3_t) -> ComResult<clipHandle_t> {
        Ok(CM_TempBoxModel(mins, maxs, /*int capsule*/ QFALSE))
    }

    fn trap_CM_TempCapsuleModel(&self, mins: &vec3_t, maxs: &vec3_t) -> ComResult<clipHandle_t> {
        Ok(CM_TempBoxModel(mins, maxs, /*int capsule*/ QTRUE))
    }

    fn trap_CM_PointContents(&self, p: &vec3_t, model: clipHandle_t) -> ComResult<c_int> {
        CM_PointContents(p, model)
    }

    fn trap_CM_TransformedPointContents(
        &self,
        p: &vec3_t,
        model: clipHandle_t,
        origin: &vec3_t,
        angles: &vec3_t,
    ) -> ComResult<c_int> {
        CM_TransformedPointContents(p, model, origin, angles)
    }

    fn trap_CM_BoxTrace(
        &self,
        results: &mut trace_t,
        start: &vec3_t,
        end: &vec3_t,
        mins: Option<&vec3_t>,
        maxs: Option<&vec3_t>,
        model: clipHandle_t,
        brushmask: c_int,
    ) -> ComResult<()> {
        *results = CM_BoxTrace(
            start,
            end,
            mins.unwrap_or(&ZERO3),
            maxs.unwrap_or(&ZERO3),
            model,
            brushmask,
            /*int capsule*/ QFALSE,
        )?;
        Ok(())
    }

    fn trap_CM_CapsuleTrace(
        &self,
        results: &mut trace_t,
        start: &vec3_t,
        end: &vec3_t,
        mins: Option<&vec3_t>,
        maxs: Option<&vec3_t>,
        model: clipHandle_t,
        brushmask: c_int,
    ) -> ComResult<()> {
        *results = CM_BoxTrace(
            start,
            end,
            mins.unwrap_or(&ZERO3),
            maxs.unwrap_or(&ZERO3),
            model,
            brushmask,
            /*int capsule*/ QTRUE,
        )?;
        Ok(())
    }

    fn trap_CM_TransformedBoxTrace(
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
        *results = CM_TransformedBoxTrace(
            start,
            end,
            mins.unwrap_or(&ZERO3),
            maxs.unwrap_or(&ZERO3),
            model,
            brushmask,
            origin,
            angles,
            /*int capsule*/ QFALSE,
        )?;
        Ok(())
    }

    fn trap_CM_TransformedCapsuleTrace(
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
        *results = CM_TransformedBoxTrace(
            start,
            end,
            mins.unwrap_or(&ZERO3),
            maxs.unwrap_or(&ZERO3),
            model,
            brushmask,
            origin,
            angles,
            /*int capsule*/ QTRUE,
        )?;
        Ok(())
    }

    fn trap_CM_MarkFragments(
        &self,
        points: &[vec3_t],
        projection: &vec3_t,
        pointBuffer: &mut [vec3_t],
        fragmentBuffer: &mut [markFragment_t],
    ) -> ComResult<c_int> {
        Ok(re().MarkFragments(points, projection, pointBuffer, fragmentBuffer))
    }

    fn trap_S_StartSound(
        &self,
        origin: Option<&vec3_t>,
        entityNum: c_int,
        entchannel: c_int,
        sfx: sfxHandle_t,
    ) -> ComResult<()> {
        S_StartSound(origin, entityNum, entchannel, sfx)
    }

    fn trap_S_StartLocalSound(&self, sfx: sfxHandle_t, channelNum: c_int) -> ComResult<()> {
        S_StartLocalSound(sfx, channelNum)
    }

    fn trap_S_ClearLoopingSounds(&self, killall: bool) -> ComResult<()> {
        S_ClearLoopingSounds(killall as c_int);
        Ok(())
    }

    fn trap_S_AddLoopingSound(
        &self,
        entityNum: c_int,
        origin: &vec3_t,
        velocity: &vec3_t,
        sfx: sfxHandle_t,
    ) -> ComResult<()> {
        let framecount = enter().cls.framecount;
        S_AddLoopingSound(entityNum, origin, velocity, sfx, framecount)
    }

    fn trap_S_AddRealLoopingSound(
        &self,
        entityNum: c_int,
        origin: &vec3_t,
        velocity: &vec3_t,
        sfx: sfxHandle_t,
    ) -> ComResult<()> {
        S_AddRealLoopingSound(entityNum, origin, velocity, sfx)
    }

    fn trap_S_StopLoopingSound(&self, entityNum: c_int) -> ComResult<()> {
        S_StopLoopingSound(entityNum);
        Ok(())
    }

    fn trap_S_UpdateEntityPosition(&self, entityNum: c_int, origin: &vec3_t) -> ComResult<()> {
        S_UpdateEntityPosition(entityNum, origin)
    }

    fn trap_S_Respatialize(&self, entityNum: c_int, origin: &vec3_t, axis: &[vec3_t; 3], inwater: c_int) -> ComResult<()> {
        S_Respatialize(entityNum, origin, axis, inwater)
    }

    fn trap_S_RegisterSound(&self, sample: &CStr, compressed: bool) -> ComResult<sfxHandle_t> {
        S_RegisterSound(sample, compressed as c_int)
    }

    fn trap_S_StartBackgroundTrack(&self, intro: &CStr, loop_: &CStr) -> ComResult<()> {
        S_StartBackgroundTrack(intro, loop_)
    }

    fn trap_R_LoadWorldMap(&self, mapname: &CStr) -> ComResult<()> {
        re().LoadWorld(mapname);
        Ok(())
    }

    fn trap_R_RegisterModel(&self, name: &CStr) -> ComResult<qhandle_t> {
        let h = re().RegisterModel(name);
        crate::statehash::note_register(crate::statehash::K_MODEL, name, h);
        Ok(h)
    }

    fn trap_R_RegisterSkin(&self, name: &CStr) -> ComResult<qhandle_t> {
        let h = re().RegisterSkin(name);
        crate::statehash::note_register(crate::statehash::K_SKIN, name, h);
        Ok(h)
    }

    fn trap_R_RegisterShader(&self, name: &CStr) -> ComResult<qhandle_t> {
        let h = re().RegisterShader(name);
        crate::statehash::note_register(crate::statehash::K_SHADER, name, h);
        Ok(h)
    }

    fn trap_R_RegisterShaderNoMip(&self, name: &CStr) -> ComResult<qhandle_t> {
        let h = re().RegisterShaderNoMip(name);
        crate::statehash::note_register(crate::statehash::K_SHADER, name, h);
        Ok(h)
    }

    fn trap_R_RegisterFont(&self, fontName: &CStr, pointSize: c_int, font: &mut fontInfo_t) -> ComResult<()> {
        let re = re();
        re.RegisterFont(fontName, pointSize, font);
        // no return in the C: falls through to CG_R_CLEARSCENE
        re.ClearScene();
        Ok(())
    }

    fn trap_R_ClearScene(&self) -> ComResult<()> {
        crate::statehash::note_clear();
        re().ClearScene();
        Ok(())
    }

    fn trap_R_AddRefEntityToScene(&self, refent: &refEntity_t) -> ComResult<()> {
        crate::statehash::note_entity(refent);
        re().AddRefEntityToScene(refent);
        Ok(())
    }

    fn trap_R_AddPolyToScene(&self, hShader: qhandle_t, verts: &[polyVert_t]) -> ComResult<()> {
        crate::statehash::note_poly(hShader, verts);
        re().AddPolyToScene(hShader, verts, 1);
        Ok(())
    }

    fn trap_R_AddLightToScene(&self, org: &vec3_t, intensity: f32, r: f32, g: f32, b: f32) -> ComResult<()> {
        crate::statehash::note_light(org, intensity, r, g, b, false);
        re().AddLightToScene(org, intensity, r, g, b);
        Ok(())
    }

    fn trap_R_AddAdditiveLightToScene(&self, org: &vec3_t, intensity: f32, r: f32, g: f32, b: f32) -> ComResult<()> {
        crate::statehash::note_light(org, intensity, r, g, b, true);
        re().AddAdditiveLightToScene(org, intensity, r, g, b);
        Ok(())
    }

    fn trap_R_RenderScene(&self, fd: &refdef_t) -> ComResult<()> {
        crate::statehash::note_refdef(fd);
        re().RenderScene(fd);
        Ok(())
    }

    fn trap_R_SetColor(&self, rgba: Option<&vec4_t>) -> ComResult<()> {
        re().SetColor(rgba);
        Ok(())
    }

    fn trap_R_DrawStretchPic(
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
        re().DrawStretchPic(x, y, w, h, s1, t1, s2, t2, hShader);
        Ok(())
    }

    fn trap_R_ModelBounds(&self, model: clipHandle_t, mins: &mut vec3_t, maxs: &mut vec3_t) -> ComResult<()> {
        re().ModelBounds(model, mins, maxs);
        Ok(())
    }

    fn trap_R_LerpTag(
        &self,
        tag: &mut orientation_t,
        mod_: clipHandle_t,
        startFrame: c_int,
        endFrame: c_int,
        frac: f32,
        tagName: &CStr,
    ) -> ComResult<c_int> {
        Ok(re().LerpTag(tag, mod_, startFrame, endFrame, frac, tagName))
    }

    fn trap_R_RemapShader(&self, oldShader: &CStr, newShader: &CStr, timeOffset: &CStr) -> ComResult<()> {
        re().RemapShader(oldShader, newShader, Some(timeOffset));
        Ok(())
    }

    fn trap_GetGlconfig(&self, glconfig: &mut glconfig_t) -> ComResult<()> {
        CL_GetGlconfig(&enter(), glconfig);
        Ok(())
    }

    fn trap_GetGameState(&self, gamestate: &mut gameState_t) -> ComResult<()> {
        CL_GetGameState(&enter(), gamestate);
        Ok(())
    }

    fn trap_GetCurrentSnapshotNumber(&self, snapshotNumber: &mut c_int, serverTime: &mut c_int) -> ComResult<()> {
        CL_GetCurrentSnapshotNumber(&enter(), snapshotNumber, serverTime);
        Ok(())
    }

    fn trap_GetSnapshot(&self, snapshotNumber: c_int, snapshot: &mut snapshot_t) -> ComResult<bool> {
        CL_GetSnapshot(&enter(), snapshotNumber, snapshot)
    }

    fn trap_GetServerCommand(&self, serverCommandNumber: c_int) -> ComResult<bool> {
        CL_GetServerCommand(&mut enter(), serverCommandNumber)
    }

    fn trap_GetCurrentCmdNumber(&self) -> ComResult<c_int> {
        Ok(CL_GetCurrentCmdNumber(&enter()))
    }

    fn trap_GetUserCmd(&self, cmdNumber: c_int, ucmd: &mut usercmd_t) -> ComResult<bool> {
        CL_GetUserCmd(&enter(), cmdNumber, ucmd)
    }

    fn trap_SetUserCmdValue(&self, stateValue: c_int, sensitivityScale: f32) -> ComResult<()> {
        CL_SetUserCmdValue(&mut enter(), stateValue, sensitivityScale);
        Ok(())
    }

    fn trap_MemoryRemaining(&self) -> ComResult<c_int> {
        Ok(MEMORY_REMAINING)
    }

    fn trap_Key_IsDown(&self, keynum: c_int) -> ComResult<bool> {
        Ok(truthy(Key_IsDown(keynum)))
    }

    fn trap_Key_GetCatcher(&self) -> ComResult<c_int> {
        Ok(enter().cls.keyCatchers)
    }

    fn trap_Key_SetCatcher(&self, catcher: c_int) -> ComResult<()> {
        enter().cls.keyCatchers = catcher;
        Ok(())
    }

    fn trap_Key_GetKey(&self, binding: &CStr) -> ComResult<c_int> {
        Ok(Key_GetKey(binding))
    }

    fn trap_PC_AddGlobalDefine(&self, define: &CStr) -> ComResult<c_int> {
        Ok(qcommon::host::server().pc_add_global_define(define))
    }

    fn trap_PC_LoadSource(&self, filename: &CStr) -> ComResult<c_int> {
        Ok(qcommon::host::server().pc_load_source_handle(filename))
    }

    fn trap_PC_FreeSource(&self, handle: c_int) -> ComResult<c_int> {
        Ok(qcommon::host::server().pc_free_source_handle(handle))
    }

    fn trap_PC_ReadToken(&self, handle: c_int, pc_token: &mut pc_token_t) -> ComResult<c_int> {
        Ok(match qcommon::host::server().pc_read_token_handle(handle) {
            Some(t) => {
                *pc_token = t;
                1
            }
            None => 0,
        })
    }

    fn trap_PC_SourceFileAndLine(&self, handle: c_int, filename: &mut [c_char], line: &mut c_int) -> ComResult<c_int> {
        Ok(match qcommon::host::server().pc_source_file_and_line(handle) {
            Some((name, l)) => {
                if !filename.is_empty() {
                    Q_strncpyz(filename, &name);
                }
                *line = l;
                1
            }
            None => 0,
        })
    }

    fn trap_S_StopBackgroundTrack(&self) -> ComResult<()> {
        S_StopBackgroundTrack()
    }

    fn trap_RealTime(&self, qtime: &mut qtime_t) -> ComResult<c_int> {
        let (t, q) = Com_RealTime();
        *qtime = q;
        Ok(t)
    }

    fn trap_SnapVector(&self, v: &mut vec3_t) -> ComResult<()> {
        Sys_SnapVector(v);
        Ok(())
    }

    fn trap_CIN_PlayCinematic(
        &self,
        arg0: &CStr,
        xpos: c_int,
        ypos: c_int,
        width: c_int,
        height: c_int,
        bits: c_int,
    ) -> ComResult<c_int> {
        CIN_PlayCinematic(&mut enter(), arg0, xpos, ypos, width, height, bits)
    }

    fn trap_CIN_StopCinematic(&self, handle: c_int) -> ComResult<e_status> {
        CIN_StopCinematic(&mut enter(), handle)
    }

    fn trap_CIN_RunCinematic(&self, handle: c_int) -> ComResult<e_status> {
        CIN_RunCinematic(&mut enter(), handle)
    }

    fn trap_CIN_DrawCinematic(&self, handle: c_int) -> ComResult<()> {
        CIN_DrawCinematic(&mut enter(), handle);
        Ok(())
    }

    fn trap_CIN_SetExtents(&self, handle: c_int, x: c_int, y: c_int, w: c_int, h: c_int) -> ComResult<()> {
        CIN_SetExtents(handle, x, y, w, h);
        Ok(())
    }

    fn trap_GetEntityToken(&self, buffer: &mut [c_char]) -> ComResult<bool> {
        Ok(re().GetEntityToken(buffer) != 0)
    }

    fn trap_R_inPVS(&self, p1: &vec3_t, p2: &vec3_t) -> ComResult<bool> {
        Ok(re().inPVS(p1, p2) != 0)
    }
}

// ---- the client's calls into the cgame: the native module's
// CgameExports, or the QVM's vmMain. The caller does not hold the client's
// state (the module's traps enter it): release it around these. ----

/// `native` for a native cgame (inside vm_call_native), `qvm` (vm_call)
/// for a QVM
fn cgame<R>(
    native: impl FnOnce(&dyn CgameExports) -> R,
    qvm: impl FnOnce(qcommon::vm::VmHandle) -> ComResult<R>,
) -> ComResult<R> {
    let Some(vm) = cgvm() else {
        return com_err!(ERR_FATAL as c_int, c!("VM_Call with NULL vm"));
    };
    match cgame_exports(vm) {
        Some(g) => vm_call_native(vm, || native(g)),
        None => qvm(vm),
    }
}

/// CG_INIT
pub(crate) fn cgame_init(serverMessageNum: c_int, serverCommandSequence: c_int, clientNum: c_int) -> ComResult<()> {
    let a = [serverMessageNum, serverCommandSequence, clientNum];
    cgame(|g| g.Init(a[0], a[1], a[2]), |vm| vm_call(vm, CG_INIT as c_int, &a).map(drop))
}

/// CG_SHUTDOWN
pub(crate) fn cgame_shutdown() -> ComResult<()> {
    cgame(|g| g.Shutdown(), |vm| vm_call(vm, CG_SHUTDOWN as c_int, &[]).map(drop))
}

/// CG_CONSOLE_COMMAND
pub(crate) fn cgame_console_command() -> ComResult<bool> {
    cgame(|g| g.ConsoleCommand(), |vm| Ok(vm_call(vm, CG_CONSOLE_COMMAND as c_int, &[])? as c_int != 0))
}

/// CG_DRAW_ACTIVE_FRAME
pub(crate) fn cgame_draw_active_frame(serverTime: c_int, stereo: stereoFrame_t, demoPlayback: bool) -> ComResult<()> {
    cgame(
        |g| g.DrawActiveFrame(serverTime, stereo, demoPlayback),
        |vm| {
            vm_call(vm, CG_DRAW_ACTIVE_FRAME as c_int, &[serverTime, stereo as c_int, demoPlayback as c_int]).map(drop)
        },
    )
}

/// CG_CROSSHAIR_PLAYER
pub(crate) fn cgame_crosshair_player() -> ComResult<c_int> {
    cgame(|g| g.CrosshairPlayer(), |vm| Ok(vm_call(vm, CG_CROSSHAIR_PLAYER as c_int, &[])? as c_int))
}

/// CG_LAST_ATTACKER
pub(crate) fn cgame_last_attacker() -> ComResult<c_int> {
    cgame(|g| g.LastAttacker(), |vm| Ok(vm_call(vm, CG_LAST_ATTACKER as c_int, &[])? as c_int))
}

/// CG_KEY_EVENT
pub(crate) fn cgame_key_event(key: c_int, down: bool) -> ComResult<()> {
    cgame(|g| g.KeyEvent(key, down), |vm| vm_call(vm, CG_KEY_EVENT as c_int, &[key, down as c_int]).map(drop))
}

/// CG_MOUSE_EVENT
pub(crate) fn cgame_mouse_event(dx: c_int, dy: c_int) -> ComResult<()> {
    cgame(|g| g.MouseEvent(dx, dy), |vm| vm_call(vm, CG_MOUSE_EVENT as c_int, &[dx, dy]).map(drop))
}

/// CG_EVENT_HANDLING
pub(crate) fn cgame_event_handling(type_: c_int) -> ComResult<()> {
    cgame(|g| g.EventHandling(type_), |vm| vm_call(vm, CG_EVENT_HANDLING as c_int, &[type_]).map(drop))
}
