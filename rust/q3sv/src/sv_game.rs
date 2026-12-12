//! sv_game.c: the interface to the game module (native library or QVM):
//! the system calls it makes (`SV_GameSystemCalls`), loading, restarting
//! and shutting it down, and the calls into the game.
//!
//! The game's entities and player states are the game module's memory
//! (see crate::state): the server reads them through `ServerState::gentity`
//! and its siblings, as copies.
//!
//! The system call handler enters the server's state only in the calls that
//! need it, and never while it calls the botlib (whose imports enter it).
//! Calls into the game go through [`park`] (the `game_*` wrappers).
//!
//! Undefined in the C, stopped at the bound here:
//! - `SV_inPVS`/`SV_inPVSIgnorePortals` read `mask[cluster >> 3]` for the
//!   second point's cluster; for a point outside the map (cluster -1) that
//!   is `mask[-1]`, a byte before the first point's row of the visibility
//!   (the last byte of the previous cluster's row, or before the
//!   allocation). Here it reads as 0 (not visible: qfalse).
//! - `BOTLIB_USER_COMMAND` indexes `svs.clients[args[1]]` unchecked; a
//!   client number outside `[0, sv_maxclients)` does nothing here.
//! - `TRAP_MEMSET`, `TRAP_MEMCPY`, `TRAP_STRNCPY` with a negative size pass
//!   a huge `size_t` to libc; here they do nothing (TRAP_STRNCPY still
//!   returns its destination).
//! - A bytecode module's pointers are masked into its data segment, but the
//!   C then reads or writes as many bytes there as the call says, past the
//!   segment's end if the module asks (1.32's hole; ioq3 later checked).
//!   Here what the engine reaches through a pointer stops at the end
//!   (qcommon's Vm::arg_read, arg_write, arg_string, arg_count): a block
//!   (TRAP_MEMSET/MEMCPY/STRNCPY as ioq3, G_FS_READ/WRITE, every struct or
//!   vector the engine or the botlib reads or writes, G_LOCATE_GAME_DATA's
//!   arrays) or a C string that crosses it is ERR_DROP; a (buffer, size)
//!   output (G_ARGV, the cvar, configstring, userinfo, serverinfo, entity
//!   token and botlib string buffers, G_ENTITIES_IN_BOX's list ...) is cut
//!   to what fits. A NULL string is the empty string where the C
//!   dereferenced it.
//!   BOTLIB_AI_REPLACE_SYNONYMS lengthens the string in place (up to
//!   MAX_MESSAGE_SIZE, q3botlib's bound): near the end it goes through a
//!   buffer and is cut. G_LOCATE_GAME_DATA's entity array must hold
//!   MAX_GENTITIES entities (as the game's does), since any entity number
//!   below that reaches it (SV_ClipMoveToEntities' pass entity).
//!
//! `BOTLIB_EA_ACTION` `break`s out of the switch instead of returning 0,
//! so it returns -1: kept.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_long, c_ulong, CStr, CString};
use std::mem::size_of;

use q3core::libc::c_atoi;
use q3shared::error::ComResult;

use q3shared::c;
use q3shared::modules::{GameExports, GameImports};
use qcommon::vm_marshal::{check_block, rd, rd3, rd3_opt, rd_vecs, vmf, wr, wr3, wr_vecs};
use q3shared::q_math::{vec3_origin, AngleVectors, MatrixMultiply, PerpendicularVector};
use q3shared::q_shared::Q_strncpyz;
use q3shared::{c_ftoi, FloatAsInt};
use qcommon::cm::load::{CM_EntityString, CM_InlineModel, CM_LeafArea, CM_LeafCluster, CM_ModelBounds};
use qcommon::cm::test::{CM_AdjustAreaPortalState, CM_AreasConnected, CM_ClusterPVS, CM_PointLeafnum};
use qcommon::cm::trace::CM_TransformedBoxTrace;
use qcommon::common::{Com_Milliseconds, Com_RealTime};
use qcommon::cvar::{
    Cvar_Get, Cvar_InfoString, Cvar_VariableValue,
};
use qcommon::files::FS_Seek;
use qcommon::host::ModuleImports;
use qcommon::vm::{
    current_vm, game_exports, vm_call, vm_call_native, vm_create, vm_free, vm_get, vm_restart, SyscallArgs, Vm,
    VmHandle,
};
use q3zero::{Pack, PackExt};

use crate::game_imports::{bl, GAME_IMPORTS};
use crate::state::{enter, park, GameMem, ServerState, SvState};
use crate::sv_bot::{
    BotImport_DebugPolygonCreate, BotImport_DebugPolygonDelete, SV_BotFreeClient, BOT,
};
use crate::sv_client::SV_DropClient;
use crate::sv_main::sv_maxclients;
use crate::sv_world::{
    SV_ClipHandleForEntity, SV_LinkEntity, SV_Trace,
};
use q3botlib::be_interface::BotLib;
use q3types::*;

// The botlib (sv_bot.c's `botlib_export`), from SV_BotInitBotLib on.
q3shared::global!(pub static BOTLIB: Option<&'static dyn BotLib> = None;);

/// The botlib, once SV_BotInitBotLib has loaded it (the C dereferences a
/// NULL `botlib_export` before).
pub(crate) fn botlib() -> &'static dyn BotLib {
    match *BOTLIB.enter() {
        Some(b) => b,
        None => panic!("the botlib before SV_BotInitBotLib"),
    }
}

/// SV_SvEntityForGentity, as the svEntities index.
pub(crate) fn sv_entity_num(gEnt: &sharedEntity_t) -> ComResult<usize> {
    if gEnt.s.number < 0 || gEnt.s.number >= MAX_GENTITIES {
        return com_err!(ERR_DROP as c_int, c!("SV_SvEntityForGentity: bad gEnt"));
    }
    Ok(gEnt.s.number as usize)
}

/// Sends a command string to a client
pub(crate) fn SV_GameSendServerCommand(sv: &mut ServerState, clientNum: c_int, text: &CStr) -> ComResult<()> {
    if clientNum == -1 {
        SV_SendServerCommand!(&mut *sv, None, c"%s", text)?;
    } else {
        if clientNum < 0 || clientNum >= sv_maxclients.get().integer() {
            return Ok(());
        }
        SV_SendServerCommand!(&mut *sv, Some(clientNum as usize), c"%s", text)?;
    }
    Ok(())
}

/// Disconnects the client with a message
pub(crate) fn SV_GameDropClient(sv: &mut ServerState, clientNum: c_int, reason: &CStr) -> ComResult<()> {
    if clientNum < 0 || clientNum >= sv_maxclients.get().integer() {
        return Ok(());
    }
    SV_DropClient(sv, clientNum as usize, reason)?;
    Ok(())
}

/// sets mins and maxs for inline bmodels
pub(crate) fn SV_SetBrushModel(sv: &mut ServerState, ent: &mut sharedEntity_t, name: &CStr) -> ComResult<()> {
    if name.to_bytes().first() != Some(&b'*') {
        return com_err!(ERR_DROP as c_int, c!("SV_SetBrushModel: %s isn't a brush model"), name);
    }

    let digits = CStr::from_bytes_until_nul(&name.to_bytes_with_nul()[1..]).unwrap_or_default();
    ent.s.modelindex = c_atoi(digits);

    let h = CM_InlineModel(ent.s.modelindex)?;
    let (mins, maxs) = CM_ModelBounds(h)?;
    ent.r.mins = mins;
    ent.r.maxs = maxs;
    ent.r.bmodel = 1;

    ent.r.contents = -1; // we don't know exactly what is in the brushes

    SV_LinkEntity(sv, ent)?; // FIXME: remove;
    Ok(())
}

/// `mask[cluster >> 3] & (1 << (cluster & 7))` of a cluster's row of the
/// visibility, where the byte is inside it (see the module doc)
fn pvs_bit(mask: &[byte], cluster: c_int) -> bool {
    let index = cluster >> 3;
    match usize::try_from(index).ok().and_then(|i| mask.get(i)) {
        Some(&b) => (b as c_int) & (1 << (cluster & 7)) != 0,
        None => false,
    }
}

/// Also checks portalareas so that doors block sight
pub(crate) fn SV_inPVS(p1: &vec3_t, p2: &vec3_t) -> ComResult<c_int> {
    let mut leafnum = CM_PointLeafnum(p1);
    let mut cluster = CM_LeafCluster(leafnum)?;
    let area1 = CM_LeafArea(leafnum)?;
    let mask = CM_ClusterPVS(cluster);

    leafnum = CM_PointLeafnum(p2);
    cluster = CM_LeafCluster(leafnum)?;
    let area2 = CM_LeafArea(leafnum)?;
    if !pvs_bit(&mask, cluster) {
        return Ok(0);
    }
    if CM_AreasConnected(area1, area2)? == 0 {
        return Ok(0); // a door blocks sight
    }
    Ok(1)
}

/// Does NOT check portalareas
pub(crate) fn SV_inPVSIgnorePortals(p1: &vec3_t, p2: &vec3_t) -> ComResult<c_int> {
    let mut leafnum = CM_PointLeafnum(p1);
    let mut cluster = CM_LeafCluster(leafnum)?;
    let _area1 = CM_LeafArea(leafnum)?;
    let mask = CM_ClusterPVS(cluster);

    leafnum = CM_PointLeafnum(p2);
    cluster = CM_LeafCluster(leafnum)?;
    let _area2 = CM_LeafArea(leafnum)?;

    if !pvs_bit(&mask, cluster) {
        return Ok(0);
    }

    Ok(1)
}

pub(crate) fn SV_AdjustAreaPortalState(sv: &ServerState, ent: &sharedEntity_t, open: c_int) -> ComResult<()> {
    let svEnt = &sv.sv.svEntities[sv_entity_num(ent)?];
    if svEnt.areanum2 == -1 {
        return Ok(());
    }
    CM_AdjustAreaPortalState(svEnt.areanum, svEnt.areanum2, open)?;
    Ok(())
}

pub(crate) fn SV_EntityContact(
    mins: &vec3_t,
    maxs: &vec3_t,
    gEnt: &sharedEntity_t,
    capsule: c_int,
) -> ComResult<c_int> {
    // check for exact collision
    let ch = SV_ClipHandleForEntity(gEnt)?;
    let trace = CM_TransformedBoxTrace(
        &vec3_origin,
        &vec3_origin,
        mins,
        maxs,
        ch,
        -1,
        &gEnt.r.currentOrigin,
        &gEnt.r.currentAngles,
        capsule,
    )?;

    Ok(trace.startsolid as c_int)
}

pub(crate) fn SV_GetServerinfo(buffer: &mut [c_char]) -> ComResult<()> {
    if buffer.is_empty() {
        return com_err!(ERR_DROP as c_int, c!("SV_GetServerinfo: bufferSize == %i"), 0 as c_int);
    }
    Q_strncpyz(buffer, &Cvar_InfoString(CVAR_SERVERINFO));
    Ok(())
}

/// trap_LocateGameData: where the game's entities and player states are
/// (`GameMem::native` for a native game, `GameMem::vm` for a bytecode one)
pub fn SV_LocateGameData(
    sv: &mut ServerState,
    gentities: GameMem<sharedEntity_t>,
    numGEntities: c_int,
    gameClients: GameMem<playerState_t>,
) {
    sv.sv.gentities = gentities;
    sv.sv.num_entities = numGEntities;
    sv.sv.gameClients = gameClients;
}

pub(crate) fn SV_GetUsercmd(sv: &ServerState, clientNum: c_int) -> ComResult<usercmd_t> {
    if clientNum < 0 || clientNum >= sv_maxclients.get().integer() {
        return com_err!(ERR_DROP as c_int, c!("SV_GetUsercmd: bad clientNum:%i"), clientNum);
    }
    Ok(sv.svs.clients[clientNum as usize].lastUsercmd)
}

//==============================================

/// The start of a `bot_consolemessage_t` the module's copy has: up to the end
/// of `message`, not the list links (whose size differs between the QVM and
/// the engine)
#[repr(C)]
#[derive(Clone, Copy)]
struct ConsoleHead {
    handle: c_int,
    time: f32,
    type_: c_int,
    message: [c_char; MAX_MESSAGE_SIZE as usize],
}

impl Default for ConsoleHead {
    fn default() -> Self {
        ConsoleHead { handle: 0, time: 0.0, type_: 0, message: [0; MAX_MESSAGE_SIZE as usize] }
    }
}

const _: () = assert!(
    std::mem::offset_of!(bot_consolemessage_t, message) == std::mem::offset_of!(ConsoleHead, message)
        && std::mem::offset_of!(bot_consolemessage_t, handle) == 0
        && std::mem::offset_of!(bot_consolemessage_t, time) == 4
        && std::mem::offset_of!(bot_consolemessage_t, type_) == 8
);

impl Pack for ConsoleHead {
    const SIZE: usize = 4 + 4 + 4 + MAX_MESSAGE_SIZE as usize;
    fn write_le(&self, out: &mut [u8]) {
        self.handle.write_le(out);
        self.time.write_le(&mut out[4..]);
        self.type_.write_le(&mut out[8..]);
        self.message.write_le(&mut out[12..]);
    }
    fn read_le(&mut self, b: &[u8]) {
        self.handle.read_le(b);
        self.time.read_le(&b[4..]);
        self.type_.read_le(&b[8..]);
        self.message.read_le(&b[12..]);
    }
}
const _: () = assert!(<ConsoleHead as Pack>::SIZE == std::mem::size_of::<ConsoleHead>());


/// G_FS_FOPEN_FILE: the module's handle may be NULL (it only wants the
/// file's length: no handle is kept)
fn fopen_file(imp: &dyn GameImports, vm: &Vm, args: &SyscallArgs) -> ComResult<isize> {
    let path = vm.arg_string(args, 1, usize::MAX)?;
    let null = vm.arg_is_null(args, 2);
    if !null {
        vm.arg_ints(args, 2, 1)?; // the handle's room, before the file is opened
    }
    let mut h: fileHandle_t = 0;
    let r = imp.trap_FS_FOpenFile(&path, &mut h, args[3] as fsMode_t)?;
    if null {
        if h != 0 {
            imp.trap_FS_FCloseFile(h)?;
        }
    } else {
        vm.arg_write_ints(args, 2, &[h])?;
    }
    Ok(r as isize)
}

/// G_LOCATE_GAME_DATA: the server reaches entities up to numGEntities, and
/// any number below MAX_GENTITIES the game names (a trace's pass entity, a
/// client's), and game clients up to sv_maxclients, each through the
/// module's struct size (the game's arrays are MAX_GENTITIES and
/// MAX_CLIENTS long)
fn locate_game_data(_imp: &dyn GameImports, vm: &Vm, args: &SyscallArgs) -> ComResult<isize> {
    let maxclients = sv_maxclients.get().integer();
    let (num, stride, cstride) = (args[2] as c_int, args[3] as c_int, args[5] as c_int);
    let array = |num: c_int, stride: c_int, elem: usize| match num {
        ..=0 => 0,
        _ if (stride as usize) < elem || stride < 0 => usize::MAX,
        _ => (num as usize - 1) * stride as usize + elem,
    };
    let nents = num.max(MAX_GENTITIES);
    check_block(vm, args, 1, array(nents, stride, size_of::<sharedEntity_t>()))?;
    check_block(vm, args, 4, array(maxclients, cstride, size_of::<playerState_t>()))?;
    let mut sv = enter();
    let Some(gvm) = current_vm().or(sv.gvm) else {
        return com_err!(ERR_FATAL as c_int, c!("trap_LocateGameData without a game"));
    };
    let gents = GameMem::vm(gvm, args[1], nents.max(0) as usize, stride.max(0) as usize);
    let clients = GameMem::vm(gvm, args[4], maxclients.max(0) as usize, cstride.max(0) as usize);
    SV_LocateGameData(&mut sv, gents, num, clients);
    Ok(0)
}

/// BOTLIB_AAS_TRACE_AREAS: areas, and points (if not NULL), for up to
/// maxareas each
fn trace_areas(imp: &dyn GameImports, vm: &Vm, args: &SyscallArgs) -> ComResult<isize> {
    let (start, end) = (rd3(vm, args, 1)?, rd3(vm, args, 2)?);
    let maxareas = vm
        .arg_count(args, 3, args[5] as c_int, size_of::<c_int>())
        .min(vm.arg_count(args, 4, args[5] as c_int, size_of::<vec3_t>()))
        .max(0) as usize;
    let mut areas = vm.arg_ints(args, 3, maxareas)?;
    let mut points: Option<Vec<vec3_t>> =
        if vm.arg_is_null(args, 4) { None } else { Some(rd_vecs(vm, args, 4, maxareas)?) };
    let r = imp.trap_AAS_TraceAreas(&start, &end, &mut areas, points.as_deref_mut())?;
    vm.arg_write_ints(args, 3, &areas)?;
    if let Some(p) = &points {
        wr_vecs(vm, args, 4, p)?;
    }
    Ok(r as isize)
}

/// BOTLIB_AI_NEXT_CONSOLE_MESSAGE: the module's `bot_consolemessage_t` has
/// no list links (see [`ConsoleHead`])
fn next_console_message(imp: &dyn GameImports, vm: &Vm, args: &SyscallArgs) -> ComResult<isize> {
    let head = rd::<ConsoleHead>(vm, args, 2)?;
    let mut cm = bot_consolemessage_t::default();
    cm.handle = head.handle;
    cm.time = head.time;
    cm.type_ = head.type_;
    cm.message = head.message;
    let r = imp.trap_BotNextConsoleMessage(args[1] as c_int, &mut cm)?;
    let head = ConsoleHead { handle: cm.handle, time: cm.time, type_: cm.type_, message: cm.message };
    wr(vm, args, 2, &head)?;
    Ok(r as isize)
}

/// BotReplaceSynonyms lengthens the string in place, up to MAX_MESSAGE_SIZE
/// bytes with its terminator. The botlib works in a buffer of that size
/// (more if the string is longer), and what fits before the end of a
/// bytecode module's segment is copied back, cut and terminated at the end.
fn replace_synonyms(imp: &dyn GameImports, vm: &Vm, args: &SyscallArgs) -> ComResult<isize> {
    let s = vm.arg_string(args, 1, usize::MAX)?;
    let len = s.as_bytes_with_nul().len();
    let mut buf = vec![0 as c_char; len.max(MAX_MESSAGE_SIZE as usize)];
    for (d, &b) in buf.iter_mut().zip(s.as_bytes()) {
        *d = b as c_char;
    }
    imp.trap_BotReplaceSynonyms(&mut buf, args[2] as c_ulong)?;
    let mut n = buf.iter().position(|&c| c == 0).map_or(buf.len(), |n| n) + 1;
    if let Some(room) = vm.arg_room(args, 1) {
        n = n.min(room);
    }
    let mut out: Vec<u8> = buf[..n].iter().map(|&c| c as u8).collect();
    if let Some(last) = out.last_mut() {
        *last = 0;
    }
    vm.arg_write(args, 1, &out)?;
    Ok(0)
}

/// PC_SourceFileAndLine for a bytecode module: the name goes through a
/// buffer of the botlib's size (its source filename[1024]), and only what
/// it wrote (up to the NUL) is checked against the segment and copied in.
fn pc_source_file_and_line(vm: &Vm, args: &SyscallArgs) -> ComResult<isize> {
    let mut name = [0 as c_char; 1024];
    let mut line: c_int = 0;
    let r = botlib().PC_SourceFileAndLine(args[1] as c_int, &mut name, &mut line);
    if r != 0 {
        let n = name.iter().position(|&c| c == 0).map_or(name.len(), |n| n + 1);
        let bytes: Vec<u8> = name[..n].iter().map(|&c| c as u8).collect();
        vm.arg_write(args, 2, &bytes)?;
        vm.arg_write_ints(args, 3, &[line])?;
    }
    Ok(r as isize)
}

/// G_TRACECAPSULE: the capsule variant of G_TRACE, which the module sources
/// do not call (the trait has no method for it)
fn trace_capsule_call(vm: &Vm, args: &SyscallArgs) -> ComResult<()> {
    let start = rd3(vm, args, 2)?;
    let mins = rd3_opt(vm, args, 3)?;
    let maxs = rd3_opt(vm, args, 4)?;
    let end = rd3(vm, args, 5)?;
    let results = {
        let sv = enter();
        SV_Trace(&sv, &start, mins.as_ref(), maxs.as_ref(), &end, args[6] as c_int, args[7] as c_int, 1)?
    };
    wr(vm, args, 1, &results)
}

/// G_ENTITY_CONTACTCAPSULE
fn entity_contact_capsule_call(vm: &Vm, args: &SyscallArgs) -> ComResult<isize> {
    let mins = rd3(vm, args, 1)?;
    let maxs = rd3(vm, args, 2)?;
    let ent = rd::<sharedEntity_t>(vm, args, 3)?;
    Ok(SV_EntityContact(&mins, &maxs, &ent, 1)? as isize)
}

/// The system calls of a bytecode module that the table has no method for:
/// the engine's own (G_FS_SEEK ...), the botlib's that only a QVM makes, and
/// the C library and math the QVM has no code for (TRAP_MEMSET, TRAP_SIN
/// ...); the rest is an error.
fn game_other_calls(vm: &Vm, args: &SyscallArgs, callnum: u32) -> ComResult<isize> {
    let a = |i: usize| args[i];
    let ai = |i: usize| args[i] as c_int;
    let v3 = |i: usize| rd3(vm, args, i);
    let vms = |i: usize| vm.arg_string(args, i, usize::MAX);
    // a length argument, as the bytes it covers (none if negative)
    let len = |k: usize| (args[k] as c_int).max(0) as usize;
    Ok(match callnum {
        G_FS_SEEK => FS_Seek(ai(1), a(2) as c_long, ai(3))? as isize,

        G_AREAS_CONNECTED => CM_AreasConnected(ai(1), ai(2))? as isize,

        G_BOT_FREE_CLIENT => {
            SV_BotFreeClient(&mut enter(), ai(1))?;
            0
        }

        G_IN_PVS_IGNORE_PORTALS => SV_inPVSIgnorePortals(&v3(1)?, &v3(2)?)? as isize,

        G_DEBUG_POLYGON_CREATE => {
            if ai(2) < 0 {
                0 // the C overruns points[128]: see sv_bot.rs
            } else {
                let f = vm.arg_floats(args, 3, len(2).saturating_mul(3))?;
                let points: Vec<vec3_t> = f.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
                BotImport_DebugPolygonCreate(ai(1), &points) as isize
            }
        }

        G_DEBUG_POLYGON_DELETE => {
            BotImport_DebugPolygonDelete(ai(1));
            0
        }

        G_REAL_TIME => {
            let (r, t) = Com_RealTime();
            wr(vm, args, 1, &t)?;
            r as isize
        }

        BOTLIB_TEST => {
            let (parm1, mut parm2, mut parm3) = (vms(2)?, v3(3)?, v3(4)?);
            let r = bl!(Test, ai(1), &parm1, &mut parm2, &mut parm3);
            wr3(vm, args, 3, &parm2)?;
            wr3(vm, args, 4, &parm3)?;
            r as isize
        }

        BOTLIB_PC_SOURCE_FILE_AND_LINE => pc_source_file_and_line(vm, args)?,

        TRAP_MEMSET => {
            if a(3) >= 0 {
                vm.arg_write(args, 1, &vec![a(2) as c_int as u8; len(3)])?;
            }
            0
        }

        TRAP_MEMCPY => {
            if a(3) >= 0 {
                check_block(vm, args, 1, len(3))?;
                let src = vm.arg_read(args, 2, len(3))?;
                vm.arg_write(args, 1, &src)?;
            }
            0
        }

        TRAP_STRNCPY => {
            if a(3) >= 0 {
                check_block(vm, args, 1, len(3))?;
                // strncpy: up to n bytes of the string, padded with NULs to n
                let src = vm.arg_string(args, 2, len(3))?;
                let mut out = vec![0u8; len(3)];
                let s = src.as_bytes();
                out[..s.len().min(len(3))].copy_from_slice(&s[..s.len().min(len(3))]);
                vm.arg_write(args, 1, &out)?;
            }
            a(1)
        }

        TRAP_SIN => FloatAsInt(q3core::libm::sin(vmf(args[1]) as f64) as f32) as isize,

        TRAP_COS => FloatAsInt(q3core::libm::cos(vmf(args[1]) as f64) as f32) as isize,

        TRAP_ATAN2 => FloatAsInt(q3core::libm::atan2(vmf(args[1]) as f64, vmf(args[2]) as f64) as f32) as isize,

        TRAP_SQRT => FloatAsInt((vmf(args[1]) as f64).sqrt() as f32) as isize,

        TRAP_MATRIXMULTIPLY => {
            let rd_m3 = |i: usize| -> ComResult<[vec3_t; 3]> {
                let f = vm.arg_floats(args, i, 9)?;
                Ok([[f[0], f[1], f[2]], [f[3], f[4], f[5]], [f[6], f[7], f[8]]])
            };
            let (in1, in2) = (rd_m3(1)?, rd_m3(2)?);
            let mut out = rd_m3(3)?;
            MatrixMultiply(&in1, &in2, &mut out);
            let f: Vec<f32> = out.iter().flatten().copied().collect();
            vm.arg_write_floats(args, 3, &f)?;
            0
        }

        TRAP_ANGLEVECTORS => {
            let angles = v3(1)?;
            let mut forward = rd3_opt(vm, args, 2)?;
            let mut right = rd3_opt(vm, args, 3)?;
            let mut up = rd3_opt(vm, args, 4)?;
            AngleVectors(&angles, forward.as_mut(), right.as_mut(), up.as_mut());
            for (i, v) in [(2, forward), (3, right), (4, up)] {
                if let Some(v) = v {
                    wr3(vm, args, i, &v)?;
                }
            }
            0
        }

        TRAP_PERPENDICULARVECTOR => {
            let src = v3(2)?;
            let mut dst = v3(1)?;
            PerpendicularVector(&mut dst, &src);
            wr3(vm, args, 1, &dst)?;
            0
        }

        TRAP_FLOOR => FloatAsInt((vmf(args[1]) as f64).floor() as f32) as isize,

        TRAP_CEIL => FloatAsInt((vmf(args[1]) as f64).ceil() as f32) as isize,

        G_TRACECAPSULE => {
            trace_capsule_call(vm, args)?;
            0
        }

        G_ENTITY_CONTACTCAPSULE => entity_contact_capsule_call(vm, args)?,

        _ => {
            // %i reads an int: the C passes the intptr_t, so the low 32 bits
            return com_err!(ERR_DROP as c_int, c!("Bad game system trap: %i"), a(0) as c_int);
        }
    })
}

q3shared::game_imports! { qcommon::gen_syscalls;
    /// The module (a QVM) is making a system call: its integers are decoded
    /// by the table's kinds (see qcommon's `vm_marshal`) and the method of
    /// [`GAME_IMPORTS`] the table names is called, which is what a native
    /// module calls. A pointer argument is copied in and out of the
    /// module's data segment: past its end is ERR_DROP. The server's state
    /// is entered only by the calls that use it, and never around the
    /// botlib's (its imports enter it).
    fn SV_GameSystemCalls(vm, args);
    imports = GAME_IMPORTS, bot = bl, other = game_other_calls;
}

/// Called every time a map changes
pub fn SV_ShutdownGameProgs(sv: &mut ServerState) -> ComResult<()> {
    let Some(gvm) = sv.gvm else {
        return Ok(());
    };
    game_shutdown(sv, false)?;
    vm_free(gvm);
    sv.gvm = None;
    Ok(())
}

/// Called for both a full init and a restart
pub(crate) fn SV_InitGameVM(sv: &mut ServerState, restart: c_int) -> ComResult<()> {
    // start the entity parsing at the beginning
    sv.sv.entityString = CM_EntityString().into();
    sv.sv.entityParsePoint = Some(0);

    // clear all gentity pointers that might still be set from
    // a previous level
    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=522
    //   now done before GAME_INIT call
    for cl in sv.svs.clients.iter_mut().take(sv_maxclients.get().integer().max(0) as usize) {
        cl.gentity = None;
    }

    // use the current msec count for a random seed
    // init for this gamestate
    let time = sv.svs.time;
    game_init(sv, time, Com_Milliseconds(), restart != 0)?;
    Ok(())
}

/// Called on a map_restart, but not on a normal map change
pub(crate) fn SV_RestartGameProgs(sv: &mut ServerState) -> ComResult<()> {
    let Some(gvm) = sv.gvm else {
        return Ok(());
    };
    game_shutdown(sv, true)?;

    // do a restart instead of a free
    sv.gvm = Some(vm_restart(gvm)?);

    SV_InitGameVM(sv, 1)?;
    Ok(())
}

/// Called on a normal map change, not on a map_restart
pub(crate) fn SV_InitGameProgs(sv: &mut ServerState) -> ComResult<()> {
    //FIXME these are temp while I make bots run in vm
    let var = Cvar_Get(c"bot_enable", c"1", CVAR_LATCH)?;
    BOT.enter().bot_enable = var.integer();

    // load the dll or bytecode
    let interpret = c_ftoi(Cvar_VariableValue(c"vm_game")) as vmInterpret_t;
    let gvm = park(sv, || vm_create(c"qagame", SV_GameSystemCalls, ModuleImports::Game(&GAME_IMPORTS), interpret))?;
    sv.gvm = gvm;
    if gvm.is_none() {
        return com_err!(ERR_FATAL as c_int, c!("VM_Create on game failed"));
    }

    SV_InitGameVM(sv, 0)?;
    Ok(())
}

/// See if the current console command is claimed by the game
pub fn SV_GameCommand(sv: &mut ServerState) -> ComResult<qboolean> {
    if sv.sv.state != SvState::Game {
        return Ok(qfalse);
    }

    Ok(game_console_command(sv)? as qboolean)
}

// ---- the server's calls into the game: the native module's GameExports,
// or the QVM's vmMain. Each moves the state out of the way ([`park`]) for
// the call, which comes back into the server through the game's imports ----

/// `native` for a native game module (inside vm_call_native), `qvm`
/// (vm_call) for a QVM
fn game<R>(
    sv: &mut ServerState,
    native: impl FnOnce(&dyn GameExports) -> R,
    qvm: impl FnOnce(VmHandle) -> ComResult<R>,
) -> ComResult<R> {
    let Some(gvm) = sv.gvm else {
        return com_err!(ERR_FATAL as c_int, c!("VM_Call with NULL vm"));
    };
    park(sv, || match game_exports(gvm) {
        Some(g) => vm_call_native(gvm, || native(g)),
        None => qvm(gvm),
    })
}

/// GAME_INIT
pub(crate) fn game_init(sv: &mut ServerState, levelTime: c_int, randomSeed: c_int, restart: bool) -> ComResult<()> {
    game(
        sv,
        |g| g.Init(levelTime, randomSeed, restart),
        |gvm| vm_call(gvm, GAME_INIT as c_int, &[levelTime, randomSeed, restart as c_int]).map(drop),
    )
}

/// GAME_SHUTDOWN
pub(crate) fn game_shutdown(sv: &mut ServerState, restart: bool) -> ComResult<()> {
    game(sv, |g| g.Shutdown(restart), |gvm| vm_call(gvm, GAME_SHUTDOWN as c_int, &[restart as c_int]).map(drop))
}

/// GAME_CLIENT_CONNECT: None, or why the game refuses the client
pub(crate) fn game_client_connect(
    sv: &mut ServerState,
    clientNum: c_int,
    firstTime: bool,
    isBot: bool,
) -> ComResult<Option<CString>> {
    game(
        sv,
        |g| g.ClientConnect(clientNum, firstTime, isBot),
        |gvm| {
            let r = vm_call(gvm, GAME_CLIENT_CONNECT as c_int, &[clientNum, firstTime as c_int, isBot as c_int])?;
            // copied out: the pointer is only valid inside the call
            match vm_get(gvm) {
                Some(vm) => vm.explicit_arg_string(r),
                None => Ok(None),
            }
        },
    )
}

/// GAME_CLIENT_BEGIN
pub(crate) fn game_client_begin(sv: &mut ServerState, clientNum: c_int) -> ComResult<()> {
    game(sv, |g| g.ClientBegin(clientNum), |gvm| vm_call(gvm, GAME_CLIENT_BEGIN as c_int, &[clientNum]).map(drop))
}

/// GAME_CLIENT_USERINFO_CHANGED
pub(crate) fn game_client_userinfo_changed(sv: &mut ServerState, clientNum: c_int) -> ComResult<()> {
    game(
        sv,
        |g| g.ClientUserinfoChanged(clientNum),
        |gvm| vm_call(gvm, GAME_CLIENT_USERINFO_CHANGED as c_int, &[clientNum]).map(drop),
    )
}

/// GAME_CLIENT_DISCONNECT
pub(crate) fn game_client_disconnect(sv: &mut ServerState, clientNum: c_int) -> ComResult<()> {
    game(
        sv,
        |g| g.ClientDisconnect(clientNum),
        |gvm| vm_call(gvm, GAME_CLIENT_DISCONNECT as c_int, &[clientNum]).map(drop),
    )
}

/// GAME_CLIENT_COMMAND
pub(crate) fn game_client_command(sv: &mut ServerState, clientNum: c_int) -> ComResult<()> {
    game(sv, |g| g.ClientCommand(clientNum), |gvm| vm_call(gvm, GAME_CLIENT_COMMAND as c_int, &[clientNum]).map(drop))
}

/// GAME_CLIENT_THINK
pub(crate) fn game_client_think(sv: &mut ServerState, clientNum: c_int) -> ComResult<()> {
    game(sv, |g| g.ClientThink(clientNum), |gvm| vm_call(gvm, GAME_CLIENT_THINK as c_int, &[clientNum]).map(drop))
}

/// GAME_RUN_FRAME
pub(crate) fn game_run_frame(sv: &mut ServerState, levelTime: c_int) -> ComResult<()> {
    game(sv, |g| g.RunFrame(levelTime), |gvm| vm_call(gvm, GAME_RUN_FRAME as c_int, &[levelTime]).map(drop))
}

/// GAME_CONSOLE_COMMAND: whether the game took the command
pub(crate) fn game_console_command(sv: &mut ServerState) -> ComResult<bool> {
    game(sv, |g| g.ConsoleCommand(), |gvm| Ok(vm_call(gvm, GAME_CONSOLE_COMMAND as c_int, &[])? as qboolean != 0))
}

/// BOTAI_START_FRAME
pub(crate) fn game_bot_ai_start_frame(sv: &mut ServerState, time: c_int) -> ComResult<()> {
    game(sv, |g| _ = g.BotAIStartFrame(time), |gvm| vm_call(gvm, BOTAI_START_FRAME as c_int, &[time]).map(drop))
}
